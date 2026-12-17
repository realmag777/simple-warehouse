//! The shop catalogue: products with a photo, a price and a supplier, and
//! the two things done with them at the counter, sell and own use (taken by
//! the family or staff, out of stock without a sale). Every change of stock
//! is a movement; the stock of a product is the sum of its movements.

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::web::ApiError;

pub type Result<T> = std::result::Result<T, ApiError>;

fn bad(key: &str) -> ApiError {
    ApiError::bad_request(key)
}

const MAX_PRICE_CENTS: i64 = 1_000_000;
const MAX_UNITS: i64 = 999;
const MAX_STOCK: i64 = 100_000;

#[derive(Debug, Clone, Serialize)]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub price_cents: i64,
    pub supplier_id: Option<i64>,
    pub supplier: String,
    pub stock: i64,
    pub photo_version: i64,
    pub active: bool,
}

const PRODUCT_SELECT: &str = "SELECT p.id, p.name, p.price_cents, p.supplier_id, coalesce(s.name, ''),
        coalesce((SELECT sum(m.qty) FROM movements m WHERE m.product_id = p.id), 0), p.photo_version, p.active
     FROM products p LEFT JOIN suppliers s ON s.id = p.supplier_id";

fn product_row(r: &Row) -> rusqlite::Result<Product> {
    Ok(Product {
        id: r.get(0)?,
        name: r.get(1)?,
        price_cents: r.get(2)?,
        supplier_id: r.get(3)?,
        supplier: r.get(4)?,
        stock: r.get(5)?,
        photo_version: r.get(6)?,
        active: r.get(7)?,
    })
}

/// The catalogue: products in sale, by name.
pub fn products(conn: &Connection) -> rusqlite::Result<Vec<Product>> {
    let mut stmt = conn.prepare(&format!("{PRODUCT_SELECT} WHERE p.active = 1 ORDER BY p.name COLLATE NOCASE, p.id"))?;
    let rows = stmt.query_map([], product_row)?;
    rows.collect()
}

pub fn product(conn: &Connection, id: i64) -> Result<Product> {
    conn.query_row(&format!("{PRODUCT_SELECT} WHERE p.id = ?1"), [id], product_row)
        .optional()?
        .ok_or_else(|| ApiError::not_found("error.not_found"))
}

/// Supplier names for the product form, by name.
pub fn suppliers(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM suppliers ORDER BY name COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    rows.collect()
}

/// The supplier with this name, created when it is new; none for an empty name.
fn supplier_id(conn: &Connection, name: &str, now: &str) -> rusqlite::Result<Option<i64>> {
    let name: String = name.trim().chars().take(80).collect();
    if name.is_empty() {
        return Ok(None);
    }
    let found: Option<i64> = conn
        .query_row("SELECT id FROM suppliers WHERE name = ?1 COLLATE NOCASE", [&name], |r| r.get(0))
        .optional()?;
    if found.is_some() {
        return Ok(found);
    }
    conn.execute("INSERT INTO suppliers(name, created_at) VALUES (?1, ?2)", params![name, now])?;
    Ok(Some(conn.last_insert_rowid()))
}

/// What the product form sends.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ProductInput {
    pub name: String,
    pub price_cents: i64,
    /// Supplier by name: typed or picked from the list; empty = none.
    pub supplier: String,
    /// Units in the shop now; when it differs from the stock, the difference
    /// is recorded as a count movement.
    pub stock: Option<i64>,
}

fn check(input: &ProductInput) -> Result<String> {
    let name: String = input.name.trim().chars().take(80).collect();
    if name.is_empty() {
        return Err(bad("error.name_empty"));
    }
    if input.price_cents < 0 || input.price_cents > MAX_PRICE_CENTS {
        return Err(bad("error.price_invalid"));
    }
    if let Some(stock) = input.stock {
        if !(-MAX_STOCK..=MAX_STOCK).contains(&stock) {
            return Err(bad("error.qty_invalid"));
        }
    }
    Ok(name)
}

fn record(conn: &Connection, kind: &str, product_id: i64, qty: i64, price: i64, today: NaiveDate, now: &str) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO movements(at, date, kind, product_id, qty, price_cents) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![now, today.to_string(), kind, product_id, qty, price],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Bring the stock to the typed number with a count movement.
fn set_stock(conn: &Connection, id: i64, wanted: Option<i64>, price: i64, today: NaiveDate, now: &str) -> rusqlite::Result<()> {
    let Some(wanted) = wanted else { return Ok(()) };
    let have: i64 = conn.query_row("SELECT coalesce(sum(qty), 0) FROM movements WHERE product_id = ?1", [id], |r| r.get(0))?;
    if wanted != have {
        record(conn, "count", id, wanted - have, price, today, now)?;
    }
    Ok(())
}

