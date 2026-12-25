//! App-owned worker and durable retry intent for COMC synchronization.
use crate::{
    hockey_sync::{now_ms, run_step, StepFailure, StepOutcome},
    profiles::ProfileService,
};
use hockey_comc_inventory::{
    catalog_index::CatalogIndex,
    remote_sync::ScanSelection,
    search::SearchStore,
    sync::{ComcSync, Phase, SalesScope, ScanOptions, SyncProgress, SyncStep},
    InventoryError,
};
use serde::Serialize;
use std::{
    sync::{Condvar, Mutex},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager, WebviewWindow};

const RETRY_DELAYS_MS: [u64; 3] = [0, 1_250, 7_500];

#[derive(Default)]
struct Runtime {
    running: bool,
    stopping: bool,
    #[cfg(all(target_os = "linux", debug_assertions))]
    probing_sales: bool,
    error: Option<String>,
}

#[derive(Default)]
pub(crate) struct HockeySyncJob {
    runtime: Mutex<Runtime>,
    wake: Condvar,
    initialized: Mutex<bool>,
}

#[cfg(all(target_os = "linux", debug_assertions))]
pub(crate) struct SalesProbeGuard<'a>(&'a HockeySyncJob);

#[cfg(all(target_os = "linux", debug_assertions))]
impl Drop for SalesProbeGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut runtime) = self.0.runtime.lock() {
            runtime.probing_sales = false;
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    progress: SyncProgress,
    running: bool,
    stopping: bool,
    retry_attempt: u8,
    retry_at_ms: Option<u64>,
    message: Option<String>,
}

pub(crate) enum JobAction {
    Status,
    Start(SalesScope, Option<ScanSelection>, ScanOptions),
    Stop,
    End,
}

#[tauri::command]
pub async fn hockey_sync_status(
    window: WebviewWindow,
    session_id: String,
) -> Result<SyncStatus, String> {
    command(window, session_id, JobAction::Status).await
}

#[tauri::command]
pub async fn hockey_sync_start(
    window: WebviewWindow,
    session_id: String,
    sales_scope: Option<SalesScope>,
    selection: Option<ScanSelection>,
    options: Option<ScanOptions>,
) -> Result<SyncStatus, String> {
    command(
        window,
        session_id,
        JobAction::Start(sales_scope.unwrap_or_default(), selection, options.unwrap_or_default()),
    )
    .await
}

#[tauri::command]
pub async fn hockey_sync_stop(
    window: WebviewWindow,
    session_id: String,
) -> Result<SyncStatus, String> {
    command(window, session_id, JobAction::Stop).await
}

#[tauri::command]
pub async fn hockey_sync_end(
    window: WebviewWindow,
    session_id: String,
) -> Result<SyncStatus, String> {
    command(window, session_id, JobAction::End).await
}

