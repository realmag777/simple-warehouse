//! Plain SQLite database (`data\almacen.db`): open, migrate, small helpers.
//! No encryption: the club must always be able to open its own data with any
//! SQLite tool.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, OptionalExtension};

pub mod audit;
pub mod catalog;
pub mod docs;
pub mod people;
pub(crate) mod schema;

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    /// Open (or create) the database and bring its schema up to date. A file
    /// that is not a readable SQLite database is left untouched.
    pub fn open(path: &Path) -> anyhow::Result<Db> {
        let mut conn = open_connection(path)?;
        schema::migrate(&mut conn)?;
        Ok(Db { conn: Mutex::new(conn) })
    }

    /// An in-memory database at the latest schema, for tests.
    #[cfg(test)]
    pub fn memory() -> Db {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        schema::migrate(&mut conn).unwrap();
        Db { conn: Mutex::new(conn) }
    }

    /// Lock the connection. A poisoned lock is recovered: SQLite keeps its own
    /// consistency, a panic in one request must not stop the program.
    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Open a connection and prove that the file is readable, without migrating.
pub fn open_connection(path: &Path) -> anyhow::Result<Connection> {
    let conn = Connection::open(path)?;
    // The first real read fails when the file is not a database.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get::<_, i64>(0))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(conn)
}

/// Read a value from the `meta` table.
pub fn meta_get(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| row.get(0)).optional()
}

/// Insert or replace a value in the `meta` table.
pub fn meta_set(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO meta(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}

/// A JSON value kept in `meta`, or `None` when absent or unreadable.
pub fn meta_json<T: serde::de::DeserializeOwned>(conn: &Connection, key: &str) -> rusqlite::Result<Option<T>> {
    Ok(meta_get(conn, key)?.and_then(|text| serde_json::from_str(&text).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn temp_db(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("almacen-db-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("almacen.db")
    }

    #[test]
    fn new_database_is_plain_sqlite_at_the_latest_version() {
        let path = temp_db("plain");
        {
            let db = Db::open(&path).unwrap();
            meta_set(&db.lock(), "probe", "hello").unwrap();
        }
        assert!(fs::read(&path).unwrap().starts_with(b"SQLite format 3"));
        let db = Db::open(&path).unwrap();
        assert_eq!(meta_get(&db.lock(), "probe").unwrap().as_deref(), Some("hello"));
        let version: i64 = db.lock().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, schema::LATEST_VERSION);
        drop(db);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_file_that_is_not_a_database_is_rejected_and_untouched() {
        let path = temp_db("garbage");
        fs::write(&path, vec![0x42u8; 8192]).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(Db::open(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
