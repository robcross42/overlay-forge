mod storage;
#[cfg(test)]
mod tests;

use crate::AppState;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

type Result<T> = std::result::Result<T, String>;
pub const PARSER: i64 = 1;
pub const COVERAGE: &str =
    "COMC Inventory Manager: All, unfiltered; owned-item IDs; asking and list prices";
const WINDOW: &str = "comc-collection";
const DASHBOARD: &str = "https://www.comc.com/Manage/";
const INVENTORY: &str = "https://www.comc.com/Manage/Inventory";

pub use hockey_comc_inventory::Item;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawItem {
    item_id: String,
    title: String,
    status: String,
    asking: String,
    list: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    account: Option<String>,
    error: Option<String>,
    total: Option<u32>,
    for_sale: Option<u32>,
    not_for_sale: Option<u32>,
    page: Option<u32>,
    filter: Option<String>,
    search: Option<String>,
    currency_conflict: bool,
    rows: Option<Vec<RawItem>>,
    next: Option<bool>,
    paging_supported: Option<bool>,
}

#[derive(Clone, PartialEq)]
enum Phase {
    Session,
    Inventory,
    Validate,
}
struct Job {
    id: String,
    phase: Phase,
    page: u32,
    account: String,
    total: u32,
    for_sale: u32,
    not_for_sale: u32,
    seen: HashSet<String>,
    changed: Instant,
    started: Instant,
    delay: u64,
}
#[derive(Default)]
pub struct Runtime(Mutex<Option<Job>>);

pub fn initialize(app: &tauri::AppHandle) -> Result<()> {
    storage::interrupted(
        &*app
            .state::<AppState>()
            .db
            .lock()
            .map_err(|_| "Database busy.")?,
    )?;
    app.manage(Runtime::default());
    let worker = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        let runtime = worker.state::<Runtime>();
        let timed_out = runtime.0.lock().is_ok_and(|j| {
            j.as_ref().is_some_and(|j| {
                j.changed.elapsed() > Duration::from_secs(60)
                    || j.started.elapsed() > Duration::from_secs(3600)
            })
        });
        if timed_out {
            let _=stop(&worker,"partial","Page timeout or scan time limit. Start a fresh scan; saved complete baseline is unchanged.");
        }
    });
    Ok(())
}

fn account_key(name: &str) -> Result<String> {
    if name.is_empty()
        || name.len() > 100
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err("COMC account identity could not be verified.".into());
    }
    Ok(format!(
        "{:x}",
        Sha256::digest(format!("comc:{}", name.to_ascii_lowercase()).as_bytes())
    ))
}

fn amount(raw: &str) -> Result<Option<i64>> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let pattern =
        regex::Regex::new(r"^(?:USD\s*|US\$|\$)?((?:\d{1,3}(?:,\d{3})+|\d+))(?:\.(\d{1,2}))?$")
            .unwrap();
    let cap = pattern.captures(raw).ok_or("Unsupported COMC USD price.")?;
    let whole = cap[1]
        .replace(',', "")
        .parse::<i64>()
        .map_err(|_| "Invalid COMC price.")?;
    let cents = cap
        .get(2)
        .map(|m| format!("{:0<2}", m.as_str()).parse::<i64>())
        .transpose()
        .map_err(|_| "Invalid cents.")?
        .unwrap_or(0);
    whole
        .checked_mul(100)
        .and_then(|v| v.checked_add(cents))
        .filter(|v| *v <= 1_000_000_000)
        .map(Some)
        .ok_or("COMC price exceeds supported range.".into())
}

fn normalize(row: RawItem, observed: &str) -> Result<Item> {
    let display_status = row.status.split_whitespace().collect::<Vec<_>>().join(" ");
    let status = ["For Sale", "Not For Sale", "Ready to Ship"]
        .into_iter()
        .find(|s| s.eq_ignore_ascii_case(&display_status))
        .ok_or("Unsupported COMC listing status.")?;
    if row.item_id.is_empty()
        || row.item_id.len() > 20
        || !row.item_id.bytes().all(|b| b.is_ascii_digit())
        || row.title.trim().is_empty()
        || row.title.len() > 1024
        || row.asking.len() > 40
        || row.list.len() > 40
        || row.status.len() > 128
    {
        return Err("Unsupported COMC owned-item identity or status.".into());
    }
    let asking = if status == "For Sale" {
        amount(&row.asking)?
    } else {
        None
    };
    let list = if status == "For Sale" {
        amount(&row.list)?
    } else {
        None
    };
    if status == "For Sale" && (asking.is_none() || list.is_none()) {
        return Err("A for-sale item has no verifiable price.".into());
    }
    Ok(Item {
        url: format!("https://www.comc.com/item/{}", row.item_id),
        item_id: row.item_id,
        title: row.title,
        status: status.into(),
        asking_cents: if status == "For Sale" { asking } else { None },
        list_cents: if status == "For Sale" { list } else { None },
        raw_asking: row.asking,
        raw_list: row.list,
        observed_at: observed.into(),
    })
}

