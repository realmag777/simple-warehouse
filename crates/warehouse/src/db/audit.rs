//! Audit log: what changed, when, the old value and the new value. The
//! program has one user, so there is no "who".

use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::Value;

pub fn record(
    conn: &Connection,
    at: &str,
    entity: &str,
    entity_id: Option<i64>,
    action: &str,
    before: Option<&Value>,
    after: Option<&Value>,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO audit(at, entity, entity_id, action, before_json, after_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![at, entity, entity_id, action, before.map(Value::to_string), after.map(Value::to_string)],
    )?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub id: i64,
    pub at: String,
    pub entity: String,
    pub entity_id: Option<i64>,
    pub action: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

fn entry(row: &rusqlite::Row) -> rusqlite::Result<Entry> {
    let before: Option<String> = row.get(5)?;
    let after: Option<String> = row.get(6)?;
    Ok(Entry {
        id: row.get(0)?,
        at: row.get(1)?,
        entity: row.get(2)?,
        entity_id: row.get(3)?,
        action: row.get(4)?,
        before: before.and_then(|text| serde_json::from_str(&text).ok()),
        after: after.and_then(|text| serde_json::from_str(&text).ok()),
    })
}

/// Latest changes of one thing (a product, a supplier, a document).
pub fn for_entity(conn: &Connection, entity: &str, entity_id: i64, limit: u32) -> rusqlite::Result<Vec<Entry>> {
    let mut stmt = conn.prepare(
        "SELECT id, at, entity, entity_id, action, before_json, after_json FROM audit
         WHERE entity = ?1 AND entity_id = ?2 ORDER BY id DESC LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![entity, entity_id, limit], entry)?;
    rows.collect()
}

/// Every entry between two dates (inclusive, `YYYY-MM-DD`), oldest first.
pub fn between(conn: &Connection, from: &str, to: &str) -> rusqlite::Result<Vec<Entry>> {
    let mut stmt = conn.prepare(
        "SELECT id, at, entity, entity_id, action, before_json, after_json FROM audit
         WHERE substr(at, 1, 10) BETWEEN ?1 AND ?2 ORDER BY id",
    )?;
    let rows = stmt.query_map(params![from, to], entry)?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn entries_are_kept_with_before_and_after() {
        let db = crate::db::Db::memory();
        let conn = db.lock();
        record(&conn, "2026-12-15T10:00:00", "product", Some(7), "update", Some(&json!({"price": 1})), Some(&json!({"price": 2}))).unwrap();
        record(&conn, "2026-12-16T10:00:00", "product", Some(8), "create", None, Some(&json!({}))).unwrap();
        let list = for_entity(&conn, "product", 7, 10).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].before.as_ref().unwrap()["price"], 1);
        assert_eq!(between(&conn, "2026-12-16", "2026-12-31").unwrap().len(), 1);
    }
}
