//! Updating by dropping a file: a new `almacen.exe` copied into the folder
//! `actualizar` next to the program (or into the shared folder of Ajustes,
//! Actualizaciones) is picked up within a minute. The program keeps the old
//! exe and a copy of the database in `antes-de-actualizar\<date>`, puts the
//! new exe in its place (Windows lets a running exe be renamed, not
//! overwritten) and starts it; the new one waits until this one has gone.
//! Nobody has to close anything, and the data is changed only by the
//! migrations of the new version.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::app::AppState;

/// Folder the new exe is dropped into.
pub const DROP_DIR: &str = "actualizar";
const EXE: &str = "almacen.exe";
const OLD_EXE: &str = "almacen.old.exe";

/// Background task: look for a dropped update every 20 seconds, in
/// `actualizar` and in `update_dir` (a shared folder) if set.
pub async fn watcher(app: AppState) {
    let mut last_size: Vec<(PathBuf, Option<u64>)> = Vec::new();
    loop {
        tokio::time::sleep(Duration::from_secs(20)).await;
        let mut dirs = vec![app.paths.base.join(DROP_DIR)];
        let extra = app.settings().update_dir.trim().to_string();
        if !extra.is_empty() {
            dirs.push(PathBuf::from(extra));
        }
        for dir in dirs {
            let index = match last_size.iter().position(|(d, _)| d == &dir) {
                Some(index) => index,
                None => {
                    last_size.push((dir.clone(), None));
                    last_size.len() - 1
                }
            };
            check_dir(&app, &dir, &mut last_size[index].1).await;
        }
    }
}

async fn check_dir(app: &AppState, dir: &Path, last_size: &mut Option<u64>) {
    let dropped = dir.join(EXE);
    let size = fs::metadata(&dropped).ok().filter(|m| m.is_file()).map(|m| m.len());
    if let Ok(mut waiting) = app.update_waiting.lock() {
        *waiting = size.map(|_| dropped.display().to_string());
    }
    // Wait until the copy has finished: the same size twice in a row.
    let ready = size.is_some() && size == *last_size;
    *last_size = size;
    if !ready {
        return;
    }
    let task_app = app.clone();
    let file = dropped.clone();
    match tokio::task::spawn_blocking(move || apply(&task_app, &file)).await {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            log::error!("update from {} not applied: {err:#}", dir.display());
            // Move the bad file aside so it is not tried every 20 s.
            let bad = dir.join("almacen.rechazado.exe");
            let _ = fs::remove_file(&bad);
            let _ = fs::rename(&dropped, &bad);
            *last_size = None;
        }
        Err(err) => log::error!("update task failed: {err}"),
    }
}

/// The dropped file looks like this program: a Windows executable of a
/// believable size that carries the program's name.
pub fn looks_like_ours(bytes: &[u8]) -> bool {
    bytes.len() > 1_000_000 && bytes.starts_with(b"MZ") && bytes.windows(b"almacen".len()).any(|w| w.eq_ignore_ascii_case(b"almacen"))
}

fn apply(app: &crate::app::App, dropped: &Path) -> anyhow::Result<()> {
    use anyhow::{bail, Context};
    let base = &app.paths.base;
    let current = std::env::current_exe().context("own exe path")?;
    let bytes = fs::read(dropped).context("read the new exe")?;
    if !looks_like_ours(&bytes) {
        bail!("{} is not an Almacén program", dropped.display());
    }
    if bytes == fs::read(&current).unwrap_or_default() {
        fs::remove_file(dropped)?;
        log::info!("dropped update is the running version: removed");
        return Ok(());
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let keep = base.join("antes-de-actualizar").join(&stamp);
    fs::create_dir_all(&keep)?;
    fs::copy(&current, keep.join(EXE)).context("keep the old exe")?;
    crate::backup::snapshot_db(&app.db, &keep.join("almacen.db")).context("keep a copy of the database")?;
    // No database write may be half-way while the exe changes.
    let conn = app.db.lock();
    let old = current.with_file_name(OLD_EXE);
    let _ = fs::remove_file(&old);
    fs::rename(&current, &old).context("move the running exe aside")?;
    if let Err(err) = fs::copy(dropped, &current) {
        let _ = fs::rename(&old, &current);
        bail!("cannot put the new exe in place: {err}");
    }
    let _ = fs::remove_file(dropped);
    log::info!("updated: old exe and database kept in {}; restarting", keep.display());
    let mut command = std::process::Command::new(&current);
    command.arg("--after-update").current_dir(base);
    if app.demo {
        command.arg("--demo");
    }
    match command.spawn() {
        Ok(_) => {
            drop(conn);
            std::process::exit(0);
        }
        Err(err) => {
            // Put the old program back; it keeps running.
            let _ = fs::rename(&current, keep.join("almacen.nuevo.exe"));
            let _ = fs::rename(&old, &current);
            bail!("cannot start the new exe: {err}");
        }
    }
}

/// The folder to drop updates into, created at start so it is easy to find.
pub fn ensure_drop_dir(base: &Path) -> PathBuf {
    let dir = base.join(DROP_DIR);
    let _ = fs::create_dir_all(&dir);
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_big_windows_exe_with_our_name_is_taken() {
        let mut exe = b"MZ".to_vec();
        exe.resize(1_200_000, 0);
        assert!(!looks_like_ours(&exe), "no name inside");
        exe[500..507].copy_from_slice(b"almacen");
        assert!(looks_like_ours(&exe));
        assert!(!looks_like_ours(b"MZ almacen"), "too small");
        let mut text = vec![b'x'; 1_200_000];
        text[10..17].copy_from_slice(b"almacen");
        assert!(!looks_like_ours(&text), "not an exe");
    }
}
