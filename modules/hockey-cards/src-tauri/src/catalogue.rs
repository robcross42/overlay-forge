//! Local catalogue relationships never mutate marketplace ownership or money records.
use crate::{store::Card, AppState};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use tauri::{Manager, State};

type Result<T> = std::result::Result<T, String>;
fn error(e: rusqlite::Error) -> String {
    format!("Catalogue database error: {e}")
}
fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
fn text(s: &str, required: bool) -> Result<()> {
    if s.len() > 4096 || s.chars().any(char::is_control) || (required && s.trim().is_empty()) {
        return Err(
            "Enter nonempty text where required, without control characters (maximum 4096 bytes)."
                .into(),
        );
    }
    Ok(())
}
fn notes(s: &str) -> Result<()> {
    if s.len() > 4096
        || s.chars()
            .any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t')
    {
        return Err("Notes must be at most 4096 bytes without control characters.".into());
    }
    Ok(())
}
fn rows(db: &Connection, sql: &str) -> Result<Vec<Value>> {
    let mut stmt = db.prepare(sql).map_err(error)?;
    let out = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?;
    out.into_iter()
        .map(|s| serde_json::from_str(&s).map_err(|_| "Invalid catalogue record".into()))
        .collect()
}
fn audit(
    db: &Connection,
    entity: &str,
    id: &str,
    before: Option<Value>,
    after: &Value,
) -> Result<()> {
    db.execute("INSERT INTO catalogue_history(entity,entity_id,before_json,after_json) VALUES(?1,?2,?3,?4)",params![entity,id,before.map(|v|v.to_string()),after.to_string()]).map_err(error)?;
    Ok(())
}
fn card_key(category: &str, card: &Card) -> Result<String> {
    let mut value = serde_json::to_value(card).map_err(|e| e.to_string())?;
    // Teams are descriptive metadata, not a different printing of the card.
    value.as_object_mut().unwrap().remove("team");
    for v in value.as_object_mut().unwrap().values_mut() {
        if let Some(s) = v.as_str() {
            *v = json!(norm(s));
        }
    }
    Ok(format!("{}:{value}", norm(category)))
}
fn product_variant(db: &Connection, category: &str, card: &Card) -> Result<i64> {
    let key = json!([
        norm(category),
        norm(&card.manufacturer),
        norm(&card.season),
        norm(&card.set_name),
        norm(&card.brand)
    ])
    .to_string();
    db.execute("INSERT OR IGNORE INTO catalogue_products(identity_key,category,manufacturer,season,set_name,brand) VALUES(?1,?2,?3,?4,?5,?6)",params![key,category,card.manufacturer,card.season,card.set_name,card.brand]).map_err(error)?;
    let product: i64 = db
        .query_row(
            "SELECT id FROM catalogue_products WHERE identity_key=?1",
            [key],
            |r| r.get(0),
        )
        .map_err(error)?;
    let key = json!([norm(&card.subset), norm(&card.parallel)]).to_string();
    db.execute("INSERT OR IGNORE INTO catalogue_variants(product_id,subset,parallel,identity_key) VALUES(?1,?2,?3,?4)",params![product,card.subset,card.parallel,key]).map_err(error)?;
    db.query_row(
        "SELECT id FROM catalogue_variants WHERE product_id=?1 AND identity_key=?2",
        params![product, key],
        |r| r.get(0),
    )
    .map_err(error)
}
fn auto_subject(db: &Connection, category: &str, name: &str) -> Result<Option<i64>> {
    if name.trim().is_empty() || name.contains(['/', '&', ',']) || norm(name).contains(" and ") {
        return Ok(None);
    }
    let mut stmt=db.prepare("SELECT DISTINCT s.id FROM catalogue_subjects s JOIN catalogue_aliases a ON a.subject_id=s.id WHERE s.category=?1 AND a.normalized=?2").map_err(error)?;
    let ids = stmt
        .query_map(params![category, norm(name)], |r| r.get::<_, i64>(0))
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?;
    if ids.len() > 1 {
        return Ok(None);
    }
    if let Some(id) = ids.first() {
        return Ok(Some(*id));
    }
    db.execute(
        "INSERT INTO catalogue_subjects(category,name,kind) VALUES(?1,?2,?3)",
        params![
            category,
            name,
            if category == "hockey" {
                "person"
            } else {
                "other"
            }
        ],
    )
    .map_err(error)?;
    let id = db.last_insert_rowid();
    db.execute(
        "INSERT INTO catalogue_aliases VALUES(?1,?2,?3)",
        params![id, name, norm(name)],
    )
    .map_err(error)?;
    Ok(Some(id))
}
fn ensure_card(db: &Connection, category: &str, card: &Card, review: bool) -> Result<i64> {
    let key = card_key(category, card)?;
    if let Some(id) = db
        .query_row(
            "SELECT id FROM catalogue_cards WHERE identity_key=?1",
            [&key],
            |r| r.get(0),
        )
        .optional()
        .map_err(error)?
    {
        return Ok(id);
    }
    let variant = product_variant(db, category, card)?;
    let subject = auto_subject(db, category, &card.player)?;
    db.execute("INSERT INTO catalogue_cards(identity_key,variant_id,data,needs_review) VALUES(?1,?2,?3,?4)",params![key,variant,serde_json::to_string(card).unwrap(),review||subject.is_none()]).map_err(error)?;
    let id = db.last_insert_rowid();
    if let Some(subject) = subject {
        db.execute(
            "INSERT INTO catalogue_card_subjects VALUES(?1,?2)",
            params![id, subject],
        )
        .map_err(error)?;
    }
    Ok(id)
}
fn source(
    db: &Connection,
    key: &str,
    kind: &str,
    category: &str,
    card: &Card,
    data: Value,
    review: bool,
) -> Result<()> {
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM catalogue_sources WHERE source_key=?1)",
            [key],
            |r| r.get(0),
        )
        .map_err(error)?;
    if exists {
        return Ok(());
    }
    let id = ensure_card(db, category, card, review)?;
    db.execute(
        "INSERT INTO catalogue_sources(source_key,kind,card_id,data) VALUES(?1,?2,?3,?4)",
        params![key, kind, id, data.to_string()],
    )
    .map_err(error)?;
    Ok(())
}
fn research_key(account: &str, template: &str) -> String {
    format!("research:{}", json!([account, template]))
}

