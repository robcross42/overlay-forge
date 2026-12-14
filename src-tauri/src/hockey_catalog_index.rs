//! Administrator-run COMC catalogue and Recent Sales indexing.
use crate::{profiles::ProfileService, AppState};
use hockey_comc_inventory::catalog_index::{CatalogIndex, CatalogProgress};
#[cfg(target_os = "linux")]
use hockey_comc_inventory::sales::{SalesHistory, SalesObservation};
use serde::Serialize;
use std::collections::HashSet;
#[cfg(target_os = "linux")]
use std::{sync::Mutex, thread, time::Duration};
use tauri::{AppHandle, Manager, WebviewWindow};

#[cfg(target_os = "linux")]
static RUN: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexStep {
    progress: CatalogProgress,
    pages: usize,
    cards_added: usize,
    sales_checked: usize,
    sales_added: usize,
    interruption: Option<String>,
    timed_out_card: Option<String>,
    retryable_card: Option<String>,
    more: bool,
}

fn index(app: &AppHandle) -> Result<tauri::State<'_, CatalogIndex>, String> {
    app.try_state::<CatalogIndex>()
        .ok_or_else(|| "Saved COMC sales database is unavailable.".into())
}

#[tauri::command]
pub async fn hockey_catalog_index_progress(
    window: WebviewWindow,
    session_id: String,
) -> Result<CatalogProgress, String> {
    if window.label() != "main" {
        return Err("COMC indexing is available in the main app only.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _profile = ProfileService::require_admin(&state, &session_id)?;
        let store = index(&app)?;
        store.initialize().map_err(|error| error.to_string())?;
        store.progress().map_err(|error| error.to_string())
    })
    .await
    .map_err(|_| "COMC index status could not be read.".to_owned())?
}

#[tauri::command]
pub async fn hockey_catalog_index_step(
    window: WebviewWindow,
    session_id: String,
    skip_card_ids: Option<Vec<String>>,
) -> Result<IndexStep, String> {
    if window.label() != "main" {
        return Err("COMC indexing is available in the main app only.".into());
    }
    let skip_card_ids = skip_card_ids.unwrap_or_default();
    if skip_card_ids.len() > 100 || skip_card_ids.iter().any(|id| {
        id.is_empty() || id.len() > 32 || !id.bytes().all(|byte| byte.is_ascii_digit())
    }) {
        return Err("Invalid deferred COMC card IDs.".into());
    }
    let skipped: HashSet<String> = skip_card_ids.into_iter().collect();
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || run(&app, &session_id, &skipped))
        .await
        .map_err(|_| "COMC indexing was interrupted.".to_owned())?
}

#[cfg(not(target_os = "linux"))]
fn run(app: &AppHandle, session_id: &str, _skipped: &HashSet<String>) -> Result<IndexStep, String> {
    let state = app.state::<AppState>();
    let _profile = ProfileService::require_admin(&state, session_id)?;
    Err("Automatic COMC indexing is available on Ubuntu only. Saved Hockey Cards data remains available on Windows.".into())
}

#[cfg(target_os = "linux")]
fn run(app: &AppHandle, session_id: &str, skipped: &HashSet<String>) -> Result<IndexStep, String> {
    let state = app.state::<AppState>();
    drop(ProfileService::require_admin(&state, session_id)?);
    let _running = RUN
        .try_lock()
        .map_err(|_| "A COMC index step is already running.")?;
    let store = index(app)?;
    store.initialize().map_err(|error| error.to_string())?;
    let sales = app
        .try_state::<SalesHistory>()
        .ok_or("Saved COMC sales are unavailable.")?;
    let browser = state.windows.open_comc_watch(app)?;
    let mut pages = 0;
    let mut cards_added = 0;
    let mut sales_checked = 0;
    let mut sales_added = 0;
    let mut interruption = None;
    let mut timed_out_card = None;
    let mut retryable_card = None;

    for _ in 0..1 {
        let Some((scope, url, page_number)) = store.next_scope().map_err(|error| error.to_string())? else {
            break;
        };
        drop(ProfileService::require_admin(&state, session_id)?);
        match browser.read_catalog_page(&url) {
            Ok(capture) => {
                let _profile = ProfileService::require_admin(&state, session_id)?;
                match store.save_page(&scope, &url, page_number, capture) {
                    Ok(added) => { pages += 1; cards_added += added; }
                    Err(error) => {
                        interruption = Some(format!("{} page {}: {}", scope.key, page_number, error));
                        break;
                    }
                }
            }
            Err(error) => {
                interruption = Some(format!("{} page {}: {}", scope.key, page_number, page_error(error)));
                break;
            }
        }
        thread::sleep(Duration::from_millis(1500));
    }

    if interruption.is_none() {
        for _ in 0..1 {
            let Some((id, url)) = store.next_sale(skipped).map_err(|error| error.to_string())? else {
                break;
            };
            drop(ProfileService::require_admin(&state, session_id)?);
            match browser.read_recent_sales(&url) {
                Ok(capture) => {
                    let _profile = ProfileService::require_admin(&state, session_id)?;
                    let count = capture.sales.len();
                    if count > 0 {
                        match sales.save(SalesObservation { source_url: url, sales: capture.sales }) {
                            Ok(saved) => sales_added += saved.added,
                            Err(error) => {
                                interruption = Some(format!("COMC card {id}: {error}"));
                                break;
                            }
                        }
                    }
                    store.mark_sale(&id, count).map_err(|error| error.to_string())?;
                    sales_checked += 1;
                }
                Err(error) => {
                    if error.is_recent_sales_timeout() {
                        timed_out_card = Some(id.clone());
                        if error.is_initial_card_timeout() {
                            retryable_card = Some(id.clone());
                        }
                    }
                    interruption = Some(format!("COMC card {id}: {}", page_error(error)));
                    break;
                }
            }
            thread::sleep(Duration::from_millis(1500));
        }
    }
    let progress = store.progress().map_err(|error| error.to_string())?;
    let more = progress.completed_scopes < progress.scopes
        || store.next_sale(skipped).map_err(|error| error.to_string())?.is_some();
    Ok(IndexStep { progress, pages, cards_added, sales_checked, sales_added, interruption, timed_out_card, retryable_card, more })
}

#[cfg(target_os = "linux")]
fn page_error(error: crate::windows::ComcPageError) -> String {
    match error {
        crate::windows::ComcPageError::NeedsSignIn =>
            "Connect COMC in Overlay Forge, then resume indexing.".into(),
        crate::windows::ComcPageError::Unavailable(message) => message,
    }
}
