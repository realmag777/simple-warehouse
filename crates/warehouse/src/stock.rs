//! Stock as the ledger gives it (`document_lines` of every document except
//! orders) and the average cost.
//!
//! The average cost moves only with purchases: on every receipt line
//! `avg = (stock_before × avg_before + qty × unit_cost) / (stock_before + qty)`
//! with a negative `stock_before` counted as 0. Returns to the supplier and
//! correcting receipts use the same formula with a negative quantity, so the
//! stock keeps its value. Sales, adjustments and counts take stock out (or
//! in) at the average cost of the moment, which their lines store: margins
//! of the past never change. The current average is the result of replaying
//! the product's purchases in date order, so a same-day edit of a receipt
//! gives the same average as if it had been typed right the first time.

use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};

use crate::db::catalog::{self, Product};

/// The new average after a purchase line (`qty` may be negative for a
/// return or a correction). Half a cent rounds away from zero.
pub fn apply_purchase(stock_before: i64, avg_before: i64, qty: i64, unit_cost: i64) -> i64 {
    let base = stock_before.max(0);
    let after = base + qty;
    if after <= 0 {
        // Nothing left to value: keep the last average (a later receipt sets it).
        return if qty > 0 { unit_cost } else { avg_before };
    }
    let value = base as i128 * avg_before as i128 + qty as i128 * unit_cost as i128;
    let avg = (value * 2 + after as i128).div_euclid(after as i128 * 2);
    avg.max(0) as i64
}

/// Replay the purchases of a product and store its average cost. Without
/// any purchase the average follows the purchase price typed on the card.
pub fn recompute_avg(conn: &Connection, product_id: i64) -> rusqlite::Result<i64> {
    let mut stmt = conn.prepare(
        "SELECT d.kind, l.qty, l.unit_cost_cents FROM document_lines l JOIN documents d ON d.id = l.document_id
         WHERE l.product_id = ?1 AND d.kind <> 'order' ORDER BY d.date, d.id, l.id",
    )?;
    let mut rows = stmt.query([product_id])?;
    let mut stock = 0i64;
    let mut avg: Option<i64> = None;
    while let Some(row) = rows.next()? {
        let kind: String = row.get(0)?;
        let qty: i64 = row.get(1)?;
        let cost: i64 = row.get(2)?;
        if kind == "receipt" || kind == "return_supplier" {
            avg = Some(apply_purchase(stock, avg.unwrap_or(cost), qty, cost));
        }
        stock += qty;
    }
    let avg = match avg {
        Some(avg) => avg,
        None => conn.query_row("SELECT cost_cents FROM products WHERE id = ?1", [product_id], |r| r.get(0))?,
    };
    conn.execute("UPDATE products SET avg_cost_cents = ?1 WHERE id = ?2", params![avg, product_id])?;
    Ok(avg)
}

/// Stock of one product now.
pub fn stock_of(conn: &Connection, product_id: i64) -> rusqlite::Result<i64> {
    conn.query_row("SELECT stock FROM v_stock WHERE product_id = ?1", [product_id], |r| r.get(0))
}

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
    /// Units in lots expiring within the "caducan pronto" days.
    pub expiring: i64,
    /// Active, has stock and no sale within the "sin movimiento" days.
    pub idle: bool,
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

/// Stock, value and dates per product.
pub fn levels(conn: &Connection) -> rusqlite::Result<HashMap<i64, (i64, i64, Option<String>, Option<String>)>> {
    let mut stmt = conn.prepare("SELECT product_id, stock, value_cents, last_move, last_sale FROM v_stock")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))))?;
    rows.collect()
}

