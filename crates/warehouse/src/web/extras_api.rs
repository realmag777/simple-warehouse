//! Stage 7 over HTTP: price labels, the member lookup through the members
//! program on this computer (read-only), lots expiring soon, and the draft
//! orders Claude may prepare (confirmed on screen).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{Path, Query, State};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{blocking, pdf_response, ApiError, ApiResult};
use crate::app::{now_string, today, AppState};
use crate::db::docs;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/print/labels.pdf", post(labels_pdf))
        .route("/api/members/search", get(member_search))
        .route("/api/lots/expiring", get(lots_expiring))
        .route("/api/mcp/draft-order", post(draft_order))
        .route("/api/documents/{id}/confirm", post(confirm_draft))
}

#[derive(Deserialize)]
struct LabelsBody {
    #[serde(default)]
    start: usize,
    items: Vec<LabelItem>,
}

#[derive(Deserialize)]
struct LabelItem {
    id: i64,
    copies: usize,
}

async fn labels_pdf(State(state): State<AppState>, Json(body): Json<LabelsBody>) -> ApiResult<Response> {
    blocking(move || {
        let conn = state.db.lock();
        let mut labels = Vec::new();
        for item in &body.items {
            let p = crate::db::catalog::product(&conn, item.id)?.data;
            for _ in 0..item.copies.min(500) {
                labels.push(crate::labels::Label {
                    name: p.name.clone(),
                    variant: p.variant.clone(),
                    price: crate::fmt::money(p.price_cents),
                    code: if p.ean.is_empty() { p.sku.clone() } else { p.ean.clone() },
                });
            }
        }
        if labels.is_empty() || labels.len() > 2000 {
            return Err(ApiError::bad_request("labels.none"));
        }
        log::info!("{} price labels printed", labels.len());
        Ok(pdf_response(crate::labels::render(&labels, body.start), "etiquetas.pdf"))
    })
    .await
}

/// The members of the members program, read at most once a minute.
static MEMBERS: Mutex<Option<(Instant, String, Vec<Value>)>> = Mutex::new(None);

fn members_of(url: &str) -> Result<Vec<Value>, String> {
    if let Ok(cache) = MEMBERS.lock() {
        if let Some((at, from, list)) = cache.as_ref() {
            if from == url && at.elapsed() < Duration::from_secs(60) {
                return Ok(list.clone());
            }
        }
    }
    // Only a members program on this computer: http://127.0.0.1:<port>.
    let port: u16 = url
        .trim()
        .strip_prefix("http://127.0.0.1:")
        .or_else(|| url.trim().strip_prefix("http://localhost:"))
        .and_then(|p| p.trim_end_matches('/').parse().ok())
        .ok_or("sparta_url must be http://127.0.0.1:<port>")?;
    let api = crate::mcp::LocalApi { port, actor: None };
    let (status, body) = crate::mcp::Backend::request(&api, "GET", "/api/overview", None)?;
    if status != 200 {
        return Err(format!("members program answered {status}"));
    }
    let value: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let list = value["members"].as_array().cloned().unwrap_or_default();
    if let Ok(mut cache) = MEMBERS.lock() {
        *cache = Some((Instant::now(), url.to_string(), list.clone()));
    }
    Ok(list)
}

/// Find members by number or by name. Only the number and the name leave
/// the members program; nothing is written there.
pub fn find_members(list: &[Value], query: &str) -> Vec<Value> {
    let q = crate::import::normalize(query);
    let digits: String = query.chars().filter(|c| c.is_ascii_digit()).collect();
    let tokens: Vec<&str> = q.split(' ').filter(|t| !t.is_empty()).collect();
    let mut found: Vec<(u8, Value)> = Vec::new();
    for m in list {
        let number = m["n_socio"].as_i64().or_else(|| m["id"].as_i64()).unwrap_or(0);
        let name = format!("{} {}", m["nombre"].as_str().unwrap_or(""), m["apellidos"].as_str().unwrap_or("")).trim().to_string();
        let rank = if !digits.is_empty() && digits.len() == query.trim().len() {
            if number.to_string() == digits {
                0
            } else if number.to_string().starts_with(&digits) {
                1
            } else {
                continue;
            }
        } else {
            let folded = crate::import::normalize(&name);
            if tokens.is_empty() || !tokens.iter().all(|t| folded.contains(t)) {
                continue;
            }
            2
        };
        found.push((rank, json!({ "number": number, "name": name, "active": m["activo"].as_bool().unwrap_or(true) })));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1["name"].as_str().cmp(&b.1["name"].as_str())));
    found.into_iter().take(12).map(|(_, v)| v).collect()
}

