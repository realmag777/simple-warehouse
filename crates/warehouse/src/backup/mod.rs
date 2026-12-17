//! Backups: a zip with a snapshot of the database (plain SQLite), a JSON
//! export of every table, the product photos and the PDF documents; restore
//! from such a zip. Both the database and the JSON open without this
//! program. A password set in Ajustes protects the zip (AES-256); without
//! one the zip is plain.
//!
//! Copies go to `copias\` next to the program and to every extra folder of
//! Ajustes (a USB disk, a synced folder). One a day, at the hour of Ajustes
//! or as soon after it as the computer is on; never only at midnight.

// Restore and the backup status are kept for support: the simple catalogue
// has no screen for them yet (they were in Ajustes of the complete version).
#![allow(dead_code)]

pub mod rotation;

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context};
use chrono::{NaiveDate, NaiveDateTime, Timelike};
use rusqlite::types::ValueRef;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Map, Value};
use zip::write::SimpleFileOptions;
use zip::{AesMode, CompressionMethod, ZipArchive, ZipWriter};

use crate::app::{now_string, App, AppState};
use crate::db::{self, Db};
use crate::media;
use crate::paths::Paths;

const DB_ENTRY: &str = "tienda.db";
const JSON_ENTRY: &str = "almacen.json";
/// A backup older than this turns the indicator red.
const STALE_AFTER_DAYS: i64 = 2;

// ------------------------------------------------------------ JSON export

/// All tables as JSON: inside every backup and on explicit request.
pub fn export_json(conn: &Connection) -> rusqlite::Result<Value> {
    let mut tables = Map::new();
    let names: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for table in names {
        // Table names come from sqlite_master of our own schema.
        let mut stmt = conn.prepare(&format!("SELECT * FROM \"{}\"", table.replace('"', "\"\"")))?;
        let columns: Vec<String> = stmt.column_names().map(|c| c.to_string()).collect();
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let mut object = Map::new();
            for (index, column) in columns.iter().enumerate() {
                let value = match row.get_ref(index)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(i) => json!(i),
                    ValueRef::Real(f) => json!(f),
                    ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
                    ValueRef::Blob(b) => Value::String(b.iter().map(|x| format!("{x:02x}")).collect()),
                };
                object.insert(column.clone(), value);
            }
            out.push(Value::Object(object));
        }
        tables.insert(table, Value::Array(out));
    }
    let schema_version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(json!({
        "format": "almacen-export",
        "format_version": 1,
        "schema_version": schema_version,
        "exported_at": now_string(),
        "tables": tables,
    }))
}

// ---------------------------------------------------------------- archive

/// Entry names accepted when restoring; everything else in a zip is ignored,
/// so an archive can never write outside the photo and document folders.
fn media_target(paths: &Paths, entry: &str) -> Option<PathBuf> {
    let entry = entry.replace('\\', "/");
    if let Some(name) = entry.strip_prefix("fotos/") {
        let stem = name.strip_suffix(".jpg")?;
        if !stem.is_empty() && stem.len() <= 18 && stem.chars().all(|c| c.is_ascii_digit()) {
            return Some(paths.photos.join(name));
        }
        return None;
    }
    if let Some(rest) = entry.strip_prefix("documentos/") {
        let parts: Vec<&str> = rest.split('/').collect();
        let [kind, year, name] = parts.as_slice() else { return None };
        let kind_ok = !kind.is_empty() && kind.len() <= 20 && kind.chars().all(|c| c.is_ascii_lowercase() || c == '_');
        let year_ok = year.len() == 4 && year.chars().all(|c| c.is_ascii_digit());
        let name_ok = name.ends_with(".pdf")
            && name.len() <= 120
            && !name.starts_with('.')
            && !name.contains("..")
            && name.chars().all(|c| !c.is_control() && !"<>:\"/\\|?*".contains(c));
        if kind_ok && year_ok && name_ok {
            return Some(paths.docs.join(kind).join(year).join(name));
        }
    }
    None
}

