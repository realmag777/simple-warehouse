# Changelog

Newest first. Each stage of docs/SPEC.md (section 14) ends with an entry and a tag.

## v0.0-shell (stage 0)

- New repository: README, MIT licence, `.gitignore`, `CLAUDE.md`, the specification in `docs/SPEC.md`.
- The shell taken from the members program and adapted: startup order, single instance per folder, `--no-browser`, `--demo`, `--after-update`, `--check-db`; error dialog (silent in debug builds), Chrome/new Edge as an app window, autostart entry `SimpleWarehouse`; folders next to the exe; rotating log `logs\almacen.log` (10 × 5 MB) whose first line of every start names the version; Spanish/English dictionaries with an override file next to the exe; club logo file; plain SQLite with baseline + migrations; the embedded interface bound to 127.0.0.1 with Host/Origin checks.
- The interface: the same `app.css`, top bar with club logo, name and demo badge, the left column with Productos / Proveedores / Documentos, search with "search by", sort, chips, a windowed list and the main button; Ajustes with the General tab (club name, logo, language, port, start with Windows).
- Own icon: a blue crate (`tools\make-icon.ps1` from `ui\icon.svg`).
- Build with the MSVC toolchain offline (`tools\build-msvc.ps1`); headless screen check `tools\e2e\stage0.mjs`.
