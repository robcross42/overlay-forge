use super::{Item, COVERAGE, PARSER};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, String>;
fn error(_: rusqlite::Error) -> String {
    "Cannot access COMC collection snapshots.".into()
}

pub fn start(db: &Connection, id: &str) -> Result<()> {
    db.execute("INSERT INTO comc_collection_scans(id,state,parser_version,coverage,currency,currency_evidence) VALUES(?1,'checking_session',?2,?3,'USD','owner-reviewed COMC native USD contract, issue #56; explicit conflicting page currency is rejected')",params![id,PARSER,COVERAGE]).map_err(error)?;
    Ok(())
}

pub fn session(db: &Connection, id: &str, account: &str, label: &str, total: u32) -> Result<()> {
    db.execute("UPDATE comc_collection_scans SET account_key=?2,account_label=?3,expected_count=?4,state='scanning' WHERE id=?1",params![id,account,label,total]).map_err(error)?;
    Ok(())
}

pub fn page(db: &mut Connection, id: &str, page: u32, rows: &[Item]) -> Result<()> {
    let tx = db.transaction().map_err(error)?;
    for row in rows {
        let data = serde_json::to_string(row).map_err(|_| "Cannot encode COMC item.")?;
        tx.execute(
            "INSERT INTO comc_collection_items(scan_id,item_id,data) VALUES(?1,?2,?3)",
            params![id, row.item_id, data],
        )
        .map_err(error)?;
    }
    tx.execute("UPDATE comc_collection_scans SET pages=?2,items=(SELECT count(*) FROM comc_collection_items WHERE scan_id=?1) WHERE id=?1",params![id,page]).map_err(error)?;
    tx.commit().map_err(error)
}

fn items(db: &Connection, id: &str) -> Result<BTreeMap<String, Item>> {
    let mut stmt = db
        .prepare("SELECT data FROM comc_collection_items WHERE scan_id=?1")
        .map_err(error)?;
    let rows = stmt
        .query_map([id], |r| r.get::<_, String>(0))
        .map_err(error)?;
    let mut result = BTreeMap::new();
    for row in rows {
        let row: Item =
            serde_json::from_str(&row.map_err(error)?).map_err(|_| "Invalid saved COMC item.")?;
        result.insert(row.item_id.clone(), row);
    }
    Ok(result)
}

pub fn finish(db: &mut Connection, id: &str, state: &str, message: &str) -> Result<()> {
    let tx = db.transaction().map_err(error)?;
    let baseline:Option<String>=tx.query_row("SELECT old.id FROM comc_collection_scans old JOIN comc_collection_scans current ON current.id=?1 WHERE old.id<>current.id AND old.state='complete' AND old.account_key=current.account_key AND old.parser_version=current.parser_version AND old.coverage=current.coverage AND old.currency=current.currency ORDER BY old.rowid DESC LIMIT 1",[id],|r|r.get(0)).optional().map_err(error)?;
    let new = items(&tx, id)?;
    let old = baseline
        .as_deref()
        .map(|b| items(&tx, b))
        .transpose()?
        .unwrap_or_default();
    tx.execute("DELETE FROM comc_collection_changes WHERE scan_id=?1", [id])
        .map_err(error)?;
    for (key, row) in &new {
        let previous = old.get(key);
        let price_changed = previous.is_some_and(|p| {
            p.status == "For Sale" && row.status == "For Sale" && p.asking_cents != row.asking_cents
        });
        let status_changed = previous.is_some_and(|p| p.status != row.status);
        let list_price_changed = previous.is_some_and(|p| {
            p.status == "For Sale" && row.status == "For Sale" && p.list_cents != row.list_cents
        });
        let kind = if baseline.is_none() {
            "baseline"
        } else if previous.is_none() {
            "newly_observed"
        } else if price_changed || status_changed || list_price_changed {
            "changed"
        } else {
            "unchanged"
        };
        let data = json!({"item":row,"kind":kind,"old_asking_cents":previous.and_then(|p|p.asking_cents),"new_asking_cents":row.asking_cents,"old_list_cents":previous.and_then(|p|p.list_cents),"new_list_cents":row.list_cents,"delta_cents":previous.and_then(|p|p.asking_cents).zip(row.asking_cents).map(|(old,new)|new-old),"old_status":previous.map(|p|&p.status),"price_changed":price_changed,"list_price_changed":list_price_changed,"status_changed":status_changed,"provisional":state!="complete"});
        tx.execute(
            "INSERT INTO comc_collection_changes(scan_id,item_id,kind,data) VALUES(?1,?2,?3,?4)",
            params![id, key, kind, data.to_string()],
        )
        .map_err(error)?;
    }
    if state == "complete" && baseline.is_some() {
        for (key, row) in &old {
            if !new.contains_key(key) {
                let data = json!({"item":row,"kind":"no_longer_observed","provisional":false,"price_changed":false,"status_changed":false,"list_price_changed":false});
                tx.execute("INSERT INTO comc_collection_changes(scan_id,item_id,kind,data) VALUES(?1,?2,'no_longer_observed',?3)",params![id,key,data.to_string()]).map_err(error)?;
            }
        }
    }
    tx.execute("UPDATE comc_collection_scans SET state=?2,finished_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),baseline_id=?3,message=?4 WHERE id=?1",params![id,state,baseline,message]).map_err(error)?;
    tx.commit().map_err(error)
}

