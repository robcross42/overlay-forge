use crate::profiles::ProfileService;
use hockey_comc_inventory::{
    catalog_index::CatalogIndex,
    sync::{ComcSync, SyncProgress},
};
use tauri::{Manager, WebviewWindow};

#[tauri::command]
pub async fn hockey_sync_status(
    window: WebviewWindow,
    session_id: String,
) -> Result<SyncProgress, String> {
    sync(window, session_id, None).await
}

#[tauri::command]
pub async fn hockey_sync_step(
    window: WebviewWindow,
    session_id: String,
    start: bool,
) -> Result<SyncProgress, String> {
    sync(window, session_id, Some(start)).await
}

async fn sync(
    window: WebviewWindow,
    session_id: String,
    step: Option<bool>,
) -> Result<SyncProgress, String> {
    if window.label() != "main" {
        return Err("COMC sync is available in the main app only.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<crate::AppState>();
        drop(ProfileService::require_admin(&state, &session_id)?);
        let catalog = app
            .try_state::<CatalogIndex>()
            .ok_or("The COMC sales database is unavailable.")?;
        let sync = ComcSync(&catalog);
        if let Some(start) = step {
            return run_step(&app, &session_id, &sync, start);
        }
        sync.initialize().map_err(storage_error)?;
        sync.progress().map_err(storage_error)
    })
    .await
    .map_err(|_| "COMC sync was interrupted.".to_owned())?
}

fn storage_error(error: hockey_comc_inventory::InventoryError) -> String {
    use hockey_comc_inventory::InventoryError;
    match error {
        InventoryError::Unavailable => "Saved COMC sync data could not be read or updated.".into(),
        InventoryError::Invalid(message) => message.into(),
    }
}

#[cfg(target_os = "linux")]
fn run_step(
    app: &tauri::AppHandle,
    session: &str,
    sync: &ComcSync<'_>,
    start: bool,
) -> Result<SyncProgress, String> {
    use crate::{hockey_inventory::InventoryRefresh, windows::ComcPageError};
    use hockey_comc_inventory::{
        market::MarketStore,
        sales::{SalesHistory, SalesObservation},
        sync::{SalesCheck, SyncStep},
    };
    use std::{sync::Mutex, thread, time::Duration};

    static STEP: Mutex<()> = Mutex::new(());
    let _step = STEP
        .try_lock()
        .map_err(|_| "A COMC sync step is already running.")?;
    let inventory = app
        .try_state::<InventoryRefresh>()
        .ok_or("The COMC inventory store is unavailable.")?;
    let sales = app
        .try_state::<SalesHistory>()
        .ok_or("The COMC sales store is unavailable.")?;
    let state = app.state::<crate::AppState>();
    let authorize = || ProfileService::require_admin(&state, session);
    let page_error = |error| match error {
        ComcPageError::NeedsSignIn => "Connect COMC, then resume the sync.".into(),
        ComcPageError::Unavailable(message) => message,
    };

    sync.initialize().map_err(storage_error)?;
    if start {
        sync.start_or_resume().map_err(storage_error)?;
    }
    let work = sync.next().map_err(storage_error)?;
    if matches!(work, SyncStep::Finished) {
        return sync.progress().map_err(storage_error);
    }
    let browser = state.windows.open_comc_watch(app)?;
    match work {
        SyncStep::Inventory => {
            let capture = browser.read_inventory(true).map_err(page_error)?;
            let _profile = authorize()?;
            let items = capture.owned_cards().map_err(storage_error)?;
            inventory
                .store
                .save_complete_capture(capture)
                .map_err(storage_error)?;
            sync.save_inventory(&items).map_err(storage_error)?;
        }
        SyncStep::Market(number) => {
            let page = browser.read_recently_added(number).map_err(page_error)?;
            let _profile = authorize()?;
            if number == 1 {
                if let Some(market) = app.try_state::<MarketStore>() {
                    market
                        .save_recently_added(page.market.clone())
                        .map_err(storage_error)?;
                }
            }
            sync.save_market_page(number, page.market, page.next)
                .map_err(storage_error)?;
        }
        SyncStep::MatchOwned(item) => {
            let source = browser
                .resolve_owned_card(&item)
                .map_err(|error| format!("Owned item {item}: {}", page_error(error)))?;
            let _profile = authorize()?;
            sync.save_match(&item, source.as_deref())
                .map_err(storage_error)?;
        }
        SyncStep::Sales { id, url, head } => {
            let checkpoint = sales.sync_checkpoint(&url, head).map_err(storage_error)?;
            let data = browser
                .refresh_recent_sales(&url, Some(checkpoint))
                .map_err(|error| format!("COMC catalogue ID {id}: {}", page_error(error)))?;
            let _profile = authorize()?;
            let no_sales =
                data.sales.is_empty() && !data.unchanged && !data.incremental && !data.limited;
            let added = if data.sales.is_empty() {
                0
            } else {
                sales
                    .save(SalesObservation {
                        source_url: url,
                        sales: data.sales,
                    })
                    .map_err(storage_error)?
                    .added
            };
            let unchanged = data.unchanged || (data.incremental && added == 0);
            sync.save_sales(
                &id,
                SalesCheck {
                    head: data.head,
                    unchanged,
                    no_sales,
                    added,
                    limited: data.limited,
                },
            )
            .map_err(storage_error)?;
        }
        SyncStep::Finished => {}
    }
    thread::sleep(Duration::from_millis(1500));
    sync.progress().map_err(storage_error)
}

#[cfg(not(target_os = "linux"))]
fn run_step(
    _app: &tauri::AppHandle,
    _session: &str,
    _sync: &ComcSync<'_>,
    _start: bool,
) -> Result<SyncProgress, String> {
    Err("Manual COMC sync is available on Ubuntu desktop.".into())
}