fn inventory_url(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("www.comc.com")
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && ["/Manage/Inventory", "/Manage/Inventory.aspx"].contains(&url.path())
}
fn dashboard_url(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("www.comc.com")
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && ["/Manage/", "/Manage/Default.aspx", "/Manage"].contains(&url.path())
}

fn connect(app: tauri::AppHandle) -> Result<()> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        window
            .unminimize()
            .map_err(|_| "Cannot restore collection browser.")?;
        window
            .show()
            .map_err(|_| "Cannot show collection browser.")?;
        window
            .set_focus()
            .map_err(|_| "Cannot focus collection browser.")?;
        return Ok(());
    }
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|_| "App data unavailable.")?
        .join("comc-browser");
    let navigation_app = app.clone();
    WebviewWindowBuilder::new(&app,WINDOW,WebviewUrl::External(DASHBOARD.parse().unwrap()))
        .title("COMC Collection · Hockey Card Companion").inner_size(1100.,800.).data_directory(directory)
        .on_navigation(move |url|{
            let active=navigation_app.state::<Runtime>().0.lock().is_ok_and(|g|g.is_some());
            let allowed=url.scheme()=="https"&&url.port_or_known_default()==Some(443)&&url.username().is_empty()&&url.password().is_none()
                &&[Some("www.comc.com"),Some("signin.comc.com")].contains(&url.host_str());
            let allowed=allowed&&(!active||inventory_url(url)||dashboard_url(url));
            if active&&!allowed {let _=stop(&navigation_app,"needs_sign_in","Sign-in or an unexpected redirect interrupted the scan. Show the browser explicitly, sign in and start again.");}
            crate::diagnostics::browser_event(true,"collection_navigation",json!({"url":crate::diagnostics::safe_url(url.as_str()),"allowed":allowed}));
            allowed
        })
        .on_page_load(|window,payload|{
            if payload.event()!=tauri::webview::PageLoadEvent::Finished {return;}
            crate::diagnostics::browser_event(false,"collection_page_load",json!({"url":crate::diagnostics::safe_url(payload.url().as_str()),"http_status_observed":false}));
            let app=window.app_handle();
            let runtime=app.state::<Runtime>();
            let Ok(mut guard)=runtime.0.lock() else{return;};
            let Some(job)=guard.as_mut() else{return;};
            let valid=if job.phase==Phase::Inventory {inventory_url(payload.url())}else{dashboard_url(payload.url())};
            if !valid {
                drop(guard);
                let _=stop(app,"needs_sign_in","Unexpected page or sign-in redirect. Open the browser explicitly, sign in, then start a fresh scan.");
                return;
            }
            job.changed=Instant::now();
            let script=include_str!("capture.js").replace("__SCAN__",&json!(job.id).to_string()).replace("__PAGE__",&job.page.to_string()).replace("__DASHBOARD__",if job.phase==Phase::Inventory{"false"}else{"true"});
            drop(guard);
            if window.eval(script).is_err(){let _=stop(app,"failed","Cannot extract the collection page.");}
        }).build().map_err(|_|"Cannot open COMC collection browser.")?;
    Ok(())
}

#[tauri::command]
pub async fn comc_collection_connect(app: tauri::AppHandle) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || connect(app))
        .await
        .map_err(|_| "Collection browser worker failed.")?
}

