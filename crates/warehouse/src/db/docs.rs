//! Documents: receipts, sales, returns, adjustments, counts and orders, and
//! their lines (the stock ledger).
//!
//! Signs in the ledger: `qty` is + for goods in, − for goods out. The money
//! a document shows (`total_cents`):
//! * receipt, order: Σ qty × unit cost (a correcting receipt is negative)
//! * return to supplier: Σ −qty × unit cost (money due back, positive)
//! * adjustment, count: Σ qty × unit cost (a loss is negative)
//! * sale: Σ (units × price − discount) (positive); return of a sale: the same, negative

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::audit;
use crate::web::ApiError;

pub type Result<T> = std::result::Result<T, ApiError>;

fn bad(key: &str) -> ApiError {
    ApiError::bad_request(key)
}

pub const KINDS: [&str; 7] = ["receipt", "sale", "return_sale", "return_supplier", "adjustment", "count", "order"];

/// Reasons of a stock adjustment (spec 3.5).
pub const REASONS: [&str; 5] = ["merma", "caducado", "consumo", "regalo", "otro"];

/// Letter(s) before the number: `E2026-0007` is a receipt ("entrada").
pub fn prefix<'a>(kind: &str, sales_prefix: &'a str) -> &'a str {
    match kind {
        "receipt" => "E",
        "sale" => {
            if sales_prefix.is_empty() {
                "V"
            } else {
                sales_prefix
            }
        }
        "return_sale" => "D",
        "return_supplier" => "DP",
        "adjustment" => "A",
        "count" => "I",
        "order" => "P",
        _ => "?",
    }
}

pub fn display_number(kind: &str, year: i64, number: i64, sales_prefix: &str) -> String {
    format!("{}{year}-{number:04}", prefix(kind, sales_prefix))
}

/// The next number of a kind in a year. Numbers have no gaps; a cancelled
/// document keeps its number. The very first sales note may continue another
/// program's numbering (Ajustes, Ventas); every later year starts at 1.
pub fn next_number(conn: &Connection, kind: &str, year: i64) -> rusqlite::Result<i64> {
    let last: Option<i64> =
        conn.query_row("SELECT max(number) FROM documents WHERE kind = ?1 AND year = ?2", params![kind, year], |r| r.get(0))?;
    if let Some(last) = last {
        return Ok(last + 1);
    }
    if kind == "sale" {
        let any: bool = conn.query_row("SELECT count(*) > 0 FROM documents WHERE kind = 'sale'", [], |r| r.get(0))?;
        if !any {
            return Ok(crate::config::sales(conn)?.first_number.max(1));
        }
    }
    Ok(1)
}

