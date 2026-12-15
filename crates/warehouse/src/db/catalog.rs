//! Categories, suppliers and products: reading, checking and writing them.
//! Every change is written to the audit log in the same transaction.

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::audit;
use crate::web::ApiError;

pub type Result<T> = std::result::Result<T, ApiError>;

fn bad(key: &str) -> ApiError {
    ApiError::bad_request(key)
}

// ------------------------------------------------------------- categories

#[derive(Debug, Clone, Serialize)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub position: i64,
    pub products: i64,
}

pub fn categories(conn: &Connection) -> rusqlite::Result<Vec<Category>> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.name, c.position, (SELECT count(*) FROM products p WHERE p.category_id = c.id)
         FROM categories c ORDER BY c.position, c.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |r| Ok(Category { id: r.get(0)?, name: r.get(1)?, position: r.get(2)?, products: r.get(3)? }))?;
    rows.collect()
}

fn category_name_free(conn: &Connection, name: &str, except: i64) -> rusqlite::Result<bool> {
    let taken: Option<i64> = conn
        .query_row("SELECT id FROM categories WHERE name = ?1 COLLATE NOCASE AND id <> ?2", params![name, except], |r| r.get(0))
        .optional()?;
    Ok(taken.is_none())
}

pub fn category_create(conn: &Connection, name: &str, now: &str) -> Result<i64> {
    let name = name.trim();
    if name.is_empty() {
        return Err(bad("error.name_empty"));
    }
    if !category_name_free(conn, name, 0)? {
        return Err(bad("error.category_exists"));
    }
    let position: i64 = conn.query_row("SELECT coalesce(max(position), 0) + 1 FROM categories", [], |r| r.get(0))?;
    conn.execute("INSERT INTO categories(name, position) VALUES (?1, ?2)", params![name, position])?;
    let id = conn.last_insert_rowid();
    audit::record(conn, now, "category", Some(id), "create", None, Some(&json!({ "name": name })))?;
    Ok(id)
}

pub fn category_rename(conn: &Connection, id: i64, name: &str, now: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(bad("error.name_empty"));
    }
    let before: String = conn
        .query_row("SELECT name FROM categories WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| ApiError::not_found("error.not_found"))?;
    if !category_name_free(conn, name, id)? {
        return Err(bad("error.category_exists"));
    }
    conn.execute("UPDATE categories SET name = ?1 WHERE id = ?2", params![name, id])?;
    audit::record(conn, now, "category", Some(id), "rename", Some(&json!({ "name": before })), Some(&json!({ "name": name })))?;
    Ok(())
}

