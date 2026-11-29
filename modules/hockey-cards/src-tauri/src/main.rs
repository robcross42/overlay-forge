#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod catalogue;
mod comc;
mod comc_collection;
mod diagnostics;
mod epack;
mod market;
mod market_credentials;
mod pricing;
mod resale;
mod research;
mod store;
#[cfg(test)]
mod tests;
use rusqlite::Connection;
use serde_json::Value;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{Emitter, Manager, State};
struct AppState {
    db: Mutex<Connection>,
    cancel: AtomicBool,
    busy: AtomicBool,
    epack_busy: AtomicBool,
    epack_cancel: AtomicBool,
    collection_busy: AtomicBool,
    collection_cancel: AtomicBool,
    image_busy: AtomicBool,
    image_cancel: AtomicBool,
    epack_session: Mutex<Option<epack::auth::Session>>,
}
fn with_saved_status(
    state: &AppState,
    mut status: epack::auth::SessionStatus,
) -> Result<epack::auth::SessionStatus, String> {
    let db = state
        .db
        .try_lock()
        .map_err(|_| "Collection is busy; retry shortly.")?;
    status.saved_credentials = epack::credentials::exists(&db)?;
    Ok(status)
}
#[tauri::command]
fn epack_auth_status(state: State<AppState>) -> Result<epack::auth::SessionStatus, String> {
    let session = state
        .epack_session
        .try_lock()
        .map_err(|_| "e-Pack sign-in is busy.")?;
    with_saved_status(
        &state,
        session.as_ref().map(|s| s.status()).unwrap_or_default(),
    )
}
#[tauri::command]
async fn epack_login(
    app: tauri::AppHandle,
    email: String,
    password: String,
    save_credentials: bool,
) -> Result<epack::auth::SessionStatus, String> {
    let credentials = epack::auth::Credentials::new(email, password).map_err(|e| e.to_string())?;
    login_account(app, Some(credentials), save_credentials).await
}
#[tauri::command]
async fn epack_login_saved(app: tauri::AppHandle) -> Result<epack::auth::SessionStatus, String> {
    login_account(app, None, true).await
}
async fn login_account(
    app: tauri::AppHandle,
    credentials: Option<epack::auth::Credentials>,
    save_credentials: bool,
) -> Result<epack::auth::SessionStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut stored = state
            .epack_session
            .try_lock()
            .map_err(|_| "e-Pack sign-in is busy.")?;
        *stored = None;
        let credentials = match credentials {
            Some(credentials) => credentials,
            None => epack::credentials::load(
                &*state
                    .db
                    .try_lock()
                    .map_err(|_| "Collection is busy; retry shortly.")?,
            )?,
        };
        if !save_credentials {
            epack::credentials::forget(
                &*state
                    .db
                    .try_lock()
                    .map_err(|_| "Collection is busy; retry shortly.")?,
            )?;
        }
        let mut session = epack::auth::Session::new().map_err(|e| e.to_string())?;
        let status = session
            .login(&credentials, epack::auth::prompt_code)
            .map_err(|e| e.to_string())?;
        // Store only after successful account verification, never after rejection or OTP cancellation.
        if save_credentials {
            epack::credentials::save(
                &*state
                    .db
                    .try_lock()
                    .map_err(|_| "Collection is busy; retry shortly.")?,
                &credentials,
            )?;
        }
        *stored = Some(session);
        with_saved_status(&state, status)
    })
    .await
    .map_err(|_| "e-Pack sign-in worker failed.")?
}
#[tauri::command]
fn epack_forget_credentials(state: State<AppState>) -> Result<epack::auth::SessionStatus, String> {
    let session = state
        .epack_session
        .try_lock()
        .map_err(|_| "e-Pack sign-in is busy.")?;
    epack::credentials::forget(
        &*state
            .db
            .try_lock()
            .map_err(|_| "Collection is busy; retry shortly.")?,
    )?;
    with_saved_status(
        &state,
        session.as_ref().map(|s| s.status()).unwrap_or_default(),
    )
}
#[tauri::command]
fn epack_delete_pii(state: State<AppState>) -> Result<epack::auth::SessionStatus, String> {
    delete_account_pii(&state)
}
fn delete_account_pii(state: &AppState) -> Result<epack::auth::SessionStatus, String> {
    let mut session = state
        .epack_session
        .try_lock()
        .map_err(|_| "e-Pack sign-in is busy.")?;
    *session = None;
    epack::credentials::forget(
        &*state
            .db
            .try_lock()
            .map_err(|_| "Collection is busy; retry shortly.")?,
    )?;
    with_saved_status(state, epack::auth::SessionStatus::default())
}
#[tauri::command]
async fn epack_verify_session(app: tauri::AppHandle) -> Result<epack::auth::SessionStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut stored = state
            .epack_session
            .try_lock()
            .map_err(|_| "e-Pack sign-in is busy.")?;
        let result = stored.as_mut().ok_or("Sign in to e-Pack first.")?.verify();
        match result {
            Ok(status) => with_saved_status(&state, status),
            Err(error) => {
                *stored = None;
                Err(error.to_string())
            }
        }
    })
    .await
    .map_err(|_| "e-Pack session worker failed.")?
}
#[tauri::command]
async fn epack_logout(app: tauri::AppHandle) -> Result<epack::auth::SessionStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        *state
            .epack_session
            .try_lock()
            .map_err(|_| "e-Pack sign-in is busy.")? = None;
        with_saved_status(&state, epack::auth::SessionStatus::default())
    })
    .await
    .map_err(|_| "e-Pack logout worker failed.")?
}
#[tauri::command]
fn epack_collection(state: State<AppState>, query: String, offset: u32) -> Result<Value, String> {
    let session = state
        .epack_session
        .try_lock()
        .map_err(|_| "Account is busy; retry shortly.")?;
    epack::collection::snapshot(
        &*state
            .db
            .try_lock()
            .map_err(|_| "Collection is busy; retry shortly.")?,
        session.as_ref().and_then(|s| s.account_key()),
        &query,
        offset,
    )
    .map_err(|e| e.to_string())
}
#[tauri::command]
async fn epack_collection_sync(
    app: tauri::AppHandle,
) -> Result<epack::collection::Progress, String> {
    let state = app.state::<AppState>();
    if state.collection_busy.swap(true, Ordering::SeqCst) {
        return Err("Collection sync is already running.".into());
    }
    state.collection_cancel.store(false, Ordering::SeqCst);
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = worker.state::<AppState>();
        let mut guard = state
            .epack_session
            .try_lock()
            .map_err(|_| "Account is busy; retry shortly.")?;
        let session = guard
            .as_mut()
            .ok_or("Sign in to e-Pack before syncing your collection.")?;
        session.verify().map_err(|e| e.to_string())?;
        let key = session
            .account_key()
            .ok_or("Sign in to e-Pack first.")?
            .to_owned();
        epack::collection::sync(&state.db, session, &key, &state.collection_cancel, |p| {
            let _ = worker.emit("epack-collection-progress", p);
        })
        .map_err(|e| e.to_string())
    })
    .await;
    state.collection_busy.store(false, Ordering::SeqCst);
    result.map_err(|_| "Collection worker failed; previous committed data remains available.")?
}
#[tauri::command]
fn epack_collection_cancel(state: State<AppState>) {
    state.collection_cancel.store(true, Ordering::SeqCst);
}
#[tauri::command]
async fn epack_collection_image(
    app: tauri::AppHandle,
    account: String,
    template: String,
    side: String,
) -> Result<epack::images::DisplayImage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut client = epack::images::ImageClient::new().map_err(|e| e.to_string())?;
        epack::images::load(&state.db, &mut client, &account, &template, &side, false)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|_| "Image worker failed.")?
}
#[tauri::command]
async fn epack_cache_collection_images(
    app: tauri::AppHandle,
    account: String,
) -> Result<epack::images::CacheProgress, String> {
    let state = app.state::<AppState>();
    if state.image_busy.swap(true, Ordering::SeqCst) {
        return Err("Image download is already running.".into());
    }
    state.image_cancel.store(false, Ordering::SeqCst);
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = worker.state::<AppState>();
        epack::images::cache_all(&state.db, &account, &state.image_cancel, |p| {
            let _ = worker.emit("epack-image-progress", p);
        })
        .map_err(|e| e.to_string())
    })
    .await;
    state.image_busy.store(false, Ordering::SeqCst);
    result.map_err(|_| "Image cache worker failed. Collection metadata is unchanged.")?
}
#[tauri::command]
fn epack_cancel_collection_images(state: State<AppState>) {
    state.image_cancel.store(true, Ordering::SeqCst);
}
#[tauri::command]
fn epack_catalog(state: State<AppState>) -> Result<Value, String> {
    epack::catalog(
        &*state
            .db
            .try_lock()
            .map_err(|_| "Collection is busy; retry shortly.")?,
    )
    .map_err(|e| e.to_string())
}
#[tauri::command]
fn epack_compare(state: State<AppState>) -> Result<Value, String> {
    epack::value::comparison(
        &*state
            .db
            .try_lock()
            .map_err(|_| "Collection is busy; retry shortly.")?,
    )
    .map_err(|e| e.to_string())
}
#[tauri::command]
fn epack_open_source(url: String) -> Result<(), String> {
    epack::value::open_source(&url)
}
#[tauri::command]
fn epack_product(state: State<AppState>, id: String) -> Result<Value, String> {
    epack::product_detail(
        &*state
            .db
            .try_lock()
            .map_err(|_| "Collection is busy; retry shortly.")?,
        &id,
    )
    .map_err(|e| e.to_string())
}
#[tauri::command]
fn epack_cancel(state: State<AppState>) {
    state.epack_cancel.store(true, Ordering::SeqCst);
}
#[tauri::command]
async fn epack_sync(
    app: tauri::AppHandle,
    mode: epack::Refresh,
    id: Option<String>,
) -> Result<epack::Progress, String> {
    let state = app.state::<AppState>();
    if state.epack_busy.swap(true, Ordering::SeqCst) {
        return Err("e-Pack sync is already running.".into());
    }
    state.epack_cancel.store(false, Ordering::SeqCst);
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = worker.state::<AppState>();
        let agent = std::env::var("HCC_EPACK_USER_AGENT")
            .unwrap_or_else(|_| concat!("HockeyCardCompanion/", env!("CARGO_PKG_VERSION")).into());
        let mut client = epack::http::PublicStoreClient::new(&agent).map_err(|e| e.to_string())?;
        epack::sync(
            &state.db,
            &mut client,
            mode,
            id,
            &state.epack_cancel,
            |progress| {
                let _ = worker.emit("epack-progress", progress);
            },
        )
        .map_err(|e| e.to_string())
    })
    .await;
    state.epack_busy.store(false, Ordering::SeqCst);
    result.map_err(|_| "e-Pack worker failed; committed products remain saved.")?
}
#[tauri::command]
fn snapshot(
    state: State<AppState>,
    query: String,
    location: String,
    offset: i64,
) -> Result<Value, String> {
    store::snapshot(
        &*state
            .db
            .try_lock()
            .map_err(|_| "Collection is busy; retry shortly.")?,
        &query,
        &location,
        offset,
    )
}
#[tauri::command]
fn save_position(
    state: State<AppState>,
    position: store::Position,
    id: Option<i64>,
) -> Result<i64, String> {
    store::save(
        &mut *state.db.try_lock().map_err(|_| "Collection is busy.")?,
        &position,
        id,
    )
}
#[tauri::command]
fn import_preview(
    state: State<AppState>,
    text: String,
    source: String,
) -> Result<store::ImportPreview, String> {
    store::preview(
        &*state.db.try_lock().map_err(|_| "Collection is busy.")?,
        &text,
        &source,
    )
}
#[tauri::command]
async fn import_csv(app: tauri::AppHandle, text: String, source: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut db = state.db.try_lock().map_err(|_| "Collection is busy.")?;
        store::import(&mut db, &text, &source)
    })
    .await
    .map_err(|_| "Import worker failed.")?
}
#[tauri::command]
fn detail(state: State<AppState>, id: i64) -> Result<Value, String> {
    store::detail(
        &*state.db.try_lock().map_err(|_| "Collection is busy.")?,
        id,
    )
}
#[tauri::command]
fn add_observation(
    state: State<AppState>,
    id: i64,
    observation: pricing::Observation,
) -> Result<(), String> {
    store::observation(
        &*state.db.try_lock().map_err(|_| "Collection is busy.")?,
        id,
        observation,
    )
}
#[tauri::command]
fn override_value(
    state: State<AppState>,
    id: i64,
    amount: i64,
    currency: String,
) -> Result<(), String> {
    store::override_value(
        &*state.db.try_lock().map_err(|_| "Collection is busy.")?,
        id,
        amount,
        &currency,
    )
}
#[tauri::command]
fn invalidate(state: State<AppState>, kind: String, id: i64) -> Result<(), String> {
    store::invalidate(
        &mut *state.db.try_lock().map_err(|_| "Collection is busy.")?,
        &kind,
        id,
    )
}
#[tauri::command]
fn cancel_price_update(state: State<AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
}
#[tauri::command]
async fn price_update(app: tauri::AppHandle) -> Result<Value, String> {
    let state = app.state::<AppState>();
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err("Price update already running.".into());
    }
    state.cancel.store(false, Ordering::SeqCst);
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = worker.state::<AppState>();
        let mut db = state.db.try_lock().map_err(|_| "Collection is busy.")?;
        pricing::refresh(&mut db, &state.cancel, |done, total| {
            let _ = worker.emit(
                "price-progress",
                serde_json::json!({"done":done,"total":total}),
            );
        })
    })
    .await;
    state.busy.store(false, Ordering::SeqCst);
    result.map_err(|_| "Price worker failed. Completed estimates remain in history.")?
}
#[tauri::command]
fn market_status() -> Result<Value, String> {
    let saved = market_credentials::saved()?;
    let environment = market_credentials::environment_configured();
    Ok(
        serde_json::json!({"ebay_configured":saved || environment,"saved_credentials":saved,"environment_configured":environment}),
    )
}
#[tauri::command]
fn market_save_credentials(client_id: String, client_secret: String) -> Result<(), String> {
    market_credentials::save(client_id, client_secret)
}
#[tauri::command]
fn market_forget_credentials() -> Result<(), String> {
    market_credentials::forget()
}
#[tauri::command]
fn market_result(
    state: State<AppState>,
    account: String,
    template: String,
) -> Result<Value, String> {
    market::latest(
        &*state.db.try_lock().map_err(|_| "Collection busy.")?,
        &account,
        &template,
    )
}
#[tauri::command]
fn export_search_list(
    app: tauri::AppHandle,
    state: State<AppState>,
    account: String,
    query: String,
) -> Result<String, String> {
    market::export(
        &*state.db.try_lock().map_err(|_| "Collection busy.")?,
        &account,
        &query,
        &app.path()
            .download_dir()
            .map_err(|_| "Downloads folder unavailable.")?,
    )
}
#[tauri::command]
async fn market_import_saved(
    app: tauri::AppHandle,
    account: String,
    text: String,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut db = state
            .db
            .try_lock()
            .map_err(|_| "Collection busy; retry shortly.")?;
        market::import_saved(&mut db, &account, &text)
    })
    .await
    .map_err(|_| "Saved listing import failed.")?
}
#[tauri::command]
async fn market_scan(
    app: tauri::AppHandle,
    account: String,
    query: String,
    template: Option<String>,
) -> Result<Value, String> {
    let state = app.state::<AppState>();
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err("Price update already running.".into());
    }
    state.cancel.store(false, Ordering::SeqCst);
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = worker.state::<AppState>();
        let mut source = market::Ebay::new()?;
        market::scan(
            &state.db,
            &account,
            &query,
            template.as_deref(),
            &mut source,
            &state.cancel,
            |p| {
                let _ = worker.emit("market-progress", p);
            },
        )
    })
    .await;
    state.busy.store(false, Ordering::SeqCst);
    result.map_err(|_| "Market worker failed; completed research was kept.")?
}
#[tauri::command]
fn backup(app: tauri::AppHandle, state: State<AppState>) -> Result<String, String> {
    store::backup(
        &*state.db.try_lock().map_err(|_| "Collection is busy.")?,
        &app.path().app_data_dir().map_err(|e| e.to_string())?,
    )
}
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window,event| {
            if window.label()=="main" && matches!(event,tauri::WindowEvent::CloseRequested{..}) {let _=comc_collection::stop(window.app_handle(),"interrupted","Main window closed. Start a fresh scan next time.");window.app_handle().exit(0);}
            if window.label()=="comc" && matches!(event,tauri::WindowEvent::Destroyed) {comc::comc_pause(window.app_handle().clone());}
            if window.label()=="comc-collection" && matches!(event,tauri::WindowEvent::Destroyed) {let _=comc_collection::stop(window.app_handle(),"interrupted","Collection browser closed. Start a fresh scan.");}
        })
        .setup(|app| {
            let directory = app.path().app_data_dir()?;
            std::fs::create_dir_all(&directory)?;
            diagnostics::initialize(&directory);
            let db = Connection::open(directory.join("collection.sqlite3"))?;
            store::initialize(&db).map_err(std::io::Error::other)?;
            db.execute("UPDATE collection_runs SET status='interrupted',completed_at=CURRENT_TIMESTAMP WHERE status='running'", [])?;
            db.execute("UPDATE provider_sync_runs SET status='interrupted',finished_at=CURRENT_TIMESTAMP WHERE status='running'", [])?;
            app.manage(AppState {
                db: Mutex::new(db),
                cancel: AtomicBool::new(false),
                busy: AtomicBool::new(false),
                epack_busy: AtomicBool::new(false),
                epack_cancel: AtomicBool::new(false),
                collection_busy: AtomicBool::new(false),
                collection_cancel: AtomicBool::new(false),
                image_busy: AtomicBool::new(false),
                image_cancel: AtomicBool::new(false),
                epack_session: Mutex::new(None),
            });
            app.manage(comc::ComcState(Mutex::new(comc::Runtime::default())));
            comc_collection::initialize(app.handle()).map_err(std::io::Error::other)?;
            comc::monitor(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            diagnostics::diagnostics_status, diagnostics::diagnostics_open_folder,
            comc_collection::comc_collection_connect, comc_collection::comc_collection_scan,
            comc_collection::comc_collection_cancel, comc_collection::comc_collection_snapshot,
            comc_collection::comc_collection_ingest,
            catalogue::catalogue_snapshot, catalogue::catalogue_detail, catalogue::catalogue_save_card,
            catalogue::catalogue_save_subject, catalogue::catalogue_save_evidence, catalogue::catalogue_link_source,
            catalogue::catalogue_set_variant, catalogue::catalogue_threshold, catalogue::catalogue_for_holding, catalogue::catalogue_save_result,
            catalogue::catalogue_open_research,
resale::resale_activity_history, resale::resale_history_candidates, resale::resale_snapshot, resale::resale_save_holding, resale::resale_import_preview, resale::resale_import_commit, resale::resale_save_event, resale::resale_detail, resale::resale_link_history,
            research::research_collection, research::research_detail, research::research_query, research::research_open_url,
            research::research_review, research::research_sold_import, research::research_scan,
            comc::comc_connect, comc::comc_scan, comc::comc_pause, comc::comc_settings,
            comc::comc_ingest, comc::comc_snapshot, comc::comc_watch, comc::comc_link,
            comc::comc_research_import, comc::comc_product_history, comc::comc_open_product,
            snapshot,
            save_position,
            import_preview,
            import_csv,
            detail,
            add_observation,
            override_value,
            invalidate,
            cancel_price_update,
            price_update,
            backup, market_status, market_save_credentials, market_forget_credentials, market_result, market_scan, market_import_saved, export_search_list,
            epack_catalog,
            epack_compare,
            epack_open_source,
            epack_collection, epack_collection_sync, epack_collection_cancel,
            epack_collection_image, epack_cache_collection_images, epack_cancel_collection_images,
            epack_product,
            epack_sync,
            epack_cancel,
            epack_auth_status,
            epack_login,
            epack_login_saved,
            epack_forget_credentials,
            epack_delete_pii,
            epack_verify_session,
            epack_logout
        ])
        .run(tauri::generate_context!())
        .expect("Could not start Hockey Card Companion");
}
