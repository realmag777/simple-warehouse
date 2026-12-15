//! Local web server: embedded interface plus the JSON API, on 127.0.0.1 only.

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use rust_embed::RustEmbed;
use serde_json::{json, Value};

use crate::app::{today, AppState};

/// Interface files compiled into the executable.
#[derive(RustEmbed)]
#[folder = "ui/"]
pub struct Ui;

/// JSON error returned by API handlers. The message may be a dictionary key:
/// the interface shows it in its language.
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
}

impl ApiError {
    pub fn bad_request(message: impl Into<String>) -> ApiError {
        ApiError { status: StatusCode::BAD_REQUEST, message: message.into() }
    }

    pub fn not_found(message: impl Into<String>) -> ApiError {
        ApiError { status: StatusCode::NOT_FOUND, message: message.into() }
    }

    pub fn conflict(message: impl Into<String>) -> ApiError {
        ApiError { status: StatusCode::CONFLICT, message: message.into() }
    }

    pub fn internal(message: impl Into<String>) -> ApiError {
        ApiError { status: StatusCode::INTERNAL_SERVER_ERROR, message: message.into() }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(err: rusqlite::Error) -> Self {
        log::error!("database error: {err}");
        ApiError::internal("error.database")
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        // Business rules fail with a dictionary key as the message.
        if let Some(api) = err.downcast_ref::<ApiError>() {
            return ApiError { status: api.status, message: api.message.clone() };
        }
        log::error!("internal error: {err:#}");
        ApiError::internal(err.to_string())
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ApiError {}

pub type ApiResult<T> = Result<T, ApiError>;

/// Run blocking database work off the async threads.
pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> ApiResult<T> + Send + 'static) -> ApiResult<T> {
    tokio::task::spawn_blocking(work).await.map_err(|e| ApiError::internal(e.to_string()))?
}

mod backup_api;
mod catalog_api;
mod extras_api;
mod people_api;
pub mod docs_api;
mod print_api;
mod reports_api;
mod settings_api;

/// A PDF answer the browser saves under `name`.
pub fn pdf_response(bytes: Vec<u8>, name: &str) -> Response {
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    // The interface names the file itself; this name is only a fallback.
    let ascii: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || "-_. ".contains(*c)).collect();
    if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"{ascii}\"")) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/bootstrap", get(bootstrap))
        .route("/api/status", get(status))
        .route("/api/language", put(language_put))
        .route("/logo", get(logo))
        .merge(settings_api::routes())
        .merge(catalog_api::routes())
        .merge(print_api::routes())
        .merge(docs_api::routes())
        .merge(reports_api::routes())
        .merge(backup_api::routes())
        .merge(extras_api::routes())
        .merge(people_api::routes())
        .fallback(static_file)
        .layer(middleware::from_fn_with_state(state.clone(), local_only))
        .with_state(state)
}

/// Reject requests that do not come from the local interface itself.
///
/// The server listens on 127.0.0.1 only, but a web page opened in the same
/// browser could still try to call it. Checking `Host` stops DNS rebinding,
/// checking `Origin` stops cross-site requests.
async fn local_only(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let settings = state.settings();
    let port = settings.port;
    let allowed_hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}"), format!("[::1]:{port}")];
    let host_ok = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map(|host| allowed_hosts.iter().any(|allowed| allowed.eq_ignore_ascii_case(host)))
        .unwrap_or(false);
    if !host_ok {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    if let Some(origin) = request.headers().get(header::ORIGIN) {
        let origin = origin.to_str().unwrap_or("");
        let origin_ok = allowed_hosts.iter().any(|allowed| origin.eq_ignore_ascii_case(&format!("http://{allowed}")));
        if !origin_ok {
            return (StatusCode::FORBIDDEN, "forbidden").into_response();
        }
    }
    // Calls made on behalf of Claude Desktop are accepted only when the MCP
    // bridge is switched on in settings.json.
    let from_mcp = request
        .headers()
        .get("x-almacen-actor")
        .and_then(|value| value.to_str().ok())
        .map(|value| value == "mcp")
        .unwrap_or(false);
    if from_mcp && !settings.mcp.enabled {
        return ApiError { status: StatusCode::FORBIDDEN, message: state.dict.t("mcp.disabled") }.into_response();
    }
    // Claude may read, and prepare a draft order; nothing else.
    if from_mcp && request.method() != axum::http::Method::GET && request.uri().path() != "/api/mcp/draft-order" {
        return ApiError { status: StatusCode::FORBIDDEN, message: state.dict.t("mcp.read_only") }.into_response();
    }
    next.run(request).await
}

/// Serve an embedded interface file. Nothing is cached by the browser, so a
/// new exe always shows its own interface.
async fn static_file(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if path.starts_with("api/") {
        return ApiError::not_found("not found").into_response();
    }
    match Ui::get(path) {
        Some(file) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            let mut response = Response::new(Body::from(file.data.into_owned()));
            let headers = response.headers_mut();
            if let Ok(value) = HeaderValue::from_str(mime.as_ref()) {
                headers.insert(header::CONTENT_TYPE, value);
            }
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
            response
        }
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

/// Everything the interface needs to draw its first screen.
async fn bootstrap(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let settings = state.settings();
    Ok(Json(json!({
        "club_name": settings.club_name,
        "logo_path": settings.logo_path,
        "currency": settings.currency,
        "version": env!("CARGO_PKG_VERSION"),
        "today": today().format("%Y-%m-%d").to_string(),
        "demo": state.demo,
        "language": state.dict.language(),
        "languages": state.dict.languages(),
        "dict": state.dict.as_json(),
        "simple": crate::config::interface(&state.db.lock())?.simple,
    })))
}

#[derive(Debug, serde::Deserialize)]
struct LanguageBody {
    code: String,
}

/// Switch the interface language and remember it in the database.
async fn language_put(State(state): State<AppState>, Json(body): Json<LanguageBody>) -> ApiResult<Json<Value>> {
    let conn = state.db.lock();
    if !state.dict.set_language(&body.code) {
        return Err(ApiError::bad_request("error.language_unknown"));
    }
    crate::db::meta_set(&conn, crate::i18n::META_KEY, state.dict.language())?;
    log::info!("interface language set to {}", state.dict.language());
    Ok(Json(json!({ "language": state.dict.language() })))
}

/// The club logo of the top bar, read from its file on every request so that
/// a replaced file shows up after a page reload.
async fn logo(State(state): State<AppState>) -> Response {
    let settings = state.settings();
    let (bytes, mime) = crate::logo::load(&state.paths.base, &settings.logo_path);
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    // The file comes from outside the exe: an SVG opened on its own must not
    // be able to run scripts on the origin of the program.
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; sandbox"),
    );
    response
}

/// Live indicators of the top bar: the last backup, an update waiting.
async fn status(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let update = state.update_waiting.lock().map(|u| u.clone()).unwrap_or(None);
    let task_state = state.clone();
    let backup = blocking(move || Ok(crate::backup::indicator(&task_state))).await?;
    Ok(Json(json!({ "update": update, "backup": backup })))
}
