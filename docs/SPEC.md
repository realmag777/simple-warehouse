# Simple Warehouse: specification and starting brief

A small stock program for Sparta Club (Ibi, Spain). The owner sells sports supplements and accessories at the gym's counter: protein, creatine, pre-workout, bars and drinks, shakers, gloves, belts, straps. He needs to know what he has, what came from which supplier and at what cost, what he sold, at what price and with what margin, and what to order again.

It is built **the way Sparta Club's members program (`sparta.exe`, repository `martin-torno`) was built**: one Rust executable, a browser interface on `127.0.0.1`, a plain SQLite database next to the exe, Spanish on screen, the same look. The owner already uses `sparta.exe` every day. This program must feel like its sibling, so he never has to learn a second way of working.

**How to use this file.** Read it all once. Then do stage 0 (section 14), then the stages in order. Build everything this file lists. The developer will cut what the owner does not use after showing it at the gym. That is cheaper than adding things later. Where this file leaves a choice open, decide, write the decision into `docs/DECISIONS.md` and go on. Stop and ask only for the points in section 15.

---

## 1. Decisions already made

| Topic | Decision |
|---|---|
| Name | **Simple Warehouse**: repository `simple-warehouse`, crate `warehouse`. On screen in Spanish it is **Almacén**; the exe is `almacen.exe`; the window title reads `Almacén · <club name> <version>` (for example `Almacén · Sparta Club 0.1.0`) |
| Program | A separate program, not part of `sparta.exe`: own exe, own database, own folder, own port. It runs on the same club computer next to `sparta.exe` |
| Repository | Its own new git repository (not a branch of `martin-torno`), public on GitHub under `realmag777`, licence MIT, `Copyright (c) 2026 Rostislav Sofronov (realmag777)`. Since it is public: **no real data, names, supplier contracts, prices from real invoices, IPs or passwords in git, ever** |
| Language | Interface in Spanish (`es.json` is the base) with English (`en.json`), as in Sparta. Code, comments, commits and docs in English |
| Money | Euro, integer cents in the database. Prices are final prices; no tax (IVA) logic (section 7.2) |
| Stack | Rust 2021, axum 0.8, tokio, rusqlite (**`bundled` SQLite, no SQLCipher**: Sparta dropped encryption, and without SQLCipher the build needs no OpenSSL and no Perl), serde/serde_json, chrono, rust-embed for the interface, the same small PDF writer, zip for backups. Plain HTML/CSS/JS interface, no framework, no build step |
| Target computer | The club computer runs **Windows 10 Home 1803 x64, never updated since 2019**. The program must run there. It opens Chrome or the new Edge as an app window (`--app=`), exactly like `sparta.exe` |
| Port | `127.0.0.1:8787` (Sparta uses 8777 and 8778) |

## 2. What to take from `martin-torno`

Copy these modules into the new repository and adapt them. Do not add `martin-torno` as a dependency or a git remote. Keep each file's tested behaviour and its tests, and strip everything about members, the turnstile, SMS and the scout.

