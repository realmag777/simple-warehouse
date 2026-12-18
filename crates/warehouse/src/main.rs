//! Almacén (Simple Warehouse): stock, receipts and sales for a gym counter.
//!
//! One executable; the interface is served to Chrome or the new Edge from
//! `127.0.0.1`. All data lives in folders next to the exe.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod backup;
mod db;
mod i18n;
mod jsondump;
mod logger;
mod logo;
mod media;
mod paths;
mod seed;
mod selfupdate;
mod settings;
mod web;
mod winutil;

use std::sync::Arc;

use sha2::{Digest, Sha256};

use crate::app::App;
use crate::db::Db;
use crate::i18n::Dict;
use crate::paths::Paths;
use crate::settings::Settings;
use crate::winutil::Instance;

/// Command line switches (docs/BUILD.md lists them).
#[derive(Debug, Default)]
struct Args {
    /// Use `data-demo\` instead of `data\`.
    demo: bool,
    /// Do not open the browser (tests, service use).
    no_browser: bool,
    /// Started by the previous version after an update: wait for it to
    /// leave, and do not open another browser window.
    after_update: bool,
    /// Make the demo catalogue (in data-demo).
    seed_demo: bool,
    unknown: Vec<String>,
}

fn parse_args() -> Args {
    let mut args = Args::default();
    let mut raw = std::env::args().skip(1).peekable();
    while let Some(arg) = raw.next() {
        match arg.as_str() {
            "--demo" => args.demo = true,
            "--seed-demo" => {
                args.seed_demo = true;
                args.demo = true;
            }
            "--no-browser" => args.no_browser = true,
            "--after-update" => {
                args.after_update = true;
                args.no_browser = true;
            }
            _ => args.unknown.push(arg),
        }
    }
    args
}

