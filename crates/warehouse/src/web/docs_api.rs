//! Documents over HTTP: list, card, create, same-day edit, cancel, PDF.

use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{blocking, pdf_response, ApiResult};
use crate::app::{now_string, today, AppState};
use crate::db::{audit, docs};
use crate::docpdf;
use crate::fmt;
use crate::i18n::Dict;
use crate::pdf::Column;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/documents", get(list_get).post(create_post))
        .route("/api/documents/{id}", get(doc_get).put(doc_put))
        .route("/api/documents/{id}/cancel", post(cancel_post))
        .route("/api/documents/{id}/pdf", get(pdf_get))
        .route("/api/documents/{id}/print", post(print_post))
        .route("/api/print/stock.pdf", get(stock_pdf))
        .route("/api/overview", get(overview))
        .route("/api/orders/proposal", get(proposal_get))
        .route("/api/counts", post(count_post))
        .route("/api/products/{id}/lots", get(lots_get))
        .route("/api/print/count.pdf", post(count_sheet))
        .route("/api/sales/{id}/returnable", get(returnable_get))
        .route("/api/sales/{id}/return", post(return_post))
}

async fn list_get(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || Ok(Json(json!({ "documents": docs::list(&state.db.lock())? })))).await
}

fn display_of(conn: &Connection, id: Option<i64>) -> rusqlite::Result<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    let sales = crate::config::sales(conn)?;
    conn.query_row("SELECT kind, year, number FROM documents WHERE id = ?1", [id], |r| {
        Ok(docs::display_number(&r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, &sales.prefix))
    })
    .optional()
}

async fn doc_get(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        let doc = docs::get(&conn, id)?;
        // The receipt made from this order, if any.
        let receipt: Option<i64> = conn
            .query_row("SELECT id FROM documents WHERE order_id = ?1 AND kind = 'receipt' ORDER BY id LIMIT 1", [id], |r| r.get(0))
            .optional()?;
        Ok(Json(json!({
            "document": doc,
            "can_edit": docs::can_edit(&doc, today()),
            "cancelled_by_number": display_of(&conn, doc.cancelled_by)?,
            "cancels_number": display_of(&conn, doc.cancels)?,
            "order_number": display_of(&conn, doc.order_id)?,
            "source_number": display_of(&conn, doc.source_id)?,
            "returns": conn.prepare("SELECT id FROM documents WHERE source_id = ?1 ORDER BY id")?
                .query_map([id], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<i64>>>()?
                .into_iter().map(|rid| Ok(json!({ "id": rid, "number": display_of(&conn, Some(rid))? }))).collect::<rusqlite::Result<Vec<Value>>>()?,
            "receipt_id": receipt,
            "receipt_number": display_of(&conn, receipt)?,
            "audit": audit::for_entity(&conn, "document", id, 50)?,
        })))
    })
    .await
}

async fn create_post(State(state): State<AppState>, Json(body): Json<docs::DocInput>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let saved = docs::create(&tx, &body, today(), &now_string())?;
        tx.commit()?;
        log::info!("document {} saved ({} lines)", saved.number, body.lines.len());
        Ok(Json(json!(saved)))
    })
    .await
}

async fn doc_put(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<docs::DocInput>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let saved = docs::update(&tx, id, &body, today(), &now_string())?;
        tx.commit()?;
        log::info!("document {} edited", saved.number);
        Ok(Json(json!(saved)))
    })
    .await
}

/// Top bar figures and what the sale screen needs to know.
async fn overview(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let conn = state.db.lock();
        let sales = crate::config::sales(&conn)?;
        Ok(Json(json!({
            "figures": crate::stats::figures(&conn, today())?,
            "payments": sales.methods(),
            "sell_without_stock": crate::config::stock(&conn)?.sell_without_stock,
        })))
    })
    .await
}

async fn returnable_get(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || Ok(Json(json!({ "lines": docs::returnable(&state.db.lock(), id)? })))).await
}

async fn proposal_get(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    blocking(move || Ok(Json(json!({ "groups": crate::stock::order_proposal(&state.db.lock())? })))).await
}

async fn lots_get(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || Ok(Json(json!({ "lots": crate::lots::of_product(&state.db.lock(), id)? })))).await
}

#[derive(Deserialize)]
struct CountBody {
    scope: String,
    items: Vec<CountItem>,
}

#[derive(Deserialize)]
struct CountItem {
    product_id: i64,
    counted: i64,
}

/// Confirm a stock count: the differences with the stock of this moment.
async fn count_post(State(state): State<AppState>, Json(body): Json<CountBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let items: Vec<(i64, i64)> = body.items.iter().map(|i| (i.product_id, i.counted)).collect();
        let saved = docs::count(&tx, &body.scope, &items, today(), &now_string())?;
        tx.commit()?;
        match saved {
            Some(saved) => {
                log::info!("stock count {}: {} products counted", saved.number, items.len());
                Ok(Json(json!({ "saved": saved })))
            }
            None => Ok(Json(json!({ "saved": null }))),
        }
    })
    .await
}

