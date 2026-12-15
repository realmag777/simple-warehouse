//! Business settings kept in the database (`meta`), so they travel with
//! backups: the club's details printed on documents, the sales rules and the
//! stock rules. Every field has a default, so a missing or older value is
//! never a problem.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db;

/// The club's details printed on documents (Ajustes, Empresa).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Company {
    pub name: String,
    pub address: String,
    pub phone: String,
    pub email: String,
    /// Optional.
    pub nif: String,
}

/// Ajustes, Ventas.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Sales {
    pub cash: bool,
    pub card: bool,
    pub bizum: bool,
    pub other: bool,
    /// Prefix of the sales note number: `V` gives `V2026-0001`.
    pub prefix: String,
    /// Number of the very first sales note (continues another program's
    /// numbering); every later year starts at 1.
    pub first_number: i64,
}

impl Default for Sales {
    fn default() -> Self {
        Sales { cash: true, card: true, bizum: true, other: false, prefix: "V".to_string(), first_number: 1 }
    }
}

impl Sales {
    /// Payment methods offered at the counter, in screen order.
    pub fn methods(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        for (on, code) in [(self.cash, "cash"), (self.card, "card"), (self.bizum, "bizum"), (self.other, "other")] {
            if on {
                out.push(code);
            }
        }
        if out.is_empty() {
            out.push("cash");
        }
        out
    }
}

/// Ajustes, Stock.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Stock {
    /// Minimum stock proposed for a new product.
    pub default_min_stock: i64,
    /// "Caducan pronto": lots expiring within this many days.
    pub expiring_days: i64,
    /// Selling more than the computed stock: allowed with a warning (true)
    /// or refused (false).
    pub sell_without_stock: bool,
    /// Days without a sale after which a product is "sin movimiento".
    pub idle_days: i64,
}

impl Default for Stock {
    fn default() -> Self {
        Stock { default_min_stock: 2, expiring_days: 30, sell_without_stock: true, idle_days: 90 }
    }
}

/// Ajustes, General: how much of the program the screens show.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Interface {
    /// Simple mode (the default): big buttons for selling, receiving and
    /// what the staff take; orders, statistics, lots, discounts and the
    /// rarer filters stay out of sight until switched off.
    pub simple: bool,
}

impl Default for Interface {
    fn default() -> Self {
        Interface { simple: true }
    }
}

pub const INTERFACE: &str = "interface";

pub fn interface(conn: &Connection) -> rusqlite::Result<Interface> {
    Ok(db::meta_json(conn, INTERFACE)?.unwrap_or_default())
}

pub const COMPANY: &str = "company";
pub const SALES: &str = "sales";
pub const STOCK: &str = "stock";

pub fn company(conn: &Connection) -> rusqlite::Result<Company> {
    Ok(db::meta_json(conn, COMPANY)?.unwrap_or_default())
}

pub fn sales(conn: &Connection) -> rusqlite::Result<Sales> {
    Ok(db::meta_json(conn, SALES)?.unwrap_or_default())
}

pub fn stock(conn: &Connection) -> rusqlite::Result<Stock> {
    Ok(db::meta_json(conn, STOCK)?.unwrap_or_default())
}

pub fn save<T: Serialize>(conn: &Connection, key: &str, value: &T) -> rusqlite::Result<()> {
    db::meta_set(conn, key, &serde_json::to_string(value).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_round_trip() {
        let db = crate::db::Db::memory();
        let conn = db.lock();
        assert_eq!(sales(&conn).unwrap().methods(), vec!["cash", "card", "bizum"]);
        assert_eq!(stock(&conn).unwrap().expiring_days, 30);
        let mut s = Sales::default();
        s.cash = false;
        s.card = false;
        s.bizum = false;
        save(&conn, SALES, &s).unwrap();
        // With every method off, cash is still offered.
        assert_eq!(sales(&conn).unwrap().methods(), vec!["cash"]);
        // An older value with fewer fields keeps the defaults of the rest.
        crate::db::meta_set(&conn, STOCK, r#"{"expiring_days": 10}"#).unwrap();
        let st = stock(&conn).unwrap();
        assert_eq!((st.expiring_days, st.idle_days), (10, 90));
    }
}
