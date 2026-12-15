//! People of the gym and what each one takes ("Personal").

use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{blocking, ApiError, ApiResult};
use crate::app::{now_string, today, AppState};
use crate::db::people;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/people", get(list_get).post(create_post))
        .route("/api/people/{id}", axum::routing::put(update_put))
        .route("/api/people/{id}/taken", get(taken_get))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct MonthQuery {
    /// `YYYY-MM`; this month when missing.
    month: String,
}

/// First and last day of a month as ISO dates (the last as day 31: dates
/// compare as text, so it covers every month).
fn month_range(month: &str) -> Result<(String, String, String), ApiError> {
    let month = if month.is_empty() { today().format("%Y-%m").to_string() } else { month.to_string() };
    let ok = month.len() == 7
        && month.as_bytes()[4] == b'-'
        && month[..4].parse::<u32>().is_ok()
        && matches!(month[5..].parse::<u32>(), Ok(1..=12));
    if !ok {
        return Err(ApiError::bad_request("error.date_invalid"));
    }
    Ok((format!("{month}-01"), format!("{month}-31"), month))
}

async fn list_get(State(state): State<AppState>, Query(q): Query<MonthQuery>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let (from, to, month) = month_range(&q.month)?;
        Ok(Json(json!({ "month": month, "people": people::list(&state.db.lock(), &from, &to)? })))
    })
    .await
}

async fn taken_get(State(state): State<AppState>, Path(id): Path<i64>, Query(q): Query<MonthQuery>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let (from, to, month) = month_range(&q.month)?;
        Ok(Json(json!({ "month": month, "taken": people::taken(&state.db.lock(), id, &from, &to)? })))
    })
    .await
}

#[derive(Deserialize)]
struct PersonBody {
    name: String,
    #[serde(default = "yes")]
    active: bool,
}

fn yes() -> bool {
    true
}

async fn create_post(State(state): State<AppState>, Json(body): Json<PersonBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        let id = people::create(&state.db.lock(), &body.name, &now_string())?;
        log::info!("person {id} added");
        Ok(Json(json!({ "id": id })))
    })
    .await
}

async fn update_put(State(state): State<AppState>, Path(id): Path<i64>, Json(body): Json<PersonBody>) -> ApiResult<Json<Value>> {
    blocking(move || {
        people::update(&state.db.lock(), id, &body.name, body.active, &now_string())?;
        Ok(Json(json!({ "id": id })))
    })
    .await
}