fn sorted_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir).map(|entries| entries.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    files.sort();
    files
}

/// Take a snapshot of the live database with `VACUUM INTO`.
/// The working file is never copied directly.
pub fn snapshot_db(db: &Db, target: &Path) -> anyhow::Result<()> {
    if target.exists() {
        fs::remove_file(target)?;
    }
    let target_text = target.to_string_lossy().to_string();
    {
        let conn = db.lock();
        conn.execute("VACUUM INTO ?1", [&target_text]).context("VACUUM INTO failed")?;
    }
    // The snapshot must open as a database.
    db::open_connection(target).map_err(|e| anyhow!("snapshot unreadable: {e}"))?;
    Ok(())
}

/// Every file to put in the archive: entry name and source path.
fn media_files(paths: &Paths) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for file in sorted_files(&paths.photos) {
        if let Some(name) = file.file_name().and_then(|n| n.to_str()) {
            let entry = format!("fotos/{name}");
            if file.is_file() && media_target(paths, &entry).is_some() {
                out.push((entry, file.clone()));
            }
        }
    }
    for kind in sorted_files(&paths.docs).into_iter().filter(|p| p.is_dir()) {
        for year in sorted_files(&kind).into_iter().filter(|p| p.is_dir()) {
            for file in sorted_files(&year) {
                let names = (kind.file_name(), year.file_name(), file.file_name());
                if let (Some(k), Some(y), Some(n)) = names {
                    let entry = format!("documentos/{}/{}/{}", k.to_string_lossy(), y.to_string_lossy(), n.to_string_lossy());
                    if file.is_file() && media_target(paths, &entry).is_some() {
                        out.push((entry, file.clone()));
                    }
                }
            }
        }
    }
    out
}

/// Build the backup zip at `out`. `work` is a private scratch folder.
pub fn create_archive(db: &Db, paths: &Paths, password: &str, out: &Path, work: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(work)?;
    let snapshot = work.join("snapshot.db");
    snapshot_db(db, &snapshot)?;
    let export = {
        let conn = db::open_connection(&snapshot)?;
        export_json(&conn)?
    };
    let export_bytes = serde_json::to_vec_pretty(&export)?;
    let options = |compress: bool| {
        let base = SimpleFileOptions::default()
            .compression_method(if compress { CompressionMethod::Deflated } else { CompressionMethod::Stored })
            .large_file(true);
        if password.is_empty() {
            base
        } else {
            base.with_aes_encryption(AesMode::Aes256, password)
        }
    };
    let mut zip = ZipWriter::new(File::create(out)?);
    zip.start_file(DB_ENTRY, options(true))?;
    io::copy(&mut File::open(&snapshot)?, &mut zip)?;
    zip.start_file(JSON_ENTRY, options(true))?;
    zip.write_all(&export_bytes)?;
    // Photos and PDFs are already compressed.
    for (entry, file) in media_files(paths) {
        zip.start_file(entry, options(false))?;
        io::copy(&mut File::open(&file)?, &mut zip)?;
    }
    let file = zip.finish()?;
    file.sync_all()?;
    let _ = fs::remove_file(&snapshot);
    Ok(())
}

#[derive(Debug)]
pub enum RestoreError {
    /// The zip is password protected and the password does not fit.
    Password,
    /// The archive has no database of this program.
    NotOurs(String),
    Other(anyhow::Error),
}

impl From<anyhow::Error> for RestoreError {
    fn from(err: anyhow::Error) -> Self {
        RestoreError::Other(err)
    }
}

impl From<io::Error> for RestoreError {
    fn from(err: io::Error) -> Self {
        RestoreError::Other(err.into())
    }
}

impl From<rusqlite::Error> for RestoreError {
    fn from(err: rusqlite::Error) -> Self {
        RestoreError::Other(err.into())
    }
}

