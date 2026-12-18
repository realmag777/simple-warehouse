//! Daily JSON copy of the whole database in `backups\` next to the exe:
//! `backups\tienda-YYYY-MM-DD.json`, every table with every row, readable
//! without the program.
//!
//! One file a day, written the first time the program starts that day (the
//! computer of the club is switched off at night, so it holds everything up
//! to the day before). Left running past midnight, the program writes the new
//! day's file at its next hourly check. Files already written are never
//! touched. The demo writes nothing.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use chrono::NaiveDate;
use rusqlite::types::ValueRef;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::app::{now_string, today, App, AppState};

const EVERY: Duration = Duration::from_secs(60 * 60);

/// The file of one day.
pub fn file_for(dir: &Path, day: NaiveDate) -> PathBuf {
    dir.join(format!("tienda-{day}.json"))
}

/// Every table of the database, with its rows as objects (column → value).
pub fn dump(conn: &Connection) -> anyhow::Result<Value> {
    let schema: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let mut names = conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?;
    let names: Vec<String> = names.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut tables = Map::new();
    for name in names {
        let mut stmt = conn.prepare(&format!("SELECT * FROM \"{}\" ORDER BY rowid", name.replace('"', "\"\"")))?;
        let columns: Vec<String> = stmt.column_names().map(|c| c.to_string()).collect();
        let mut rows = stmt.query([])?;
        let mut list = Vec::new();
        while let Some(row) = rows.next()? {
            let mut object = Map::new();
            for (i, column) in columns.iter().enumerate() {
                let value = match row.get_ref(i)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Real(x) => json!(x),
                    ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                    ValueRef::Blob(b) => json!(b.iter().map(|x| format!("{x:02x}")).collect::<String>()),
                };
                object.insert(column.clone(), value);
            }
            list.push(Value::Object(object));
        }
        tables.insert(name, Value::Array(list));
    }
    Ok(json!({
        "program": "Almacen",
        "version": env!("CARGO_PKG_VERSION"),
        "schema_version": schema,
        "exported_at": now_string(),
        "tables": tables,
    }))
}

/// Write (or rewrite) the file of `day`; a half-written file never replaces a good one.
pub fn write_day(conn: &Connection, dir: &Path, day: NaiveDate) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let bytes = serde_json::to_vec_pretty(&dump(conn)?)?;
    let target = file_for(dir, day);
    let temp = target.with_extension("json.tmp");
    fs::write(&temp, &bytes).with_context(|| format!("cannot write {}", temp.display()))?;
    fs::rename(&temp, &target).with_context(|| format!("cannot replace {}", target.display()))?;
    Ok(target)
}

/// Today's copy, unless it was already made.
fn write_today(app: &App) -> anyhow::Result<Option<PathBuf>> {
    let day = today();
    if file_for(&app.paths.json_backups, day).exists() {
        return Ok(None);
    }
    let conn = app.db.lock();
    write_day(&conn, &app.paths.json_backups, day).map(Some)
}

/// At start and then every hour: today's JSON copy if there is none yet.
pub async fn scheduler(app: AppState) {
    if app.demo {
        return;
    }
    loop {
        let task_app = app.clone();
        match tokio::task::spawn_blocking(move || write_today(&task_app)).await {
            Ok(Ok(Some(path))) => log::info!("JSON copy written: {}", path.display()),
            Ok(Ok(None)) => {}
            Ok(Err(err)) => log::error!("JSON copy failed: {err:#}"),
            Err(err) => log::error!("JSON copy task failed: {err}"),
        }
        tokio::time::sleep(EVERY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{sellers, shop, Db};

    #[test]
    fn every_table_and_row_goes_into_the_file_of_the_day() {
        let db = Db::memory();
        let conn = db.lock();
        let input = shop::ProductInput { name: "Agua".into(), price_cents: 150, supplier: "Bebidas".into(), stock: Some(10) };
        let day = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let id = shop::create(&conn, &input, day, "2026-12-18T10:00:00").unwrap();
        sellers::add(&conn, "Marta", "1234", "2026-12-18T10:00:00").unwrap();
        shop::take(&conn, id, "sale", 2, "", "Marta", day, "2026-12-18T10:05:00").unwrap();

        let dir = std::env::temp_dir().join(format!("almacen-json-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = write_day(&conn, &dir, day).unwrap();
        assert_eq!(path, dir.join("tienda-2026-12-18.json"));
        let data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(data["schema_version"], json!(crate::db::schema::LATEST_VERSION));
        let tables = data["tables"].as_object().unwrap();
        for name in ["products", "movements", "sellers", "suppliers", "meta"] {
            assert!(tables.contains_key(name), "{name} missing");
        }
        assert_eq!(data["tables"]["products"][0]["name"], json!("Agua"));
        assert_eq!(data["tables"]["movements"].as_array().unwrap().len(), 2, "the stock count and the sale");
        assert_eq!(data["tables"]["movements"][1]["seller"], json!("Marta"));
        assert_eq!(data["tables"]["sellers"][0]["name"], json!("Marta"));

        // Written again the same day: the same file, no temporary left behind.
        write_day(&conn, &dir, day).unwrap();
        let files: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(files.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
