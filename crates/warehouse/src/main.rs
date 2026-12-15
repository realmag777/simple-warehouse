//! Almacén (Simple Warehouse): stock, receipts and sales for a gym counter.
//!
//! One executable; the interface is served to Chrome or the new Edge from
//! `127.0.0.1`. All data lives in folders next to the exe.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod backup;
mod config;
mod db;
mod docpdf;
mod export;
mod fmt;
mod fsbrowse;
mod i18n;
mod import;
mod labels;
mod logger;
mod lots;
mod logo;
mod mcp;
mod media;
mod paths;
mod pdf;
mod reports;
mod seed;
mod selfupdate;
mod settings;
mod stats;
mod stock;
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
    /// Make the demo database with this many products and a year of history.
    seed_demo: Option<usize>,
    /// Integrity check and stock recount report, then exit.
    check_db: bool,
    /// Serve the Model Context Protocol on stdin/stdout (Claude Desktop).
    mcp: bool,
    /// Import a product list (CSV or Excel): plan only, or write with `apply`.
    import_products: Option<String>,
    apply: bool,
    unknown: Vec<String>,
}

fn parse_args() -> Args {
    let mut args = Args::default();
    let mut raw = std::env::args().skip(1).peekable();
    while let Some(arg) = raw.next() {
        match arg.as_str() {
            "--demo" => args.demo = true,
            "--seed-demo" => {
                // An optional number of products follows: --seed-demo 120
                let count = raw.peek().and_then(|next| next.parse::<usize>().ok());
                if count.is_some() {
                    raw.next();
                }
                args.seed_demo = Some(count.unwrap_or(seed::DEFAULT_PRODUCTS));
                args.demo = true;
            }
            "--no-browser" => args.no_browser = true,
            "--after-update" => {
                args.after_update = true;
                args.no_browser = true;
            }
            "--check-db" => args.check_db = true,
            "--mcp" => args.mcp = true,
            "--import-products" => args.import_products = raw.next(),
            "--apply" => args.apply = true,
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
    logger::init(&paths.logs, if args.mcp { "mcp" } else { "almacen" });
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

    let settings = match Settings::load_or_create(&paths.settings) {
        Ok(settings) => settings,
        Err(err) => fail("startup.error_settings", &err.to_string(), Some(&dict)),
    };

    if args.mcp {
        // A thin bridge to the running program: no database of its own.
        log::info!("MCP server started for port {}", settings.port);
        mcp::run(settings.port);
        return;
    }

    if args.check_db {
        let text = match check_db(&paths) {
            Ok(text) => text,
            Err(err) => format!("ERROR: {err:#}\n"),
        };
        let _ = std::fs::write(paths.logs.join("check-db.txt"), text.replace('\n', "\r\n"));
        log::info!("database check written to logs\\check-db.txt");
        return;
    }

    if let Some(count) = args.seed_demo {
        match seed_demo(&paths, count) {
            Ok(n) => log::info!("demo database made with {n} products: {}", paths.db.display()),
            Err(err) => fail("startup.error_database", &format!("seeding failed: {err:#}"), Some(&dict)),
        }
        return;
    }

    if let Some(file) = args.import_products.as_deref() {
        let text = match import_products(&paths, file, args.apply) {
            Ok(text) => text,
            Err(err) => format!("ERROR: {err:#}\n"),
        };
        let name = if args.apply { "import-products-applied.txt" } else { "import-products-plan.txt" };
        let _ = std::fs::write(paths.logs.join(name), text.replace('\n', "\r\n"));
        log::info!("product import report written to logs\\{name}");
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

/// `--check-db`: open the database, check it and report what it holds.
fn check_db(paths: &Paths) -> anyhow::Result<String> {
    let _instance = match winutil::claim_single_instance(&instance_name(paths)) {
        Instance::First(guard) => guard,
        Instance::AlreadyRunning => anyhow::bail!("Almacén is running: close it first"),
    };
    let db = Db::open(&paths.db)?;
    let conn = db.lock();
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let mut out = format!("Almacen {}\nintegrity: {integrity}\nschema version: {version}\n", env!("CARGO_PKG_VERSION"));
    out.push_str(&stock::recount_report(&conn, app::today())?);
    Ok(out)
}

/// `--seed-demo N`: a fresh demo database (only the demo folder is touched).
fn seed_demo(paths: &Paths, count: usize) -> anyhow::Result<usize> {
    let _instance = match winutil::claim_single_instance(&instance_name(paths)) {
        Instance::First(guard) => guard,
        Instance::AlreadyRunning => anyhow::bail!("Almacén is running: close it first"),
    };
    // Paths of the demo always end in data-demo; refuse anything else.
    if !paths.data.ends_with("data-demo") {
        anyhow::bail!("not the demo folder: {}", paths.data.display());
    }
    for name in ["almacen.db", "almacen.db-wal", "almacen.db-shm", "almacen.db-journal"] {
        let _ = std::fs::remove_file(paths.data.join(name));
    }
    for dir in [&paths.photos, &paths.docs] {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir)?;
    }
    let db = Db::open(&paths.db)?;
    let mut conn = db.lock();
    seed::seed(&mut conn, count.clamp(10, 2000), app::today()).map_err(|e| anyhow::anyhow!("{}", e.message))
}

/// `--import-products <file> [--apply]`: the plan of a product import, or
/// the import itself (the program must be closed to write).
fn import_products(paths: &Paths, file: &str, apply: bool) -> anyhow::Result<String> {
    let bytes = std::fs::read(file).map_err(|e| anyhow::anyhow!("{file}: {e}"))?;
    let table = import::read_table(&bytes, file)?;
    let _instance = if apply {
        match winutil::claim_single_instance(&instance_name(paths)) {
            Instance::First(guard) => Some(guard),
            Instance::AlreadyRunning => anyhow::bail!("Almacén is running: close it before applying the import"),
        }
    } else {
        None
    };
    let db = Db::open(&paths.db)?;
    let mut conn = db.lock();
    let plan = import::plan(&conn, &table)?;
    if !apply {
        return Ok(import::report(&plan, None));
    }
    let tx = conn.transaction()?;
    let number = import::apply(&tx, &plan, app::today(), &app::now_string()).map_err(|e| anyhow::anyhow!("{}", e.message))?;
    tx.commit()?;
    Ok(import::report(&plan, Some(&number)))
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
