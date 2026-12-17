# Simple Warehouse (Almacén)

> **The version for the club is on branch [`master2`](https://github.com/realmag777/simple-warehouse/tree/master2)**: a simple catalogue of product tiles with Vender / Consumo propio and statistics. Working on it at the club: [`docs/START-HERE.md` on master2](https://github.com/realmag777/simple-warehouse/blob/master2/docs/START-HERE.md). This branch (`main`) keeps the earlier complete stock program.

A small stock program for the counter of a gym that sells supplements and accessories: products, suppliers, goods in, sales, stock counts, orders to suppliers, margins and stock value.

- One Windows executable, `almacen.exe`. No installer, no services, nothing to configure.
- The interface opens in Chrome or the new Edge as an app window, served from `127.0.0.1:8787`.
- Data in a plain SQLite file next to the exe (`data\almacen.db`); it opens with any SQLite tool.
- Interface in Spanish, with English.
- Money in euro. Prices are final prices: the program does no tax accounting.

It is built the same way as the gym's members program and shares its look, so the two feel like siblings on the same computer.

It opens in a simple mode: a start screen with three big buttons (sell, receive goods, what the staff take) and only the everyday fields. Ajustes, General switches to the complete mode with orders, statistics, lots, discounts and every filter.

## Quick start (development)

```powershell
cargo build
copy settings.example.json target\debug\settings.json
target\debug\almacen.exe --seed-demo 120
target\debug\almacen.exe --demo
```

The browser opens at `http://localhost:8787`. `--no-browser` starts without a window.

See `docs/SPEC.md` for what the program does, `docs/BUILD.md` for building and the command line, `docs/DECISIONS.md` for choices made along the way.

## Licence

MIT, see `LICENSE`. Copyright (c) 2026 Rostislav Sofronov (realmag777), https://realmag777.com.
