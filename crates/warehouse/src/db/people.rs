//! People of the gym (staff, the owner's family) and what each one takes.
//!
//! What a person takes is an ordinary stock adjustment with the reason
//! "consumo" that names the person (`documents.person_id`): stock goes down
//! at average cost like any other adjustment, sales and their figures are
//! not touched. A cancelled record and its cancellation are both left out of
//! a person's totals.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::json;

use crate::db::audit;
use crate::web::ApiError;

pub type Result<T> = std::result::Result<T, ApiError>;

fn bad(key: &str) -> ApiError {
    ApiError::bad_request(key)
}

/// A person with what they took in a period.
#[derive(Debug, Serialize)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub active: bool,
    pub units: i64,
    /// At average cost (what it costs the gym).
    pub cost_cents: i64,
    /// At the sale price of the moment (what it would have cost at the counter).
    pub value_cents: i64,
}

/// Records that count: consumption in the person's name, neither cancelled
/// nor a cancellation.
const COUNTED: &str = "d.kind = 'adjustment' AND d.cancels IS NULL AND d.cancelled_by IS NULL";

/// Everybody, active first, with what they took between two dates (inclusive).
pub fn list(conn: &Connection, from: &str, to: &str) -> rusqlite::Result<Vec<Person>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT p.id, p.name, p.active,
                coalesce(sum(-l.qty), 0), coalesce(sum(-l.qty * l.unit_cost_cents), 0), coalesce(sum(-l.qty * l.list_price_cents), 0)
         FROM people p
         LEFT JOIN documents d ON d.person_id = p.id AND {COUNTED} AND d.date BETWEEN ?1 AND ?2
         LEFT JOIN document_lines l ON l.document_id = d.id
         GROUP BY p.id
         ORDER BY p.active DESC, p.name COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map(params![from, to], |r| {
        Ok(Person {
            id: r.get(0)?,
            name: r.get(1)?,
            active: r.get(2)?,
            units: r.get(3)?,
            cost_cents: r.get(4)?,
            value_cents: r.get(5)?,
        })
    })?;
    rows.collect()
}

/// One thing a person took.
#[derive(Debug, Serialize)]
pub struct Taken {
    pub document_id: i64,
    pub number: String,
    pub date: String,
    pub time: String,
    pub product_id: i64,
    pub name: String,
    pub variant: String,
    pub qty: i64,
    pub unit_cost_cents: i64,
    pub unit_price_cents: i64,
}

