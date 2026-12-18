//! The shop catalogue over HTTP: products, their photos, selling and own use.

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{blocking, ApiError, ApiResult};
use crate::app::{now_string, today, AppState};
use crate::db::{sellers, shop};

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
        .route("/api/movements/{id}/return", post(return_post))
        .route("/api/history", get(history_get))
        .route("/api/admin/sellers", post(sellers_post))
        .route("/api/admin/sellers/add", post(seller_add))
        .route("/api/admin/sellers/{id}", post(seller_update))
        .route("/api/admin/sellers/{id}/remove", post(seller_remove))
        .route("/api/admin/password", post(admin_password))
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

/// Products are added, changed and removed only by the administrator: the
/// interface sends the password in `X-Admin-Password`, percent-encoded (a
/// header carries ASCII only; the photo upload has no JSON body for it).
const ADMIN_HEADER: &str = "x-admin-password";

fn header_password(headers: &HeaderMap) -> String {
    let raw = headers.get(ADMIN_HEADER).and_then(|v| v.to_str().ok()).unwrap_or("");
    percent_decode(raw)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(b) = text.get(i + 1..i + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn require_admin(conn: &rusqlite::Connection, headers: &HeaderMap) -> ApiResult<()> {
    sellers::require_admin(conn, &header_password(headers))
}

async fn product_post(State(state): State<AppState>, headers: HeaderMap, Json(body): Json<shop::ProductInput>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        require_admin(&conn, &headers)?;
        let tx = conn.transaction()?;
        let id = shop::create(&tx, &body, today(), &now_string())?;
        let product = shop::product(&tx, id)?;
        tx.commit()?;
        log::info!("product {id} added");
        Ok(Json(json!({ "product": product })))
    })
    .await
}

async fn product_put(State(state): State<AppState>, Path(id): Path<i64>, headers: HeaderMap, Json(body): Json<shop::ProductInput>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        require_admin(&conn, &headers)?;
        let tx = conn.transaction()?;
        shop::update(&tx, id, &body, today(), &now_string())?;
        let product = shop::product(&tx, id)?;
        tx.commit()?;
        Ok(Json(json!({ "product": product })))
    })
    .await
}

async fn product_delete(State(state): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        require_admin(&conn, &headers)?;
        shop::remove(&conn, id, &now_string())?;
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

async fn photo_post(State(state): State<AppState>, Path(id): Path<i64>, headers: HeaderMap, body: Bytes) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        require_admin(&conn, &headers)?;
        shop::product(&conn, id)?;
        crate::media::save_photo(&state.paths.photos, id, &body).map_err(|_| ApiError::bad_request("error.photo_invalid"))?;
        let version = shop::photo_changed(&conn, id, true, &now_string())?;
        Ok(Json(json!({ "photo_version": version })))
    })
    .await
}

async fn photo_delete(State(state): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        require_admin(&conn, &headers)?;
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
    /// A seller's password for a sale, the administrator's for own use.
    #[serde(default)]
    password: String,
}

async fn take_post(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<TakeBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        let seller = sellers::signer(&conn, &body.kind, &body.password)?;
        let moved = shop::take(&conn, id, &body.kind, body.units, &body.person, &seller, today(), &now_string())?;
        log::info!("{} of {} units of product {id} by {seller}", moved.kind, moved.units);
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

#[derive(Deserialize)]
struct ReturnBody {
    units: i64,
    /// A seller's or the administrator's password.
    #[serde(default)]
    password: String,
}

/// A return of units of an earlier sale: back into stock.
async fn return_post(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<ReturnBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let seller = sellers::signer(&conn, "sale", &body.password)?;
        let tx = conn.transaction()?;
        let moved = shop::give_back(&tx, id, body.units, &seller, today(), &now_string())?;
        tx.commit()?;
        log::info!("return of {} units of sale {id} by {seller}", moved.units);
        Ok(Json(json!(moved)))
    })
    .await
}

/// Statistics: who got what and when in a period.
async fn history_get(State(state): State<AppState>, Query(q): Query<shop::HistoryQuery>) -> ApiResult<Json<Value>> {
    blocking(move || Ok(Json(json!(shop::history(&state.db.lock(), &q)?)))).await
}

// ------------------------------------------------- Ajustes: sellers (admin)

/// Every "Ajustes" call carries the administrator password.
#[derive(Deserialize)]
struct AdminBody {
    admin: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    password: String,
}

fn seller_list(conn: &rusqlite::Connection) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "sellers": sellers::list(conn)? })))
}

/// Check the administrator password and list the sellers.
async fn sellers_post(State(state): State<AppState>, Json(body): Json<AdminBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        sellers::require_admin(&conn, &body.admin)?;
        seller_list(&conn)
    })
    .await
}

async fn seller_add(State(state): State<AppState>, Json(body): Json<AdminBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        sellers::require_admin(&conn, &body.admin)?;
        let id = sellers::add(&conn, &body.name, &body.password, &now_string())?;
        log::info!("seller {id} added");
        seller_list(&conn)
    })
    .await
}

async fn seller_update(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<AdminBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        sellers::require_admin(&conn, &body.admin)?;
        sellers::update(&conn, id, &body.name, &body.password, &now_string())?;
        log::info!("seller {id} changed");
        seller_list(&conn)
    })
    .await
}

async fn seller_remove(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<AdminBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        sellers::require_admin(&conn, &body.admin)?;
        sellers::remove(&conn, id, &now_string())?;
        log::info!("seller {id} removed");
        seller_list(&conn)
    })
    .await
}

/// A new administrator password (`password`), signed with the current one.
async fn admin_password(State(state): State<AppState>, Json(body): Json<AdminBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        sellers::require_admin(&conn, &body.admin)?;
        sellers::set_admin_password(&conn, &body.password)?;
        log::info!("administrator password changed");
        Ok(Json(json!({ "ok": true })))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::percent_decode;

    #[test]
    fn the_admin_header_is_percent_decoded() {
        assert_eq!(percent_decode("2007v"), "2007v");
        assert_eq!(percent_decode("contrase%C3%B1a%20nueva"), "contraseña nueva");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%4"), "%zz%4");
    }
}