async fn member_search(State(state): State<AppState>, Query(query): Query<HashMap<String, String>>) -> ApiResult<Json<Value>> {
    let url = state.settings().sparta_url;
    let q = query.get("q").cloned().unwrap_or_default();
    if url.trim().is_empty() {
        return Ok(Json(json!({ "available": false, "members": [] })));
    }
    let result = tokio::task::spawn_blocking(move || members_of(&url)).await.map_err(|e| ApiError::internal(e.to_string()))?;
    match result {
        Ok(list) => Ok(Json(json!({ "available": true, "members": find_members(&list, &q) }))),
        Err(err) => {
            log::info!("member lookup not available: {err}");
            Ok(Json(json!({ "available": false, "members": [] })))
        }
    }
}

async fn lots_expiring(State(state): State<AppState>, Query(query): Query<HashMap<String, String>>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let days: i64 = query.get("days").and_then(|d| d.parse().ok()).unwrap_or(30).clamp(1, 730);
        let until = (today() + chrono::Duration::days(days)).to_string();
        let conn = state.db.lock();
        let mut stmt = conn.prepare(
            "SELECT l.id, l.product_id, p.name, p.variant, l.lot, l.expiry, l.qty_left FROM v_lots l JOIN products p ON p.id = l.product_id
             WHERE l.qty_left > 0 AND l.expiry IS NOT NULL AND l.expiry <= ?1 ORDER BY l.expiry, p.name",
        )?;
        let lots: Vec<Value> = stmt
            .query_map([until], |r| {
                Ok(json!({
                    "lot_id": r.get::<_, i64>(0)?, "product_id": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?,
                    "variant": r.get::<_, String>(3)?, "lot": r.get::<_, String>(4)?, "expiry": r.get::<_, String>(5)?, "units": r.get::<_, i64>(6)?,
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Json(json!({ "days": days, "lots": lots })))
    })
    .await
}

#[derive(Deserialize)]
struct DraftBody {
    supplier_id: i64,
    #[serde(default)]
    lines: Vec<DraftLine>,
    #[serde(default)]
    notes: String,
}

#[derive(Deserialize)]
struct DraftLine {
    product_id: i64,
    qty: i64,
}

/// A draft order prepared by Claude: without lines, the program's own
/// proposal for that supplier. It moves nothing until confirmed on screen.
async fn draft_order(State(state): State<AppState>, Json(body): Json<DraftBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let mut lines: Vec<docs::LineInput> =
            body.lines.iter().map(|l| docs::LineInput { product_id: l.product_id, qty: l.qty, ..Default::default() }).collect();
        if lines.is_empty() {
            let proposal = crate::stock::order_proposal(&conn)?;
            if let Some(group) = proposal.into_iter().find(|g| g.supplier_id == Some(body.supplier_id)) {
                lines = group.lines.iter().map(|l| docs::LineInput { product_id: l.product_id, qty: l.qty, ..Default::default() }).collect();
            }
        }
        let input = docs::DocInput {
            kind: "order".into(),
            date: today().to_string(),
            supplier_id: Some(body.supplier_id),
            notes: format!("{} {}", state.dict.t("order.by_claude"), body.notes.trim()).trim().to_string(),
            draft: true,
            lines,
            ..Default::default()
        };
        if input.lines.is_empty() {
            return Err(ApiError::bad_request(state.dict.t("order.nothing_for_supplier")));
        }
        let tx = conn.transaction()?;
        // Claude reads the error itself: the text, not the dictionary key.
        let saved = docs::create(&tx, &input, today(), &now_string())
            .map_err(|e| ApiError { status: e.status, message: state.dict.t(&e.message) })?;
        tx.commit()?;
        log::info!("draft order {} prepared through MCP", saved.number);
        Ok(Json(json!({ "id": saved.id, "number": saved.number, "lines": input.lines.len() })))
    })
    .await
}

async fn confirm_draft(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let mut conn = state.db.lock();
        let tx = conn.transaction()?;
        docs::confirm_draft(&tx, id, &now_string())?;
        tx.commit()?;
        Ok(Json(json!({ "id": id })))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_are_found_by_number_or_name() {
        let list = vec![
            json!({ "id": 1604, "n_socio": 104, "nombre": "Lucía", "apellidos": "Martí Sanz", "activo": true }),
            json!({ "id": 1610, "n_socio": 110, "nombre": "Pablo", "apellidos": "Ferrer Coll", "activo": true }),
            json!({ "id": 1641, "n_socio": 1041, "nombre": "Ana", "apellidos": "Soler", "activo": false }),
        ];
        let by_number = find_members(&list, "104");
        assert_eq!(by_number[0]["number"], 104, "the exact number first");
        assert_eq!(by_number.len(), 2, "104 and 1041");
        let by_name = find_members(&list, "lucia marti");
        assert_eq!((by_name.len(), by_name[0]["name"].as_str()), (1, Some("Lucía Martí Sanz")));
        assert!(find_members(&list, "zzz").is_empty());
        // Only number, name and active leave the members program.
        let keys: Vec<&String> = by_name[0].as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 3);
    }
}