| From `crates/sparta/src` | Take | Change |
|---|---|---|
| `main.rs` | startup order, single instance, `--no-browser`, `--demo`, `--seed-demo N`, `--after-update`, `--check-db`, `--backup-dir` | own flags (section 9); drop gate, import and key flags |
| `winutil.rs` | single instance, error dialog, open Chrome/Edge as app window, autostart entry | instance and autostart names `SimpleWarehouse` |
| `paths.rs` | everything lives next to the exe | own folder names (section 10) |
| `logger.rs` | rotation, 10 files of 5 MB | file name `almacen.log`; first line = version |
| `selfupdate.rs` | update by dropping the exe into `actualizar\` or the shared folder; old exe and DB kept in `antes-de-actualizar\<date>` | watches `almacen.exe`, not `sparta.exe` |
| `db/mod.rs`, `db/schema.rs` | baseline + `MIGRATIONS`, one function per version, one transaction, `PRAGMA user_version` | own schema (section 5); no SQLCipher code, no key file |
| `backup/` | zip with DB snapshot + JSON export of every table, restore, schedule, keep 30 daily / 12 monthly, optional AES password | folders `fotos`, `documentos` of this program |
| `pdf.rs` | A4 tables, Helvetica, Windows-1252, page numbers | add the documents of section 7 |
| `invoice.rs` | numbering without gaps per year, `safe_name`, saving to Desktop + own folder, the club's details from Ajustes | use for numbering sales notes and receipts |
| `export.rs` | CSV that a Spanish Excel opens: `;`, decimal comma, dd/mm/yyyy | own exports (section 8) |
| `i18n.rs` | `ui/es.json` + `ui/en.json` embedded, Spanish fallback, override file next to the exe, the test that keeps keys and placeholders in step | own texts |
| `logo.rs`, `media.rs` | club logo from settings, photos resized on upload | product photos |
| `web/mod.rs` | embedded interface + JSON API, bound to 127.0.0.1 | own API |
| `stats.rs` | twelve-month panel | sales, margin and stock value instead of fees |
| `mcp.rs` (later stage) | stdin/stdout MCP server that only calls the running program's HTTP API | own tools (section 13) |
| `ui/app.css` | **the whole design system unchanged**: colours, radii, inputs, buttons, chips, list rows, cards, modals, toasts, the 1366x768 fit | add only what new screens need, with the same tokens |
| `ui/index.html`, `ui/app.js` | the shell: top bar, left list, right pane, modals, toast, keyboard navigation in the list, the "browser too old" notice | new content |
| `tools/build-msvc.ps1`, `tools/gym/build-update.ps1`, `tools/gym/gym-install/*`, `tools/gym/red/*` | build, update through the shared folder `red 1`, install with one double-click | `almacen.exe`, own install folder |
| `docs/LESSONS.md` | read all of it before coding: the old computer, updates, interface lessons, invoice numbering, privacy | copy the lessons that apply into this repo's `docs/LESSONS.md` |

## 3. Features

Priority: **M** = must be there at the first visit; **S** = should, build it; **C** = could, build it if the M and S items are done and tested. Build all three; the owner chooses later.

### 3.1 Products (M)
- Card per product: name, brand, category, flavour/size (free text, for example "Chocolate 2 kg"), barcode (EAN, optional), internal code (`SKU`, generated if empty), default supplier, purchase price, sale price (PVP), minimum stock, location (free text, for example "Vitrina 2"), photo, notes, active/inactive.
- Margin shown on the card (€ and %), computed from the average cost and the PVP.
- Stock shown on the card is **computed** from movements, never typed (section 6).
- History on the card: every movement of this product, newest first, with document and date.
- Inactive products leave the default list but stay in history and search. Products with movements are never deleted, only deactivated.
- Duplicate a product (another flavour of the same protein) with one button (S).

### 3.2 Suppliers (M)
- Card: name, NIF/CIF, contact person, phone, e-mail, web, address, payment terms (free text), delivery days (free text), notes, active/inactive.
- On the card: the supplier's products, their receipts, money spent per month and per year.

### 3.3 Goods in: receipts / albaranes de entrada (M)
- New receipt: supplier, date, the supplier's document number (albarán/factura), lines of product, quantity, unit cost (what the gym paid per unit), lot and expiry date (optional, S), notes.
- Scanning a barcode adds the line or raises its quantity.
- Saving a receipt adds stock and updates the average cost (section 6).
- A saved receipt is corrected by a correcting receipt, not edited, once a day has passed. On the same day it can be edited (with an audit entry).
- New products can be created from inside the receipt.
- Return to supplier (S): a movement that takes stock out with the supplier and a reason.

### 3.4 Sales (M)
- A quick sale screen at the counter: scan or search products, quantity, price (PVP prefilled, can be changed, the change is logged), discount per line or on the total (S), payment method (efectivo, tarjeta, Bizum, other), total, "Cobrar".
- A sale is saved at once on "Cobrar"; there is no separate "Guardar" (a Sparta lesson: the owner forgot it).
- Optional customer on a sale: free text, or a Sparta member looked up by number (C, section 13).
- Cancel a sale (devolución): a reversing sale with a reason, never a deletion.
- Selling more than the computed stock is **allowed with a visible warning**. The counter must never be blocked by a count that is wrong; the stock count fixes it (3.5).

### 3.5 Stock count and adjustments (M)
- Adjustment with a reason: merma/rotura, caducado, consumo propio (staff, the gym's own use), regalo/promoción, otro. Each takes stock out (or in) at average cost.
- Stock count (inventario/recuento, S): print a count sheet per location or category, type the counted quantities, the program shows the differences, confirm creates one adjustment per difference.

### 3.6 Lists, filters, search (M)
- Left list as in Sparta: search box with a "search by" selector (nombre, código de barras, código interno, proveedor), sort selector, filter chips, the list, count and the main button at the bottom.
- Chips for products: Todos, Activos, Stock bajo (≤ minimum), Sin stock, Caducan pronto (S, within the days set in Ajustes), Sin movimiento (no sale in 90 days, S), Inactivos. Category filter as a select (S).
- A barcode scanner is a keyboard that types the digits and Enter: the search box must accept it and open the product at once.
- Print the current list (the printer button next to search, as in Sparta).

### 3.7 Orders to suppliers (S)
- "Pedir": a proposal per supplier of everything at or under the minimum stock, quantity = up to a target (minimum × 2 by default, editable per product), editable, printed or saved as PDF to send.
- An order can be turned into a receipt when the goods arrive (pre-filled lines).

### 3.8 Statistics and reports (S)
- Top bar figures (always visible, like Sparta's): Ventas hoy, Ventas este mes, Margen este mes, Valor del stock, Stock bajo (count, click = chip).
- Statistics pane (same place and button as Sparta's "Estadísticas"): sales and margin per month for 12 months, best sellers by units and by margin, sales per category, per payment method, purchases per supplier, stock value over time (from month-end snapshots, C).
- Caja del día (S): today's sales by payment method, cash expected in the till, printable as a daily close.
- Every report can be exported to CSV and printed to PDF.

### 3.9 Settings: Ajustes (M)
Tabs like Sparta's: General (club name, logo, language, port, start with Windows), Empresa (the club's details printed on documents: name, address, phone; NIF optional), Ventas (payment methods on/off, numbering of sales notes), Stock (default minimum, "caducan pronto" days, allow selling without stock: yes with warning / no), Categorías (list, order), Copias de seguridad (folders, hour, keep, password), Actualizaciones (shared folder).

### 3.10 Data safety (M)
- Audit log of every change (who is always "the program's user", what, before/after, when), as in Sparta.
- Backups and self-update exactly as in Sparta (section 2).
- Import of an existing product list from CSV/Excel (S): name, barcode, cost, PVP, stock. A dry-run report first, then apply. The owner may keep his current list in a notebook or Excel; ask (section 15).

### 3.11 Simple mode and staff consumption (added after the owner's first look)
- Simple mode, on by default, switched in Ajustes, General: the start screen has three big buttons (Vender F2, Recibir mercancía F3, Personal F4) and small ones (find a product, new product, new supplier); the top bar shows only Ventas hoy and Stock bajo; Pedir, Estadísticas, the rarer list filters, the lot code on receipts (the expiry date stays), the line discount, the total discount and the customer on sales are hidden. Nothing is lost: switching it off shows everything again.
- Personal: the owner keeps a list of people (staff, family). Somebody taps their name, scans or searches what they take and presses Apuntar. Each record is an adjustment "consumo" in the person's name: stock goes down at average cost, sales and their figures do not change. Each person has a folder: what they took in a month, at sale price and at cost; a record is cancelled from the document card like any other. People can be renamed or taken off the list; their records stay.

## 4. Screens

The layout is Sparta's, unchanged: a 48 px top bar, a left column with the list, a right pane with the card. Modals for short tasks, a toast for every result ("Venta guardada", "Recepción guardada: 12 unidades"). Everything fits 1366x768 without scrolling the page.

**Top bar.** Left: logo + club name (+ demo badge). Middle: the figures of 3.8. Right: buttons **Vender**, **Recibir**, **Pedir** (S), **Estadísticas**, and the gear for **Ajustes**. Indicators like Sparta's backup indicator: last backup, an update waiting.

**Left column.** A small segmented control at the top switches the list between **Productos**, **Proveedores** and **Documentos** (receipts, sales, adjustments, orders, newest first, filter by type and date range). Then search, sort, chips, list, footer with count and the main button: "Nuevo producto" / "Nuevo proveedor" / "Nuevo documento" (asks which).

**List rows.** Product: name + flavour/size, stock with a coloured dot (green above minimum, orange at or under, red at zero or below, grey inactive), PVP. Supplier: name, phone, number of products. Document: type, number, date, party, total.

**Right pane.** The card of what is selected in the list, or the sale / receipt being made, or the statistics pane. The sale screen is big and simple: scan field on top with focus, lines in the middle, total and payment buttons at the bottom, large enough for a quick sale at a busy counter.

**Keyboard.** Up/down in the list, Enter opens, Escape closes a modal, F2 = Vender, F3 = Recibir (shown on the buttons as hints). The scanner's Enter must not submit a sale by accident: in the sale screen Enter after a code adds the line; "Cobrar" needs a click or F9.

Keep everything the owner might use visible and remove what he does not use (a Sparta rule): no hidden fields, no "advanced" panels.

## 5. Data model

SQLite, `data\almacen.db`, schema version in `PRAGMA user_version`, baseline + `MIGRATIONS` as in Sparta. Money in integer cents, quantities in integer units (a product sold by weight is not expected; if the owner needs it, add a decimal quantity then). Dates stored as ISO text (`2026-12-15`, timestamps `2026-12-15T10:31:00` local time, the gym has one time zone). Foreign keys on.

| Table | Columns (main) |
|---|---|
| `suppliers` | id, name, nif, contact, phone, email, web, address, payment_terms, delivery_days, notes, active, created_at, updated_at |
| `categories` | id, name, position |
| `products` | id, sku (unique), ean (unique when not empty), name, brand, variant, category_id, supplier_id, cost_cents (last purchase), avg_cost_cents (moving average), price_cents (PVP), min_stock, target_stock, location, photo, notes, active, created_at, updated_at |
| `documents` | id, kind (`receipt`, `sale`, `return_sale`, `return_supplier`, `adjustment`, `count`, `order`), number (per kind and year, no gaps), date, supplier_id, customer (text), customer_ref (Sparta member number, C), payment (`cash`, `card`, `bizum`, `other`), supplier_doc (their albarán/invoice number), reason, notes, total_cents, created_at, cancelled_by (id of the reversing document) |
| `document_lines` | id, document_id, product_id, qty (signed: + in, − out), unit_cost_cents, unit_price_cents, vat_pct, discount_cents, lot, expiry |
| `stock_lots` (S) | id, product_id, lot, expiry, qty_in, qty_left, receipt_line_id |
| `meta` | key/value: settings that are not in `settings.json` (company details, numbering, payment methods, categories order) |
| `audit` | id, at, entity, entity_id, action, before_json, after_json |

`document_lines` is the stock ledger. **Stock of a product = sum of `qty` of its lines in documents that are not cancelled.** Order lines (`kind = order`) do not count. A view `v_stock` gives stock, stock value and last movement per product; the list and the figures read it.

## 6. Rules

- **Stock** is computed from the ledger (section 5), never stored as a typed number. A wrong stock is fixed by an adjustment or a count, which leaves a trace.
- **Average cost**: on every receipt, `avg = (stock_before × avg_before + qty × unit_cost) / (stock_before + qty)`, with `stock_before` taken as 0 when it is negative. Returns to the supplier take stock out at their unit cost. Adjustments and sales take stock out at the average cost; the line stores it, so margins of the past never change.
- **Margin of a sale line** = (sale price − average cost at the time) × qty. No tax is taken out.
- **Lots and expiry (S)**: a receipt line with an expiry date creates a lot; sales consume lots oldest expiry first (FIFO by expiry) automatically; "Caducan pronto" lists lots with `qty_left > 0` and expiry within N days; an adjustment "caducado" picks the lot.
- **Corrections**: documents older than today are never edited or deleted. They are cancelled by a reversing document that points to them (`cancelled_by`), and the list shows both. Same-day edits are allowed and audited.
- **Numbers**: no gaps per kind and year; a cancelled document keeps its number.
- **Dates**: anything "on a date" (daily snapshot for statistics, backups) runs when the program starts and on the hour while it runs, never only at midnight. The club computer is switched off at night (a Sparta lesson).

## 7. Documents and printing

All PDFs are A4, made by the own PDF writer (no library, nothing to install), saved in `documentos\<kind>\<year>\` next to the exe and, for the ones the owner hands out, also opened at once for printing. File names with `safe_name`.

### 7.1 Documents
- **Albarán de entrada** (receipt): supplier, date, their document number, lines, total. (M)
- **Nota de venta** for the customer: club details, number, date, lines, total, payment method. (M)
- **Devolución** (reversing sale), **ajuste**, **recuento** sheets. (M/S)
- **Pedido a proveedor** to send by e-mail or WhatsApp as a PDF. (S)
- **Listado de stock / inventario valorado** (stock and value at cost, by category). (M)
- **Cierre de caja** of the day. (S)
- **Price labels** with name, PVP and barcode (EAN-13 drawn as bars in the PDF, Code 128 for the internal code), A4 label sheets (S/C).

### 7.2 Taxes and invoices: out of scope
These are small internal sales to the gym's own members. The program does no tax accounting: no IVA rates, no tax breakdown, no facturas, no fiscal registration. The sale document is a plain **"Nota de venta"**. If the owner later wants invoices, he will say so and it becomes a separate task; do not research or prepare for it now.

## 8. Exports
CSV as in Sparta (`;`, decimal comma, dd/mm/yyyy, UTF-8 with BOM so Excel shows accents): products with stock and value, suppliers, documents of a period with lines, sales per product per month, the audit log. One click each in a "Exportar" tab, as in Sparta.

## 9. Command line

| Flag | What |
|---|---|
| (none) | start, open the interface |
| `--no-browser` | start without opening a window (tests, service use) |
| `--demo` | use `data-demo\` instead of `data\` (badge "DEMO" in the top bar) |
| `--seed-demo N` | fill the demo database with N products and a year of believable history (section 12) |
| `--import-products <file.csv> [--apply]` | import a product list: report first, write only with `--apply` (S) |
| `--check-db` | integrity check and stock recount report |
| `--backup-dir <dir>` | make a backup now into that folder |
| `--after-update` | internal, used by the self-update |
| `--mcp` | MCP server on stdin/stdout (C, section 13) |

## 10. Folders next to the exe

```
almacen.exe
settings.json          (port, autostart, language, update folder; no secrets in git: settings.example.json only)
data\almacen.db        (data-demo\ for --demo)
fotos\                 product photos
documentos\            PDFs by kind and year
copias\                local backups (more folders in Ajustes)
logs\almacen.log
actualizar\            drop a new almacen.exe here to update
antes-de-actualizar\   previous exe + database per update
es.json / en.json      optional text overrides
```

Install folder on the club computer: `C:\Almacen\` (Sparta's is `C:\SpartaGym\`). A desktop shortcut "Almacén" with the program's icon. Autostart with Windows on, like Sparta.

## 11. Look

- Same `app.css` tokens as Sparta: background `#f2f2f7`, white cards with 12 px radius, system blue `#007aff` for everything that can be pressed, green/orange/red only for states, the same fonts, inputs, chips, list rows and modals. Do not invent a new style.
- Own icon so the two programs are not confused on the taskbar: the same blue, a simple box/crate shape, made the way Sparta's icon is (`tools/make-icon.ps1` from an SVG).
- Club logo from Ajustes in the top bar, as in Sparta.
- Every text on screen comes from `es.json`. Spanish words the owner uses at the counter: "Vender", "Cobrar", "Recibir mercancía", "Proveedor", "Albarán", "Stock", "Caducidad", "Pedido", "Inventario". Check wording with him at the gym; the override file allows changing it on site without a rebuild.

## 12. Demo data

`--seed-demo 120` makes a believable shop for showing the program before the real data exists, and it must add up (a Sparta rule: filters, cards and statistics agree).
- About 6 fictional suppliers (made-up names such as "Nutri Levante Distribuciones S.L.", NIF `B00000000`-style fakes, phones `600 000 0xx`, e-mails `@example.com`), 8 categories (Proteína, Creatina, Pre-entreno, Aminoácidos, Barritas y snacks, Bebidas, Accesorios, Ropa).
- About 120 products with flavours and sizes, costs and PVPs in euro with realistic margins (30–60 %).
- Twelve months of receipts, daily sales with a weekly rhythm (more on Monday and Tuesday evenings, fewer in August), a few returns, breakages and a count; some products at zero, some under minimum, a few lots expiring within 30 days.
- No real brand names needed; if used, only as plain words, no logos.

## 13. Later stage: links (C)
- **Sparta member on a sale**: if `sparta.exe` runs on the same computer, the sale screen can look a member up through Sparta's local API on `127.0.0.1:8777` by member number or name and store the number and name on the sale. Read-only, no shared database, nothing breaks if Sparta is closed.
- **MCP**: `almacen.exe --mcp` for Claude Desktop on the club computer, built like Sparta's `mcp.rs` (it only calls the running program's API): tools to ask stock, low stock, sales of a period, best sellers, and to make a draft order. Changes through MCP only as drafts the owner confirms on screen.

## 14. Stages

Each stage ends with: `cargo test` green on Windows, the program started with `--demo` and the screens checked in a headless browser (no window on the developer's screen), a short entry in `docs/CHANGELOG.md`, a commit and a tag. Work on a branch per stage, merge into `main` with `--no-ff`. `main` always builds and runs.

| Stage | Content | Tag |
|---|---|---|
| 0 | New repository, `git init`, README, LICENSE (MIT), `.gitignore` (`target/`, `run/`, `out/`, `data*/`, `settings.json`, `*.db`), `CLAUDE.md` (rules of section 16), copy the shell from `martin-torno` (main, winutil, paths, logger, i18n, web shell, app.css, build script). The empty program starts on 8787 with the top bar and an empty list | `v0.0-shell` |
| 1 | Schema, products, categories, suppliers: lists, cards, search, chips, photos, audit | `v0.1-catalog` |
| 2 | Receipts, average cost, stock from the ledger, adjustments, document list, PDFs of receipts and stock list | `v0.2-stock-in` |
| 3 | Sale screen, barcode scanning, payment methods, returns, nota de venta PDF, top bar figures | `v0.3-sales` |
| 4 | Lots and expiry, stock count, orders to suppliers | `v0.4-lots-orders` |
| 5 | Statistics, cierre de caja, CSV exports, product import | `v0.5-reports` |
| 6 | Backups, self-update, install kit for the club computer (`tools/gym`), demo seed polished, docs (`HANDOFF.md`, `OPERATIONS.md`, `BUILD.md`, `LESSONS.md`) | `v0.6-install` |
| 7 | Price labels, Sparta member lookup, MCP | `v0.7-extras` |
| 1.0 | After the owner tried it at the gym and the unused parts were removed | `v1.0.0` |

From `v1.0.0` on, every build sent to the gym raises the last number (1.0.1, 1.0.2…) in `Cargo.toml` and `Cargo.lock`, gets a tag, and shows in the window title, as in Sparta.

## 15. Questions for the owner (ask at the gym, not before)
1. How does he keep stock today (notebook, Excel, the supplier's invoices only)? Is there a file to import?
2. Payment methods he takes at the counter (cash, card terminal, Bizum)?
3. Does he want a barcode scanner (a USB scanner costs about 25–40 €) and a printer for labels or tickets, or A4 only?
4. Does staff sell too, and must they see costs and margins? (If not: a simple PIN to show costs, nothing more.)
5. Does he sell to members on account ("lo pago el mes que viene")? If yes, that is a debt list per customer, a new feature to agree first.

## 16. Never
- Never commit real data: product lists from the owner, supplier invoices, prices from real documents, customer names, photos of the shop, `settings.json` with real values. Real data lives only under `run/` (ignored by git).
- Never edit or delete a saved document of a past day; reverse it.
- Never change data in an update except through a migration; keep the previous exe and database.
- Never open a window on the developer's screen in tests; never listen on `0.0.0.0`.
- Never sign in to GitHub or any account on the club computers.
- Never push or publish without Ross asking for it.
- Never touch `sparta.exe`, its folder or its database from this program (the only contact is the read-only lookup of section 13).
