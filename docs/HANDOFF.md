# Hand-over

Read this when you take the project over (at the club, `docs/START-HERE.md` comes first). Then `docs/SPEC.md` (what the program is), `docs/DECISIONS.md` (choices made, newest at the end), `docs/LESSONS.md` (pitfalls met) and `docs/OPERATIONS.md` (the tools for the club computer).

## Branches

- `master2`: the simple catalogue (this hand-over). What the club uses next.
- `main`: the complete stock program up to tag `v0.8-simple` (receipts, documents, lots, orders, counts, statistics, Personal). Kept as it is; pieces may come back into `master2` when the owner asks for them.

## What it is

The gym's shop as tiles: search, a green + to add a product, a product opens with "Vender" and "Consumo propio". One exe, `almacen.exe`, with the interface embedded; served on `127.0.0.1:8787` and opened in Chrome or the new Edge as an app window. Plain SQLite `data\tienda.db` next to the exe. Spanish interface (`ui/es.json`), English (`ui/en.json`).

## Code map

| Where | What |
|---|---|
| `crates/warehouse/src/main.rs` | start-up, command line, single instance |
| `src/db/schema.rs` | baseline (suppliers, products, movements) + migrations |
| `src/db/shop.rs` | catalogue, product form, sell / own use / undo / return, statistics |
| `src/db/sellers.rs` | sellers and the administrator: who signs with which password |
| `src/jsondump.rs` | daily JSON copy of the whole database |
| `src/web/shop_api.rs` | the HTTP API of the catalogue and the photos |
| `src/web/mod.rs` | server, static files, local-only guard, bootstrap |
| `src/seed.rs` | the demo shop (`--seed-demo`) |
| `src/backup/`, `src/selfupdate.rs` | daily backup zip, self-update (from the complete version) |
| `src/media.rs` | photos: any picture in, a JPEG of at most 600 px out |
| `ui/index.html`, `ui/app.js`, `ui/app.css` | the one screen |
| `tools/e2e/shop.mjs` | headless screen check; `stand.ps1` the stand, `update-test.ps1` the self-update test |
| `tools/gym/` | installer and update kit for the club computer |

## State

- Version 1.0.8 (tag `v1.0.8`), in use at the club since December 2026: sellers with passwords, Ajustes, returns, camera and photo fitting, value of the stock, on top of the simple catalogue. 41 unit tests (`cargo test`) and the screen check (`tools/e2e/shop.mjs`, 56 checks) pass on Windows; the self-update test passes; a database of `shop-v0.4` opens and migrates.
- What was done at the club and why: `docs/HANDBACK.md`.
- Open with the owner: see `docs/START-HERE.md`, section 8.