async fn command(
    window: WebviewWindow,
    session: String,
    action: JobAction,
) -> Result<SyncStatus, String> {
    if window.label() != "main" {
        return Err("COMC sync is available in the main app only.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || run_command(&app, session, action))
        .await
        .map_err(|_| "COMC sync was interrupted.".to_owned())?
}

pub(crate) fn ensure_idle_for_connection_reset(app: &AppHandle, session: &str) -> Result<(), String> {
    let status = run_command(app, session.to_owned(), JobAction::Status)?;
    if status.running || status.stopping {
        return Err("Stop the COMC sync before resetting its session.".into());
    }
    Ok(())
}

pub(crate) fn run_command(app: &AppHandle, session: String, action: JobAction) -> Result<SyncStatus, String> {
    let app_state = app.state::<crate::AppState>();
    let _profile = ProfileService::require_admin(&app_state, &session)?;
    let catalog = app
        .try_state::<CatalogIndex>()
        .ok_or("The COMC sales database is unavailable.")?;
    let job = app.state::<HockeySyncJob>();
    let sync = ComcSync(&catalog);
    job.initialize(&sync).map_err(message)?;
    match action {
        JobAction::Status => {}
        JobAction::Start(scope, selection, options) => job
            .start(app, &sync, session, Some((scope, selection, options)))
            .map_err(message)?,
        JobAction::Stop => job.stop(&sync).map_err(message)?,
        JobAction::End => job.end(&sync).map_err(message)?,
    }
    job.status(&sync).map_err(message)
}

fn message(error: StepFailure) -> String {
    error.message().to_owned()
}

impl HockeySyncJob {
    #[cfg(all(target_os = "linux", debug_assertions))]
    pub(crate) fn reserve_sales_probe(&self) -> Result<SalesProbeGuard<'_>, String> {
        let mut runtime = self.runtime.lock().map_err(|_| "COMC sync is unavailable.")?;
        if runtime.running || runtime.stopping || runtime.probing_sales {
            return Err("Wait for the current COMC activity before comparing Recent Sales.".into());
        }
        runtime.probing_sales = true;
        Ok(SalesProbeGuard(self))
    }

    fn initialize(&self, sync: &ComcSync<'_>) -> Result<(), StepFailure> {
        let mut initialized = self
            .initialized
            .lock()
            .map_err(|_| "COMC sync is unavailable.")?;
        if !*initialized {
            sync.initialize()?;
            *initialized = true;
        }
        Ok(())
    }

    fn status(&self, sync: &ComcSync<'_>) -> Result<SyncStatus, StepFailure> {
        let saved = sync.job_state()?;
        let progress = sync.progress()?;
        let runtime = self
            .runtime
            .lock()
            .map_err(|_| "COMC sync is unavailable.")?;
        Ok(SyncStatus {
            progress,
            running: runtime.running,
            stopping: runtime.stopping,
            retry_attempt: saved.retry_attempt,
            retry_at_ms: saved.retry_at_ms,
            message: runtime.error.clone().or(saved.message),
        })
    }

    fn start(
        &self,
        app: &AppHandle,
        sync: &ComcSync<'_>,
        session: String,
        start: Option<(SalesScope, Option<ScanSelection>, ScanOptions)>,
    ) -> Result<(), StepFailure> {
        if !cfg!(target_os = "linux") {
            return if start.is_some() {
                Err("Manual COMC sync is available on Ubuntu desktop.".into())
            } else {
                Ok(())
            };
        }
        let mut runtime = self
            .runtime
            .lock()
            .map_err(|_| "COMC sync is unavailable.")?;
        #[cfg(all(target_os = "linux", debug_assertions))]
        if runtime.probing_sales {
            return Err("Wait for the Recent Sales comparison to finish.".into());
        }
        if runtime.running {
            return Ok(());
        }
        if let Some((scope, selection, options)) = start {
            let new_run = sync.progress()?.phase == Phase::Finished;
            if let Some(selection) = selection.filter(|_| new_run) {
                let store = SearchStore(sync.0);
                store.initialize()?;
                let searches = selection.plan(&store)?;
                sync.start_job_with_searches(scope, searches, options, now_ms())?;
            } else {
                sync.start_job(scope, options, now_ms())?;
            }
        } else {
            if !sync.job_state()?.active {
                return Ok(());
            }
            if sync.progress()?.phase == Phase::Finished {
                sync.finish_job()?;
                return Ok(());
            }
        }
        runtime.running = true;
        runtime.stopping = false;
        runtime.error = None;
        drop(runtime);
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || worker(&app, &session));
        Ok(())
    }

    fn stop(&self, sync: &ComcSync<'_>) -> Result<(), StepFailure> {
        let mut runtime = self
            .runtime
            .lock()
            .map_err(|_| "COMC sync is unavailable.")?;
        runtime.stopping = runtime.running;
        self.wake.notify_all();
        // In-flight work can finish, but only this explicit action or worker cleanup
        // can clear the saved running intent. Retry writes never re-enable it.
        sync.stop_job(None)?;
        Ok(())
    }

    fn end(&self, sync: &ComcSync<'_>) -> Result<(), StepFailure> {
        let mut runtime = self.runtime.lock().map_err(|_| "COMC sync is unavailable.")?;
        if runtime.running || runtime.stopping {
            return Err("Stop the current COMC request before ending the sync.".into());
        }
        sync.end_sales_run()?;
        runtime.error = None;
        Ok(())
    }

    fn stopping(&self) -> bool {
        self.runtime.lock().map_or(true, |runtime| runtime.stopping)
    }

    fn wait_until(&self, deadline: u64) -> bool {
        let Ok(mut runtime) = self.runtime.lock() else {
            return false;
        };
        loop {
            if runtime.stopping {
                return false;
            }
            let remaining = deadline.saturating_sub(now_ms());
            if remaining == 0 {
                return true;
            }
            let Ok((next, _)) = self
                .wake
                .wait_timeout(runtime, Duration::from_millis(remaining.min(60_000)))
            else {
                return false;
            };
            runtime = next;
        }
    }

    fn worker_ended(&self, error: Option<String>) {
        if let Ok(mut runtime) = self.runtime.lock() {
            runtime.running = false;
            runtime.stopping = false;
            runtime.error = error;
            self.wake.notify_all();
        }
    }
}