/// Called inside a transaction on migration and catalogue requests; source keys make it idempotent.
pub fn sync(db: &Connection) -> Result<()> {
    let holdings = rows(
        db,
        "SELECT json_object('id',id,'revision',revision,'holding',json(data)) FROM resale_holdings",
    )?;
    for h in &holdings {
        let card: Card =
            serde_json::from_value(h["holding"]["card"].clone()).map_err(|e| e.to_string())?;
        let category = if card.set_name.contains("Cosmic") {
            "other"
        } else {
            "hockey"
        };
        let template = format!("{}-{}", h["id"], h["revision"]);
        source(
            db,
            &research_key("holdings", &template),
            "research",
            category,
            &card,
            json!({"account":"holdings","template":template,"holding_id":h["id"],"original":h["holding"]}),
            false,
        )?;
    }
    for p in rows(db,"SELECT json_object('id',p.id,'identity_id',p.identity_id,'position',json(p.data)) FROM positions p")? {
        let card:Card=serde_json::from_value(p["position"]["card"].clone()).map_err(|e|e.to_string())?;
        source(db,&format!("position:{}:{}",p["id"],p["identity_id"]),"position","hockey",&card,p,false)?;
    }
    // An explicitly confirmed historical match may share the current card's catalogue entry.
    for link in rows(db,"SELECT json_object('account',l.account_key,'template',l.template_id,'holding_id',h.id,'revision',h.revision) FROM resale_research_links l JOIN resale_holdings h ON h.id=l.holding_id")? {
        let key=research_key(link["account"].as_str().unwrap_or(""),link["template"].as_str().unwrap_or(""));
        let current=research_key("holdings",&format!("{}-{}",link["holding_id"],link["revision"]));
        // Do not rewrite an existing association or undo a user's unlink/correction.
        db.execute("INSERT OR IGNORE INTO catalogue_sources(source_key,kind,card_id,data) SELECT ?1,'research',card_id,?2 FROM catalogue_sources WHERE source_key=?3",params![key,link.to_string(),current]).map_err(error)?;
    }
    for r in rows(db,"SELECT json_object('account',t.account_key,'template',t.template_id,'card',json(COALESCE(t.record_json,c.record_json))) FROM research_targets t LEFT JOIN collection_cards c USING(account_key,template_id) WHERE COALESCE(t.record_json,c.record_json) IS NOT NULL AND (EXISTS(SELECT 1 FROM sold_evidence s WHERE s.account_key=t.account_key AND s.template_id=t.template_id) OR EXISTS(SELECT 1 FROM market_scans s WHERE s.account_key=t.account_key AND s.template_id=t.template_id) OR EXISTS(SELECT 1 FROM auction_scans s WHERE s.account_key=t.account_key AND s.template_id=t.template_id) OR EXISTS(SELECT 1 FROM product_links s WHERE s.account_key=t.account_key AND s.template_id=t.template_id))")? {
        let account=r["account"].as_str().unwrap_or("");let template=r["template"].as_str().unwrap_or("");
        let original=&r["card"];
        // Legacy titles do not have trustworthy split set/year/parallel fields: retain verbatim, pending confirmation.
        let card=Card {player:original["player_name"].as_str().or(original["display_name"].as_str()).unwrap_or("Unknown subject").into(),set_name:original["display_details"].as_str().unwrap_or("Unknown product").into(),parallel:original["insert_name"].as_str().unwrap_or("").into(),card_number:original["card_number"].as_str().unwrap_or("").into(),..Card::default()};
        source(db,&research_key(account,template),"research","unresolved",&card,r.clone(),true)?;
    }
    db.execute("INSERT OR IGNORE INTO catalogue_sale_sources SELECT e.id,s.source_key,json_extract(h.data,'$.condition'),json_extract(h.data,'$.grading_company'),json_extract(h.data,'$.grade') FROM resale_events e JOIN resale_holdings h ON h.id=e.holding_id JOIN catalogue_sources s ON s.source_key='research:'||json_array('holdings',CAST(h.id AS TEXT)||'-'||h.revision) WHERE e.kind='sale'",[]).map_err(error)?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
pub struct EditCard {
    pub id: Option<i64>,
    pub category: String,
    pub card: Card,
    pub subject_ids: Vec<i64>,
    pub notes: String,
    pub confirmed: bool,
}
fn save_card(db: &Connection, input: &EditCard) -> Result<i64> {
    if !input.confirmed {
        return Err("Confirm the exact card identity before saving.".into());
    }
    text(&input.category, true)?;
    let category = norm(&input.category);
    notes(&input.notes)?;
    for s in [
        &input.card.player,
        &input.card.season,
        &input.card.manufacturer,
        &input.card.set_name,
        &input.card.card_number,
    ] {
        text(s, true)?;
    }
    for s in [
        &input.card.team,
        &input.card.brand,
        &input.card.subset,
        &input.card.parallel,
    ] {
        text(s, false)?;
    }
    if input.subject_ids.len() > 30
        || input
            .card
            .print_run
            .is_some_and(|n| !(1..=1000000).contains(&n))
    {
        return Err("Invalid subject count or print run.".into());
    }
    let key = card_key(&category, &input.card)?;
    let duplicate: Option<i64> = db
        .query_row(
            "SELECT id FROM catalogue_cards WHERE identity_key=?1",
            [&key],
            |r| r.get(0),
        )
        .optional()
        .map_err(error)?;
    if let Some(other) = duplicate.filter(|other| Some(*other) != input.id) {
        return Err(format!("Exact card already exists as catalogue #{other}. Link the source to that card instead."));
    }
    let variant = product_variant(db, &category, &input.card)?;
    let before = if let Some(id) = input.id {
        Some(card_record(db, id)?)
    } else {
        None
    };
    let id = if let Some(id) = input.id {
        db.execute("UPDATE catalogue_cards SET revision=revision+CASE WHEN identity_key<>?2 THEN 1 ELSE 0 END,identity_key=?2,variant_id=?3,data=?4,needs_review=0,notes=?5 WHERE id=?1",params![id,key,variant,serde_json::to_string(&input.card).unwrap(),input.notes]).map_err(error)?;
        id
    } else {
        db.execute(
            "INSERT INTO catalogue_cards(identity_key,variant_id,data,notes) VALUES(?1,?2,?3,?4)",
            params![
                key,
                variant,
                serde_json::to_string(&input.card).unwrap(),
                input.notes
            ],
        )
        .map_err(error)?;
        db.last_insert_rowid()
    };
    let ids = if input.subject_ids.is_empty() {
        auto_subject(db, &category, &input.card.player)?
            .into_iter()
            .collect()
    } else {
        input.subject_ids.clone()
    };
    if ids.is_empty() {
        return Err("Select the subjects explicitly for a multi-subject or ambiguous name.".into());
    }
    db.execute("DELETE FROM catalogue_card_subjects WHERE card_id=?1", [id])
        .map_err(error)?;
    for subject in ids {
        let same: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM catalogue_subjects WHERE id=?1 AND category=?2)",
                params![subject, category],
                |r| r.get(0),
            )
            .map_err(error)?;
        if !same {
            return Err("Subjects must exist in the card's category.".into());
        }
        db.execute(
            "INSERT OR IGNORE INTO catalogue_card_subjects VALUES(?1,?2)",
            params![id, subject],
        )
        .map_err(error)?;
    }
    audit(db, "card", &id.to_string(), before, &card_record(db, id)?)?;
    Ok(id)
}
fn card_record(db: &Connection, id: i64) -> Result<Value> {
    let raw:String=db.query_row("SELECT json_object('id',c.id,'category',p.category,'product_id',p.id,'variant_id',v.id,'family_id',v.family_id,'family',f.name,'variant_inspect',v.inspect,'family_inspect',COALESCE(f.inspect,0),'card',json(c.data),'needs_review',c.needs_review,'notes',c.notes,'subject_ids',json(COALESCE((SELECT json_group_array(subject_id) FROM catalogue_card_subjects WHERE card_id=c.id),'[]'))) FROM catalogue_cards c JOIN catalogue_variants v ON v.id=c.variant_id JOIN catalogue_products p ON p.id=v.product_id LEFT JOIN catalogue_families f ON f.id=v.family_id WHERE c.id=?1",[id],|r|r.get(0)).map_err(error)?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Evidence {
    pub card_id: i64,
    pub kind: String,
    pub provider: String,
    pub reference: String,
    pub amount: i64,
    pub currency: String,
    pub occurred_on: String,
    pub condition: String,
    #[serde(default)]
    pub grading_company: String,
    #[serde(default)]
    pub grade: String,
    #[serde(default)]
    pub notes: String,
    pub confirmed: bool,
}
fn evidence_key(
    provider: &str,
    reference: &str,
    date: &str,
    amount: i64,
    currency: &str,
) -> String {
    json!([
        norm(provider),
        reference.trim().trim_end_matches('/'),
        date,
        amount,
        currency
    ])
    .to_string()
}
fn validate_evidence(db: &Connection, e: &Evidence) -> Result<()> {
    if !e.confirmed || !["confirmed_sale", "reported_sale", "asking"].contains(&e.kind.as_str()) {
        return Err("Confirm identity, condition and the evidence type.".into());
    }
    crate::store::money(e.amount, &e.currency)?;
    if e.amount == 0 {
        return Err("Evidence amount must be greater than zero.".into());
    }
    for s in [&e.provider, &e.reference, &e.condition] {
        text(s, true)?;
    }
    for s in [&e.grading_company, &e.grade] {
        text(s, false)?;
    }
    notes(&e.notes)?;
    if e.grade.is_empty() != e.grading_company.is_empty() {
        return Err("Provide both grading company and grade.".into());
    }
    let valid:bool=db.query_row("SELECT length(?1)=10 AND ?1 GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]' AND coalesce(date(?1,'+0 days')=?1,0) AND ?1<=date('now')",[&e.occurred_on],|r|r.get(0)).map_err(error)?;
    if !valid {
        return Err("Use a valid evidence date, no later than today (YYYY-MM-DD).".into());
    }
    if e.reference.starts_with("http") {
        let u = reqwest::Url::parse(&e.reference).map_err(|_| "Invalid source URL")?;
        if u.scheme() != "https"
            || !u.username().is_empty()
            || u.password().is_some()
            || u.query().is_some()
            || u.fragment().is_some()
        {
            return Err(
                "Use a clean HTTPS source URL without credentials or query parameters.".into(),
            );
        }
    }
    Ok(())
}
fn save_evidence(db: &Connection, e: &Evidence) -> Result<()> {
    validate_evidence(db, e)?;
    if card_record(db, e.card_id)?["needs_review"] == 1 {
        return Err("Confirm the catalogue card identity before recording new evidence.".into());
    }
    let key = evidence_key(
        &e.provider,
        &e.reference,
        &e.occurred_on,
        e.amount,
        &e.currency,
    );
    let key = format!(
        "{}:{key}",
        if e.kind == "asking" { "asking" } else { "sale" }
    );
    db.execute("INSERT INTO catalogue_evidence(card_id,kind,provider,reference,amount,currency,occurred_on,condition,grading_company,grade,notes,source_key) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12) ON CONFLICT(card_id,source_key) DO NOTHING",params![e.card_id,e.kind,e.provider,e.reference,e.amount,e.currency,e.occurred_on,e.condition,e.grading_company,e.grade,e.notes,key]).map_err(error)?;
    audit(
        db,
        "evidence",
        &e.card_id.to_string(),
        None,
        &serde_json::to_value(e).unwrap(),
    )
}

fn all_evidence(db: &Connection) -> Result<Vec<Value>> {
    let reviews=rows(db,"SELECT json_object('key',json_array(account_key,template_id,format,item_id,title),'included',included) FROM candidate_reviews")?.into_iter().map(|r|(r["key"].as_str().unwrap().to_owned(),r["included"]==1)).collect::<HashMap<_,_>>();
    let saved_results=rows(db,"SELECT json_object('key',json_array(scan_kind,scan_id,item_id),'card_id',card_id) FROM catalogue_saved_results")?.into_iter().map(|r|(r["key"].as_str().unwrap().to_owned(),r["card_id"].as_i64().unwrap())).collect::<HashMap<_,_>>();
    let mut out=rows(db,"SELECT json_object('card_id',card_id,'kind',kind,'provider',provider,'reference',reference,'amount',amount,'currency',currency,'occurred_on',occurred_on,'condition',condition,'grading_company',grading_company,'grade',grade,'notes',notes,'origin','catalogue','source_key',source_key) FROM catalogue_evidence")?;
    out.extend(rows(db,"SELECT json_object('card_id',s.card_id,'kind','confirmed_sale','provider',e.source,'reference',e.reference,'amount',e.amount,'currency',e.currency,'occurred_on',e.sold_on,'condition',e.condition,'origin','saved comparable','source_id',e.id) FROM sold_evidence e JOIN catalogue_sources s ON s.source_key='research:'||json_array(e.account_key,e.template_id) WHERE s.card_id IS NOT NULL")?);
    out.extend(rows(db,"SELECT json_object('card_id',s.card_id,'kind','asking','provider','comc','reference',p.url,'amount',p.amount,'currency',p.currency,'occurred_on',substr(p.last_seen,1,10),'condition',p.condition,'origin','linked COMC product asking price','source_id',p.product_id) FROM product_links l JOIN comc_products p USING(product_id,condition) JOIN catalogue_sources s ON s.source_key='research:'||json_array(l.account_key,l.template_id) WHERE s.card_id IS NOT NULL")?);
    out.extend(rows(db,"SELECT json_object('card_id',s.card_id,'kind',CASE WHEN json_extract(o.data,'$.kind')='sold' THEN 'confirmed_sale' ELSE 'asking' END,'provider',json_extract(o.data,'$.provider'),'reference',json_extract(o.data,'$.reference'),'amount',json_extract(o.data,'$.amount'),'currency',json_extract(o.data,'$.currency'),'occurred_on',json_extract(o.data,'$.observed_on'),'condition',json_extract(s.data,'$.position.condition'),'origin','manual observation','source_id',json_extract(o.data,'$.id')) FROM (SELECT json_object('id',id,'position_id',position_id,'kind',kind,'provider',provider,'reference',reference,'amount',amount,'currency',currency,'observed_on',observed_on) AS data FROM observations WHERE excluded=0 AND exact_match=1) o JOIN positions p ON p.id=json_extract(o.data,'$.position_id') JOIN catalogue_sources s ON s.source_key='position:'||p.id||':'||p.identity_id WHERE s.card_id IS NOT NULL")?);
    // Owner sales remain references to the original transaction, never copied into a ledger.
    out.extend(rows(db,"SELECT json_object('card_id',s.card_id,'kind','owner_sale','provider',e.marketplace,'reference',e.reference,'amount',json_extract(e.data,'$.amount'),'currency',json_extract(e.data,'$.currency'),'occurred_on',json_extract(e.data,'$.occurred_on'),'condition',a.condition,'grading_company',a.grading_company,'grade',a.grade,'quantity',json_extract(e.data,'$.quantity'),'origin','owner transaction','source_id',e.id) FROM resale_events e JOIN catalogue_sale_sources a ON a.event_id=e.id JOIN catalogue_sources s ON s.source_key=a.source_key WHERE e.kind='sale' AND json_extract(e.data,'$.status')='completed' AND s.card_id IS NOT NULL")?);
    // Existing scan candidates are shown with their original match/confirmation status.
    for format in ["market_scans", "auction_scans"] {
        let scans=rows(db,&format!("SELECT json_object('card_id',s.card_id,'account',m.account_key,'template',m.template_id,'scan_id',m.id,'observed_on',m.observed_at,'result',json(m.result_json)) FROM {format} m LEFT JOIN catalogue_sources s ON s.source_key='research:'||json_array(m.account_key,m.template_id) WHERE s.card_id IS NOT NULL OR EXISTS(SELECT 1 FROM catalogue_saved_results saved WHERE saved.scan_id=m.id AND saved.scan_kind='{}')",if format=="market_scans"{"fixed"}else{"auction"}))?;
        for scan in scans {
            for offer in scan["result"]["offers"].as_array().into_iter().flatten() {
                let kind = if format == "market_scans" {
                    "fixed"
                } else {
                    "auction"
                };
                let included = reviews
                    .get(
                        &json!([
                            scan["account"],
                            scan["template"],
                            kind,
                            offer["id"],
                            offer["title"]
                        ])
                        .to_string(),
                    )
                    .copied();
                let saved = saved_results
                    .get(&json!([kind, scan["scan_id"], offer["id"]]).to_string())
                    .copied();
                if included == Some(false) && saved.is_none() {
                    continue;
                }
                out.push(json!({"card_id":saved.map_or_else(||scan["card_id"].clone(),|id|json!(id)),"kind":"asking","provider":"ebay","reference":offer["url"],"amount":offer["amount"],"currency":offer["currency"],"occurred_on":scan["observed_on"].as_str().unwrap_or("").get(..10).unwrap_or(""),"condition":"Unknown; inspect source","origin":if format=="auction_scans"{"auction bid, not a sale"}else if saved.is_some(){"identity-confirmed saved listing"}else if included==Some(true){"reviewed saved listing"}else{"unconfirmed search candidate"},"notes":offer["title"],"source_id":format!("{}:{}:{}",format,scan["scan_id"],offer["id"])}));
            }
        }
    }
    out.sort_by_key(|e| match e["kind"].as_str() {
        Some("confirmed_sale") => 0,
        Some("owner_sale") => 1,
        Some("reported_sale") => 2,
        _ => 3,
    });
    let mut seen = HashSet::new();
    out.retain_mut(|e| {
        let amount = e["amount"].as_i64().unwrap_or(0);
        let key = if e["kind"] == "owner_sale" {
            format!("owner:{}", e["source_id"])
        } else {
            evidence_key(
                e["provider"].as_str().unwrap_or(""),
                e["reference"].as_str().unwrap_or(""),
                e["occurred_on"].as_str().unwrap_or(""),
                amount,
                e["currency"].as_str().unwrap_or(""),
            )
        };
        let scope = if e["kind"] == "asking" {
            "asking"
        } else {
            "sale"
        };
        e["source_key"] = json!(format!("{scope}:{key}"));
        amount > 0 && seen.insert((e["card_id"].as_i64(), e["source_key"].to_string()))
    });
    Ok(out)
}

fn snapshot_data(db: &Connection) -> Result<(Value, Vec<Value>)> {
    let threshold: i64 = db
        .query_row(
            "SELECT print_run_threshold FROM catalogue_settings",
            [],
            |r| r.get(0),
        )
        .map_err(error)?;
    let ids: Vec<i64> = {
        let mut s = db
            .prepare("SELECT id FROM catalogue_cards ORDER BY id")
            .map_err(error)?;
        let r = s
            .query_map([], |r| r.get(0))
            .map_err(error)?
            .collect::<std::result::Result<_, _>>()
            .map_err(error)?;
        r
    };
    let evidence = all_evidence(db)?;
    let quantities=rows(db,"SELECT json_object('id',s.card_id,'quantity',SUM(json_extract(h.data,'$.quantity'))) FROM resale_holdings h JOIN catalogue_sources s ON s.source_key='research:'||json_array('holdings',CAST(h.id AS TEXT)||'-'||h.revision) WHERE s.card_id IS NOT NULL GROUP BY s.card_id UNION ALL SELECT json_object('id',s.card_id,'quantity',SUM(json_extract(p.data,'$.quantity'))) FROM positions p JOIN catalogue_sources s ON s.source_key='position:'||p.id||':'||p.identity_id WHERE s.card_id IS NOT NULL AND json_extract(p.data,'$.status')<>'sold' AND json_extract(p.data,'$.location') NOT IN ('upper_deck_epack','comc') GROUP BY s.card_id")?;
    let mut owned = HashMap::<i64, i64>::new();
    for row in quantities {
        *owned.entry(row["id"].as_i64().unwrap()).or_default() +=
            row["quantity"].as_i64().unwrap_or(0);
    }
    let mut counts = HashMap::<i64, usize>::new();
    for e in &evidence {
        if let Some(id) = e["card_id"].as_i64() {
            *counts.entry(id).or_default() += 1;
        }
    }
    let mut cards = Vec::new();
    for id in ids {
        let mut c = card_record(db, id)?;
        c["owned"] = json!(owned.get(&id).copied().unwrap_or(0));
        c["evidence_count"] = json!(counts.get(&id).copied().unwrap_or(0));
        let mut reasons = Vec::new();
        if let Some(run) = c["card"]["print_run"].as_i64().filter(|n| *n <= threshold) {
            reasons.push(format!("Known print run /{run} (threshold /{threshold})"));
        }
        if c["variant_inspect"] == 1 {
            reasons.push("Parallel marked for inspection".into());
        }
        if c["family_inspect"] == 1 {
            reasons.push("Parallel family marked for inspection".into());
        }
        c["inspection_reasons"] = json!(reasons);
        cards.push(c);
    }
    let subjects=rows(db,"SELECT json_object('id',s.id,'category',s.category,'name',s.name,'kind',s.kind,'aliases',json(COALESCE((SELECT json_group_array(name) FROM catalogue_aliases WHERE subject_id=s.id),'[]'))) FROM catalogue_subjects s ORDER BY s.name,s.id")?;
    let variants=rows(db,"SELECT json_object('id',v.id,'product_id',v.product_id,'category',p.category,'product',p.season||' '||p.set_name,'subset',v.subset,'parallel',v.parallel,'family_id',v.family_id,'family',f.name,'inspect',v.inspect,'family_inspect',COALESCE(f.inspect,0)) FROM catalogue_variants v JOIN catalogue_products p ON p.id=v.product_id LEFT JOIN catalogue_families f ON f.id=v.family_id ORDER BY p.season,p.set_name,v.subset,v.parallel")?;
    let unlinked=rows(db,"SELECT json_object('key',source_key,'kind',kind,'data',json(data),'recorded_at',recorded_at) FROM catalogue_sources WHERE card_id IS NULL ORDER BY recorded_at DESC")?;
    Ok((
        json!({"cards":cards,"subjects":subjects,"variants":variants,"threshold":threshold,"unlinked_sources":unlinked}),
        evidence,
    ))
}
fn details(db: &Connection, id: i64) -> Result<Value> {
    let (snapshot, mut evidence) = snapshot_data(db)?;
    let cards = snapshot["cards"].as_array().unwrap();
    let selected = cards
        .iter()
        .find(|c| c["id"] == id)
        .ok_or("Catalogue card not found")?;
    let mut groups = vec![Vec::<Value>::new(); 4];
    let subjects = selected["subject_ids"].as_array().unwrap();
    let mut ranking = HashMap::new();
    for c in cards {
        if c["category"] != selected["category"] {
            continue;
        }
        let shared = c["subject_ids"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| subjects.contains(s));
        let same_subjects = !subjects.is_empty()
            && c["subject_ids"].as_array().unwrap().len() == subjects.len()
            && c["subject_ids"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| subjects.contains(s));
        let exact = same_subjects
            && c["variant_id"] == selected["variant_id"]
            && norm(c["card"]["card_number"].as_str().unwrap_or(""))
                == norm(selected["card"]["card_number"].as_str().unwrap_or(""))
            && [
                "print_run",
                "rookie",
                "autograph",
                "memorabilia",
                "patch",
                "insert",
            ]
            .iter()
            .all(|field| c["card"][*field] == selected["card"][*field]);
        let group = if c["id"] == id {
            Some(0)
        } else if c["needs_review"] == 1 || selected["needs_review"] == 1 {
            None
        } else if exact {
            Some(0)
        } else if shared && c["product_id"] == selected["product_id"] {
            Some(1)
        } else if c["variant_id"] == selected["variant_id"] {
            Some(2)
        } else if shared
            || (!selected["family_id"].is_null() && c["family_id"] == selected["family_id"])
        {
            Some(3)
        } else {
            None
        };
        if let Some(group) = group {
            ranking.insert(c["id"].as_i64().unwrap(), group);
            groups[group].push(c.clone());
        }
    }
    let mut seen = HashSet::new();
    evidence.sort_by_key(|e| {
        ranking
            .get(&e["card_id"].as_i64().unwrap_or(0))
            .copied()
            .unwrap_or(9)
    });
    evidence.retain_mut(|e| {
        if let Some(group) = ranking.get(&e["card_id"].as_i64().unwrap_or(0)) {
            e["group"] = json!(group);
            seen.insert(e["source_key"].to_string())
        } else {
            false
        }
    });
    let mut stmt=db.prepare("SELECT json_object('key',source_key,'kind',kind,'data',json(data),'recorded_at',recorded_at) FROM catalogue_sources WHERE card_id=?1").map_err(error)?;
    let sources = stmt
        .query_map([id], |r| r.get::<_, String>(0))
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?
        .into_iter()
        .map(|s| serde_json::from_str::<Value>(&s).unwrap())
        .collect::<Vec<_>>();
    let mut stmt=db.prepare("SELECT json_object('entity',entity,'entity_id',entity_id,'before',json(before_json),'after',json(after_json),'recorded_at',recorded_at) FROM catalogue_history ORDER BY id DESC LIMIT 100").map_err(error)?;
    let history = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?
        .into_iter()
        .map(|s| serde_json::from_str::<Value>(&s).unwrap())
        .collect::<Vec<_>>();
    Ok(
        json!({"selected":selected,"groups":groups,"evidence":evidence,"sources":sources,"history":history}),
    )
}

#[tauri::command]
pub async fn catalogue_snapshot(app: tauri::AppHandle) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut db = state.db.lock().map_err(|_| "Collection unavailable")?;
        let tx = db.transaction().map_err(error)?;
        sync(&tx)?;
        let (result, _) = snapshot_data(&tx)?;
        tx.commit().map_err(error)?;
        Ok(result)
    })
    .await
    .map_err(|_| "Catalogue worker failed".to_owned())?
}
#[tauri::command]
pub async fn catalogue_detail(app: tauri::AppHandle, id: i64) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut db = state.db.lock().map_err(|_| "Collection unavailable")?;
        let tx = db.transaction().map_err(error)?;
        sync(&tx)?;
        let result = details(&tx, id)?;
        tx.commit().map_err(error)?;
        Ok(result)
    })
    .await
    .map_err(|_| "Catalogue worker failed".to_owned())?
}
#[tauri::command]
pub fn catalogue_save_card(state: State<AppState>, input: EditCard) -> Result<i64> {
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let tx = db.transaction().map_err(error)?;
    let id = save_card(&tx, &input)?;
    tx.commit().map_err(error)?;
    Ok(id)
}
#[tauri::command]
pub fn catalogue_save_evidence(state: State<AppState>, evidence: Evidence) -> Result<()> {
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let tx = db.transaction().map_err(error)?;
    save_evidence(&tx, &evidence)?;
    tx.commit().map_err(error)
}

