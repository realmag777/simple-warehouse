//! Reports of the statistics pane. Every figure comes from the ledger
//! (`document_lines`), so the reports, the cards and the top bar agree.
//!
//! Money of a sale line: units × price − discount (a return line counts
//! negative); its margin is that money minus units × the cost stored on the
//! line.

use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::i18n::Dict;
use crate::{fmt, stock};

/// Money of a sale or return line in SQL (`l` = document_lines).
const REVENUE: &str = "(CASE WHEN l.qty < 0 THEN -l.qty * l.unit_price_cents - l.discount_cents
                             ELSE -(l.qty * l.unit_price_cents - l.discount_cents) END)";
/// Its margin: the money plus qty × cost (qty is negative on a sale).
const MARGIN: &str = "((CASE WHEN l.qty < 0 THEN -l.qty * l.unit_price_cents - l.discount_cents
                             ELSE -(l.qty * l.unit_price_cents - l.discount_cents) END) + l.qty * l.unit_cost_cents)";

/// A report as a table: what the screen, the CSV and the PDF show.
#[derive(Debug, Serialize)]
pub struct Table {
    pub title: String,
    pub columns: Vec<(String, bool)>,
    pub rows: Vec<Vec<String>>,
}

fn months_back(today: NaiveDate, count: u32) -> Vec<NaiveDate> {
    let first = today.with_day(1).unwrap_or(today);
    (0..count).rev().map(|back| first - chrono::Months::new(back)).collect()
}

fn month_key(d: NaiveDate) -> String {
    format!("{:04}-{:02}", d.year(), d.month())
}

#[derive(Debug, Serialize, Clone)]
pub struct Month {
    pub month: String,
    pub sales_cents: i64,
    pub margin_cents: i64,
    pub purchases_cents: i64,
    /// Value of the stock at the end of the month (today for this month).
    pub stock_value_cents: i64,
    pub units: i64,
}

/// The last `count` months: sales, margin, purchases and the stock value at
/// each month's end.
pub fn monthly(conn: &Connection, today: NaiveDate, count: u32) -> rusqlite::Result<Vec<Month>> {
    let months = months_back(today, count);
    let from = months.first().copied().unwrap_or(today).to_string();
    let to = today.to_string();
    let mut sales: HashMap<String, (i64, i64, i64)> = HashMap::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT substr(d.date, 1, 7), sum({REVENUE}), sum({MARGIN}), sum(-l.qty)
         FROM document_lines l JOIN documents d ON d.id = l.document_id
         WHERE d.kind IN ('sale', 'return_sale') AND d.date BETWEEN ?1 AND ?2 GROUP BY 1"
    ))?;
    for row in stmt.query_map(params![from, to], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))? {
        let (month, values) = row?;
        sales.insert(month, values);
    }
    let mut purchases: HashMap<String, i64> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT substr(date, 1, 7), sum(CASE kind WHEN 'receipt' THEN total_cents ELSE -total_cents END)
         FROM documents WHERE kind IN ('receipt', 'return_supplier') AND date BETWEEN ?1 AND ?2 GROUP BY 1",
    )?;
    for row in stmt.query_map(params![from, to], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))? {
        let (month, value) = row?;
        purchases.insert(month, value);
    }
    let ends: Vec<NaiveDate> = months
        .iter()
        .map(|m| {
            let next = *m + chrono::Months::new(1);
            (next - chrono::Duration::days(1)).min(today)
        })
        .collect();
    let values = stock_values_at(conn, &ends)?;
    Ok(months
        .iter()
        .zip(values)
        .map(|(m, value)| {
            let key = month_key(*m);
            let (s, g, u) = sales.get(&key).copied().unwrap_or((0, 0, 0));
            Month {
                month: key.clone(),
                sales_cents: s,
                margin_cents: g,
                purchases_cents: purchases.get(&key).copied().unwrap_or(0),
                stock_value_cents: value,
                units: u,
            }
        })
        .collect())
}

