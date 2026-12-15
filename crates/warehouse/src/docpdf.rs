//! Printed documents: receipt (albarán de entrada), sales note, returns,
//! adjustments, counts, orders and the valued stock list, on A4 with the
//! club's details from Ajustes, Empresa. Drawn with the own PDF writer.

use std::path::{Path, PathBuf};

use crate::config::Company;
use crate::db::docs::Doc;
use crate::fmt;
use crate::i18n::Dict;
use crate::pdf::{fit, text_width, write_pages, Page, A4, CONTENT_W};

const MARGIN: f32 = 40.0;
const ROW_H: f32 = 16.0;
const SIZE: f32 = 9.0;

pub struct Col {
    pub title: String,
    pub width: f32,
    pub right: bool,
}

/// What a printed document shows; the drawing is the same for every kind.
pub struct Sheet {
    pub title: String,
    pub number: String,
    pub date: String,
    /// Lines under "Proveedor" / "Cliente" / "Motivo".
    pub party_title: String,
    pub party: Vec<String>,
    pub columns: Vec<Col>,
    pub rows: Vec<Vec<String>>,
    /// (label, value) lines under the table, the last one in bold.
    pub totals: Vec<(String, String)>,
    pub notes: String,
    /// A line in red letters (cancelled, cancels another).
    pub stamp: String,
    pub page_text: String,
}

fn company_lines(company: &Company, club_name: &str) -> (String, Vec<String>) {
    let name = if company.name.trim().is_empty() { club_name.to_string() } else { company.name.clone() };
    let mut lines = Vec::new();
    for value in [&company.address, &company.phone, &company.email] {
        if !value.trim().is_empty() {
            lines.push(value.clone());
        }
    }
    if !company.nif.trim().is_empty() {
        lines.push(format!("NIF {}", company.nif));
    }
    (name, lines)
}

/// Draw a sheet over as many pages as its rows need.
pub fn render(sheet: &Sheet, company: &Company, club_name: &str) -> Vec<u8> {
    let (page_w, page_h) = A4;
    let (company_name, company_rest) = company_lines(company, club_name);
    let first_top = page_h - MARGIN;
    // Rows on the first page (under the heading) and on the next ones.
    let first_rows = ((first_top - 150.0 - (MARGIN + 110.0)) / ROW_H).max(1.0) as usize;
    let other_rows = ((first_top - 40.0 - (MARGIN + 30.0)) / ROW_H).max(1.0) as usize;
    let mut chunks: Vec<&[Vec<String>]> = Vec::new();
    let mut rest: &[Vec<String>] = &sheet.rows;
    let mut capacity = first_rows;
    loop {
        let take = rest.len().min(capacity);
        chunks.push(&rest[..take]);
        rest = &rest[take..];
        if rest.is_empty() {
            break;
        }
        capacity = other_rows;
    }
    let total_pages = chunks.len();
    let mut pages = Vec::new();
    for (index, rows) in chunks.iter().enumerate() {
        let mut page = Page::new();
        let mut y = first_top - 12.0;
        if index == 0 {
            // Club on the left, document on the right.
            page.text(MARGIN, y, 14.0, true, 0.1, &fit(&company_name, 280.0, 14.0, true));
            let mut ly = y - 14.0;
            for line in &company_rest {
                page.text(MARGIN, ly, 9.0, false, 0.35, &fit(line, 280.0, 9.0, false));
                ly -= 11.0;
            }
            page.text_right(page_w - MARGIN, y, 15.0, true, 0.1, &sheet.title);
            page.text_right(page_w - MARGIN, y - 17.0, 11.0, true, 0.25, &sheet.number);
            page.text_right(page_w - MARGIN, y - 31.0, 9.5, false, 0.35, &sheet.date);
            y -= 78.0;
            if !sheet.stamp.is_empty() {
                page.text_right(page_w - MARGIN, y + 18.0, 10.0, true, 0.0, &sheet.stamp);
            }
            if !sheet.party.is_empty() {
                page.rect(MARGIN, y - 10.0 - 11.0 * sheet.party.len() as f32, CONTENT_W, 20.0 + 11.0 * sheet.party.len() as f32, 0.95);
                page.text(MARGIN + 8.0, y - 2.0, 8.0, true, 0.4, &sheet.party_title.to_uppercase());
                let mut py = y - 14.0;
                for line in &sheet.party {
                    page.text(MARGIN + 8.0, py, 9.5, false, 0.1, &fit(line, CONTENT_W - 16.0, 9.5, false));
                    py -= 11.0;
                }
                y = py - 14.0;
            } else {
                y -= 8.0;
            }
        } else {
            page.text(MARGIN, y, 10.0, true, 0.2, &format!("{} · {}", sheet.title, sheet.number));
            y -= 26.0;
        }
        // Table heading.
        let mut x = MARGIN;
        for column in &sheet.columns {
            let title = fit(&column.title, column.width - 6.0, 8.0, true);
            let at = if column.right { x + column.width - 3.0 - text_width(&title, 8.0, true) } else { x + 3.0 };
            page.text(at, y, 8.0, true, 0.35, &title);
            x += column.width;
        }
        y -= 5.0;
        page.line(MARGIN, y, page_w - MARGIN, 0.3, 0.8);
        y -= 12.0;
        for row in rows.iter() {
            let mut x = MARGIN;
            for (column, cell) in sheet.columns.iter().zip(row) {
                let text = fit(cell, column.width - 6.0, SIZE, false);
                let at = if column.right { x + column.width - 3.0 - text_width(&text, SIZE, false) } else { x + 3.0 };
                page.text(at, y, SIZE, false, 0.1, &text);
                x += column.width;
            }
            page.line(MARGIN, y - 5.0, page_w - MARGIN, 0.85, 0.4);
            y -= ROW_H;
        }
        if index + 1 == total_pages {
            y -= 6.0;
            let count = sheet.totals.len();
            for (n, (label, value)) in sheet.totals.iter().enumerate() {
                let bold = n + 1 == count;
                let size = if bold { 11.0 } else { 9.5 };
                page.text_right(page_w - MARGIN - 110.0, y, size, bold, 0.3, label);
                page.text_right(page_w - MARGIN, y, size, bold, 0.1, value);
                y -= if bold { 16.0 } else { 13.0 };
            }
            if !sheet.notes.trim().is_empty() {
                y -= 8.0;
                for line in crate::pdf::wrap(&sheet.notes, CONTENT_W, 9.0, false).iter().take(8) {
                    page.text(MARGIN, y, 9.0, false, 0.35, line);
                    y -= 11.0;
                }
            }
        }
        let footer = sheet.page_text.replace("{n}", &(index + 1).to_string()).replace("{total}", &total_pages.to_string());
        page.text((page_w - text_width(&footer, 8.0, false)) / 2.0, MARGIN - 6.0, 8.0, false, 0.45, &footer);
        pages.push(page);
    }
    write_pages(&pages)
}

