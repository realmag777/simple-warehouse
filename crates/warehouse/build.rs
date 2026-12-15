//! Build script: embeds the program icon into the Windows executable.

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/almacen.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/almacen.ico");
        res.set("ProductName", "Almacén");
        res.set("FileDescription", "Almacén (Simple Warehouse)");
        res.set("LegalCopyright", "Copyright (c) 2026 Rostislav Sofronov (realmag777), MIT");
        if let Err(err) = res.compile() {
            eprintln!("error: cannot embed the icon: {err}");
            std::process::exit(1);
        }
    }
}