// ------------------------------------------------------------------ input

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct LineInput {
    pub product_id: i64,
    /// Units, always positive in the input except in adjustments and counts,
    /// where the sign says in (+) or out (−).
    pub qty: i64,
    pub unit_cost_cents: Option<i64>,
    pub unit_price_cents: Option<i64>,
    /// Discount on the whole line, in cents.
    pub discount_cents: i64,
    pub lot: String,
    pub expiry: Option<String>,
    /// A lot picked for an adjustment ("caducado"); stage 4.
    pub lot_id: Option<i64>,
    /// The sale line a return refers to.
    pub from_line: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct DocInput {
    pub kind: String,
    pub date: String,
    pub supplier_id: Option<i64>,
    pub customer: String,
    pub customer_ref: String,
    pub payment: String,
    pub supplier_doc: String,
    pub reason: String,
    pub notes: String,
    /// Discount on the whole sale, spread over its lines by amount.
    pub discount_cents: i64,
    pub order_id: Option<i64>,
    /// The sale a partial return comes from.
    pub source_id: Option<i64>,
    /// An order prepared by Claude: a draft until confirmed on screen.
    pub draft: bool,
    /// What a person of the gym took: an adjustment "consumo" in their name.
    pub person_id: Option<i64>,
    pub lines: Vec<LineInput>,
}

/// What a business rule wants to tell the operator after a save.
#[derive(Debug, Default, Serialize)]
pub struct Saved {
    pub id: i64,
    pub number: String,
    pub total_cents: i64,
    pub units: i64,
    /// Products sold beyond their stock (sale screens show a warning).
    pub short: Vec<Value>,
}

// ----------------------------------------------------------------- output

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub id: i64,
    pub product_id: i64,
    pub name: String,
    pub variant: String,
    pub sku: String,
    pub ean: String,
    pub qty: i64,
    pub unit_cost_cents: i64,
    pub unit_price_cents: i64,
    pub list_price_cents: i64,
    pub discount_cents: i64,
    pub lot: String,
    pub expiry: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Doc {
    pub id: i64,
    pub kind: String,
    pub year: i64,
    pub number: i64,
    pub display: String,
    pub date: String,
    pub supplier_id: Option<i64>,
    pub supplier: Option<String>,
    pub customer: String,
    pub customer_ref: String,
    pub payment: String,
    pub supplier_doc: String,
    pub reason: String,
    pub notes: String,
    pub total_cents: i64,
    pub discount_cents: i64,
    pub status: String,
    pub cancels: Option<i64>,
    pub cancelled_by: Option<i64>,
    pub order_id: Option<i64>,
    pub source_id: Option<i64>,
    pub person_id: Option<i64>,
    pub person: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub lines: Vec<Line>,
}

const DOC_COLUMNS: &str = "d.id, d.kind, d.year, d.number, d.date, d.supplier_id, s.name, d.customer, d.customer_ref, d.payment,
     d.supplier_doc, d.reason, d.notes, d.total_cents, d.discount_cents, d.status, d.cancels, d.cancelled_by, d.order_id,
     d.created_at, d.updated_at, d.source_id, d.person_id, pe.name";

fn doc_row(r: &Row, prefix_sales: &str) -> rusqlite::Result<Doc> {
    let kind: String = r.get(1)?;
    let year: i64 = r.get(2)?;
    let number: i64 = r.get(3)?;
    Ok(Doc {
        id: r.get(0)?,
        display: display_number(&kind, year, number, prefix_sales),
        kind,
        year,
        number,
        date: r.get(4)?,
        supplier_id: r.get(5)?,
        supplier: r.get(6)?,
        customer: r.get(7)?,
        customer_ref: r.get(8)?,
        payment: r.get(9)?,
        supplier_doc: r.get(10)?,
        reason: r.get(11)?,
        notes: r.get(12)?,
        total_cents: r.get(13)?,
        discount_cents: r.get(14)?,
        status: r.get(15)?,
        cancels: r.get(16)?,
        cancelled_by: r.get(17)?,
        order_id: r.get(18)?,
        created_at: r.get(19)?,
        updated_at: r.get(20)?,
        source_id: r.get(21)?,
        person_id: r.get(22)?,
        person: r.get(23)?,
        lines: Vec::new(),
    })
}

pub fn get(conn: &Connection, id: i64) -> Result<Doc> {
    let sales = crate::config::sales(conn)?;
    let mut doc = conn
        .query_row(
            &format!(
                "SELECT {DOC_COLUMNS} FROM documents d LEFT JOIN suppliers s ON s.id = d.supplier_id
                 LEFT JOIN people pe ON pe.id = d.person_id WHERE d.id = ?1"
            ),
            [id],
            |r| doc_row(r, &sales.prefix),
        )
        .optional()?
        .ok_or_else(|| ApiError::not_found("error.not_found"))?;
    let mut stmt = conn.prepare(
        "SELECT l.id, l.product_id, p.name, p.variant, p.sku, p.ean, l.qty, l.unit_cost_cents, l.unit_price_cents,
                l.list_price_cents, l.discount_cents, l.lot, l.expiry
         FROM document_lines l JOIN products p ON p.id = l.product_id WHERE l.document_id = ?1 ORDER BY l.position, l.id",
    )?;
    doc.lines = stmt
        .query_map([id], |r| {
            Ok(Line {
                id: r.get(0)?,
                product_id: r.get(1)?,
                name: r.get(2)?,
                variant: r.get(3)?,
                sku: r.get(4)?,
                ean: r.get(5)?,
                qty: r.get(6)?,
                unit_cost_cents: r.get(7)?,
                unit_price_cents: r.get(8)?,
                list_price_cents: r.get(9)?,
                discount_cents: r.get(10)?,
                lot: r.get(11)?,
                expiry: r.get(12)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(doc)
}

/// One row of the document list.
#[derive(Debug, Serialize)]
pub struct ListRow {
    pub id: i64,
    pub kind: String,
    pub display: String,
    pub date: String,
    pub party: String,
    pub supplier_id: Option<i64>,
    pub total_cents: i64,
    pub status: String,
    pub cancels: Option<i64>,
    pub cancelled_by: Option<i64>,
    pub lines: i64,
    pub payment: String,
    pub reason: String,
}

pub fn list(conn: &Connection) -> rusqlite::Result<Vec<ListRow>> {
    let sales = crate::config::sales(conn)?;
    let mut stmt = conn.prepare(
        "SELECT d.id, d.kind, d.year, d.number, d.date, coalesce(s.name, ''), d.customer, d.reason, d.supplier_id,
                d.total_cents, d.status, d.cancels, d.cancelled_by,
                (SELECT count(*) FROM document_lines l WHERE l.document_id = d.id), d.payment, coalesce(pe.name, '')
         FROM documents d LEFT JOIN suppliers s ON s.id = d.supplier_id LEFT JOIN people pe ON pe.id = d.person_id
         ORDER BY d.date DESC, d.id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        let kind: String = r.get(1)?;
        let supplier: String = r.get(5)?;
        let customer: String = r.get(6)?;
        let reason: String = r.get(7)?;
        let person: String = r.get(15)?;
        let party = match kind.as_str() {
            "receipt" | "return_supplier" | "order" => supplier,
            "sale" | "return_sale" => customer,
            "adjustment" => person,
            _ => String::new(),
        };
        Ok(ListRow {
            id: r.get(0)?,
            display: display_number(&kind, r.get(2)?, r.get(3)?, &sales.prefix),
            kind,
            date: r.get(4)?,
            party,
            supplier_id: r.get(8)?,
            total_cents: r.get(9)?,
            status: r.get(10)?,
            cancels: r.get(11)?,
            cancelled_by: r.get(12)?,
            lines: r.get(13)?,
            payment: r.get(14)?,
            reason,
        })
    })?;
    rows.collect()
}

// ------------------------------------------------------------------ write

struct Product {
    cost: i64,
    avg: i64,
    price: i64,
}

fn product(conn: &Connection, id: i64) -> Result<Product> {
    conn.query_row("SELECT cost_cents, avg_cost_cents, price_cents FROM products WHERE id = ?1", [id], |r| {
        Ok(Product { cost: r.get(0)?, avg: r.get(1)?, price: r.get(2)? })
    })
    .optional()?
    .ok_or_else(|| bad("error.product_unknown"))
}

fn parse_date(text: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").map_err(|_| bad("error.date_invalid"))
}

/// A line as it is stored.
struct Stored {
    product_id: i64,
    qty: i64,
    cost: i64,
    price: i64,
    list_price: i64,
    discount: i64,
    lot: String,
    expiry: Option<String>,
}

/// Turn input lines into ledger lines for the kind: signs, costs, prices.
fn stored_lines(conn: &Connection, kind: &str, lines: &[LineInput]) -> Result<Vec<Stored>> {
    if lines.is_empty() {
        return Err(bad("error.no_lines"));
    }
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let p = product(conn, line.product_id)?;
        let signed_ok = matches!(kind, "adjustment" | "count");
        if line.qty == 0 || (!signed_ok && line.qty < 0) || line.qty.abs() > 1_000_000 {
            return Err(bad("error.qty_invalid"));
        }
        if line.unit_cost_cents.unwrap_or(0) < 0 || line.unit_price_cents.unwrap_or(0) < 0 || line.discount_cents < 0 {
            return Err(bad("error.amount_invalid"));
        }
        let expiry = match line.expiry.as_deref().map(str::trim) {
            Some("") | None => None,
            Some(text) => Some(parse_date(text)?.to_string()),
        };
        let (qty, cost, price, list_price) = match kind {
            "receipt" | "order" => (line.qty, line.unit_cost_cents.unwrap_or(p.cost), 0, 0),
            "return_supplier" => (-line.qty, line.unit_cost_cents.unwrap_or(p.cost), 0, 0),
            // The sale price of the moment is kept on adjustments: what a person
            // takes is also shown at what it would have cost at the counter.
            "adjustment" => (line.qty, p.avg, 0, p.price),
            "count" => (line.qty, p.avg, 0, 0),
            "sale" => (-line.qty, p.avg, line.unit_price_cents.unwrap_or(p.price), p.price),
            "return_sale" => (line.qty, line.unit_cost_cents.unwrap_or(p.avg), line.unit_price_cents.unwrap_or(p.price), p.price),
            _ => return Err(bad("error.kind_unknown")),
        };
        if line.discount_cents > line.qty.abs() * price && matches!(kind, "sale" | "return_sale") {
            return Err(bad("error.discount_too_big"));
        }
        out.push(Stored {
            product_id: line.product_id,
            qty,
            cost,
            price,
            list_price,
            discount: line.discount_cents,
            lot: line.lot.trim().chars().take(40).collect(),
            expiry,
        });
    }
    Ok(out)
}

/// Money of a line as the document shows it (see the module comment).
fn line_money(kind: &str, l: &Stored) -> i64 {
    match kind {
        "sale" => -l.qty * l.price - l.discount,
        "return_sale" => -(l.qty * l.price - l.discount),
        "return_supplier" => -l.qty * l.cost,
        _ => l.qty * l.cost,
    }
}

/// Spread a discount on the whole sale over its lines by their amount; the
/// last line takes the rounding rest.
fn spread_discount(lines: &mut [Stored], discount: i64) -> Result<()> {
    if discount <= 0 {
        return Ok(());
    }
    let amounts: Vec<i64> = lines.iter().map(|l| (l.qty.abs() * l.price - l.discount).max(0)).collect();
    let total: i64 = amounts.iter().sum();
    if discount > total {
        return Err(bad("error.discount_too_big"));
    }
    let mut given = 0;
    let last = lines.len() - 1;
    for (index, line) in lines.iter_mut().enumerate() {
        let share = if index == last { discount - given } else { discount * amounts[index] / total.max(1) };
        line.discount += share;
        given += share;
    }
    Ok(())
}

fn check_header(conn: &Connection, input: &DocInput, today: NaiveDate) -> Result<NaiveDate> {
    if !KINDS.contains(&input.kind.as_str()) {
        return Err(bad("error.kind_unknown"));
    }
    let date = parse_date(&input.date)?;
    if date > today {
        return Err(bad("error.date_future"));
    }
    if matches!(input.kind.as_str(), "receipt" | "return_supplier" | "order") {
        let Some(supplier) = input.supplier_id else { return Err(bad("error.supplier_required")) };
        let found: Option<i64> = conn.query_row("SELECT id FROM suppliers WHERE id = ?1", [supplier], |r| r.get(0)).optional()?;
        if found.is_none() {
            return Err(bad("error.supplier_required"));
        }
    }
    if input.kind == "adjustment" && !REASONS.contains(&input.reason.as_str()) {
        return Err(bad("error.reason_required"));
    }
    if let Some(person) = input.person_id {
        if input.kind != "adjustment" || input.reason != "consumo" {
            return Err(bad("error.person_only_consumo"));
        }
        let active: Option<bool> = conn.query_row("SELECT active FROM people WHERE id = ?1", [person], |r| r.get(0)).optional()?;
        if active != Some(true) {
            return Err(bad("error.person_unknown"));
        }
    }
    if input.kind == "sale" {
        let methods = crate::config::sales(conn)?;
        if !methods.methods().contains(&input.payment.as_str()) {
            return Err(bad("error.payment_required"));
        }
    }
    Ok(date)
}

fn insert_lines(conn: &Connection, doc_id: i64, lines: &[Stored]) -> rusqlite::Result<()> {
    for (position, l) in lines.iter().enumerate() {
        conn.execute(
            "INSERT INTO document_lines(document_id, position, product_id, qty, unit_cost_cents, unit_price_cents,
                                        list_price_cents, discount_cents, lot, expiry)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![doc_id, position as i64, l.product_id, l.qty, l.cost, l.price, l.list_price, l.discount, l.lot, l.expiry],
        )?;
    }
    Ok(())
}

/// After purchases change: the last purchase price and the average cost.
fn after_purchase(conn: &Connection, kind: &str, lines: &[Stored], products: &[i64]) -> rusqlite::Result<()> {
    if kind == "receipt" {
        for l in lines.iter().filter(|l| l.qty > 0) {
            conn.execute("UPDATE products SET cost_cents = ?1 WHERE id = ?2", params![l.cost, l.product_id])?;
        }
    }
    let mut ids: Vec<i64> = products.to_vec();
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        crate::stock::recompute_avg(conn, id)?;
    }
    Ok(())
}

fn summary(conn: &Connection, id: i64) -> Result<Saved> {
    let doc = get(conn, id)?;
    Ok(Saved {
        id,
        number: doc.display.clone(),
        total_cents: doc.total_cents,
        units: doc.lines.iter().map(|l| l.qty.abs()).sum(),
        short: Vec::new(),
    })
}

/// Save a new document. The caller runs it in a transaction.
pub fn create(conn: &Connection, input: &DocInput, today: NaiveDate, now: &str) -> Result<Saved> {
    let date = check_header(conn, input, today)?;
    let kind = input.kind.as_str();
    let mut lines = stored_lines(conn, kind, &input.lines)?;
    if kind == "sale" {
        spread_discount(&mut lines, input.discount_cents)?;
    }
    // Selling beyond the computed stock: refused or reported (Ajustes, Stock).
    let mut short = Vec::new();
    if kind == "sale" {
        let rules = crate::config::stock(conn)?;
        let mut wanted: std::collections::BTreeMap<i64, i64> = Default::default();
        for l in &lines {
            *wanted.entry(l.product_id).or_default() += -l.qty;
        }
        for (product_id, units) in wanted {
            let have = crate::stock::stock_of(conn, product_id)?;
            if units > have {
                if !rules.sell_without_stock {
                    return Err(ApiError::conflict("error.not_enough_stock"));
                }
                short.push(json!({ "product_id": product_id, "stock": have, "sold": units }));
            }
        }
    }
    let year = chrono::Datelike::year(&date) as i64;
    let number = next_number(conn, kind, year)?;
    let total: i64 = lines.iter().map(|l| line_money(kind, l)).sum();
    let status = match kind {
        "order" if input.draft => "draft",
        "order" => "open",
        _ => "done",
    };
    let supplier = if matches!(kind, "receipt" | "return_supplier" | "order") { input.supplier_id } else { None };
    conn.execute(
        "INSERT INTO documents(kind, year, number, date, supplier_id, customer, customer_ref, payment, supplier_doc, reason, notes,
                               total_cents, discount_cents, status, source_id, order_id, person_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?18, ?17, ?17)",
        params![
            kind,
            year,
            number,
            date.to_string(),
            supplier,
            input.customer.trim(),
            input.customer_ref.trim(),
            if kind == "sale" || kind == "return_sale" { input.payment.as_str() } else { "" },
            input.supplier_doc.trim(),
            input.reason.trim(),
            input.notes.trim_end(),
            total,
            if kind == "sale" { input.discount_cents.max(0) } else { 0 },
            status,
            if kind == "return_sale" { input.source_id } else { None },
            if kind == "receipt" { input.order_id } else { None },
            now,
            input.person_id
        ],
    )?;
    let id = conn.last_insert_rowid();
    insert_lines(conn, id, &lines)?;
    if matches!(kind, "receipt" | "return_supplier") {
        let products: Vec<i64> = lines.iter().map(|l| l.product_id).collect();
        after_purchase(conn, kind, &lines, &products)?;
    }
    crate::lots::after_create(conn, id, kind, input)?;
    // A receipt made from an order closes the order.
    if kind == "receipt" {
        if let Some(order) = input.order_id {
            conn.execute("UPDATE documents SET status = 'received', updated_at = ?1 WHERE id = ?2 AND kind = 'order'", params![now, order])?;
        }
    }
    if kind == "sale" {
        for l in lines.iter().filter(|l| l.price != l.list_price) {
            audit::record(
                conn,
                now,
                "price_change",
                Some(id),
                "sale_price",
                Some(&json!({ "product_id": l.product_id, "price_cents": l.list_price })),
                Some(&json!({ "product_id": l.product_id, "price_cents": l.price })),
            )?;
        }
    }
    let mut saved = summary(conn, id)?;
    saved.short = short;
    audit::record(conn, now, "document", Some(id), "create", None, Some(&json!({ "number": saved.number, "kind": kind, "total_cents": total })))?;
    Ok(saved)
}

