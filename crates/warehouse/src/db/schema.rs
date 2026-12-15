//! Database schema. The schema version lives in `PRAGMA user_version`.
//!
//! A new database is created at the baseline version in one step. Later
//! changes are added as migrations, each running once, inside a transaction,
//! in order, never by editing the baseline.

use rusqlite::{Connection, Transaction};

type Migration = fn(&Transaction) -> rusqlite::Result<()>;

/// Version of the schema created by `baseline`.
const BASELINE_VERSION: i64 = 1;

/// Changes made after the baseline; the first one brings version 2.
const MIGRATIONS: &[Migration] = &[];

pub const LATEST_VERSION: i64 = BASELINE_VERSION + MIGRATIONS.len() as i64;

pub fn migrate(conn: &mut Connection) -> anyhow::Result<()> {
    let mut current: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if current > LATEST_VERSION {
        // A newer program wrote this database; refuse to guess its layout.
        anyhow::bail!("database schema version {current} is newer than this program ({LATEST_VERSION})");
    }
    if current == 0 {
        let tx = conn.transaction()?;
        baseline(&tx)?;
        tx.pragma_update(None, "user_version", BASELINE_VERSION)?;
        tx.commit()?;
        log::info!("database created at schema version {BASELINE_VERSION}");
        current = BASELINE_VERSION;
    }
    for (index, migration) in MIGRATIONS.iter().enumerate() {
        let version = BASELINE_VERSION + index as i64 + 1;
        if version <= current {
            continue;
        }
        let tx = conn.transaction()?;
        migration(&tx)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        log::info!("database migrated to schema version {version}");
    }
    Ok(())
}

/// Version 1: settings kept in the database and the audit log.
fn baseline(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        r#"
        CREATE TABLE meta (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE audit (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            at          TEXT NOT NULL,
            entity      TEXT NOT NULL,
            entity_id   INTEGER,
            action      TEXT NOT NULL,
            before_json TEXT,
            after_json  TEXT
        );
        CREATE INDEX audit_entity ON audit(entity, entity_id);
        "#,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrating_twice_changes_nothing() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, LATEST_VERSION);
    }

    #[test]
    fn a_newer_database_is_refused() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", LATEST_VERSION + 1).unwrap();
        assert!(migrate(&mut conn).is_err());
    }
}