/// Remove a category; its products keep everything else and lose the category.
pub fn category_delete(conn: &Connection, id: i64, now: &str) -> Result<()> {
    let name: String = conn
        .query_row("SELECT name FROM categories WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| ApiError::not_found("error.not_found"))?;
    conn.execute("UPDATE products SET category_id = NULL WHERE category_id = ?1", [id])?;
    conn.execute("DELETE FROM categories WHERE id = ?1", [id])?;
    audit::record(conn, now, "category", Some(id), "delete", Some(&json!({ "name": name })), None)?;
    Ok(())
}

/// Move a category one place up (`-1`) or down (`1`) in the list.
pub fn category_move(conn: &Connection, id: i64, delta: i64) -> Result<()> {
    let list = categories(conn)?;
    let Some(index) = list.iter().position(|c| c.id == id) else {
        return Err(ApiError::not_found("error.not_found"));
    };
    let target = index as i64 + delta.signum();
    if target < 0 || target >= list.len() as i64 {
        return Ok(());
    }
    let mut order: Vec<i64> = list.iter().map(|c| c.id).collect();
    order.swap(index, target as usize);
    for (position, id) in order.iter().enumerate() {
        conn.execute("UPDATE categories SET position = ?1 WHERE id = ?2", params![position as i64 + 1, id])?;
    }
    Ok(())
}

// -------------------------------------------------------------- suppliers

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SupplierInput {
    pub name: String,
    pub nif: String,
    pub contact: String,
    pub phone: String,
    pub email: String,
    pub web: String,
    pub address: String,
    pub payment_terms: String,
    pub delivery_days: String,
    pub notes: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Supplier {
    pub id: i64,
    #[serde(flatten)]
    pub data: SupplierInput,
    pub products: i64,
    pub created_at: String,
    pub updated_at: String,
}

const SUPPLIER_COLUMNS: &str = "s.id, s.name, s.nif, s.contact, s.phone, s.email, s.web, s.address, s.payment_terms,
     s.delivery_days, s.notes, s.active, s.created_at, s.updated_at,
     (SELECT count(*) FROM products p WHERE p.supplier_id = s.id)";

fn supplier_row(r: &Row) -> rusqlite::Result<Supplier> {
    Ok(Supplier {
        id: r.get(0)?,
        data: SupplierInput {
            name: r.get(1)?,
            nif: r.get(2)?,
            contact: r.get(3)?,
            phone: r.get(4)?,
            email: r.get(5)?,
            web: r.get(6)?,
            address: r.get(7)?,
            payment_terms: r.get(8)?,
            delivery_days: r.get(9)?,
            notes: r.get(10)?,
            active: r.get(11)?,
        },
        created_at: r.get(12)?,
        updated_at: r.get(13)?,
        products: r.get(14)?,
    })
}

pub fn suppliers(conn: &Connection) -> rusqlite::Result<Vec<Supplier>> {
    let mut stmt = conn.prepare(&format!("SELECT {SUPPLIER_COLUMNS} FROM suppliers s ORDER BY s.name COLLATE NOCASE"))?;
    let rows = stmt.query_map([], supplier_row)?;
    rows.collect()
}

pub fn supplier(conn: &Connection, id: i64) -> Result<Supplier> {
    conn.query_row(&format!("SELECT {SUPPLIER_COLUMNS} FROM suppliers s WHERE s.id = ?1"), [id], supplier_row)
        .optional()?
        .ok_or_else(|| ApiError::not_found("error.not_found"))
}

fn clean_supplier(input: &SupplierInput) -> Result<SupplierInput> {
    let mut s = input.clone();
    for field in [
        &mut s.name, &mut s.nif, &mut s.contact, &mut s.phone, &mut s.email, &mut s.web, &mut s.address,
        &mut s.payment_terms, &mut s.delivery_days,
    ] {
        *field = field.trim().to_string();
    }
    s.notes = s.notes.trim_end().to_string();
    s.nif = s.nif.to_uppercase();
    if s.name.is_empty() {
        return Err(bad("error.name_empty"));
    }
    if !s.email.is_empty() && (!s.email.contains('@') || s.email.contains(' ')) {
        return Err(bad("error.email_invalid"));
    }
    Ok(s)
}

pub fn supplier_create(conn: &Connection, input: &SupplierInput, now: &str) -> Result<i64> {
    let s = clean_supplier(input)?;
    conn.execute(
        "INSERT INTO suppliers(name, nif, contact, phone, email, web, address, payment_terms, delivery_days, notes, active, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
        params![s.name, s.nif, s.contact, s.phone, s.email, s.web, s.address, s.payment_terms, s.delivery_days, s.notes, s.active, now],
    )?;
    let id = conn.last_insert_rowid();
    audit::record(conn, now, "supplier", Some(id), "create", None, Some(&json!(s)))?;
    Ok(id)
}

pub fn supplier_update(conn: &Connection, id: i64, input: &SupplierInput, now: &str) -> Result<()> {
    let before = supplier(conn, id)?.data;
    let s = clean_supplier(input)?;
    conn.execute(
        "UPDATE suppliers SET name = ?1, nif = ?2, contact = ?3, phone = ?4, email = ?5, web = ?6, address = ?7,
         payment_terms = ?8, delivery_days = ?9, notes = ?10, active = ?11, updated_at = ?12 WHERE id = ?13",
        params![s.name, s.nif, s.contact, s.phone, s.email, s.web, s.address, s.payment_terms, s.delivery_days, s.notes, s.active, now, id],
    )?;
    let (before, after) = changed_fields(&json!(before), &json!(s));
    if !after.is_empty() {
        audit::record(conn, now, "supplier", Some(id), "update", Some(&Value::Object(before)), Some(&Value::Object(after)))?;
    }
    Ok(())
}

/// Only the fields that differ, as two objects (before, after).
pub fn changed_fields(before: &Value, after: &Value) -> (serde_json::Map<String, Value>, serde_json::Map<String, Value>) {
    let mut b = serde_json::Map::new();
    let mut a = serde_json::Map::new();
    if let (Some(before), Some(after)) = (before.as_object(), after.as_object()) {
        for (key, value) in after {
            let old = before.get(key).cloned().unwrap_or(Value::Null);
            if &old != value {
                b.insert(key.clone(), old);
                a.insert(key.clone(), value.clone());
            }
        }
    }
    (b, a)
}

// --------------------------------------------------------------- products

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProductInput {
    pub sku: String,
    pub ean: String,
    pub name: String,
    pub brand: String,
    pub variant: String,
    pub category_id: Option<i64>,
    pub supplier_id: Option<i64>,
    pub cost_cents: i64,
    pub price_cents: i64,
    pub min_stock: i64,
    pub target_stock: i64,
    pub location: String,
    pub notes: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Product {
    pub id: i64,
    #[serde(flatten)]
    pub data: ProductInput,
    pub avg_cost_cents: i64,
    pub photo_version: i64,
    pub category: Option<String>,
    pub supplier: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

const PRODUCT_COLUMNS: &str = "p.id, p.sku, p.ean, p.name, p.brand, p.variant, p.category_id, p.supplier_id, p.cost_cents,
     p.price_cents, p.min_stock, p.target_stock, p.location, p.notes, p.active, p.avg_cost_cents, p.photo_version,
     c.name, s.name, p.created_at, p.updated_at";

const PRODUCT_FROM: &str = "products p LEFT JOIN categories c ON c.id = p.category_id LEFT JOIN suppliers s ON s.id = p.supplier_id";

fn product_row(r: &Row) -> rusqlite::Result<Product> {
    Ok(Product {
        id: r.get(0)?,
        data: ProductInput {
            sku: r.get(1)?,
            ean: r.get(2)?,
            name: r.get(3)?,
            brand: r.get(4)?,
            variant: r.get(5)?,
            category_id: r.get(6)?,
            supplier_id: r.get(7)?,
            cost_cents: r.get(8)?,
            price_cents: r.get(9)?,
            min_stock: r.get(10)?,
            target_stock: r.get(11)?,
            location: r.get(12)?,
            notes: r.get(13)?,
            active: r.get(14)?,
        },
        avg_cost_cents: r.get(15)?,
        photo_version: r.get(16)?,
        category: r.get(17)?,
        supplier: r.get(18)?,
        created_at: r.get(19)?,
        updated_at: r.get(20)?,
    })
}

pub fn products(conn: &Connection) -> rusqlite::Result<Vec<Product>> {
    let mut stmt = conn.prepare(&format!("SELECT {PRODUCT_COLUMNS} FROM {PRODUCT_FROM} ORDER BY p.name COLLATE NOCASE, p.variant"))?;
    let rows = stmt.query_map([], product_row)?;
    rows.collect()
}

pub fn product(conn: &Connection, id: i64) -> Result<Product> {
    conn.query_row(&format!("SELECT {PRODUCT_COLUMNS} FROM {PRODUCT_FROM} WHERE p.id = ?1"), [id], product_row)
        .optional()?
        .ok_or_else(|| ApiError::not_found("error.not_found"))
}

/// The product with this barcode or internal code (exact match).
pub fn product_by_code(conn: &Connection, code: &str) -> rusqlite::Result<Option<i64>> {
    let code = code.trim();
    if code.is_empty() {
        return Ok(None);
    }
    conn.query_row(
        "SELECT id FROM products WHERE (ean <> '' AND ean = ?1) OR sku = ?1 COLLATE NOCASE ORDER BY active DESC LIMIT 1",
        [code],
        |r| r.get(0),
    )
    .optional()
}

/// The check digit of a GTIN (EAN-8, UPC-A, EAN-13, GTIN-14) is right.
pub fn gtin_valid(code: &str) -> bool {
    if !matches!(code.len(), 8 | 12 | 13 | 14) || !code.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let digits: Vec<u32> = code.bytes().map(|b| (b - b'0') as u32).collect();
    let (body, check) = digits.split_at(digits.len() - 1);
    // From the right, weights 3, 1, 3, 1 ... on the body.
    let sum: u32 = body.iter().rev().enumerate().map(|(i, d)| if i % 2 == 0 { d * 3 } else { *d }).sum();
    (10 - sum % 10) % 10 == check[0]
}

fn clean_product(conn: &Connection, input: &ProductInput, id: i64) -> Result<ProductInput> {
    let mut p = input.clone();
    for field in [&mut p.sku, &mut p.ean, &mut p.name, &mut p.brand, &mut p.variant, &mut p.location] {
        *field = field.trim().to_string();
    }
    p.notes = p.notes.trim_end().to_string();
    p.ean = p.ean.replace(' ', "");
    if p.name.is_empty() {
        return Err(bad("error.name_empty"));
    }
    if !p.ean.is_empty() && !gtin_valid(&p.ean) {
        return Err(bad("error.ean_invalid"));
    }
    if p.cost_cents < 0 || p.price_cents < 0 {
        return Err(bad("error.amount_invalid"));
    }
    if p.min_stock < 0 || p.target_stock < 0 {
        return Err(bad("error.qty_invalid"));
    }
    if !p.ean.is_empty() {
        let taken: Option<i64> = conn
            .query_row("SELECT id FROM products WHERE ean = ?1 AND id <> ?2", params![p.ean, id], |r| r.get(0))
            .optional()?;
        if taken.is_some() {
            return Err(ApiError::conflict("error.ean_taken"));
        }
    }
    if !p.sku.is_empty() {
        let taken: Option<i64> = conn
            .query_row("SELECT id FROM products WHERE sku = ?1 COLLATE NOCASE AND id <> ?2", params![p.sku, id], |r| r.get(0))
            .optional()?;
        if taken.is_some() {
            return Err(ApiError::conflict("error.sku_taken"));
        }
    }
    for (table, value) in [("categories", p.category_id), ("suppliers", p.supplier_id)] {
        if let Some(value) = value {
            let found: Option<i64> =
                conn.query_row(&format!("SELECT id FROM {table} WHERE id = ?1"), [value], |r| r.get(0)).optional()?;
            if found.is_none() {
                return Err(bad("error.not_found"));
            }
        }
    }
    Ok(p)
}

/// The internal code given to a product created without one: `P` and the
/// product number, five digits (`P00042`). Never taken by another product.
fn generated_sku(conn: &Connection, id: i64) -> rusqlite::Result<String> {
    let mut n = id;
    loop {
        let sku = format!("P{n:05}");
        let taken: Option<i64> =
            conn.query_row("SELECT id FROM products WHERE sku = ?1 COLLATE NOCASE AND id <> ?2", params![sku, id], |r| r.get(0)).optional()?;
        if taken.is_none() {
            return Ok(sku);
        }
        n += 100000;
    }
}

pub fn product_create(conn: &Connection, input: &ProductInput, now: &str) -> Result<i64> {
    let mut p = clean_product(conn, input, 0)?;
    // A temporary unique code until the id is known.
    let temporary = format!("~new-{now}-{}", p.name.len());
    conn.execute(
        "INSERT INTO products(sku, ean, name, brand, variant, category_id, supplier_id, cost_cents, avg_cost_cents, price_cents,
                              min_stock, target_stock, location, notes, active, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)",
        params![
            if p.sku.is_empty() { temporary.as_str() } else { p.sku.as_str() },
            p.ean, p.name, p.brand, p.variant, p.category_id, p.supplier_id, p.cost_cents, p.price_cents,
            p.min_stock, p.target_stock, p.location, p.notes, p.active, now
        ],
    )?;
    let id = conn.last_insert_rowid();
    if p.sku.is_empty() {
        p.sku = generated_sku(conn, id)?;
        conn.execute("UPDATE products SET sku = ?1 WHERE id = ?2", params![p.sku, id])?;
    }
    audit::record(conn, now, "product", Some(id), "create", None, Some(&json!(p)))?;
    Ok(id)
}

pub fn product_update(conn: &Connection, id: i64, input: &ProductInput, now: &str) -> Result<()> {
    let before = product(conn, id)?.data;
    let mut p = clean_product(conn, input, id)?;
    if p.sku.is_empty() {
        p.sku = generated_sku(conn, id)?;
    }
    conn.execute(
        "UPDATE products SET sku = ?1, ean = ?2, name = ?3, brand = ?4, variant = ?5, category_id = ?6, supplier_id = ?7,
         cost_cents = ?8, price_cents = ?9, min_stock = ?10, target_stock = ?11, location = ?12, notes = ?13, active = ?14,
         updated_at = ?15 WHERE id = ?16",
        params![
            p.sku, p.ean, p.name, p.brand, p.variant, p.category_id, p.supplier_id, p.cost_cents, p.price_cents,
            p.min_stock, p.target_stock, p.location, p.notes, p.active, now, id
        ],
    )?;
    // A product without movements has no average cost yet: it follows the
    // purchase price typed on the card.
    if !has_movements(conn, id)? {
        conn.execute("UPDATE products SET avg_cost_cents = cost_cents WHERE id = ?1", [id])?;
    }
    let (before, after) = changed_fields(&json!(before), &json!(p));
    if !after.is_empty() {
        audit::record(conn, now, "product", Some(id), "update", Some(&Value::Object(before)), Some(&Value::Object(after)))?;
    }
    Ok(())
}

/// Another flavour or size of the same product: everything copied except
/// the codes, the photo and the stock; the variant gets "(copia)".
pub fn product_duplicate(conn: &Connection, id: i64, copy_word: &str, now: &str) -> Result<i64> {
    let source = product(conn, id)?.data;
    let copy = ProductInput {
        sku: String::new(),
        ean: String::new(),
        variant: if source.variant.is_empty() { format!("({copy_word})") } else { format!("{} ({copy_word})", source.variant) },
        ..source
    };
    let new_id = product_create(conn, &copy, now)?;
    audit::record(conn, now, "product", Some(new_id), "duplicate", None, Some(&json!({ "from": id })))?;
    Ok(new_id)
}

/// The product appears in a document (receipt, sale, adjustment, order).
pub fn has_movements(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    let ledger: bool = conn.query_row(
        "SELECT count(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'document_lines'",
        [],
        |r| r.get(0),
    )?;
    if !ledger {
        return Ok(false);
    }
    conn.query_row("SELECT count(*) > 0 FROM document_lines WHERE product_id = ?1", [id], |r| r.get(0))
}

/// Delete a product typed by mistake. One that appears in any document is
/// never deleted, only switched off.
pub fn product_delete(conn: &Connection, id: i64, now: &str) -> Result<()> {
    let before = product(conn, id)?;
    if has_movements(conn, id)? {
        return Err(ApiError::conflict("error.product_has_movements"));
    }
    conn.execute("DELETE FROM products WHERE id = ?1", [id])?;
    audit::record(conn, now, "product", Some(id), "delete", Some(&json!(before.data)), None)?;
    Ok(())
}

pub fn product_photo_changed(conn: &Connection, id: i64, present: bool, now: &str) -> Result<i64> {
    let version: i64 = if present {
        conn.query_row("SELECT photo_version FROM products WHERE id = ?1", [id], |r| r.get::<_, i64>(0)).optional()?.unwrap_or(0).abs() + 1
    } else {
        0
    };
    conn.execute("UPDATE products SET photo_version = ?1, updated_at = ?2 WHERE id = ?3", params![version, now, id])?;
    audit::record(conn, now, "product", Some(id), if present { "photo" } else { "photo_removed" }, None, None)?;
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    const NOW: &str = "2026-12-15T10:00:00";

    fn protein() -> ProductInput {
        ProductInput {
            name: "Whey Protein".into(),
            brand: "Marca A".into(),
            variant: "Chocolate 2 kg".into(),
            ean: "8400000000017".into(),
            cost_cents: 3000,
            price_cents: 4990,
            min_stock: 3,
            active: true,
            ..Default::default()
        }
    }

    #[test]
    fn barcodes_are_checked_by_their_check_digit() {
        assert!(gtin_valid("8400000000017"));
        assert!(gtin_valid("4006381333931"));
        assert!(gtin_valid("96385074"));
        assert!(gtin_valid("036000291452"));
        assert!(!gtin_valid("4006381333932"));
        assert!(!gtin_valid("40063813339"));
        assert!(!gtin_valid("400638133393a"));
        assert!(!gtin_valid(""));
    }

    #[test]
    fn products_get_a_code_and_unique_barcodes() {
        let db = Db::memory();
        let conn = db.lock();
        let id = product_create(&conn, &protein(), NOW).unwrap();
        let p = product(&conn, id).unwrap();
        assert_eq!(p.data.sku, format!("P{id:05}"));
        // With no movements the average cost follows the purchase price.
        assert_eq!(p.avg_cost_cents, 3000);
        // The same barcode twice is refused; an empty one is not compared.
        let err = product_create(&conn, &protein(), NOW).unwrap_err();
        assert_eq!(err.message, "error.ean_taken");
        let no_code = ProductInput { ean: String::new(), ..protein() };
        product_create(&conn, &no_code, NOW).unwrap();
        product_create(&conn, &no_code, NOW).unwrap();
        // A wrong check digit and an empty name are refused.
        assert_eq!(product_create(&conn, &ProductInput { ean: "8400000000018".into(), ..protein() }, NOW).unwrap_err().message, "error.ean_invalid");
        assert_eq!(product_create(&conn, &ProductInput { name: " ".into(), ..no_code.clone() }, NOW).unwrap_err().message, "error.name_empty");
        // Found by barcode and by internal code.
        assert_eq!(product_by_code(&conn, "8400000000017").unwrap(), Some(id));
        assert_eq!(product_by_code(&conn, &format!("p{id:05}")).unwrap(), Some(id));
        assert_eq!(product_by_code(&conn, "").unwrap(), None);
    }

    #[test]
    fn updates_are_audited_field_by_field_and_duplicates_drop_the_codes() {
        let db = Db::memory();
        let conn = db.lock();
        let id = product_create(&conn, &protein(), NOW).unwrap();
        let mut changed = protein();
        changed.price_cents = 5490;
        changed.sku = product(&conn, id).unwrap().data.sku;
        product_update(&conn, id, &changed, NOW).unwrap();
        let log = audit::for_entity(&conn, "product", id, 10).unwrap();
        assert_eq!(log[0].action, "update");
        assert_eq!(log[0].before.as_ref().unwrap()["price_cents"], 4990);
        assert_eq!(log[0].after.as_ref().unwrap()["price_cents"], 5490);
        assert!(log[0].after.as_ref().unwrap().get("name").is_none(), "unchanged fields are not logged");

        let copy = product_duplicate(&conn, id, "copia", NOW).unwrap();
        let copy = product(&conn, copy).unwrap();
        assert_eq!(copy.data.ean, "");
        assert_ne!(copy.data.sku, changed.sku);
        assert_eq!(copy.data.variant, "Chocolate 2 kg (copia)");
        assert_eq!(copy.data.price_cents, 5490);
        // Without movements a product can be deleted.
        product_delete(&conn, copy.id, NOW).unwrap();
        assert!(product(&conn, copy.id).is_err());
    }

    #[test]
    fn categories_keep_their_order_and_names_are_unique() {
        let db = Db::memory();
        let conn = db.lock();
        let a = category_create(&conn, "Proteína", NOW).unwrap();
        let b = category_create(&conn, "Creatina", NOW).unwrap();
        assert_eq!(category_create(&conn, "proteína", NOW).unwrap_err().message, "error.category_exists");
        assert_eq!(categories(&conn).unwrap().iter().map(|c| c.id).collect::<Vec<_>>(), vec![a, b]);
        category_move(&conn, b, -1).unwrap();
        assert_eq!(categories(&conn).unwrap().iter().map(|c| c.id).collect::<Vec<_>>(), vec![b, a]);
        let id = product_create(&conn, &ProductInput { category_id: Some(a), ..protein() }, NOW).unwrap();
        category_delete(&conn, a, NOW).unwrap();
        assert_eq!(product(&conn, id).unwrap().data.category_id, None);
    }

    #[test]
    fn suppliers_need_a_name_and_count_their_products() {
        let db = Db::memory();
        let conn = db.lock();
        let input = SupplierInput { name: " Nutri Levante S.L. ".into(), nif: "b00000000".into(), active: true, ..Default::default() };
        let id = supplier_create(&conn, &input, NOW).unwrap();
        let s = supplier(&conn, id).unwrap();
        assert_eq!(s.data.name, "Nutri Levante S.L.");
        assert_eq!(s.data.nif, "B00000000");
        product_create(&conn, &ProductInput { supplier_id: Some(id), ..protein() }, NOW).unwrap();
        assert_eq!(suppliers(&conn).unwrap()[0].products, 1);
        assert_eq!(supplier_create(&conn, &SupplierInput::default(), NOW).unwrap_err().message, "error.name_empty");
        let bad_mail = SupplierInput { email: "no-at-sign".into(), ..input };
        assert_eq!(supplier_update(&conn, id, &bad_mail, NOW).unwrap_err().message, "error.email_invalid");
    }
}
