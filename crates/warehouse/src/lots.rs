//! Lots and expiry dates.
//!
//! * A receipt line with a lot code or an expiry date creates a lot.
//! * Units leave lots oldest expiry first (lots without a date last) on
//!   sales, returns to the supplier, adjustments and counts; an adjustment
//!   "caducado" names the lot it takes from.
//! * A partial return of a sale gives the units back to the lots the sale
//!   took them from; a cancellation reverses every lot movement of the
//!   document, and a cancelled receipt empties the lots it created.
//!
//! Stock without a lot (received before lots were used, or without a date)
//! is simply not tracked by lot; the stock of the product never depends on
//! lots.

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::db::docs::DocInput;
use crate::web::ApiError;

type Result<T> = std::result::Result<T, ApiError>;

struct StoredLine {
    id: i64,
    product_id: i64,
    qty: i64,
    lot: String,
    expiry: Option<String>,
}

fn lines_of(conn: &Connection, doc_id: i64) -> rusqlite::Result<Vec<StoredLine>> {
    let mut stmt = conn.prepare(
        "SELECT id, product_id, qty, lot, expiry FROM document_lines WHERE document_id = ?1 ORDER BY position, id",
    )?;
    let rows = stmt.query_map([doc_id], |r| {
        Ok(StoredLine { id: r.get(0)?, product_id: r.get(1)?, qty: r.get(2)?, lot: r.get(3)?, expiry: r.get(4)? })
    })?;
    rows.collect()
}