fn product_title(name: &str, variant: &str) -> String {
    if variant.is_empty() {
        name.to_string()
    } else {
        format!("{name} · {variant}")
    }
}

/// The sheet of a document of any kind.
pub fn document_sheet(doc: &Doc, dict: &Dict, supplier_nif: &str, numbers: (Option<String>, Option<String>)) -> Sheet {
    let col = |key: &str, width: f32, right: bool| Col { title: dict.t(key), width, right };
    let mut party = Vec::new();
    let party_title;
    let mut totals = Vec::new();
    let units: i64 = doc.lines.iter().map(|l| l.qty.abs()).sum();
    let (columns, rows): (Vec<Col>, Vec<Vec<String>>) = match doc.kind.as_str() {
        "sale" | "return_sale" => {
            party_title = dict.t("pdf.customer");
            let who = [doc.customer.as_str(), doc.customer_ref.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
            if !who.is_empty() {
                party.push(who);
            }
            let rows = doc
                .lines
                .iter()
                .map(|l| {
                    let units = l.qty.abs();
                    vec![
                        product_title(&l.name, &l.variant),
                        fmt::int(units),
                        fmt::money(l.unit_price_cents),
                        if l.discount_cents > 0 { format!("-{}", fmt::money(l.discount_cents)) } else { String::new() },
                        fmt::money(units * l.unit_price_cents - l.discount_cents),
                    ]
                })
                .collect();
            totals.push((dict.t("pdf.units"), fmt::int(units)));
            if doc.discount_cents != 0 {
                totals.push((dict.t("pdf.discount_total"), format!("-{}", fmt::money(doc.discount_cents.abs()))));
            }
            if !doc.payment.is_empty() {
                totals.push((dict.t("pdf.payment"), dict.t(&format!("pay.{}", doc.payment))));
            }
            totals.push((dict.t("pdf.total"), fmt::money(doc.total_cents.abs())));
            (
                vec![
                    col("pdf.col_product", 265.0, false),
                    col("pdf.col_qty", 50.0, true),
                    col("pdf.col_unit_price", 65.0, true),
                    col("pdf.col_discount", 65.0, true),
                    col("pdf.col_amount", 70.0, true),
                ],
                rows,
            )
        }
        kind => {
            let money_title = if matches!(kind, "adjustment" | "count") { "pdf.col_value" } else { "pdf.col_amount" };
            if matches!(kind, "receipt" | "return_supplier" | "order") {
                party_title = dict.t("pdf.supplier");
                let mut first = doc.supplier.clone().unwrap_or_default();
                if !supplier_nif.is_empty() {
                    first = format!("{first} · NIF {supplier_nif}");
                }
                party.push(first);
                if !doc.supplier_doc.is_empty() {
                    party.push(dict.tf("pdf.their_doc", &[("n", &doc.supplier_doc)]));
                }
                if kind == "return_supplier" && !doc.reason.is_empty() {
                    party.push(dict.tf("pdf.reason_line", &[("r", &doc.reason)]));
                }
            } else {
                party_title = dict.t("pdf.reason");
                let reason = if kind == "adjustment" { dict.t(&format!("reason.{}", doc.reason)) } else { doc.reason.clone() };
                if !reason.is_empty() {
                    party.push(reason);
                }
            }
            let rows = doc
                .lines
                .iter()
                .map(|l| {
                    let mut name = product_title(&l.name, &l.variant);
                    if !l.lot.is_empty() || l.expiry.is_some() {
                        let expiry = l.expiry.as_deref().map(fmt::date).unwrap_or_default();
                        name = format!("{name} ({})", [l.lot.clone(), expiry].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", "));
                    }
                    let qty = if kind == "return_supplier" { -l.qty } else { l.qty };
                    vec![
                        l.sku.clone(),
                        name,
                        if matches!(kind, "adjustment" | "count") && qty > 0 { format!("+{}", fmt::int(qty)) } else { fmt::int(qty) },
                        fmt::money(l.unit_cost_cents),
                        fmt::money(qty * l.unit_cost_cents),
                    ]
                })
                .collect();
            totals.push((dict.t("pdf.units"), fmt::int(units)));
            totals.push((dict.t(if matches!(kind, "adjustment" | "count") { "pdf.total_value" } else { "pdf.total" }), fmt::money(doc.total_cents)));
            (
                vec![
                    col("pdf.col_sku", 55.0, false),
                    col("pdf.col_product", 260.0, false),
                    col("pdf.col_qty", 50.0, true),
                    col("pdf.col_unit_cost", 70.0, true),
                    col(money_title, 80.0, true),
                ],
                rows,
            )
        }
    };
    debug_assert!((columns.iter().map(|c| c.width).sum::<f32>() - CONTENT_W).abs() < 0.5);
    let stamp = match numbers {
        (Some(by), _) => dict.tf("pdf.cancelled_by", &[("n", &by)]),
        (None, Some(of)) => dict.tf("pdf.cancels", &[("n", &of)]),
        _ => String::new(),
    };
    Sheet {
        title: dict.t(&format!("pdf.title_{}", doc.kind)),
        number: doc.display.clone(),
        date: fmt::date(&doc.date),
        party_title,
        party,
        columns,
        rows,
        totals,
        notes: doc.notes.clone(),
        stamp,
        page_text: dict.t("pdf.page"),
    }
}