fn main() {
    let args = parse_args();
    let paths = match Paths::from_exe(args.demo) {
        Ok(paths) => paths,
        Err(err) => fail("startup.error_folder", &format!("cannot locate the exe folder: {err}"), None),
    };
    if let Err(err) = paths.ensure_dirs() {
        // Without the log folder there is nowhere to write; show the reason.
        let text = Dict::load(&paths.base).t("startup.error_dirs");
        winutil::error_box(&format!("{text}\n{err}"));
        std::process::exit(1);
    }
    logger::init(&paths.logs, "almacen");
    // The first line of every start names the version.
    log::info!(
        "Almacen (Simple Warehouse) {} starting in {}{}",
        env!("CARGO_PKG_VERSION"),
        paths.base.display(),
        if args.demo { " (demo)" } else { "" }
    );
    for unknown in &args.unknown {
        log::warn!("unknown argument ignored: {unknown}");
    }
    let dict = Dict::load(&paths.base);

    let mut settings = match Settings::load_or_create(&paths.settings) {
        Ok(settings) => settings,
        Err(err) => fail("startup.error_settings", &err.to_string(), Some(&dict)),
    };
    settings.apply_options(&paths.base.join("options.json"));
    log::info!("port {}", settings.port);

    if args.seed_demo {
        match seed_demo(&paths) {
            Ok(n) => log::info!("demo database made with {n} products: {}", paths.db.display()),
            Err(err) => fail("startup.error_database", &format!("seeding failed: {err:#}"), Some(&dict)),
        }
        return;
    }


    // The logo is a file the club may replace; create the default one once.
    match logo::ensure_default(&paths.base, &settings.logo_path) {
        Ok(true) => log::info!("default logo written to {}", logo::resolve(&paths.base, &settings.logo_path).display()),
        Ok(false) => {}
        Err(err) => log::warn!("cannot write the default logo: {err}"),
    }

    // Single instance: a second start only brings the interface up.
    let url = format!("http://localhost:{}", settings.port);
    let mut claim = winutil::claim_single_instance(&instance_name(&paths));
    if args.after_update {
        // The previous version is still closing.
        for _ in 0..60 {
            if matches!(claim, Instance::First(_)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
            claim = winutil::claim_single_instance(&instance_name(&paths));
        }
        log::info!("started after an update");
    }
    let _instance = match claim {
        Instance::First(guard) => guard,
        Instance::AlreadyRunning => {
            log::info!("already running; opening the browser and leaving");
            if !args.no_browser {
                winutil::open_app(&url);
            }
            return;
        }
    };

    // The demo never registers itself to start with Windows.
    if !args.demo {
        if let Ok(exe) = std::env::current_exe() {
            winutil::apply_autostart(settings.autostart, &exe);
        }
    }

    let db = match Db::open(&paths.db) {
        Ok(db) => db,
        Err(err) => fail("startup.error_database", &format!("database failure: {err:#}"), Some(&dict)),
    };

    // The interface language chosen in Ajustes.
    dict.apply_saved(&db.lock());

    let state = Arc::new(App {
        paths,
        settings: std::sync::RwLock::new(settings),
        db,
        dict,
        demo: args.demo,
        backup: backup::BackupState::default(),
        update_waiting: std::sync::Mutex::new(None),
    });

    let runtime = match tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build() {
        Ok(runtime) => runtime,
        Err(err) => fail("startup.error_server", &format!("runtime: {err}"), Some(&state.dict)),
    };

    runtime.block_on(async move {
        let port = state.settings().port;
        let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let listener = match tokio::net::TcpListener::bind(address).await {
            Ok(listener) => listener,
            Err(err) => {
                let text = state.dict.tf("startup.error_port", &[("port", &port.to_string())]);
                log::error!("cannot listen on {address}: {err}");
                winutil::error_box(&text);
                std::process::exit(1);
            }
        };
        log::info!("listening on http://{address}");

        tokio::spawn(backup::scheduler(state.clone()));
        tokio::spawn(jsondump::scheduler(state.clone()));
        if !state.demo {
            selfupdate::ensure_drop_dir(&state.paths.base);
            tokio::spawn(selfupdate::watcher(state.clone()));
        }

        if state.settings().open_browser_on_start && !args.no_browser {
            winutil::open_app(&url);
        }

        let router = web::router(state.clone());
        if let Err(err) = axum::serve(listener, router).await {
            log::error!("server stopped: {err}");
        }
    });
}

/// `--seed-demo`: a fresh demo database (only the demo folder is touched).
fn seed_demo(paths: &Paths) -> anyhow::Result<usize> {
    let _instance = match winutil::claim_single_instance(&instance_name(paths)) {
        Instance::First(guard) => guard,
        Instance::AlreadyRunning => anyhow::bail!("Almacén is running: close it first"),
    };
    // Paths of the demo always end in data-demo; refuse anything else.
    if !paths.data.ends_with("data-demo") {
        anyhow::bail!("not the demo folder: {}", paths.data.display());
    }
    for name in ["tienda.db", "tienda.db-wal", "tienda.db-shm", "tienda.db-journal"] {
        let _ = std::fs::remove_file(paths.data.join(name));
    }
    for dir in [&paths.photos, &paths.docs] {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir)?;
    }
    let db = Db::open(&paths.db)?;
    let mut conn = db.lock();
    seed::seed(&mut conn, app::today(), &paths.photos).map_err(|e| anyhow::anyhow!("{}", e.message))
}


/// Name of the single-instance mutex: one per installation folder.
fn instance_name(paths: &Paths) -> String {
    let mut hasher = Sha256::new();
    hasher.update(paths.base.to_string_lossy().to_lowercase().as_bytes());
    let digest = hasher.finalize();
    format!("SimpleWarehouse-{:02x}{:02x}{:02x}{:02x}", digest[0], digest[1], digest[2], digest[3])
}

/// Log the technical reason, show the user-facing text and exit.
fn fail(text_key: &str, detail: &str, dict: Option<&Dict>) -> ! {
    log::error!("{detail}");
    let text = match dict {
        Some(dict) => dict.t(text_key),
        // The exe folder is unknown: only the built-in texts are available.
        None => Dict::load(std::path::Path::new("")).t(text_key),
    };
    winutil::error_box(&text);
    std::process::exit(1);
}
