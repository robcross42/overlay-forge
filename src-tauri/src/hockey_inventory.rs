use crate::{profiles::ProfileService, AppState};
#[cfg(target_os = "linux")]
use hockey_comc_inventory::sales::{CardReference, SalesObservation};
use hockey_comc_inventory::{
    catalog_index::CatalogIndex,
    import::InventoryImport,
    market::{MarketPage, MarketQuery, MarketSnapshot, MarketStore},
    sales::{SalesHistory, SalesPage, SalesQuery},
    Inventory, InventoryPage, InventoryQuery,
};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewWindow};

#[derive(serde::Serialize)]
pub struct RecentSalesImport {
    read: usize,
    pages: usize,
    added: usize,
}

pub(crate) struct InventoryRefresh {
    pub(crate) store: Inventory,
    #[cfg(target_os = "linux")]
    running: std::sync::Mutex<()>,
}

pub fn initialize(app: &AppHandle, host_root: &Path) {
    let inventory = private_file("OVERLAY_FORGE_HOCKEY_INVENTORY_DATABASE").or_else(|| {
        Some(
            host_root
                .parent()?
                .join("com.robcross42.hockeycardcompanion")
                .join("collection.sqlite3"),
        )
    });
    if let Some(path) = inventory {
        app.manage(Inventory::new(path));
    }
    #[cfg(target_os = "linux")]
    if let Some(directory) = capture_directory(host_root) {
        app.manage(InventoryRefresh {
            store: Inventory::browser_capture_database(
                directory.join("comc-browser-inventory.sqlite3"),
            ),
            running: std::sync::Mutex::new(()),
        });
    }
    if let Some(path) = private_file("OVERLAY_FORGE_HOCKEY_SALES_DATABASE") {
        app.manage(CatalogIndex::new(path.clone()));
        app.manage(SalesHistory::new(path));
    }
    if let Some(seed) = private_file("OVERLAY_FORGE_HOCKEY_MARKET_SNAPSHOT")
        .and_then(|path| MarketSnapshot::open(&path).ok())
    {
        let recent = private_file("OVERLAY_FORGE_HOCKEY_MARKET_RECENT").unwrap_or_else(|| {
            host_root
                .join("comc-watch")
                .join("comc-market-recently-added.json")
        });
        app.manage(MarketStore::new(seed, recent));
    }
}

#[cfg(target_os = "linux")]
fn capture_directory(host_root: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    let directory = std::env::var_os("OVERLAY_FORGE_COMC_INVENTORY_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| host_root.join("comc-inventory"));
    if !directory.is_absolute() {
        return None;
    }
    if let Err(error) = std::fs::DirBuilder::new().mode(0o700).create(&directory) {
        if error.kind() != std::io::ErrorKind::AlreadyExists {
            return None;
        }
    }
    let metadata = directory.symlink_metadata().ok()?;
    (metadata.is_dir() && metadata.permissions().mode() & 0o077 == 0).then_some(directory)
}

fn private_file(option: &str) -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os(option)?);
    if !path.is_absolute() {
        return None;
    }
    let metadata = path.symlink_metadata().ok()?;
    if !metadata.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return None;
        }
    }
    Some(path)
}

#[tauri::command]
pub async fn hockey_inventory_query(
    window: WebviewWindow,
    session_id: String,
    query: InventoryQuery,
) -> Result<InventoryPage, String> {
    if window.label() != "main" {
        return Err("Hockey Cards is available in the main app only.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _profile = ProfileService::require_admin(&state, &session_id)?;
        let capture = app
            .try_state::<InventoryRefresh>()
            .map(|refresh| refresh.store.query(query.clone()))
            .transpose()
            .map_err(|error| error.to_string())?;
        if let Some(page) = capture {
            if page.has_complete_snapshot() || app.try_state::<Inventory>().is_none() {
                return Ok(page);
            }
        }
        let inventory = app
            .try_state::<Inventory>()
            .ok_or("Saved COMC inventory is unavailable.")?;
        inventory.query(query).map_err(|error| error.to_string())
    })
    .await
    .map_err(|_| "Saved COMC inventory could not be read.".to_owned())?
}