/// What a person took between two dates, newest first.
pub fn taken(conn: &Connection, person: i64, from: &str, to: &str) -> Result<Vec<Taken>> {
    let found: Option<i64> = conn.query_row("SELECT id FROM people WHERE id = ?1", [person], |r| r.get(0)).optional()?;
    if found.is_none() {
        return Err(ApiError::not_found("error.not_found"));
    }
    let prefix = crate::config::sales(conn)?.prefix;
    let mut stmt = conn.prepare(&format!(
        "SELECT d.id, d.kind, d.year, d.number, d.date, d.created_at, l.product_id, pr.name, pr.variant, -l.qty,
                l.unit_cost_cents, l.list_price_cents
         FROM documents d JOIN document_lines l ON l.document_id = d.id JOIN products pr ON pr.id = l.product_id
         WHERE d.person_id = ?1 AND {COUNTED} AND d.date BETWEEN ?2 AND ?3
         ORDER BY d.date DESC, d.id DESC, l.position"
    ))?;
    let rows = stmt.query_map(params![person, from, to], |r| {
        let kind: String = r.get(1)?;
        let created: String = r.get(5)?;
        Ok(Taken {
            document_id: r.get(0)?,
            number: crate::db::docs::display_number(&kind, r.get(2)?, r.get(3)?, &prefix),
            date: r.get(4)?,
            time: created.get(11..16).unwrap_or("").to_string(),
            product_id: r.get(6)?,
            name: r.get(7)?,
            variant: r.get(8)?,
            qty: r.get(9)?,
            unit_cost_cents: r.get(10)?,
            unit_price_cents: r.get(11)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn name_free(conn: &Connection, name: &str, except: i64) -> rusqlite::Result<bool> {
    let taken: Option<i64> = conn
        .query_row("SELECT id FROM people WHERE name = ?1 COLLATE NOCASE AND id <> ?2", params![name, except], |r| r.get(0))
        .optional()?;
    Ok(taken.is_none())
}

pub fn create(conn: &Connection, name: &str, now: &str) -> Result<i64> {
    let name: String = name.trim().chars().take(60).collect();
    if name.is_empty() {
        return Err(bad("error.name_empty"));
    }
    if !name_free(conn, &name, 0)? {
        return Err(bad("error.person_exists"));
    }
    conn.execute("INSERT INTO people(name, active, created_at, updated_at) VALUES (?1, 1, ?2, ?2)", params![name, now])?;
    let id = conn.last_insert_rowid();
    audit::record(conn, now, "person", Some(id), "create", None, Some(&json!({ "name": name })))?;
    Ok(id)
}

/// Rename a person or switch them off (their records stay).
pub fn update(conn: &Connection, id: i64, name: &str, active: bool, now: &str) -> Result<()> {
    let name: String = name.trim().chars().take(60).collect();
    if name.is_empty() {
        return Err(bad("error.name_empty"));
    }
    let before: (String, bool) = conn
        .query_row("SELECT name, active FROM people WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| ApiError::not_found("error.not_found"))?;
    if !name_free(conn, &name, id)? {
        return Err(bad("error.person_exists"));
    }
    conn.execute("UPDATE people SET name = ?1, active = ?2, updated_at = ?3 WHERE id = ?4", params![name, active, now, id])?;
    audit::record(
        conn,
        now,
        "person",
        Some(id),
        "update",
        Some(&json!({ "name": before.0, "active": before.1 })),
        Some(&json!({ "name": name, "active": active })),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::docs::{self, DocInput, LineInput};
    use crate::db::Db;

    const NOW: &str = "2026-12-15T10:00:00";

    fn take(conn: &Connection, person: i64, product: i64, qty: i64) -> docs::Result<docs::Saved> {
        let input = DocInput {
            kind: "adjustment".into(),
            date: docs::tests::today().to_string(),
            reason: "consumo".into(),
            person_id: Some(person),
            lines: vec![LineInput { product_id: product, qty: -qty, ..Default::default() }],
            ..Default::default()
        };
        docs::create(conn, &input, docs::tests::today(), NOW)
    }

    #[test]
    fn what_a_person_takes_lowers_stock_and_adds_up_in_their_folder() {
        let db = Db::memory();
        let conn = db.lock();
        let (supplier, whey, bars) = docs::tests::setup(&conn);
        docs::tests::receipt(&conn, supplier, &docs::tests::today().to_string(), &[(whey, 10, 3000), (bars, 24, 110)]);
        let ana = create(&conn, "Ana", NOW).unwrap();
        let hijo = create(&conn, "Hijo", NOW).unwrap();
        assert_eq!(create(&conn, " ana ", NOW).unwrap_err().message, "error.person_exists");
        assert_eq!(create(&conn, "  ", NOW).unwrap_err().message, "error.name_empty");

        take(&conn, ana, bars, 2).unwrap();
        let second = take(&conn, ana, whey, 1).unwrap();
        take(&conn, hijo, bars, 1).unwrap();
        assert_eq!(crate::stock::stock_of(&conn, bars).unwrap(), 21);

        let day = docs::tests::today().to_string();
        let people = list(&conn, &day, &day).unwrap();
        let a = people.iter().find(|p| p.id == ana).unwrap();
        assert_eq!((a.units, a.cost_cents), (3, 2 * 110 + 3000));
        let price_bars: i64 = conn.query_row("SELECT price_cents FROM products WHERE id = ?1", [bars], |r| r.get(0)).unwrap();
        let price_whey: i64 = conn.query_row("SELECT price_cents FROM products WHERE id = ?1", [whey], |r| r.get(0)).unwrap();
        assert_eq!(a.value_cents, 2 * price_bars + price_whey);
        assert_eq!(taken(&conn, ana, &day, &day).unwrap().len(), 2);

        // A cancelled record leaves the folder, the cancellation names the person too.
        let reversal = docs::cancel(&conn, second.id, "error", docs::tests::today(), NOW).unwrap();
        let rev = docs::get(&conn, reversal.id).unwrap();
        assert_eq!(rev.person_id, Some(ana));
        let a = list(&conn, &day, &day).unwrap().into_iter().find(|p| p.id == ana).unwrap();
        assert_eq!((a.units, a.cost_cents), (2, 2 * 110));
        assert_eq!(crate::stock::stock_of(&conn, whey).unwrap(), 10);

        // Only "consumo" adjustments carry a person, and only active people.
        let mut wrong = DocInput {
            kind: "adjustment".into(),
            date: day.clone(),
            reason: "merma".into(),
            person_id: Some(ana),
            lines: vec![LineInput { product_id: bars, qty: -1, ..Default::default() }],
            ..Default::default()
        };
        assert_eq!(docs::create(&conn, &wrong, docs::tests::today(), NOW).unwrap_err().message, "error.person_only_consumo");
        update(&conn, hijo, "Hijo", false, NOW).unwrap();
        wrong.reason = "consumo".into();
        wrong.person_id = Some(hijo);
        assert_eq!(docs::create(&conn, &wrong, docs::tests::today(), NOW).unwrap_err().message, "error.person_unknown");

        // Sales figures are untouched.
        let (sales, _) = docs::sales_between(&conn, &day, &day).unwrap();
        assert_eq!(sales, 0);
        // The document list names the person.
        let row = docs::list(&conn).unwrap().into_iter().find(|r| r.id == second.id).unwrap();
        assert_eq!(row.party, "Ana");
    }
}