/// The document was saved today (by its save time, not its date): it may
/// still be edited.
fn editable_today(doc: &Doc, today: NaiveDate) -> bool {
    doc.created_at.get(..10) == Some(today.to_string().as_str())
}

/// Replace a document saved today (receipts, adjustments, returns to the
/// supplier) or an open order. Older documents are reversed, never edited.
pub fn update(conn: &Connection, id: i64, input: &DocInput, today: NaiveDate, now: &str) -> Result<Saved> {
    let before = get(conn, id)?;
    if before.kind != input.kind {
        return Err(bad("error.kind_unknown"));
    }
    let open_order = before.kind == "order" && matches!(before.status.as_str(), "open" | "draft");
    if !open_order {
        if !matches!(before.kind.as_str(), "receipt" | "adjustment" | "return_supplier") {
            return Err(ApiError::conflict("error.doc_not_editable"));
        }
        if !editable_today(&before, today) {
            return Err(ApiError::conflict("error.doc_past_day"));
        }
    }
    if before.cancelled_by.is_some() || before.cancels.is_some() {
        return Err(ApiError::conflict("error.doc_not_editable"));
    }
    let date = check_header(conn, input, today)?;
    let kind = before.kind.as_str();
    let lines = stored_lines(conn, kind, &input.lines)?;
    let total: i64 = lines.iter().map(|l| line_money(kind, l)).sum();
    let year = chrono::Datelike::year(&date) as i64;
    // The number stays; a changed year is not allowed (it would leave a gap).
    if year != before.year {
        return Err(bad("error.date_year"));
    }
    crate::lots::before_replace(conn, id)?;
    conn.execute("DELETE FROM document_lines WHERE document_id = ?1", [id])?;
    conn.execute(
        "UPDATE documents SET date = ?1, supplier_id = ?2, supplier_doc = ?3, reason = ?4, notes = ?5, total_cents = ?6, updated_at = ?7
         WHERE id = ?8",
        params![date.to_string(), input.supplier_id, input.supplier_doc.trim(), input.reason.trim(), input.notes.trim_end(), total, now, id],
    )?;
    insert_lines(conn, id, &lines)?;
    if matches!(kind, "receipt" | "return_supplier") {
        let mut products: Vec<i64> = lines.iter().map(|l| l.product_id).collect();
        products.extend(before.lines.iter().map(|l| l.product_id));
        after_purchase(conn, kind, &lines, &products)?;
    }
    crate::lots::after_create(conn, id, kind, input)?;
    let lines_json = |doc: &Doc| -> Value {
        json!(doc.lines.iter().map(|l| json!({ "product_id": l.product_id, "qty": l.qty, "cost": l.unit_cost_cents })).collect::<Vec<_>>())
    };
    let after = get(conn, id)?;
    audit::record(
        conn,
        now,
        "document",
        Some(id),
        "edit",
        Some(&json!({ "date": before.date, "total_cents": before.total_cents, "lines": lines_json(&before) })),
        Some(&json!({ "date": after.date, "total_cents": after.total_cents, "lines": lines_json(&after) })),
    )?;
    summary(conn, id)
}