/// Reclaim a previously active job only after an administrator session is restored.
pub(crate) fn restore_after_sign_in(app: &AppHandle, session: String) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result: Result<(), StepFailure> = (|| {
            let app_state = app.state::<crate::AppState>();
            let _profile = ProfileService::require_admin(&app_state, &session)?;
            let Some(catalog) = app.try_state::<CatalogIndex>() else {
                return Ok(());
            };
            let sync = ComcSync(&catalog);
            let job = app.state::<HockeySyncJob>();
            job.initialize(&sync)?;
            job.start(&app, &sync, session, None)
        })();
        if let Err(error) = result {
            eprintln!("comc-sync-job restore_failed reason={}", error.message());
        }
    });
}

/// Explicit administrator sign-out revokes the running intent as well as authorization.
pub(crate) fn stop_for_profile_change(app: &AppHandle) -> Result<(), String> {
    let Some(catalog) = app.try_state::<CatalogIndex>() else {
        return Ok(());
    };
    let sync = ComcSync(&catalog);
    let job = app.state::<HockeySyncJob>();
    let running = job
        .runtime
        .lock()
        .map_err(|_| "COMC sync is unavailable.")?
        .running;
    if !running {
        // An unavailable, inactive product store must not prevent signing out.
        match job.initialize(&sync).and_then(|()| Ok(sync.job_state()?)) {
            Ok(saved) if saved.active => {}
            _ => return Ok(()),
        }
    }
    job.initialize(&sync)
        .and_then(|()| job.stop(&sync))
        .map_err(|error| {
            format!(
                "Could not save the COMC sync stop before changing profiles. {}",
                error.message()
            )
        })
}

enum WorkerEnd {
    Finished,
    Stopped,
}

fn worker(app: &AppHandle, session: &str) {
    let job = app.state::<HockeySyncJob>();
    let Some(catalog) = app.try_state::<CatalogIndex>() else {
        job.worker_ended(Some("The COMC sales database is unavailable.".into()));
        return;
    };
    let sync = ComcSync(&catalog);
    let outcome = run_worker(app, session, &job, &sync);
    let cleanup = match &outcome {
        Ok(WorkerEnd::Finished) => storage_retry("finish", || sync.finish_job()),
        Ok(WorkerEnd::Stopped) => storage_retry("stop", || sync.stop_job(None)),
        Err(error) => storage_retry("pause", || sync.stop_job(Some(error.message()))),
    };
    let error = match (outcome, cleanup) {
        (Err(error), Ok(())) => Some(error.message().to_owned()),
        (Ok(_), Err(error)) => Some(error.message().to_owned()),
        (Err(error), Err(cleanup_error)) => Some(format!(
            "{} Also could not save paused state: {}",
            error.message(),
            cleanup_error.message()
        )),
        (Ok(_), Ok(())) => None,
    };
    if let Some(error) = &error {
        eprintln!("comc-sync-job paused reason={error}");
    }
    job.worker_ended(error);
}

