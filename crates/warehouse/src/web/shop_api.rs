//! The shop catalogue over HTTP: products, their photos, selling and own use.

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{blocking, ApiError, ApiResult};
use crate::app::{now_string, today, AppState};
use crate::db::shop;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/catalog", get(catalog_get))
        .route("/api/products", post(product_post))
        .route("/api/products/{id}", put(product_put).delete(product_delete))
        .route(
            "/api/products/{id}/photo",
            get(photo_get).post(photo_post).delete(photo_delete).layer(DefaultBodyLimit::max(crate::media::MAX_UPLOAD_BYTES)),
        )
        .route("/api/products/{id}/take", post(take_post))
        .route("/api/movements/{id}/undo", post(undo_post))
        .route("/api/history", get(history_get))
}

/// Everything the catalogue screen draws: products, supplier names, today's sales.
async fn catalog_get(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        let (sales_cents, sales_units) = shop::sales_of_day(&conn, today())?;
        Ok(Json(json!({
            "products": shop::products(&conn)?,
            "suppliers": shop::suppliers(&conn)?,
            "names": shop::names(&conn)?,
            "today": { "sales_cents": sales_cents, "sales_units": sales_units },
        })))
    })
    .await
}

async fn product_post(State(state): State<AppState>, Json(body): Json<shop::ProductInput>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let id = shop::create(&tx, &body, today(), &now_string())?;
        let product = shop::product(&tx, id)?;
        tx.commit()?;
        log::info!("product {id} added");
        Ok(Json(json!({ "product": product })))
    })
    .await
}

async fn product_put(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<shop::ProductInput>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        shop::update(&tx, id, &body, today(), &now_string())?;
        let product = shop::product(&tx, id)?;
        tx.commit()?;
        Ok(Json(json!({ "product": product })))
    })
    .await
}

async fn product_delete(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        shop::remove(&state.db.lock(), id, &now_string())?;
        log::info!("product {id} taken out of the catalogue");
        Ok(Json(json!({ "id": id })))
    })
    .await
}

async fn photo_get(State(state): State<AppState>, Path(id): Path<i64>) -> Response {
    match std::fs::read(crate::media::photo_path(&state.paths.photos, id)) {
        Ok(bytes) => {
            let mut response = Response::new(Body::from(bytes));
            let headers = response.headers_mut();
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg"));
            // The version in the URL changes with every new photo.
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000"));
            response
        }
        Err(_) => (StatusCode::NOT_FOUND, "no photo").into_response(),
    }
}

async fn photo_post(State(state): State<AppState>, Path(id): Path<i64>, body: Bytes) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        shop::product(&conn, id)?;
        crate::media::save_photo(&state.paths.photos, id, &body).map_err(|_| ApiError::bad_request("error.photo_invalid"))?;
        let version = shop::photo_changed(&conn, id, true, &now_string())?;
        Ok(Json(json!({ "photo_version": version })))
    })
    .await
}

async fn photo_delete(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        let _ = std::fs::remove_file(crate::media::photo_path(&state.paths.photos, id));
        shop::photo_changed(&conn, id, false, &now_string())?;
        Ok(Json(json!({ "photo_version": 0 })))
    })
    .await
}

#[derive(Deserialize)]
struct TakeBody {
    /// `sale` or `own_use`.
    kind: String,
    units: i64,
    /// For whom: the customer, or who took it (optional).
    #[serde(default)]
    person: String,
}

async fn take_post(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<TakeBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let moved = shop::take(&state.db.lock(), id, &body.kind, body.units, &body.person, today(), &now_string())?;
        log::info!("{} of {} units of product {id}", moved.kind, moved.units);
        Ok(Json(json!(moved)))
    })
    .await
}

async fn undo_post(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let moved = shop::undo(&tx, id, today(), &now_string())?;
        tx.commit()?;
        log::info!("movement {id} undone");
        Ok(Json(json!(moved)))
    })
    .await
}

/// Statistics: who got what and when in a period.
async fn history_get(State(state): State<AppState>, Query(q): Query<shop::HistoryQuery>) -> ApiResult<Json<Value>> {
    blocking(move || Ok(Json(json!(shop::history(&state.db.lock(), &q)?)))).await
}