fn zip_error(err: zip::result::ZipError) -> RestoreError {
    match err {
        zip::result::ZipError::InvalidPassword => RestoreError::Password,
        other => {
            let text = other.to_string();
            if text.to_lowercase().contains("password") {
                RestoreError::Password
            } else {
                RestoreError::Other(anyhow!(text))
            }
        }
    }
}

#[derive(Debug, Serialize)]
pub struct RestoreSummary {
    pub products: i64,
    /// Movements of stock (sales, own use, counts).
    pub documents: i64,
    pub files: usize,
    /// Copy of the database as it was right before the restore.
    pub safety_copy: String,
}

/// Restore the database and files from a backup zip.
///
/// Order: check the archive completely first, copy the current database
/// aside, and only then replace anything.
pub fn restore_archive(db: &Db, paths: &Paths, password: &str, zip_path: &Path, work: &Path) -> Result<RestoreSummary, RestoreError> {
    fs::create_dir_all(work)?;
    let mut archive = ZipArchive::new(File::open(zip_path)?).map_err(|e| RestoreError::NotOurs(format!("not a zip archive: {e}")))?;

    // 1. Extract and verify the database before touching anything.
    let incoming = work.join("incoming.db");
    {
        let mut entry = archive.by_name_decrypt(DB_ENTRY, password.as_bytes()).map_err(|e| match e {
            zip::result::ZipError::FileNotFound => RestoreError::NotOurs("no tienda.db in the archive".into()),
            other => zip_error(other),
        })?;
        let mut out = File::create(&incoming)?;
        io::copy(&mut entry, &mut out).map_err(|e| {
            if e.to_string().to_lowercase().contains("password") {
                RestoreError::Password
            } else {
                RestoreError::Other(e.into())
            }
        })?;
    }
    let source = db::open_connection(&incoming).map_err(|e| RestoreError::NotOurs(e.to_string()))?;
    let version: i64 = source.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version < 1 || version > db::schema::LATEST_VERSION {
        return Err(RestoreError::NotOurs(format!("unsupported schema version {version}")));
    }
    let ours: bool = source.query_row("SELECT count(*) > 0 FROM sqlite_master WHERE name = 'meta'", [], |r| r.get(0))?;
    if !ours {
        return Err(RestoreError::NotOurs("not a database of this program".into()));
    }

    // 2. Safety copy of the current database.
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let safety = paths.data.join(format!("antes-de-restaurar-{stamp}.db"));
    snapshot_db(db, &safety).map_err(RestoreError::Other)?;

    // 3. Replace the live database content in one step. What the computer
    //    knows about its own backups is not data of the archive: it stays.
    {
        let mut live = db.lock();
        let kept: Vec<(String, Option<String>)> = ["backup_last_ok", "backup_last_error"]
            .iter()
            .map(|key| (key.to_string(), db::meta_get(&live, key).ok().flatten()))
            .collect();
        {
            let backup = rusqlite::backup::Backup::new(&source, &mut live)?;
            backup.run_to_completion(256, Duration::ZERO, None)?;
        }
        db::schema::migrate(&mut live).map_err(RestoreError::Other)?;
        for (key, value) in kept {
            match value {
                Some(value) => db::meta_set(&live, &key, &value)?,
                None => {
                    live.execute("DELETE FROM meta WHERE key = ?1", [&key])?;
                }
            }
        }
    }
    drop(source);
    let _ = fs::remove_file(&incoming);

    // 4. Photos and documents: files of the archive replace those with the
    //    same name; others stay.
    let mut files = 0;
    for index in 0..archive.len() {
        let mut entry = archive.by_index_decrypt(index, password.as_bytes()).map_err(zip_error)?;
        if entry.is_dir() {
            continue;
        }
        let name = match entry.name() {
            Ok(name) => name.to_string(),
            Err(_) => continue,
        };
        let Some(target) = media_target(paths, &name) else { continue };
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        media::write_atomic(&target, &bytes)?;
        files += 1;
    }
    let conn = db.lock();
    let products: i64 = conn.query_row("SELECT count(*) FROM products", [], |row| row.get(0))?;
    let documents: i64 = conn.query_row("SELECT count(*) FROM movements", [], |row| row.get(0))?;
    Ok(RestoreSummary {
        products,
        documents,
        files,
        safety_copy: safety.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string(),
    })
}

