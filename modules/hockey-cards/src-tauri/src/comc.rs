use crate::AppState;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;
type Result<T> = std::result::Result<T, String>;
fn db_error(_: rusqlite::Error) -> String {
    "Cannot access COMC data.".into()
}
#[derive(Default)]
pub struct Runtime {
    pub running: bool,
    pub page: u8,
    pub run: String,
    pub currency: String,
    pub seen: HashSet<String>,
    pub changed: Option<Instant>,
}
pub struct ComcState(pub Mutex<Runtime>);
fn digit(value: &str) -> bool {
    !value.is_empty() && value.len() <= 32 && value.bytes().all(|b| b.is_ascii_digit())
}
fn page_url(page: u8) -> String {
    if page == 1 {
        "https://www.comc.com/Cards/Hockey,sr".into()
    } else {
        format!("https://www.comc.com/Cards/Hockey,sr,p{page}")
    }
}
fn valid_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some("www.comc.com")
            && u.username().is_empty()
            && u.password().is_none()
            && u.port_or_known_default() == Some(443)
            && u.path().starts_with("/Cards/Hockey/")
            && u.query().is_none()
            && u.fragment().is_none()
    })
}
fn pause(app: &tauri::AppHandle, message: &str) {
    crate::diagnostics::event("comc_scan_paused", json!({"state":"paused"}));
    if let Ok(mut state) = app.state::<ComcState>().0.lock() {
        state.running = false;
    }
    if let Ok(db) = app.state::<AppState>().db.lock() {
        db.execute(
            "UPDATE monitoring_settings SET enabled=0,status=?1 WHERE id=1",
            [message],
        )
        .ok();
    }
    app.emit("comc-changed", ()).ok();
}
fn connect(app: tauri::AppHandle, show: bool) -> Result<()> {
    if let Some(window) = app.get_webview_window("comc") {
        if !show {
            return Ok(());
        }
        window
            .unminimize()
            .map_err(|_| "Cannot restore COMC browser.")?;
        window.show().map_err(|_| "Cannot show COMC browser.")?;
        window.set_focus().ok();
        return Ok(());
    }
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|_| "App data unavailable.")?
        .join("comc-browser");
    WebviewWindowBuilder::new(
        &app,
        "comc",
        WebviewUrl::External(page_url(1).parse().unwrap()),
    )
    .title("COMC · Hockey Card Companion")
    .inner_size(1100., 800.)
    .visible(show)
    .focused(show)
    .data_directory(directory)
    .on_navigation(|url| {
        crate::diagnostics::browser_event(true, "webview_navigation_requested", json!({"window":"comc","url":crate::diagnostics::safe_url(url.as_str())}));
        url.scheme() == "https"
            && [Some("www.comc.com"), Some("signin.comc.com")].contains(&url.host_str())
    })
    .on_page_load(|window, payload| {
        crate::diagnostics::browser_event(false, "webview_page_load", json!({"window":"comc","url":crate::diagnostics::safe_url(payload.url().as_str()),"phase":if payload.event()==tauri::webview::PageLoadEvent::Finished {"finished"}else{"started"},"http_status_observed":false}));
        if payload.event() != tauri::webview::PageLoadEvent::Finished {
            return;
        }
        let app = window.app_handle();
        let state = app.state::<ComcState>();
        let Ok(runtime) = state.0.lock() else {
            return;
        };
        if !runtime.running {
            return;
        }
        if payload.url().as_str() != page_url(runtime.page) {
            drop(runtime);
            pause(
                app,
                "COMC navigation needs attention. Reconnect and scan again.",
            );
            return;
        }
        let script = include_str!("comc_capture.js")
            .replace("__RUN__", &json!(runtime.run).to_string())
            .replace("__PAGE__", &runtime.page.to_string())
            .replace("__CURRENCY__", &json!(runtime.currency).to_string());
        drop(runtime);
        if window.eval(script).is_err() {
            pause(app, "Cannot read the COMC page.");
        }
    })
    .build()
    .map_err(|_| "Cannot open dedicated COMC browser.")?;
    Ok(())
}
#[tauri::command]
pub async fn comc_connect(app: tauri::AppHandle) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || connect(app, true))
        .await
        .map_err(|_| "COMC browser worker failed.")?
}
#[tauri::command]
pub fn comc_scan(app: tauri::AppHandle) -> Result<()> {
    let window = app
        .get_webview_window("comc")
        .ok_or("Open the COMC browser first.")?;
    {
        let state = app.state::<ComcState>();
        let mut runtime = state.0.lock().map_err(|_| "Scanner busy.")?;
        if runtime.running {
            return Err("COMC scan already running.".into());
        }
        runtime.running = true;
        runtime.page = 1;
        runtime.currency = "USD".into();
        runtime.run = format!(
            "{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| "Clock unavailable.")?
                .as_nanos()
        );
        runtime.seen.clear();
        runtime.changed = Some(Instant::now());
        crate::diagnostics::event(
            "comc_scan_started",
            json!({"scan_id":runtime.run,"currency":runtime.currency,"coverage":"public_recently_added_hockey","page":1}),
        );
    }
    app.state::<AppState>()
        .db
        .lock()
        .map_err(|_| "Database busy.")?
        .execute(
            "UPDATE monitoring_settings SET status='Scanning page 1' WHERE id=1",
            [],
        )
        .map_err(db_error)?;
    if window.navigate(page_url(1).parse().unwrap()).is_err() {
        pause(&app, "COMC navigation failed.");
        return Err("COMC navigation failed.".into());
    }
    app.emit("comc-changed", ()).ok();
    Ok(())
}
#[tauri::command]
pub fn comc_pause(app: tauri::AppHandle) {
    pause(&app, "Paused");
}
#[tauri::command]
pub fn comc_settings(
    state: State<AppState>,
    runtime: State<ComcState>,
    enabled: bool,
    interval_minutes: u32,
) -> Result<()> {
    if runtime.0.lock().map_err(|_| "Scanner busy.")?.running {
        return Err("Pause the COMC scan before changing monitoring settings.".into());
    }
    if !(5..=1440).contains(&interval_minutes) {
        return Err("Choose an interval between 5 and 1440 minutes.".into());
    }
    state
        .db
        .try_lock()
        .map_err(|_| "Database busy.")?
        .execute(
            "UPDATE monitoring_settings SET enabled=?1,interval_minutes=?2,currency='USD' WHERE id=1",
            params![enabled, interval_minutes],
        )
        .map_err(db_error)?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Product {
    product_id: String,
    condition: String,
    title: String,
    url: String,
    amount: String,
    currency: String,
    copies: Option<u32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    rows: Option<Vec<Product>>,
    next: Option<String>,
    error: Option<String>,
}
#[tauri::command]
pub fn comc_ingest(
    app: tauri::AppHandle,
    window: WebviewWindow,
    run: String,
    page: u8,
    payload: Page,
) -> Result<()> {
    // Untrusted remote content may call only this bridge; bind it to its current scan/page.
    if window.label() != "comc"
        || window.url().map_err(|_| "Invalid browser.")?.as_str() != page_url(page)
    {
        return Err("Invalid COMC bridge origin.".into());
    }
    let state = app.state::<ComcState>();
    let mut runtime = state.0.lock().map_err(|_| "Scanner busy.")?;
    if !runtime.running || runtime.run != run || runtime.page != page {
        return Err("Expired COMC scan page.".into());
    }
    if payload.error.is_some() {
        drop(runtime);
        pause(
            &app,
            "COMC page blocked, currency changed or layout unsupported. Check the browser.",
        );
        return Ok(());
    }
    let Some(rows) = payload.rows else {
        drop(runtime);
        pause(&app, "COMC listing data was missing.");
        return Err("Missing COMC rows.".into());
    };
    if rows.is_empty() || rows.len() > 100 {
        drop(runtime);
        pause(&app, "COMC page size was unexpected.");
        return Err("Invalid COMC page size.".into());
    }
    let row_count = rows.len();
    let mut normalized = Vec::new();
    let mut unique = HashSet::new();
    for row in rows {
        let Some(amount) = crate::market::cents(&row.amount).filter(|v| *v <= 1_000_000_000) else {
            drop(runtime);
            pause(&app, "COMC asking price could not be confirmed.");
            return Err("Invalid asking price.".into());
        };
        let amount = amount as i64;
        if !digit(&row.product_id)
            || !digit(&row.condition)
            || row.title.trim().is_empty()
            || row.title.len() > 1024
            || row.url.len() > 2048
            || !valid_url(&row.url)
            || row.currency != runtime.currency
            || row.copies.is_some_and(|v| v > 1_000_000)
            || row.url.rsplit('/').next() != Some(row.product_id.as_str())
        {
            drop(runtime);
            pause(&app, "COMC product or currency could not be confirmed.");
            return Err("Invalid COMC product.".to_owned());
        }
        let key = format!("{}:{}", row.product_id, row.condition);
        if runtime.seen.contains(&key) || !unique.insert(key) {
            drop(runtime);
            pause(
                &app,
                "Repeated COMC results; scan paused to avoid incomplete coverage.",
            );
            return Err("Repeated COMC page/results.".into());
        }
        normalized.push((row, amount));
    }
    let appstate = app.state::<AppState>();
    let mut db = appstate.db.lock().map_err(|_| "Database busy.")?;
    let tx = db.transaction().map_err(db_error)?;
    for (row, amount) in &normalized {
        let previous:Option<(i64,String,Option<u32>)>=tx.query_row("SELECT amount,currency,copies FROM comc_products WHERE product_id=?1 AND condition=?2",params![row.product_id,row.condition],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(db_error)?;
        tx.execute("INSERT INTO comc_products(product_id,condition,title,url,currency,amount,copies) VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(product_id,condition) DO UPDATE SET title=excluded.title,url=excluded.url,currency=excluded.currency,amount=excluded.amount,copies=excluded.copies,last_seen=CURRENT_TIMESTAMP",params![row.product_id,row.condition,row.title,row.url,row.currency,amount,row.copies]).map_err(db_error)?;
        if previous.as_ref() != Some(&(*amount, row.currency.clone(), row.copies)) {
            tx.execute("INSERT INTO comc_snapshots(product_id,condition,amount,currency,copies) VALUES(?1,?2,?3,?4,?5)",params![row.product_id,row.condition,amount,row.currency,row.copies]).map_err(db_error)?;
        }
    }
    tx.commit().map_err(db_error)?;
    crate::diagnostics::browser_event(
        false,
        "comc_page_accepted",
        json!({
            "scan_id":run,"page":page,"row_count":row_count,"sample_limit":10,
            "rows":normalized.iter().take(10).map(|(row, amount)|json!({"product_id":row.product_id,"condition":row.condition,"amount_cents":amount,"currency":row.currency,"copies":row.copies})).collect::<Vec<_>>()
        }),
    );
    runtime.seen.extend(unique);
    runtime.changed = Some(Instant::now());
    let next = payload.next;
    let continuing = page < 10 && next.is_some();
    if continuing && next.as_deref() != Some(&format!("/Cards/Hockey,sr,p{}", page + 1)) {
        drop(db);
        drop(runtime);
        pause(&app, "Unexpected COMC pagination.");
        return Err("Unexpected next page.".into());
    }
    if continuing {
        runtime.page += 1;
        db.execute(
            "UPDATE monitoring_settings SET status=?1 WHERE id=1",
            [format!("Scanning page {}", runtime.page)],
        )
        .map_err(db_error)?;
    } else {
        runtime.running = false;
        db.execute(
            "UPDATE monitoring_settings SET last_scan=CURRENT_TIMESTAMP,status=?1 WHERE id=1",
            [format!("Complete · {} grouped results", runtime.seen.len())],
        )
        .map_err(db_error)?;
    }
    drop(db);
    drop(runtime);
    evaluate(&app)?;
    app.emit("comc-changed", ()).ok();
    if continuing {
        let worker = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            std::thread::sleep(Duration::from_secs(1));
            let state = worker.state::<ComcState>();
            let Ok(runtime) = state.0.lock() else {
                return;
            };
            if runtime.running && runtime.run == run {
                if let Some(window) = worker.get_webview_window("comc") {
                    window
                        .navigate(page_url(runtime.page).parse().unwrap())
                        .ok();
                }
            }
        });
    }
    Ok(())
}
pub fn evaluate(app: &tauri::AppHandle) -> Result<()> {
    let state = app.state::<AppState>();
    let mut db = state.db.lock().map_err(|_| "Database busy.")?;
    let rows = {
        let mut stmt=db.prepare("SELECT p.product_id,p.condition,p.title,p.url,p.amount,p.currency,w.amount,w.version,p.last_seen FROM comc_products p JOIN watches w USING(product_id,condition) WHERE p.currency='USD' AND p.currency=w.currency AND p.last_seen>=datetime('now','-'||(SELECT interval_minutes*2 FROM monitoring_settings WHERE id=1)||' minutes') AND p.amount<=w.amount AND (w.lowest_alerted IS NULL OR p.amount<w.lowest_alerted)").map_err(db_error)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, String>(8)?,
                ))
            })
            .map_err(db_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db_error)?;
        rows
    };
    let tx = db.transaction().map_err(db_error)?;
    for (product, condition, title, url, amount, currency, limit, version, observed) in &rows {
        tx.execute("INSERT INTO deal_alerts(product_id,condition,title,url,amount,currency,watch_limit,watch_version,observed_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![product,condition,title,url,amount,currency,limit,version,observed]).map_err(db_error)?;
        tx.execute(
            "UPDATE watches SET lowest_alerted=?3 WHERE product_id=?1 AND condition=?2",
            params![product, condition, amount],
        )
        .map_err(db_error)?;
    }
    tx.commit().map_err(db_error)?;
    let pending = {
        let mut stmt=db.prepare("SELECT id,title,amount,currency FROM deal_alerts WHERE notification_status='pending' AND currency='USD' ORDER BY id LIMIT 1000").map_err(db_error)?;
        let values = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(db_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db_error)?;
        values
    };
    // Claim pending alerts while holding the DB lock so concurrent evaluations
    // cannot submit the same notification twice. Interrupted submissions remain visible.
    for (id, _, _, _) in &pending {
        db.execute("UPDATE deal_alerts SET notification_status='submitting' WHERE id=?1 AND notification_status='pending'",[id]).map_err(db_error)?;
    }
    drop(db);
    for (id, title, amount, currency) in pending {
        let status = if app
            .notification()
            .builder()
            .title("COMC watch price reached")
            .body(format!(
                "{title}\n{currency} {:.2} · Open COMC New Additions to review",
                amount as f64 / 100.
            ))
            .show()
            .is_ok()
        {
            "submitted"
        } else {
            "blocked"
        };
        state
            .db
            .lock()
            .map_err(|_| "Database busy.")?
            .execute(
                "UPDATE deal_alerts SET notification_status=?2 WHERE id=?1",
                params![id, status],
            )
            .map_err(db_error)?;
    }
    Ok(())
}
#[tauri::command]
pub fn comc_watch(
    app: tauri::AppHandle,
    product: String,
    condition: String,
    amount: Option<String>,
    currency: String,
) -> Result<()> {
    if !digit(&product) || !digit(&condition) || !["USD", "CAD"].contains(&currency.as_str()) {
        return Err("Invalid watch.".into());
    }
    {
        let state = app.state::<AppState>();
        let db = state.db.lock().map_err(|_| "Database busy.")?;
        if let Some(amount) = amount {
            let limit = crate::market::cents(&amount)
                .filter(|v| *v > 0 && *v <= 1_000_000_000)
                .ok_or("Invalid watch limit.")? as i64;
            db.execute("INSERT INTO watches(product_id,condition,amount,currency) VALUES(?1,?2,?3,?4) ON CONFLICT(product_id,condition) DO UPDATE SET amount=excluded.amount,currency=excluded.currency,version=watches.version+1,lowest_alerted=NULL WHERE watches.amount!=excluded.amount OR watches.currency!=excluded.currency",params![product,condition,limit,currency]).map_err(db_error)?;
        } else {
            db.execute(
                "DELETE FROM watches WHERE product_id=?1 AND condition=?2",
                params![product, condition],
            )
            .map_err(db_error)?;
        }
    }
    evaluate(&app)?;
    app.emit("comc-changed", ()).ok();
    Ok(())
}
#[tauri::command]
pub fn comc_link(
    state: State<AppState>,
    account: String,
    template: String,
    product: String,
    condition: String,
) -> Result<()> {
    if (account != crate::resale::ACCOUNT && !crate::epack::collection::valid_account(&account))
        || !crate::epack::collection::valid_id(&template)
        || !digit(&product)
        || !digit(&condition)
    {
        return Err("Invalid product link.".into());
    }
    let db = state.db.try_lock().map_err(|_| "Database busy.")?;
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM comc_products WHERE product_id=?1 AND condition=?2)",
            params![product, condition],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    if !exists {
        return Err("Select an observed COMC product and condition first.".to_owned());
    }
    db.execute("INSERT INTO product_links(account_key,template_id,product_id,condition) VALUES(?1,?2,?3,?4) ON CONFLICT(account_key,template_id) DO UPDATE SET product_id=excluded.product_id,condition=excluded.condition",params![account,template,product,condition]).map_err(db_error)?;
    Ok(())
}
#[tauri::command]
pub fn comc_snapshot(state: State<AppState>) -> Result<Value> {
    let db = state.db.try_lock().map_err(|_| "Database busy.")?;
    let settings:Value=db.query_row("SELECT enabled,interval_minutes,currency,last_scan,status FROM monitoring_settings WHERE id=1",[],|r|Ok(json!({"enabled":r.get::<_,bool>(0)?,"interval_minutes":r.get::<_,u32>(1)?,"currency":r.get::<_,Option<String>>(2)?,"last_scan":r.get::<_,Option<String>>(3)?,"status":r.get::<_,String>(4)?}))).map_err(db_error)?;
    let mut stmt=db.prepare("SELECT p.product_id,p.condition,p.title,p.url,p.currency,p.amount,p.copies,p.first_seen,p.last_seen,w.amount,w.currency FROM comc_products p LEFT JOIN watches w USING(product_id,condition) ORDER BY p.first_seen DESC,p.product_id DESC LIMIT 20000").map_err(db_error)?;
    let products=stmt.query_map([],|r|Ok(json!({"product_id":r.get::<_,String>(0)?,"condition":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?,"url":r.get::<_,String>(3)?,"currency":r.get::<_,String>(4)?,"amount":r.get::<_,i64>(5)?,"copies":r.get::<_,Option<u32>>(6)?,"first_seen":r.get::<_,String>(7)?,"last_seen":r.get::<_,String>(8)?,"watch_limit":r.get::<_,Option<i64>>(9)?,"watch_currency":r.get::<_,Option<String>>(10)?}))).map_err(db_error)?.collect::<std::result::Result<Vec<_>,_>>().map_err(db_error)?;
    let mut stmt=db.prepare("SELECT id,title,url,amount,currency,watch_limit,observed_at,notification_status FROM deal_alerts ORDER BY id DESC LIMIT 1000").map_err(db_error)?;
    let alerts=stmt.query_map([],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"title":r.get::<_,String>(1)?,"url":r.get::<_,String>(2)?,"amount":r.get::<_,i64>(3)?,"currency":r.get::<_,String>(4)?,"watch_limit":r.get::<_,i64>(5)?,"observed_at":r.get::<_,String>(6)?,"notification_status":r.get::<_,String>(7)?}))).map_err(db_error)?.collect::<std::result::Result<Vec<_>,_>>().map_err(db_error)?;
    Ok(json!({"settings":settings,"products":products,"alerts":alerts}))
}
pub fn monitor(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut attempt = Instant::now();
        let mut was_enabled = false;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let state = app.state::<ComcState>();
            let timeout = state.0.lock().is_ok_and(|r| {
                r.running
                    && r.changed
                        .is_some_and(|v| v.elapsed() > Duration::from_secs(90))
            });
            if timeout {
                pause(&app, "COMC scan timed out. Check the browser.");
            }
            let settings = app.state::<AppState>().db.lock().ok().and_then(|db| {
                db.query_row(
                    "SELECT enabled,interval_minutes FROM monitoring_settings WHERE id=1",
                    [],
                    |r| Ok((r.get::<_, bool>(0)?, r.get::<_, u64>(1)?)),
                )
                .ok()
            });
            if let Some((enabled, minutes)) = settings {
                if enabled
                    && (!was_enabled || attempt.elapsed() >= Duration::from_secs(minutes * 60))
                {
                    attempt = Instant::now();
                    if app.get_webview_window("comc").is_none()
                        && connect(app.clone(), false).is_err()
                    {
                        pause(
                            &app,
                            "Cannot reconnect COMC browser. Open it manually to resume.",
                        );
                        continue;
                    }
                    if let Err(error) = comc_scan(app.clone()) {
                        if error != "COMC scan already running." {
                            pause(&app, "Open the COMC browser to resume monitoring.");
                        }
                    }
                }
                was_enabled = enabled;
            }
        }
    });
}
#[tauri::command]
pub async fn comc_open_product(
    app: tauri::AppHandle,
    product: String,
    condition: String,
) -> Result<()> {
    let url: String = app
        .state::<AppState>()
        .db
        .lock()
        .map_err(|_| "Database busy.")?
        .query_row(
            "SELECT url FROM comc_products WHERE product_id=?1 AND condition=?2",
            params![product, condition],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    if !valid_url(&url) {
        return Err("Invalid COMC link.".into());
    }
    pause(&app, "Paused for manual COMC browsing");
    comc_connect(app.clone()).await?;
    let window = app
        .get_webview_window("comc")
        .ok_or("COMC browser unavailable.")?;
    window
        .navigate(url.parse().map_err(|_| "Invalid COMC URL.")?)
        .map_err(|_| "Cannot open COMC product.")?;
    Ok(())
}
#[tauri::command]
pub fn comc_product_history(
    state: State<AppState>,
    product: String,
    condition: String,
) -> Result<Value> {
    if !digit(&product) || !digit(&condition) {
        return Err("Invalid COMC identity.".into());
    }
    let db = state.db.try_lock().map_err(|_| "Database busy.")?;
    let mut stmt=db.prepare("SELECT amount,currency,copies,observed_at FROM comc_snapshots WHERE product_id=?1 AND condition=?2 ORDER BY id DESC LIMIT 500").map_err(db_error)?;
    let snapshots=stmt.query_map(params![product,condition],|r|Ok(json!({"amount":r.get::<_,i64>(0)?,"currency":r.get::<_,String>(1)?,"copies":r.get::<_,Option<u32>>(2)?,"observed_at":r.get::<_,String>(3)?}))).map_err(db_error)?.collect::<std::result::Result<Vec<_>,_>>().map_err(db_error)?;
    let mut stmt=db.prepare("SELECT result_json,observed_at FROM comc_research WHERE product_id=?1 AND condition=?2 ORDER BY id DESC LIMIT 50").map_err(db_error)?;
    let research = stmt
        .query_map(params![product, condition], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(db_error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(db_error)?
        .into_iter()
        .filter_map(|(raw, time)| {
            serde_json::from_str::<Value>(&raw).ok().map(|mut v| {
                v["observed_at"] = json!(time);
                v
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"snapshots":snapshots,"research":research}))
}
fn extract_research(response: &Value) -> Result<Value> {
    use scraper::{Html, Selector};
    let html = response
        .pointer("/d/contents")
        .or_else(|| response.get("contents"))
        .and_then(Value::as_str)
        .ok_or("Supply a COMC pricing/history JSON response.")?;
    if html.len() > 2 * 1024 * 1024 {
        return Err("Pricing response exceeds 2 MB.".into());
    }
    let document = Html::parse_fragment(html);
    let cells = Selector::parse("tr").unwrap();
    let mut suggestions = Vec::new();
    let mut summaries = Vec::new();
    for row in document.select(&cells) {
        let cell = Selector::parse("td").unwrap();
        let values = row
            .select(&cell)
            .map(|e| {
                e.text()
                    .collect::<String>()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>();
        if values.first().is_some_and(|s| {
            ["Retail (SRP)", "List (SLP)", "Wholesale (SWP)"].contains(&s.as_str())
        }) && values.len() >= 2
            && values[1].len() <= 128
        {
            suggestions.push(json!({"label":values[0],"display_price":values[1]}));
        } else if values.len() == 3
            && values[0].len() <= 128
            && values[1].len() <= 256
            && values[2].len() <= 256
            && values[1].contains("from")
            && (values[2].contains("up to") || values[2].contains("N/A"))
        {
            summaries.push(json!({"condition":values[0],"for_sale":values[1],"sales_history_summary":values[2]}));
        }
    }
    let mut charts = Vec::new();
    // Persist only chart data attributes, never scripts, full HTML, cookies or request headers.
    for element in
        document.select(&Selector::parse("[data-chart], [data-prices], [data-sales]").unwrap())
    {
        for name in ["data-chart", "data-prices", "data-sales"] {
            if let Some(raw) = element.value().attr(name) {
                if raw.len() < 65536 {
                    if let Ok(value) = serde_json::from_str::<Value>(raw) {
                        if value.as_array().is_some_and(|values| {
                            values.len() <= 500
                                && values.iter().all(|n| {
                                    n.is_null()
                                        || n.as_f64()
                                            .is_some_and(|x| (0. ..=1_000_000_000.).contains(&x))
                                })
                        }) {
                            charts.push(json!({"field":name,"values":value}));
                        }
                    }
                }
            }
        }
    }
    // Captured COMC sparklines expose numeric JSON arrays inside script text. Parse
    // the allowlisted arrays and labels only; no JavaScript is executed or stored.
    let sparkline =
        regex::Regex::new(r"(?s)\.sparkline\((\[[0-9.,null\s]+\]),\s*\{([^}]{0,2048})\}").unwrap();
    for script in document.select(&Selector::parse("script").unwrap()) {
        let script = script.text().collect::<String>();
        for captures in sparkline.captures_iter(&script) {
            let label = [
                "Quarterly Sales",
                "Retail (SRP)",
                "List (SLP)",
                "Wholesale (SWP)",
            ]
            .into_iter()
            .find(|label| captures[2].contains(&format!("tooltipPrefix: '{label}: '")));
            if let Some(label) = label {
                if let Ok(values) = serde_json::from_str::<Value>(&captures[1]) {
                    if values.as_array().is_some_and(|v| {
                        v.len() <= 500
                            && v.iter().all(|n| {
                                n.is_null()
                                    || n.as_f64()
                                        .is_some_and(|x| (0. ..=1_000_000_000.).contains(&x))
                            })
                    }) {
                        charts.push(json!({"field":label,"values":values}));
                    }
                }
            }
        }
    }
    let points = document
        .select(&Selector::parse("a[href='/Points.aspx']").unwrap())
        .find_map(|a| {
            a.text()
                .collect::<String>()
                .strip_prefix("History Points:")
                .and_then(|s| s.trim().parse::<u64>().ok())
        });
    if suggestions.is_empty() && summaries.is_empty() && charts.is_empty() {
        return Err("No supported COMC prices or history summary found. N/A responses do not invent prices.".into());
    }
    Ok(
        json!({"source":"comc_manual_response","suggestions":suggestions,"history_summaries":summaries,"charts":charts,"captured_history_points":points,"note":"Summary maxima are not individual sold-price ranges."}),
    )
}
#[tauri::command]
pub fn comc_research_import(
    state: State<AppState>,
    product: String,
    condition: String,
    text: String,
    confirmed: bool,
) -> Result<usize> {
    if !confirmed || !digit(&product) || !digit(&condition) || text.len() > 32 * 1024 * 1024 {
        return Err(
            "Confirm the exact product/condition and supply JSON or HAR up to 32 MB.".into(),
        );
    }
    let raw: Value = serde_json::from_str(&text).map_err(|_| "Invalid JSON or HAR.")?;
    let mut records = Vec::new();
    let mut item_only_ids = HashSet::new();
    if let Some(entries) = raw.pointer("/log/entries").and_then(Value::as_array) {
        if entries.len() > 20000 {
            return Err("HAR has too many entries.".into());
        }
        for entry in entries {
            let Some(url) = entry
                .pointer("/request/url")
                .and_then(Value::as_str)
                .and_then(|s| reqwest::Url::parse(s).ok())
            else {
                continue;
            };
            if url.scheme() != "https"
                || url.host_str() != Some("www.comc.com")
                || ![
                    "/CardPopupService.asmx/GetHistoricalSalesInfo",
                    "/CardPopupService.asmx/GetSuggestedPriceInfo",
                ]
                .contains(&url.path())
                || entry.pointer("/response/status") != Some(&json!(200))
            {
                continue;
            }
            let body = entry
                .pointer("/request/postData/text")
                .and_then(Value::as_str)
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            if let Some(body) = &body {
                if body["productKey"]
                    .as_str()
                    .is_none_or(|s| s.trim().is_empty())
                {
                    if let Some(item) = body["itemID"].as_u64().filter(|v| *v > 0) {
                        item_only_ids.insert(item);
                    }
                }
            }
            // Product-key captures must match. Item-only captures require explicit manual association.
            if let Some(key) = body
                .as_ref()
                .and_then(|v| v["productKey"].as_str())
                .filter(|v| !v.trim().is_empty())
            {
                let mut parts = key.split_whitespace();
                if parts.next() != Some(product.as_str())
                    || parts.next() != Some(condition.as_str())
                {
                    continue;
                }
            }
            let Some(contents) = entry
                .pointer("/response/content/text")
                .and_then(Value::as_str)
            else {
                continue;
            };
            let decoded;
            let contents = if entry
                .pointer("/response/content/encoding")
                .and_then(Value::as_str)
                == Some("base64")
            {
                use base64::Engine;
                decoded = base64::engine::general_purpose::STANDARD
                    .decode(contents)
                    .map_err(|_| "Invalid HAR response encoding.")?;
                std::str::from_utf8(&decoded).map_err(|_| "Invalid response text.")?
            } else {
                contents
            };
            if let Ok(response) = serde_json::from_str::<Value>(contents) {
                if let Ok(record) = extract_research(&response) {
                    records.push(record);
                }
            }
        }
    } else {
        records.push(extract_research(&raw)?);
    }
    if item_only_ids.len() > 1 {
        return Err("This HAR contains multiple item-only captures. Capture one exact listing for manual association.".into());
    }
    if records.is_empty() || records.len() > 100 {
        return Err("No matching supported responses, or more than 100 responses. Capture one card at a time.".into());
    }
    let mut db = state.db.try_lock().map_err(|_| "Database busy.")?;
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM comc_products WHERE product_id=?1 AND condition=?2)",
            params![product, condition],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    if !exists {
        return Err("Import into an observed COMC product/condition.".into());
    }
    let tx = db.transaction().map_err(db_error)?;
    let mut inserted = 0;
    for record in records {
        let data = record.to_string();
        let duplicate:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM comc_research WHERE product_id=?1 AND condition=?2 AND result_json=?3)",params![product,condition,data],|r|r.get(0)).map_err(db_error)?;
        if !duplicate {
            inserted += tx
                .execute(
                    "INSERT INTO comc_research(product_id,condition,result_json) VALUES(?1,?2,?3)",
                    params![product, condition, data],
                )
                .map_err(db_error)?;
        }
    }
    tx.commit().map_err(db_error)?;
    Ok(inserted)
}