pub fn create(conn: &Connection, input: &ProductInput, today: NaiveDate, now: &str) -> Result<i64> {
    let name = check(input)?;
    let supplier = supplier_id(conn, &input.supplier, now)?;
    conn.execute(
        "INSERT INTO products(name, price_cents, supplier_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![name, input.price_cents, supplier, now],
    )?;
    let id = conn.last_insert_rowid();
    set_stock(conn, id, input.stock, input.price_cents, today, now)?;
    Ok(id)
}

pub fn update(conn: &Connection, id: i64, input: &ProductInput, today: NaiveDate, now: &str) -> Result<()> {
    let name = check(input)?;
    product(conn, id)?;
    let supplier = supplier_id(conn, &input.supplier, now)?;
    conn.execute(
        "UPDATE products SET name = ?1, price_cents = ?2, supplier_id = ?3, updated_at = ?4 WHERE id = ?5",
        params![name, input.price_cents, supplier, now, id],
    )?;
    set_stock(conn, id, input.stock, input.price_cents, today, now)?;
    Ok(())
}

/// Take a product out of the catalogue; its movements stay.
pub fn remove(conn: &Connection, id: i64, now: &str) -> Result<()> {
    product(conn, id)?;
    conn.execute("UPDATE products SET active = 0, updated_at = ?1 WHERE id = ?2", params![now, id])?;
    Ok(())
}

pub fn photo_changed(conn: &Connection, id: i64, has_photo: bool, now: &str) -> Result<i64> {
    product(conn, id)?;
    conn.execute(
        "UPDATE products SET photo_version = CASE WHEN ?1 THEN photo_version + 1 ELSE 0 END, updated_at = ?2 WHERE id = ?3",
        params![has_photo, now, id],
    )?;
    Ok(conn.query_row("SELECT photo_version FROM products WHERE id = ?1", [id], |r| r.get(0))?)
}

/// What a sale or an own use did.
#[derive(Debug, Serialize)]
pub struct Moved {
    pub id: i64,
    pub product_id: i64,
    pub kind: String,
    pub units: i64,
    pub price_cents: i64,
    pub stock: i64,
}

/// Sell units of a product, or take them for own use (no sale). The stock may
/// go below zero: the shelf is right, the number is corrected on the product.
pub fn take(conn: &Connection, product_id: i64, kind: &str, units: i64, today: NaiveDate, now: &str) -> Result<Moved> {
    if !matches!(kind, "sale" | "own_use") {
        return Err(bad("error.kind_unknown"));
    }
    if !(1..=MAX_UNITS).contains(&units) {
        return Err(bad("error.qty_invalid"));
    }
    let p = product(conn, product_id)?;
    if !p.active {
        return Err(ApiError::conflict("error.product_removed"));
    }
    // Own use keeps the sale price of the moment too: what was taken, at shop value.
    let id = record(conn, kind, product_id, -units, p.price_cents, today, now)?;
    Ok(Moved { id, product_id, kind: kind.to_string(), units, price_cents: p.price_cents, stock: p.stock - units })
}