#[derive(Deserialize)]
struct SheetBody {
    title: String,
    ids: Vec<i64>,
}

/// The count sheet: the products to count with an empty column to write
/// the units found. The stock of the program is not printed (a blind count).
async fn count_sheet(State(state): State<AppState>, Json(body): Json<SheetBody>) -> ApiResult<Response> {
    blocking(move || {
        let conn = state.db.lock();
        let dict = &state.dict;
        let all: HashMap<i64, crate::db::catalog::Product> =
            crate::db::catalog::products(&conn)?.into_iter().map(|p| (p.id, p)).collect();
        drop(conn);
        let rows: Vec<Vec<String>> = body
            .ids
            .iter()
            .filter_map(|id| all.get(id))
            .map(|p| {
                let d = &p.data;
                vec![
                    d.sku.clone(),
                    if d.variant.is_empty() { d.name.clone() } else { format!("{} · {}", d.name, d.variant) },
                    d.location.clone(),
                    d.ean.clone(),
                    "______".to_string(),
                ]
            })
            .collect();
        let column = |key: &str, width: f32, right: bool| Column { title: dict.t(key), width, right };
        let settings = state.settings();
        let table = crate::pdf::Table {
            title: format!("{} · {} · {}", settings.club_name, dict.t("pdf.title_count_sheet"), body.title.trim()),
            subtitle: dict.tf("pdf.count_subtitle", &[("date", &fmt::date(&today().to_string())), ("n", &rows.len().to_string())]),
            columns: vec![
                column("pdf.col_sku", 55.0, false),
                column("pdf.col_product", 215.0, false),
                column("pdf.col_location", 75.0, false),
                column("pdf.col_ean", 85.0, false),
                column("pdf.col_counted", 85.0, true),
            ],
            rows,
            page_text: dict.t("pdf.page"),
        };
        Ok(pdf_response(crate::pdf::render(&table), "recuento.pdf"))
    })
    .await
}

#[derive(Deserialize)]
struct ReturnBody {
    reason: String,
    lines: Vec<ReturnLine>,
}

#[derive(Deserialize)]
struct ReturnLine {
    line_id: i64,
    qty: i64,
}

async fn return_post(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<ReturnBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let items: Vec<(i64, i64)> = body.lines.iter().map(|l| (l.line_id, l.qty)).collect();
        let saved = docs::return_sale(&tx, id, &items, &body.reason, today(), &now_string())?;
        tx.commit()?;
        log::info!("return {} of sale {id}", saved.number);
        Ok(Json(json!(saved)))
    })
    .await
}

#[derive(Deserialize)]
struct CancelBody {
    reason: String,
}

async fn cancel_post(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<CancelBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        let saved = docs::cancel(&tx, id, &body.reason, today(), &now_string())?;
        tx.commit()?;
        log::info!("document {id} cancelled by {}", saved.number);
        Ok(Json(json!(saved)))
    })
    .await
}

/// The PDF of a document, also kept in `documentos\<kind>\<year>\`.
pub fn make_pdf(state: &AppState, id: i64) -> ApiResult<(Vec<u8>, std::path::PathBuf, String)> {
    let conn = state.db.lock();
    let doc = docs::get(&conn, id)?;
    let nif: String = match doc.supplier_id {
        Some(s) => conn.query_row("SELECT nif FROM suppliers WHERE id = ?1", [s], |r| r.get(0))?,
        None => String::new(),
    };
    let numbers = (display_of(&conn, doc.cancelled_by)?, display_of(&conn, doc.cancels)?);
    let company = crate::config::company(&conn)?;
    drop(conn);
    let sheet = docpdf::document_sheet(&doc, &state.dict, &nif, numbers);
    let bytes = docpdf::render(&sheet, &company, &state.settings().club_name);
    let path = docpdf::document_path(&state.paths.docs, &doc);
    if let Err(err) = crate::media::write_atomic(&path, &bytes) {
        log::warn!("cannot keep {}: {err}", path.display());
    }
    Ok((bytes, path, doc.display))
}

async fn pdf_get(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Response> {
    blocking(move || {
        let (bytes, _, display) = make_pdf(&state, id)?;
        Ok(pdf_response(bytes, &format!("{display}.pdf")))
    })
    .await
}

/// Save the PDF in the documents folder and open it for printing.
async fn print_post(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let (_, path, _) = make_pdf(&state, id)?;
        crate::winutil::open_file(&path);
        let shown = path.strip_prefix(&state.paths.base).unwrap_or(&path).display().to_string();
        Ok(Json(json!({ "path": shown })))
    })
    .await
}

