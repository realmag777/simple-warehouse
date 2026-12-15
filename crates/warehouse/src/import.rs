//! Import of an existing product list from CSV or Excel: name, barcode,
//! cost, PVP, stock and, when the file has them, brand, flavour/size,
//! category, supplier, minimum stock, location and internal code.
//!
//! A file is read into a plain table, the columns are recognised by their
//! titles (Spanish or English), and a plan says what each row would do. The
//! plan is shown first ("dry run"); nothing is written until it is applied.
//! Applying creates or updates the products, creates missing categories and
//! suppliers, and sets the stock of the file with one count document (the
//! differences only), so the ledger stays the only source of stock.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use anyhow::{anyhow, bail};
use calamine::{Data, DataType, Reader};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use crate::db::catalog::{self, ProductInput};
use crate::web::ApiError;

// ------------------------------------------------------------- the table

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Line of the file of every row (the header is usually line 1).
    pub lines: Vec<usize>,
}

/// Lower case, no accents, punctuation as spaces: "Código de barras" -> "codigo de barras".
pub fn normalize(text: &str) -> String {
    let folded: String = text
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => 'a',
            'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
            'ñ' | 'Ñ' => 'n',
            'ç' | 'Ç' => 'c',
            c if c.is_alphanumeric() => c.to_ascii_lowercase(),
            _ => ' ',
        })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text exported by Windows programs: UTF-8 when valid (with or without
/// BOM), UTF-16 with its BOM, otherwise Windows-1252.
pub fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if let Some(stripped) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return encoding_rs::UTF_16LE.decode(stripped).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// The delimiter that splits the first lines most consistently.
fn sniff_delimiter(text: &str) -> char {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(10).collect();
    let mut best = (';', 0usize);
    for candidate in [';', ',', '\t', '|'] {
        let counts: Vec<usize> = lines.iter().map(|line| line.matches(candidate).count()).collect();
        let first = counts.first().copied().unwrap_or(0);
        if first == 0 {
            continue;
        }
        let agreeing = counts.iter().filter(|c| **c == first).count();
        let score = agreeing * 1000 + first;
        if score > best.1 {
            best = (candidate, score);
        }
    }
    best.0
}

/// Split CSV text into rows, each with the line it starts on. A cell that
/// starts with a quote runs to the closing quote (delimiters, line breaks and
/// doubled quotes inside).
fn parse_csv(text: &str, delimiter: char) -> Vec<(usize, Vec<String>)> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
    let mut line = 1usize;
    let mut row_line = 1usize;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cell.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                if c == '\n' {
                    line += 1;
                }
                cell.push(c);
            }
        } else if c == '"' && cell.is_empty() {
            in_quotes = true;
        } else if c == delimiter {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' {
            row.push(std::mem::take(&mut cell));
            rows.push((row_line, std::mem::take(&mut row)));
            line += 1;
            row_line = line;
        } else if c != '\r' {
            cell.push(c);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push((row_line, row));
    }
    rows
}

fn finish_table(mut numbered: Vec<(usize, Vec<String>)>) -> anyhow::Result<Table> {
    numbered.retain(|(_, row)| row.iter().any(|cell| !cell.trim().is_empty()));
    if numbered.is_empty() {
        bail!("the file has no rows");
    }
    let (_, header) = numbered.remove(0);
    let mut table = Table { headers: header.into_iter().map(|h| h.trim().to_string()).collect(), ..Default::default() };
    for (line, row) in numbered {
        table.rows.push(row.into_iter().map(|c| c.trim().to_string()).collect());
        table.lines.push(line);
    }
    Ok(table)
}

fn excel_cell(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(text) => text.clone(),
        // Whole numbers come out of Excel as floats; print them without ".0".
        Data::Float(value) if value.fract() == 0.0 && value.abs() < 1e15 => format!("{}", *value as i64),
        Data::Float(value) => format!("{value}"),
        Data::DateTime(_) | Data::DateTimeIso(_) => match cell.as_date() {
            Some(date) => date.format("%Y-%m-%d").to_string(),
            None => cell.to_string(),
        },
        other => other.to_string(),
    }
}