/// The kind of the document that reverses another.
fn reversing_kind(kind: &str) -> &'static str {
    match kind {
        "sale" => "return_sale",
        "return_sale" => "sale",
        "receipt" => "receipt",
        "return_supplier" => "return_supplier",
        "adjustment" => "adjustment",
        "count" => "count",
        _ => "",
    }
}

/// Cancel a document: a new document with the opposite lines, dated today,
/// pointing to it. An order is only marked cancelled (it moves no stock).
pub fn cancel(conn: &Connection, id: i64, reason: &str, today: NaiveDate, now: &str) -> Result<Saved> {
    let doc = get(conn, id)?;
    if doc.cancelled_by.is_some() || doc.cancels.is_some() {
        return Err(ApiError::conflict("error.doc_already_cancelled"));
    }
    // A return is not undone by another document: the sale is made again.
    if doc.kind == "return_sale" {
        return Err(ApiError::conflict("error.doc_not_editable"));
    }
    if doc.kind == "order" {
        if !matches!(doc.status.as_str(), "open" | "draft") {
            return Err(ApiError::conflict("error.doc_not_editable"));
        }
        conn.execute("UPDATE documents SET status = 'cancelled', reason = ?1, updated_at = ?2 WHERE id = ?3", params![reason.trim(), now, id])?;
        audit::record(conn, now, "document", Some(id), "cancel", None, Some(&json!({ "reason": reason })))?;
        return summary(conn, id);
    }
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(bad("error.reason_required"));
    }
    if doc.kind == "sale" {
        let partial: bool = conn.query_row("SELECT count(*) > 0 FROM documents WHERE source_id = ?1", [id], |r| r.get(0))?;
        if partial {
            return Err(ApiError::conflict("error.sale_has_returns"));
        }
    }
    let kind = reversing_kind(&doc.kind);
    let year = chrono::Datelike::year(&today) as i64;
    let number = next_number(conn, kind, year)?;
    conn.execute(
        "INSERT INTO documents(kind, year, number, date, supplier_id, customer, customer_ref, payment, supplier_doc, reason, notes,
                               total_cents, discount_cents, status, cancels, person_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, '', ?11, ?12, 'done', ?13, ?15, ?14, ?14)",
        params![
            kind,
            year,
            number,
            today.to_string(),
            doc.supplier_id,
            doc.customer,
            doc.customer_ref,
            doc.payment,
            doc.supplier_doc,
            reason,
            -doc.total_cents,
            -doc.discount_cents,
            id,
            now,
            doc.person_id
        ],
    )?;
    let new_id = conn.last_insert_rowid();
    // The opposite of every line, with the same costs and prices: the
    // margin of the original is taken back exactly.
    conn.execute(
        "INSERT INTO document_lines(document_id, position, product_id, qty, unit_cost_cents, unit_price_cents, list_price_cents,
                                    discount_cents, lot, expiry)
         SELECT ?1, position, product_id, -qty, unit_cost_cents, unit_price_cents, list_price_cents, discount_cents, lot, expiry
         FROM document_lines WHERE document_id = ?2 ORDER BY position, id",
        params![new_id, id],
    )?;
    conn.execute("UPDATE documents SET cancelled_by = ?1, updated_at = ?2 WHERE id = ?3", params![new_id, now, id])?;
    if matches!(doc.kind.as_str(), "receipt" | "return_supplier") {
        let products: Vec<i64> = doc.lines.iter().map(|l| l.product_id).collect();
        after_purchase(conn, "correction", &[], &products)?;
    }
    crate::lots::after_cancel(conn, id, new_id)?;
    let saved = summary(conn, new_id)?;
    audit::record(conn, now, "document", Some(id), "cancel", None, Some(&json!({ "by": saved.number, "reason": reason })))?;
    Ok(saved)
}

