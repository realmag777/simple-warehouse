# Hand-over

Read this first when you take the project over. Then `docs/SPEC.md` (what the program is), `docs/DECISIONS.md` (choices made), `docs/LESSONS.md` (pitfalls met) and `docs/OPERATIONS.md` (the tools for the club computer).

## What it is

Almacén (Simple Warehouse) is the stock program of a gym counter: products and suppliers, goods in, sales at the counter, returns, adjustments, lots and expiry dates, stock counts, orders to suppliers, statistics, CSV exports, backups. It runs on the club's computer next to the members program and looks like it.

- One exe, `almacen.exe`, with the interface embedded; served on `127.0.0.1:8787` and opened in Chrome or the new Edge as an app window.
- Plain SQLite database `data\almacen.db` next to the exe; schema version in `PRAGMA user_version`, changes only through migrations.
- Spanish interface (`ui/es.json`), English (`ui/en.json`); a text can be overridden on site with an `es.json` next to the exe.

## Code map

| Where | What |
|---|---|
| `crates/warehouse/src/main.rs` | start-up, command line, single instance |
| `src/db/schema.rs` | baseline + migrations (version 5: lots) |
| `src/db/catalog.rs` | categories, suppliers, products |
| `src/db/docs.rs` | documents and the stock ledger: create, same-day edit, cancel, returns, counts |
| `src/stock.rs` | stock from the ledger, average cost, product list, order proposal |
| `src/lots.rs` | lots and expiry dates |
| `src/reports.rs`, `src/stats.rs` | statistics and the top bar figures |
| `src/pdf.rs`, `src/docpdf.rs` | the PDF writer and the printed documents |
| `src/export.rs`, `src/import.rs` | CSV exports, product import |
| `src/backup/`, `src/selfupdate.rs` | backups and restore, self-update |
| `src/labels.rs`, `src/mcp.rs`, `src/web/extras_api.rs` | price labels, the MCP bridge, the member lookup |
| `src/seed.rs` | the demo (`--seed-demo`) |
| `src/web/` | the HTTP API, one file per area |
| `crates/warehouse/ui/` | `app.js` (shell, list), `catalog.js`, `docs.js`, `sale.js`, `count.js`, `stats.js`, `extras.js`, `settings.js`, `app.css` (the members program's design system plus additions at the end) |
| `tools/e2e/` | headless screen checks per stage, the stand, the update test |
| `tools/gym/` | install, update and network kit for the club computer |

## State

- Stages 0 to 7 of the spec are done. Version 0.x until the owner has tried it at the club; stage "1.0" removes what he does not use and starts the 1.0.x numbering.
- Every stage has a headless screen check (`tools/e2e/stageN.mjs`) and unit tests (`cargo test`).
- Not yet verified on the club computer itself (Windows 10 1803): the build targets it the same way as the members program (static C runtime, Chrome/new Edge as app window), but the install kit has only been checked for syntax and on the development machine.

## Questions for the owner (spec, section 15)

To ask at the club, not before: how stock is kept today (a file to import?), payment methods at the counter, barcode scanner and printer, whether staff may see costs and margins, sales on account. The demo (`--seed-demo 120`, then `--demo`) is there to show the program before real data exists.

## Rules that matter

- No real data in git (products, prices from invoices, names, photos). Real files live under `run\`.
- A document of a past day is never edited or deleted: it is reversed by another document.
- Stock is never typed: it is the sum of the ledger. A wrong stock is fixed by an adjustment or a count.
- No windows on the developer's screen during tests (`--no-browser`, headless Edge, `ALMACEN_NO_OPEN`).
- No tax logic and no invoices (spec 7.2).
