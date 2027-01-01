//! Small, local lifecycle record. Never put provider bodies, paths or free text in events.
use super::{ComcSync, InventoryError};
use rusqlite::{params, Connection, TransactionBehavior};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobCategory {
    User,
    Authentication,
    Verification,
    RateLimit,
    MissingData,
    Transient,
    Fatal,
}

impl JobCategory {
    pub fn name(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Authentication => "authentication",
            Self::Verification => "verification",
            Self::RateLimit => "rateLimit",
            Self::MissingData => "missingData",
            Self::Transient => "transient",
            Self::Fatal => "fatal",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobSummary {
    pub run_id: u64,
    pub state: &'static str,
    pub category: Option<String>,
    pub last_success_at: Option<String>,
    pub retries: u64,
    pub model_invocations: u64,
    pub blocked: u64,
    pub duration_seconds: u64,
    pub events: Vec<JobEvent>,
}

#[derive(Serialize)]
pub struct JobEvent {
    at: String,
    kind: String,
    phase: &'static str,
    checked: usize,
}

pub(super) fn initialize(db: &Connection) -> Result<(), InventoryError> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS comc_sync_summary (
            id INTEGER PRIMARY KEY CHECK(id = 1),
            category TEXT, stopped_at TEXT, last_success_at TEXT,
            retries INTEGER NOT NULL DEFAULT 0,
            blocked INTEGER NOT NULL DEFAULT 0,
            rate_strikes INTEGER NOT NULL DEFAULT 0,
            model_invocations INTEGER NOT NULL DEFAULT 0
         );
         INSERT OR IGNORE INTO comc_sync_summary(id, last_success_at)
            SELECT 1, CASE WHEN generation > 0 AND phase = 4 AND ended_early = 0
                      THEN updated_at END FROM comc_sync_run WHERE id = 1;
         CREATE TABLE IF NOT EXISTS comc_sync_events (
            id INTEGER PRIMARY KEY, generation INTEGER NOT NULL,
            at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, kind TEXT NOT NULL,
            phase INTEGER NOT NULL, checked INTEGER NOT NULL
         );",
    )?;
    Ok(())
}

pub(super) fn event(db: &Connection, kind: &str) -> Result<(), InventoryError> {
    db.execute(
        "INSERT INTO comc_sync_events(generation, kind, phase, checked)
         SELECT generation, ?1, phase, (SELECT count(*) FROM comc_sync_sales_queue
            WHERE checked_at IS NOT NULL AND deferred_price = 0) -
            (SELECT count(*) FROM comc_sync_sales_skips WHERE generation = r.generation) +
            (SELECT count(*) FROM comc_player_results WHERE generation = r.generation AND outcome = 'checked')
         FROM comc_sync_run r WHERE id = 1",
        [kind],
    )?;
    db.execute(
        "DELETE FROM comc_sync_events WHERE id <= (SELECT max(id) - 128 FROM comc_sync_events)",
        [],
    )?;
    Ok(())
}

pub(super) fn start(db: &Connection, new_run: bool) -> Result<(), InventoryError> {
    db.execute(
        "UPDATE comc_sync_summary SET category = NULL, stopped_at = NULL, rate_strikes = 0,
         retries = CASE WHEN ?1 THEN 0 ELSE retries END,
         blocked = CASE WHEN ?1 THEN 0 ELSE blocked END,
         model_invocations = CASE WHEN ?1 THEN 0 ELSE model_invocations END WHERE id = 1",
        [new_run],
    )?;
    event(db, if new_run { "started" } else { "resumed" })
}

impl ComcSync<'_> {
    /// Count attempted dispatches conservatively, including any denied by the worker.
    pub fn record_model_attempts(&self, attempts: u32) -> Result<(), InventoryError> {
        self.0.connection()?.execute(
            "UPDATE comc_sync_summary SET model_invocations = model_invocations + ?1 WHERE id = 1",
            [attempts],
        )?;
        Ok(())
    }

    pub fn record_checkpoint(&self) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        event(&tx, "checkpoint")?;
        tx.commit()?;
        Ok(())
    }

    pub fn job_summary(&self, running: bool) -> Result<JobSummary, InventoryError> {
        let db = self.0.connection()?;
        let tx = db.unchecked_transaction()?;
        let mut summary = tx.query_row(
            "SELECT generation, phase, ended_early, active, category, last_success_at,
                retries, blocked, max(0, unixepoch(coalesce(stopped_at,
                    CASE WHEN active THEN CURRENT_TIMESTAMP ELSE updated_at END)) - unixepoch(started_at)),
                retry_attempt, rate_strikes, model_invocations
             FROM comc_sync_summary JOIN comc_sync_job USING(id) JOIN comc_sync_run USING(id) WHERE id = 1",
            [],
            |row| {
                let run_id = row.get(0)?;
                let mut category: Option<String> = row.get(4)?;
                let state = if run_id == 0 {
                    "idle"
                } else if row.get::<_, bool>(2)? {
                    "cancelled"
                } else if row.get::<_, u8>(1)? == 4 {
                    "completed"
                } else if row.get::<_, bool>(3)? {
                    if row.get::<_, u32>(10)? > 0 {
                        category = Some(JobCategory::RateLimit.name().into());
                    } else if row.get::<_, u8>(9)? > 0 {
                        category = Some(JobCategory::Transient.name().into());
                    }
                    if running { "running" } else { "queued" }
                } else if category.as_deref() == Some(JobCategory::Fatal.name()) {
                    "failed"
                } else {
                    "paused"
                };
                Ok(JobSummary {
                    run_id, state, category, last_success_at: row.get(5)?,
                    retries: row.get(6)?, blocked: row.get(7)?, duration_seconds: row.get(8)?,
                    model_invocations: row.get(11)?,
                    events: Vec::new(),
                })
            },
        )?;
        let mut stmt = tx.prepare(
            "SELECT at, kind, phase, checked FROM comc_sync_events
             WHERE generation = ?1 ORDER BY id DESC LIMIT 12",
        )?;
        summary.events = stmt
            .query_map([summary.run_id], |row| {
                Ok(JobEvent {
                    at: row.get(0)?,
                    kind: row.get(1)?,
                    phase: match row.get::<_, u8>(2)? {
                        0 => "inventory",
                        1 => "market",
                        2 | 5 => "matchOwned",
                        3 => "sales",
                        _ => "finished",
                    },
                    checked: row.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(summary)
    }

    pub fn pause_job(&self, category: JobCategory, message: &str) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // A late worker result cannot undo an explicit pause or profile change.
        if tx.execute(
            "UPDATE comc_sync_job SET active = 0, message = ?1 WHERE id = 1 AND active = 1",
            [message],
        )? != 0
        {
            tx.execute(
                "UPDATE comc_sync_summary SET stopped_at = CURRENT_TIMESTAMP, category = ?1,
                    blocked = blocked + ?2 WHERE id = 1",
                params![
                    category.name(),
                    matches!(
                        category,
                        JobCategory::Authentication | JobCategory::Verification
                    )
                ],
            )?;
            event(&tx, category.name())?;
        }
        tx.commit()?;
        Ok(())
    }
}