#[tauri::command]
pub async fn hockey_inventory_refresh(
    window: WebviewWindow,
    session_id: String,
) -> Result<InventoryImport, String> {
    #[cfg(target_os = "linux")]
    {
        if window.label() != "main" {
            return Err("Hockey Cards is available in the main app only.".into());
        }
        let app = window.app_handle().clone();
        tauri::async_runtime::spawn_blocking(move || {
            let state = app.state::<AppState>();
            drop(ProfileService::require_admin(&state, &session_id)?);
            let refresh = app
                .try_state::<InventoryRefresh>()
                .ok_or("Native COMC inventory storage is unavailable.")?;
            let _running = refresh
                .running
                .try_lock()
                .map_err(|_| "A COMC inventory refresh is already running.")?;
            let browser = state.windows.open_comc_watch(&app)?;
            let capture = browser.read_inventory(false).map_err(|error| match error {
                crate::windows::ComcPageError::NeedsSignIn => {
                    "Use Connect COMC to sign in, then refresh inventory again.".into()
                }
                crate::windows::ComcPageError::Unavailable(message) => message,
            })?;
            let _profile = ProfileService::require_admin(&state, &session_id)?;
            refresh
                .store
                .save_complete_capture(capture)
                .map_err(|error| error.to_string())
        })
        .await
        .map_err(|_| "COMC inventory refresh was interrupted.".to_owned())?
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, session_id);
        Err("Native COMC inventory refresh is available on Ubuntu.".into())
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HockeyAvailability {
    market: bool,
    sales: bool,
    inventory_refresh: bool,
    recent_sales: bool,
}

#[tauri::command]
pub fn hockey_saved_availability(
    window: WebviewWindow,
    session_id: String,
) -> Result<HockeyAvailability, String> {
    if window.label() != "main" {
        return Err("Hockey Cards is available in the main app only.".into());
    }
    let state = window.state::<AppState>();
    let _profile = ProfileService::require_admin(state.inner(), &session_id)?;
    Ok(HockeyAvailability {
        market: window.try_state::<MarketStore>().is_some(),
        sales: window.try_state::<SalesHistory>().is_some(),
        inventory_refresh: window.try_state::<InventoryRefresh>().is_some(),
        recent_sales: cfg!(target_os = "linux") && window.try_state::<SalesHistory>().is_some(),
    })
}

#[tauri::command]
pub async fn hockey_read_recent_sales(
    window: WebviewWindow,
    session_id: String,
    source_url: String,
) -> Result<RecentSalesImport, String> {
    #[cfg(target_os = "linux")]
    {
        if window.label() != "main" {
            return Err("Hockey Cards is available in the main app only.".into());
        }
        let app = window.app_handle().clone();
        tauri::async_runtime::spawn_blocking(move || {
            let state = app.state::<AppState>();
            drop(ProfileService::require_admin(&state, &session_id)?);
            let source_url = source_url.trim().to_owned();
            CardReference::from_market_url(&source_url).map_err(|error| error.to_string())?;
            let store = app
                .try_state::<SalesHistory>()
                .ok_or("Saved COMC sales are unavailable.")?;
            let browser = state.windows.open_comc_watch(&app)?;
            let capture = browser
                .read_recent_sales(&source_url)
                .map_err(|error| match error {
                    crate::windows::ComcPageError::NeedsSignIn => {
                        "Use Connect COMC to sign in, then read Recent Sales again.".into()
                    }
                    crate::windows::ComcPageError::Unavailable(message) => message,
                })?;
            let read = capture.sales.len();
            let _profile = ProfileService::require_admin(&state, &session_id)?;
            let added = if read == 0 {
                0
            } else {
                store
                    .save(SalesObservation {
                        source_url,
                        sales: capture.sales,
                    })
                    .map_err(|error| error.to_string())?
                    .added
            };
            Ok(RecentSalesImport {
                read,
                pages: capture.pages,
                added,
            })
        })
        .await
        .map_err(|_| "COMC Recent Sales was interrupted.".to_owned())?
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, session_id, source_url);
        Err("Native COMC Recent Sales is available on Ubuntu.".into())
    }
}

async fn query_saved<T: Send + 'static>(
    window: WebviewWindow,
    session_id: String,
    query: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Hockey Cards is available in the main app only.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _profile = ProfileService::require_admin(state.inner(), &session_id)?;
        query(&app)
    })
    .await
    .map_err(|_| "Saved COMC data could not be read.".to_owned())?
}

#[tauri::command]
pub async fn hockey_saved_market(
    window: WebviewWindow,
    session_id: String,
    query: MarketQuery,
) -> Result<MarketPage, String> {
    query_saved(window, session_id, move |app| {
        app.try_state::<MarketStore>()
            .ok_or("Saved COMC market data is unavailable.")?
            .query(query)
            .map_err(|error| error.to_string())
    })
    .await
}

#[tauri::command]
pub async fn hockey_saved_sales(
    window: WebviewWindow,
    session_id: String,
    query: SalesQuery,
) -> Result<SalesPage, String> {
    query_saved(window, session_id, move |app| {
        app.try_state::<SalesHistory>()
            .ok_or("Saved COMC sales are unavailable.")?
            .query(query)
            .map_err(|error| error.to_string())
    })
    .await
}
