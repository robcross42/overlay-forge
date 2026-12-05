//! Administrator-run COMC catalogue and Recent Sales indexing.
use crate::{profiles::ProfileService, AppState};
use hockey_comc_inventory::{
    catalog_index::{CatalogIndex, CatalogProgress},
    sales::{SalesHistory, SalesObservation},
};
use serde::Serialize;
use std::{sync::Mutex, thread, time::Duration};
use tauri::{AppHandle, Manager, WebviewWindow};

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
) -> Result<IndexStep, String> {
    if window.label() != "main" {
        return Err("COMC indexing is available in the main app only.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || run(&app, &session_id))
        .await
        .map_err(|_| "COMC indexing was interrupted.".to_owned())?
}

fn run(app: &AppHandle, session_id: &str) -> Result<IndexStep, String> {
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
            let Some((id, url)) = store.next_sale().map_err(|error| error.to_string())? else {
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
                    interruption = Some(format!("COMC card {id}: {}", page_error(error)));
                    break;
                }
            }
            thread::sleep(Duration::from_millis(1500));
        }
    }
    let progress = store.progress().map_err(|error| error.to_string())?;
    let more = progress.completed_scopes < progress.scopes || progress.pending_sales > 0;
    Ok(IndexStep { progress, pages, cards_added, sales_checked, sales_added, interruption, more })
}

fn page_error(error: crate::windows::ComcPageError) -> String {
    match error {
        crate::windows::ComcPageError::NeedsSignIn =>
            "Connect COMC in Overlay Forge, then resume indexing.".into(),
        crate::windows::ComcPageError::Unavailable(message) => message,
    }
}
