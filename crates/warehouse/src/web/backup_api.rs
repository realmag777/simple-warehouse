//! Ajustes, Copias de seguridad and Actualizaciones: run a backup, restore
//! one, folders and schedule, the shared update folder, the folder chooser.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{blocking, ApiError, ApiResult};
use crate::app::{now_string, AppState};
use crate::backup::{self, RestoreError};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/backup/status", get(status))
        .route("/api/backup/run", post(run))
        .route("/api/backup/list", get(list))
        .route("/api/backup/restore", post(restore_upload).layer(DefaultBodyLimit::max(1024 * 1024 * 1024)))
        .route("/api/backup/restore-file", post(restore_file))
        .route("/api/backup/settings", put(settings_put))
        .route("/api/settings/update", get(update_get).put(update_put))
        .route("/api/fs/dirs", get(fs_dirs))
        .route("/api/fs/mkdir", post(fs_mkdir))
}

async fn status(State(app): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || Ok(Json(backup::status(&app)))).await
}

async fn list(State(app): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || Ok(Json(json!({ "copies": backup::available(&app) })))).await
}

async fn run(State(app): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || match backup::run(&app) {
        Ok(outcome) => {
            let conn = app.db.lock();
            crate::db::audit::record(&conn, &now_string(), "backup", None, "run", None, Some(&json!({ "ok": outcome.ok })))?;
            Ok(Json(json!(outcome)))
        }
        Err(err) => {
            log::error!("manual backup failed: {err:#}");
            Err(ApiError::internal("error.backup_failed"))
        }
    })
    .await
}

fn restore_from(app: &AppState, zip: &std::path::Path, password: &str) -> ApiResult<Json<Value>> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let work = app.paths.data.join(format!("restore-work-{stamp}"));
    let result = backup::restore_archive(&app.db, &app.paths, password, zip, &work);
    let _ = std::fs::remove_dir_all(&work);
    match result {
        Ok(summary) => {
            log::info!(
                "restored: {} products, {} documents, {} files; previous state kept as {}",
                summary.products,
                summary.documents,
                summary.files,
                summary.safety_copy
            );
            let conn = app.db.lock();
            crate::db::audit::record(&conn, &now_string(), "backup", None, "restore", None, Some(&json!({ "safety_copy": summary.safety_copy })))?;
            // The restored database carries its own interface language.
            app.dict.apply_saved(&conn);
            Ok(Json(json!(summary)))
        }
        Err(RestoreError::Password) => Err(ApiError::bad_request("error.restore_password")),
        Err(RestoreError::NotOurs(detail)) => {
            log::warn!("restore rejected: {detail}");
            Err(ApiError::bad_request("error.restore_not_ours"))
        }
        Err(RestoreError::Other(err)) => {
            log::error!("restore failed: {err:#}");
            Err(ApiError::internal("error.restore_failed"))
        }
    }
}

#[derive(Deserialize)]
struct RestoreQuery {
    #[serde(default)]
    password: String,
}

/// Restore an uploaded backup zip.
async fn restore_upload(State(app): State<AppState>, Query(query): Query<RestoreQuery>, body: Bytes) -> ApiResult<Json<Value>> {
    blocking(move || {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let upload = app.paths.data.join(format!("upload-{stamp}.zip"));
        std::fs::write(&upload, &body).map_err(|e| ApiError::internal(e.to_string()))?;
        let password = if query.password.is_empty() { app.settings().backup.password } else { query.password };
        let result = restore_from(&app, &upload, &password);
        let _ = std::fs::remove_file(&upload);
        result
    })
    .await
}

#[derive(Deserialize)]
struct RestoreFileBody {
    path: String,
    #[serde(default)]
    password: String,
}

/// Restore one of the copies listed from the backup folders.
async fn restore_file(State(app): State<AppState>, Json(body): Json<RestoreFileBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        // Only a copy of our own folders, by its exact path from the list.
        let known = backup::available(&app).iter().any(|c| c["path"].as_str() == Some(body.path.as_str()));
        if !known {
            return Err(ApiError::bad_request("error.restore_not_ours"));
        }
        let password = if body.password.is_empty() { app.settings().backup.password } else { body.password };
        restore_from(&app, std::path::Path::new(&body.path), &password)
    })
    .await
}

#[derive(Deserialize)]
struct SettingsBody {
    dirs: Vec<String>,
    hour: u32,
    keep_daily: u32,
    keep_monthly: u32,
    /// `Some` changes the zip password (empty = no password).
    password: Option<String>,
}