/// Where the PDF of a document is kept: `documentos\<kind>\<year>\<number>.pdf`.
pub fn document_path(docs_dir: &Path, doc: &Doc) -> PathBuf {
    docs_dir.join(&doc.kind).join(doc.year.to_string()).join(format!("{}.pdf", fmt::safe_name(&doc.display)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_documents_run_over_pages_and_keep_the_totals_last() {
        let dict = Dict::load(Path::new("no-such-folder"));
        let sheet = Sheet {
            title: "ALBARÁN DE ENTRADA".into(),
            number: "E2026-0001".into(),
            date: "15/12/2026".into(),
            party_title: "Proveedor".into(),
            party: vec!["Nutri Levante · NIF B00000000".into()],
            columns: vec![
                Col { title: "Código".into(), width: 55.0, right: false },
                Col { title: "Producto".into(), width: 260.0, right: false },
                Col { title: "Cant.".into(), width: 50.0, right: true },
                Col { title: "Coste".into(), width: 70.0, right: true },
                Col { title: "Importe".into(), width: 80.0, right: true },
            ],
            rows: (0..90).map(|i| vec![format!("P{i:05}"), "Proteína Whey · Chocolate 2 kg".into(), "3".into(), "20,00 €".into(), "60,00 €".into()]).collect(),
            totals: vec![("Unidades".into(), "270".into()), ("Total".into(), "5.400,00 €".into())],
            notes: "Entregado por la mañana.".into(),
            stamp: String::new(),
            page_text: dict.t("pdf.page"),
        };
        let pdf = render(&sheet, &Company::default(), "Sparta Club");
        let text = String::from_utf8_lossy(&pdf).into_owned();
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(text.contains("/Type /Pages /Count 3 "), "90 lines need three pages");
        assert!(text.contains("(Sparta Club)"), "the club name stands in for an empty company name");
        assert!(text.contains("(5.400,00 \u{80}") || pdf.windows(11).any(|w| w == b"5.400,00 \x80)"));
    }
}
