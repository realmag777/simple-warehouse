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

/// Sell units of a product, or take them for own use (no sale), optionally
/// saying for whom (the customer, or who took it). `seller` is who signed it
/// with a password (checked by the caller, `sellers::signer`). A sale needs
/// the units in stock: a sold-out product cannot be sold. Own use may still
/// take the stock below zero: the shelf is right, the number is corrected on
/// the product.
#[allow(clippy::too_many_arguments)]
pub fn take(conn: &Connection, product_id: i64, kind: &str, units: i64, person: &str, seller: &str, today: NaiveDate, now: &str) -> Result<Moved> {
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
    if kind == "sale" && units > p.stock {
        return Err(ApiError::conflict("error.out_of_stock"));
    }
    let person = known_spelling(conn, person)?;
    // Own use keeps the sale price of the moment too: what was taken, at shop value.
    let id = record(conn, kind, product_id, -units, p.price_cents, today, now)?;
    conn.execute("UPDATE movements SET person = ?1, seller = ?2 WHERE id = ?3", params![person, seller, id])?;
    Ok(Moved { id, product_id, kind: kind.to_string(), units, price_cents: p.price_cents, stock: p.stock - units })
}

/// A name as it was first written: "álex" typed later becomes "Álex", so one
/// person is one name in the statistics (SQLite's NOCASE knows only ASCII).
fn known_spelling(conn: &Connection, typed: &str) -> rusqlite::Result<String> {
    let name: String = typed.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
    if name.is_empty() {
        return Ok(name);
    }
    let lower = name.to_lowercase();
    let mut stmt = conn.prepare("SELECT person FROM movements WHERE person <> '' GROUP BY person ORDER BY min(id)")?;
    let known: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(known.into_iter().find(|k| k.to_lowercase() == lower).unwrap_or(name))
}

/// Names already used at the counter, the most recent first.
pub fn names(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT person FROM movements WHERE person <> '' AND reverses IS NULL GROUP BY person COLLATE NOCASE ORDER BY max(id) DESC LIMIT 30",
    )?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    rows.collect()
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
    // A sale with units already given back is not undone: return the rest.
    if returned_units(conn, movement_id)? != 0 {
        return Err(ApiError::conflict("error.cannot_undo"));
    }
    conn.execute(
        "INSERT INTO movements(at, date, kind, product_id, qty, price_cents, reverses, person, seller)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, person, seller FROM movements WHERE id = ?7",
        params![now, today.to_string(), kind, product_id, -qty, price, movement_id],
    )?;
    let id = conn.last_insert_rowid();
    conn.execute("UPDATE movements SET reversed_by = ?1 WHERE id = ?2", params![id, movement_id])?;
    let stock = product(conn, product_id)?.stock;
    Ok(Moved { id, product_id, kind, units: qty.abs(), price_cents: price, stock })
}

/// Units of a sale already given back (returns that were not undone).
fn returned_units(conn: &Connection, sale_id: i64) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT coalesce(sum(r.qty), 0) FROM movements r JOIN movements s ON s.id = r.reverses
         WHERE r.reverses = ?1 AND r.id IS NOT s.reversed_by",
        [sale_id],
        |r| r.get(0),
    )
}