// ------------------------------------------------- scheduled / manual run

#[derive(Default)]
pub struct BackupState {
    inner: Mutex<StateInner>,
}

#[derive(Default)]
struct StateInner {
    running: bool,
    last_attempt: Option<Instant>,
    /// Result of the last write check per folder: `None` = fine.
    dir_checks: Vec<(String, Instant, Option<String>)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DirResult {
    pub dir: String,
    pub ok: bool,
    pub file: Option<String>,
    pub error: Option<String>,
    pub deleted: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub at: String,
    pub ok: bool,
    pub results: Vec<DirResult>,
}

/// Check that a folder exists and accepts new files.
fn check_dir(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err("folder does not exist".to_string());
    }
    let probe = dir.join(format!(".almacen-write-test-{}.tmp", std::process::id()));
    match fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(err) => Err(format!("cannot write: {err}")),
    }
}

/// Copy the finished archive into one folder under its final name and apply
/// the retention rule there.
fn deliver(archive: &Path, dir: &Path, now: NaiveDateTime, keep_daily: u32, keep_monthly: u32) -> Result<(String, usize), String> {
    check_dir(dir)?;
    let today = now.date();
    // The first copy of a day has no time in its name; any further copy does.
    let has_copy_today = fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .any(|n| rotation::parse_name(&n).map(|stamp| stamp.date == today).unwrap_or(false))
        })
        .unwrap_or(false);
    let name = if has_copy_today { rotation::file_name(today, Some((now.hour(), now.minute()))) } else { rotation::file_name(today, None) };
    let final_path = dir.join(&name);
    // A temporary name first: cloud sync tools must never see half a .zip.
    let tmp_path = dir.join(format!("{}.tmp", name.trim_end_matches(".zip")));
    let copy = fs::copy(archive, &tmp_path).and_then(|_| {
        if final_path.exists() {
            fs::remove_file(&final_path)?;
        }
        fs::rename(&tmp_path, &final_path)
    });
    if let Err(err) = copy {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("cannot write the backup: {err}"));
    }
    // Retention: only files matching our own name pattern can be removed.
    let names: Vec<String> = fs::read_dir(dir)
        .map(|entries| entries.flatten().filter(|e| e.path().is_file()).filter_map(|e| e.file_name().into_string().ok()).collect())
        .unwrap_or_default();
    let mut deleted = 0;
    for victim in rotation::victims(&names, keep_daily, keep_monthly) {
        if victim != name && fs::remove_file(dir.join(&victim)).is_ok() {
            deleted += 1;
        }
    }
    Ok((name, deleted))
}

