//! Owner-authorized browser access to saved Hockey Cards data and the Ubuntu sync worker.
use crate::{error::ApiError, hockey_inventory::api_error, routes, Shared};
use axum::{
    extract::{FromRequest, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use hockey_comc_inventory::{
    market::MarketQuery,
    remote_sync::{RemoteSyncAction, ScanSelection},
    sales::SalesQuery,
    search::{SearchCriteria, SearchStore},
    sync::{SalesScope, ScanOptions},
    InventoryError, InventoryQuery,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(
    tag = "command",
    content = "args",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum DesktopCommand {
    HockeySavedAvailability {},
    HockeyWatchlist { request: hockey_comc_inventory::watch_store::Request },
    HockeyPhysical { request: hockey_comc_inventory::physical::Request },
    HockeyPhysicalPricesStart {},
    HockeyPhysicalPricesStatus {},
    HockeyInventoryQuery {
        query: InventoryQuery,
    },
    HockeySavedMarket {
        query: MarketQuery,
    },
    HockeySavedSales {
        query: SalesQuery,
    },
    HockeySearchProfiles {},
    HockeySearchSave {
        id: Option<i64>,
        name: String,
        criteria: SearchCriteria,
    },
    HockeySearchDelete {
        id: i64,
    },
    HockeySearchCollections {},
    HockeySearchSaveCollection {
        id: Option<i64>,
        name: String,
        profile_ids: Vec<i64>,
    },
    HockeySearchDeleteCollection {
        id: i64,
    },
    HockeySearchParse {
        url: String,
    },
    HockeySearchResults {
        criteria: SearchCriteria,
        offset: u32,
    },
    HockeySearchCollectionResults {
        id: i64,
        offset: u32,
    },
    HockeyBrowseSets {
        year: u16,
    },
    HockeyBrowseCards {
        year: u16,
        set: String,
        offset: u32,
    },
    HockeySyncStatus {},
    HockeySyncStart {
        sales_scope: Option<SalesScope>,
        selection: Option<ScanSelection>,
        options: Option<ScanOptions>,
    },
    HockeySyncStop {},
    HockeySyncEnd {},
    HockeyWatchStatus {},
    HockeyWatchConnect { reset_session: Option<bool> },
}

pub enum DesktopError {
    Api(ApiError),
    Rejected(String),
}

impl From<ApiError> for DesktopError {
    fn from(error: ApiError) -> Self {
        Self::Api(error)
    }
}

impl IntoResponse for DesktopError {
    fn into_response(self) -> Response {
        match self {
            Self::Api(error) => error.into_response(),
            Self::Rejected(message) => {
                (StatusCode::BAD_REQUEST, Json(json!({"error": message}))).into_response()
            }
        }
    }
}

pub async fn command(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<Value>, DesktopError> {
    dispatch(state, request, false).await
}

pub async fn physical_command(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<Value>, DesktopError> {
    dispatch(state, request, true).await
}

async fn dispatch(state: Shared, request: Request, physical: bool) -> Result<Json<Value>, DesktopError> {
    let (session_hash, session) = routes::authorize_write(&state, request.headers())?;
    if !routes::hockey_inventory_allowed(&state, &session) {
        return Err(ApiError::forbidden().into());
    }
    let Json(input) = Json::<DesktopCommand>::from_request(request, &state)
        .await
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid Hockey Cards command."))?;
    if physical != matches!(&input, DesktopCommand::HockeyPhysical { .. }) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid Hockey Cards command for this route.").into());
    }
    let permit = state
        .workers
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        // A browser session revoked while the request was queued must not start a sync.
        let active = state
            .repository
            .session(&session_hash, crate::security::seconds())
            .map_err(|_| ApiError::unavailable())?
            .ok_or_else(ApiError::unauthorized)?;
        if !routes::hockey_inventory_allowed(&state, &active) || active.email != session.email {
            return Err(ApiError::forbidden().into());
        }
        execute(&state, active.email, input).map(Json)
    })
    .await
    .map_err(|_| ApiError::unavailable())?
}

fn execute(
    state: &Shared,
    owner_email: String,
    command: DesktopCommand,
) -> Result<Value, DesktopError> {
    match command {
        DesktopCommand::HockeySavedAvailability {} => Ok(json!({
            "market": state.hockey_market.snapshot.is_some(),
            "sales": state.hockey_market.sales.is_some(),
            "inventoryRefresh": false,
            "physicalPricing": cfg!(target_os = "linux"),
            "recentSales": false,
            "sync": cfg!(target_os = "linux") && state.hockey_market.catalog.is_some(),
        })),
        DesktopCommand::HockeyPhysical { request } => {
            let catalog = state.hockey_market.catalog.as_ref().ok_or_else(ApiError::forbidden)?;
            value(hockey_comc_inventory::physical::PhysicalInventory(catalog).execute(request))
        }
        DesktopCommand::HockeyPhysicalPricesStart {} => remote(state, owner_email, RemoteSyncAction::PhysicalPricesStart),
        DesktopCommand::HockeyPhysicalPricesStatus {} => remote(state, owner_email, RemoteSyncAction::PhysicalPricesStatus),
        DesktopCommand::HockeyInventoryQuery { query } => value(
            state
                .hockey_inventory
                .as_ref()
                .ok_or_else(ApiError::forbidden)?
                .query(query),
        ),
        DesktopCommand::HockeySavedMarket { query } => value(
            state
                .hockey_market
                .snapshot
                .as_ref()
                .ok_or_else(ApiError::forbidden)?
                .query(query),
        ),
        DesktopCommand::HockeySavedSales { query } => value(
            state
                .hockey_market
                .sales
                .as_ref()
                .ok_or_else(ApiError::forbidden)?
                .query(query),
        ),
        DesktopCommand::HockeySearchProfiles {} => search(state, |store| store.profiles()),
        DesktopCommand::HockeySearchSave { id, name, criteria } => {
            search(state, |store| store.save(id, &name, criteria))
        }
        DesktopCommand::HockeyWatchlist { request } => {
            search(state, |store| hockey_comc_inventory::watch_store::WatchStore(store.0).execute(request))
        }
        DesktopCommand::HockeySearchDelete { id } => search(state, |store| store.delete(id)),
        DesktopCommand::HockeySearchCollections {} => search(state, |store| store.collections()),
        DesktopCommand::HockeySearchSaveCollection { id, name, profile_ids } => {
            search(state, |store| store.save_collection(id, &name, profile_ids))
        }
        DesktopCommand::HockeySearchDeleteCollection { id } => {
            search(state, |store| store.delete_collection(id))
        }
        DesktopCommand::HockeySearchParse { url } => value(SearchCriteria::from_url(&url)),
        DesktopCommand::HockeySearchResults { criteria, offset } => {
            search(state, |store| store.results(&criteria, offset))
        }
        DesktopCommand::HockeySearchCollectionResults { id, offset } => {
            search(state, |store| store.collection_results(id, offset))
        }
        DesktopCommand::HockeyBrowseSets { year } => search(state, |store| store.browse_sets(year)),
        DesktopCommand::HockeyBrowseCards { year, set, offset } => {
            search(state, |store| store.browse_cards(year, &set, offset))
        }
        DesktopCommand::HockeySyncStatus {} => remote(state, owner_email, RemoteSyncAction::Status),
        DesktopCommand::HockeySyncStart {
            sales_scope,
            selection,
            options,
        } => {
            // Resolve collections to the existing profile selection protocol. A
            // browser upgrade can run alongside an older, active native worker.
            let selection = selection.map(|selection| -> Result<ScanSelection, DesktopError> {
                if selection.collection_ids.is_empty() {
                    Ok(selection)
                } else {
                    selection.expand_collections(&search_store(state)?).map_err(|error| DesktopError::from(api_error(error)))
                }
            }).transpose()?;
            remote(state, owner_email, RemoteSyncAction::Start { sales_scope, selection, options })
        },
        DesktopCommand::HockeySyncStop {} => remote(state, owner_email, RemoteSyncAction::Stop),
        DesktopCommand::HockeySyncEnd {} => remote(state, owner_email, RemoteSyncAction::End),
        DesktopCommand::HockeyWatchStatus {} => {
            remote(state, owner_email, RemoteSyncAction::ConnectionStatus)
        }
        DesktopCommand::HockeyWatchConnect { reset_session } => {
            remote(state, owner_email, RemoteSyncAction::Connect { reset_session })
        }
    }
}

fn value<T: Serialize>(result: Result<T, InventoryError>) -> Result<Value, DesktopError> {
    Ok(serde_json::to_value(result.map_err(api_error)?).map_err(|_| ApiError::unavailable())?)
}

fn search<T: Serialize>(
    state: &Shared,
    operation: impl FnOnce(&SearchStore<'_>) -> Result<T, InventoryError>,
) -> Result<Value, DesktopError> {
    value(operation(&search_store(state)?))
}

fn search_store(state: &Shared) -> Result<SearchStore<'_>, DesktopError> {
    // This catalogue and the existing SalesHistory share the canonical private
    // database path validated when the browser server starts.
    let catalog = state
        .hockey_market
        .catalog
        .as_ref()
        .ok_or_else(ApiError::forbidden)?;
    let store = SearchStore(catalog);
    store.initialize().map_err(api_error)?;
    Ok(store)
}

fn remote(
    state: &Shared,
    owner_email: String,
    action: RemoteSyncAction,
) -> Result<Value, DesktopError> {
    if state.hockey_market.catalog.is_none() {
        return Err(ApiError::forbidden().into());
    }
    send_remote(owner_email, action)
}

#[cfg(target_os = "linux")]
fn send_remote(owner_email: String, action: RemoteSyncAction) -> Result<Value, DesktopError> {
    use hockey_comc_inventory::remote_sync::{send_request, RemoteSyncRequest};
    let connect = matches!(&action, RemoteSyncAction::Connect { .. });
    let unavailable = || {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "Ubuntu desktop COMC control is unavailable. Open Overlay Forge on Ubuntu, then retry.",
        )
    };
    let reply = send_request(&RemoteSyncRequest {
        owner_email,
        action,
    })
    .map_err(|_| unavailable())?;
    if let Some(error) = reply.error {
        // The local bridge returns the same owner-facing messages as the native UI.
        let message: String = error
            .chars()
            .filter(|c| !c.is_control())
            .take(2048)
            .collect();
        return Err(DesktopError::Rejected(message));
    }
    match reply.result {
        Some(result) => Ok(result),
        None if connect => Ok(Value::Null),
        None => Err(unavailable().into()),
    }
}

#[cfg(not(target_os = "linux"))]
fn send_remote(_owner_email: String, _action: RemoteSyncAction) -> Result<Value, DesktopError> {
    Err(ApiError(
        StatusCode::SERVICE_UNAVAILABLE,
        "COMC sync control is available on Ubuntu desktop.",
    )
    .into())
}