/// Read an uploaded file by its content (and name).
pub fn read_table(bytes: &[u8], file_name: &str) -> anyhow::Result<Table> {
    let lower = file_name.to_ascii_lowercase();
    let excel = bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
    if excel || lower.ends_with(".xls") || lower.ends_with(".xlsx") || lower.ends_with(".ods") {
        let mut workbook = calamine::open_workbook_auto_from_rs(Cursor::new(bytes.to_vec())).map_err(|e| anyhow!("cannot open the spreadsheet: {e}"))?;
        let range = workbook
            .worksheet_range_at(0)
            .ok_or_else(|| anyhow!("the spreadsheet has no sheets"))?
            .map_err(|e| anyhow!("cannot read the first sheet: {e}"))?;
        let first_row = range.start().map(|(row, _)| row as usize).unwrap_or(0);
        let rows = range.rows().enumerate().map(|(i, row)| (first_row + i + 1, row.iter().map(excel_cell).collect())).collect();
        finish_table(rows)
    } else {
        let text = decode_text(bytes);
        let delimiter = sniff_delimiter(&text);
        finish_table(parse_csv(&text, delimiter))
    }
}

// ---------------------------------------------------------------- the plan

/// Fields the import knows and the column titles that mean them.
const FIELDS: [(&str, &[&str]); 12] = [
    ("name", &["nombre", "producto", "articulo", "descripcion", "name", "product", "description"]),
    ("ean", &["codigo de barras", "cod barras", "ean", "barcode", "gtin", "codigo barras"]),
    ("sku", &["codigo interno", "codigo", "referencia", "ref", "sku", "code"]),
    ("cost", &["precio compra", "coste", "costo", "precio coste", "cost", "purchase price"]),
    ("price", &["pvp", "precio venta", "precio", "price", "sale price"]),
    ("stock", &["stock", "existencias", "cantidad", "unidades", "qty", "quantity"]),
    ("brand", &["marca", "brand"]),
    ("variant", &["sabor", "tamano", "sabor tamano", "variante", "formato", "flavour", "flavor", "size", "variant"]),
    ("category", &["categoria", "familia", "category"]),
    ("supplier", &["proveedor", "supplier"]),
    ("min_stock", &["stock minimo", "minimo", "min stock", "minimum"]),
    ("location", &["ubicacion", "lugar", "estante", "location"]),
];

/// Which column feeds which field; exact titles win over "starts with".
pub fn mapping(headers: &[String]) -> HashMap<&'static str, usize> {
    let normalized: Vec<String> = headers.iter().map(|h| normalize(h)).collect();
    let mut found: HashMap<&'static str, usize> = HashMap::new();
    let mut taken: HashSet<usize> = HashSet::new();
    for exact in [true, false] {
        for (field, synonyms) in FIELDS.iter() {
            if found.contains_key(field) {
                continue;
            }
            for synonym in synonyms.iter() {
                let hit = normalized.iter().enumerate().find(|(i, h)| {
                    !taken.contains(i) && if exact { h.as_str() == *synonym } else { h.starts_with(&format!("{synonym} ")) }
                });
                if let Some((index, _)) = hit {
                    found.insert(field, index);
                    taken.insert(index);
                    break;
                }
            }
        }
    }
    found
}

/// "35", "35,5", "1.234,50", "35.50", "35 €" -> cents.
pub fn parse_money(text: &str) -> Option<i64> {
    let clean: String = text.trim().chars().filter(|c| !c.is_whitespace() && *c != '€').collect();
    if clean.is_empty() {
        return None;
    }
    let normalized = if clean.contains(',') { clean.replace('.', "").replace(',', ".") } else { clean };
    let value: f64 = normalized.parse().ok()?;
    if !value.is_finite() || !(0.0..1_000_000.0).contains(&value) {
        return None;
    }
    Some((value * 100.0).round() as i64)
}

fn parse_units(text: &str) -> Option<i64> {
    let cents = parse_money(text)?;
    if cents % 100 != 0 {
        return None;
    }
    Some(cents / 100)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Create,
    Update,
    Skip,
}

