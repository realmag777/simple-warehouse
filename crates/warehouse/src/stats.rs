//! Figures of the top bar and the statistics pane.

use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;

use crate::db::docs;

/// The five figures of the top bar.
#[derive(Debug, Serialize, PartialEq)]
pub struct Figures {
    pub sales_today_cents: i64,
    pub sales_month_cents: i64,
    pub margin_month_cents: i64,
    pub stock_value_cents: i64,
    /// Active products at or under their minimum stock (chip "Stock bajo").
    pub low_stock: i64,
}

pub fn figures(conn: &Connection, today: NaiveDate) -> rusqlite::Result<Figures> {
    let day = today.to_string();
    let month_start = today.with_day(1).unwrap_or(today).to_string();
    let (sales_today, _) = docs::sales_between(conn, &day, &day)?;
    let (sales_month, margin_month) = docs::sales_between(conn, &month_start, &day)?;
    let stock_value: i64 = conn.query_row("SELECT coalesce(sum(value_cents), 0) FROM v_stock", [], |r| r.get(0))?;
    let low_stock: i64 = conn.query_row(
        "SELECT count(*) FROM products p JOIN v_stock v ON v.product_id = p.id WHERE p.active = 1 AND v.stock <= p.min_stock",
        [],
        |r| r.get(0),
    )?;
    Ok(Figures {
        sales_today_cents: sales_today,
        sales_month_cents: sales_month,
        margin_month_cents: margin_month,
        stock_value_cents: stock_value,
        low_stock,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::docs::tests::{receipt, setup, today, NOW};
    use crate::db::docs::{create, DocInput, LineInput};

    #[test]
    fn figures_add_up_with_the_documents() {
        let db = crate::db::Db::memory();
        let conn = db.lock();
        let (supplier, whey, bar) = setup(&conn);
        receipt(&conn, supplier, "2026-12-01", &[(whey, 3, 2000), (bar, 10, 100)]);
        let sale = DocInput {
            kind: "sale".into(),
            date: "2026-12-15".into(),
            payment: "cash".into(),
            lines: vec![LineInput { product_id: whey, qty: 2, ..Default::default() }],
            ..Default::default()
        };
        create(&conn, &sale, today(), NOW).unwrap();
        let f = figures(&conn, today()).unwrap();
        assert_eq!(f.sales_today_cents, 7980);
        assert_eq!(f.sales_month_cents, 7980);
        assert_eq!(f.margin_month_cents, 7980 - 4000);
        // 1 whey at 20,00 + 10 bars at 1,00
        assert_eq!(f.stock_value_cents, 2000 + 1000);
        // Whey: 1 left with minimum 2 -> low; bars: minimum 0, 10 left -> fine.
        assert_eq!(f.low_stock, 1);
    }
}