/// Listado de stock / inventario valorado: every product with stock (and
/// every active one), grouped by category, value at average cost, subtotals.
async fn stock_pdf(State(state): State<AppState>) -> ApiResult<Response> {
    blocking(move || {
        let conn = state.db.lock();
        let dict = &state.dict;
        let mut items = crate::stock::product_list(&conn, today())?;
        items.retain(|p| p.product.data.active || p.stock != 0);
        let categories = crate::db::catalog::categories(&conn)?;
        drop(conn);
        let order: HashMap<Option<String>, usize> =
            categories.iter().enumerate().map(|(i, c)| (Some(c.name.clone()), i)).collect();
        items.sort_by(|a, b| {
            let ka = order.get(&a.product.category).copied().unwrap_or(usize::MAX);
            let kb = order.get(&b.product.category).copied().unwrap_or(usize::MAX);
            ka.cmp(&kb).then_with(|| a.product.data.name.to_lowercase().cmp(&b.product.data.name.to_lowercase()))
        });
        let no_category = dict.t("product.no_category_short");
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut group: Option<Option<String>> = None;
        let (mut group_units, mut group_value) = (0i64, 0i64);
        let (mut total_units, mut total_value) = (0i64, 0i64);
        let subtotal = |name: &Option<String>, units: i64, value: i64| -> Vec<Vec<String>> {
            vec![
                vec![
                    String::new(),
                    dict.tf("pdf.subtotal", &[("c", name.as_deref().unwrap_or(&no_category))]),
                    fmt::int(units),
                    String::new(),
                    fmt::money(value),
                ],
                vec![String::new(); 5],
            ]
        };
        for p in &items {
            if group.as_ref() != Some(&p.product.category) {
                if let Some(name) = &group {
                    rows.extend(subtotal(name, group_units, group_value));
                }
                group = Some(p.product.category.clone());
                group_units = 0;
                group_value = 0;
                let title = p.product.category.clone().unwrap_or_else(|| no_category.clone()).to_uppercase();
                rows.push(vec![String::new(), title, String::new(), String::new(), String::new()]);
            }
            let d = &p.product.data;
            rows.push(vec![
                d.sku.clone(),
                if d.variant.is_empty() { d.name.clone() } else { format!("{} · {}", d.name, d.variant) },
                fmt::int(p.stock),
                fmt::money(p.product.avg_cost_cents),
                fmt::money(p.stock_value_cents),
            ]);
            group_units += p.stock.max(0);
            group_value += p.stock_value_cents;
            total_units += p.stock.max(0);
            total_value += p.stock_value_cents;
        }
        if let Some(name) = &group {
            rows.extend(subtotal(name, group_units, group_value));
        }
        let column = |key: &str, width: f32, right: bool| Column { title: dict.t(key), width, right };
        let settings = state.settings();
        let table = crate::pdf::Table {
            title: format!("{} · {}", settings.club_name, dict.t("pdf.title_stock")),
            subtitle: dict.tf(
                "pdf.stock_subtitle",
                &[("date", &fmt::date(&today().to_string())), ("units", &fmt::int(total_units)), ("value", &fmt::money(total_value))],
            ),
            columns: vec![
                column("pdf.col_sku", 55.0, false),
                column("pdf.col_product", 250.0, false),
                column("pdf.col_stock", 50.0, true),
                column("pdf.col_avg_cost", 70.0, true),
                column("pdf.col_value", 90.0, true),
            ],
            rows,
            page_text: dict.t("pdf.page"),
        };
        let bytes = crate::pdf::render(&table);
        let path = state.paths.docs.join("inventario").join(today().format("%Y").to_string()).join(format!("Inventario {}.pdf", today()));
        if let Err(err) = crate::media::write_atomic(&path, &bytes) {
            log::warn!("cannot keep {}: {err}", path.display());
        }
        Ok(pdf_response(bytes, "inventario.pdf"))
    })
    .await
}

/// Printable rows of the document list (the printer button).
pub fn list_rows(conn: &Connection, dict: &Dict, ids: &[i64]) -> rusqlite::Result<(Vec<Column>, Vec<Vec<String>>)> {
    let all: HashMap<i64, docs::ListRow> = docs::list(conn)?.into_iter().map(|d| (d.id, d)).collect();
    let rows = ids
        .iter()
        .filter_map(|id| all.get(id))
        .map(|d| {
            let party = if d.party.is_empty() && d.kind == "adjustment" { dict.t(&format!("reason.{}", d.reason)) } else { d.party.clone() };
            let state = if d.cancelled_by.is_some() {
                dict.t("doc.cancelled")
            } else if d.cancels.is_some() {
                dict.t("doc.reversal")
            } else {
                String::new()
            };
            vec![d.display.clone(), fmt::date(&d.date), dict.t(&format!("kind.{}", d.kind)), party, state, fmt::money(d.total_cents)]
        })
        .collect();
    let column = |key: &str, width: f32, right: bool| Column { title: dict.t(key), width, right };
    Ok((
        vec![
            column("pdf.col_number", 70.0, false),
            column("pdf.col_date", 60.0, false),
            column("pdf.col_kind", 90.0, false),
            column("pdf.col_party", 160.0, false),
            column("pdf.col_state", 55.0, false),
            column("pdf.col_amount", 80.0, true),
        ],
        rows,
    ))
}
