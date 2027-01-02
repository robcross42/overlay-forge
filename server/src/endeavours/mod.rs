mod model;
mod repository;

use crate::{error::ApiError, repository::BrowserSession, routes::authorize_write, Shared};
use axum::{
    extract::{FromRequest, Request, State},
    http::StatusCode,
    Json,
};
use model::Command;
use serde_json::Value;

type Result<T> = std::result::Result<T, ApiError>;

fn invalid(message: &'static str) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, message)
}

pub fn enabled(state: &Shared, session: &BrowserSession) -> bool {
    state.config.browser_owner().is_some_and(|owner| {
        owner == session.email
            || state
                .repository
                .connection()
                .and_then(|db| repository::granted(&db, owner, &session.email))
                .unwrap_or(false)
    })
}

pub async fn command(State(state): State<Shared>, request: Request) -> Result<Json<Value>> {
    let (hash, session) = authorize_write(&state, request.headers())?;
    let Json(input) = Json::<Command>::from_request(request, &state)
        .await
        .map_err(|_| invalid("Invalid board request."))?;
    let permit = state
        .workers
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let owner = state
            .config
            .browser_owner()
            .ok_or_else(ApiError::forbidden)?;
        let mut db = state
            .repository
            .connection()
            .map_err(|_| ApiError::unavailable())?;
        repository::execute(&mut db, owner, &hash, &session, input).map(Json)
    })
    .await
    .map_err(|_| ApiError::unavailable())?
}