/// Confirm a draft order (made through Claude): it becomes an open order.
pub fn confirm_draft(conn: &Connection, id: i64, now: &str) -> Result<()> {
    let doc = get(conn, id)?;
    if doc.kind != "order" || doc.status != "draft" {
        return Err(ApiError::conflict("error.doc_not_editable"));
    }
    conn.execute("UPDATE documents SET status = 'open', updated_at = ?1 WHERE id = ?2", params![now, id])?;
    audit::record(conn, now, "document", Some(id), "confirm", None, Some(&json!({ "number": doc.display })))?;
    Ok(())
}

/// Whether the interface may offer "Editar" on this document today.
pub fn can_edit(doc: &Doc, today: NaiveDate) -> bool {
    if doc.cancelled_by.is_some() || doc.cancels.is_some() {
        return false;
    }
    (doc.kind == "order" && matches!(doc.status.as_str(), "open" | "draft"))
        || (matches!(doc.kind.as_str(), "receipt" | "adjustment" | "return_supplier") && editable_today(doc, today))
}

// ---------------------------------------------------------- sale returns

/// Units of each line of a sale that can still be returned.
#[derive(Debug, Serialize)]
pub struct Returnable {
    pub line_id: i64,
    pub product_id: i64,
    pub name: String,
    pub variant: String,
    pub sold: i64,
    pub returned: i64,
    pub unit_price_cents: i64,
    pub discount_cents: i64,
}

pub fn returnable(conn: &Connection, sale_id: i64) -> Result<Vec<Returnable>> {
    let sale = get(conn, sale_id)?;
    if sale.kind != "sale" {
        return Err(bad("error.kind_unknown"));
    }
    // Units already returned per product (partial returns of this sale).
    let mut returned: std::collections::HashMap<i64, i64> = Default::default();
    let mut stmt = conn.prepare(
        "SELECT l.product_id, sum(l.qty) FROM document_lines l JOIN documents d ON d.id = l.document_id
         WHERE d.source_id = ?1 AND d.kind = 'return_sale' GROUP BY l.product_id",
    )?;
    for row in stmt.query_map([sale_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        let (product, units) = row?;
        returned.insert(product, units);
    }
    let fully = sale.cancelled_by.is_some();
    let mut out = Vec::new();
    for l in &sale.lines {
        let sold = -l.qty;
        // Returned units are given to the lines of the product in order.
        let left = returned.entry(l.product_id).or_default();
        let taken = (*left).min(sold);
        *left -= taken;
        out.push(Returnable {
            line_id: l.id,
            product_id: l.product_id,
            name: l.name.clone(),
            variant: l.variant.clone(),
            sold,
            returned: if fully { sold } else { taken },
            unit_price_cents: l.unit_price_cents,
            discount_cents: l.discount_cents,
        });
    }
    Ok(out)
}

/// Return some units of a sale. Returning everything of a sale without
/// earlier partial returns is its cancellation; anything else is a partial
/// return (kind `return_sale`, `source_id` = the sale) at the same prices,
/// costs and a proportional share of the discounts.
pub fn return_sale(conn: &Connection, sale_id: i64, items: &[(i64, i64)], reason: &str, today: NaiveDate, now: &str) -> Result<Saved> {
    let sale = get(conn, sale_id)?;
    if sale.kind != "sale" || sale.cancelled_by.is_some() {
        return Err(ApiError::conflict("error.doc_already_cancelled"));
    }
    if reason.trim().is_empty() {
        return Err(bad("error.reason_required"));
    }
    let left = returnable(conn, sale_id)?;
    let earlier = left.iter().any(|l| l.returned > 0);
    let mut lines = Vec::new();
    let mut everything = !earlier;
    for l in &left {
        let wanted = items.iter().filter(|(id, _)| *id == l.line_id).map(|(_, q)| *q).sum::<i64>();
        if wanted < 0 || wanted > l.sold - l.returned {
            return Err(bad("error.qty_invalid"));
        }
        if wanted != l.sold {
            everything = false;
        }
        if wanted > 0 {
            let line = sale.lines.iter().find(|x| x.id == l.line_id).expect("line of the sale");
            let share = (line.discount_cents as i128 * wanted as i128 * 2 + l.sold as i128).div_euclid(l.sold as i128 * 2) as i64;
            lines.push(LineInput {
                product_id: l.product_id,
                qty: wanted,
                unit_cost_cents: Some(line.unit_cost_cents),
                unit_price_cents: Some(line.unit_price_cents),
                discount_cents: share,
                ..Default::default()
            });
        }
    }
    if lines.is_empty() {
        return Err(bad("error.no_lines"));
    }
    if everything {
        return cancel(conn, sale_id, reason, today, now);
    }
    let input = DocInput {
        kind: "return_sale".into(),
        date: today.to_string(),
        customer: sale.customer.clone(),
        customer_ref: sale.customer_ref.clone(),
        payment: sale.payment.clone(),
        reason: reason.trim().to_string(),
        source_id: Some(sale_id),
        lines,
        ..Default::default()
    };
    create(conn, &input, today, now)
}

/// Money and margin of sales in a period: revenue (sales minus returns,
/// after discounts) and the margin over the cost stored on each line.
pub fn sales_between(conn: &Connection, from: &str, to: &str) -> rusqlite::Result<(i64, i64)> {
    conn.query_row(
        "SELECT coalesce(sum(CASE WHEN l.qty < 0 THEN -l.qty * l.unit_price_cents - l.discount_cents
                                  ELSE -(l.qty * l.unit_price_cents - l.discount_cents) END), 0),
                coalesce(sum(-l.qty * l.unit_cost_cents), 0)
         FROM document_lines l JOIN documents d ON d.id = l.document_id
         WHERE d.kind IN ('sale', 'return_sale') AND d.date BETWEEN ?1 AND ?2",
        params![from, to],
        |r| {
            let revenue: i64 = r.get(0)?;
            let cost: i64 = r.get(1)?;
            Ok((revenue, revenue - cost))
        },
    )
}

