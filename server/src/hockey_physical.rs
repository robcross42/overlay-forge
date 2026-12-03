use crate::{config::Config, error::ApiError, routes, Shared};
use axum::{
    extract::{FromRequest, Request, State},
    http::StatusCode,
    Json,
};
use hockey_physical_inventory::{Command, Error, PhysicalInventory};
use serde_json::Value;
use std::path::Path;

pub fn configure(config: &Config, public_files: &Path) -> Option<PhysicalInventory> {
    config.hockey_inventory_owner_email.as_ref()?;
    let data = config.data_dir.canonicalize().ok()?;
    let directory = data.join("hockey-physical");
    if directory.starts_with(public_files) || public_files.starts_with(&directory) {
        return None;
    }
    let catalogue = config
        .hockey_catalogue_database
        .as_ref()
        .or(config.hockey_inventory_database.as_ref())
        .and_then(|path| private_catalogue(path, public_files));
    match PhysicalInventory::open(&directory, catalogue) {
        Ok(inventory) => Some(inventory),
        Err(_) => {
            eprintln!("Could not open the private Hockey Cards physical inventory.");
            None
        }
    }
}

fn private_catalogue(path: &Path, public_files: &Path) -> Option<std::path::PathBuf> {
    let path = path.canonicalize().ok()?;
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() || path.starts_with(public_files) {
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

pub async fn command(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<Value>, ApiError> {
    let (_, session) = routes::authorize_write(&state, request.headers())?;
    if !routes::hockey_inventory_allowed(&state, &session) || state.hockey_physical.is_none() {
        return Err(ApiError::forbidden());
    }
    let _permit = state
        .workers
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable())?;
    let Json(command) = Json::<Command>::from_request(request, &state)
        .await
        .map_err(|error| {
            if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
                ApiError(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "Choose photos no larger than 8 MB each.",
                )
            } else {
                ApiError(
                    StatusCode::BAD_REQUEST,
                    "Invalid Physical Inventory request.",
                )
            }
        })?;
    tokio::task::spawn_blocking(move || {
        let _permit = _permit;
        let inventory = state
            .hockey_physical
            .as_ref()
            .ok_or_else(ApiError::forbidden)?;
        inventory
            .run(command)
            .map(Json)
            .map_err(|error| match error {
                Error::Input(message) => ApiError(StatusCode::BAD_REQUEST, message),
                Error::Missing => {
                    ApiError(StatusCode::NOT_FOUND, "This physical copy was not found.")
                }
                Error::Conflict => ApiError(
                    StatusCode::CONFLICT,
                    "This copy has changed. Reopen it before saving.",
                ),
                Error::Unavailable => ApiError::unavailable(),
            })
    })
    .await
    .map_err(|_| ApiError::unavailable())?
}
