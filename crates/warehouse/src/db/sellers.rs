//! Sellers and the administrator. A sale is signed with the password of a
//! seller (or of the administrator); own use only with the administrator's.
//! The administrator adds and removes sellers and changes their names and
//! passwords in "Ajustes".
//!
//! Only a hash of each password is stored. The administrator password is the
//! built-in one until it is changed in "Ajustes"; then its hash is in `meta`.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::{meta_get, meta_set};
use crate::web::ApiError;

pub type Result<T> = std::result::Result<T, ApiError>;

/// The administrator password until it is changed in "Ajustes".
const DEFAULT_ADMIN_PASSWORD: &str = "2007v";
const ADMIN_KEY: &str = "admin_password_hash";
/// The name written on what the administrator signs.
pub const ADMIN_NAME: &str = "Admin";
const MIN_PASSWORD: usize = 4;

#[derive(Debug, Clone, Serialize)]
pub struct Seller {
    pub id: i64,
    pub name: String,
}

fn hash(password: &str) -> String {
    let digest = Sha256::digest(format!("almacen-seller:{password}").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn admin_hash(conn: &Connection) -> rusqlite::Result<String> {
    Ok(meta_get(conn, ADMIN_KEY)?.unwrap_or_else(|| hash(DEFAULT_ADMIN_PASSWORD)))
}

/// Refuse unless `password` is the administrator's.
pub fn require_admin(conn: &Connection, password: &str) -> Result<()> {
    if hash(password) == admin_hash(conn)? {
        Ok(())
    } else {
        Err(ApiError::forbidden("error.admin_password"))
    }
}

/// Who signs a sale or an own use with this password: a seller can sell,
/// only the administrator can take for own use.
pub fn signer(conn: &Connection, kind: &str, password: &str) -> Result<String> {
    if hash(password) == admin_hash(conn)? {
        return Ok(ADMIN_NAME.to_string());
    }
    if kind != "sale" {
        return Err(ApiError::forbidden("error.admin_password"));
    }
    let name: Option<String> = conn
        .query_row("SELECT name FROM sellers WHERE active = 1 AND pass_hash = ?1", [hash(password)], |r| r.get(0))
        .optional()?;
    name.ok_or_else(|| ApiError::forbidden("error.seller_password"))
}

/// The sellers, by name.
pub fn list(conn: &Connection) -> rusqlite::Result<Vec<Seller>> {
    let mut stmt = conn.prepare("SELECT id, name FROM sellers WHERE active = 1 ORDER BY name COLLATE NOCASE, id")?;
    let rows = stmt.query_map([], |r| Ok(Seller { id: r.get(0)?, name: r.get(1)? }))?;
    rows.collect()
}

fn clean_name(name: &str) -> Result<String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
    if name.is_empty() {
        return Err(ApiError::bad_request("error.seller_name"));
    }
    Ok(name)
}

/// A new password must be long enough and belong to nobody else, so that a
/// password alone says who is selling.
fn check_password(conn: &Connection, password: &str, except_seller: Option<i64>) -> Result<String> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(ApiError::bad_request("error.password_short"));
    }
    let h = hash(password);
    if h == admin_hash(conn)? {
        return Err(ApiError::conflict("error.password_taken"));
    }
    let other: Option<i64> = conn
        .query_row("SELECT id FROM sellers WHERE active = 1 AND pass_hash = ?1", [&h], |r| r.get(0))
        .optional()?;
    if other.is_some() && other != except_seller {
        return Err(ApiError::conflict("error.password_taken"));
    }
    Ok(h)
}

fn exists(conn: &Connection, id: i64) -> Result<()> {
    let found: Option<i64> = conn.query_row("SELECT id FROM sellers WHERE id = ?1 AND active = 1", [id], |r| r.get(0)).optional()?;
    found.map(|_| ()).ok_or_else(|| ApiError::not_found("error.not_found"))
}

