# Simple Warehouse (Almacén)

The shop of a gym as one screen: every product a tile with its picture, price and units left, like an online shop. A search on top, a green + to add a product. A tile opens the product with two big buttons: **Vender** (a sale) and **Consumo propio** (taken by the family or staff: out of stock without being a sale). Every sale and every own use is signed with a seller's password and recorded; the last one can be undone, and a sale of any day can be returned.

- One Windows executable, `almacen.exe`. The only settings on screen are the sellers and their passwords.
- The interface opens in Chrome or the new Edge as an app window, served from `127.0.0.1:8787`.
- Data in a plain SQLite file next to the exe (`data\tienda.db`); it opens with any SQLite tool. Daily backup zip in `copias\`.
- Interface in Spanish, with English. Money in euro.

This is branch `master2`, the simple catalogue the club asked for after trying the complete stock program. The complete program (receipts, documents, lots, orders, counts, statistics) is on branch `main`, tag `v0.8-simple`.

**Working on it at the club with Claude Code: start with [docs/START-HERE.md](docs/START-HERE.md).**

## Quick start (development)

```powershell
cargo build
copy settings.example.json target\debug\settings.json
target\debug\almacen.exe --seed-demo
target\debug\almacen.exe --demo
```

The browser opens at `http://localhost:8787`. `--no-browser` starts without a window.

See `docs/SPEC.md` for what the program does, `docs/BUILD.md` for building and the command line, `docs/DECISIONS.md` for choices made along the way.

## Licence

MIT, see `LICENSE`. Copyright (c) 2026 Rostislav Sofronov (realmag777), https://realmag777.com.
