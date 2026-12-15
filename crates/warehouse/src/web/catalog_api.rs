//! Products, suppliers and categories over HTTP.

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{blocking, ApiError, ApiResult};
use crate::app::{now_string, AppState};
use crate::db::{audit, catalog};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/catalog", get(catalog_get))
        .route("/api/products", get(products_get).post(product_post))
        .route("/api/products/{id}", get(product_get).put(product_put).delete(product_delete))
        .route("/api/products/{id}/duplicate", post(product_duplicate))
        .route(
            "/api/products/{id}/photo",
            get(photo_get).post(photo_post).delete(photo_delete).layer(DefaultBodyLimit::max(crate::media::MAX_UPLOAD_BYTES)),
        )
        .route("/api/products/by-code/{code}", get(by_code))
        .route("/api/suppliers", get(suppliers_get).post(supplier_post))
        .route("/api/suppliers/{id}", get(supplier_get).put(supplier_put))
        .route("/api/categories", get(categories_get).post(category_post))
        .route("/api/categories/{id}", axum::routing::put(category_put).delete(category_delete))
        .route("/api/categories/{id}/move", post(category_move))
}

/// What the drop-downs of the cards need.
async fn catalog_get(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        let suppliers: Vec<Value> = catalog::suppliers(&conn)?
            .into_iter()
            .map(|s| json!({ "id": s.id, "name": s.data.name, "active": s.data.active }))
            .collect();
        Ok(Json(json!({
            "categories": catalog::categories(&conn)?,
            "suppliers": suppliers,
            "stock": crate::config::stock(&conn)?,
        })))
    })
    .await
}

async fn products_get(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        Ok(Json(json!({ "products": crate::stock::product_list(&conn, crate::app::today())? })))
    })
    .await
}

async fn product_get(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        let product = catalog::product(&conn, id)?;
        let card = crate::stock::product_card(&conn, id, crate::app::today())?;
        Ok(Json(json!({
            "product": product,
            "stock": card,
            "has_movements": catalog::has_movements(&conn, id)?,
            "audit": audit::for_entity(&conn, "product", id, 100)?,
        })))
    })
    .await
}

async fn product_post(State(state): State<AppState>, Json(body): Json<catalog::ProductInput>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let id = catalog::product_create(&tx, &body, &now_string())?;
        tx.commit()?;
        log::info!("product {id} created");
        Ok(Json(json!({ "id": id })))
    })
    .await
}

async fn product_put(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<catalog::ProductInput>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        catalog::product_update(&tx, id, &body, &now_string())?;
        tx.commit()?;
        Ok(Json(json!({ "id": id })))
    })
    .await
}

async fn product_duplicate(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let new_id = catalog::product_duplicate(&tx, id, &state.dict.t("product.copy_word"), &now_string())?;
        tx.commit()?;
        Ok(Json(json!({ "id": new_id })))
    })
    .await
}

async fn product_delete(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        catalog::product_delete(&tx, id, &now_string())?;
        tx.commit()?;
        let _ = std::fs::remove_file(crate::media::photo_path(&state.paths.photos, id));
        log::info!("product {id} deleted");
        Ok(Json(json!({ "deleted": id })))
    })
    .await
}

async fn by_code(State(state): State<AppState>, Path(code): Path<String>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        match catalog::product_by_code(&conn, &code)? {
            Some(id) => Ok(Json(json!({ "id": id }))),
            None => Err(ApiError::not_found("error.code_unknown")),
        }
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
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("max-age=31536000"));
            response
        }
        Err(_) => ApiError::not_found("error.not_found").into_response(),
    }
}

async fn photo_post(State(state): State<AppState>, Path(id): Path<i64>, body: Bytes) -> ApiResult<Json<Value>> {
    blocking(move || {
        catalog::product(&state.db.lock(), id)?;
        crate::media::save_photo(&state.paths.photos, id, &body).map_err(|_| ApiError::bad_request("error.photo_invalid"))?;
        let conn = state.db.lock();
        let version = catalog::product_photo_changed(&conn, id, true, &now_string())?;
        Ok(Json(json!({ "photo_version": version })))
    })
    .await
}

async fn photo_delete(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        catalog::product(&conn, id)?;
        let _ = std::fs::remove_file(crate::media::photo_path(&state.paths.photos, id));
        catalog::product_photo_changed(&conn, id, false, &now_string())?;
        Ok(Json(json!({ "photo_version": 0 })))
    })
    .await
}

async fn suppliers_get(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        Ok(Json(json!({ "suppliers": catalog::suppliers(&conn)? })))
    })
    .await
}

async fn supplier_get(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        let supplier = catalog::supplier(&conn, id)?;
        let mut stmt = conn.prepare(
            "SELECT id, sku, name, variant, price_cents, cost_cents, active FROM products WHERE supplier_id = ?1 ORDER BY name COLLATE NOCASE, variant",
        )?;
        let products: Vec<Value> = stmt
            .query_map([id], |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?, "sku": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?,
                    "variant": r.get::<_, String>(3)?, "price_cents": r.get::<_, i64>(4)?, "cost_cents": r.get::<_, i64>(5)?,
                    "active": r.get::<_, bool>(6)?,
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Json(json!({
            "supplier": supplier,
            "products": products,
            "purchases": crate::stock::supplier_purchases(&conn, id, crate::app::today())?,
            "audit": audit::for_entity(&conn, "supplier", id, 100)?,
        })))
    })
    .await
}

async fn supplier_post(State(state): State<AppState>, Json(body): Json<catalog::SupplierInput>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let id = catalog::supplier_create(&tx, &body, &now_string())?;
        tx.commit()?;
        Ok(Json(json!({ "id": id })))
    })
    .await
}

async fn supplier_put(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<catalog::SupplierInput>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        catalog::supplier_update(&tx, id, &body, &now_string())?;
        tx.commit()?;
        Ok(Json(json!({ "id": id })))
    })
    .await
}

async fn categories_get(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || Ok(Json(json!({ "categories": catalog::categories(&state.db.lock())? })))).await
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

async fn category_post(State(state): State<AppState>, Json(body): Json<NameBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let id = catalog::category_create(&state.db.lock(), &body.name, &now_string())?;
        Ok(Json(json!({ "id": id })))
    })
    .await
}

async fn category_put(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<NameBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        catalog::category_rename(&state.db.lock(), id, &body.name, &now_string())?;
        Ok(Json(json!({ "id": id })))
    })
    .await
}

async fn category_delete(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        catalog::category_delete(&tx, id, &now_string())?;
        tx.commit()?;
        Ok(Json(json!({ "deleted": id })))
    })
    .await
}

#[derive(Deserialize)]
struct MoveBody {
    delta: i64,
}

async fn category_move(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<MoveBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        catalog::category_move(&tx, id, body.delta)?;
        tx.commit()?;
        Ok(Json(json!({ "id": id })))
    })
    .await
}