/// Remove scratch folders left by an interrupted run.
fn clean_work_dirs(data_dir: &Path) {
    if let Ok(entries) = fs::read_dir(data_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if (name.starts_with("backup-work-") || name.starts_with("restore-work-")) && entry.path().is_dir() {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}

/// Every folder a backup goes to: `copias\` and the extra ones (demo copies
/// in a `demo` sub-folder there, so they never mix with real ones).
pub fn targets(app: &App) -> Vec<(String, PathBuf)> {
    let mut out = vec![(app.paths.backups.display().to_string(), app.paths.backups.clone())];
    for dir in &app.settings().backup.dirs {
        let path = if app.demo { Path::new(dir).join("demo") } else { PathBuf::from(dir) };
        out.push((dir.clone(), path));
    }
    out
}

/// Make a backup now and deliver it to every folder.
pub fn run(app: &App) -> anyhow::Result<Outcome> {
    {
        let mut state = app.backup.inner.lock().unwrap_or_else(|p| p.into_inner());
        if state.running {
            bail!("a backup is already running");
        }
        state.running = true;
        state.last_attempt = Some(Instant::now());
    }
    let result = run_inner(app);
    {
        let mut state = app.backup.inner.lock().unwrap_or_else(|p| p.into_inner());
        state.running = false;
        if let Ok(outcome) = &result {
            state.dir_checks = outcome.results.iter().map(|r| (r.dir.clone(), Instant::now(), r.error.clone())).collect();
        }
    }
    result
}

fn run_inner(app: &App) -> anyhow::Result<Outcome> {
    let config = app.settings().backup;
    clean_work_dirs(&app.paths.data);
    let now = chrono::Local::now().naive_local();
    let work = app.paths.data.join(format!("backup-work-{}", now.format("%Y%m%d-%H%M%S")));
    let archive = work.join("copia.zip");
    if let Err(err) = create_archive(&app.db, &app.paths, &config.password, &archive, &work) {
        let _ = fs::remove_dir_all(&work);
        log::error!("backup failed: {err:#}");
        let _ = db::meta_set(&app.db.lock(), "backup_last_error", &format!("{err:#}"));
        return Err(err);
    }
    let mut results = Vec::new();
    for (shown, target) in targets(app) {
        if app.demo && target.parent().map(Path::is_dir).unwrap_or(false) {
            let _ = fs::create_dir_all(&target);
        }
        match deliver(&archive, &target, now, config.keep_daily, config.keep_monthly) {
            Ok((file, deleted)) => {
                log::info!("backup written to {shown}\\{file} ({deleted} old file(s) removed)");
                results.push(DirResult { dir: shown, ok: true, file: Some(file), error: None, deleted });
            }
            Err(error) => {
                log::error!("backup to {shown} failed: {error}");
                results.push(DirResult { dir: shown, ok: false, file: None, error: Some(error), deleted: 0 });
            }
        }
    }
    let _ = fs::remove_dir_all(&work);
    let at = now_string();
    let ok = results.iter().any(|r| r.ok);
    {
        let conn = app.db.lock();
        if ok {
            let _ = db::meta_set(&conn, "backup_last_ok", &at);
        }
        let errors: Vec<String> = results.iter().filter_map(|r| r.error.as_ref().map(|e| format!("{}: {e}", r.dir))).collect();
        let _ = db::meta_set(&conn, "backup_last_error", &errors.join("; "));
    }
    Ok(Outcome { at, ok, results })
}

/// Background task: one backup per day, at the hour of Ajustes or as soon
/// after it as the computer is on (checked every minute, from the start).
pub async fn scheduler(app: AppState) {
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        // Demo data is copied only when the operator asks for it.
        if app.demo {
            continue;
        }
        let config = app.settings().backup;
        let now = chrono::Local::now().naive_local();
        if now.hour() < config.hour {
            continue;
        }
        if last_ok(&app).map(|at| at.date() == now.date()).unwrap_or(false) {
            continue;
        }
        let recently_tried = {
            let state = app.backup.inner.lock().unwrap_or_else(|p| p.into_inner());
            state.running || state.last_attempt.map(|t| t.elapsed() < Duration::from_secs(30 * 60)).unwrap_or(false)
        };
        if recently_tried {
            continue;
        }
        let task_app = app.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Err(err) = run(&task_app) {
                log::error!("scheduled backup failed: {err:#}");
            }
        })
        .await;
    }
}

// -------------------------------------------------------------- indicator