#[derive(Deserialize)]
pub struct SubjectEdit {
    pub id: Option<i64>,
    pub category: String,
    pub name: String,
    pub kind: String,
    pub aliases: Vec<String>,
}
#[tauri::command]
pub fn catalogue_save_subject(state: State<AppState>, mut input: SubjectEdit) -> Result<i64> {
    text(&input.category, true)?;
    input.category = norm(&input.category);
    text(&input.name, true)?;
    if !["person", "character", "other"].contains(&input.kind.as_str()) || input.aliases.len() > 50
    {
        return Err("Invalid subject type or alias count".into());
    }
    for alias in &input.aliases {
        text(alias, true)?;
    }
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let tx = db.transaction().map_err(error)?;
    let before = if let Some(id) = input.id {
        Some(tx.query_row("SELECT json_object('name',name,'kind',kind,'category',category,'aliases',json((SELECT json_group_array(name) FROM catalogue_aliases WHERE subject_id=?1))) FROM catalogue_subjects WHERE id=?1",[id],|r|r.get::<_,String>(0)).map_err(error)?)
    } else {
        None
    };
    let id = if let Some(id) = input.id {
        let old: String = tx
            .query_row(
                "SELECT category FROM catalogue_subjects WHERE id=?1",
                [id],
                |r| r.get(0),
            )
            .map_err(error)?;
        if old != input.category {
            return Err(
                "A subject's category cannot change; create and explicitly link another subject."
                    .into(),
            );
        }
        tx.execute(
            "UPDATE catalogue_subjects SET name=?2,kind=?3 WHERE id=?1",
            params![id, input.name, input.kind],
        )
        .map_err(error)?;
        id
    } else {
        tx.execute(
            "INSERT INTO catalogue_subjects(category,name,kind) VALUES(?1,?2,?3)",
            params![input.category, input.name, input.kind],
        )
        .map_err(error)?;
        tx.last_insert_rowid()
    };
    tx.execute("DELETE FROM catalogue_aliases WHERE subject_id=?1", [id])
        .map_err(error)?;
    for alias in std::iter::once(&input.name).chain(input.aliases.iter()) {
        tx.execute(
            "INSERT OR IGNORE INTO catalogue_aliases VALUES(?1,?2,?3)",
            params![id, alias, norm(alias)],
        )
        .map_err(error)?;
    }
    audit(
        &tx,
        "subject",
        &id.to_string(),
        before.map(|s| serde_json::from_str(&s).unwrap()),
        &json!({"name":input.name,"kind":input.kind,"category":input.category,"aliases":input.aliases}),
    )?;
    tx.commit().map_err(error)?;
    Ok(id)
}
#[tauri::command]
pub fn catalogue_link_source(
    state: State<AppState>,
    source_key: String,
    card_id: Option<i64>,
    confirmed: bool,
) -> Result<()> {
    if !confirmed {
        return Err("Confirm the exact identity before changing a research association.".into());
    }
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let tx = db.transaction().map_err(error)?;
    if let Some(id) = card_id {
        card_record(&tx, id)?;
    }
    let before: Option<i64> = tx
        .query_row(
            "SELECT card_id FROM catalogue_sources WHERE source_key=?1",
            [&source_key],
            |r| r.get(0),
        )
        .map_err(error)?;
    tx.execute(
        "UPDATE catalogue_sources SET card_id=?2 WHERE source_key=?1",
        params![source_key, card_id],
    )
    .map_err(error)?;
    audit(
        &tx,
        "source",
        &source_key,
        Some(json!({"card_id":before})),
        &json!({"card_id":card_id}),
    )?;
    tx.commit().map_err(error)
}
#[tauri::command]
pub fn catalogue_set_variant(
    state: State<AppState>,
    id: i64,
    family: String,
    inspect: bool,
    family_inspect: bool,
) -> Result<()> {
    text(&family, false)?;
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let tx = db.transaction().map_err(error)?;
    let before:String=tx.query_row("SELECT json_object('family_id',family_id,'inspect',inspect) FROM catalogue_variants WHERE id=?1",[id],|r|r.get(0)).map_err(error)?;
    let family_id = if family.trim().is_empty() {
        None
    } else {
        let family_before:Option<String>=tx.query_row("SELECT json_object('name',name,'inspect',inspect) FROM catalogue_families WHERE normalized=?1",[norm(&family)],|r|r.get(0)).optional().map_err(error)?;
        tx.execute("INSERT INTO catalogue_families(name,normalized,inspect) VALUES(?1,?2,?3) ON CONFLICT(normalized) DO UPDATE SET inspect=excluded.inspect",params![family,norm(&family),family_inspect]).map_err(error)?;
        audit(
            &tx,
            "family",
            &norm(&family),
            family_before.map(|s| serde_json::from_str(&s).unwrap()),
            &json!({"name":family,"inspect":family_inspect}),
        )?;
        Some(
            tx.query_row(
                "SELECT id FROM catalogue_families WHERE normalized=?1",
                [norm(&family)],
                |r| r.get::<_, i64>(0),
            )
            .map_err(error)?,
        )
    };
    tx.execute(
        "UPDATE catalogue_variants SET family_id=?2,inspect=?3 WHERE id=?1",
        params![id, family_id, inspect],
    )
    .map_err(error)?;
    audit(
        &tx,
        "variant",
        &id.to_string(),
        Some(serde_json::from_str(&before).unwrap()),
        &json!({"family":family,"inspect":inspect,"family_inspect":family_inspect}),
    )?;
    tx.commit().map_err(error)
}
#[tauri::command]
pub fn catalogue_threshold(state: State<AppState>, threshold: i64) -> Result<()> {
    if !(0..=1000000).contains(&threshold) {
        return Err("Use a print-run threshold between 0 (off) and 1000000.".into());
    }
    let db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let before: i64 = db
        .query_row(
            "SELECT print_run_threshold FROM catalogue_settings",
            [],
            |r| r.get(0),
        )
        .map_err(error)?;
    let tx = db.unchecked_transaction().map_err(error)?;
    tx.execute(
        "UPDATE catalogue_settings SET print_run_threshold=?1",
        [threshold],
    )
    .map_err(error)?;
    audit(&tx, "settings", "1", Some(json!(before)), &json!(threshold))?;
    tx.commit().map_err(error)
}
#[tauri::command]
pub fn catalogue_for_holding(state: State<AppState>, holding_id: i64) -> Result<Option<i64>> {
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let tx = db.transaction().map_err(error)?;
    sync(&tx)?;
    let id=tx.query_row("SELECT s.card_id FROM resale_holdings h JOIN catalogue_sources s ON s.source_key='research:'||json_array('holdings',CAST(h.id AS TEXT)||'-'||h.revision) WHERE h.id=?1",[holding_id],|r|r.get(0)).optional().map_err(error)?.flatten();
    tx.commit().map_err(error)?;
    Ok(id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResultLink {
    account: String,
    template: String,
    format: String,
    item: String,
    title: String,
    card_id: i64,
    confirmed: bool,
}
#[tauri::command]
pub fn catalogue_save_result(state: State<AppState>, input: ResultLink) -> Result<()> {
    let ResultLink {
        account,
        template,
        format,
        item,
        title,
        card_id,
        confirmed,
    } = input;
    if !confirmed || !["fixed", "auction"].contains(&format.as_str()) {
        return Err("Confirm the result's exact card identity and condition.".into());
    }
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let tx = db.transaction().map_err(error)?;
    sync(&tx)?;
    if card_record(&tx, card_id)?["needs_review"] == 1 {
        return Err("Confirm the catalogue card identity before saving this result.".into());
    }
    let table = if format == "fixed" {
        "market_scans"
    } else {
        "auction_scans"
    };
    let (scan_id,raw):(i64,String)=tx.query_row(&format!("SELECT id,result_json FROM {table} WHERE account_key=?1 AND template_id=?2 ORDER BY id DESC LIMIT 1"),params![account,template],|r|Ok((r.get(0)?,r.get(1)?))).map_err(error)?;
    let value: Value = serde_json::from_str(&raw).map_err(|_| "Invalid saved scan")?;
    if !value["offers"].as_array().is_some_and(|offers| {
        offers
            .iter()
            .any(|o| o["id"] == item && o["title"] == title)
    }) {
        return Err("Result changed. Refresh research and try again.".into());
    }
    let before:Option<i64>=tx.query_row("SELECT card_id FROM catalogue_saved_results WHERE scan_kind=?1 AND scan_id=?2 AND item_id=?3",params![format,scan_id,item],|r|r.get(0)).optional().map_err(error)?;
    tx.execute("INSERT INTO catalogue_saved_results VALUES(?1,?2,?3,?4) ON CONFLICT(scan_kind,scan_id,item_id) DO UPDATE SET card_id=excluded.card_id",params![format,scan_id,item,card_id]).map_err(error)?;
    audit(
        &tx,
        "result",
        &format!("{format}:{scan_id}:{item}"),
        before.map(|id| json!(id)),
        &json!({"card_id":card_id}),
    )?;
    tx.commit().map_err(error)
}

#[tauri::command]
pub fn catalogue_open_research(
    state: State<AppState>,
    id: i64,
    source_key: Option<String>,
) -> Result<Value> {
    let mut db = state.db.try_lock().map_err(|_| "Collection busy")?;
    let tx = db.transaction().map_err(error)?;
    let c = card_record(&tx, id)?;
    if let Some(key) = source_key {
        let data:String=tx.query_row("SELECT data FROM catalogue_sources WHERE source_key=?1 AND card_id=?2 AND kind='research'",params![key,id],|r|r.get(0)).map_err(error)?;
        let data: Value = serde_json::from_str(&data).map_err(|_| "Invalid source association")?;
        let raw:String=tx.query_row("SELECT COALESCE(t.record_json,c.record_json) FROM research_targets t LEFT JOIN collection_cards c USING(account_key,template_id) WHERE t.account_key=?1 AND t.template_id=?2",params![data["account"].as_str(),data["template"].as_str()],|r|r.get(0)).map_err(error)?;
        let mut card: Value = serde_json::from_str(&raw).map_err(|_| "Invalid source research")?;
        card["pricing"] =
            json!({"fixed":[],"auction":[],"sold":[],"fixed_at":null,"auction_at":null});
        return Ok(json!({"account":data["account"],"card":card}));
    }
    if c["needs_review"] == 1 {
        return Err("Confirm the catalogue identity before opening new research.".into());
    }
    let revision: i64 = tx
        .query_row(
            "SELECT revision FROM catalogue_cards WHERE id=?1",
            [id],
            |r| r.get(0),
        )
        .map_err(error)?;
    let template = format!("catalogue-{id}-{revision}");
    let identity: Card = serde_json::from_value(c["card"].clone()).map_err(|e| e.to_string())?;
    let research = crate::epack::collection::Card {
        template_id: template.clone(),
        card_template_id: None,
        product_id: None,
        display_name: Some(identity.player.clone()),
        display_details: Some(format!(
            "{} {} {} {}",
            identity.season, identity.manufacturer, identity.set_name, identity.subset
        )),
        player_name: Some(identity.player.clone()),
        insert_name: Some(
            format!(
                "{} {} {} {}",
                identity.parallel,
                identity
                    .print_run
                    .map(|n| format!("/{n}"))
                    .unwrap_or_default(),
                if identity.autograph { "Autograph" } else { "" },
                if identity.memorabilia {
                    "Memorabilia"
                } else {
                    ""
                }
            )
            .trim()
            .into(),
        ),
        card_number: Some(identity.card_number.clone()),
        team: Some(identity.team.clone()),
        team_city: None,
        owned: 0,
        front_image_url: None,
        back_image_url: None,
        image_warning: false,
        raw: json!({}),
    };
    tx.execute("INSERT OR IGNORE INTO research_targets(account_key,template_id,record_json) VALUES('holdings',?1,?2)",params![template,serde_json::to_string(&research).unwrap()]).map_err(error)?;
    tx.execute("INSERT OR IGNORE INTO catalogue_sources(source_key,kind,card_id,data) VALUES(?1,'research',?2,?3)",params![research_key("holdings",&template),id,json!({"account":"holdings","template":template,"original":c["card"]}).to_string()]).map_err(error)?;
    let mut value = serde_json::to_value(research).unwrap();
    value["pricing"] = json!({"fixed":[],"auction":[],"sold":[],"fixed_at":null,"auction_at":null});
    tx.commit().map_err(error)?;
    Ok(json!({"account":"holdings","card":value}))
}