pub fn interrupted(db: &Connection) -> Result<()> {
    db.execute("UPDATE comc_collection_scans SET state='interrupted',finished_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),message='App stopped during the scan. Start a fresh scan; the last complete baseline is preserved.' WHERE state IN ('checking_session','scanning','validating')",[]).map_err(error)?;
    Ok(())
}

pub fn snapshot(
    db: &Connection,
    selected: Option<&str>,
    filter: &str,
    offset: u32,
) -> Result<Value> {
    if ![
        "all",
        "changed",
        "unchanged",
        "newly_observed",
        "no_longer_observed",
        "uncertain",
    ]
    .contains(&filter)
        || offset > 60000
    {
        return Err("Invalid COMC history selection.".into());
    }
    let mut stmt=db.prepare("SELECT json_object('id',id,'account',account_label,'state',state,'started_at',started_at,'finished_at',finished_at,'expected_count',expected_count,'pages',pages,'items',items,'coverage',coverage,'currency',currency,'currency_evidence',currency_evidence,'baseline_id',baseline_id,'message',message) FROM comc_collection_scans ORDER BY rowid DESC LIMIT 100").map_err(error)?;
    let scans = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(error)?
        .map(|r| {
            serde_json::from_str::<Value>(&r.map_err(error)?)
                .map_err(|_| "Invalid COMC scan.".into())
        })
        .collect::<Result<Vec<_>>>()?;
    let selected = selected.or_else(|| scans.first().and_then(|s| s["id"].as_str()));
    let Some(id) = selected else {
        return Ok(json!({"scans":scans,"rows":[],"total":0,"last_complete":null,"selected":null}));
    };
    if id.len() > 64 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Invalid scan ID.".into());
    }
    let complete=db.query_row("SELECT old.id FROM comc_collection_scans old JOIN comc_collection_scans selected ON selected.id=?1 WHERE old.state='complete' AND old.account_key=selected.account_key AND old.parser_version=selected.parser_version AND old.coverage=selected.coverage ORDER BY old.rowid DESC LIMIT 1",[id],|r|r.get::<_,String>(0)).optional().map_err(error)?;
    let selected_scan:Option<Value>=db.query_row("SELECT json_object('id',id,'account',account_label,'state',state,'started_at',started_at,'finished_at',finished_at,'expected_count',expected_count,'pages',pages,'items',items,'coverage',coverage,'currency',currency,'currency_evidence',currency_evidence,'baseline_id',baseline_id,'message',message) FROM comc_collection_scans WHERE id=?1",[id],|r|r.get::<_,String>(0)).optional().map_err(error)?.map(|s|serde_json::from_str(&s).map_err(|_|"Invalid COMC scan.")).transpose()?;
    let mut rows_stmt=db.prepare("SELECT data FROM comc_collection_changes WHERE scan_id=?1 AND (?2='all' OR kind=?2 OR (?2='uncertain' AND json_extract(data,'$.provisional')=1)) ORDER BY item_id LIMIT 100 OFFSET ?3").map_err(error)?;
    let mut rows = rows_stmt
        .query_map(params![id, filter, offset], |r| r.get::<_, String>(0))
        .map_err(error)?
        .map(|r| {
            serde_json::from_str::<Value>(&r.map_err(error)?)
                .map_err(|_| "Invalid COMC change.".into())
        })
        .collect::<Result<Vec<_>>>()?;
    let mut total:i64=db.query_row("SELECT count(*) FROM comc_collection_changes WHERE scan_id=?1 AND (?2='all' OR kind=?2 OR (?2='uncertain' AND json_extract(data,'$.provisional')=1))",params![id,filter],|r|r.get(0)).map_err(error)?;
    if total == 0 && filter == "all" {
        let mut stmt=db.prepare("SELECT data,observed_at FROM comc_collection_items WHERE scan_id=?1 ORDER BY item_id LIMIT 100 OFFSET ?2").map_err(error)?;
        for row in stmt
            .query_map(params![id, offset], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(error)?
        {
            let (data, observed) = row.map_err(error)?;
            rows.push(json!({"item":serde_json::from_str::<Value>(&data).map_err(|_|"Invalid COMC item.")?,"kind":"observed","provisional":true,"observed_at":observed}));
        }
        total = db
            .query_row(
                "SELECT count(*) FROM comc_collection_items WHERE scan_id=?1",
                [id],
                |r| r.get(0),
            )
            .map_err(error)?;
    }
    let counts:Value=db.query_row("SELECT json_object('changed',sum(kind='changed'),'unchanged',sum(kind='unchanged'),'newly_observed',sum(kind='newly_observed'),'no_longer_observed',sum(kind='no_longer_observed')) FROM comc_collection_changes WHERE scan_id=?1",[id],|r|r.get::<_,String>(0)).map_err(error).and_then(|s|serde_json::from_str(&s).map_err(|_|"Invalid COMC counts.".into()))?;
    Ok(
        json!({"scans":scans,"selected":selected_scan,"rows":rows,"total":total,"counts":counts,"last_complete":complete}),
    )
}