#[derive(Debug, Clone, Serialize)]
pub struct RowPlan {
    pub line: usize,
    pub action: Action,
    pub title: String,
    pub changes: Vec<String>,
    /// Dictionary keys, with a detail after ":" when needed.
    pub warnings: Vec<String>,
    #[serde(skip)]
    product: Option<(Option<i64>, ProductInput, Option<String>, Option<String>, Option<i64>)>,
}

#[derive(Debug, Default, Serialize)]
pub struct Plan {
    pub columns: Vec<(String, String)>,
    pub missing: Vec<String>,
    pub rows: Vec<RowPlan>,
    pub created: usize,
    pub updated: usize,
    pub skipped: usize,
    pub stock_rows: usize,
    pub new_categories: Vec<String>,
    pub new_suppliers: Vec<String>,
}

pub fn plan(conn: &Connection, table: &Table) -> anyhow::Result<Plan> {
    let map = mapping(&table.headers);
    if !map.contains_key("name") {
        bail!("{}", "import.no_name_column");
    }
    let cell = |row: &Vec<String>, field: &str| -> String { map.get(field).and_then(|i| row.get(*i)).cloned().unwrap_or_default() };
    let categories: HashMap<String, i64> =
        catalog::categories(conn)?.into_iter().map(|c| (normalize(&c.name), c.id)).collect();
    let suppliers: HashMap<String, i64> =
        catalog::suppliers(conn)?.into_iter().map(|s| (normalize(&s.data.name), s.id)).collect();
    let mut plan = Plan {
        columns: FIELDS
            .iter()
            .filter_map(|(f, _)| map.get(f).map(|i| (f.to_string(), table.headers[*i].clone())))
            .collect(),
        missing: FIELDS.iter().filter(|(f, _)| !map.contains_key(f)).map(|(f, _)| f.to_string()).collect(),
        ..Default::default()
    };
    let default_min = crate::config::stock(conn)?.default_min_stock;
    let mut seen_ean: HashSet<String> = HashSet::new();
    let mut seen_sku: HashSet<String> = HashSet::new();
    let mut new_categories: Vec<String> = Vec::new();
    let mut new_suppliers: Vec<String> = Vec::new();
    for (index, row) in table.rows.iter().enumerate() {
        let line = table.lines.get(index).copied().unwrap_or(index + 2);
        let name = cell(row, "name");
        let variant = cell(row, "variant");
        let title = if variant.is_empty() { name.clone() } else { format!("{name} · {variant}") };
        let mut warnings = Vec::new();
        if name.trim().is_empty() {
            plan.rows.push(RowPlan { line, action: Action::Skip, title, changes: vec![], warnings: vec!["import.w_no_name".into()], product: None });
            plan.skipped += 1;
            continue;
        }
        let mut ean = cell(row, "ean").replace(' ', "");
        if !ean.is_empty() && !catalog::gtin_valid(&ean) {
            warnings.push(format!("import.w_bad_ean:{ean}"));
            ean.clear();
        }
        let sku = cell(row, "sku");
        if (!ean.is_empty() && !seen_ean.insert(ean.clone())) || (!sku.is_empty() && !seen_sku.insert(sku.to_lowercase())) {
            plan.rows.push(RowPlan { line, action: Action::Skip, title, changes: vec![], warnings: vec!["import.w_repeated".into()], product: None });
            plan.skipped += 1;
            continue;
        }
        // An existing product by barcode, then by internal code.
        let mut existing = if ean.is_empty() { None } else { conn.query_row("SELECT id FROM products WHERE ean = ?1", [&ean], |r| r.get::<_, i64>(0)).optional()? };
        if existing.is_none() && !sku.is_empty() {
            existing = conn.query_row("SELECT id FROM products WHERE sku = ?1 COLLATE NOCASE", [&sku], |r| r.get::<_, i64>(0)).optional()?;
        }
        // Without any code, the same name and flavour/size is the same
        // product (importing a list twice must not double it).
        if existing.is_none() && ean.is_empty() && sku.is_empty() {
            let wanted = (normalize(&name), normalize(&variant));
            existing = catalog::products(conn)?
                .into_iter()
                .find(|p| (normalize(&p.data.name), normalize(&p.data.variant)) == wanted)
                .map(|p| p.id);
        }
        let money_field = |field: &str, warnings: &mut Vec<String>| -> Option<i64> {
            let text = cell(row, field);
            if text.is_empty() {
                return None;
            }
            let value = parse_money(&text);
            if value.is_none() {
                warnings.push(format!("import.w_bad_number:{text}"));
            }
            value
        };
        let cost = money_field("cost", &mut warnings);
        let price = money_field("price", &mut warnings);
        let stock_text = cell(row, "stock");
        let stock = if stock_text.is_empty() {
            None
        } else {
            let value = parse_units(&stock_text).filter(|v| *v >= 0);
            if value.is_none() {
                warnings.push(format!("import.w_bad_number:{stock_text}"));
            }
            value
        };
        let min_text = cell(row, "min_stock");
        let min = if min_text.is_empty() { None } else { parse_units(&min_text).filter(|v| *v >= 0) };
        let category = cell(row, "category");
        let supplier = cell(row, "supplier");
        if !category.is_empty() && !categories.contains_key(&normalize(&category)) && !new_categories.iter().any(|c| normalize(c) == normalize(&category)) {
            new_categories.push(category.clone());
        }
        if !supplier.is_empty() && !suppliers.contains_key(&normalize(&supplier)) && !new_suppliers.iter().any(|s| normalize(s) == normalize(&supplier)) {
            new_suppliers.push(supplier.clone());
        }
        let mut changes = Vec::new();
        let input = match existing {
            Some(id) => {
                let before = catalog::product(conn, id)?.data;
                let mut after = before.clone();
                let mut set = |label: &str, old: String, new: String| {
                    if old != new {
                        changes.push(format!("{label}: {old} → {new}"));
                    }
                };
                set("name", before.name.clone(), name.trim().to_string());
                after.name = name.trim().to_string();
                if !variant.is_empty() {
                    set("variant", before.variant.clone(), variant.clone());
                    after.variant = variant.clone();
                }
                if let Some(c) = cost {
                    set("cost", crate::fmt::money_plain(before.cost_cents, false), crate::fmt::money_plain(c, false));
                    after.cost_cents = c;
                }
                if let Some(p) = price {
                    set("price", crate::fmt::money_plain(before.price_cents, false), crate::fmt::money_plain(p, false));
                    after.price_cents = p;
                }
                for (field, value) in [("brand", cell(row, "brand")), ("location", cell(row, "location"))] {
                    if !value.is_empty() {
                        let old = if field == "brand" { before.brand.clone() } else { before.location.clone() };
                        set(field, old, value.clone());
                        if field == "brand" { after.brand = value } else { after.location = value }
                    }
                }
                if let Some(m) = min {
                    set("min_stock", before.min_stock.to_string(), m.to_string());
                    after.min_stock = m;
                }
                if !ean.is_empty() && before.ean.is_empty() {
                    set("ean", String::new(), ean.clone());
                    after.ean = ean.clone();
                }
                (Some(id), after)
            }
            None => (
                None,
                ProductInput {
                    sku,
                    ean,
                    name: name.trim().to_string(),
                    brand: cell(row, "brand"),
                    variant,
                    cost_cents: cost.unwrap_or(0),
                    price_cents: price.unwrap_or(0),
                    min_stock: min.unwrap_or(default_min),
                    location: cell(row, "location"),
                    active: true,
                    ..Default::default()
                },
            ),
        };
        if let Some(s) = stock {
            changes.push(format!("stock: {s}"));
            plan.stock_rows += 1;
        }
        let action = if input.0.is_some() { Action::Update } else { Action::Create };
        match action {
            Action::Create => plan.created += 1,
            _ => plan.updated += 1,
        }
        plan.rows.push(RowPlan {
            line,
            action,
            title,
            changes,
            warnings,
            product: Some((input.0, input.1, (!category.is_empty()).then_some(category), (!supplier.is_empty()).then_some(supplier), stock)),
        });
    }
    plan.new_categories = new_categories;
    plan.new_suppliers = new_suppliers;
    Ok(plan)
}

