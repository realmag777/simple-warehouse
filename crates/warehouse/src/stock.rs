//! Stock as the program shows it. Until the ledger exists (stage 2) every
//! product has zero stock.

use chrono::NaiveDate;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};

use crate::db::catalog::{self, Product};

/// A product as the list shows it: the card data plus its stock.
#[derive(Debug, Serialize)]
pub struct ListItem {
    #[serde(flatten)]
    pub product: Product,
    pub stock: i64,
    pub stock_value_cents: i64,
    /// "ok", "low" (at or under the minimum), "out" (zero or less), "off" (inactive).
    pub level: &'static str,
    pub last_move: Option<String>,
    pub last_sale: Option<String>,
    pub expiring: i64,
}

pub fn level(active: bool, stock: i64, min_stock: i64) -> &'static str {
    if !active {
        "off"
    } else if stock <= 0 {
        "out"
    } else if stock <= min_stock {
        "low"
    } else {
        "ok"
    }
}

pub fn product_list(conn: &Connection, _today: NaiveDate) -> rusqlite::Result<Vec<ListItem>> {
    Ok(catalog::products(conn)?
        .into_iter()
        .map(|p| {
            let level = level(p.data.active, 0, p.data.min_stock);
            ListItem { product: p, stock: 0, stock_value_cents: 0, level, last_move: None, last_sale: None, expiring: 0 }
        })
        .collect())
}

pub fn product_card(_conn: &Connection, _id: i64, _today: NaiveDate) -> rusqlite::Result<Value> {
    Ok(json!({ "stock": 0, "moves": [] }))
}

pub fn supplier_purchases(_conn: &Connection, _id: i64, _today: NaiveDate) -> rusqlite::Result<Value> {
    Ok(json!({ "receipts": [], "months": [], "years": [] }))
}
