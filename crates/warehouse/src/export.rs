//! CSV files that a Spanish Excel opens directly: `;` between columns, a
//! decimal comma, dates as dd/mm/yyyy, UTF-8 with a BOM so accents show.

use chrono::NaiveDate;
use rusqlite::{params, Connection};

use crate::i18n::Dict;
use crate::{fmt, reports, stock};

/// One CSV field. Quoted when it holds a separator, a quote or a line break.
/// A text that Excel would run as a formula gets a leading apostrophe.
pub fn csv_field(text: &str) -> String {
    let guarded;
    let text = if text.starts_with(['=', '@', '+']) {
        guarded = format!("'{text}");
        guarded.as_str()
    } else {
        text
    };
    if text.contains([';', '"', '\n', '\r']) || text.starts_with(' ') || text.ends_with(' ') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

pub fn csv_line(fields: &[String]) -> String {
    let mut line = fields.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(";");
    line.push_str("\r\n");
    line
}

/// A whole file: BOM, header and rows.
pub fn csv(header: &[String], rows: &[Vec<String>]) -> Vec<u8> {
    let mut out = String::from("\u{feff}");
    out.push_str(&csv_line(header));
    for row in rows {
        out.push_str(&csv_line(row));
    }
    out.into_bytes()
}

fn money(cents: i64) -> String {
    fmt::money_plain(cents, false)
}

fn yes(dict: &Dict, value: bool) -> String {
    dict.t(if value { "app.yes" } else { "app.no" })
}

/// Products with stock and value at average cost.
pub fn products(conn: &Connection, dict: &Dict, today: NaiveDate) -> rusqlite::Result<Vec<u8>> {
    let keys = [
        "f.sku", "f.ean", "f.name", "f.brand", "f.variant", "f.category_id", "f.supplier_id", "f.location", "f.cost_cents",
        "f.avg_cost_cents", "f.price_cents", "export.stock", "f.min_stock", "export.stock_value", "f.active",
    ];
    let header: Vec<String> = keys.iter().map(|k| dict.t(k)).collect();
    let rows: Vec<Vec<String>> = stock::product_list(conn, today)?
        .into_iter()
        .map(|p| {
            let d = &p.product.data;
            vec![
                d.sku.clone(),
                d.ean.clone(),
                d.name.clone(),
                d.brand.clone(),
                d.variant.clone(),
                p.product.category.clone().unwrap_or_default(),
                p.product.supplier.clone().unwrap_or_default(),
                d.location.clone(),
                money(d.cost_cents),
                money(p.product.avg_cost_cents),
                money(d.price_cents),
                p.stock.to_string(),
                d.min_stock.to_string(),
                money(p.stock_value_cents),
                yes(dict, d.active),
            ]
        })
        .collect();
    Ok(csv(&header, &rows))
}

pub fn suppliers(conn: &Connection, dict: &Dict) -> rusqlite::Result<Vec<u8>> {
    let keys = [
        "f.name", "f.nif", "f.contact", "f.phone", "f.email", "f.web", "f.address", "f.payment_terms", "f.delivery_days",
        "export.products", "f.active", "f.notes",
    ];
    let header: Vec<String> = keys.iter().map(|k| dict.t(k)).collect();
    let rows: Vec<Vec<String>> = crate::db::catalog::suppliers(conn)?
        .into_iter()
        .map(|s| {
            let d = s.data;
            vec![
                d.name, d.nif, d.contact, d.phone, d.email, d.web, d.address, d.payment_terms, d.delivery_days,
                s.products.to_string(), yes(dict, d.active), d.notes,
            ]
        })
        .collect();
    Ok(csv(&header, &rows))
}

/// Documents of a period with their lines, one row per line.
pub fn documents(conn: &Connection, dict: &Dict, from: &str, to: &str) -> rusqlite::Result<Vec<u8>> {
    let keys = [
        "pdf.col_number", "pdf.col_date", "pdf.col_kind", "export.party", "pdf.payment", "pdf.reason", "export.their_doc", "export.state",
        "f.sku", "lines.product", "export.qty", "lines.cost", "lines.price", "lines.discount", "export.line_money", "lines.lot", "lines.expiry",
    ];
    let header: Vec<String> = keys.iter().map(|k| dict.t(k)).collect();
    let sales = crate::config::sales(conn)?;
    let mut stmt = conn.prepare(
        "SELECT d.kind, d.year, d.number, d.date, coalesce(s.name, ''), d.customer, d.payment, d.reason, d.supplier_doc,
                d.cancelled_by IS NOT NULL, d.cancels IS NOT NULL, d.status,
                p.sku, p.name, p.variant, l.qty, l.unit_cost_cents, l.unit_price_cents, l.discount_cents, l.lot, l.expiry
         FROM documents d JOIN document_lines l ON l.document_id = d.id JOIN products p ON p.id = l.product_id
         LEFT JOIN suppliers s ON s.id = d.supplier_id
         WHERE d.date BETWEEN ?1 AND ?2 ORDER BY d.date, d.id, l.position, l.id",
    )?;
    let rows: Vec<Vec<String>> = stmt
        .query_map(params![from, to], |r| {
            let kind: String = r.get(0)?;
            let supplier: String = r.get(4)?;
            let customer: String = r.get(5)?;
            let payment: String = r.get(6)?;
            let reason: String = r.get(7)?;
            let qty: i64 = r.get(15)?;
            let cost: i64 = r.get(16)?;
            let price: i64 = r.get(17)?;
            let discount: i64 = r.get(18)?;
            let variant: String = r.get(14)?;
            let name: String = r.get(13)?;
            let state = if r.get::<_, bool>(9)? {
                dict.t("doc.cancelled")
            } else if r.get::<_, bool>(10)? {
                dict.t("doc.reversal")
            } else if kind == "order" {
                dict.t(&format!("order.status_{}", r.get::<_, String>(11)?))
            } else {
                String::new()
            };
            let line_money = match kind.as_str() {
                "sale" => -qty * price - discount,
                "return_sale" => -(qty * price - discount),
                "return_supplier" => -qty * cost,
                _ => qty * cost,
            };
            let expiry: Option<String> = r.get(20)?;
            Ok(vec![
                crate::db::docs::display_number(&kind, r.get(1)?, r.get(2)?, &sales.prefix),
                fmt::date(&r.get::<_, String>(3)?),
                dict.t(&format!("kind.{kind}")),
                match kind.as_str() {
                    "receipt" | "return_supplier" | "order" => supplier,
                    "sale" | "return_sale" => customer,
                    _ => String::new(),
                },
                if payment.is_empty() { String::new() } else { dict.t(&format!("pay.{payment}")) },
                if kind == "adjustment" { dict.t(&format!("reason.{reason}")) } else { reason },
                r.get(8)?,
                state,
                r.get(12)?,
                if variant.is_empty() { name } else { format!("{name} · {variant}") },
                qty.to_string(),
                money(cost),
                if matches!(kind.as_str(), "sale" | "return_sale") { money(price) } else { String::new() },
                if discount != 0 { money(discount) } else { String::new() },
                money(line_money),
                r.get(19)?,
                expiry.as_deref().map(fmt::date).unwrap_or_default(),
            ])
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(csv(&header, &rows))
}

/// Sales per product per month of a year: money each month, units and money
/// of the year.
pub fn sales_by_month(conn: &Connection, dict: &Dict, year: i32) -> rusqlite::Result<Vec<u8>> {
    let months: Vec<String> = dict.t("months.short").split(',').map(|m| m.trim().to_string()).collect();
    let mut header = vec![dict.t("f.sku"), dict.t("lines.product")];
    header.extend(months.iter().cloned());
    header.push(dict.t("stats.units"));
    header.push(dict.t("stats.sales"));
    let mut stmt = conn.prepare(
        "SELECT p.id, p.sku, p.name, p.variant, CAST(substr(d.date, 6, 2) AS INTEGER),
                sum(CASE WHEN l.qty < 0 THEN -l.qty * l.unit_price_cents - l.discount_cents ELSE -(l.qty * l.unit_price_cents - l.discount_cents) END),
                sum(-l.qty)
         FROM document_lines l JOIN documents d ON d.id = l.document_id JOIN products p ON p.id = l.product_id
         WHERE d.kind IN ('sale', 'return_sale') AND substr(d.date, 1, 4) = ?1
         GROUP BY p.id, 5 ORDER BY p.name COLLATE NOCASE, p.variant",
    )?;
    let mut order: Vec<i64> = Vec::new();
    let mut table: std::collections::HashMap<i64, (String, String, [i64; 12], i64)> = Default::default();
    for row in stmt.query_map([year.to_string()], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?, r.get::<_, i64>(6)?))
    })? {
        let (id, sku, name, variant, month, money_cents, units) = row?;
        let entry = table.entry(id).or_insert_with(|| {
            order.push(id);
            (sku, if variant.is_empty() { name } else { format!("{name} · {variant}") }, [0; 12], 0)
        });
        if (1..=12).contains(&month) {
            entry.2[(month - 1) as usize] += money_cents;
        }
        entry.3 += units;
    }
    let rows: Vec<Vec<String>> = order
        .iter()
        .map(|id| {
            let (sku, title, months, units) = &table[id];
            let mut row = vec![sku.clone(), title.clone()];
            row.extend(months.iter().map(|c| money(*c)));
            row.push(units.to_string());
            row.push(money(months.iter().sum()));
            row
        })
        .collect();
    Ok(csv(&header, &rows))
}