#[tauri::command]
pub fn comc_collection_scan(app: tauri::AppHandle, delay_seconds: u64) -> Result<String> {
    if !(1..=10).contains(&delay_seconds) {
        return Err("Choose a page delay from 1 to 10 seconds.".into());
    }
    let runtime = app.state::<Runtime>();
    let mut guard = runtime.0.lock().map_err(|_| "Scanner busy.")?;
    if let Some(job) = guard.as_ref() {
        return Ok(job.id.clone());
    }
    let window = app
        .get_webview_window(WINDOW)
        .ok_or("Connect/sign in first. Scans never open a browser window automatically.")?;
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Clock unavailable.")?
        .as_nanos()
        .to_string();
    storage::start(
        &*app
            .state::<AppState>()
            .db
            .lock()
            .map_err(|_| "Database busy.")?,
        &id,
    )?;
    *guard = Some(Job {
        id: id.clone(),
        phase: Phase::Session,
        page: 0,
        account: String::new(),
        total: 0,
        for_sale: 0,
        not_for_sale: 0,
        seen: HashSet::new(),
        changed: Instant::now(),
        started: Instant::now(),
        delay: delay_seconds,
    });
    drop(guard);
    crate::diagnostics::event(
        "collection_scan_started",
        json!({"scan_id":id,"delay_seconds":delay_seconds,"coverage":COVERAGE}),
    );
    if window.navigate(DASHBOARD.parse().unwrap()).is_err() {
        stop(&app, "failed", "Cannot navigate to the COMC dashboard.")?;
        return Err("COMC navigation failed.".into());
    }
    app.emit("comc-collection-changed", ()).ok();
    Ok(id)
}

pub fn stop(app: &tauri::AppHandle, state: &str, message: &str) -> Result<()> {
    let runtime = app.state::<Runtime>();
    let mut guard = runtime.0.lock().map_err(|_| "Scanner busy.")?;
    let Some(job) = guard.as_ref() else {
        return Ok(());
    };
    let appstate = app.state::<AppState>();
    let mut db = appstate.db.lock().map_err(|_| "Database busy.")?;
    storage::finish(&mut db, &job.id, state, message)?;
    let completed_pages = db
        .query_row(
            "SELECT pages FROM comc_collection_scans WHERE id=?1",
            [&job.id],
            |r| r.get::<_, u32>(0),
        )
        .ok();
    crate::diagnostics::event(
        "collection_scan_finished",
        json!({"scan_id":job.id,"state":state,"pages":completed_pages,"items":job.seen.len()}),
    );
    *guard = None;
    drop(guard);
    drop(db);
    app.emit("comc-collection-changed", ()).ok();
    Ok(())
}

#[tauri::command]
pub fn comc_collection_cancel(app: tauri::AppHandle) -> Result<()> {
    stop(
        &app,
        "cancelled",
        "Cancelled. Partial observations are provisional; the complete baseline is preserved.",
    )
}