/// Value of the stock (units × average cost of that moment) at the end of
/// each given day, replaying the ledger: no snapshots to miss when the
/// computer was off.
pub fn stock_values_at(conn: &Connection, days: &[NaiveDate]) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT d.date, d.kind, l.product_id, l.qty, l.unit_cost_cents FROM document_lines l JOIN documents d ON d.id = l.document_id
         WHERE d.kind <> 'order' ORDER BY d.date, d.id, l.id",
    )?;
    let typed: HashMap<i64, i64> = conn
        .prepare("SELECT id, cost_cents FROM products")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut state: HashMap<i64, (i64, Option<i64>)> = HashMap::new();
    let value = |state: &HashMap<i64, (i64, Option<i64>)>| -> i64 {
        state.iter().map(|(id, (s, avg))| s.max(&0) * avg.unwrap_or_else(|| typed.get(id).copied().unwrap_or(0))).sum()
    };
    let mut out = vec![0i64; days.len()];
    let mut next = 0usize;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let date: String = r.get(0)?;
        while next < days.len() && date.as_str() > days[next].to_string().as_str() {
            out[next] = value(&state);
            next += 1;
        }
        let kind: String = r.get(1)?;
        let product: i64 = r.get(2)?;
        let qty: i64 = r.get(3)?;
        let cost: i64 = r.get(4)?;
        let entry = state.entry(product).or_insert((0, None));
        if kind == "receipt" || kind == "return_supplier" {
            entry.1 = Some(stock::apply_purchase(entry.0, entry.1.unwrap_or(cost), qty, cost));
        }
        entry.0 += qty;
    }
    while next < days.len() {
        out[next] = value(&state);
        next += 1;
    }
    Ok(out)
}

#[derive(Debug, Serialize)]
pub struct Seller {
    pub product_id: i64,
    pub name: String,
    pub variant: String,
    pub category: Option<String>,
    pub units: i64,
    pub sales_cents: i64,
    pub margin_cents: i64,
}

/// Products sold in a period, best first by units or by margin.
pub fn best_sellers(conn: &Connection, from: &str, to: &str, by_margin: bool, limit: usize) -> rusqlite::Result<Vec<Seller>> {
    // Columns: 5 units, 6 money, 7 margin.
    let order = if by_margin { "7 DESC, 5 DESC" } else { "5 DESC, 7 DESC" };
    let mut stmt = conn.prepare(&format!(
        "SELECT p.id, p.name, p.variant, c.name, sum(-l.qty), sum({REVENUE}), sum({MARGIN})
         FROM document_lines l JOIN documents d ON d.id = l.document_id JOIN products p ON p.id = l.product_id
         LEFT JOIN categories c ON c.id = p.category_id
         WHERE d.kind IN ('sale', 'return_sale') AND d.date BETWEEN ?1 AND ?2
         GROUP BY p.id HAVING sum(-l.qty) <> 0 ORDER BY {order} LIMIT ?3"
    ))?;
    let rows = stmt.query_map(params![from, to, limit as i64], |r| {
        Ok(Seller {
            product_id: r.get(0)?,
            name: r.get(1)?,
            variant: r.get(2)?,
            category: r.get(3)?,
            units: r.get(4)?,
            sales_cents: r.get(5)?,
            margin_cents: r.get(6)?,
        })
    })?;
    rows.collect()
}

#[derive(Debug, Serialize)]
pub struct Group {
    pub key: String,
    pub count: i64,
    pub units: i64,
    pub sales_cents: i64,
    pub margin_cents: i64,
}

/// Sales of a period per category (products without one under "").
pub fn by_category(conn: &Connection, from: &str, to: &str) -> rusqlite::Result<Vec<Group>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT coalesce(c.name, ''), count(DISTINCT d.id), sum(-l.qty), sum({REVENUE}), sum({MARGIN})
         FROM document_lines l JOIN documents d ON d.id = l.document_id JOIN products p ON p.id = l.product_id
         LEFT JOIN categories c ON c.id = p.category_id
         WHERE d.kind IN ('sale', 'return_sale') AND d.date BETWEEN ?1 AND ?2
         GROUP BY 1 ORDER BY 4 DESC"
    ))?;
    let rows = stmt.query_map(params![from, to], |r| {
        Ok(Group { key: r.get(0)?, count: r.get(1)?, units: r.get(2)?, sales_cents: r.get(3)?, margin_cents: r.get(4)? })
    })?;
    rows.collect()
}

