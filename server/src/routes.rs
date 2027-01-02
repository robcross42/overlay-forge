use crate::{
    error::ApiError,
    repository::BrowserSession,
    security::{cookie, cookie_value, seconds, token_hash},
    Shared,
};
use axum::{
    extract::{DefaultBodyLimit, FromRequest, Path, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use hockey_comc_inventory::{InventoryError, InventoryPage, InventoryQuery};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use subtle::ConstantTimeEq;
use tower_http::services::ServeDir;

pub fn router(state: Shared) -> Router {
    Router::new()
        .route(
            "/health",
            get(|| async { Json(json!({"service":"overlay-forge-server"})) }),
        )
        .route("/auth/start", post(crate::oauth::start))
        .route("/auth/callback", get(crate::oauth::callback))
        .route("/auth/logout", post(logout))
        .route("/api/session", get(session))
        .route("/api/session/family-preview", post(set_family_preview))
        .route("/api/navigation", post(save_navigation))
        .route("/api/local-llm/chat", post(local_llm_chat))
        .route("/api/github", post(github_query))
        .route("/api/chatgpt/status", post(crate::browser_chatgpt::status))
        .route("/api/chatgpt/start", post(crate::browser_chatgpt::start))
        .route("/api/chatgpt/cancel-sign-in", post(crate::browser_chatgpt::cancel_sign_in))
        .route("/api/chatgpt/disconnect", post(crate::browser_chatgpt::disconnect))
        .route("/api/chatgpt/chat", post(crate::browser_chatgpt::chat))
        .route("/api/chatgpt/stop", post(crate::browser_chatgpt::stop))
        .route("/api/hockey/inventory", post(hockey_inventory_query))
        .route("/api/hockey/desktop", post(crate::hockey_desktop::command))
        .route(
            "/api/hockey/physical",
            post(crate::hockey_desktop::physical_command).layer(DefaultBodyLimit::max(2 * 1024 * 1024)),
        )
        .route(
            "/api/hockey/inventory/import",
            post(crate::hockey_inventory::import_inventory)
                .layer(axum::extract::DefaultBodyLimit::max(24 * 1024 * 1024)),
        )
        .route("/api/hockey/market", post(crate::hockey_inventory::market_query))
        .route(
            "/api/hockey/market/observe",
            post(crate::hockey_inventory::observe_market).layer(DefaultBodyLimit::max(512 * 1024)),
        )
        .route("/api/hockey/sales", post(crate::hockey_inventory::sales_query))
        .route(
            "/api/hockey/sales/observe",
            post(crate::hockey_inventory::observe_sales).layer(DefaultBodyLimit::max(256 * 1024)),
        )
        .route("/api/endeavours", post(crate::endeavours::command))
        .route("/api/projects", post(crate::projects::command))
        .route(
            "/api/hockey/watch/observe",
            post(crate::hockey_watch::observe).layer(DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route("/api/hockey/watch/digest", post(crate::hockey_watch::digest))
        .route("/api/hockey/watch/ack", post(crate::hockey_watch::acknowledge))
        .route("/api/hockey/research/start", post(crate::hockey_research::start))
        .route("/api/hockey/research/poll", post(crate::hockey_research::poll))
        .route("/api/media/{command}", post(media_command))
        .fallback_service(ServeDir::new(&state.config.frontend_dir))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security_headers,
        ))
        .with_state(state)
}
async fn security_headers(State(state): State<Shared>, request: Request, next: Next) -> Response {
    let valid_host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|host| host.eq_ignore_ascii_case(&state.config.expected_host()));
    if !valid_host {
        return ApiError(StatusCode::BAD_REQUEST, "Unexpected server address.").into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert("content-security-policy",HeaderValue::from_static("default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' https: data: blob:; connect-src 'self'; frame-ancestors 'none'; object-src 'none'; base-uri 'none'; form-action 'self'"));
    if state.config.secure() {
        headers.insert(
            "strict-transport-security",
            HeaderValue::from_static("max-age=15552000"),
        );
    }
    response
}
pub fn check_origin(state: &Shared, headers: &HeaderMap) -> Result<(), ApiError> {
    if headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        != Some(&state.config.public_origin)
    {
        return Err(ApiError::forbidden());
    }
    Ok(())
}
fn authenticate(state: &Shared, headers: &HeaderMap) -> Result<(String, BrowserSession), ApiError> {
    let token =
        cookie_value(headers, state.config.session_cookie()).ok_or_else(ApiError::unauthorized)?;
    let hash = token_hash(&token);
    let session = state
        .repository
        .session(&hash, seconds())
        .map_err(|_| ApiError::unavailable())?
        .ok_or_else(ApiError::unauthorized)?;
    Ok((hash, session))
}
pub(crate) fn authorize_write(
    state: &Shared,
    headers: &HeaderMap,
) -> Result<(String, BrowserSession), ApiError> {
    check_origin(state, headers)?;
    let auth = authenticate(state, headers)?;
    let csrf = headers
        .get("x-of-csrf")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(ApiError::forbidden)?;
    if !bool::from(csrf.as_bytes().ct_eq(auth.1.csrf_token.as_bytes())) {
        return Err(ApiError::forbidden());
    }
    Ok(auth)
}
pub fn authenticate_admin(state: &Shared, headers: &HeaderMap) -> Result<String, ApiError> {
    let (hash, session) = authenticate(state, headers)?;
    require_admin(state, &session)?;
    Ok(hash)
}

pub fn authorize_admin(state: &Shared, headers: &HeaderMap) -> Result<String, ApiError> {
    let (hash, session) = authorize_write(state, headers)?;
    require_admin(state, &session)?;
    Ok(hash)
}

pub(crate) fn session_is_admin(state: &Shared, session: &BrowserSession) -> bool {
    !session.family_preview && state.config.is_browser_admin(&session.email)
}

fn require_admin(state: &Shared, session: &BrowserSession) -> Result<(), ApiError> {
    if session_is_admin(state, session) { Ok(()) } else { Err(ApiError::forbidden()) }
}

async fn github_query(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<serde_json::Value>, ApiError> {
    use crate::github::{Query, QueryError};

    authorize_admin(&state, request.headers())?;
    let github = state.github.as_ref().ok_or_else(ApiError::forbidden)?;
    let Json(input) = Json::<Query>::from_request(request, &state)
        .await
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid GitHub request."))?;
    github.query(input).await.map(Json).map_err(|error| match error {
        QueryError::Invalid(message) => ApiError(StatusCode::BAD_REQUEST, message),
        QueryError::Unavailable => ApiError::unavailable(),
    })
}

fn is_local_llm_owner(state: &Shared, session: &BrowserSession) -> bool {
    session_is_admin(state, session)
        && state.config.local_llm_owner_email.as_deref() == Some(session.email.as_str())
}

pub(crate) fn hockey_inventory_allowed(state: &Shared, session: &BrowserSession) -> bool {
    session_is_admin(state, session)
        && state.hockey_inventory.is_some()
        && state.config.hockey_inventory_owner_email.as_deref() == Some(session.email.as_str())
}

fn projects_allowed(state: &Shared, session: &BrowserSession) -> bool {
    session_is_admin(state, session)
        && state.projects.is_some()
        && state.config.projects_owner_email.as_deref() == Some(session.email.as_str())
}

pub fn authorize_projects<'a>(
    state: &'a Shared,
    headers: &HeaderMap,
) -> Result<&'a crate::projects::BrowserProjects, ApiError> {
    let (_, session) = authorize_write(state, headers)?;
    state
        .projects
        .as_ref()
        .filter(|_| projects_allowed(state, &session))
        .ok_or_else(ApiError::forbidden)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionResponse {
    #[serde(flatten)]
    session: BrowserSession,
    administrator: bool,
    can_preview_family: bool,
    family_preview: bool,
    chatgpt_enabled: bool,
    local_llm_enabled: bool,
    projects_enabled: bool,
    endeavours_enabled: bool,
    hockey_inventory_enabled: bool,
    hockey_inventory_can_import: bool,
    hockey_sales_enabled: bool,
    hockey_market_enabled: bool,
    hockey_watch_enabled: bool,
}

async fn session(
    State(state): State<Shared>,
    headers: HeaderMap,
) -> Result<Json<SessionResponse>, ApiError> {
    let (_, session) = authenticate(&state, &headers)?;
    Ok(Json(session_response(&state, session)))
}

fn session_response(state: &Shared, session: BrowserSession) -> SessionResponse {
    let administrator = session_is_admin(state, &session);
    let hockey_inventory_enabled = hockey_inventory_allowed(state, &session);
    SessionResponse {
        administrator,
        can_preview_family: state.config.is_browser_admin(&session.email),
        family_preview: session.family_preview,
        chatgpt_enabled: state.chatgpt.is_some() && administrator,
        local_llm_enabled: is_local_llm_owner(state, &session),
        projects_enabled: projects_allowed(state, &session),
        endeavours_enabled: crate::endeavours::enabled(state, &session),
        hockey_inventory_enabled,
        hockey_inventory_can_import: hockey_inventory_enabled
            && state.config.hockey_inventory_database.is_none(),
        hockey_sales_enabled: hockey_inventory_enabled && state.hockey_market.sales.is_some(),
        hockey_market_enabled: hockey_inventory_enabled && state.hockey_market.snapshot.is_some(),
        hockey_watch_enabled: hockey_inventory_enabled && state.hockey_market.watch.is_some(),
        session,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FamilyPreviewInput {
    enabled: bool,
}

async fn set_family_preview(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(input): Json<FamilyPreviewInput>,
) -> Result<Json<SessionResponse>, ApiError> {
    let (hash, mut session) = authorize_write(&state, &headers)?;
    // The underlying owner identity is required to enter and to leave preview.
    if !state.config.is_browser_admin(&session.email) {
        return Err(ApiError::forbidden());
    }
    state
        .repository
        .set_family_preview(&hash, input.enabled)
        .map_err(|_| ApiError::unavailable())?;
    session.family_preview = input.enabled;
    Ok(Json(session_response(&state, session)))
}

async fn hockey_inventory_query(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<InventoryPage>, ApiError> {
    let (_, session) = authorize_write(&state, request.headers())?;
    if !hockey_inventory_allowed(&state, &session) {
        return Err(ApiError::forbidden());
    }
    let Json(query) = Json::<InventoryQuery>::from_request(request, &state)
        .await
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid inventory query."))?;
    let permit = state
        .workers
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let inventory = state.hockey_inventory.as_ref().ok_or_else(ApiError::forbidden)?;
        inventory.query(query).map(Json).map_err(|error| match error {
            InventoryError::Invalid(message) => ApiError(StatusCode::BAD_REQUEST, message),
            InventoryError::Busy | InventoryError::Unavailable => ApiError::unavailable(),
        })
    })
    .await
    .map_err(|_| ApiError::unavailable())?
}

async fn local_llm_chat(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<crate::local_llm::ChatReply>, ApiError> {
    let (_, session) = authorize_write(&state, request.headers())?;
    let service = state
        .local_llm
        .as_ref()
        .filter(|_| is_local_llm_owner(&state, &session))
        .ok_or_else(ApiError::forbidden)?;
    let Json(input) = Json::<crate::local_llm::ChatInput>::from_request(request, &state)
        .await
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid local chat request."))?;
    service.chat(input).await.map(Json).map_err(|error| ApiError(error.0, error.1))
}
async fn logout(State(state): State<Shared>, headers: HeaderMap) -> Result<Response, ApiError> {
    let (hash, _) = authorize_write(&state, &headers)?;
    state
        .repository
        .logout(&hash)
        .map_err(|_| ApiError::unavailable())?;
    let mut response = StatusCode::NO_CONTENT.into_response();
    crate::oauth::set_cookie(
        &mut response,
        cookie(state.config.session_cookie(), "", state.config.secure(), 0),
    )?;
    Ok(response)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NavigationInput {
    collapsed: bool,
}
async fn save_navigation(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(input): Json<NavigationInput>,
) -> Result<Json<Value>, ApiError> {
    let (_, session) = authorize_write(&state, &headers)?;
    state
        .repository
        .save_navigation(&session.email, input.collapsed)
        .map_err(|_| ApiError::unavailable())?;
    Ok(Json(Value::Null))
}
fn bounded_json(value: &Value, depth: usize) -> bool {
    if depth > 16 {
        return false;
    }
    match value {
        Value::String(text) => text.len() <= 32 * 1024,
        Value::Array(values) => {
            values.len() <= 1000 && values.iter().all(|value| bounded_json(value, depth + 1))
        }
        Value::Object(values) => {
            values.len() <= 128
                && values
                    .iter()
                    .all(|(key, value)| key.len() <= 128 && bounded_json(value, depth + 1))
        }
        _ => true,
    }
}
async fn media_command(
    State(state): State<Shared>,
    headers: HeaderMap,
    Path(command): Path<String>,
    Json(args): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    authorize_write(&state, &headers)?;
    if command.len() > 64
        || !overlay_forge_media_lib::runtime::MediaRuntime::handles_command(&command)
    {
        return Err(ApiError::forbidden());
    }
    if !args.is_object() || !bounded_json(&args, 0) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid Media request."));
    }
    let permit = state
        .workers
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable())?;
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        state.media.dispatch(&command, args)
    })
    .await
    .map_err(|_| ApiError::unavailable())?;
    result.map(Json).map_err(ApiError::media)
}
