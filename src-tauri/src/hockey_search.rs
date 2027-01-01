//! Administrator access to saved COMC search profiles and indexed search results.
use crate::{profiles::ProfileService, AppState};
use hockey_comc_inventory::{
    catalog_index::CatalogIndex,
    search::{BrowseCardPage, BrowseSet, SearchCollection, SearchCriteria, SearchProfile, SearchStore},
    InventoryError,
};
use tauri::{Manager, WebviewWindow};

async fn command<T: Send + 'static>(
    window: WebviewWindow,
    session_id: String,
    action: impl FnOnce(&SearchStore<'_>) -> Result<T, InventoryError> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("COMC searches are available in the main app only.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _profile = ProfileService::require_admin(&state, &session_id)?;
        let catalog = app
            .try_state::<CatalogIndex>()
            .ok_or("The COMC sales database is unavailable.")?;
        let store = SearchStore(&catalog);
        store.initialize().map_err(|error| error.to_string())?;
        action(&store).map_err(|error| error.to_string())
    })
    .await
    .map_err(|_| "The saved COMC search could not be opened.".to_owned())?
}

#[tauri::command]
pub async fn hockey_search_profiles(
    window: WebviewWindow,
    session_id: String,
) -> Result<Vec<SearchProfile>, String> {
    command(window, session_id, |store| store.profiles()).await
}

#[tauri::command]
pub async fn hockey_search_save(
    window: WebviewWindow,
    session_id: String,
    id: Option<i64>,
    name: String,
    criteria: SearchCriteria,
) -> Result<SearchProfile, String> {
    command(window, session_id, move |store| {
        store.save(id, &name, criteria)
    })
    .await
}

#[tauri::command]
pub async fn hockey_search_delete(
    window: WebviewWindow,
    session_id: String,
    id: i64,
) -> Result<(), String> {
    command(window, session_id, move |store| store.delete(id)).await
}

#[tauri::command]
pub async fn hockey_search_collections(
    window: WebviewWindow,
    session_id: String,
) -> Result<Vec<SearchCollection>, String> {
    command(window, session_id, |store| store.collections()).await
}

#[tauri::command]
pub async fn hockey_search_save_collection(
    window: WebviewWindow,
    session_id: String,
    id: Option<i64>,
    name: String,
    profile_ids: Vec<i64>,
) -> Result<SearchCollection, String> {
    command(window, session_id, move |store| store.save_collection(id, &name, profile_ids)).await
}

#[tauri::command]
pub async fn hockey_search_delete_collection(
    window: WebviewWindow,
    session_id: String,
    id: i64,
) -> Result<(), String> {
    command(window, session_id, move |store| store.delete_collection(id)).await
}

#[tauri::command]
pub async fn hockey_search_parse(
    window: WebviewWindow,
    session_id: String,
    url: String,
) -> Result<SearchCriteria, String> {
    command(window, session_id, move |_| SearchCriteria::from_url(&url)).await
}

#[tauri::command]
pub async fn hockey_search_results(
    window: WebviewWindow,
    session_id: String,
    criteria: SearchCriteria,
    offset: u32,
) -> Result<BrowseCardPage, String> {
    command(window, session_id, move |store| {
        store.results(&criteria, offset)
    })
    .await
}

#[tauri::command]
pub async fn hockey_search_collection_results(
    window: WebviewWindow,
    session_id: String,
    id: i64,
    offset: u32,
) -> Result<BrowseCardPage, String> {
    command(window, session_id, move |store| store.collection_results(id, offset)).await
}

#[tauri::command]
pub async fn hockey_browse_sets(
    window: WebviewWindow,
    session_id: String,
    year: u16,
) -> Result<Vec<BrowseSet>, String> {
    command(window, session_id, move |store| store.browse_sets(year)).await
}

#[tauri::command]
pub async fn hockey_browse_cards(
    window: WebviewWindow,
    session_id: String,
    year: u16,
    set: String,
    offset: u32,
) -> Result<BrowseCardPage, String> {
    command(window, session_id, move |store| {
        store.browse_cards(year, &set, offset)
    })
    .await
}

#[tauri::command]
pub async fn hockey_watchlist(
    window: WebviewWindow,
    session_id: String,
    request: hockey_comc_inventory::watch_store::Request,
) -> Result<serde_json::Value, String> {
    command(window, session_id, move |store| {
        hockey_comc_inventory::watch_store::WatchStore(store.0).execute(request)
    })
    .await
}