/// Apply a plan in the caller's transaction. Returns the number of the
/// count document that set the stock, if any.
pub fn apply(conn: &Connection, plan: &Plan, today: NaiveDate, now: &str) -> Result<Option<String>, ApiError> {
    let mut categories: HashMap<String, i64> =
        catalog::categories(conn)?.into_iter().map(|c| (normalize(&c.name), c.id)).collect();
    let mut suppliers: HashMap<String, i64> =
        catalog::suppliers(conn)?.into_iter().map(|s| (normalize(&s.data.name), s.id)).collect();
    let mut counted: Vec<(i64, i64)> = Vec::new();
    for row in &plan.rows {
        let Some((existing, input, category, supplier, stock)) = &row.product else { continue };
        let mut input = input.clone();
        if let Some(name) = category {
            let id = match categories.get(&normalize(name)) {
                Some(id) => *id,
                None => {
                    let id = catalog::category_create(conn, name, now)?;
                    categories.insert(normalize(name), id);
                    id
                }
            };
            input.category_id = Some(id);
        }
        if let Some(name) = supplier {
            let id = match suppliers.get(&normalize(name)) {
                Some(id) => *id,
                None => {
                    let s = catalog::SupplierInput { name: name.clone(), active: true, ..Default::default() };
                    let id = catalog::supplier_create(conn, &s, now)?;
                    suppliers.insert(normalize(name), id);
                    id
                }
            };
            input.supplier_id = Some(id);
        }
        let id = match existing {
            Some(id) => {
                catalog::product_update(conn, *id, &input, now)?;
                *id
            }
            None => catalog::product_create(conn, &input, now)?,
        };
        if let Some(units) = stock {
            counted.push((id, *units));
        }
    }
    let saved = crate::db::docs::count(conn, "Importación", &counted, today, now)?;
    crate::db::audit::record(
        conn,
        now,
        "import",
        None,
        "products",
        None,
        Some(&serde_json::json!({ "created": plan.created, "updated": plan.updated, "skipped": plan.skipped })),
    )?;
    Ok(saved.map(|s| s.number))
}

