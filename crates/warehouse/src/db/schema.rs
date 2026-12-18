//! Database schema of the shop catalogue. The schema version lives in
//! `PRAGMA user_version`.
//!
//! A new database is created at the baseline version in one step. Later
//! changes are added as migrations, each running once, inside a transaction,
//! in order, never by editing the baseline.
//!
//! This is the simple catalogue (branch `master2`); it keeps its data in its
//! own file (`data\tienda.db`) and never opens the database of the complete
//! version (`data\almacen.db`, branch `main`).

use rusqlite::{Connection, Transaction};

type Migration = fn(&Transaction) -> rusqlite::Result<()>;

/// Version of the schema created by `baseline`.
const BASELINE_VERSION: i64 = 1;

/// Changes made after the baseline; the first one brings version 2.
const MIGRATIONS: &[Migration] = &[who, sellers];

/// Version 2: who a sale went to or who took a product for own use, as the
/// name typed or picked at the counter (empty = not said). Names are plain
/// text: the list of names offered is the names already used.
fn who(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "ALTER TABLE movements ADD COLUMN person TEXT NOT NULL DEFAULT '';
         CREATE INDEX movements_person ON movements(person);",
    )
}

/// Version 3: the sellers, who sign a sale with their password, and on
/// every movement the name of who signed it (empty for older movements).
/// Only a hash of each password is kept; the administrator password is
/// in `meta` once it has been changed (until then the built-in one).
fn sellers(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE sellers (
             id         INTEGER PRIMARY KEY AUTOINCREMENT,
             name       TEXT NOT NULL,
             pass_hash  TEXT NOT NULL,
             active     INTEGER NOT NULL DEFAULT 1,
             created_at TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE UNIQUE INDEX sellers_pass ON sellers(pass_hash) WHERE active = 1;
         ALTER TABLE movements ADD COLUMN seller TEXT NOT NULL DEFAULT '';",
    )
}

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

/// Version 1: products with their supplier and price, and every movement of
/// stock. The stock of a product is the sum of its movements; nothing else
/// stores it. A movement is never changed or deleted: a mistake is undone by
/// a movement with the opposite quantity that points to it (`reverses`).
///
/// Kinds of movement:
/// * `sale`    — sold at the counter (qty < 0, at the price of the moment)
/// * `own_use` — taken by the family or staff without a sale (qty < 0)
/// * `count`   — the stock typed on the product (qty = the difference)
fn baseline(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        r#"
        CREATE TABLE meta (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE suppliers (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            name       TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE UNIQUE INDEX suppliers_name ON suppliers(name COLLATE NOCASE);

        CREATE TABLE products (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            name          TEXT NOT NULL,
            price_cents   INTEGER NOT NULL DEFAULT 0,
            supplier_id   INTEGER REFERENCES suppliers(id) ON DELETE SET NULL,
            photo_version INTEGER NOT NULL DEFAULT 0,
            active        INTEGER NOT NULL DEFAULT 1,
            created_at    TEXT NOT NULL,
            updated_at    TEXT NOT NULL
        );
        CREATE INDEX products_supplier ON products(supplier_id);

        CREATE TABLE movements (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            at          TEXT NOT NULL,
            date        TEXT NOT NULL,
            kind        TEXT NOT NULL CHECK (kind IN ('sale', 'own_use', 'count')),
            product_id  INTEGER NOT NULL REFERENCES products(id),
            qty         INTEGER NOT NULL,
            price_cents INTEGER NOT NULL DEFAULT 0,
            reverses    INTEGER REFERENCES movements(id),
            reversed_by INTEGER REFERENCES movements(id)
        );
        CREATE INDEX movements_product ON movements(product_id);
        CREATE INDEX movements_date ON movements(date, kind);
        "#,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_database_gets_the_latest_version_and_a_newer_one_is_refused() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, LATEST_VERSION);
        migrate(&mut conn).unwrap();
        conn.pragma_update(None, "user_version", LATEST_VERSION + 1).unwrap();
        assert!(migrate(&mut conn).is_err());
    }
}