/// Sales of a period per payment method (returns subtract).
pub fn by_payment(conn: &Connection, from: &str, to: &str) -> rusqlite::Result<Vec<Group>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT d.payment, 0, sum(-l.qty), sum({REVENUE}), sum({MARGIN})
         FROM document_lines l JOIN documents d ON d.id = l.document_id
         WHERE d.kind IN ('sale', 'return_sale') AND d.date BETWEEN ?1 AND ?2
         GROUP BY 1 ORDER BY 4 DESC"
    ))?;
    let mut groups: Vec<Group> = stmt
        .query_map(params![from, to], |r| {
            Ok(Group { key: r.get(0)?, count: 0, units: r.get(2)?, sales_cents: r.get(3)?, margin_cents: r.get(4)? })
        })?
        .collect::<rusqlite::Result<_>>()?;
    // Number of sales notes per method.
    for g in &mut groups {
        g.count = conn.query_row(
            "SELECT count(*) FROM documents WHERE kind = 'sale' AND payment = ?1 AND date BETWEEN ?2 AND ?3",
            params![g.key, from, to],
            |r| r.get(0),
        )?;
    }
    Ok(groups)
}

/// Money spent per supplier in a period (receipts minus returns to them).
pub fn purchases_by_supplier(conn: &Connection, from: &str, to: &str) -> rusqlite::Result<Vec<Group>> {
    let mut stmt = conn.prepare(
        "SELECT coalesce(s.name, ''), sum(CASE d.kind WHEN 'receipt' THEN 1 ELSE 0 END),
                sum(CASE d.kind WHEN 'receipt' THEN d.total_cents ELSE -d.total_cents END)
         FROM documents d LEFT JOIN suppliers s ON s.id = d.supplier_id
         WHERE d.kind IN ('receipt', 'return_supplier') AND d.date BETWEEN ?1 AND ?2
         GROUP BY d.supplier_id ORDER BY 3 DESC",
    )?;
    let rows = stmt.query_map(params![from, to], |r| {
        Ok(Group { key: r.get(0)?, count: r.get(1)?, units: 0, sales_cents: r.get(2)?, margin_cents: 0 })
    })?;
    rows.collect()
}