fn run_worker(
    app: &AppHandle,
    session: &str,
    job: &HockeySyncJob,
    sync: &ComcSync<'_>,
) -> Result<WorkerEnd, StepFailure> {
    let mut first = true;
    loop {
        if job.stopping() {
            return Ok(WorkerEnd::Stopped);
        }
        drop(ProfileService::require_admin(
            &app.state::<crate::AppState>(),
            session,
        )?);
        let saved = storage_retry("read job", || sync.job_state())?;
        if !saved.active {
            return Ok(WorkerEnd::Stopped);
        }
        let rate_limit = storage_retry("read rate limit", || sync.rate_limit())?;
        let deadline = saved
            .retry_at_ms
            .unwrap_or_default()
            .max(rate_limit.map_or(0, |limit| limit.retry_at_ms));
        if deadline > now_ms() {
            if !job.wait_until(deadline) {
                return Ok(WorkerEnd::Stopped);
            }
            continue;
        }
        let work = storage_retry("read next step", || sync.next())?;
        let key = work.retry_key();
        let attempt = if saved.retry_step.as_deref() == Some(key.as_str()) {
            saved.retry_attempt
        } else {
            if saved.retry_attempt > 0 || saved.retry_at_ms.is_some() {
                storage_retry("clear previous retry", || sync.clear_job_retry())?;
            }
            0
        };
        if job.stopping() {
            return Ok(WorkerEnd::Stopped);
        }
        let exhausted_sales_id = match &work {
            SyncStep::Sales { id, .. } if usize::from(attempt) >= RETRY_DELAYS_MS.len() => Some(id.clone()),
            _ => None,
        };
        match run_step(app, session, sync, work, first || attempt > 0) {
            Ok(StepOutcome::Finished) => return Ok(WorkerEnd::Finished),
            Ok(StepOutcome::Committed) => {
                if attempt > 0 {
                    storage_retry("clear retry", || sync.clear_job_retry())?;
                    eprintln!("comc-sync-job step={key} retry_recovered attempt={attempt}");
                }
            }
            Ok(StepOutcome::Waiting) => {}
            Err(error) => {
                let Some(retry_after) = error.retry_after_ms() else {
                    eprintln!("comc-sync-job step={key} paused reason={}", error.message());
                    return Err(error);
                };
                if let Some(delay) = RETRY_DELAYS_MS.get(usize::from(attempt)) {
                    let next = attempt + 1;
                    let wait_ms = (*delay).max(retry_after);
                    let retry_at_ms = now_ms().saturating_add(wait_ms).min(253_402_300_799_999);
                    storage_retry("save retry", || {
                        sync.save_job_retry(next, retry_at_ms, &key, error.message())
                    })?;
                    eprintln!("comc-sync-job step={key} retry_scheduled attempt={next} wait_ms={wait_ms} retry_at_ms={retry_at_ms} reason={}", error.message());
                } else if let (Some(id), Some(reason)) = (exhausted_sales_id, error.sales_skip()) {
                    let host = app.state::<crate::AppState>();
                    let _profile = ProfileService::require_admin(&host, session)?;
                    if retry_after > 0 {
                        let deadline = now_ms().saturating_add(retry_after).min(253_402_300_799_999);
                        storage_retry("save final retry deadline", || {
                            sync.save_job_retry(attempt, deadline, &key, error.message())
                        })?;
                    }
                    storage_retry("record unavailable sales", || sync.skip_unavailable_sales(&id, reason))?;
                    eprintln!("comc-sync-job step={key} skipped reason={} retries={attempt}", reason.as_str());
                } else {
                    let message =
                        format!("COMC sync stopped after three retries. {}", error.message());
                    if retry_after > 0 {
                        let retry_at = now_ms()
                            .saturating_add(retry_after)
                            .min(253_402_300_799_999);
                        storage_retry("save final retry deadline", || {
                            sync.save_job_retry(attempt, retry_at, &key, &message)
                        })?;
                    }
                    eprintln!("comc-sync-job step={key} retries_exhausted reason={message}");
                    return Err(StepFailure::Fatal(message));
                }
            }
        }
        first = false;
    }
}

/// Retry control-plane SQLite contention without sending additional COMC requests.
fn storage_retry<T>(
    operation: &str,
    mut action: impl FnMut() -> Result<T, InventoryError>,
) -> Result<T, StepFailure> {
    for (attempt, delay) in RETRY_DELAYS_MS.iter().enumerate() {
        match action() {
            Ok(value) => return Ok(value),
            Err(InventoryError::Busy) => {
                eprintln!("comc-sync-job storage_retry operation={operation:?} attempt={} wait_ms={delay}", attempt + 1);
                thread::sleep(Duration::from_millis(*delay));
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(action()?)
}
