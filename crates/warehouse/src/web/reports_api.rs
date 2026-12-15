//! Statistics, the cash of the day, report and data exports (CSV / PDF) and
//! the product import.

use std::collections::HashMap;

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Datelike;
use serde_json::{json, Value};

use super::{blocking, pdf_response, ApiError, ApiResult};
use crate::app::{now_string, today, AppState};
use crate::{export, fmt, import, reports};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/stats", get(stats_get))
        .route("/api/cash", get(cash_get))
        .route("/api/reports/{file}", get(report_file))
        .route("/api/export/{file}", get(export_file))
        .route("/api/import/preview", post(import_preview).layer(DefaultBodyLimit::max(20 * 1024 * 1024)))
        .route("/api/import/apply", post(import_apply).layer(DefaultBodyLimit::max(20 * 1024 * 1024)))
}

/// `from` / `to` of a request, this month by default.
fn period(query: &HashMap<String, String>) -> (String, String) {
    let today = today();
    let valid = |key: &str| query.get(key).and_then(|v| chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").ok()).map(|d| d.to_string());
    let from = valid("from").unwrap_or_else(|| today.with_day(1).unwrap_or(today).to_string());
    let to = valid("to").unwrap_or_else(|| today.to_string());
    (from, to)
}

async fn stats_get(State(state): State<AppState>, Query(query): Query<HashMap<String, String>>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        let (from, to) = period(&query);
        Ok(Json(json!({
            "from": from,
            "to": to,
            "months": reports::monthly(&conn, today(), 12)?,
            "by_units": reports::best_sellers(&conn, &from, &to, false, 10)?,
            "by_margin": reports::best_sellers(&conn, &from, &to, true, 10)?,
            "categories": reports::by_category(&conn, &from, &to)?,
            "payments": reports::by_payment(&conn, &from, &to)?,
            "suppliers": reports::purchases_by_supplier(&conn, &from, &to)?,
            "totals": crate::db::docs::sales_between(&conn, &from, &to)?,
        })))
    })
    .await
}

async fn cash_get(State(state): State<AppState>, Query(query): Query<HashMap<String, String>>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let (_, date) = period(&query);
        Ok(Json(json!(reports::cash_day(&state.db.lock(), &date)?)))
    })
    .await
}

fn csv_response(bytes: Vec<u8>, name: &str) -> Response {
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/csv; charset=utf-8"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    let ascii: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
    if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"{ascii}\"")) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

/// `/api/reports/<name>.csv` or `.pdf`: a report of the statistics pane.
async fn report_file(State(state): State<AppState>, Path(file): Path<String>, Query(query): Query<HashMap<String, String>>) -> ApiResult<Response> {
    blocking(move || {
        let (name, ext) = file.rsplit_once('.').ok_or_else(|| ApiError::not_found("error.not_found"))?;
        let (from, to) = period(&query);
        let conn = state.db.lock();
        let table = reports::table(&conn, &state.dict, name, &from, &to, today())?.ok_or_else(|| ApiError::not_found("error.not_found"))?;
        drop(conn);
        match ext {
            "csv" => Ok(csv_response(export::report(&table), &file)),
            "pdf" => {
                let settings = state.settings();
                let count = table.columns.len().max(1) as f32;
                // The first column is the widest; the rest share what is left.
                let first = (crate::pdf::CONTENT_W * 0.36).round();
                let rest = (crate::pdf::CONTENT_W - first) / (count - 1.0).max(1.0);
                let columns = table
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(i, (title, right))| crate::pdf::Column { title: title.clone(), width: if i == 0 { first } else { rest }, right: *right })
                    .collect();
                let pdf = crate::pdf::render(&crate::pdf::Table {
                    title: format!("{} · {}", settings.club_name, table.title),
                    subtitle: state.dict.tf("pdf.report_subtitle", &[("date", &fmt::date(&today().to_string()))]),
                    columns,
                    rows: table.rows,
                    page_text: state.dict.t("pdf.page"),
                });
                if name == "cash" {
                    let path = state.paths.docs.join("caja").join(&to[..4]).join(format!("Cierre de caja {to}.pdf"));
                    if let Err(err) = crate::media::write_atomic(&path, &pdf) {
                        log::warn!("cannot keep {}: {err}", path.display());
                    }
                }
                Ok(pdf_response(pdf, &file))
            }
            _ => Err(ApiError::not_found("error.not_found")),
        }
    })
    .await
}

/// `/api/export/<what>.csv`: the data exports of Ajustes, Exportar.
async fn export_file(State(state): State<AppState>, Path(file): Path<String>, Query(query): Query<HashMap<String, String>>) -> ApiResult<Response> {
    blocking(move || {
        let conn = state.db.lock();
        let dict = &state.dict;
        let (from, to) = period(&query);
        let year: i32 = query.get("year").and_then(|y| y.parse().ok()).unwrap_or_else(|| today().year());
        let bytes = match file.as_str() {
            "productos.csv" => export::products(&conn, dict, today())?,
            "proveedores.csv" => export::suppliers(&conn, dict)?,
            "documentos.csv" => export::documents(&conn, dict, &from, &to)?,
            "ventas-por-mes.csv" => export::sales_by_month(&conn, dict, year)?,
            "historial.csv" => export::audit(&conn, dict, &from, &to)?,
            _ => return Err(ApiError::not_found("error.not_found")),
        };
        log::info!("export {file} ({} bytes)", bytes.len());
        Ok(csv_response(bytes, &file))
    })
    .await
}

fn uploaded(headers: &HeaderMap, body: &Bytes) -> ApiResult<import::Table> {
    let name = headers.get("x-file-name").and_then(|v| v.to_str().ok()).unwrap_or("lista.csv").to_string();
    import::read_table(body, &name).map_err(|_| ApiError::bad_request("import.unreadable"))
}

fn planned(state: &AppState, table: &import::Table) -> ApiResult<import::Plan> {
    import::plan(&state.db.lock(), table).map_err(|e| {
        let text = e.to_string();
        if text.starts_with("import.") {
            ApiError::bad_request(text)
        } else {
            ApiError::internal(text)
        }
    })
}

async fn import_preview(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> ApiResult<Json<Value>> {
    blocking(move || {
        let table = uploaded(&headers, &body)?;
        let plan = planned(&state, &table)?;
        Ok(Json(json!(plan)))
    })
    .await
}

async fn import_apply(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> ApiResult<Json<Value>> {
    blocking(move || {
        let table = uploaded(&headers, &body)?;
        let plan = planned(&state, &table)?;
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let number = import::apply(&tx, &plan, today(), &now_string())?;
        tx.commit()?;
        log::info!("product import applied: {} new, {} updated, {} skipped", plan.created, plan.updated, plan.skipped);
        Ok(Json(json!({ "created": plan.created, "updated": plan.updated, "skipped": plan.skipped, "count_number": number })))
    })
    .await
}