/// A return (devolución): units of an earlier sale, of any day, come back
/// into stock. It is a movement of kind `sale` with the opposite quantity
/// that points to the sale (`reverses`) but, unlike an undo, does not mark
/// the sale as undone: the sale stays on its day and the return counts on
/// the day it is made, at the price of the sale, so the money given back
/// leaves that day's sales. A sale may be returned in parts, never more
/// than was sold. `seller` is who signed the return.
pub fn give_back(conn: &Connection, sale_id: i64, units: i64, seller: &str, today: NaiveDate, now: &str) -> Result<Moved> {
    let found: Option<(String, i64, i64, i64, Option<i64>, Option<i64>)> = conn
        .query_row(
            "SELECT kind, product_id, qty, price_cents, reverses, reversed_by FROM movements WHERE id = ?1",
            [sale_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?;
    let Some((kind, product_id, qty, price, reverses, reversed_by)) = found else {
        return Err(ApiError::not_found("error.not_found"));
    };
    if kind != "sale" || qty >= 0 || reverses.is_some() || reversed_by.is_some() {
        return Err(ApiError::conflict("error.cannot_return"));
    }
    let left = -qty - returned_units(conn, sale_id)?;
    if units < 1 || units > left {
        return Err(ApiError::conflict("error.return_too_many"));
    }
    conn.execute(
        "INSERT INTO movements(at, date, kind, product_id, qty, price_cents, reverses, person, seller)
         SELECT ?1, ?2, 'sale', ?3, ?4, ?5, ?6, person, ?7 FROM movements WHERE id = ?6",
        params![now, today.to_string(), product_id, units, price, sale_id, seller],
    )?;
    let id = conn.last_insert_rowid();
    let stock = product(conn, product_id)?.stock;
    Ok(Moved { id, product_id, kind: "return".to_string(), units, price_cents: price, stock })
}

/// Sales of a day in cents and units (undone sales and their undoing cancel out).
pub fn sales_of_day(conn: &Connection, day: NaiveDate) -> rusqlite::Result<(i64, i64)> {
    conn.query_row(
        // What was sold that day and stayed sold: an undo or a return counts
        // against its sale, on the sale's day, whenever it was made.
        "SELECT coalesce(sum(-m.qty * m.price_cents), 0), coalesce(sum(-m.qty), 0) FROM movements m
         WHERE m.kind = 'sale'
           AND coalesce((SELECT o.date FROM movements o WHERE o.id = m.reverses), m.date) = ?1",
        [day.to_string()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
}

// ------------------------------------------------------------- statistics

/// What the statistics screen asks for.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct HistoryQuery {
    /// First and last day, `YYYY-MM-DD`, both included.
    pub from: String,
    pub to: String,
    /// `sale`, `own_use` or empty for both.
    pub kind: String,
    /// Who signed it (a seller or the administrator), `-` for movements
    /// from before the sellers, or empty for everybody.
    pub seller: String,
}

/// One sale or own use, as the list shows it.
#[derive(Debug, Serialize)]
pub struct Entry {
    pub id: i64,
    pub date: String,
    pub time: String,
    pub kind: String,
    pub product_id: i64,
    pub product: String,
    pub photo_version: i64,
    pub units: i64,
    pub price_cents: i64,
    pub amount_cents: i64,
    pub person: String,
    /// Who signed it (seller or administrator); empty before version 3.
    pub seller: String,
    /// Undone from the confirmation; listed, but left out of every total.
    pub undone: bool,
    /// A return: the sale it gives back (its units and amount are negative).
    pub return_of: Option<i64>,
    /// For a sale: units already given back.
    pub returned: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct Totals {
    pub sales_cents: i64,
    pub sales_units: i64,
    pub own_units: i64,
    /// Own use at the sale price of the moment.
    pub own_value_cents: i64,
    /// Returns (devoluciones) made in the period: units back in stock and
    /// money given back, both positive; for information. The sales above
    /// already leave out what was returned of them.
    pub returns_units: i64,
    pub returns_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct SellerTotals {
    pub seller: String,
    #[serde(flatten)]
    pub totals: Totals,
}

#[derive(Debug, Serialize)]
pub struct ProductTotals {
    pub product_id: i64,
    pub product: String,
    pub photo_version: i64,
    #[serde(flatten)]
    pub totals: Totals,
}

#[derive(Debug, Serialize)]
pub struct History {
    pub entries: Vec<Entry>,
    /// More entries than listed (the list stops at `LIST_LIMIT`).
    pub more: bool,
    pub totals: Totals,
    pub by_seller: Vec<SellerTotals>,
    pub by_product: Vec<ProductTotals>,
    /// Everybody who ever signed a sale or an own use, for the filter.
    pub sellers: Vec<String>,
}

const LIST_LIMIT: usize = 500;

fn add(t: &mut Totals, e: &Entry) {
    if e.return_of.is_some() {
        t.returns_units -= e.units;
        t.returns_cents -= e.amount_cents;
    } else if e.kind == "sale" {
        // A sale counts with what stayed sold: returned units are no sale.
        t.sales_units += e.units - e.returned;
        t.sales_cents += (e.units - e.returned) * e.price_cents;
    } else {
        t.own_units += e.units;
        t.own_value_cents += e.amount_cents;
    }
}

/// What was sold or taken, when and by whom: sales and own use of a period,
/// newest first, with totals overall, per seller and per product.
pub fn history(conn: &Connection, q: &HistoryQuery) -> Result<History> {
    let day = |text: &str| NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| bad("error.date_invalid"));
    let (from, to) = (day(&q.from)?, day(&q.to)?);
    if !matches!(q.kind.as_str(), "" | "sale" | "own_use") {
        return Err(bad("error.kind_unknown"));
    }
    let mut stmt = conn.prepare(
        "SELECT m.id, m.date, m.at, m.kind, m.product_id, p.name, p.photo_version, -m.qty, m.price_cents, m.person,
                m.reversed_by IS NOT NULL, m.seller, m.reverses,
                (SELECT coalesce(sum(r.qty), 0) FROM movements r WHERE r.reverses = m.id AND r.id IS NOT m.reversed_by)
         FROM movements m JOIN products p ON p.id = m.product_id
         WHERE m.kind IN ('sale', 'own_use') AND m.date BETWEEN ?1 AND ?2
           -- an undo is not listed (its sale is shown undone); a return is
           AND (m.reverses IS NULL OR m.id IS NOT (SELECT o.reversed_by FROM movements o WHERE o.id = m.reverses))
           AND (?3 = '' OR m.kind = ?3)
           AND (?4 = '' OR (?4 = '-' AND m.seller = '') OR m.seller = ?4)
         ORDER BY m.at DESC, m.id DESC",
    )?;
    let all: Vec<Entry> = stmt
        .query_map(params![from.to_string(), to.to_string(), q.kind, q.seller.trim()], |r| {
            let at: String = r.get(2)?;
            let units: i64 = r.get(7)?;
            let price: i64 = r.get(8)?;
            Ok(Entry {
                id: r.get(0)?,
                date: r.get(1)?,
                time: at.get(11..16).unwrap_or("").to_string(),
                kind: r.get(3)?,
                product_id: r.get(4)?,
                product: r.get(5)?,
                photo_version: r.get(6)?,
                units,
                price_cents: price,
                amount_cents: units * price,
                person: r.get(9)?,
                seller: r.get(11)?,
                undone: r.get(10)?,
                return_of: r.get(12)?,
                returned: r.get(13)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    let mut totals = Totals::default();
    let mut people: Vec<SellerTotals> = Vec::new();
    let mut products: Vec<ProductTotals> = Vec::new();
    for e in all.iter().filter(|e| !e.undone) {
        add(&mut totals, e);
        let at = match people.iter().position(|p| p.seller == e.seller) {
            Some(i) => i,
            None => {
                people.push(SellerTotals { seller: e.seller.clone(), totals: Totals::default() });
                people.len() - 1
            }
        };
        add(&mut people[at].totals, e);
        let at = match products.iter().position(|p| p.product_id == e.product_id) {
            Some(i) => i,
            None => {
                products.push(ProductTotals { product_id: e.product_id, product: e.product.clone(), photo_version: e.photo_version, totals: Totals::default() });
                products.len() - 1
            }
        };
        add(&mut products[at].totals, e);
    }
    let weight = |t: &Totals| t.sales_cents + t.own_value_cents;
    // Sellers by amount, movements from before the sellers last.
    people.sort_by(|a, b| a.seller.is_empty().cmp(&b.seller.is_empty()).then(weight(&b.totals).cmp(&weight(&a.totals))));
    products.sort_by(|a, b| (b.totals.sales_units + b.totals.own_units).cmp(&(a.totals.sales_units + a.totals.own_units)).then(a.product.cmp(&b.product)));
    products.truncate(10);
    let more = all.len() > LIST_LIMIT;
    let entries = all.into_iter().take(LIST_LIMIT).collect();
    let mut stmt = conn.prepare("SELECT DISTINCT seller FROM movements WHERE seller <> '' ORDER BY seller COLLATE NOCASE")?;
    let sellers = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(History { entries, more, totals, by_seller: people, by_product: products, sellers })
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
        let sold = take(&conn, water, "sale", 2, "", "", day(), NOW).unwrap();
        assert_eq!((sold.stock, sold.units), (8, 2));
        let taken = take(&conn, water, "own_use", 3, "", "", day(), NOW).unwrap();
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
        let old = take(&conn, water, "sale", 1, "", "", day().pred_opt().unwrap(), NOW).unwrap();
        assert_eq!(undo(&conn, old.id, day(), NOW).unwrap_err().message, "error.cannot_undo");
        // Limits and removed products.
        assert_eq!(take(&conn, water, "sale", 0, "", "", day(), NOW).unwrap_err().message, "error.qty_invalid");
        assert_eq!(take(&conn, water, "gift", 1, "", "", day(), NOW).unwrap_err().message, "error.kind_unknown");
        remove(&conn, water, NOW).unwrap();
        assert!(products(&conn).unwrap().is_empty());
        assert_eq!(take(&conn, water, "sale", 1, "", "", day(), NOW).unwrap_err().message, "error.product_removed");
    }

    #[test]
    fn a_return_puts_units_back_and_counts_on_its_own_day() {
        let db = Db::memory();
        let conn = db.lock();
        let water = create(&conn, &input("Agua", 150, "", Some(10)), day(), NOW).unwrap();
        let yesterday = day().pred_opt().unwrap();
        let sale = take(&conn, water, "sale", 3, "", "Marta", yesterday, "2026-12-16T18:00:00").unwrap();
        assert_eq!(sale.stock, 7);
        // Two of three back today: stock up; what was returned is no sale,
        // so yesterday keeps only the unit that stayed sold, today nothing.
        let back = give_back(&conn, sale.id, 2, "Dani", day(), NOW).unwrap();
        assert_eq!((back.stock, back.units, back.kind.as_str()), (9, 2, "return"));
        assert_eq!(sales_of_day(&conn, day()).unwrap(), (0, 0));
        assert_eq!(sales_of_day(&conn, yesterday).unwrap(), (150, 1));
        // Never more than was sold; the rest can still come back.
        assert_eq!(give_back(&conn, sale.id, 2, "Dani", day(), NOW).unwrap_err().message, "error.return_too_many");
        assert_eq!(give_back(&conn, sale.id, 0, "Dani", day(), NOW).unwrap_err().message, "error.return_too_many");
        // A return is not returned, an own use is not returned.
        assert_eq!(give_back(&conn, back.id, 1, "Dani", day(), NOW).unwrap_err().message, "error.cannot_return");
        let own = take(&conn, water, "own_use", 1, "", "Admin", day(), NOW).unwrap();
        assert_eq!(give_back(&conn, own.id, 1, "Admin", day(), NOW).unwrap_err().message, "error.cannot_return");

        // Statistics: the sale on its day with 2 returned, the return today, negative.
        let q = |from: NaiveDate| HistoryQuery { from: from.to_string(), to: day().to_string(), kind: "sale".into(), seller: String::new() };
        let h = history(&conn, &q(yesterday)).unwrap();
        assert_eq!(h.entries.len(), 2);
        let ret = &h.entries[0];
        assert_eq!((ret.return_of, ret.units, ret.amount_cents, ret.seller.as_str()), (Some(sale.id), -2, -300, "Dani"));
        let orig = &h.entries[1];
        assert_eq!((orig.return_of, orig.returned, orig.undone), (None, 2, false));
        assert_eq!((h.totals.sales_units, h.totals.sales_cents), (1, 150), "what stayed sold");
        assert_eq!((h.totals.returns_units, h.totals.returns_cents), (2, 300), "the return, for information");
        let marta = h.by_seller.iter().find(|p| p.seller == "Marta").unwrap();
        assert_eq!((marta.totals.sales_units, marta.totals.sales_cents), (1, 150), "the seller who sold it loses the returned units");
        let dani = h.by_seller.iter().find(|p| p.seller == "Dani").unwrap();
        assert_eq!((dani.totals.sales_units, dani.totals.returns_units), (0, 2), "a return is no sale of who made it");
        // The sale's own day alone, return made later: the same.
        let only_yesterday = HistoryQuery { from: yesterday.to_string(), to: yesterday.to_string(), kind: String::new(), seller: "Marta".into() };
        let hy = history(&conn, &only_yesterday).unwrap();
        assert_eq!((hy.totals.sales_units, hy.totals.sales_cents, hy.totals.returns_units), (1, 150, 0));

        // A sale of today with a return cannot be undone any more; one without can.
        let today_sale = take(&conn, water, "sale", 2, "", "Marta", day(), NOW).unwrap();
        give_back(&conn, today_sale.id, 1, "Marta", day(), NOW).unwrap();
        assert_eq!(undo(&conn, today_sale.id, day(), NOW).unwrap_err().message, "error.cannot_undo");
        // A return is not undone (sell again instead); an undone sale is not returned.
        let r2 = give_back(&conn, sale.id, 1, "Dani", day(), NOW).unwrap();
        undo(&conn, r2.id, day(), NOW).unwrap_err();
        let undone_sale = take(&conn, water, "sale", 1, "", "Marta", day(), NOW).unwrap();
        undo(&conn, undone_sale.id, day(), NOW).unwrap();
        assert_eq!(give_back(&conn, undone_sale.id, 1, "Marta", day(), NOW).unwrap_err().message, "error.cannot_return");
    }

    #[test]
    fn a_sold_out_product_cannot_be_sold_but_own_use_may_go_below_zero() {
        let db = Db::memory();
        let conn = db.lock();
        let bar = create(&conn, &input("Barrita", 250, "", Some(1)), day(), NOW).unwrap();
        assert_eq!(take(&conn, bar, "sale", 2, "", "", day(), NOW).unwrap_err().message, "error.out_of_stock");
        let sold = take(&conn, bar, "sale", 1, "", "Marta", day(), NOW).unwrap();
        assert_eq!(sold.stock, 0);
        assert_eq!(take(&conn, bar, "sale", 1, "", "Marta", day(), NOW).unwrap_err().message, "error.out_of_stock");
        assert_eq!(take(&conn, bar, "own_use", 2, "", "Admin", day(), NOW).unwrap().stock, -2);
        // The seller stays on the movement and on its undoing.
        let h = history(&conn, &HistoryQuery { from: day().to_string(), to: day().to_string(), ..Default::default() }).unwrap();
        assert_eq!(h.entries.iter().map(|e| e.seller.as_str()).collect::<Vec<_>>(), vec!["Admin", "Marta"]);
        undo(&conn, sold.id, day(), NOW).unwrap();
        let seller: String = conn.query_row("SELECT seller FROM movements WHERE reverses = ?1", [sold.id], |r| r.get(0)).unwrap();
        assert_eq!(seller, "Marta");
    }

    #[test]
    fn statistics_say_who_got_what_and_when() {
        let db = Db::memory();
        let conn = db.lock();
        let water = create(&conn, &input("Agua", 150, "", Some(50)), day(), NOW).unwrap();
        let bar = create(&conn, &input("Barrita", 250, "", Some(50)), day(), NOW).unwrap();
        take(&conn, water, "sale", 2, "", "", day(), "2026-12-17T09:10:00").unwrap();
        take(&conn, bar, "sale", 1, "Laura", "Marta", day(), "2026-12-17T09:20:00").unwrap();
        take(&conn, water, "own_use", 1, "Álex", "Admin", day(), "2026-12-17T10:00:00").unwrap();
        take(&conn, bar, "own_use", 2, " álex ", "Admin", day(), "2026-12-17T11:00:00").unwrap();
        let undone = take(&conn, bar, "own_use", 5, "Dani", "Dani", day(), "2026-12-17T12:00:00").unwrap();
        undo(&conn, undone.id, day(), "2026-12-17T12:01:00").unwrap();
        take(&conn, water, "sale", 1, "", "Marta", day().pred_opt().unwrap(), "2026-12-16T18:00:00").unwrap();
        // Names offered at the counter: most recent first, the same name once.
        assert_eq!(names(&conn).unwrap(), vec!["Dani".to_string(), "Álex".to_string(), "Laura".to_string()]);

        let q = |kind: &str, seller: &str| HistoryQuery { from: day().to_string(), to: day().to_string(), kind: kind.into(), seller: seller.into() };
        let h = history(&conn, &q("", "")).unwrap();
        assert_eq!(h.entries.len(), 5, "today, the undone one listed, its undoing not");
        assert_eq!(h.entries[0].time, "12:00");
        assert!(h.entries[0].undone);
        assert_eq!((h.totals.sales_cents, h.totals.sales_units, h.totals.own_units, h.totals.own_value_cents), (550, 3, 3, 650));
        let admin = h.by_seller.iter().find(|p| p.seller == "Admin").unwrap();
        assert_eq!((admin.totals.own_units, admin.totals.own_value_cents), (3, 650));
        assert_eq!(h.by_seller.last().unwrap().seller, "", "no seller last");
        assert!(h.by_seller.iter().all(|p| p.seller != "Dani"), "undone only: not in the totals");
        assert_eq!(h.sellers, vec!["Admin".to_string(), "Dani".to_string(), "Marta".to_string()]);
        // Filters.
        assert_eq!(history(&conn, &q("own_use", "")).unwrap().entries.len(), 3);
        assert_eq!(history(&conn, &q("", "-")).unwrap().entries.len(), 1);
        assert_eq!(history(&conn, &q("sale", "Marta")).unwrap().totals.sales_cents, 250);
        // A wider period takes yesterday too.
        let week = HistoryQuery { from: "2026-12-11".into(), to: day().to_string(), ..Default::default() };
        assert_eq!(history(&conn, &week).unwrap().totals.sales_units, 4);
        assert_eq!(history(&conn, &HistoryQuery { from: "x".into(), ..Default::default() }).unwrap_err().message, "error.date_invalid");
    }
}