/// A plain-text report of a plan, for `--import-products` and the log.
pub fn report(plan: &Plan, applied: Option<&Option<String>>) -> String {
    let mut out = String::new();
    out.push_str(&format!("Columns found: {}\n", plan.columns.iter().map(|(f, h)| format!("{f} = \"{h}\"")).collect::<Vec<_>>().join(", ")));
    out.push_str(&format!("Not in the file: {}\n", plan.missing.join(", ")));
    out.push_str(&format!("New: {}  Updated: {}  Skipped: {}  With stock: {}\n", plan.created, plan.updated, plan.skipped, plan.stock_rows));
    if !plan.new_categories.is_empty() {
        out.push_str(&format!("New categories: {}\n", plan.new_categories.join(", ")));
    }
    if !plan.new_suppliers.is_empty() {
        out.push_str(&format!("New suppliers: {}\n", plan.new_suppliers.join(", ")));
    }
    out.push('\n');
    for row in &plan.rows {
        let action = match row.action {
            Action::Create => "NEW ",
            Action::Update => "UPD ",
            Action::Skip => "SKIP",
        };
        out.push_str(&format!("line {:>4}  {action}  {}", row.line, row.title));
        if !row.changes.is_empty() {
            out.push_str(&format!("  [{}]", row.changes.join("; ")));
        }
        if !row.warnings.is_empty() {
            out.push_str(&format!("  !! {}", row.warnings.join("; ")));
        }
        out.push('\n');
    }
    match applied {
        Some(Some(number)) => out.push_str(&format!("\nApplied. Stock set by the count document {number}.\n")),
        Some(None) => out.push_str("\nApplied. The stock already matched the file.\n"),
        None => out.push_str("\nDry run: nothing was written. Run again with --apply to write it.\n"),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::docs::tests::{today, NOW};
    use crate::db::Db;

    const FILE: &str = "Nombre;Sabor/Tamaño;Código de barras;Coste;PVP;Stock;Categoría;Proveedor;Mínimo\r\n\
Proteína Whey;Chocolate 2 kg;8400000000017;30,00;49,90;12;Proteína;Nutri Levante;3\r\n\
Creatina;500 g;8400000000018;12;24,90;5;Creatina;Nutri Levante;\r\n\
;;;;;;;;\r\n\
Guantes;Talla M;;8;19,00;x;Accesorios;;\r\n\
Proteína Whey;Chocolate 2 kg;8400000000017;30;49,90;1;;;\r\n\
;Sin nombre;;1;2;;;;\r\n";

    #[test]
    fn a_spanish_csv_is_planned_then_applied() {
        let db = Db::memory();
        let mut conn = db.lock();
        let table = read_table(FILE.as_bytes(), "lista.csv").unwrap();
        assert_eq!(table.rows.len(), 5, "the empty row is dropped");
        let plan = plan(&conn, &table).unwrap();
        assert_eq!((plan.created, plan.updated, plan.skipped), (3, 0, 2));
        assert_eq!(plan.new_categories, vec!["Proteína", "Creatina", "Accesorios"]);
        assert_eq!(plan.new_suppliers, vec!["Nutri Levante"]);
        // A wrong check digit drops the barcode; a wrong stock is reported.
        assert!(plan.rows[1].warnings[0].starts_with("import.w_bad_ean"));
        assert!(plan.rows[2].warnings[0].starts_with("import.w_bad_number"));
        assert_eq!(plan.rows[3].warnings, vec!["import.w_repeated"]);
        assert_eq!(plan.rows[4].warnings, vec!["import.w_no_name"]);
        // Nothing written by the dry run.
        assert_eq!(catalog::products(&conn).unwrap().len(), 0);
        let tx = conn.transaction().unwrap();
        let number = apply(&tx, &plan, today(), NOW).unwrap();
        tx.commit().unwrap();
        assert_eq!(number.as_deref(), Some("I2026-0001"));
        let products = crate::stock::product_list(&conn, today()).unwrap();
        assert_eq!(products.len(), 3);
        let whey = products.iter().find(|p| p.product.data.ean == "8400000000017").unwrap();
        assert_eq!((whey.stock, whey.product.data.cost_cents, whey.product.data.price_cents, whey.product.data.min_stock), (12, 3000, 4990, 3));
        assert_eq!(whey.stock_value_cents, 12 * 3000);
        assert_eq!(whey.product.category.as_deref(), Some("Proteína"));
        // Importing again updates instead of duplicating, and sets the stock.
        let again = read_table("Nombre;Código de barras;PVP;Stock\nProteína Whey;8400000000017;52,90;10\n".as_bytes(), "x.csv").unwrap();
        let plan2 = super::plan(&conn, &again).unwrap();
        assert_eq!((plan2.created, plan2.updated), (0, 1));
        let tx = conn.transaction().unwrap();
        apply(&tx, &plan2, today(), NOW).unwrap();
        tx.commit().unwrap();
        let whey = crate::stock::product_list(&conn, today()).unwrap().into_iter().find(|p| p.product.data.ean == "8400000000017").unwrap();
        assert_eq!((whey.stock, whey.product.data.price_cents), (10, 5290));
        // A product without codes is found again by name and flavour/size.
        let gloves = read_table("Nombre;Sabor/Tamaño;Stock
guantes;talla m;4
".as_bytes(), "g.csv").unwrap();
        let plan3 = super::plan(&conn, &gloves).unwrap();
        assert_eq!((plan3.created, plan3.updated), (0, 1));
    }

    #[test]
    fn money_columns_and_titles_are_understood() {
        assert_eq!(parse_money("1.234,50"), Some(123450));
        assert_eq!(parse_money("35.5"), Some(3550));
        assert_eq!(parse_money("35 €"), Some(3500));
        assert_eq!(parse_money("abc"), None);
        assert_eq!(parse_units("12"), Some(12));
        assert_eq!(parse_units("1,5"), None);
        let map = mapping(&["Artículo".into(), "Cod. Barras".into(), "Precio venta".into(), "Existencias".into()]);
        assert_eq!((map["name"], map["ean"], map["price"], map["stock"]), (0, 1, 2, 3));
        assert_eq!(normalize("Código  de BARRAS"), "codigo de barras");
    }
}
