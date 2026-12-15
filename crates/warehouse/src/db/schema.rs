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
const MIGRATIONS: &[Migration] = &[catalog, ledger, partial_returns, lots, staff];

/// Version 6: people of the gym (staff, family) and what each one takes.
/// What a person takes is an adjustment "consumo" that names the person
/// (`documents.person_id`); its cancellation names the same person.
fn staff(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE people (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            name       TEXT NOT NULL,
            active     INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
         );
         CREATE UNIQUE INDEX people_name ON people(name COLLATE NOCASE);
         ALTER TABLE documents ADD COLUMN person_id INTEGER REFERENCES people(id);
         CREATE INDEX documents_person ON documents(person_id);",
    )
}

/// Version 5: lots and expiry dates. A receipt line with a lot or an expiry
/// date creates a lot; units leave lots through `lot_moves` (sales oldest
/// expiry first, an adjustment "caducado" from the lot it names). What is
/// left of a lot is computed (`v_lots`), never typed.
fn lots(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        r#"
        CREATE TABLE stock_lots (
            id              INTEGER PRIMARY KEY AUTOINCREMENT,
            product_id      INTEGER NOT NULL REFERENCES products(id),
            lot             TEXT NOT NULL DEFAULT '',
            expiry          TEXT,
            qty_in          INTEGER NOT NULL,
            receipt_line_id INTEGER REFERENCES document_lines(id) ON DELETE CASCADE
        );
        CREATE INDEX lots_product ON stock_lots(product_id);

        CREATE TABLE lot_moves (
            id      INTEGER PRIMARY KEY AUTOINCREMENT,
            lot_id  INTEGER NOT NULL REFERENCES stock_lots(id) ON DELETE CASCADE,
            line_id INTEGER NOT NULL REFERENCES document_lines(id) ON DELETE CASCADE,
            qty     INTEGER NOT NULL
        );
        CREATE INDEX lot_moves_lot ON lot_moves(lot_id);
        CREATE INDEX lot_moves_line ON lot_moves(line_id);

        CREATE VIEW v_lots AS
        SELECT l.id, l.product_id, l.lot, l.expiry, l.qty_in,
               l.qty_in + coalesce((SELECT sum(m.qty) FROM lot_moves m WHERE m.lot_id = l.id), 0) AS qty_left,
               l.receipt_line_id
        FROM stock_lots l;
        "#,
    )
}

/// Version 4: a partial return of a sale (some of its units) points to the
/// sale it comes from (`source_id`); a whole return is a cancellation
/// (`cancels` / `cancelled_by`) as before.
fn partial_returns(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "ALTER TABLE documents ADD COLUMN source_id INTEGER REFERENCES documents(id);
         CREATE INDEX documents_source ON documents(source_id);",
    )
}