/// Undo a sale or an own use of today: a movement with the opposite quantity.
pub fn undo(conn: &Connection, movement_id: i64, today: NaiveDate, now: &str) -> Result<Moved> {
    let found: Option<(String, i64, i64, i64, String, Option<i64>, Option<i64>)> = conn
        .query_row(
            "SELECT kind, product_id, qty, price_cents, date, reverses, reversed_by FROM movements WHERE id = ?1",
            [movement_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
        )
        .optional()?;
    let Some((kind, product_id, qty, price, date, reverses, reversed_by)) = found else {
        return Err(ApiError::not_found("error.not_found"));
    };
    if !matches!(kind.as_str(), "sale" | "own_use") || reverses.is_some() || reversed_by.is_some() || date != today.to_string() {
        return Err(ApiError::conflict("error.cannot_undo"));
    }
    conn.execute(
        "INSERT INTO movements(at, date, kind, product_id, qty, price_cents, reverses) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![now, today.to_string(), kind, product_id, -qty, price, movement_id],
    )?;
    let id = conn.last_insert_rowid();
    conn.execute("UPDATE movements SET reversed_by = ?1 WHERE id = ?2", params![id, movement_id])?;
    let stock = product(conn, product_id)?.stock;
    Ok(Moved { id, product_id, kind, units: qty.abs(), price_cents: price, stock })
}

/// Sales of a day in cents and units (undone sales and their undoing cancel out).
pub fn sales_of_day(conn: &Connection, day: NaiveDate) -> rusqlite::Result<(i64, i64)> {
    conn.query_row(
        "SELECT coalesce(sum(-qty * price_cents), 0), coalesce(sum(-qty), 0) FROM movements WHERE kind = 'sale' AND date = ?1",
        [day.to_string()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    const NOW: &str = "2026-12-17T10:00:00";

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
    }

    fn input(name: &str, price: i64, supplier: &str, stock: Option<i64>) -> ProductInput {
        ProductInput { name: name.into(), price_cents: price, supplier: supplier.into(), stock }
    }

    #[test]
    fn a_product_with_its_supplier_and_stock() {
        let db = Db::memory();
        let conn = db.lock();
        let water = create(&conn, &input("Agua 500 ml", 150, "Bebidas Levante", Some(24)), day(), NOW).unwrap();
        let bar = create(&conn, &input("Barrita", 250, " bebidas levante ", None), day(), NOW).unwrap();
        assert_eq!(suppliers(&conn).unwrap(), vec!["Bebidas Levante".to_string()], "one supplier, matched without case");
        let p = product(&conn, water).unwrap();
        assert_eq!((p.stock, p.supplier.as_str(), p.price_cents), (24, "Bebidas Levante", 150));
        assert_eq!(product(&conn, bar).unwrap().stock, 0);
        // Typing a new stock records the difference only.
        update(&conn, water, &input("Agua 500 ml", 160, "", Some(30)), day(), NOW).unwrap();
        let p = product(&conn, water).unwrap();
        assert_eq!((p.stock, p.supplier_id, p.price_cents), (30, None, 160));
        let counts: i64 = conn.query_row("SELECT count(*) FROM movements WHERE kind = 'count'", [], |r| r.get(0)).unwrap();
        assert_eq!(counts, 2);
        // Bad input.
        assert_eq!(create(&conn, &input("  ", 100, "", None), day(), NOW).unwrap_err().message, "error.name_empty");
        assert_eq!(create(&conn, &input("X", -1, "", None), day(), NOW).unwrap_err().message, "error.price_invalid");
    }

    #[test]
    fn selling_and_own_use_take_stock_out_and_only_sales_count_as_sales() {
        let db = Db::memory();
        let conn = db.lock();
        let water = create(&conn, &input("Agua", 150, "", Some(10)), day(), NOW).unwrap();
        let sold = take(&conn, water, "sale", 2, day(), NOW).unwrap();
        assert_eq!((sold.stock, sold.units), (8, 2));
        let taken = take(&conn, water, "own_use", 3, day(), NOW).unwrap();
        assert_eq!(taken.stock, 5);
        assert_eq!(sales_of_day(&conn, day()).unwrap(), (300, 2));
        // Undo the own use: stock back, sales the same; twice is refused.
        let back = undo(&conn, taken.id, day(), NOW).unwrap();
        assert_eq!(back.stock, 8);
        assert_eq!(undo(&conn, taken.id, day(), NOW).unwrap_err().message, "error.cannot_undo");
        assert_eq!(undo(&conn, back.id, day(), NOW).unwrap_err().message, "error.cannot_undo");
        // Undo the sale: the day's sales go back to zero.
        undo(&conn, sold.id, day(), NOW).unwrap();
        assert_eq!(sales_of_day(&conn, day()).unwrap(), (0, 0));
        // Yesterday's movements are not undone here.
        let old = take(&conn, water, "sale", 1, day().pred_opt().unwrap(), NOW).unwrap();
        assert_eq!(undo(&conn, old.id, day(), NOW).unwrap_err().message, "error.cannot_undo");
        // Limits and removed products.
        assert_eq!(take(&conn, water, "sale", 0, day(), NOW).unwrap_err().message, "error.qty_invalid");
        assert_eq!(take(&conn, water, "gift", 1, day(), NOW).unwrap_err().message, "error.kind_unknown");
        remove(&conn, water, NOW).unwrap();
        assert!(products(&conn).unwrap().is_empty());
        assert_eq!(take(&conn, water, "sale", 1, day(), NOW).unwrap_err().message, "error.product_removed");
    }

    #[test]
    fn stock_may_go_below_zero() {
        let db = Db::memory();
        let conn = db.lock();
        let bar = create(&conn, &input("Barrita", 250, "", Some(1)), day(), NOW).unwrap();
        assert_eq!(take(&conn, bar, "sale", 3, day(), NOW).unwrap().stock, -2);
    }
}
