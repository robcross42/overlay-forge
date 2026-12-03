use crate::{profiles::ProfileService, AppState};
use hockey_comc_inventory::{
    market::{MarketPage, MarketQuery, MarketSnapshot, MarketStore},
    sales::{SalesHistory, SalesPage, SalesQuery},
    Inventory, InventoryPage, InventoryQuery,
};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewWindow};

pub fn initialize(app: &AppHandle, host_root: &Path) {
    let inventory = private_file("OVERLAY_FORGE_HOCKEY_INVENTORY_DATABASE")
        .or_else(|| product_database(host_root));
    if let Some(path) = inventory {
        app.manage(Inventory::new(path));
    }
    if let Some(path) = private_file("OVERLAY_FORGE_HOCKEY_SALES_DATABASE") {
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

pub(crate) fn product_database(host_root: &Path) -> Option<PathBuf> {
    Some(host_root.parent()?.join("com.robcross42.hockeycardcompanion").join("collection.sqlite3"))
}

pub(crate) fn private_file(option: &str) -> Option<PathBuf> {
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
        let inventory = app
            .try_state::<Inventory>()
            .ok_or("Saved COMC inventory is unavailable.")?;
        inventory.query(query).map_err(|error| error.to_string())
    })
    .await
    .map_err(|_| "Saved COMC inventory could not be read.".to_owned())?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HockeyAvailability {
    market: bool,
    sales: bool,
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
    })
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
