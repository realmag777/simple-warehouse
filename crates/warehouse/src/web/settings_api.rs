//! Ajustes, General: club name, logo, port, start with Windows. These live
//! in `settings.json`; the file keeps every other field as it is.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{ApiError, ApiResult};
use crate::app::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/settings/general", get(general_get).put(general_put))
        .route("/api/settings/logo", post(logo_post).layer(DefaultBodyLimit::max(3 * 1024 * 1024)))
}

async fn general_get(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let s = state.settings();
    Ok(Json(json!({
        "club_name": s.club_name,
        "port": s.port,
        "autostart": s.autostart,
        "logo_path": s.logo_path,
    })))
}

#[derive(Deserialize)]
struct GeneralBody {
    club_name: String,
    port: u16,
    autostart: bool,
}

async fn general_put(State(state): State<AppState>, Json(body): Json<GeneralBody>) -> ApiResult<Json<Value>> {
    let name = body.club_name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::bad_request("error.club_name_empty"));
    }
    if body.port < 1024 {
        return Err(ApiError::bad_request("error.port_invalid"));
    }
    let before = state.settings();
    let changes = [
        ("club_name", json!(name)),
        ("port", json!(body.port)),
        ("autostart", json!(body.autostart)),
    ];
    crate::settings::save_fields(&state.paths.settings, &before, &changes).map_err(|e| ApiError::internal(e.to_string()))?;
    // The port changes on the next start; the rest at once.
    state.update_settings(|s| {
        s.club_name = name.clone();
        s.autostart = body.autostart;
    });
    if !state.demo {
        if let Ok(exe) = std::env::current_exe() {
            crate::winutil::apply_autostart(body.autostart, &exe);
        }
    }
    log::info!("general settings saved (port {} -> {})", before.port, body.port);
    Ok(Json(json!({ "club_name": name, "restart": body.port != before.port })))
}

/// A new club logo: saved as `assets\logo.<ext>` next to the exe and named
/// in settings.json.
async fn logo_post(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> ApiResult<Json<Value>> {
    let content_type = headers.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("");
    let extension = match content_type {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/svg+xml" => "svg",
        "image/webp" => "webp",
        _ => return Err(ApiError::bad_request("error.logo_type")),
    };
    if body.is_empty() || body.len() > 2 * 1024 * 1024 {
        return Err(ApiError::bad_request("error.logo_size"));
    }
    let relative = format!("assets/logo.{extension}");
    let target = state.paths.base.join("assets").join(format!("logo.{extension}"));
    std::fs::create_dir_all(target.parent().unwrap_or(&state.paths.base)).map_err(|e| ApiError::internal(e.to_string()))?;
    std::fs::write(&target, &body).map_err(|e| ApiError::internal(e.to_string()))?;
    let before = state.settings();
    crate::settings::save_fields(&state.paths.settings, &before, &[("logo_path", json!(relative))])
        .map_err(|e| ApiError::internal(e.to_string()))?;
    state.update_settings(|s| s.logo_path = relative.clone());
    log::info!("club logo replaced: {}", target.display());
    Ok(Json(json!({ "logo_path": relative })))
}