#[tauri::command]
pub fn comc_collection_snapshot(
    state: State<AppState>,
    selected: Option<String>,
    filter: String,
    offset: u32,
) -> Result<Value> {
    let db = state.db.lock().map_err(|_| "Database busy.")?;
    let mut snapshot = storage::snapshot(&db, selected.as_deref(), &filter, offset)?;
    snapshot["legacy_ambiguous_records"] = json!(db
        .query_row(
            "SELECT count(*) FROM comc_snapshots WHERE currency<>'USD'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .map_err(|_| "Cannot read legacy currency status.")?);
    Ok(snapshot)
}

#[tauri::command]
pub fn comc_collection_ingest(
    app: tauri::AppHandle,
    window: WebviewWindow,
    scan: String,
    page: u32,
    payload: String,
) -> Result<()> {
    let result = ingest(app.clone(), window, scan.clone(), page, payload);
    if result.is_err() {
        let current = app
            .state::<Runtime>()
            .0
            .lock()
            .is_ok_and(|g| g.as_ref().is_some_and(|j| j.id == scan && j.page == page));
        if current {
            let _=stop(&app,"partial","Collection verification failed. Start a fresh scan; the complete baseline is preserved.");
        }
    }
    result
}

fn ingest(
    app: tauri::AppHandle,
    window: WebviewWindow,
    scan: String,
    page: u32,
    payload: String,
) -> Result<()> {
    if window.label() != WINDOW || scan.len() > 64 || payload.len() > 512 * 1024 {
        return Err("Invalid collection bridge payload.".into());
    }
    let url = window
        .url()
        .map_err(|_| "Cannot verify collection browser.")?;
    let runtime = app.state::<Runtime>();
    let mut guard = runtime.0.lock().map_err(|_| "Scanner busy.")?;
    let job = guard.as_mut().ok_or("No active collection scan.")?;
    if job.id != scan || job.page != page {
        return Err("Expired collection response.".into());
    }
    if if job.phase == Phase::Inventory {
        !inventory_url(&url)
    } else {
        !dashboard_url(&url)
    } {
        return Err("Invalid collection page origin.".into());
    }
    let data: Page = match serde_json::from_str(&payload) {
        Ok(v) => v,
        Err(_) => {
            drop(guard);
            stop(&app, "partial", "Collection extraction schema changed.")?;
            return Err("Invalid collection extraction.".into());
        }
    };
    if data.error.is_some() || data.currency_conflict {
        let code = match data.error.as_deref() {
            Some("needs_sign_in") => "needs_sign_in",
            Some("unsupported_layout") => "unsupported_layout",
            Some("page_limit") => "page_limit",
            Some("item_identity") => "item_identity",
            Some("item_fields") => "item_fields",
            Some("item_row") => "item_row",
            Some("field_limit") => "field_limit",
            Some("layout_or_page_timeout") => "layout_or_page_timeout",
            _ => "unsupported_inventory_fields",
        };
        crate::diagnostics::browser_event(
            false,
            "collection_extraction_rejected",
            json!({"scan_id":scan,"page":page,"reason":code,"currency_conflict":data.currency_conflict}),
        );
        let state = if data.error.as_deref() == Some("needs_sign_in") {
            "needs_sign_in"
        } else {
            "partial"
        };
        drop(guard);
        stop(&app,state,"Authentication challenge, currency conflict or unsupported page layout. Check the browser; no complete baseline was replaced.")?;
        return Ok(());
    }
    let label = data
        .account
        .as_deref()
        .ok_or("No positively authenticated account signal.")?;
    let key = account_key(label)?;
    if job.phase != Phase::Session && job.account != key {
        drop(guard);
        stop(
            &app,
            "partial",
            "Account changed during the scan. Start a fresh baseline for the new account.",
        )?;
        return Ok(());
    }
    let appstate = app.state::<AppState>();
    let mut db = appstate.db.lock().map_err(|_| "Database busy.")?;
    let destination;
    if job.phase == Phase::Session || job.phase == Phase::Validate {
        let total = data
            .total
            .filter(|v| *v <= 60000)
            .ok_or("Inventory total unavailable.")?;
        let for_sale = data.for_sale.ok_or("For-sale total unavailable.")?;
        let not_for_sale = data.not_for_sale.ok_or("Not-for-sale total unavailable.")?;
        if for_sale.checked_add(not_for_sale) != Some(total) {
            drop(db);
            drop(guard);
            stop(&app, "partial", "Dashboard totals are inconsistent.")?;
            return Ok(());
        }
        if job.phase == Phase::Validate {
            let consistent = job.total == total
                && job.for_sale == for_sale
                && job.not_for_sale == not_for_sale
                && job.seen.len() == total as usize;
            drop(db);
            drop(guard);
            return stop(
                &app,
                if consistent { "complete" } else { "partial" },
                if consistent {
                    "Complete observation interval. Prices are from fresh Inventory Manager pages; marketplace search summaries may lag."
                } else {
                    "Inventory totals changed during the scan. Observations are provisional; rescan before comparison."
                },
            );
        }
        storage::session(&db, &job.id, &key, label, total)?;
        job.account = key;
        job.total = total;
        job.for_sale = for_sale;
        job.not_for_sale = not_for_sale;
        job.page = 1;
        job.phase = Phase::Inventory;
        destination = Some(INVENTORY);
    } else {
        if data.page != Some(page)
            || data.filter.as_deref() != Some("All")
            || data.search.as_deref() != Some("")
            || data.paging_supported != Some(true)
        {
            drop(db);
            drop(guard);
            stop(&app,"partial","Inventory filters or pagination are unsupported. All items with a blank search are required.")?;
            return Ok(());
        }
        let rows = data.rows.ok_or("Inventory rows missing.")?;
        if rows.len() > 500 || (rows.is_empty() && job.total > 0) || job.page > 1000 {
            drop(db);
            drop(guard);
            stop(&app, "partial", "Unexpected inventory page size or limit.")?;
            return Ok(());
        }
        let observed: String = db
            .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
                r.get(0)
            })
            .map_err(|_| "Clock unavailable.")?;
        let rows: Vec<Item> = match rows
            .into_iter()
            .map(|row| {
                let price=|raw:&str| if raw.len()<=40&&raw.bytes().all(|b|b"0123456789$., USD".contains(&b)){json!(raw)}else{json!("[unrecognized format]")};
                let diagnostic=json!({"scan_id":scan,"page":page,"item_id":if row.item_id.len()<=20&&row.item_id.bytes().all(|b|b.is_ascii_digit()){row.item_id.as_str()}else{"[invalid]"},"title_bytes":row.title.len(),"status_bytes":row.status.len(),"non_ascii_status_whitespace":row.status.chars().any(|c|c.is_whitespace()&&!c.is_ascii()),"asking":price(&row.asking),"list":price(&row.list)});
                let result=normalize(row,&observed);
                if let Err(reason)=&result {crate::diagnostics::browser_event(false,"collection_item_rejected",json!({"reason":reason,"fields":diagnostic}));}
                result
            })
            .collect()
        {
            Ok(rows) => rows,
            Err(_) => {
                drop(db);
                drop(guard);
                stop(
                    &app,
                    "partial",
                    "An owned-item ID, status or exact USD price could not be parsed.",
                )?;
                return Ok(());
            }
        };
        let mut unique = HashSet::new();
        if rows
            .iter()
            .any(|r| job.seen.contains(&r.item_id) || !unique.insert(r.item_id.clone()))
            || job.seen.len() + rows.len() > 60000
        {
            drop(db);
            drop(guard);
            stop(&app,"partial","Repeated inventory results or item limit. Previous complete baseline is unchanged.")?;
            return Ok(());
        }
        if let Err(error) = storage::page(&mut db, &job.id, page, &rows) {
            drop(db);
            drop(guard);
            stop(
                &app,
                "failed",
                "Database transaction failed. Previous complete baseline is unchanged.",
            )?;
            return Err(error);
        }
        job.seen.extend(unique);
        crate::diagnostics::browser_event(
            false,
            "collection_page_accepted",
            json!({"scan_id":scan,"page":page,"item_count":rows.len(),"total_seen":job.seen.len(),"currency":"USD","sample":rows.iter().take(10).map(|r|json!({"item_id":r.item_id,"asking_cents":r.asking_cents,"list_cents":r.list_cents,"status":r.status})).collect::<Vec<_>>()}),
        );
        match data.next {
            Some(true) if job.seen.len() < job.total as usize && page < 1000 => {
                job.page += 1;
                destination = None;
            }
            Some(false) if job.seen.len() == job.total as usize => {
                job.phase = Phase::Validate;
                job.page = 0;
                db.execute(
                    "UPDATE comc_collection_scans SET state='validating' WHERE id=?1",
                    [&job.id],
                )
                .map_err(|_| "Cannot save scan state.")?;
                destination = Some(DASHBOARD);
            }
            _ => {
                drop(db);
                drop(guard);
                stop(
                    &app,
                    "partial",
                    "Pagination did not reconcile with the owned-item total.",
                )?;
                return Ok(());
            }
        }
    }
    job.changed = Instant::now();
    let next_page = job.page;
    let delay = job.delay;
    let phase = job.phase.clone();
    drop(db);
    drop(guard);
    app.emit("comc-collection-changed", ()).ok();
    let worker = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(Duration::from_secs(delay));
        let runtime = worker.state::<Runtime>();
        let Ok(guard) = runtime.0.lock() else {
            return;
        };
        if !guard
            .as_ref()
            .is_some_and(|j| j.id == scan && j.page == next_page && j.phase == phase)
        {
            return;
        }
        let Some(window) = worker.get_webview_window(WINDOW) else {
            return;
        };
        drop(guard);
        let result = if let Some(url) = destination {
            window.navigate(url.parse().unwrap())
        } else {
            window.eval(include_str!("next.js").replace("__PAGE__", &next_page.to_string()))
        };
        if result.is_err() {
            let _ = stop(&worker, "partial", "Collection navigation failed.");
        } else if destination.is_none() {
            std::thread::sleep(Duration::from_secs(3));
            let runtime = worker.state::<Runtime>();
            let ready = runtime.0.lock().is_ok_and(|g| {
                g.as_ref().is_some_and(|j| {
                    j.id == scan && j.page == next_page && j.phase == Phase::Inventory
                })
            });
            if ready {
                let script = include_str!("capture.js")
                    .replace("__SCAN__", &json!(scan).to_string())
                    .replace("__PAGE__", &next_page.to_string())
                    .replace("__DASHBOARD__", "false");
                let _ = window.eval(script);
            }
        }
    });
    Ok(())
}
