use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Serialize, Deserialize)]
pub struct Observation {
    pub amount: i64,
    pub currency: String,
    pub provider: String,
    pub kind: String,
    pub reference: String,
    pub observed_on: String,
    pub exact_match: bool,
}
/// Replaceable provider boundary. Network adapters must add bounded requests,
/// cancellation, credential isolation and explicit evidence types before activation.
pub trait PriceProvider {
    fn status(&self) -> Value;
    /// Return persisted (observation ID, minor-unit amount, currency) evidence.
    /// An adapter must persist provenance before returning observations to price.
    fn evidence(
        &self,
        db: &Connection,
        position: i64,
        cancel: &AtomicBool,
    ) -> Result<Vec<(i64, i64, String)>, String>;
}
struct Unavailable {
    name: &'static str,
    reason: &'static str,
}
impl PriceProvider for Unavailable {
    fn status(&self) -> Value {
        json!({"name":self.name,"available":false,"reason":self.reason})
    }
    fn evidence(
        &self,
        _db: &Connection,
        _position: i64,
        _cancel: &AtomicBool,
    ) -> Result<Vec<(i64, i64, String)>, String> {
        Err(self.reason.into())
    }
}
struct SavedEvidence;
impl PriceProvider for SavedEvidence {
    fn status(&self) -> Value {
        json!({"name":"Saved evidence","available":true})
    }
    fn evidence(
        &self,
        db: &Connection,
        position: i64,
        cancel: &AtomicBool,
    ) -> Result<Vec<(i64, i64, String)>, String> {
        if cancel.load(Ordering::SeqCst) {
            return Ok(Vec::new());
        }
        let mut stmt=db.prepare("SELECT id,amount,currency FROM observations WHERE position_id=?1 AND excluded=0 AND exact_match=1 AND kind='sold' AND observed_on>=date('now','-90 days') ORDER BY currency,amount").map_err(|e|e.to_string())?;
        let rows = stmt
            .query_map([position], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(rows)
    }
}
pub fn statuses() -> Vec<Value> {
    [Unavailable{name:"eBay",reason:"Live access unavailable: Browse provides asking prices; sold-data access requires approval. Add researched observations manually."},Unavailable{name:"COMC",reason:"Live access unavailable: no supported public pricing API verified. Add researched observations manually."}].iter().map(|p|p.status()).collect()
}
pub fn refresh(
    db: &mut Connection,
    cancel: &AtomicBool,
    progress: impl FnMut(usize, usize),
) -> Result<Value, String> {
    refresh_with(db, cancel, progress, &SavedEvidence)
}
pub fn refresh_with(
    db: &mut Connection,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, usize),
    provider: &dyn PriceProvider,
) -> Result<Value, String> {
    let ids = {
        let mut stmt = db
            .prepare(
                "SELECT id FROM positions WHERE json_extract(data,'$.status')!='sold' ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let collected = stmt
            .query_map([], |r| r.get::<_, i64>(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        collected
    };
    let mut updated = 0;
    let mut missing = 0;
    let mut processed = 0;
    let mut failures = Vec::new();
    for id in &ids {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        // Deliberately price only recent, user-confirmed exact sold evidence.
        // Asking prices remain visible evidence and never become sold estimates.
        let mut evidence = match provider.evidence(db, *id, cancel) {
            Ok(v) => v,
            Err(error) => {
                failures.push(json!({"position":id,"error":error}));
                processed += 1;
                progress(processed, ids.len());
                continue;
            }
        };
        evidence.sort_by_key(|x| x.1);
        let currency = if evidence.iter().any(|x| x.2 == "CAD") {
            "CAD"
        } else {
            "USD"
        };
        let matches = evidence
            .iter()
            .filter(|x| x.2 == currency)
            .collect::<Vec<_>>();
        if matches.is_empty() {
            missing += 1;
        } else {
            let n = matches.len();
            let amount = if n % 2 == 0 {
                (matches[n / 2 - 1].1 + matches[n / 2].1) / 2
            } else {
                matches[n / 2].1
            };
            let evidence_ids = matches.iter().map(|x| x.0).collect::<Vec<_>>();
            db.execute("INSERT INTO estimates(position_id,amount,currency,confidence,provenance,evidence) VALUES(?1,?2,?3,?4,'algorithm',?5)",params![id,amount,currency,if n>=3{"medium"}else{"low"},json!(evidence_ids).to_string()]).map_err(|e|e.to_string())?;
            updated += 1;
        }
        processed += 1;
        progress(processed, ids.len());
    }
    let result = json!({"updated":updated,"missing_evidence":missing,"processed":processed,"total":ids.len(),"cancelled":cancel.load(Ordering::SeqCst),"failures":failures,"provider":provider.status(),"live_providers":"unavailable; recalculated local evidence only"});
    db.execute(
        "INSERT INTO price_runs(result) VALUES(?1)",
        [result.to_string()],
    )
    .map_err(|e| e.to_string())?;
    Ok(result)
}