/// Folders, schedule and password: written to settings.json (the rest of
/// the file stays as it is) and in force at once.
async fn settings_put(State(app): State<AppState>, Json(body): Json<SettingsBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        if body.hour > 23 || !(1..=365).contains(&body.keep_daily) || body.keep_monthly > 120 {
            return Err(ApiError::bad_request("error.backup_settings_invalid"));
        }
        let current = app.settings().backup;
        let mut dirs: Vec<String> = Vec::new();
        for dir in &body.dirs {
            let dir = dir.trim();
            if dir.is_empty() {
                continue;
            }
            let path = std::path::Path::new(dir);
            let known = current.dirs.iter().any(|old| old.eq_ignore_ascii_case(dir));
            // A folder being added must exist; kept ones may be offline.
            if !path.is_absolute() || (!known && !path.is_dir()) {
                return Err(ApiError::bad_request("error.dir_invalid"));
            }
            if !dirs.iter().any(|d| d.eq_ignore_ascii_case(dir)) {
                dirs.push(dir.to_string());
            }
        }
        if dirs.len() > 5 {
            return Err(ApiError::bad_request("error.backup_settings_invalid"));
        }
        let password = body.password.clone().unwrap_or(current.password.clone());
        let mut changes = vec![
            ("backup.dirs", json!(dirs)),
            ("backup.hour", json!(body.hour)),
            ("backup.keep_daily", json!(body.keep_daily)),
            ("backup.keep_monthly", json!(body.keep_monthly)),
        ];
        if body.password.is_some() {
            changes.push(("backup.password", json!(password)));
        }
        let whole = app.settings();
        crate::settings::save_fields(&app.paths.settings, &whole, &changes).map_err(|e| {
            log::error!("cannot write settings.json: {e}");
            ApiError::internal("error.settings_write")
        })?;
        app.update_settings(|s| {
            s.backup.dirs = dirs.clone();
            s.backup.hour = body.hour;
            s.backup.keep_daily = body.keep_daily;
            s.backup.keep_monthly = body.keep_monthly;
            s.backup.password = password.clone();
        });
        log::info!("backup settings saved: {} extra folder(s), daily at {}:00", dirs.len(), body.hour);
        Ok(Json(backup::status(&app)))
    })
    .await
}

async fn update_get(State(app): State<AppState>) -> ApiResult<Json<Value>> {
    let waiting = app.update_waiting.lock().map(|w| w.clone()).unwrap_or(None);
    Ok(Json(json!({
        "update_dir": app.settings().update_dir,
        "drop_dir": app.paths.base.join(crate::selfupdate::DROP_DIR).display().to_string(),
        "version": env!("CARGO_PKG_VERSION"),
        "waiting": waiting,
    })))
}

#[derive(Deserialize)]
struct UpdateBody {
    update_dir: String,
}

async fn update_put(State(app): State<AppState>, Json(body): Json<UpdateBody>) -> ApiResult<Json<Value>> {
    let dir = body.update_dir.trim().to_string();
    if !dir.is_empty() && !std::path::Path::new(&dir).is_absolute() {
        return Err(ApiError::bad_request("error.dir_invalid"));
    }
    let whole = app.settings();
    crate::settings::save_fields(&app.paths.settings, &whole, &[("update_dir", json!(dir))])
        .map_err(|_| ApiError::internal("error.settings_write"))?;
    app.update_settings(|s| s.update_dir = dir.clone());
    log::info!("update folder set to {:?}", dir);
    update_get(State(app)).await
}

#[derive(Debug, Deserialize)]
struct DirsQuery {
    #[serde(default)]
    path: String,
}

/// Folders for the folder chooser: the drives, or the sub-folders of a path.
async fn fs_dirs(Query(query): Query<DirsQuery>) -> ApiResult<Json<Value>> {
    let listing = tokio::task::spawn_blocking(move || {
        if query.path.trim().is_empty() {
            Some(crate::fsbrowse::roots())
        } else {
            crate::fsbrowse::list(&query.path)
        }
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    match listing {
        Some(listing) => Ok(Json(json!(listing))),
        None => Err(ApiError::bad_request("error.dir_invalid")),
    }
}

#[derive(Debug, Deserialize)]
struct MkdirBody {
    path: String,
    name: String,
}

async fn fs_mkdir(Json(body): Json<MkdirBody>) -> ApiResult<Json<Value>> {
    let made = tokio::task::spawn_blocking(move || crate::fsbrowse::make_dir(&body.path, &body.name))
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    match made {
        Ok(path) => Ok(Json(json!({ "path": path }))),
        Err(key) => Err(ApiError::bad_request(key)),
    }
}