/// The audit log of a period.
pub fn audit(conn: &Connection, dict: &Dict, from: &str, to: &str) -> rusqlite::Result<Vec<u8>> {
    let header = vec![dict.t("audit.when"), dict.t("export.entity"), dict.t("export.entity_id"), dict.t("export.action"), dict.t("export.before"), dict.t("export.after")];
    let rows: Vec<Vec<String>> = crate::db::audit::between(conn, from, to)?
        .into_iter()
        .map(|e| {
            vec![
                format!("{} {}", fmt::date(&e.at), e.at.get(11..16).unwrap_or("")),
                e.entity,
                e.entity_id.map(|i| i.to_string()).unwrap_or_default(),
                e.action,
                e.before.map(|v| v.to_string()).unwrap_or_default(),
                e.after.map(|v| v.to_string()).unwrap_or_default(),
            ]
        })
        .collect();
    Ok(csv(&header, &rows))
}

/// A report of the statistics pane as CSV.
pub fn report(table: &reports::Table) -> Vec<u8> {
    let header: Vec<String> = table.columns.iter().map(|(t, _)| t.clone()).collect();
    // The screen groups thousands; a spreadsheet wants plain numbers.
    let rows: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|row| row.iter().map(|cell| if cell.contains(',') && cell.chars().all(|c| c.is_ascii_digit() || ".,-".contains(c)) { cell.replace('.', "") } else { cell.clone() }).collect())
        .collect();
    csv(&header, &rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_quoted_and_formulas_are_guarded() {
        assert_eq!(csv_field("Whey; 2 kg"), "\"Whey; 2 kg\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(csv_field("-12,50"), "-12,50");
        assert_eq!(csv_field("plain"), "plain");
        let file = String::from_utf8(csv(&["Nombre".into(), "PVP".into()], &[vec!["Proteína".into(), "49,90".into()]])).unwrap();
        assert_eq!(file, "\u{feff}Nombre;PVP\r\nProteína;49,90\r\n");
    }
}