/// A stock count: the counted units of some products. The differences with
/// the stock of this moment become the lines of one count document (at the
/// average cost); products counted right are left out. `None` when nothing
/// differs.
pub fn count(conn: &Connection, scope: &str, counted: &[(i64, i64)], today: NaiveDate, now: &str) -> Result<Option<Saved>> {
    let mut lines = Vec::new();
    for &(product_id, units) in counted {
        if units < 0 {
            return Err(bad("error.qty_invalid"));
        }
        let stock = crate::stock::stock_of(conn, product_id)?;
        if units != stock {
            lines.push(LineInput { product_id, qty: units - stock, ..Default::default() });
        }
    }
    if lines.is_empty() {
        return Ok(None);
    }
    let input = DocInput {
        kind: "count".into(),
        date: today.to_string(),
        reason: scope.trim().chars().take(80).collect(),
        notes: format!("{} / {}", lines.len(), counted.len()),
        lines,
        ..Default::default()
    };
    create(conn, &input, today, now).map(Some)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::db::catalog::{self, ProductInput, SupplierInput};
    use crate::db::Db;

    pub const NOW: &str = "2026-12-15T10:00:00";

    pub fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()
    }

    pub fn setup(conn: &Connection) -> (i64, i64, i64) {
        let supplier = catalog::supplier_create(conn, &SupplierInput { name: "Nutri Levante".into(), active: true, ..Default::default() }, NOW).unwrap();
        let a = catalog::product_create(
            conn,
            &ProductInput { name: "Whey".into(), cost_cents: 2000, price_cents: 3990, min_stock: 2, active: true, supplier_id: Some(supplier), ..Default::default() },
            NOW,
        )
        .unwrap();
        let b = catalog::product_create(
            conn,
            &ProductInput { name: "Barrita".into(), cost_cents: 100, price_cents: 250, active: true, ..Default::default() },
            NOW,
        )
        .unwrap();
        (supplier, a, b)
    }

    pub fn receipt(conn: &Connection, supplier: i64, date: &str, lines: &[(i64, i64, i64)]) -> Saved {
        let input = DocInput {
            kind: "receipt".into(),
            date: date.into(),
            supplier_id: Some(supplier),
            supplier_doc: "ALB-1".into(),
            lines: lines
                .iter()
                .map(|&(product_id, qty, cost)| LineInput { product_id, qty, unit_cost_cents: Some(cost), ..Default::default() })
                .collect(),
            ..Default::default()
        };
        create(conn, &input, today(), NOW).unwrap()
    }

    fn avg(conn: &Connection, id: i64) -> i64 {
        conn.query_row("SELECT avg_cost_cents FROM products WHERE id = ?1", [id], |r| r.get(0)).unwrap()
    }

    #[test]
    fn receipts_add_stock_and_move_the_average_cost() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, bar) = setup(&conn);
        let first = receipt(&conn, supplier, "2026-12-01", &[(whey, 10, 2000), (bar, 24, 100)]);
        assert_eq!(first.number, "E2026-0001");
        assert_eq!(first.total_cents, 10 * 2000 + 24 * 100);
        assert_eq!(first.units, 34);
        receipt(&conn, supplier, "2026-12-10", &[(whey, 10, 3000)]);
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 20);
        assert_eq!(avg(&conn, whey), 2500);
        // The last purchase price follows the receipt.
        assert_eq!(catalog::product(&conn, whey).unwrap().data.cost_cents, 3000);
        assert_eq!(next_number(&conn, "receipt", 2026).unwrap(), 3);
        assert_eq!(next_number(&conn, "receipt", 2027).unwrap(), 1);
    }

    #[test]
    fn adjustments_take_stock_out_at_the_average_cost() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, _) = setup(&conn);
        receipt(&conn, supplier, "2026-12-01", &[(whey, 10, 2000)]);
        let input = DocInput {
            kind: "adjustment".into(),
            date: "2026-12-15".into(),
            reason: "merma".into(),
            lines: vec![LineInput { product_id: whey, qty: -2, ..Default::default() }],
            ..Default::default()
        };
        let saved = create(&conn, &input, today(), NOW).unwrap();
        assert_eq!(saved.total_cents, -4000);
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 8);
        // A reason is required and only the known ones.
        let mut wrong = input.clone();
        wrong.reason = "porque sí".into();
        assert_eq!(create(&conn, &wrong, today(), NOW).unwrap_err().message, "error.reason_required");
        // A future date is refused.
        let mut future = input.clone();
        future.date = "2026-12-16".into();
        assert_eq!(create(&conn, &future, today(), NOW).unwrap_err().message, "error.date_future");
    }

    #[test]
    fn returns_to_the_supplier_take_stock_out_at_their_cost() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, _) = setup(&conn);
        receipt(&conn, supplier, "2026-12-01", &[(whey, 20, 2500)]);
        let input = DocInput {
            kind: "return_supplier".into(),
            date: "2026-12-15".into(),
            supplier_id: Some(supplier),
            reason: "Bote roto".into(),
            lines: vec![LineInput { product_id: whey, qty: 5, unit_cost_cents: Some(3000), ..Default::default() }],
            ..Default::default()
        };
        let saved = create(&conn, &input, today(), NOW).unwrap();
        assert_eq!(saved.number, "DP2026-0001");
        assert_eq!(saved.total_cents, 15000);
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 15);
        // (20 × 25,00 − 5 × 30,00) / 15 = 23,33
        assert_eq!(avg(&conn, whey), 2333);
    }

    #[test]
    fn a_cancelled_receipt_is_reversed_and_keeps_its_number() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, _) = setup(&conn);
        let first = receipt(&conn, supplier, "2026-12-01", &[(whey, 10, 2000)]);
        receipt(&conn, supplier, "2026-12-02", &[(whey, 10, 3000)]);
        assert_eq!(avg(&conn, whey), 2500);
        let reversal = cancel(&conn, first.id, "Albarán duplicado", today(), NOW).unwrap();
        assert_eq!(reversal.number, "E2026-0003");
        assert_eq!(reversal.total_cents, -20000);
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 10);
        // Only the second purchase is left: its cost is the average.
        assert_eq!(avg(&conn, whey), 3000);
        let original = get(&conn, first.id).unwrap();
        assert_eq!(original.cancelled_by, Some(reversal.id));
        assert_eq!(original.display, "E2026-0001");
        // Twice is refused, and so is cancelling the reversal.
        assert_eq!(cancel(&conn, first.id, "x", today(), NOW).unwrap_err().message, "error.doc_already_cancelled");
        assert_eq!(cancel(&conn, reversal.id, "x", today(), NOW).unwrap_err().message, "error.doc_already_cancelled");
        // A reason is required.
        let second = list(&conn).unwrap().into_iter().find(|d| d.display == "E2026-0002").unwrap();
        assert_eq!(cancel(&conn, second.id, " ", today(), NOW).unwrap_err().message, "error.reason_required");
    }

    #[test]
    fn same_day_edits_are_allowed_and_older_documents_are_not() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, bar) = setup(&conn);
        let saved = receipt(&conn, supplier, "2026-12-15", &[(whey, 10, 2000)]);
        let input = DocInput {
            kind: "receipt".into(),
            date: "2026-12-15".into(),
            supplier_id: Some(supplier),
            lines: vec![
                LineInput { product_id: whey, qty: 12, unit_cost_cents: Some(2100), ..Default::default() },
                LineInput { product_id: bar, qty: 6, unit_cost_cents: Some(90), ..Default::default() },
            ],
            ..Default::default()
        };
        let edited = update(&conn, saved.id, &input, today(), NOW).unwrap();
        assert_eq!(edited.number, saved.number);
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 12);
        assert_eq!(avg(&conn, whey), 2100);
        assert_eq!(crate::stock::stock_of(&conn, bar).unwrap(), 6);
        assert_eq!(audit::for_entity(&conn, "document", saved.id, 5).unwrap()[0].action, "edit");
        // The next day the same document is closed for edits.
        let tomorrow = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
        assert_eq!(update(&conn, saved.id, &input, tomorrow, NOW).unwrap_err().message, "error.doc_past_day");
        assert!(!can_edit(&get(&conn, saved.id).unwrap(), tomorrow));
    }


    fn sale(conn: &Connection, lines: &[(i64, i64, Option<i64>, i64)], discount: i64, payment: &str) -> Result<Saved> {
        let input = DocInput {
            kind: "sale".into(),
            date: "2026-12-15".into(),
            payment: payment.into(),
            discount_cents: discount,
            lines: lines
                .iter()
                .map(|&(product_id, qty, price, line_discount)| LineInput { product_id, qty, unit_price_cents: price, discount_cents: line_discount, ..Default::default() })
                .collect(),
            ..Default::default()
        };
        create(conn, &input, today(), NOW)
    }

    #[test]
    fn sales_take_stock_out_at_average_cost_and_spread_the_discount() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, bar) = setup(&conn);
        receipt(&conn, supplier, "2026-12-01", &[(whey, 10, 2000), (bar, 24, 100)]);
        // 2 × 39,90 + 3 × 2,50 = 87,30, minus 3,00 on the total.
        let saved = sale(&conn, &[(whey, 2, None, 0), (bar, 3, None, 0)], 300, "cash").unwrap();
        assert_eq!(saved.number, "V2026-0001");
        assert_eq!(saved.total_cents, 8430);
        assert!(saved.short.is_empty());
        let doc = get(&conn, saved.id).unwrap();
        assert_eq!(doc.lines.iter().map(|l| l.discount_cents).sum::<i64>(), 300);
        assert_eq!(doc.lines[0].unit_cost_cents, 2000);
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 8);
        // Revenue 84,30; cost 2 × 20 + 3 × 1 = 43,00; margin 41,30.
        assert_eq!(sales_between(&conn, "2026-12-15", "2026-12-15").unwrap(), (8430, 4130));
        // A payment method switched off in Ajustes is refused.
        assert_eq!(sale(&conn, &[(bar, 1, None, 0)], 0, "other").unwrap_err().message, "error.payment_required");
    }

    #[test]
    fn selling_beyond_stock_warns_or_is_refused() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, _) = setup(&conn);
        receipt(&conn, supplier, "2026-12-01", &[(whey, 1, 2000)]);
        let saved = sale(&conn, &[(whey, 3, None, 0)], 0, "card").unwrap();
        assert_eq!(saved.short.len(), 1);
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), -2);
        let mut rules = crate::config::stock(&conn).unwrap();
        rules.sell_without_stock = false;
        crate::config::save(&conn, crate::config::STOCK, &rules).unwrap();
        assert_eq!(sale(&conn, &[(whey, 1, None, 0)], 0, "card").unwrap_err().message, "error.not_enough_stock");
    }

    #[test]
    fn a_changed_price_is_logged_and_a_cancelled_sale_takes_its_margin_back() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, _) = setup(&conn);
        receipt(&conn, supplier, "2026-12-01", &[(whey, 5, 2000)]);
        let saved = sale(&conn, &[(whey, 1, Some(3500), 0)], 0, "bizum").unwrap();
        let log = audit::for_entity(&conn, "price_change", saved.id, 5).unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].before.as_ref().unwrap()["price_cents"], 3990);
        assert_eq!(log[0].after.as_ref().unwrap()["price_cents"], 3500);
        let back = cancel(&conn, saved.id, "No le gustó", today(), NOW).unwrap();
        assert_eq!(back.number, "D2026-0001");
        assert_eq!(back.total_cents, -3500);
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 5);
        assert_eq!(sales_between(&conn, "2026-12-01", "2026-12-31").unwrap(), (0, 0));
    }

    #[test]
    fn partial_returns_give_back_some_units_with_their_share_of_the_discount() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, bar) = setup(&conn);
        receipt(&conn, supplier, "2026-12-01", &[(whey, 10, 2000), (bar, 24, 100)]);
        let saved = sale(&conn, &[(whey, 2, None, 400), (bar, 3, None, 0)], 0, "cash").unwrap();
        let lines = returnable(&conn, saved.id).unwrap();
        let back = return_sale(&conn, saved.id, &[(lines[0].line_id, 1)], "Bote abierto", today(), NOW).unwrap();
        // 39,90 minus half of the 4,00 line discount.
        assert_eq!(back.total_cents, -(3990 - 200));
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 9);
        let lines = returnable(&conn, saved.id).unwrap();
        assert_eq!((lines[0].returned, lines[1].returned), (1, 0));
        // More than is left is refused; the whole sale can no longer be cancelled at once.
        assert_eq!(return_sale(&conn, saved.id, &[(lines[0].line_id, 2)], "x", today(), NOW).unwrap_err().message, "error.qty_invalid");
        assert_eq!(cancel(&conn, saved.id, "x", today(), NOW).unwrap_err().message, "error.sale_has_returns");
        // Returning everything of a sale without earlier returns is its cancellation.
        let other = sale(&conn, &[(bar, 2, None, 0)], 0, "card").unwrap();
        let lines = returnable(&conn, other.id).unwrap();
        let full = return_sale(&conn, other.id, &[(lines[0].line_id, 2)], "Error de caja", today(), NOW).unwrap();
        assert_eq!(get(&conn, other.id).unwrap().cancelled_by, Some(full.id));
    }

    #[test]
    fn a_count_records_only_the_differences() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, bar) = setup(&conn);
        receipt(&conn, supplier, "2026-12-01", &[(whey, 10, 2000), (bar, 24, 100)]);
        // Nothing differs: no document.
        assert!(count(&conn, "Vitrina 1", &[(whey, 10)], today(), NOW).unwrap().is_none());
        let saved = count(&conn, "Todo", &[(whey, 8), (bar, 25)], today(), NOW).unwrap().unwrap();
        assert_eq!(saved.number, "I2026-0001");
        // -2 × 20,00 + 1 × 1,00
        assert_eq!(saved.total_cents, -3900);
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 8);
        assert_eq!(crate::stock::stock_of(&conn, bar).unwrap(), 25);
    }

    #[test]
    fn orders_propose_what_is_under_the_minimum_and_become_receipts() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, bar) = setup(&conn);
        receipt(&conn, supplier, "2026-12-01", &[(whey, 1, 2000), (bar, 5, 100)]);
        // Whey: 1 left, minimum 2 -> up to 4 (minimum × 2) = 3. Bars: minimum 0, 5 left -> fine.
        let proposal = crate::stock::order_proposal(&conn).unwrap();
        assert_eq!(proposal.len(), 1);
        assert_eq!(proposal[0].supplier_id, Some(supplier));
        assert_eq!((proposal[0].lines[0].product_id, proposal[0].lines[0].qty), (whey, 3));
        let order = DocInput {
            kind: "order".into(),
            date: "2026-12-15".into(),
            supplier_id: Some(supplier),
            lines: vec![LineInput { product_id: whey, qty: 3, ..Default::default() }],
            ..Default::default()
        };
        let saved = create(&conn, &order, today(), NOW).unwrap();
        assert_eq!(saved.number, "P2026-0001");
        // An order moves no stock and takes the product off the proposal.
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 1);
        assert!(crate::stock::order_proposal(&conn).unwrap().is_empty());
        // The receipt made from it closes it.
        let input = DocInput {
            kind: "receipt".into(),
            date: "2026-12-15".into(),
            supplier_id: Some(supplier),
            order_id: Some(saved.id),
            lines: vec![LineInput { product_id: whey, qty: 3, unit_cost_cents: Some(2000), ..Default::default() }],
            ..Default::default()
        };
        create(&conn, &input, today(), NOW).unwrap();
        assert_eq!(get(&conn, saved.id).unwrap().status, "received");
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 4);
    }

    #[test]
    fn a_draft_order_waits_for_confirmation() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, _) = setup(&conn);
        let input = DocInput {
            kind: "order".into(),
            date: "2026-12-15".into(),
            supplier_id: Some(supplier),
            draft: true,
            lines: vec![LineInput { product_id: whey, qty: 4, ..Default::default() }],
            ..Default::default()
        };
        let saved = create(&conn, &input, today(), NOW).unwrap();
        assert_eq!(get(&conn, saved.id).unwrap().status, "draft");
        assert!(can_edit(&get(&conn, saved.id).unwrap(), today()));
        confirm_draft(&conn, saved.id, NOW).unwrap();
        assert_eq!(get(&conn, saved.id).unwrap().status, "open");
        assert_eq!(confirm_draft(&conn, saved.id, NOW).unwrap_err().message, "error.doc_not_editable");
        // A draft can also be thrown away.
        let other = create(&conn, &input, today(), NOW).unwrap();
        cancel(&conn, other.id, "", today(), NOW).unwrap();
        assert_eq!(get(&conn, other.id).unwrap().status, "cancelled");
    }

    #[test]
    fn bad_input_is_refused() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, _) = setup(&conn);
        let base = DocInput { kind: "receipt".into(), date: "2026-12-15".into(), supplier_id: Some(supplier), ..Default::default() };
        assert_eq!(create(&conn, &base, today(), NOW).unwrap_err().message, "error.no_lines");
        let zero = DocInput { lines: vec![LineInput { product_id: whey, qty: 0, ..Default::default() }], ..base.clone() };
        assert_eq!(create(&conn, &zero, today(), NOW).unwrap_err().message, "error.qty_invalid");
        let no_supplier = DocInput { supplier_id: None, lines: vec![LineInput { product_id: whey, qty: 1, ..Default::default() }], ..base.clone() };
        assert_eq!(create(&conn, &no_supplier, today(), NOW).unwrap_err().message, "error.supplier_required");
        let unknown = DocInput { lines: vec![LineInput { product_id: 999, qty: 1, ..Default::default() }], ..base };
        assert_eq!(create(&conn, &unknown, today(), NOW).unwrap_err().message, "error.product_unknown");
        // A product with movements can no longer be deleted.
        receipt(&conn, supplier, "2026-12-15", &[(whey, 1, 100)]);
        assert_eq!(catalog::product_delete(&conn, whey, NOW).unwrap_err().message, "error.product_has_movements");
    }
}