/// Version 3: documents and their lines, the stock ledger. The stock of a
/// product is the sum of `qty` of its lines (+ in, − out) in every document
/// except orders. A document is never deleted once it is a past day's: it is
/// reversed by another document that carries the opposite lines
/// (`cancels` / `cancelled_by`). Numbers run per kind and year without gaps.
fn ledger(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        r#"
        CREATE TABLE documents (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            kind           TEXT NOT NULL CHECK (kind IN ('receipt', 'sale', 'return_sale', 'return_supplier',
                                                         'adjustment', 'count', 'order')),
            year           INTEGER NOT NULL,
            number         INTEGER NOT NULL,
            date           TEXT NOT NULL,
            supplier_id    INTEGER REFERENCES suppliers(id),
            customer       TEXT NOT NULL DEFAULT '',
            customer_ref   TEXT NOT NULL DEFAULT '',
            payment        TEXT NOT NULL DEFAULT '',
            supplier_doc   TEXT NOT NULL DEFAULT '',
            reason         TEXT NOT NULL DEFAULT '',
            notes          TEXT NOT NULL DEFAULT '',
            total_cents    INTEGER NOT NULL DEFAULT 0,
            discount_cents INTEGER NOT NULL DEFAULT 0,
            status         TEXT NOT NULL DEFAULT 'done',
            cancels        INTEGER REFERENCES documents(id),
            cancelled_by   INTEGER REFERENCES documents(id),
            order_id       INTEGER REFERENCES documents(id),
            created_at     TEXT NOT NULL,
            updated_at     TEXT NOT NULL,
            UNIQUE (kind, year, number)
        );
        CREATE INDEX documents_date ON documents(date);
        CREATE INDEX documents_supplier ON documents(supplier_id);

        CREATE TABLE document_lines (
            id               INTEGER PRIMARY KEY AUTOINCREMENT,
            document_id      INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
            position         INTEGER NOT NULL DEFAULT 0,
            product_id       INTEGER NOT NULL REFERENCES products(id),
            qty              INTEGER NOT NULL,
            unit_cost_cents  INTEGER NOT NULL DEFAULT 0,
            unit_price_cents INTEGER NOT NULL DEFAULT 0,
            list_price_cents INTEGER NOT NULL DEFAULT 0,
            discount_cents   INTEGER NOT NULL DEFAULT 0,
            lot              TEXT NOT NULL DEFAULT '',
            expiry           TEXT
        );
        CREATE INDEX lines_document ON document_lines(document_id);
        CREATE INDEX lines_product ON document_lines(product_id);

        CREATE VIEW v_stock AS
        SELECT p.id AS product_id,
               coalesce(m.stock, 0) AS stock,
               max(coalesce(m.stock, 0), 0) * p.avg_cost_cents AS value_cents,
               m.last_move AS last_move,
               m.last_sale AS last_sale
        FROM products p
        LEFT JOIN (
            SELECT l.product_id, sum(l.qty) AS stock, max(d.date) AS last_move,
                   max(CASE WHEN d.kind = 'sale' THEN d.date END) AS last_sale
            FROM document_lines l JOIN documents d ON d.id = l.document_id
            WHERE d.kind <> 'order'
            GROUP BY l.product_id
        ) m ON m.product_id = p.id;
        "#,
    )
}

/// Version 2: categories, suppliers and products. Money in integer cents.
/// A barcode is unique when it is not empty; the internal code (`sku`) is
/// always unique. `photo_version` is 0 without a photo (`fotos\<id>.jpg`)
/// and grows with every new photo, so the interface never shows a stale one.
fn catalog(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        r#"
        CREATE TABLE categories (
            id       INTEGER PRIMARY KEY AUTOINCREMENT,
            name     TEXT NOT NULL UNIQUE COLLATE NOCASE,
            position INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE suppliers (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            name          TEXT NOT NULL,
            nif           TEXT NOT NULL DEFAULT '',
            contact       TEXT NOT NULL DEFAULT '',
            phone         TEXT NOT NULL DEFAULT '',
            email         TEXT NOT NULL DEFAULT '',
            web           TEXT NOT NULL DEFAULT '',
            address       TEXT NOT NULL DEFAULT '',
            payment_terms TEXT NOT NULL DEFAULT '',
            delivery_days TEXT NOT NULL DEFAULT '',
            notes         TEXT NOT NULL DEFAULT '',
            active        INTEGER NOT NULL DEFAULT 1,
            created_at    TEXT NOT NULL,
            updated_at    TEXT NOT NULL
        );

        CREATE TABLE products (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            sku            TEXT NOT NULL UNIQUE COLLATE NOCASE,
            ean            TEXT NOT NULL DEFAULT '',
            name           TEXT NOT NULL,
            brand          TEXT NOT NULL DEFAULT '',
            variant        TEXT NOT NULL DEFAULT '',
            category_id    INTEGER REFERENCES categories(id) ON DELETE SET NULL,
            supplier_id    INTEGER REFERENCES suppliers(id) ON DELETE SET NULL,
            cost_cents     INTEGER NOT NULL DEFAULT 0,
            avg_cost_cents INTEGER NOT NULL DEFAULT 0,
            price_cents    INTEGER NOT NULL DEFAULT 0,
            min_stock      INTEGER NOT NULL DEFAULT 0,
            target_stock   INTEGER NOT NULL DEFAULT 0,
            location       TEXT NOT NULL DEFAULT '',
            photo_version  INTEGER NOT NULL DEFAULT 0,
            notes          TEXT NOT NULL DEFAULT '',
            active         INTEGER NOT NULL DEFAULT 1,
            created_at     TEXT NOT NULL,
            updated_at     TEXT NOT NULL
        );
        CREATE UNIQUE INDEX products_ean ON products(ean) WHERE ean <> '';
        CREATE INDEX products_supplier ON products(supplier_id);
        CREATE INDEX products_category ON products(category_id);
        "#,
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
