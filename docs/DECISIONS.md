# Decisions

Choices the specification leaves open, with the reason. Newest at the end of each section.

## Build and layout

- **Workspace with one crate, `crates/warehouse`, binary `almacen`.** Mirrors the members program, so its tools and habits carry over. The crate is `warehouse` as the spec says; the exe is `almacen.exe`.
- **Dependency versions are taken from the members program's `Cargo.lock`.** They are tested on the club computer's Windows already. `rusqlite` uses `bundled` (plain SQLite): no OpenSSL, no Perl.
- **Offline build on the development machine.** Cargo has no internet access there; crates are vendored into `vendor\` (ignored by git) with `cargo vendor` in Docker and `.cargo-home\config.toml` points cargo at them (`tools\build-msvc.ps1`). With internet access a plain `cargo build` works.
- **Demo data lives entirely in `data-demo\`** (database, `fotos`, `documentos`, `copias`), so a demo never leaves files in the real folders. Settings and logs are shared.
- **The demo never writes the autostart entry**, so trying the demo does not register it with Windows.

## Interface

- **Tab, taskbar and exe show the program icon (a blue crate); the top bar shows the club logo.** The spec asks for an own icon so the two programs are not confused on the taskbar, and for the club logo from Ajustes in the top bar. The default club logo is the crate until a logo is uploaded in Ajustes, General.
- **Club name, logo, port and autostart are edited in Ajustes, General** and written to `settings.json` (other fields of the file are kept). The members program had them file-only; the spec lists them in Ajustes. A new port takes effect after a restart.
- **The interface is split into several scripts** (`app.js` shell and list, `catalog.js`, `docs.js`, `sale.js`, `stats.js`, `settings.js`) that register their lists, panes and settings tabs. The members program had one large `app.js`; the warehouse has more screens.
- **Screen checks use an own small DevTools driver** (`tools/e2e/cdp.mjs`) over Node's built-in WebSocket and headless Edge: no npm packages, no window, profile removed after each run.