/// Caja del día: sales, returns and net per payment method; the cash that
/// should be in the till is the net of cash.
#[derive(Debug, Serialize)]
pub struct CashDay {
    pub date: String,
    pub methods: Vec<CashLine>,
    pub sales: i64,
    pub returns: i64,
    pub total_cents: i64,
    pub cash_cents: i64,
    pub discounts_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct CashLine {
    pub payment: String,
    pub sales: i64,
    pub sales_cents: i64,
    pub returns_cents: i64,
    pub net_cents: i64,
}

pub fn cash_day(conn: &Connection, date: &str) -> rusqlite::Result<CashDay> {
    let mut stmt = conn.prepare(
        "SELECT payment, sum(CASE kind WHEN 'sale' THEN 1 ELSE 0 END),
                sum(CASE kind WHEN 'sale' THEN total_cents ELSE 0 END),
                sum(CASE kind WHEN 'return_sale' THEN -total_cents ELSE 0 END),
                sum(total_cents), sum(CASE kind WHEN 'sale' THEN discount_cents ELSE 0 END)
         FROM documents WHERE kind IN ('sale', 'return_sale') AND date = ?1 GROUP BY payment ORDER BY payment",
    )?;
    let mut methods = Vec::new();
    let mut discounts = 0;
    for row in stmt.query_map([date], |r| {
        Ok((
            CashLine { payment: r.get(0)?, sales: r.get(1)?, sales_cents: r.get(2)?, returns_cents: r.get(3)?, net_cents: r.get(4)? },
            r.get::<_, i64>(5)?,
        ))
    })? {
        let (line, discount) = row?;
        discounts += discount;
        methods.push(line);
    }
    // Line discounts too, for the total of the day.
    let line_discounts: i64 = conn.query_row(
        "SELECT coalesce(sum(l.discount_cents), 0) FROM document_lines l JOIN documents d ON d.id = l.document_id
         WHERE d.kind = 'sale' AND d.date = ?1",
        [date],
        |r| r.get(0),
    )?;
    let returns: i64 = conn.query_row("SELECT count(*) FROM documents WHERE kind = 'return_sale' AND date = ?1", [date], |r| r.get(0))?;
    Ok(CashDay {
        date: date.to_string(),
        sales: methods.iter().map(|m| m.sales).sum(),
        returns,
        total_cents: methods.iter().map(|m| m.net_cents).sum(),
        cash_cents: methods.iter().filter(|m| m.payment == "cash").map(|m| m.net_cents).sum(),
        discounts_cents: line_discounts.max(discounts),
        methods,
    })
}

// ------------------------------------------------------- tables for export

/// One of the reports of the statistics pane as a printable table.
pub fn table(conn: &Connection, dict: &Dict, name: &str, from: &str, to: &str, today: NaiveDate) -> rusqlite::Result<Option<Table>> {
    let money = |c: i64| fmt::money_plain(c, true);
    let col = |key: &str, right: bool| (dict.t(key), right);
    let period = format!("{} – {}", fmt::date(from), fmt::date(to));
    let product = |name: &str, variant: &str| if variant.is_empty() { name.to_string() } else { format!("{name} · {variant}") };
    let t = match name {
        "monthly" => Table {
            title: dict.t("stats.monthly"),
            columns: vec![col("stats.month", false), col("stats.sales", true), col("stats.margin", true), col("stats.purchases", true), col("stats.stock_value", true)],
            rows: monthly(conn, today, 12)?
                .into_iter()
                .map(|m| vec![m.month, money(m.sales_cents), money(m.margin_cents), money(m.purchases_cents), money(m.stock_value_cents)])
                .collect(),
        },
        "units" | "margin" => Table {
            title: format!("{} · {period}", dict.t(if name == "units" { "stats.best_units" } else { "stats.best_margin" })),
            columns: vec![col("lines.product", false), col("stats.units", true), col("stats.sales", true), col("stats.margin", true)],
            rows: best_sellers(conn, from, to, name == "margin", 500)?
                .into_iter()
                .map(|s| vec![product(&s.name, &s.variant), fmt::int(s.units), money(s.sales_cents), money(s.margin_cents)])
                .collect(),
        },
        "category" => Table {
            title: format!("{} · {period}", dict.t("stats.by_category")),
            columns: vec![col("f.category_id", false), col("stats.units", true), col("stats.sales", true), col("stats.margin", true)],
            rows: by_category(conn, from, to)?
                .into_iter()
                .map(|g| vec![if g.key.is_empty() { dict.t("product.no_category_short") } else { g.key }, fmt::int(g.units), money(g.sales_cents), money(g.margin_cents)])
                .collect(),
        },
        "payment" => Table {
            title: format!("{} · {period}", dict.t("stats.by_payment")),
            columns: vec![col("pdf.payment", false), col("stats.notes", true), col("stats.sales", true)],
            rows: by_payment(conn, from, to)?
                .into_iter()
                .map(|g| vec![dict.t(&format!("pay.{}", g.key)), fmt::int(g.count), money(g.sales_cents)])
                .collect(),
        },
        "suppliers" => Table {
            title: format!("{} · {period}", dict.t("stats.by_supplier")),
            columns: vec![col("pdf.supplier", false), col("stats.receipts", true), col("stats.spent", true)],
            rows: purchases_by_supplier(conn, from, to)?
                .into_iter()
                .map(|g| vec![if g.key.is_empty() { "—".into() } else { g.key }, fmt::int(g.count), money(g.sales_cents)])
                .collect(),
        },
        "cash" => {
            let day = cash_day(conn, to)?;
            let mut rows: Vec<Vec<String>> = day
                .methods
                .iter()
                .map(|m| vec![dict.t(&format!("pay.{}", m.payment)), fmt::int(m.sales), money(m.sales_cents), money(m.returns_cents), money(m.net_cents)])
                .collect();
            rows.push(vec![dict.t("stats.total"), fmt::int(day.sales), String::new(), String::new(), money(day.total_cents)]);
            rows.push(vec![dict.t("stats.cash_expected"), String::new(), String::new(), String::new(), money(day.cash_cents)]);
            Table {
                title: format!("{} · {}", dict.t("stats.cash_day"), fmt::date(to)),
                columns: vec![col("pdf.payment", false), col("stats.notes", true), col("stats.sales", true), col("stats.returns", true), col("stats.net", true)],
                rows,
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::docs::tests::{receipt, setup, today, NOW};
    use crate::db::docs::{self, DocInput, LineInput};

    fn sale(conn: &Connection, date: &str, payment: &str, lines: &[(i64, i64)]) -> docs::Saved {
        let input = DocInput {
            kind: "sale".into(),
            date: date.into(),
            payment: payment.into(),
            lines: lines.iter().map(|&(product_id, qty)| LineInput { product_id, qty, ..Default::default() }).collect(),
            ..Default::default()
        };
        docs::create(conn, &input, today(), NOW).unwrap()
    }

    #[test]
    fn months_categories_payments_and_the_cash_of_the_day_add_up() {
        let db = crate::db::Db::memory();
        let conn = db.lock();
        let (supplier, whey, bar) = setup(&conn);
        receipt(&conn, supplier, "2026-11-02", &[(whey, 10, 2000), (bar, 50, 100)]);
        sale(&conn, "2026-11-20", "card", &[(whey, 2)]);
        sale(&conn, "2026-12-15", "cash", &[(bar, 4), (whey, 1)]);
        let s = sale(&conn, "2026-12-15", "bizum", &[(bar, 2)]);
        docs::cancel(&conn, s.id, "Error", today(), NOW).unwrap();

        let months = monthly(&conn, today(), 12).unwrap();
        assert_eq!(months.len(), 12);
        let nov = months.iter().find(|m| m.month == "2026-11").unwrap();
        assert_eq!((nov.sales_cents, nov.margin_cents, nov.purchases_cents), (7980, 7980 - 4000, 25000));
        // End of November: 8 whey at 20,00 + 50 bars at 1,00
        assert_eq!(nov.stock_value_cents, 16000 + 5000);
        let dec = months.last().unwrap();
        assert_eq!(dec.sales_cents, 4 * 250 + 3990);
        assert_eq!(dec.stock_value_cents, 7 * 2000 + 46 * 100);
        assert_eq!(dec.stock_value_cents, crate::stats::figures(&conn, today()).unwrap().stock_value_cents);
        let before = months.first().unwrap();
        assert_eq!(before.stock_value_cents, 0);

        let best = best_sellers(&conn, "2026-01-01", "2026-12-31", false, 10).unwrap();
        assert_eq!((best[0].product_id, best[0].units), (bar, 4), "4 bars beat 3 tubs by units");
        assert_eq!((best[1].product_id, best[1].units), (whey, 3));
        let by_margin = best_sellers(&conn, "2026-01-01", "2026-12-31", true, 10).unwrap();
        assert_eq!(by_margin[0].product_id, whey);

        let pay = by_payment(&conn, "2026-12-01", "2026-12-31").unwrap();
        let bizum = pay.iter().find(|g| g.key == "bizum").unwrap();
        assert_eq!((bizum.count, bizum.sales_cents), (1, 0), "a cancelled sale nets to zero");

        let day = cash_day(&conn, "2026-12-15").unwrap();
        assert_eq!(day.cash_cents, 4 * 250 + 3990);
        assert_eq!(day.total_cents, 4 * 250 + 3990);
        assert_eq!((day.sales, day.returns), (2, 1));
    }
}