fn last_ok(app: &App) -> Option<NaiveDateTime> {
    let conn = app.db.lock();
    db::meta_get(&conn, "backup_last_ok").ok().flatten().and_then(|text| NaiveDateTime::parse_from_str(&text, "%Y-%m-%dT%H:%M:%S").ok())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Indicator {
    pub color: &'static str,
    pub text: String,
}

/// The colour and text of the backup indicator of the top bar.
pub fn indicator_for(dict: &crate::i18n::Dict, bad_dir: Option<&str>, last_ok: Option<NaiveDateTime>, today: NaiveDate) -> Indicator {
    if let Some(path) = bad_dir {
        return Indicator { color: "red", text: dict.tf("backup.invalid_path", &[("path", path)]) };
    }
    match last_ok {
        None => Indicator { color: "orange", text: dict.t("backup.never") },
        Some(at) => {
            let date = at.format("%d/%m/%Y %H:%M").to_string();
            if (today - at.date()).num_days() > STALE_AFTER_DAYS {
                Indicator { color: "red", text: dict.tf("backup.old", &[("date", &date)]) }
            } else {
                Indicator { color: "green", text: dict.tf("backup.last", &[("date", &date)]) }
            }
        }
    }
}

/// Folder problems, re-checked at most every ten minutes per folder so that
/// cloud-synced folders are not written to on every status poll.
fn first_bad_dir(app: &App) -> Option<String> {
    let mut state = app.backup.inner.lock().unwrap_or_else(|p| p.into_inner());
    for (shown, path) in targets(app) {
        let check_path = if app.demo { path.parent().map(Path::to_path_buf).unwrap_or(path.clone()) } else { path.clone() };
        let cached = state.dir_checks.iter().find(|(d, at, _)| d == &shown && at.elapsed() < Duration::from_secs(600)).map(|(_, _, e)| e.clone());
        let error = match cached {
            Some(error) => error,
            None => {
                let error = check_dir(&check_path).err();
                state.dir_checks.retain(|(d, _, _)| d != &shown);
                state.dir_checks.push((shown.clone(), Instant::now(), error.clone()));
                error
            }
        };
        if error.is_some() {
            return Some(shown);
        }
    }
    None
}

pub fn indicator(app: &App) -> Indicator {
    let bad = first_bad_dir(app);
    indicator_for(&app.dict, bad.as_deref(), last_ok(app), crate::app::today())
}

/// Copies present in the folders, newest first, for restoring one.
pub fn available(app: &App) -> Vec<Value> {
    let mut out = Vec::new();
    for (shown, path) in targets(app) {
        for file in sorted_files(&path) {
            let Some(name) = file.file_name().and_then(|n| n.to_str()) else { continue };
            if let Some(stamp) = rotation::parse_name(name) {
                let size = fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
                out.push((stamp, json!({ "dir": shown, "name": name, "path": file.display().to_string(), "size": size, "date": stamp.date.to_string() })));
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, v)| v).collect()
}

/// Details for Ajustes, Copias de seguridad.
pub fn status(app: &App) -> Value {
    let config = app.settings().backup;
    let dirs: Vec<Value> = config
        .dirs
        .iter()
        .map(|dir| {
            let error = check_dir(Path::new(dir)).err();
            json!({ "dir": dir, "ok": error.is_none(), "error": error })
        })
        .collect();
    let conn = app.db.lock();
    json!({
        "demo": app.demo,
        "local": app.paths.backups.display().to_string(),
        "dirs": dirs,
        "hour": config.hour,
        "keep_daily": config.keep_daily,
        "keep_monthly": config.keep_monthly,
        "has_password": !config.password.is_empty(),
        "last_ok": db::meta_get(&conn, "backup_last_ok").ok().flatten(),
        "last_error": db::meta_get(&conn, "backup_last_error").ok().flatten().filter(|e| !e.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("almacen-backup-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn stand(temp: &Temp) -> (Paths, Db) {
        let paths = Paths::from_base(temp.0.clone(), false);
        paths.ensure_dirs().unwrap();
        let db = Db::open(&paths.db).unwrap();
        (paths, db)
    }

    #[test]
    fn a_backup_restores_the_data_and_files_and_keeps_a_safety_copy() {
        let temp = Temp::new("roundtrip");
        let (paths, db) = stand(&temp);
        {
            let conn = db.lock();
            crate::db::shop::create(
                &conn,
                &crate::db::shop::ProductInput { name: "Whey".into(), ..Default::default() },
                chrono::NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(),
                "2026-12-15T10:00:00",
            )
            .unwrap();
        }
        fs::write(paths.photos.join("1.jpg"), b"jpeg").unwrap();
        fs::create_dir_all(paths.docs.join("sale").join("2026")).unwrap();
        fs::write(paths.docs.join("sale").join("2026").join("V2026-0001.pdf"), b"%PDF").unwrap();
        let zip = temp.0.join("copia.zip");
        create_archive(&db, &paths, "", &zip, &temp.0.join("work")).unwrap();

        // Damage the live data, then restore.
        db.lock().execute("DELETE FROM products", []).unwrap();
        crate::db::meta_set(&db.lock(), "backup_last_ok", "2026-12-15T13:00:00").unwrap();
        fs::remove_file(paths.photos.join("1.jpg")).unwrap();
        let summary = restore_archive(&db, &paths, "", &zip, &temp.0.join("work2")).unwrap();
        assert_eq!((summary.products, summary.files), (1, 2));
        assert!(paths.photos.join("1.jpg").exists());
        assert!(paths.data.join(&summary.safety_copy).exists());
        // The record of this computer's last backup survives the restore.
        assert_eq!(crate::db::meta_get(&db.lock(), "backup_last_ok").unwrap().as_deref(), Some("2026-12-15T13:00:00"));
        // The JSON inside lists every table.
        let mut archive = ZipArchive::new(File::open(&zip).unwrap()).unwrap();
        let mut text = String::new();
        archive.by_name(JSON_ENTRY).unwrap().read_to_string(&mut text).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["tables"]["products"][0]["name"], "Whey");
    }

    #[test]
    fn a_password_protects_the_zip() {
        let temp = Temp::new("password");
        let (paths, db) = stand(&temp);
        let zip = temp.0.join("copia.zip");
        create_archive(&db, &paths, "secreto", &zip, &temp.0.join("work")).unwrap();
        assert!(matches!(restore_archive(&db, &paths, "", &zip, &temp.0.join("w1")), Err(RestoreError::Password)));
        assert!(matches!(restore_archive(&db, &paths, "otra", &zip, &temp.0.join("w2")), Err(RestoreError::Password)));
        assert!(restore_archive(&db, &paths, "secreto", &zip, &temp.0.join("w3")).is_ok());
    }

    #[test]
    fn foreign_entries_never_leave_their_folders() {
        let paths = Paths::from_base(PathBuf::from("C:\\Almacen"), false);
        assert!(media_target(&paths, "fotos/12.jpg").is_some());
        assert!(media_target(&paths, "fotos/../settings.jpg").is_none());
        assert!(media_target(&paths, "documentos/sale/2026/V2026-0001.pdf").is_some());
        assert!(media_target(&paths, "documentos/sale/2026/../../x.pdf").is_none());
        assert!(media_target(&paths, "documentos/../2026/x.pdf").is_none());
        assert!(media_target(&paths, "almacen.exe").is_none());
    }

    #[test]
    fn the_indicator_turns_red_after_two_days() {
        let dict = crate::i18n::Dict::load(Path::new("no-such-folder"));
        let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let at = |d: u32| NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(13, 0, 0);
        assert_eq!(indicator_for(&dict, None, at(15), today).color, "green");
        assert_eq!(indicator_for(&dict, None, at(13), today).color, "green");
        assert_eq!(indicator_for(&dict, None, at(12), today).color, "red");
        assert_eq!(indicator_for(&dict, None, None, today).color, "orange");
        assert_eq!(indicator_for(&dict, Some("E:\\"), at(15), today).color, "red");
    }
}
