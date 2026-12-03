use crate::{profiles::ProfileService, AppState};
use hockey_physical_inventory::{Command, PhysicalInventory};
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewWindow};

pub fn initialize(app: &AppHandle, host_root: &Path) {
    let directory = std::env::var_os("OVERLAY_FORGE_PHYSICAL_INVENTORY_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| host_root.join("hockey-physical"));
    if !directory.is_absolute() {
        return;
    }
    let catalogue =
        crate::hockey_inventory::private_file("OVERLAY_FORGE_HOCKEY_CATALOGUE_DATABASE")
            .or_else(|| {
                crate::hockey_inventory::private_file("OVERLAY_FORGE_HOCKEY_INVENTORY_DATABASE")
            })
            .or_else(|| crate::hockey_inventory::product_database(host_root));
    if let Ok(inventory) = PhysicalInventory::open(&directory, catalogue) {
        app.manage(inventory);
    }
}

#[tauri::command]
pub async fn hockey_physical_command(
    window: WebviewWindow,
    session_id: String,
    command: Command,
) -> Result<Value, String> {
    if window.label() != "main" {
        return Err("Physical Inventory is available in the main app only.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _profile = ProfileService::require_admin(&state, &session_id)?;
        app.try_state::<PhysicalInventory>()
            .ok_or("Physical Inventory storage is unavailable.")?
            .run(command)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|_| "Physical Inventory could not complete the request.".to_owned())?
}
