use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, String>;
fn err(e: rusqlite::Error) -> String {
    format!("Collection database error: {e}")
}
pub fn initialize(db: &Connection) -> Result<()> {
    db.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(err)?;
    db.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)?;
    if version > 10 {
        return Err("Database is newer than this app. Use a newer version.".into());
    }
    if version == 0 {
        db.execute_batch(&format!(
            "BEGIN IMMEDIATE;{}COMMIT;",
            include_str!("../migrations/001.sql")
        ))
        .map_err(err)?;
    }
    if version < 2 {
        // File-backed databases get a consistent pre-migration backup before any
        // schema change. In-memory fixtures require no filesystem side effects.
        if let Some(path) = db.path().filter(|p| !p.is_empty()) {
            let original = std::path::Path::new(path);
            let backup_path = original.with_extension("pre-v2.sqlite3");
            if backup_path.exists() {
                return Err("Pre-v2 backup already exists. Preserve it elsewhere before retrying migration.".into());
            }
            db.backup(rusqlite::DatabaseName::Main, &backup_path, None)
                .map_err(err)?;
        }
        if let Err(error) = db.execute_batch(&format!(
            "BEGIN IMMEDIATE;{}COMMIT;",
            include_str!("../migrations/002.sql")
        )) {
            let _ = db.execute_batch("ROLLBACK;");
            return Err(err(error));
        }
    }
    if version < 3 {
        if let Some(path) = db.path().filter(|p| !p.is_empty()) {
            let backup_path = std::path::Path::new(path).with_extension("pre-v3.sqlite3");
            if backup_path.exists() {
                return Err("Pre-v3 backup already exists. Preserve it elsewhere before retrying migration.".into());
            }
            db.backup(rusqlite::DatabaseName::Main, &backup_path, None)
                .map_err(err)?;
        }
        if let Err(error) = db.execute_batch(&format!(
            "BEGIN IMMEDIATE;{}COMMIT;",
            include_str!("../migrations/003.sql")
        )) {
            let _ = db.execute_batch("ROLLBACK;");
            return Err(err(error));
        }
    }
    if version < 4 {
        if let Some(path) = db.path().filter(|p| !p.is_empty()) {
            let backup_path = std::path::Path::new(path).with_extension("pre-v4.sqlite3");
            if backup_path.exists() {
                return Err("Pre-v4 backup already exists. Preserve it elsewhere before retrying migration.".into());
            }
            db.backup(rusqlite::DatabaseName::Main, &backup_path, None)
                .map_err(err)?;
        }
        if let Err(error) = db.execute_batch(&format!(
            "BEGIN IMMEDIATE;{}COMMIT;",
            include_str!("../migrations/004.sql")
        )) {
            let _ = db.execute_batch("ROLLBACK;");
            return Err(err(error));
        }
    }
    if version < 5 {
        if let Some(path) = db.path().filter(|p| !p.is_empty()) {
            let backup_path = std::path::Path::new(path).with_extension("pre-v5.sqlite3");
            if backup_path.exists() {
                return Err("Pre-v5 backup already exists. Preserve it elsewhere before retrying migration.".into());
            }
            db.backup(rusqlite::DatabaseName::Main, &backup_path, None)
                .map_err(err)?;
        }
        // Both v4 shapes were used during development. Never assume that a
        // previously initialized database gained later edits to migration 004.
        let has_max_age: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('collection_images') WHERE name='max_age')",
            [], |r| r.get(0),
        ).map_err(err)?;
        let migration = if has_max_age {
            "PRAGMA user_version=5;"
        } else {
            include_str!("../migrations/005.sql")
        };
        if let Err(error) = db.execute_batch(&format!("BEGIN IMMEDIATE;{migration}COMMIT;")) {
            let _ = db.execute_batch("ROLLBACK;");
            return Err(err(error));
        }
    }
    if version < 6 {
        if let Some(path) = db.path().filter(|p| !p.is_empty()) {
            let backup_path = std::path::Path::new(path).with_extension("pre-v6.sqlite3");
            if backup_path.exists() {
                return Err("Pre-v6 backup already exists. Preserve it elsewhere before retrying migration.".into());
            }
            db.backup(rusqlite::DatabaseName::Main, &backup_path, None)
                .map_err(err)?;
        }
        if let Err(error) = db.execute_batch(&format!(
            "BEGIN IMMEDIATE;{}COMMIT;",
            include_str!("../migrations/006.sql")
        )) {
            let _ = db.execute_batch("ROLLBACK;");
            return Err(err(error));
        }
    }
    if version < 7 {
        if let Some(path) = db.path().filter(|p| !p.is_empty()) {
            let backup_path = std::path::Path::new(path).with_extension("pre-v7.sqlite3");
            if backup_path.exists() {
                return Err("Pre-v7 backup already exists. Preserve it elsewhere before retrying migration.".into());
            }
            db.backup(rusqlite::DatabaseName::Main, &backup_path, None)
                .map_err(err)?;
        }
        if let Err(error) = db.execute_batch(&format!(
            "BEGIN IMMEDIATE;{}COMMIT;",
            include_str!("../migrations/007.sql")
        )) {
            let _ = db.execute_batch("ROLLBACK;");
            return Err(err(error));
        }
    }
    if version < 8 {
        if let Some(path) = db.path().filter(|p| !p.is_empty()) {
            let backup_path = std::path::Path::new(path).with_extension("pre-v8.sqlite3");
            if backup_path.exists() {
                return Err("Pre-v8 backup already exists. Preserve it elsewhere before retrying migration.".into());
            }
            db.backup(rusqlite::DatabaseName::Main, &backup_path, None)
                .map_err(err)?;
        }
        if let Err(error) = db.execute_batch(&format!(
            "BEGIN IMMEDIATE;{}COMMIT;",
            include_str!("../migrations/008.sql")
        )) {
            let _ = db.execute_batch("ROLLBACK;");
            return Err(err(error));
        }
    }
    if version < 9 {
        if let Some(path) = db.path().filter(|p| !p.is_empty()) {
            let backup_path = std::path::Path::new(path).with_extension("pre-v9.sqlite3");
            if backup_path.exists() {
                return Err("Pre-v9 backup already exists. Preserve it elsewhere before retrying migration.".into());
            }
            db.backup(rusqlite::DatabaseName::Main, &backup_path, None)
                .map_err(err)?;
        }
        let tx = db.unchecked_transaction().map_err(err)?;
        tx.execute_batch(include_str!("../migrations/009.sql"))
            .map_err(err)?;
        crate::catalogue::sync(&tx)?;
        tx.commit().map_err(err)?;
    }
    if version < 10 {
        if let Some(path) = db.path().filter(|p| !p.is_empty()) {
            let backup_path = std::path::Path::new(path).with_extension("pre-v10.sqlite3");
            if backup_path.exists() {
                return Err("Pre-v10 backup already exists. Preserve it elsewhere before retrying migration.".into());
            }
            db.backup(rusqlite::DatabaseName::Main, &backup_path, None)
                .map_err(err)?;
        }
        let tx = db.unchecked_transaction().map_err(err)?;
        tx.execute_batch(include_str!("../migrations/010.sql"))
            .map_err(err)?;
        tx.commit().map_err(err)?;
    }
    Ok(())
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Card {
    pub player: String,
    pub team: String,
    pub season: String,
    pub manufacturer: String,
    pub brand: String,
    pub set_name: String,
    pub subset: String,
    pub card_number: String,
    pub parallel: String,
    pub rookie: bool,
    pub autograph: bool,
    pub memorabilia: bool,
    pub patch: bool,
    pub insert: bool,
    pub print_run: Option<i64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Position {
    pub card: Card,
    pub quantity: i64,
    pub serial: Option<i64>,
    pub grading_company: String,
    pub grade: String,
    pub condition: String,
    pub location: String,
    pub status: String,
    pub source: String,
    pub source_id: Option<String>,
    pub notes: String,
    pub sale_amount: Option<i64>,
    pub sale_currency: String,
}
impl Default for Position {
    fn default() -> Self {
        Self {
            card: Card::default(),
            quantity: 1,
            serial: None,
            grading_company: String::new(),
            grade: String::new(),
            condition: "raw".into(),
            location: "physical".into(),
            status: "owned".into(),
            source: "manual".into(),
            source_id: None,
            notes: String::new(),
            sale_amount: None,
            sale_currency: "CAD".into(),
        }
    }
}
fn normalize(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
fn key(card: &Card) -> Result<String> {
    let mut value = serde_json::to_value(card).map_err(|e| e.to_string())?;
    for v in value.as_object_mut().unwrap().values_mut() {
        if let Some(s) = v.as_str() {
            *v = json!(normalize(s));
        }
    }
    Ok(value.to_string())
}
pub fn validate(p: &Position) -> Result<()> {
    if [
        &p.card.player,
        &p.card.season,
        &p.card.set_name,
        &p.card.card_number,
    ]
    .iter()
    .any(|s| s.trim().is_empty())
    {
        return Err("Player, season, set and card number are required.".into());
    }
    if serde_json::to_string(p).unwrap().len() > 16000 {
        return Err("Card record exceeds 16 KB.".into());
    }
    if !(1..=100000).contains(&p.quantity) {
        return Err("Quantity must be 1–100000.".into());
    }
    if ![
        "physical",
        "upper_deck_epack",
        "comc",
        "pending_transfer",
        "shipped",
        "unknown",
        "other",
    ]
    .contains(&p.location.as_str())
        || !["owned", "listed", "sold"].contains(&p.status.as_str())
    {
        return Err("Invalid location or ownership status.".into());
    }
    if !["manual", "upper_deck_epack", "csv"].contains(&p.source.as_str()) {
        return Err("Unsupported inventory source.".into());
    }
    if p.card.print_run.is_some_and(|n| n < 1)
        || p.serial
            .is_some_and(|n| n < 1 || p.card.print_run.is_none_or(|d| n > d))
    {
        return Err("Serial must be within the declared print run.".into());
    }
    if (p.serial.is_some() || !p.grade.is_empty()) && p.quantity != 1 {
        return Err("Serialized or graded copies require quantity 1.".into());
    }
    if p.grade.is_empty() != p.grading_company.is_empty() {
        return Err("Provide both grading company and grade.".into());
    }
    if let Some(amount) = p.sale_amount {
        money(amount, &p.sale_currency)?;
        if p.status != "sold" {
            return Err("Realized proceeds require sold status.".into());
        }
    }
    Ok(())
}
pub fn money(amount: i64, currency: &str) -> Result<()> {
    if !(0..=1_000_000_000).contains(&amount) || !["CAD", "USD"].contains(&currency) {
        return Err("Use 0–1,000,000,000 integer cents and CAD or USD.".into());
    }
    Ok(())
}
pub fn save(db: &mut Connection, p: &Position, id: Option<i64>) -> Result<i64> {
    validate(p)?;
    let tx = db.transaction().map_err(err)?;
    let id = save_inner(&tx, p, id)?;
    tx.commit().map_err(err)?;
    Ok(id)
}
fn save_inner(db: &Connection, p: &Position, id: Option<i64>) -> Result<i64> {
    let identity_key = key(&p.card)?;
    db.execute(
        "INSERT OR IGNORE INTO identities(identity_key,data) VALUES(?1,?2)",
        params![identity_key, serde_json::to_string(&p.card).unwrap()],
    )
    .map_err(err)?;
    let identity_id: i64 = db
        .query_row(
            "SELECT id FROM identities WHERE identity_key=?1",
            [identity_key],
            |r| r.get(0),
        )
        .map_err(err)?;
    let data = serde_json::to_string(p).unwrap();
    let id = if let Some(id) = id {
        let old: String = db
            .query_row("SELECT data FROM positions WHERE id=?1", [id], |r| r.get(0))
            .map_err(err)?;
        let previous: Position = serde_json::from_str(&old).map_err(|e| e.to_string())?;
        if previous.source != p.source || previous.source_id != p.source_id {
            return Err("Import provenance cannot be changed.".into());
        }
        if key(&previous.card)? != key(&p.card)?
            || previous.grade != p.grade
            || previous.grading_company != p.grading_company
            || previous.condition != p.condition
            || previous.serial != p.serial
        {
            db.execute("UPDATE estimates SET valid=0 WHERE position_id=?1", [id])
                .map_err(err)?;
            db.execute(
                "UPDATE observations SET excluded=1 WHERE position_id=?1",
                [id],
            )
            .map_err(err)?;
        }
        db.execute(
            "UPDATE positions SET identity_id=?1,data=?2 WHERE id=?3",
            params![identity_id, data, id],
        )
        .map_err(err)?;
        id
    } else {
        db.execute(
            "INSERT INTO positions(identity_id,data,source,source_id) VALUES(?1,?2,?3,?4)",
            params![identity_id, data, p.source, p.source_id],
        )
        .map_err(err)?;
        db.last_insert_rowid()
    };
    db.execute(
        "INSERT INTO ownership_history(position_id,data) VALUES(?1,?2)",
        params![id, data],
    )
    .map_err(err)?;
    Ok(id)
}
#[derive(Serialize)]
pub struct ImportPreview {
    pub candidates: Vec<Position>,
    pub existing: usize,
}
#[derive(Deserialize)]
struct CsvRow {
    source_id: String,
    player: String,
    season: String,
    set_name: String,
    card_number: String,
    quantity: i64,
    #[serde(default)]
    team: String,
    #[serde(default)]
    parallel: String,
}
pub fn preview(db: &Connection, text: &str, source: &str) -> Result<ImportPreview> {
    if text.len() > 5_000_000 {
        return Err("CSV exceeds 5 MB. Split into batches.".into());
    }
    if !["upper_deck_epack", "csv"].contains(&source) {
        return Err("Unsupported file provider.".into());
    }
    let mut candidates = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut existing = 0;
    for (i, row) in csv::Reader::from_reader(text.trim_start_matches('\u{feff}').as_bytes())
        .deserialize::<CsvRow>()
        .enumerate()
    {
        let row = row.map_err(|e| format!("CSV row {}: {e}", i + 2))?;
        let source_id = row.source_id.trim().to_string();
        if source_id.is_empty() || !seen.insert(source_id.clone()) {
            return Err(format!(
                "Row {}: source_id must be nonempty and unique in this file.",
                i + 2
            ));
        }
        let p = Position {
            card: Card {
                player: row.player,
                season: row.season,
                set_name: row.set_name,
                card_number: row.card_number,
                team: row.team,
                parallel: row.parallel,
                ..Default::default()
            },
            quantity: row.quantity,
            source: source.into(),
            source_id: Some(source_id.clone()),
            location: if source == "upper_deck_epack" {
                source.into()
            } else {
                "physical".into()
            },
            ..Default::default()
        };
        validate(&p).map_err(|e| format!("Row {}: {e}", i + 2))?;
        if db
            .query_row(
                "SELECT id FROM positions WHERE source=?1 AND source_id=?2",
                params![source, source_id],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .map_err(err)?
            .is_some()
        {
            existing += 1;
        }
        candidates.push(p);
        if candidates.len() > 5000 {
            return Err("Maximum 5000 rows per batch.".into());
        }
    }
    if candidates.is_empty() {
        return Err("CSV contains no card rows.".into());
    }
    Ok(ImportPreview {
        candidates,
        existing,
    })
}
pub fn import(db: &mut Connection, text: &str, source: &str) -> Result<Value> {
    let preview = preview(db, text, source)?;
    let tx = db.transaction().map_err(err)?;
    let mut added = 0;
    let mut skipped = 0;
    for p in preview.candidates {
        let exists = tx
            .query_row(
                "SELECT id FROM positions WHERE source=?1 AND source_id=?2",
                params![p.source, p.source_id],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .map_err(err)?
            .is_some();
        if exists {
            skipped += 1;
        } else {
            save_inner(&tx, &p, None)?;
            added += 1;
        }
    }
    tx.execute(
        "INSERT INTO import_batches(source,added,skipped) VALUES(?1,?2,?3)",
        params![source, added, skipped],
    )
    .map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(json!({"added":added,"skipped":skipped}))
}
fn rows(db: &Connection, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Value>> {
    let mut statement = db.prepare(sql).map_err(err)?;
    let names = statement
        .column_names()
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    let mapped = statement
        .query_map(args, |row| {
            let mut out = serde_json::Map::new();
            for (i, name) in names.iter().enumerate() {
                use rusqlite::types::ValueRef;
                let v = match row.get_ref(i)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Real(n) => json!(n),
                    ValueRef::Text(s) => {
                        let text = String::from_utf8_lossy(s);
                        if name == "data" {
                            serde_json::from_str(&text).unwrap_or(json!(text))
                        } else {
                            json!(text)
                        }
                    }
                    _ => Value::Null,
                };
                out.insert(name.clone(), v);
            }
            Ok(Value::Object(out))
        })
        .map_err(err)?;
    mapped
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)
}
pub fn snapshot(db: &Connection, query: &str, location: &str, offset: i64) -> Result<Value> {
    let filter="FROM positions p WHERE (?1='' OR instr(lower(p.data),lower(?1))>0) AND (?2='' OR json_extract(p.data,'$.location')=?2)";
    let total: i64 = db
        .query_row(
            &format!("SELECT count(*) {filter}"),
            params![query, location],
            |r| r.get(0),
        )
        .map_err(err)?;
    let items=rows(db,&format!("SELECT p.id,p.data,(SELECT amount FROM estimates e WHERE e.position_id=p.id AND valid=1 ORDER BY CASE WHEN provenance='manual' THEN 0 ELSE 1 END,id DESC LIMIT 1) amount,(SELECT currency FROM estimates e WHERE e.position_id=p.id AND valid=1 ORDER BY CASE WHEN provenance='manual' THEN 0 ELSE 1 END,id DESC LIMIT 1) currency,(SELECT confidence FROM estimates e WHERE e.position_id=p.id AND valid=1 ORDER BY CASE WHEN provenance='manual' THEN 0 ELSE 1 END,id DESC LIMIT 1) confidence {filter} ORDER BY p.id DESC LIMIT 50 OFFSET ?3"),params![query,location,offset.max(0)])?;
    let totals=rows(db,"WITH latest AS (SELECT p.id,p.data,e.amount,e.currency,e.confidence FROM positions p LEFT JOIN estimates e ON e.id=(SELECT id FROM estimates WHERE position_id=p.id AND valid=1 ORDER BY CASE WHEN provenance='manual' THEN 0 ELSE 1 END,id DESC LIMIT 1)) SELECT currency,json_extract(data,'$.location') location,SUM(amount*json_extract(data,'$.quantity')) amount,COUNT(*) priced_positions FROM latest WHERE json_extract(data,'$.status')!='sold' AND amount IS NOT NULL GROUP BY currency,location",[])?;
    let proceeds=rows(db,"SELECT json_extract(data,'$.sale_currency') currency,SUM(json_extract(data,'$.sale_amount')) amount FROM positions WHERE json_extract(data,'$.status')='sold' AND json_extract(data,'$.sale_amount') IS NOT NULL GROUP BY currency",[])?;
    let counts=rows(db,"SELECT COUNT(*) positions,COALESCE(SUM(json_extract(data,'$.quantity')),0) cards,SUM(CASE WHEN NOT EXISTS(SELECT 1 FROM estimates WHERE position_id=p.id AND valid=1) AND json_extract(data,'$.status')!='sold' THEN 1 ELSE 0 END) unpriced FROM positions p",[])?;
    Ok(
        json!({"items":items,"total":total,"totals":totals,"proceeds":proceeds,"counts":counts,"runs":rows(db,"SELECT * FROM price_runs ORDER BY id DESC LIMIT 10",[])?,"providers":crate::pricing::statuses()}),
    )
}
pub fn detail(db: &Connection, id: i64) -> Result<Value> {
    Ok(
        json!({"observations":rows(db,"SELECT * FROM observations WHERE position_id=?1 ORDER BY id DESC",[id])?,"estimates":rows(db,"SELECT * FROM estimates WHERE position_id=?1 ORDER BY id DESC",[id])?,"history":rows(db,"SELECT * FROM ownership_history WHERE position_id=?1 ORDER BY id DESC",[id])?}),
    )
}
pub fn observation(
    db: &Connection,
    id: i64,
    observation: crate::pricing::Observation,
) -> Result<()> {
    let o = observation;
    money(o.amount, &o.currency)?;
    if !["ebay", "comc", "manual"].contains(&o.provider.as_str())
        || !["sold", "asking"].contains(&o.kind.as_str())
        || o.reference.trim().is_empty()
        || o.reference.len() > 2000
    {
        return Err("Provider, asking/sold kind and evidence reference are required.".into());
    }
    let valid_date: bool = db
        .query_row(
            "SELECT length(?1)=10 AND date(?1,'+0 days')=?1 AND ?1<=date('now')",
            [&o.observed_on],
            |r| r.get::<_, Option<bool>>(0),
        )
        .map_err(err)?
        .unwrap_or(false);
    if !valid_date {
        return Err("Use a real observation date YYYY-MM-DD, no later than today.".into());
    }
    db.execute("INSERT INTO observations(position_id,amount,currency,provider,kind,reference,observed_on,exact_match) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![id,o.amount,o.currency,o.provider,o.kind,o.reference,o.observed_on,o.exact_match]).map_err(err)?;
    Ok(())
}
pub fn override_value(db: &Connection, id: i64, amount: i64, currency: &str) -> Result<()> {
    money(amount, currency)?;
    db.execute("INSERT INTO estimates(position_id,amount,currency,confidence,provenance,evidence) VALUES(?1,?2,?3,'manual','manual','[]')",params![id,amount,currency]).map_err(err)?;
    Ok(())
}
pub fn invalidate(db: &mut Connection, kind: &str, id: i64) -> Result<()> {
    let tx = db.transaction().map_err(err)?;
    match kind {
        "observation" => {
            tx.execute("UPDATE observations SET excluded=1 WHERE id=?1", [id])
                .map_err(err)?;
            tx.execute("UPDATE estimates SET valid=0 WHERE provenance='algorithm' AND EXISTS(SELECT 1 FROM json_each(estimates.evidence) WHERE value=?1)",[id]).map_err(err)?;
        }
        "estimate" => {
            tx.execute("UPDATE estimates SET valid=0 WHERE id=?1", [id])
                .map_err(err)?;
        }
        _ => return Err("Unknown record type.".into()),
    }
    tx.commit().map_err(err)?;
    Ok(())
}
pub fn backup(db: &Connection, directory: &std::path::Path) -> Result<String> {
    let name = format!(
        "collection-backup-{}.sqlite3",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    );
    let path = directory.join(name);
    db.backup(rusqlite::DatabaseName::Main, &path, None)
        .map_err(err)?;
    Ok(path.to_string_lossy().into_owned())
}
