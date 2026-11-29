use crate::{epack::collection::Card, store, AppState};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use tauri::State;
type Result<T> = std::result::Result<T, String>;
fn error(e: rusqlite::Error) -> String {
    format!("Resale database error: {e}")
}
pub const ACCOUNT: &str = "holdings";
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Holding {
    pub id: Option<i64>,
    pub marketplace: String,
    pub item_id: String,
    pub card: store::Card,
    pub quantity: i64,
    pub serial: Option<i64>,
    pub grading_company: String,
    pub grade: String,
    pub condition: String,
    pub url: String,
    pub listing_status: String,
    pub asking_amount: Option<i64>,
    pub currency: String,
    pub acquisition_kind: String,
    pub acquisition_source: String,
    pub acquired_on: String,
    pub acquisition_unit_cost: Option<i64>,
    pub acquisition_currency: String,
    pub purchase_group: String,
    pub notes: String,
    #[serde(skip_deserializing)]
    pub source_values: BTreeMap<String, String>,
}
impl Default for Holding {
    fn default() -> Self {
        Self {
            id: None,
            marketplace: "comc".into(),
            item_id: String::new(),
            card: store::Card::default(),
            quantity: 1,
            serial: None,
            grading_company: String::new(),
            grade: String::new(),
            condition: "raw".into(),
            url: String::new(),
            listing_status: "unknown".into(),
            asking_amount: None,
            currency: "USD".into(),
            acquisition_kind: "existing_collection".into(),
            acquisition_source: String::new(),
            acquired_on: String::new(),
            acquisition_unit_cost: None,
            acquisition_currency: "USD".into(),
            purchase_group: String::new(),
            notes: String::new(),
            source_values: BTreeMap::new(),
        }
    }
}
fn load(db: &Connection, id: i64) -> Result<Holding> {
    let raw: String = db
        .query_row("SELECT data FROM resale_holdings WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .map_err(error)?;
    let mut value: Value = serde_json::from_str(&raw).map_err(|_| "Invalid saved holding")?;
    let sources = value
        .as_object_mut()
        .ok_or("Invalid saved holding")?
        .remove("source_values")
        .unwrap_or_else(|| json!({}));
    let mut h: Holding = serde_json::from_value(value).map_err(|_| "Invalid saved holding")?;
    h.source_values = serde_json::from_value(sources).unwrap_or_default();
    Ok(h)
}
fn market(value: &str) -> Result<()> {
    if !["comc", "authority"].contains(&value) {
        return Err("Choose COMC or Authority.".into());
    }
    Ok(())
}
fn date(db: &Connection, value: &str, required: bool) -> Result<()> {
    if value.is_empty() && !required {
        return Ok(());
    }
    let valid: bool = db
        .query_row(
            "SELECT length(?1)=10 AND date(?1,'+0 days')=?1 AND ?1<=date('now','localtime')",
            [value],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if !valid {
        return Err("Use a valid date no later than today (YYYY-MM-DD).".into());
    }
    Ok(())
}
fn text(value: &str, max: usize) -> Result<()> {
    if value.len() > max
        || value
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t')
    {
        return Err("Text is too long or contains control characters.".into());
    }
    Ok(())
}
fn validate(db: &Connection, h: &Holding) -> Result<()> {
    market(&h.marketplace)?;
    for v in [
        &h.item_id,
        &h.condition,
        &h.purchase_group,
        &h.grade,
        &h.grading_company,
    ] {
        text(v, 256)?;
    }
    text(&h.notes, 4000)?;
    text(&h.acquisition_source, 256)?;
    if !(0..=100000).contains(&h.quantity) {
        return Err("Available quantity must be 0–100000.".into());
    }
    if !["listed", "unlisted", "unknown"].contains(&h.listing_status.as_str()) {
        return Err("Invalid listing status.".into());
    }
    if !["existing_collection", "resale_purchase"].contains(&h.acquisition_kind.as_str()) {
        return Err("Invalid acquisition kind.".into());
    }
    let p = store::Position {
        card: h.card.clone(),
        quantity: h.quantity.max(1),
        serial: h.serial,
        grade: h.grade.clone(),
        grading_company: h.grading_company.clone(),
        condition: h.condition.clone(),
        ..Default::default()
    };
    store::validate(&p)?;
    store::money(h.asking_amount.unwrap_or(0), &h.currency)?;
    store::money(
        h.acquisition_unit_cost.unwrap_or(0),
        &h.acquisition_currency,
    )?;
    date(db, &h.acquired_on, false)?;
    if !h.url.is_empty() {
        let u = reqwest::Url::parse(&h.url).map_err(|_| "Invalid inventory URL")?;
        let hosts = if h.marketplace == "comc" {
            vec!["www.comc.com", "comc.com"]
        } else {
            vec!["www.theauthority.com", "theauthority.com"]
        };
        if h.url.len() > 2048
            || u.scheme() != "https"
            || !hosts.contains(&u.host_str().unwrap_or(""))
            || !u.username().is_empty()
            || u.password().is_some()
            || u.port_or_known_default() != Some(443)
            || u.query().is_some()
            || u.fragment().is_some()
        {
            return Err("Use a clean HTTPS inventory link from the selected marketplace, without query parameters.".into());
        }
    }
    Ok(())
}
fn history(db: &Connection, entity: &str, id: i64, data: &Value) -> Result<()> {
    db.execute(
        "INSERT INTO resale_history(entity,entity_id,data) VALUES(?1,?2,?3)",
        params![entity, id, data.to_string()],
    )
    .map_err(error)?;
    Ok(())
}
fn target(h: &Holding, revision: i64) -> String {
    format!("{}-{revision}", h.id.unwrap_or(0))
}
fn research_card(h: &Holding, template: String) -> Card {
    Card {
        template_id: template,
        card_template_id: None,
        product_id: None,
        display_name: Some(h.card.player.clone()),
        display_details: Some(format!(
            "{} {} {} {}",
            h.card.season, h.card.brand, h.card.set_name, h.card.subset
        )),
        player_name: Some(h.card.player.clone()),
        insert_name: Some(
            format!(
                "{} {} {} {} {}",
                h.card.parallel,
                h.card
                    .print_run
                    .map(|n| format!("/{n}"))
                    .unwrap_or_default(),
                if h.condition.eq_ignore_ascii_case("raw") {
                    ""
                } else {
                    &h.condition
                },
                h.grading_company,
                h.grade
            )
            .trim()
            .into(),
        ),
        card_number: Some(h.card.card_number.clone()),
        team: Some(h.card.team.clone()),
        team_city: None,
        owned: h.quantity as u64,
        front_image_url: None,
        back_image_url: None,
        image_warning: false,
        raw: json!({}),
    }
}
fn save(db: &Connection, mut h: Holding) -> Result<Holding> {
    validate(db, &h)?;
    let mut revision = 1;
    if let Some(id) = h.id {
        let old = load(db, id)?;
        if old.marketplace != h.marketplace
            || (old.item_id != h.item_id
                && !(old.item_id.starts_with("local-")
                    && old.source_values.is_empty()
                    && !h.item_id.is_empty()))
        {
            return Err(
                "Marketplace and matched item ID are immutable. Only a manual local ID can be linked to a marketplace ID."
                    .into(),
            );
        }
        revision = db
            .query_row(
                "SELECT revision FROM resale_holdings WHERE id=?1",
                [id],
                |r| r.get(0),
            )
            .map_err(error)?;
        if serde_json::to_value(&old.card).unwrap() != serde_json::to_value(&h.card).unwrap()
            || old.condition != h.condition
            || old.grade != h.grade
            || old.grading_company != h.grading_company
            || old.serial != h.serial
        {
            revision += 1;
        }
    }
    let identity = serde_json::to_value(&h.card).unwrap();
    let key = identity
        .to_string()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    db.execute(
        "INSERT OR IGNORE INTO identities(identity_key,data) VALUES(?1,?2)",
        params![format!("resale:{key}"), identity.to_string()],
    )
    .map_err(error)?;
    let identity_id: i64 = db
        .query_row(
            "SELECT id FROM identities WHERE identity_key=?1",
            [format!("resale:{key}")],
            |r| r.get(0),
        )
        .map_err(error)?;
    if h.item_id.is_empty() {
        h.item_id = db
            .query_row("SELECT 'local-'||lower(hex(randomblob(16)))", [], |r| {
                r.get(0)
            })
            .map_err(error)?;
    }
    if let Some(id) = h.id {
        db.execute(
            "UPDATE resale_holdings SET identity_id=?2,data=?3,revision=?4,item_id=?5 WHERE id=?1",
            params![
                id,
                identity_id,
                serde_json::to_string(&h).unwrap(),
                revision,
                h.item_id
            ],
        )
        .map_err(error)?;
    } else {
        db.execute(
            "INSERT INTO resale_holdings(identity_id,marketplace,item_id,data) VALUES(?1,?2,?3,?4)",
            params![
                identity_id,
                h.marketplace,
                h.item_id,
                serde_json::to_string(&h).unwrap()
            ],
        )
        .map_err(error)?;
        h.id = Some(db.last_insert_rowid());
        db.execute(
            "UPDATE resale_holdings SET data=?2 WHERE id=?1",
            params![h.id, serde_json::to_string(&h).unwrap()],
        )
        .map_err(error)?;
    }
    let card = research_card(&h, target(&h, revision));
    db.execute("INSERT INTO research_targets(account_key,template_id,record_json) VALUES(?1,?2,?3) ON CONFLICT(account_key,template_id) DO UPDATE SET record_json=excluded.record_json",params![ACCOUNT,card.template_id,serde_json::to_string(&card).unwrap()]).map_err(error)?;
    history(
        db,
        "holding",
        h.id.unwrap(),
        &serde_json::to_value(&h).unwrap(),
    )?;
    Ok(h)
}
#[tauri::command]
pub fn resale_save_holding(state: State<AppState>, mut holding: Holding) -> Result<Holding> {
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    if let Some(id) = holding.id {
        holding.source_values = load(&db, id)?.source_values;
    }
    let tx = db.transaction().map_err(error)?;
    let h = save(&tx, holding)?;
    tx.execute(
        "UPDATE resale_holdings SET missing_since=NULL,reconciled_at=CURRENT_TIMESTAMP WHERE id=?1",
        [h.id],
    )
    .map_err(error)?;
    tx.commit().map_err(error)?;
    Ok(h)
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportRequest {
    pub text: String,
    pub marketplace: String,
    pub complete: bool,
    pub mapping: BTreeMap<String, String>,
}
const FIELDS: &[&str] = &[
    "marketplace",
    "item_id",
    "player",
    "season",
    "manufacturer",
    "brand",
    "set_name",
    "subset",
    "card_number",
    "parallel",
    "print_run",
    "rookie",
    "autograph",
    "memorabilia",
    "patch",
    "insert",
    "quantity",
    "serial",
    "grading_company",
    "grade",
    "condition",
    "url",
    "listing_status",
    "asking_amount",
    "currency",
    "acquisition_kind",
    "acquisition_source",
    "acquired_on",
    "acquisition_unit_cost",
    "acquisition_currency",
    "purchase_group",
    "notes",
];
fn fingerprint(db: &Connection, request: &ImportRequest) -> Result<String> {
    let rows = list_holdings(db)?;
    Ok(format!(
        "{:x}",
        Sha256::digest(format!("{}{}", serde_json::to_string(request).unwrap(), rows).as_bytes())
    ))
}
fn import_rows(db: &Connection, request: &ImportRequest) -> Result<Value> {
    market(&request.marketplace)?;
    if request.text.len() > 5_000_000 {
        return Err("CSV exceeds 5 MB.".into());
    }
    if request
        .mapping
        .keys()
        .any(|k| !FIELDS.contains(&k.as_str()))
    {
        return Err("Unsupported mapped field.".into());
    }
    let mut reader =
        csv::Reader::from_reader(request.text.trim_start_matches('\u{feff}').as_bytes());
    let headers = reader.headers().map_err(|_| "Invalid CSV headers")?.clone();
    if headers.iter().collect::<HashSet<_>>().len() != headers.len() {
        return Err("CSV headers must be unique.".into());
    }
    if request
        .mapping
        .values()
        .any(|v| !headers.iter().any(|h| h == v))
    {
        return Err("Mapped column is missing.".into());
    }
    let mut candidates = Vec::new();
    let mut errors = Vec::new();
    let mut seen = HashSet::new();
    let (mut added, mut changed, mut unchanged) = (0, 0, 0);
    for (index, row) in reader.records().enumerate() {
        if index >= 5000 {
            return Err("Maximum 5000 rows per import.".into());
        }
        let result = (|| -> Result<(Holding, Value)> {
            let row = row.map_err(|_| "Invalid CSV row")?;
            let mut values = BTreeMap::new();
            for field in FIELDS {
                let header = request
                    .mapping
                    .get(*field)
                    .map(String::as_str)
                    .unwrap_or(field);
                if let Some(i) = headers.iter().position(|h| h == header) {
                    let v = row.get(i).unwrap_or("").trim();
                    if !v.is_empty() {
                        values.insert(field.to_string(), v.to_string());
                    }
                }
            }
            if values
                .get("marketplace")
                .is_some_and(|v| v != &request.marketplace)
            {
                return Err("Row marketplace differs from selected import marketplace.".into());
            }
            let item = values
                .get("item_id")
                .filter(|v| !v.is_empty())
                .ok_or("Each imported row needs a stable marketplace item_id.")?
                .clone();
            if !seen.insert(item.clone()) {
                return Err("Duplicate item_id within import.".into());
            }
            let old_id: Option<i64> = db
                .query_row(
                    "SELECT id FROM resale_holdings WHERE marketplace=?1 AND item_id=?2",
                    params![request.marketplace, item],
                    |r| r.get(0),
                )
                .optional()
                .map_err(error)?;
            let old = old_id.map(|id| load(db, id)).transpose()?;
            let mut h = old.clone().unwrap_or_else(|| Holding {
                marketplace: request.marketplace.clone(),
                item_id: item,
                ..Default::default()
            });
            let mut patch = serde_json::to_value(&h).unwrap();
            for (k, v) in &values {
                if k == "marketplace" || k == "item_id" || h.source_values.get(k) == Some(v) {
                    continue;
                }
                let card_field = [
                    "player",
                    "season",
                    "manufacturer",
                    "brand",
                    "set_name",
                    "subset",
                    "card_number",
                    "parallel",
                    "print_run",
                    "rookie",
                    "autograph",
                    "memorabilia",
                    "patch",
                    "insert",
                ]
                .contains(&k.as_str());
                let value = if ["asking_amount", "acquisition_unit_cost"].contains(&k.as_str()) {
                    json!(crate::market::cents(v)
                        .filter(|n| *n <= 1_000_000_000)
                        .ok_or("Invalid decimal money amount")?)
                } else if ["quantity", "serial", "print_run"].contains(&k.as_str()) {
                    json!(v.parse::<i64>().map_err(|_| "Invalid whole number")?)
                } else if ["rookie", "autograph", "memorabilia", "patch", "insert"]
                    .contains(&k.as_str())
                {
                    json!(match v.as_str() {
                        "true" | "1" => true,
                        "false" | "0" => false,
                        _ => return Err("Boolean fields require true/false or 1/0.".into()),
                    })
                } else {
                    json!(v)
                };
                if card_field {
                    patch["card"][k] = value;
                } else {
                    patch[k] = value;
                }
            }
            patch.as_object_mut().unwrap().remove("source_values");
            let mut updated: Holding =
                serde_json::from_value(patch).map_err(|_| "Invalid mapped values")?;
            updated.source_values = h.source_values.clone();
            updated.source_values.extend(values.clone());
            validate(db, &updated)?;
            let status = if let Some(previous) = old {
                if serde_json::to_value(&previous).unwrap()
                    == serde_json::to_value(&updated).unwrap()
                {
                    unchanged += 1;
                    "unchanged"
                } else {
                    changed += 1;
                    "changed"
                }
            } else {
                added += 1;
                "new"
            };
            h = updated;
            Ok((
                h,
                json!({"row":index+2,"status":status,"source_values":values}),
            ))
        })();
        match result {
            Ok((h, meta)) => candidates.push(json!({"holding":h,"meta":meta})),
            Err(e) => errors.push(json!({"row":index+2,"message":e})),
        }
    }
    if candidates.is_empty() && errors.is_empty() {
        return Err("CSV has no data rows.".into());
    }
    let missing = if request.complete {
        list_holdings(db)?
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| {
                v["marketplace"] == request.marketplace
                    && v["quantity"].as_i64().unwrap_or(0) > 0
                    && !seen.contains(v["item_id"].as_str().unwrap_or(""))
            })
            .map(|v| v["id"].clone())
            .collect::<Vec<_>>()
    } else {
        vec![]
    };
    Ok(
        json!({"headers":headers.iter().collect::<Vec<_>>(),"candidates":candidates,"errors":errors,"new":added,"changed":changed,"unchanged":unchanged,"missing":missing,"fingerprint":fingerprint(db,request)?}),
    )
}
#[tauri::command]
pub fn resale_import_preview(state: State<AppState>, request: ImportRequest) -> Result<Value> {
    import_rows(
        &*state.db.try_lock().map_err(|_| "Collection busy")?,
        &request,
    )
}
#[tauri::command]
pub fn resale_import_commit(
    state: State<AppState>,
    request: ImportRequest,
    fingerprint: String,
) -> Result<Value> {
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let tx = db.transaction().map_err(error)?;
    let preview = import_rows(&tx, &request)?;
    if preview["fingerprint"] != fingerprint {
        return Err("Inventory changed after preview. Preview again before committing.".into());
    }
    if !preview["errors"].as_array().unwrap().is_empty() {
        return Err("Resolve all import errors first.".into());
    }
    for row in preview["candidates"].as_array().unwrap() {
        let mut value = row["holding"].clone();
        let sources = value
            .as_object_mut()
            .unwrap()
            .remove("source_values")
            .unwrap();
        let mut h: Holding = serde_json::from_value(value).map_err(|_| "Invalid holding")?;
        h.source_values = serde_json::from_value(sources).map_err(|_| "Invalid source")?;
        if row["meta"]["status"] != "unchanged" {
            let saved = save(&tx, h)?;
            tx.execute("UPDATE resale_holdings SET missing_since=NULL,reconciled_at=CURRENT_TIMESTAMP WHERE id=?1", [saved.id]).map_err(error)?;
        } else {
            tx.execute("UPDATE resale_holdings SET missing_since=NULL,reconciled_at=CURRENT_TIMESTAMP WHERE id=?1",[h.id]).map_err(error)?;
        }
    }
    for id in preview["missing"].as_array().unwrap() {
        let id = id.as_i64().ok_or("Invalid ID")?;
        tx.execute("UPDATE resale_holdings SET missing_since=COALESCE(missing_since,CURRENT_TIMESTAMP),reconciled_at=CURRENT_TIMESTAMP WHERE id=?1",[id]).map_err(error)?;
        history(
            &tx,
            "reconciliation",
            id,
            &json!({"status":"missing; review required"}),
        )?;
    }
    let sources = preview["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["meta"].clone())
        .collect::<Vec<_>>();
    tx.execute(
        "INSERT INTO resale_imports(marketplace,complete,source_json) VALUES(?1,?2,?3)",
        params![
            request.marketplace,
            request.complete,
            json!(sources).to_string()
        ],
    )
    .map_err(error)?;
    tx.commit().map_err(error)?;
    Ok(preview)
}
fn list_holdings(db: &Connection) -> Result<Value> {
    let mut stmt=db.prepare("SELECT data,missing_since,reconciled_at,revision FROM resale_holdings ORDER BY id DESC").map_err(error)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?;
    let mut out = Vec::new();
    for (raw, missing, reconciled, revision) in rows {
        let mut v: Value = serde_json::from_str(&raw).map_err(|_| "Invalid holding")?;
        v["missing_since"] = json!(missing);
        v["reconciled_at"] = json!(reconciled);
        v["research_template"] = json!(format!("{}-{revision}", v["id"]));
        out.push(v);
    }
    Ok(json!(out))
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Charge {
    pub label: String,
    pub amount: i64,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Event {
    pub id: Option<i64>,
    pub holding_id: Option<i64>,
    pub kind: String,
    pub marketplace: String,
    pub reference: String,
    pub occurred_on: String,
    pub status: String,
    pub amount: Option<i64>,
    pub currency: String,
    pub quantity: i64,
    pub charges: Vec<Charge>,
    pub received_on: String,
    pub received_amount: Option<i64>,
    pub received_currency: String,
    pub cad_rate: Option<f64>,
    pub rate_on: String,
    pub actual_cad: Option<i64>,
    pub balance_available: Option<i64>,
    pub balance_withdrawable: Option<i64>,
    pub hold_verified: bool,
    pub hold_start: String,
    pub hold_days: Option<i64>,
    pub hold_rule: String,
    pub notes: String,
}
fn event_rows(db: &Connection) -> Result<Vec<Event>> {
    let mut s = db
        .prepare("SELECT data FROM resale_events ORDER BY id DESC")
        .map_err(error)?;
    let rows = s
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?;
    rows.into_iter()
        .map(|s| serde_json::from_str(&s).map_err(|_| "Invalid event".into()))
        .collect()
}
fn fees(e: &Event) -> i64 {
    e.charges.iter().map(|c| c.amount).sum()
}
fn event_value(db: &Connection, e: &Event) -> Result<Value> {
    let mut v = serde_json::to_value(e).unwrap();
    let net = e.amount.map(|n| n - fees(e));
    v["net"] = json!(net);
    let cad = e.actual_cad.or_else(|| {
        if e.currency == "CAD" {
            net
        } else {
            e.cad_rate
                .and_then(|rate| net.map(|n| (n as f64 * rate).round() as i64))
        }
    });
    v["cad_equivalent"] = json!(cad);
    v["cad_basis"] = json!(if e.actual_cad.is_some() {
        "actual"
    } else if e.cad_rate.is_some() {
        "estimated"
    } else {
        "original currency"
    });
    let mut profit = None;
    if let Some(id) = e.holding_id {
        let h = load(db, id)?;
        v["holding_name"] = json!(format!(
            "{} {} #{} {}",
            h.card.player, h.card.set_name, h.card.card_number, h.card.parallel
        ));
        v["acquisition_kind"] = json!(h.acquisition_kind);
        if e.kind == "sale" && h.acquisition_currency == e.currency {
            profit = h
                .acquisition_unit_cost
                .and_then(|cost| net.map(|n| n - cost * e.quantity));
        }
    }
    v["profit"] = json!(profit);
    let available: Option<String> = if e.kind == "balance"
        && e.hold_verified
        && !e.hold_start.is_empty()
        && !e.hold_rule.trim().is_empty()
    {
        db.query_row(
            "SELECT date(?1,'+'||?2||' days')",
            params![e.hold_start, e.hold_days],
            |r| r.get(0),
        )
        .map_err(error)?
    } else {
        None
    };
    v["estimated_available_on"] = json!(available);
    Ok(v)
}
fn save_event(db: &Connection, mut e: Event) -> Result<Event> {
    market(&e.marketplace)?;
    text(&e.reference, 256)?;
    text(&e.notes, 4000)?;
    text(&e.hold_rule, 1000)?;
    if !["listing", "offer", "sale", "withdrawal", "balance"].contains(&e.kind.as_str()) {
        return Err("Invalid activity type.".into());
    }
    date(db, &e.occurred_on, true)?;
    date(db, &e.received_on, false)?;
    date(db, &e.rate_on, e.cad_rate.is_some())?;
    date(db, &e.hold_start, false)?;
    for amount in [
        e.amount,
        e.received_amount,
        e.actual_cad,
        e.balance_available,
        e.balance_withdrawable,
    ]
    .into_iter()
    .flatten()
    {
        store::money(amount, &e.currency)?;
    }
    if !["USD", "CAD"].contains(&e.currency.as_str()) || e.charges.len() > 30 {
        return Err("Invalid currency or too many charges.".into());
    }
    for c in &e.charges {
        text(&c.label, 128)?;
        if c.label.trim().is_empty() {
            return Err("Name each charge.".into());
        }
        store::money(c.amount, &e.currency)?;
    }
    if e.cad_rate
        .is_some_and(|n| !n.is_finite() || n <= 0.0 || n > 100.0)
    {
        return Err("Invalid CAD exchange rate.".into());
    }
    if e.hold_days.is_some_and(|n| !(0..=3650).contains(&n)) {
        return Err("Hold days must be 0–3650.".into());
    }
    if e.hold_verified
        && (e.hold_start.is_empty() || e.hold_days.is_none() || e.hold_rule.trim().is_empty())
    {
        return Err(
            "A verified hold requires its start date, number of days and applicable rule.".into(),
        );
    }
    if e.hold_start > e.occurred_on && !e.hold_start.is_empty() {
        return Err("Hold start cannot follow the balance observation.".into());
    }
    if e.balance_withdrawable
        .zip(e.amount)
        .is_some_and(|(a, b)| a > b)
        || e.balance_available
            .zip(e.amount)
            .is_some_and(|(a, b)| a > b)
    {
        return Err("Available and withdrawable balances cannot exceed the observed total.".into());
    }
    let all = event_rows(db)?;
    let previous = if let Some(id) = e.id {
        Some(
            all.iter()
                .find(|v| v.id == Some(id))
                .cloned()
                .ok_or("Activity not found")?,
        )
    } else {
        None
    };
    if previous.as_ref().is_some_and(|p| {
        p.kind != e.kind || p.holding_id != e.holding_id || p.marketplace != e.marketplace
    }) {
        return Err("An activity's kind, holding and marketplace cannot be changed.".into());
    }
    let status_ok = match e.kind.as_str() {
        "listing" => ["listed", "unlisted", "ended"].contains(&e.status.as_str()),
        "offer" => ["pending", "accepted", "declined", "expired"].contains(&e.status.as_str()),
        "sale" => ["completed", "void"].contains(&e.status.as_str()),
        "withdrawal" => ["requested", "received", "cancelled"].contains(&e.status.as_str()),
        "balance" => e.status == "observed",
        _ => false,
    };
    if !status_ok {
        return Err("Invalid activity status.".into());
    }
    if e.amount.is_none() {
        return Err("Enter an amount (zero is allowed).".into());
    }
    if fees(&e) > e.amount.unwrap_or(0) {
        return Err("Charges cannot exceed the amount.".into());
    }
    if e.kind == "withdrawal" && e.status == "received" {
        date(db, &e.received_on, true)?;
        if e.received_on < e.occurred_on || e.received_amount.is_none() {
            return Err(
                "Received withdrawals need an amount and a receipt date on or after the request."
                    .into(),
            );
        }
        store::money(e.received_amount.unwrap_or(0), &e.received_currency)?;
        if e.received_currency == "CAD" {
            e.actual_cad = e.received_amount;
        }
    }
    if ["listing", "offer", "sale"].contains(&e.kind.as_str()) {
        let mut h = load(db, e.holding_id.ok_or("Choose a holding")?)?;
        if h.marketplace != e.marketplace {
            return Err("Activity marketplace differs from holding.".into());
        }
        if e.kind == "sale" {
            if !(1..=100000).contains(&e.quantity) {
                return Err("Sale quantity must be 1–100000.".into());
            }
            let old_quantity = previous
                .as_ref()
                .filter(|p| p.status == "completed")
                .map(|p| p.quantity)
                .unwrap_or(0);
            let new_quantity = if e.status == "completed" {
                e.quantity
            } else {
                0
            };
            h.quantity = h
                .quantity
                .checked_add(old_quantity)
                .and_then(|n| n.checked_sub(new_quantity))
                .ok_or("Invalid sale quantity")?;
            if h.quantity < 0 {
                return Err("Sale exceeds available quantity.".into());
            }
            save(db, h)?;
        } else if e.kind == "listing" {
            let newer_listing = all.iter().any(|v| {
                v.kind == "listing"
                    && v.holding_id == e.holding_id
                    && v.id != e.id
                    && (v.occurred_on > e.occurred_on
                        || (v.occurred_on == e.occurred_on && e.id.is_some() && v.id > e.id))
            });
            if !newer_listing {
                h.listing_status = if e.status == "listed" {
                    "listed"
                } else {
                    "unlisted"
                }
                .into();
                h.asking_amount = if e.status == "listed" { e.amount } else { None };
                h.currency = e.currency.clone();
                save(db, h)?;
            }
        }
    } else if e.holding_id.is_some() {
        return Err("Account activity must not reference a holding.".into());
    }
    if let Some(id) = e.id {
        db.execute("UPDATE resale_events SET reference=?2,data=?3,updated_at=CURRENT_TIMESTAMP WHERE id=?1",params![id,e.reference,serde_json::to_string(&e).unwrap()]).map_err(error)?;
    } else {
        db.execute("INSERT INTO resale_events(holding_id,kind,marketplace,reference,data) VALUES(?1,?2,?3,?4,?5)",params![e.holding_id,e.kind,e.marketplace,e.reference,serde_json::to_string(&e).unwrap()]).map_err(error)?;
        e.id = Some(db.last_insert_rowid());
        db.execute(
            "UPDATE resale_events SET data=?2 WHERE id=?1",
            params![e.id, serde_json::to_string(&e).unwrap()],
        )
        .map_err(error)?;
    }
    history(
        db,
        "activity",
        e.id.unwrap(),
        &serde_json::to_value(&e).unwrap(),
    )?;
    Ok(e)
}
#[tauri::command]
pub fn resale_save_event(state: State<AppState>, event: Event) -> Result<Value> {
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let tx = db.transaction().map_err(error)?;
    let e = save_event(&tx, event)?;
    crate::catalogue::sync(&tx)?;
    let value = event_value(&tx, &e)?;
    tx.commit().map_err(error)?;
    Ok(value)
}
#[tauri::command]
pub fn resale_snapshot(state: State<AppState>) -> Result<Value> {
    let db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let events = event_rows(&db)?
        .iter()
        .map(|e| event_value(&db, e))
        .collect::<Result<Vec<_>>>()?;
    let mut summaries = BTreeMap::<String, Value>::new();
    for e in &events {
        if !["sale", "withdrawal"].contains(&e["kind"].as_str().unwrap_or("")) {
            continue;
        }
        let purpose = e["acquisition_kind"]
            .as_str()
            .unwrap_or("account_withdrawals");
        let key = format!(
            "{} {} {}",
            purpose,
            e["marketplace"].as_str().unwrap_or(""),
            e["currency"].as_str().unwrap_or("")
        );
        let summary=summaries.entry(key).or_insert(json!({"acquisition_kind":purpose,"marketplace":e["marketplace"],"currency":e["currency"],"gross":0,"fees":0,"net":0,"profit_known":0,"known_cost_sales":0,"unknown_cost_sales":0,"withdrawal_charges":0,"cash_received":0}));
        if e["kind"] == "sale" && e["status"] == "completed" {
            for (key, value) in [
                ("gross", e["amount"].as_i64().unwrap_or(0)),
                (
                    "fees",
                    e["amount"].as_i64().unwrap_or(0) - e["net"].as_i64().unwrap_or(0),
                ),
                ("net", e["net"].as_i64().unwrap_or(0)),
                ("profit_known", e["profit"].as_i64().unwrap_or(0)),
                ("known_cost_sales", i64::from(!e["profit"].is_null())),
                ("unknown_cost_sales", i64::from(e["profit"].is_null())),
            ] {
                summary[key] = json!(summary[key].as_i64().unwrap_or(0) + value);
            }
        }
        if e["kind"] == "withdrawal" && e["status"] != "cancelled" {
            let cost = e["charges"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|c| c["amount"].as_i64())
                .sum::<i64>();
            summary["withdrawal_charges"] =
                json!(summary["withdrawal_charges"].as_i64().unwrap_or(0) + cost);
            if e["status"] == "received" && e["received_currency"] == e["currency"] {
                summary["cash_received"] = json!(
                    summary["cash_received"].as_i64().unwrap_or(0)
                        + e["received_amount"].as_i64().unwrap_or(0)
                );
            }
        }
    }
    Ok(
        json!({"holdings":list_holdings(&db)?,"events":events,"summaries":summaries.values().collect::<Vec<_>>()}),
    )
}
#[tauri::command]
pub fn resale_detail(state: State<AppState>, id: i64) -> Result<Value> {
    let db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let h = load(&db, id)?;
    let mut stmt=db.prepare("SELECT entity,data,recorded_at FROM resale_history WHERE (entity IN ('holding','reconciliation') AND entity_id=?1) OR (entity='activity' AND entity_id IN (SELECT id FROM resale_events WHERE holding_id=?1)) ORDER BY id DESC").map_err(error)?;
    let history=stmt.query_map([id],|r|Ok(json!({"entity":r.get::<_,String>(0)?,"data":serde_json::from_str::<Value>(&r.get::<_,String>(1)?).unwrap_or(Value::Null),"recorded_at":r.get::<_,String>(2)?}))).map_err(error)?.collect::<std::result::Result<Vec<_>,_>>().map_err(error)?;
    let mut s=db.prepare("SELECT l.account_key,l.template_id,c.record_json FROM resale_research_links l JOIN collection_cards c USING(account_key,template_id) WHERE holding_id=?1").map_err(error)?;
    let links=s.query_map([id],|r|Ok(json!({"account":r.get::<_,String>(0)?,"template":r.get::<_,String>(1)?,"card":serde_json::from_str::<Value>(&r.get::<_,String>(2)?).unwrap_or(Value::Null)}))).map_err(error)?.collect::<std::result::Result<Vec<_>,_>>().map_err(error)?;
    let rev = db
        .query_row(
            "SELECT revision FROM resale_holdings WHERE id=?1",
            [id],
            |r| r.get(0),
        )
        .map_err(error)?;
    let mut versions_stmt=db.prepare("SELECT record_json FROM research_targets WHERE account_key='holdings' AND template_id LIKE ?1 AND template_id<>?2 ORDER BY template_id").map_err(error)?;
    let versions = versions_stmt
        .query_map(params![format!("{id}-%"), target(&h, rev)], |r| {
            r.get::<_, String>(0)
        })
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?
        .into_iter()
        .map(|raw| {
            serde_json::from_str::<Value>(&raw)
                .map_err(|_| "Invalid saved research identity".to_owned())
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(
        json!({"holding":h,"history":history,"links":links,"research_versions":versions,"research_card":research_card(&h,target(&h,rev))}),
    )
}
#[tauri::command]
pub fn resale_link_history(
    state: State<AppState>,
    id: i64,
    account: String,
    template: String,
    confirmed: bool,
) -> Result<()> {
    if !confirmed
        || !crate::epack::collection::valid_account(&account)
        || !crate::epack::collection::valid_id(&template)
    {
        return Err("Confirm the exact historical card match.".into());
    }
    let db = state.db.try_lock().map_err(|_| "Collection busy")?;
    load(&db, id)?;
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM collection_cards WHERE account_key=?1 AND template_id=?2)",
            params![account, template],
            |r| r.get(0),
        )
        .map_err(error)?;
    if !exists {
        return Err("Historical card not found.".into());
    }
    db.execute("INSERT OR IGNORE INTO resale_research_links(holding_id,account_key,template_id) VALUES(?1,?2,?3)",params![id,account,template]).map_err(error)?;
    history(
        &db,
        "holding",
        id,
        &json!({"historical_link":{ "account":account,"template":template }}),
    )?;
    Ok(())
}

#[tauri::command]
pub fn resale_history_candidates(state: State<AppState>, query: String) -> Result<Value> {
    text(&query, 256)?;
    let db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let mut stmt=db.prepare("SELECT account_key,template_id,record_json FROM collection_cards WHERE record_json LIKE ?1 ESCAPE '!' ORDER BY last_seen_at DESC LIMIT 100").map_err(error)?;
    let pattern = format!(
        "%{}%",
        query
            .replace('!', "!!")
            .replace('%', "!%")
            .replace('_', "!_")
    );
    let rows=stmt.query_map([pattern],|r|Ok(json!({"account":r.get::<_,String>(0)?,"template":r.get::<_,String>(1)?,"card":serde_json::from_str::<Value>(&r.get::<_,String>(2)?).unwrap_or(Value::Null)}))).map_err(error)?.collect::<std::result::Result<Vec<_>,_>>().map_err(error)?;
    Ok(json!(rows))
}

#[tauri::command]
pub fn resale_activity_history(state: State<AppState>, id: i64) -> Result<Value> {
    let db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let mut stmt=db.prepare("SELECT data,recorded_at FROM resale_history WHERE entity='activity' AND entity_id=?1 ORDER BY id DESC").map_err(error)?;
    let rows=stmt.query_map([id],|r|Ok(json!({"data":serde_json::from_str::<Value>(&r.get::<_,String>(0)?).unwrap_or(Value::Null),"recorded_at":r.get::<_,String>(1)?}))).map_err(error)?.collect::<std::result::Result<Vec<_>,_>>().map_err(error)?;
    Ok(json!(rows))
}