pub fn add(conn: &Connection, name: &str, password: &str, now: &str) -> Result<i64> {
    let name = clean_name(name)?;
    let h = check_password(conn, password, None)?;
    conn.execute(
        "INSERT INTO sellers(name, pass_hash, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![name, h, now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Change the name, and the password when one is given (empty keeps it).
pub fn update(conn: &Connection, id: i64, name: &str, password: &str, now: &str) -> Result<()> {
    exists(conn, id)?;
    let name = clean_name(name)?;
    conn.execute("UPDATE sellers SET name = ?1, updated_at = ?2 WHERE id = ?3", params![name, now, id])?;
    if !password.is_empty() {
        let h = check_password(conn, password, Some(id))?;
        conn.execute("UPDATE sellers SET pass_hash = ?1 WHERE id = ?2", params![h, id])?;
    }
    Ok(())
}

/// A removed seller can no longer sell; what they sold keeps their name.
pub fn remove(conn: &Connection, id: i64, now: &str) -> Result<()> {
    exists(conn, id)?;
    conn.execute("UPDATE sellers SET active = 0, updated_at = ?1 WHERE id = ?2", params![now, id])?;
    Ok(())
}

pub fn set_admin_password(conn: &Connection, password: &str) -> Result<()> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(ApiError::bad_request("error.password_short"));
    }
    let h = hash(password);
    let taken: Option<i64> = conn.query_row("SELECT id FROM sellers WHERE active = 1 AND pass_hash = ?1", [&h], |r| r.get(0)).optional()?;
    if taken.is_some() {
        return Err(ApiError::conflict("error.password_taken"));
    }
    meta_set(conn, ADMIN_KEY, &h)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    const NOW: &str = "2026-12-18T10:00:00";

    #[test]
    fn sellers_sign_sales_and_only_the_administrator_signs_own_use() {
        let db = Db::memory();
        let conn = db.lock();
        assert!(require_admin(&conn, "2007v").is_ok());
        assert_eq!(require_admin(&conn, "nope").unwrap_err().message, "error.admin_password");
        assert_eq!(signer(&conn, "sale", "1234").unwrap_err().message, "error.seller_password");

        let marta = add(&conn, "  Marta  ", "1234", NOW).unwrap();
        assert_eq!(signer(&conn, "sale", "1234").unwrap(), "Marta");
        assert_eq!(signer(&conn, "own_use", "1234").unwrap_err().message, "error.admin_password");
        assert_eq!(signer(&conn, "own_use", "2007v").unwrap(), ADMIN_NAME);
        assert_eq!(signer(&conn, "sale", "2007v").unwrap(), ADMIN_NAME);

        // Passwords: long enough, one per person.
        assert_eq!(add(&conn, "Dani", "12", NOW).unwrap_err().message, "error.password_short");
        assert_eq!(add(&conn, "Dani", "1234", NOW).unwrap_err().message, "error.password_taken");
        assert_eq!(add(&conn, "Dani", "2007v", NOW).unwrap_err().message, "error.password_taken");
        assert_eq!(add(&conn, " ", "5555", NOW).unwrap_err().message, "error.seller_name");
        let dani = add(&conn, "Dani", "5555", NOW).unwrap();
        assert_eq!(list(&conn).unwrap().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Dani", "Marta"]);

        // Rename and new password; an empty one keeps the old.
        update(&conn, marta, "Marta G.", "", NOW).unwrap();
        assert_eq!(signer(&conn, "sale", "1234").unwrap(), "Marta G.");
        assert_eq!(update(&conn, marta, "Marta G.", "5555", NOW).unwrap_err().message, "error.password_taken");
        update(&conn, marta, "Marta G.", "9999", NOW).unwrap();
        assert!(signer(&conn, "sale", "1234").is_err());
        assert_eq!(signer(&conn, "sale", "9999").unwrap(), "Marta G.");

        // Removed: cannot sell, and the password is free again.
        remove(&conn, dani, NOW).unwrap();
        assert!(signer(&conn, "sale", "5555").is_err());
        assert_eq!(remove(&conn, dani, NOW).unwrap_err().message, "error.not_found");
        add(&conn, "Laura", "5555", NOW).unwrap();

        // A new administrator password replaces the built-in one.
        assert_eq!(set_admin_password(&conn, "9999").unwrap_err().message, "error.password_taken");
        set_admin_password(&conn, "nueva-clave").unwrap();
        assert!(require_admin(&conn, "2007v").is_err());
        assert!(require_admin(&conn, "nueva-clave").is_ok());
    }
}
