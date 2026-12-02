use crate::{
    error::ApiError,
    hockey_inventory::{api_error, authorized_input},
    Shared,
};
use axum::{
    extract::{Request, State},
    Json,
};
use hockey_comc_inventory::{
    watch::{Acknowledgement, ScanReceipt, WatchDigest, WatchScan, WatchStore},
    InventoryError,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DigestRequest {}

pub async fn observe(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<ScanReceipt>, ApiError> {
    let input = authorized_input::<WatchScan>(&state, request).await?;
    operation(state, move |watch| watch.observe(input)).await
}

pub async fn digest(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<WatchDigest>, ApiError> {
    authorized_input::<DigestRequest>(&state, request).await?;
    operation(state, WatchStore::digest).await
}

pub async fn acknowledge(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<serde_json::Value>, ApiError> {
    let input = authorized_input::<Acknowledgement>(&state, request).await?;
    operation(state, move |watch| {
        watch.acknowledge(input)?;
        Ok(serde_json::json!({"ok": true}))
    })
    .await
}

async fn operation<T: Send + 'static>(
    state: Shared,
    run: impl FnOnce(&WatchStore) -> Result<T, InventoryError> + Send + 'static,
) -> Result<Json<T>, ApiError> {
    let permit = state
        .workers
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let watch = state
            .hockey_market
            .watch
            .as_ref()
            .ok_or_else(ApiError::forbidden)?;
        run(watch).map(Json).map_err(api_error)
    })
    .await
    .map_err(|_| ApiError::unavailable())?
}
