# Build and command line

## Requirements (Windows)

- Rust with the `stable-x86_64-pc-windows-msvc` toolchain (rustup).
- Visual Studio Build Tools with "Desktop development with C++".

No Perl and no OpenSSL are needed: SQLite is compiled in (`rusqlite`, feature `bundled`).

## Build and test

```powershell
cargo build
cargo test
```

`tools\build-msvc.ps1` is the same build for a development machine whose cargo has no internet access: the toolchain is placed by hand (default `D:\rust-msvc\toolchain`) and the crates come from `vendor\` (made with `cargo vendor`, for example in Docker) through `.cargo-home\config.toml`:

```powershell
powershell -ExecutionPolicy Bypass -File tools\build-msvc.ps1            # debug build
powershell -ExecutionPolicy Bypass -File tools\build-msvc.ps1 test       # unit tests
powershell -ExecutionPolicy Bypass -File tools\build-msvc.ps1 build -Release
```

The static C runtime (`.cargo/config.toml`) lets the exe start on a clean Windows without the Visual C++ redistributable.

## Screen checks

```powershell
powershell -ExecutionPolicy Bypass -File tools\e2e\stand.ps1 start -Seed 1        # the demo shop
node tools\e2e\shop.mjs                                                           # the catalogue screen check
powershell -ExecutionPolicy Bypass -File tools\e2e\stand.ps1 stop
powershell -ExecutionPolicy Bypass -File tools\e2e\update-test.ps1               # self-update of a release build
```

The stand is `run\stand\` (ignored by git) on port 8787 with the demo database. The checks drive a headless Edge (no window), save screenshots in `run\shots\` and remove their browser profile. The update test runs a release build in `run\update-test\` on port 8789, drops the debug build into its `actualizar\` and checks the swap; it removes its folder at the end.

## Release and delivery

```powershell
powershell -ExecutionPolicy Bypass -File tools\build-msvc.ps1 build -Release
powershell -ExecutionPolicy Bypass -File tools\make-out.ps1
```

`out\Almacen\` and `out\Almacen-<version>.zip`: `almacen.exe`, `settings.json`, `INSTALAR.cmd`, `instalar.ps1`, `LEEME.txt`. Installation and updates: `docs/OPERATIONS.md`.

From 1.0.0 on, every build sent to the club raises the last number of the version in the root `Cargo.toml` (and `Cargo.lock`), gets a tag `vX.Y.Z` and shows in the window title.

## Command line

| Switch | Does |
|---|---|
| (none) | start and open the interface |
| `--no-browser` | start without opening a window (tests, service use) |
| `--demo` | use `data-demo\` instead of `data\` (badge "DEMO" in the top bar) |
| `--seed-demo` | make `data-demo\` anew with the demo shop (28 fictional products with photos, a morning of sales), then exit |
| `--after-update` | internal, used by the self-update |

The complete version (branch `main`) also had `--import-products`, `--check-db` and `--mcp`; the simple catalogue does not.

## Startup error codes

| Code | Cause |
|---|---|
| 0x7B1 | the database cannot be opened |
| 0x7C1 | port in use |
| 0x7C2 | `settings.json` is not valid JSON |
| 0x7C3 | cannot create the folders next to the exe |
| 0x7C4 | the local server did not start |

The technical cause is always written to `logs\almacen.log`.