/// Take `units` of a product out of its lots, from `first` (a lot the
/// operator chose) and then oldest expiry first. Units beyond what the lots
/// hold are not tracked.
fn take(conn: &Connection, product_id: i64, line_id: i64, units: i64, first: Option<i64>) -> rusqlite::Result<()> {
    let mut left = units;
    let mut order: Vec<(i64, i64)> = Vec::new();
    if let Some(lot) = first {
        let row: Option<i64> = conn
            .query_row("SELECT qty_left FROM v_lots WHERE id = ?1 AND product_id = ?2", params![lot, product_id], |r| r.get(0))
            .ok();
        if let Some(qty_left) = row {
            order.push((lot, qty_left));
        }
    }
    let mut stmt = conn.prepare(
        "SELECT id, qty_left FROM v_lots WHERE product_id = ?1 AND qty_left > 0
         ORDER BY expiry IS NULL, expiry, id",
    )?;
    for row in stmt.query_map([product_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        let (id, qty_left) = row?;
        if Some(id) != first {
            order.push((id, qty_left));
        }
    }
    for (lot, qty_left) in order {
        if left <= 0 {
            break;
        }
        let units = left.min(qty_left);
        if units > 0 {
            conn.execute("INSERT INTO lot_moves(lot_id, line_id, qty) VALUES (?1, ?2, ?3)", params![lot, line_id, -units])?;
            left -= units;
        }
    }
    Ok(())
}

/// Give units of a partial return back to the lots the sale took them from.
fn give_back(conn: &Connection, sale_id: i64, product_id: i64, line_id: i64, units: i64) -> rusqlite::Result<()> {
    // Per lot: taken by the sale minus given back by earlier returns of it.
    let mut stmt = conn.prepare(
        "SELECT m.lot_id,
                -sum(CASE WHEN d.id = ?1 THEN m.qty ELSE 0 END) - sum(CASE WHEN d.source_id = ?1 THEN m.qty ELSE 0 END)
         FROM lot_moves m JOIN document_lines l ON l.id = m.line_id JOIN documents d ON d.id = l.document_id
         JOIN stock_lots s ON s.id = m.lot_id
         WHERE (d.id = ?1 OR d.source_id = ?1) AND l.product_id = ?2 AND l.id <> ?3
         GROUP BY m.lot_id ORDER BY s.expiry IS NULL DESC, s.expiry DESC, m.lot_id DESC",
    )?;
    let lots: Vec<(i64, i64)> = stmt
        .query_map(params![sale_id, product_id, line_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut left = units;
    for (lot, available) in lots {
        if left <= 0 {
            break;
        }
        let units = left.min(available);
        if units > 0 {
            conn.execute("INSERT INTO lot_moves(lot_id, line_id, qty) VALUES (?1, ?2, ?3)", params![lot, line_id, units])?;
            left -= units;
        }
    }
    Ok(())
}

/// Lot movements of a new (or replaced) document.
pub fn after_create(conn: &Connection, doc_id: i64, kind: &str, input: &DocInput) -> Result<()> {
    let lines = lines_of(conn, doc_id)?;
    for (index, line) in lines.iter().enumerate() {
        match kind {
            "receipt" if line.qty > 0 && (!line.lot.is_empty() || line.expiry.is_some()) => {
                conn.execute(
                    "INSERT INTO stock_lots(product_id, lot, expiry, qty_in, receipt_line_id) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![line.product_id, line.lot, line.expiry, line.qty, line.id],
                )?;
            }
            "return_sale" => {
                if let Some(sale) = input.source_id {
                    give_back(conn, sale, line.product_id, line.id, line.qty)?;
                }
            }
            "sale" | "return_supplier" | "adjustment" | "count" if line.qty < 0 => {
                let chosen = input.lines.get(index).and_then(|l| l.lot_id);
                take(conn, line.product_id, line.id, -line.qty, chosen)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Before a same-day edit replaces the lines: their lots and lot movements
/// go with them (foreign keys cascade), so nothing to do.
pub fn before_replace(_conn: &Connection, _doc_id: i64) -> Result<()> {
    Ok(())
}

/// A cancellation: every lot movement of the original is reversed on the
/// matching line of the reversal, and lots the original created are emptied.
pub fn after_cancel(conn: &Connection, doc_id: i64, reversal_id: i64) -> Result<()> {
    let original = lines_of(conn, doc_id)?;
    let reversal = lines_of(conn, reversal_id)?;
    for (old, new) in original.iter().zip(reversal.iter()) {
        conn.execute(
            "INSERT INTO lot_moves(lot_id, line_id, qty) SELECT lot_id, ?1, -qty FROM lot_moves WHERE line_id = ?2",
            params![new.id, old.id],
        )?;
        conn.execute(
            "INSERT INTO lot_moves(lot_id, line_id, qty) SELECT id, ?1, -qty_in FROM stock_lots WHERE receipt_line_id = ?2",
            params![new.id, old.id],
        )?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Lot {
    pub id: i64,
    pub lot: String,
    pub expiry: Option<String>,
    pub qty_in: i64,
    pub qty_left: i64,
}

/// Lots of a product that still hold units, oldest expiry first.
pub fn of_product(conn: &Connection, product_id: i64) -> rusqlite::Result<Vec<Lot>> {
    let mut stmt = conn.prepare(
        "SELECT id, lot, expiry, qty_in, qty_left FROM v_lots WHERE product_id = ?1 AND qty_left > 0
         ORDER BY expiry IS NULL, expiry, id",
    )?;
    let rows = stmt.query_map([product_id], |r| {
        Ok(Lot { id: r.get(0)?, lot: r.get(1)?, expiry: r.get(2)?, qty_in: r.get(3)?, qty_left: r.get(4)? })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::docs::tests::{setup, today, NOW};
    use crate::db::docs::{self, LineInput};
    use crate::db::Db;

    fn receipt_with_lots(conn: &Connection, supplier: i64, product: i64, lots: &[(&str, &str, i64)]) -> docs::Saved {
        let input = DocInput {
            kind: "receipt".into(),
            date: "2026-12-01".into(),
            supplier_id: Some(supplier),
            lines: lots
                .iter()
                .map(|&(lot, expiry, qty)| LineInput {
                    product_id: product,
                    qty,
                    unit_cost_cents: Some(100),
                    lot: lot.into(),
                    expiry: if expiry.is_empty() { None } else { Some(expiry.into()) },
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        docs::create(conn, &input, today(), NOW).unwrap()
    }

    fn sell(conn: &Connection, product: i64, qty: i64) -> docs::Saved {
        let input = DocInput {
            kind: "sale".into(),
            date: "2026-12-15".into(),
            payment: "cash".into(),
            lines: vec![LineInput { product_id: product, qty, ..Default::default() }],
            ..Default::default()
        };
        docs::create(conn, &input, today(), NOW).unwrap()
    }

    fn left(conn: &Connection, product: i64) -> Vec<(String, i64)> {
        of_product(conn, product).unwrap().into_iter().map(|l| (l.lot, l.qty_left)).collect()
    }

    #[test]
    fn sales_take_the_oldest_expiry_first() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, _, bar) = setup(&conn);
        receipt_with_lots(&conn, supplier, bar, &[("L-MAR", "2027-03-31", 10), ("L-ENE", "2027-01-31", 5), ("", "", 4)]);
        assert_eq!(left(&conn, bar), vec![("L-ENE".into(), 5), ("L-MAR".into(), 10)], "a line without lot or date makes no lot");
        sell(&conn, bar, 7);
        assert_eq!(left(&conn, bar), vec![("L-MAR".into(), 8)]);
        // Expiring within 60 days of 15/12/2026: nothing (March); within 120: 8.
        let soon = crate::stock::expiring_units(&conn, today(), 60).unwrap();
        assert_eq!(soon.get(&bar), None);
        let later = crate::stock::expiring_units(&conn, today(), 120).unwrap();
        assert_eq!(later.get(&bar), Some(&8));
    }

    #[test]
    fn an_expired_adjustment_takes_from_the_chosen_lot_and_cancellations_undo_lots() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, _, bar) = setup(&conn);
        receipt_with_lots(&conn, supplier, bar, &[("A", "2027-01-31", 5), ("B", "2027-06-30", 5)]);
        let lot_b = of_product(&conn, bar).unwrap()[1].id;
        let input = DocInput {
            kind: "adjustment".into(),
            date: "2026-12-15".into(),
            reason: "caducado".into(),
            lines: vec![LineInput { product_id: bar, qty: -2, lot_id: Some(lot_b), ..Default::default() }],
            ..Default::default()
        };
        let adj = docs::create(&conn, &input, today(), NOW).unwrap();
        assert_eq!(left(&conn, bar), vec![("A".into(), 5), ("B".into(), 3)]);
        docs::cancel(&conn, adj.id, "Error", today(), NOW).unwrap();
        assert_eq!(left(&conn, bar), vec![("A".into(), 5), ("B".into(), 5)]);
        // A sale and its cancellation leave the lots as they were.
        let sale = sell(&conn, bar, 6);
        assert_eq!(left(&conn, bar), vec![("B".into(), 4)]);
        docs::cancel(&conn, sale.id, "Error", today(), NOW).unwrap();
        assert_eq!(left(&conn, bar), vec![("A".into(), 5), ("B".into(), 5)]);
    }

    #[test]
    fn partial_returns_go_back_to_their_lots_and_cancelled_receipts_empty_them() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, _, bar) = setup(&conn);
        let receipt = receipt_with_lots(&conn, supplier, bar, &[("A", "2027-01-31", 3), ("B", "2027-06-30", 5)]);
        let sale = sell(&conn, bar, 5);
        assert_eq!(left(&conn, bar), vec![("B".into(), 3)]);
        let line = docs::returnable(&conn, sale.id).unwrap()[0].line_id;
        docs::return_sale(&conn, sale.id, &[(line, 1)], "Abierto", today(), NOW).unwrap();
        // The unit goes back to the later lot the sale took from last (B).
        assert_eq!(left(&conn, bar), vec![("B".into(), 4)]);
        docs::return_sale(&conn, sale.id, &[(line, 3)], "Resto", today(), NOW).unwrap();
        assert_eq!(left(&conn, bar), vec![("A".into(), 2), ("B".into(), 5)]);
        // Cancelling the receipt empties its lots.
        docs::cancel(&conn, receipt.id, "Duplicado", today(), NOW).unwrap();
        assert!(left(&conn, bar).is_empty());
    }
}