/// Units per product in lots that expire within `days` (none before stage 4).
pub fn expiring_units(conn: &Connection, today: NaiveDate, days: i64) -> rusqlite::Result<HashMap<i64, i64>> {
    let lots: bool = conn.query_row(
        "SELECT count(*) > 0 FROM sqlite_master WHERE type = 'view' AND name = 'v_lots'",
        [],
        |r| r.get(0),
    )?;
    if !lots {
        return Ok(HashMap::new());
    }
    let until = (today + chrono::Duration::days(days)).to_string();
    let mut stmt = conn.prepare(
        "SELECT product_id, sum(qty_left) FROM v_lots WHERE qty_left > 0 AND expiry IS NOT NULL AND expiry <= ?1 GROUP BY product_id",
    )?;
    let rows = stmt.query_map([until], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

pub fn product_list(conn: &Connection, today: NaiveDate) -> rusqlite::Result<Vec<ListItem>> {
    let rules = crate::config::stock(conn)?;
    let levels = levels(conn)?;
    let expiring = expiring_units(conn, today, rules.expiring_days)?;
    let idle_since = (today - chrono::Duration::days(rules.idle_days)).to_string();
    Ok(catalog::products(conn)?
        .into_iter()
        .map(|p| {
            let (stock, value, last_move, last_sale) = levels.get(&p.id).cloned().unwrap_or((0, 0, None, None));
            let level = level(p.data.active, stock, p.data.min_stock);
            // Not selling: stock on the shelf and no sale for the idle days
            // (a product that never sold counts from its first movement).
            let idle = p.data.active
                && stock > 0
                && match (&last_sale, &last_move) {
                    (Some(sale), _) => sale.as_str() < idle_since.as_str(),
                    (None, Some(first)) => first.as_str() < idle_since.as_str(),
                    _ => false,
                };
            ListItem {
                expiring: expiring.get(&p.id).copied().unwrap_or(0),
                product: p,
                stock,
                stock_value_cents: value,
                level,
                last_move,
                last_sale,
                idle,
            }
        })
        .collect())
}

/// Stock, value and movements of one product, newest first, with the stock
/// after each movement.
pub fn product_card(conn: &Connection, id: i64, _today: NaiveDate) -> rusqlite::Result<Value> {
    let mut stmt = conn.prepare(
        "SELECT d.id, d.kind, d.year, d.number, d.date, l.qty, l.unit_cost_cents, l.unit_price_cents,
                coalesce(s.name, ''), d.customer, d.reason, d.cancelled_by IS NOT NULL OR d.cancels IS NOT NULL, d.status
         FROM document_lines l JOIN documents d ON d.id = l.document_id LEFT JOIN suppliers s ON s.id = d.supplier_id
         WHERE l.product_id = ?1 ORDER BY d.date, d.id, l.id",
    )?;
    let sales = crate::config::sales(conn)?;
    let mut stock = 0i64;
    let mut moves = Vec::new();
    let mut rows = stmt.query([id])?;
    while let Some(r) = rows.next()? {
        let kind: String = r.get(1)?;
        let qty: i64 = r.get(5)?;
        let counted = kind != "order";
        if counted {
            stock += qty;
        }
        let unit: i64 = if kind == "sale" || kind == "return_sale" { r.get(7)? } else { r.get(6)? };
        let party: String = match kind.as_str() {
            "receipt" | "return_supplier" | "order" => r.get(8)?,
            "sale" | "return_sale" => r.get(9)?,
            _ => r.get(10)?,
        };
        moves.push(json!({
            "document_id": r.get::<_, i64>(0)?,
            "kind": kind,
            "number": crate::db::docs::display_number(&kind, r.get(2)?, r.get(3)?, &sales.prefix),
            "date": r.get::<_, String>(4)?,
            "qty": qty,
            "unit_cents": unit,
            "party": party,
            "cancelled": r.get::<_, bool>(11)?,
            "after": if counted { Some(stock) } else { None },
            "status": r.get::<_, String>(12)?,
        }));
    }
    moves.reverse();
    moves.truncate(400);
    let avg: i64 = conn.query_row("SELECT avg_cost_cents FROM products WHERE id = ?1", [id], |r| r.get(0))?;
    let lots = crate::lots::of_product(conn, id)?;
    Ok(json!({ "stock": stock, "value_cents": stock.max(0) * avg, "moves": moves, "lots": lots }))
}

/// Receipts of a supplier (newest first) and money spent per month (last 12)
/// and per year.
pub fn supplier_purchases(conn: &Connection, id: i64, today: NaiveDate) -> rusqlite::Result<Value> {
    let mut stmt = conn.prepare(
        "SELECT id, year, number, date, supplier_doc, total_cents, cancelled_by IS NOT NULL OR cancels IS NOT NULL
         FROM documents WHERE supplier_id = ?1 AND kind = 'receipt' ORDER BY date DESC, id DESC LIMIT 60",
    )?;
    let receipts: Vec<Value> = stmt
        .query_map([id], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "number": crate::db::docs::display_number("receipt", r.get(1)?, r.get(2)?, ""),
                "date": r.get::<_, String>(3)?,
                "supplier_doc": r.get::<_, String>(4)?,
                "total_cents": r.get::<_, i64>(5)?,
                "cancelled": r.get::<_, bool>(6)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    // Money spent: receipts minus returns to the supplier.
    let spent_sql = "SELECT substr(date, 1, 7), sum(CASE kind WHEN 'receipt' THEN total_cents ELSE -total_cents END)
                     FROM documents WHERE supplier_id = ?1 AND kind IN ('receipt', 'return_supplier') GROUP BY 1";
    let by_month: HashMap<String, i64> = conn
        .prepare(spent_sql)?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut months = Vec::new();
    let first = today.with_day(1).unwrap_or(today);
    for back in (0..12).rev() {
        let month = first - chrono::Months::new(back);
        let key = format!("{:04}-{:02}", month.year(), month.month());
        months.push(json!({ "month": key, "label": format!("{:02}", month.month()), "total_cents": by_month.get(&key).copied().unwrap_or(0) }));
    }
    let mut years: HashMap<String, i64> = HashMap::new();
    for (month, total) in &by_month {
        *years.entry(month[..4].to_string()).or_default() += total;
    }
    let mut years: Vec<(String, i64)> = years.into_iter().collect();
    years.sort_by(|a, b| b.0.cmp(&a.0));
    let years: Vec<Value> = years.into_iter().take(3).map(|(y, t)| json!({ "year": y, "total_cents": t })).collect();
    Ok(json!({ "receipts": receipts, "months": months, "years": years }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn average_cost_follows_the_formula_of_the_spec() {
        // 10 at 2,00 then 10 at 3,00 -> 2,50
        let avg = apply_purchase(0, 0, 10, 200);
        assert_eq!(avg, 200);
        assert_eq!(apply_purchase(10, avg, 10, 300), 250);
        // A negative stock before counts as 0: the new cost is the average.
        assert_eq!(apply_purchase(-4, 999, 6, 300), 300);
        // Rounding half away from zero: (1×100 + 2×101) / 3 = 100,67 -> 101
        assert_eq!(apply_purchase(1, 100, 2, 101), 101);
        // A return of 5 at 3,00 out of 20 at 2,50 leaves 15 at 2,33.
        assert_eq!(apply_purchase(20, 250, -5, 300), 233);
        // Returning everything keeps the last average.
        assert_eq!(apply_purchase(5, 250, -5, 300), 250);
    }

    #[test]
    fn levels_follow_the_minimum() {
        assert_eq!(level(true, 5, 3), "ok");
        assert_eq!(level(true, 3, 3), "low");
        assert_eq!(level(true, 0, 3), "out");
        assert_eq!(level(true, -2, 0), "out");
        assert_eq!(level(false, 10, 3), "off");
    }
}

// ------------------------------------------------------- orders (Pedir)

/// One line of the order proposal: a product at or under its minimum.
#[derive(Debug, Serialize)]
pub struct ProposalLine {
    pub product_id: i64,
    pub name: String,
    pub variant: String,
    pub sku: String,
    pub stock: i64,
    pub min_stock: i64,
    /// Order up to this: the product's own target, or minimum × 2.
    pub target: i64,
    pub qty: i64,
    pub cost_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct ProposalGroup {
    pub supplier_id: Option<i64>,
    pub supplier: Option<String>,
    pub lines: Vec<ProposalLine>,
}

/// Everything active at or under its minimum stock, per default supplier,
/// with the quantity that brings it up to its target. Products already in an
/// open order of that supplier are left out (they are on their way).
pub fn order_proposal(conn: &Connection) -> rusqlite::Result<Vec<ProposalGroup>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, p.variant, p.sku, v.stock, p.min_stock, p.target_stock, p.cost_cents, p.supplier_id, s.name
         FROM products p JOIN v_stock v ON v.product_id = p.id LEFT JOIN suppliers s ON s.id = p.supplier_id
         WHERE p.active = 1 AND v.stock <= p.min_stock
           AND NOT EXISTS (SELECT 1 FROM document_lines l JOIN documents d ON d.id = l.document_id
                           WHERE d.kind = 'order' AND d.status = 'open' AND l.product_id = p.id)
         ORDER BY s.name IS NULL, s.name COLLATE NOCASE, p.name COLLATE NOCASE, p.variant",
    )?;
    let mut groups: Vec<ProposalGroup> = Vec::new();
    let rows = stmt.query_map([], |r| {
        let stock: i64 = r.get(4)?;
        let min: i64 = r.get(5)?;
        let own: i64 = r.get(6)?;
        let target = if own > 0 { own } else { (min * 2).max(1) };
        Ok((
            r.get::<_, Option<i64>>(8)?,
            r.get::<_, Option<String>>(9)?,
            ProposalLine {
                product_id: r.get(0)?,
                name: r.get(1)?,
                variant: r.get(2)?,
                sku: r.get(3)?,
                stock,
                min_stock: min,
                target,
                qty: (target - stock.max(0)).max(1),
                cost_cents: r.get(7)?,
            },
        ))
    })?;
    for row in rows {
        let (supplier_id, supplier, line) = row?;
        match groups.last_mut() {
            Some(group) if group.supplier_id == supplier_id => group.lines.push(line),
            _ => groups.push(ProposalGroup { supplier_id, supplier, lines: vec![line] }),
        }
    }
    Ok(groups)
}

/// The stock recount of `--check-db`: products and documents, stock and
/// value from the ledger, products below zero, average costs that differ
/// from a replay of the purchases, lots that hold more than the stock.
pub fn recount_report(conn: &Connection, today: NaiveDate) -> rusqlite::Result<String> {
    let count = |sql: &str| -> rusqlite::Result<i64> { conn.query_row(sql, [], |r| r.get(0)) };
    let mut out = String::new();
    out.push_str(&format!("products: {} ({} active)\n", count("SELECT count(*) FROM products")?, count("SELECT count(*) FROM products WHERE active = 1")?));
    out.push_str(&format!("documents: {} (lines {})\n", count("SELECT count(*) FROM documents")?, count("SELECT count(*) FROM document_lines")?));
    let list = product_list(conn, today)?;
    let units: i64 = list.iter().map(|p| p.stock.max(0)).sum();
    let value: i64 = list.iter().map(|p| p.stock_value_cents).sum();
    // Plain text for any Notepad: "EUR", not the euro sign.
    out.push_str(&format!("stock: {units} units, value {} EUR at average cost\n", crate::fmt::money_plain(value, true)));
    let below: Vec<String> = list.iter().filter(|p| p.stock < 0).map(|p| format!("  {} {} {}: {}", p.product.data.sku, p.product.data.name, p.product.data.variant, p.stock)).collect();
    out.push_str(&format!("products below zero (fix with a count): {}\n", below.len()));
    for line in below {
        out.push_str(&line);
        out.push('\n');
    }
    // Average cost: what is stored against a replay (without writing).
    let mut drift = Vec::new();
    for p in &list {
        let stored = p.product.avg_cost_cents;
        let mut stmt = conn.prepare(
            "SELECT d.kind, l.qty, l.unit_cost_cents FROM document_lines l JOIN documents d ON d.id = l.document_id
             WHERE l.product_id = ?1 AND d.kind <> 'order' ORDER BY d.date, d.id, l.id",
        )?;
        let mut rows = stmt.query([p.product.id])?;
        let (mut s, mut avg) = (0i64, None::<i64>);
        while let Some(r) = rows.next()? {
            let kind: String = r.get(0)?;
            let qty: i64 = r.get(1)?;
            let cost: i64 = r.get(2)?;
            if kind == "receipt" || kind == "return_supplier" {
                avg = Some(apply_purchase(s, avg.unwrap_or(cost), qty, cost));
            }
            s += qty;
        }
        if let Some(avg) = avg {
            if avg != stored {
                drift.push(format!("  {} {}: stored {} replay {}", p.product.data.sku, p.product.data.name, stored, avg));
            }
        }
    }
    out.push_str(&format!("average costs that differ from a replay: {}\n", drift.len()));
    for line in drift {
        out.push_str(&line);
        out.push('\n');
    }
    let lots_over: i64 = count(
        "SELECT count(*) FROM (SELECT l.product_id, sum(l.qty_left) AS lots, v.stock FROM v_lots l JOIN v_stock v ON v.product_id = l.product_id
         WHERE l.qty_left > 0 GROUP BY l.product_id HAVING lots > max(v.stock, 0))",
    )?;
    out.push_str(&format!("products whose lots hold more than the stock: {lots_over}\n"));
    Ok(out)
}
