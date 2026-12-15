# Simple Warehouse (Almacén)

A small stock program for the counter of a gym that sells supplements and accessories: products, suppliers, goods in, sales, stock counts, orders to suppliers, margins and stock value.

- One Windows executable, `almacen.exe`. No installer, no services, nothing to configure.
- The interface opens in Chrome or the new Edge as an app window, served from `127.0.0.1:8787`.
- Data in a plain SQLite file next to the exe (`data\almacen.db`); it opens with any SQLite tool.
- Interface in Spanish, with English.
- Money in euro. Prices are final prices: the program does no tax accounting.

It is built the same way as the gym's members program and shares its look, so the two feel like siblings on the same computer.

## Video guide (Spanish)

[![Almacén · guía en vídeo](docs/video/almacen-guia-es.png)](https://realmag777.github.io/simple-warehouse/video/)

**[Watch the guide (3 min 15 s)](https://realmag777.github.io/simple-warehouse/video/)**: new supplier, new product, receiving goods with and without a barcode scanner, selling with and without it (card or cash with change), documents, stock adjustments, a customer return, an order to a supplier, a stock count.

A 1-minute version (supplier, receive, sell) is on the same page. The files themselves are in [docs/video](docs/video/). Spanish subtitles (`.srt`) are next to each video. Everything shown is the program's own demo data. How the videos are made: `tools/promo/README.md`.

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
