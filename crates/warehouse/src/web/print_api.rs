//! Printing the list on screen: the printer button next to the search box
//! saves the rows as they are shown (filter, search, order) as an A4 PDF.

use std::collections::HashMap;

use axum::extract::State;
use axum::response::Response;
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;

use super::{blocking, pdf_response, ApiResult};
use crate::app::{today, AppState};
use crate::fmt;
use crate::pdf::{Column, Table, CONTENT_W};

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/print/list.pdf", post(list_pdf))
}

#[derive(Deserialize)]
struct ListBody {
    view: String,
    title: String,
    ids: Vec<i64>,
}

async fn list_pdf(State(state): State<AppState>, Json(body): Json<ListBody>) -> ApiResult<Response> {
    blocking(move || {
        let conn = state.db.lock();
        let dict = &state.dict;
        let column = |key: &str, width: f32, right: bool| Column { title: dict.t(key), width, right };
        let (columns, rows): (Vec<Column>, Vec<Vec<String>>) = match body.view.as_str() {
            "suppliers" => {
                let all: HashMap<i64, _> = crate::db::catalog::suppliers(&conn)?.into_iter().map(|s| (s.id, s)).collect();
                let rows = body
                    .ids
                    .iter()
                    .filter_map(|id| all.get(id))
                    .map(|s| vec![s.data.name.clone(), s.data.nif.clone(), s.data.phone.clone(), s.data.email.clone(), s.products.to_string()])
                    .collect();
                (
                    vec![
                        column("pdf.col_supplier", 190.0, false),
                        column("pdf.col_nif", 70.0, false),
                        column("pdf.col_phone", 80.0, false),
                        column("pdf.col_email", 130.0, false),
                        column("pdf.col_products", 45.0, true),
                    ],
                    rows,
                )
            }
            "documents" => crate::web::docs_api::list_rows(&conn, dict, &body.ids)?,
            _ => {
                let all: HashMap<i64, _> =
                    crate::stock::product_list(&conn, today())?.into_iter().map(|p| (p.product.id, p)).collect();
                let rows = body
                    .ids
                    .iter()
                    .filter_map(|id| all.get(id))
                    .map(|p| {
                        let d = &p.product.data;
                        vec![
                            d.sku.clone(),
                            if d.variant.is_empty() { d.name.clone() } else { format!("{} · {}", d.name, d.variant) },
                            p.product.category.clone().unwrap_or_default(),
                            d.location.clone(),
                            fmt::int(p.stock),
                            fmt::int(d.min_stock),
                            fmt::money(d.price_cents),
                        ]
                    })
                    .collect();
                (
                    vec![
                        column("pdf.col_sku", 52.0, false),
                        column("pdf.col_product", 200.0, false),
                        column("pdf.col_category", 80.0, false),
                        column("pdf.col_location", 64.0, false),
                        column("pdf.col_stock", 40.0, true),
                        column("pdf.col_min", 34.0, true),
                        column("pdf.col_price", 45.0, true),
                    ],
                    rows,
                )
            }
        };
        debug_assert!((columns.iter().map(|c| c.width).sum::<f32>() - CONTENT_W).abs() < 0.5, "{}", body.view);
        let settings = state.settings();
        let title: String = body.title.trim().chars().take(90).collect();
        let table = Table {
            title: format!("{} · {title}", settings.club_name),
            subtitle: dict.tf("pdf.list_subtitle", &[("date", &fmt::date(&today().to_string())), ("n", &rows.len().to_string())]),
            columns,
            rows,
            page_text: dict.t("pdf.page"),
        };
        Ok(pdf_response(crate::pdf::render(&table), "lista.pdf"))
    })
    .await
}
