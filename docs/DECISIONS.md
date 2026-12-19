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

## Catalog (stage 1)

- **The schema grows by migrations from the first stage on** (version 1 = settings and audit, version 2 = catalog, and so on), not by rewriting the baseline, so every development database is upgraded the way the club's will be.
- **Internal code (`sku`) when left empty: `P` + the product number, five digits (`P00042`).** Short enough for a Code 128 label, never reused, and the owner can still type his own code.
- **Barcodes are checked by their check digit** (EAN-8, UPC-A, EAN-13, GTIN-14) and are unique when not empty. A typo is caught at once instead of creating a product nobody can scan.
- **Photos: `fotos\<id>.jpg`, 600 px, column `photo_version`** (0 = no photo) instead of a file name: the file name never changes, the version in the URL refreshes the browser.
- **Margin on the card is the share of the PVP** ((PVP − cost) / PVP): what a shop calls "margen". The cost is the average cost once the product has movements, the typed purchase price before.
- **"Pedir hasta" (target stock) empty means minimum × 2**, as the spec says for orders; the field stays visible so the owner can change it per product.
- **A product is deleted only while it has no movements** (a typo); afterwards only "Activo" can be switched off. A category is removed and its products lose the category; nothing else changes.
- **Cards save with "Guardar" (and Ctrl+S); leaving a changed card asks "Guardar / Descartar / Cancelar".** A card is a deliberate edit, unlike a sale, which saves itself on "Cobrar".
- **Business settings (Empresa, Ventas, Stock) live in the database (`meta`)**, so they travel with backups; `settings.json` keeps only what is needed before the database opens.
- **A barcode typed or scanned into the product search opens that product; an unknown code offers a new product with the code filled in.**

## Stock in (stage 2)

- **Cancelling keeps both documents in the ledger.** The reversing document carries the opposite lines with the same costs and prices, and stock is the sum of all lines except orders. This gives the spec's result for a whole cancellation, also works for partial returns, and keeps the month of the return in the statistics. The original is marked `cancelled_by`, the reversal `cancels`; neither can be cancelled again.
- **A receipt is corrected by a correcting receipt (kind `receipt`, negative lines), numbered in the same series** (E…), as the spec asks.
- **Returns to the supplier enter the average-cost formula as a negative purchase at their unit cost**, so the value of the remaining stock stays right when a unit goes back at a price different from the average.
- **"Same day" means the day the document was saved** (its `created_at`), not its date: a receipt dated two days back but typed today can still be edited today. The year of a document cannot change in an edit (the number would leave a gap).
- **The average cost is replayed from the purchases in date order** after every receipt, edit or cancellation, instead of being adjusted step by step, so an edit gives the same average as if the receipt had been typed right the first time. Lines of sales, adjustments and counts keep the cost of their moment.
- **Number prefixes**: E receipt, V sale (configurable), D return of a sale, DP return to the supplier, A adjustment, I stock count, P order; `E2026-0001`.
- **Adjustments have a direction** (out / in) and one of the five reasons of the spec; their lines take the average cost.
- **The editors keep a draft in the browser** until the document is saved, so leaving a half-typed receipt loses nothing; a same-day edit asks before discarding.
- **PDFs are kept in `documentos\<kind>\<year>\<number>.pdf`.** "Imprimir" opens the file with the PDF program (never in development builds or with `ALMACEN_NO_OPEN`, so tests open no windows); "PDF" downloads it.
- **The document list shows the last 30 days by default** with a period selector (today, 7 days, 30 days, this month, last month, this year, everything, dates…); a search looks through every date.
- **The valued stock list (inventario valorado) is reached from the printer button of the product list**, grouped by category in the order of Ajustes, Categorías, with subtotals.

## Sales (stage 3)

- **A sale is saved by "Cobrar" (click or F9) and nothing else**; Enter in the scan field only adds a line, so a scanner can never charge by accident. The sale being made is kept in the browser until it is charged.
- **The payment method is chosen with large buttons, the first enabled one preselected** (efectivo by default). For cash an optional "Entregado" field shows the change; it is not stored.
- **A changed price is logged per line** in the audit log (`price_change`, list price → price charged) and the line keeps both prices, so the sales note and the statistics show what was charged.
- **A discount on the total is spread over the lines by amount** (the last line takes the rounding rest): margins per product stay right and partial returns give back the right share.
- **Returns: returning every unit of a sale is its cancellation (a reversing `return_sale`); returning some units is a partial return** at the same prices, costs and a proportional share of the discounts, linked by `source_id` (migration 4). A sale with partial returns is not cancelled at once (the rest is returned the same way), and a return is not cancelled (the sale is made again).
- **The sales note is printed on demand** ("Nota de venta" next to the last sale, and on the sale's card), not after every sale: most counter sales need no paper. It opens for printing as soon as it is asked for.
- **"Stock bajo" counts active products at or under their minimum, zero included**; the figure of the top bar and the chip use the same rule, so they always agree. "Sin stock" is the subset at zero or below.
- **The top bar shows money figures as the spec asks** (sales today, this month, margin this month, stock value). Who may see costs and margins is one of the questions for the owner (spec 15.4).

## Lots, counts and orders (stage 4)

- **A lot is made by a receipt line with a lot code or an expiry date**; lines without either are stock without a lot. The stock of a product never depends on lots: lots only say which units expire when.
- **Units leave lots oldest expiry first** (lots without a date last) on sales, returns to the supplier, adjustments out and counts with fewer units; an adjustment "caducado" names its lot (the lot column appears only for that reason). Partial returns go back to the lots the sale took from, cancellations reverse every lot movement, a cancelled receipt empties its lots. What is left of a lot is computed (`v_lots`), so it cannot drift.
- **"Caducan pronto" = units in lots expiring within the days of Ajustes, Stock** (30 by default), as the chip and the product card show.
- **The stock count types the units found; the differences are computed by the program when the count is confirmed**, against the stock of that moment, so a sale made while counting is not lost. Products left empty are not touched. One count document (I…) holds every difference, at the average cost.
- **The count sheet does not print the program's stock** (a blind count): it lists code, product, location and barcode with an empty "Contado" column. The screen shows program stock and difference while typing.
- **Counting scope: everything, one location or one category**, matching the spec's "per location or category" sheet. The typed counts are kept in the browser until confirmed.
- **"Pedir" proposes, per default supplier, every active product at or under its minimum, up to its "pedir hasta" (minimum × 2 when empty)**; products already in an open order are left out. Each supplier's proposal becomes an order (P…) with one button; products without a supplier need one chosen first. An order moves no stock; "Recibir" on an open order opens a receipt with its lines, and saving it marks the order received.

## Reports, exports, import (stage 5)

- **Statistics are computed from the ledger on every opening**, never stored: the figures of the top bar, the cards, the reports and the CSV files always agree.
- **The stock value at each month's end is replayed from the ledger** (units × the average cost of that moment) instead of month-end snapshots. It needs no job at midnight (the club computer is off at night) and also covers the months before the program was installed once their documents are in it.
- **Margin % in the statistics is the share of the sales** (margin / sales), like the product card.
- **Caja del día counts sales minus returns per payment method; "efectivo en caja" is the net of cash** (no opening float: the spec does not mention one). Its PDF ("Cierre de caja") is kept in `documentos\caja\<year>\`.
- **Every report of the statistics pane has CSV and PDF links**; the data exports (products, suppliers, documents with lines, sales per product per month, history of changes) are in Ajustes, Exportar, as in the members program.
- **The product import recognises the columns by their titles** (Spanish or English synonyms) instead of a mapping screen: the owner's list is small and the preview shows which columns were understood. Rows are matched to existing products by barcode, then internal code, then (when the row has neither) by name and flavour/size, so importing a list twice updates instead of doubling.
- **Imported stock becomes one count document ("Importación")** with the differences, so the ledger stays the only source of stock. A wrong barcode is dropped with a warning (the row still imports); a row without a name, or repeated in the file, is skipped. Missing categories and suppliers are created by name.
- **The import is also on the command line** (`--import-products <file> [--apply]`), writing its plan or result to `logs\`, for loading a list before the first start at the club.

## Install, backups, updates, demo (stage 6)

- **Backups always go to `copias\` next to the program**, plus up to five extra folders chosen in Ajustes. A club that never opens Ajustes still has daily copies; the extra folder (USB, synced cloud folder) protects against a dead disk.
- **The zip password is optional and empty by default**, as the spec lists it; Ajustes warns before saving one that a forgotten password makes the copies unreadable (the members program dropped encryption for that reason). Restore asks for the password when a zip needs one.
- **Backups include the PDFs of `documentos\`** besides the database, the JSON of every table and the photos: notes already handed out can be printed again after a disk loss.
- **The daily backup hour is 13:00 by default**: the club computer is on at midday; the scheduler also catches up as soon as the computer is on after that hour. The demo is backed up only by hand.
- **The update watcher is the members program's, with its own exe name**, so both programs can share one network folder: each takes only its own exe. A dropped file must be a Windows program over 1 MB that carries the name "almacen", otherwise it is set aside as `almacen.rechazado.exe`.
- **The installer puts an "Almacén" shortcut with the program's icon on the desktop** and switches on the start with Windows in `settings.json`; the program itself writes the autostart entry `SimpleWarehouse`. It never touches the members program or its folder, so the club logo is uploaded once in Ajustes, General rather than copied from there.
- **The network kit makes its own local user `almacen`** and reuses the share "red 1" when it exists; with the members program's shared folder already in place, no network setup is needed at all.
- **`--seed-demo` is deterministic** (fixed random seed): the demo is the same at every run, so screenshots and figures can be compared. Every document goes through the same functions as the screens; nothing is inserted directly, so the demo adds up.
- **`--check-db` replays the average costs and checks lots against stock without writing anything**; a wrong stock is fixed on screen with a count.

## Labels, member lookup, MCP (stage 7)

- **Labels: A4 sheets of 3 × 8 labels of 70 × 37 mm** (the common office label sheet), name, flavour/size, PVP and the barcode drawn as bars by the own PDF writer: EAN-13 / UPC-A / EAN-8 when the product has a barcode, Code 128 of the internal code otherwise. Printing can start at any position of a partly used sheet. Checked by decoding the rendered PDF with a barcode reader (zbar). From the product card (one product), the printer button of the product list (every product shown) and a receipt (one label per unit received).
- **Member lookup reads the members program's own list over its local API** (`sparta_url`, `http://127.0.0.1:8777` by default; only a loopback address is accepted), at most once a minute, and keeps only number, name and active. Nothing is written there and no database is shared; when the members program is closed the search says so and the sale goes on. The sale stores the member's name in "Cliente" and the number in `customer_ref`.
- **MCP (`almacen.exe --mcp`) is a bridge to the running program**, built like the members program's: read tools (products, low stock, expiring lots, sales summary, best sellers, suppliers) and one change, a draft order. The API refuses every other write marked as coming from MCP, and nothing works unless `mcp.enabled` is on in `settings.json`.
- **Draft orders are a status of orders (`draft`)**: they move nothing and are not in the "Pedir" exclusion, the document card offers "Confirmar pedido" (→ open) and "Anular". Without lines, a draft takes the program's own proposal for that supplier.

## Simple mode and Personal (stage 8, after the owner's first look)

- **Simple mode is the default and only hides, never removes.** The owner found the program and its 3-minute video too much at once. Everyday work is two buttons (sell, receive) plus what the staff take, so the start screen shows those as big buttons and the rest waits behind one switch in Ajustes, General (`interface.simple` in `meta`). Hidden in simple mode: Pedir, Estadísticas, three of the five top figures, the rarer list filters (sin movimiento, inactivos, devoluciones, pedidos), the lot code on receipts, the line discount, total discount and customer on sales. Kept: the expiry date on receipts (supplements expire and "Caducan pronto" depends on it), the editable price, cash given and change. Every screen check of stages 0-7 runs in the complete mode; stage 8 checks the simple one.
- **The start screen replaces the empty card** ("Elija un producto…") in both modes: three tiles (Vender F2, Recibir mercancía F3, Personal F4) and three small buttons (find a product, new product, new supplier).
- **What a person takes is an adjustment "consumo" with a person** (`documents.person_id`, database version 6, table `people`), not a sale and not a new kind of document: the ledger, cancellations, stock value and exports already handle adjustments, and sales figures must not count it. Only "consumo" adjustments may name a person, and only a person on the list. A cancellation names the same person, and the person's folder leaves out both the cancelled record and its cancellation.
- **Adjustments keep the sale price of the moment on their lines** (`list_price_cents`), so a person's folder shows what they took both at sale price and at cost. Nothing else reads that column for adjustments.
- **No payment, debt or PIN yet.** Whether staff pay for what they take, and whether each one needs a PIN so nobody records in another's name, are questions for the owner (asked at the gym). The folder already gives the monthly total at sale price for either answer.
- **People are taken off the list, never deleted**: their records stay in the documents and in their folder; they can be put back.

## The simple catalogue (branch master2, after the owner's sons tried the program)

- **Start again on a new branch, keep the complete program on `main`.** The sons found the program good but asked for two things: a button for what they take themselves (out of stock, not a sale) and a catalogue by pictures. The developer decided: the most primitive version, navigated as if buying in a shop; no settings; products, suppliers, price, sell, give away; record everything so documents can come later. The screens and the domain were written anew; the shell (exe, server, local-only guard, photos, daily backups, self-update, installer kit) was kept because it is proven and the club needs it anyway.
- **Its own database file, `data\tienda.db`.** A computer that already ran the complete version keeps its `almacen.db` untouched, and neither program can open the other's schema by mistake.
- **Stock is the sum of movements** (`sale`, `own_use`, `count`), never a stored number. Typing the units on a product records the difference as a `count` movement. This is the "fixation" asked for: documents, daily lists and reports can be built later from the same table without changing it.
- **"Consumo propio" does not name a person.** The sons asked for a button, not a list; the per-person folders of the complete version stay on `main` until asked for.
- **Undo, not edit.** A sale or an own use of today is undone once from the message that confirms it (a movement with the opposite quantity pointing to the first). Older movements are not undone on screen.
- **Stock may go below zero.** The shelf is right and the number is wrong: the sale goes through and the units are corrected on the product.
- **Suppliers are typed in the product form** (with the known names offered); a new name creates the supplier. No supplier screen.
- **A product without a photo still has a picture**: a colour from its name and an emoji guessed from words of the name (water, drink, shake, protein, bar, creatine, gloves, towel…). The catalogue reads by images from the first minute; real photos replace them.
- **No sorting options.** Tiles by name, a search on top (a search on top is enough).
- **Today's sales in the top bar** are the only figure: it costs nothing and the owner looks for it first.

## Who and statistics (shop-v0.3)

- **"Para quién" is one optional name for both buttons**: the customer of a sale or the person who took something. Statistics were asked for "to whom and when what was sold or given"; one field covers both without a second step, and an empty name still works for the quick sale of a bottle of water.
- **Names are plain text on the movement, not a people list.** The buttons offered are the names already used, most recent first; a name typed again with other capitals or accents is stored as first written, so one person stays one name in the statistics (SQLite's NOCASE compares only ASCII).
- **Statistics read only the movements.** Nothing new is stored for them; periods are counted on the day of the movement; undone actions are shown struck through and excluded from every total; the list stops at 500 lines (the totals do not).

## New products first, version in the top bar (gym-2026-12-18)

- **A product just added goes to the very top** and stays there, newest first, until the window is reloaded; then it takes its place by name. Asked by the owner so a new product is in sight right away. Kept in the page only (nothing stored), so the catalogue is still by name.
- **The window's title bar shows club, version and developer**: `Sparta Club v1.0.0 [desarrollado por botoscope.com]` (first tried in the page's top bar; the owner wanted it in the title bar). The text is `app.credit` in `es.json` / `en.json`.

## Sellers and passwords (gym-2026-12-18)

- **A sold-out product cannot be sold**, and no more units than are left: the sale button is grey ("Agotado") and the server refuses it too (`error.out_of_stock`). Own use may still take the stock below zero (the shelf is right, the number is corrected on the product).
- **Only sellers sell.** Each sale is signed with a seller's password typed on the product card; the password alone says who sells, so two people can never share one. The administrator password also sells.
- **Own use is signed like a sale** by any seller or the administrator, and keeps who took it. (Until v1.0.5 it needed the administrator password; Martin opened it to the sellers in v1.0.6.)
- **Ajustes** (top bar) opens with the administrator password: add a seller (name and password), change a seller's name or password, remove a seller (what they sold keeps their name), change the administrator password.
- **Only a SHA-256 hash of each password is stored** (table `sellers`, database version 3; the administrator's in `meta` once changed). The database stays plain SQLite. A forgotten administrator password: delete the `admin_password_hash` row of `meta` with any SQLite tool and the built-in one works again.
- **Every movement keeps who signed it** (`movements.seller`), shown in the statistics as "Vendedor".
- The demo shop has one seller, Marta, password `1234`.

## No "¿Para quién?"; no password prompts from the browser (gym-2026-12-18)

- **"¿Para quién?" is gone from the product card**: the owner does not want it. The column `movements.person` stays (older movements keep their names) but nothing new is written there and the statistics no longer show it.
- **Statistics are by seller instead**: "Por vendedor", a seller filter and a "Vendedor" column. Movements from before the sellers show as "Sin vendedor (antes)".
- **Password fields are plain text drawn as dots** (`-webkit-text-security: disc`), and every field has `autocomplete="off"`: the program opens in the club's own Chrome profile, and a real password field makes Chrome offer to save the password and suggest earlier ones. Chrome cannot be told so from the page any other way.

## Photos with the laptop camera (gym-2026-12-18)

- **"Hacer foto con la cámara" on the product form**, done as in the members program (Sparta): the browser's camera (`getUserMedia`, allowed on `127.0.0.1`), a live picture, "Hacer foto", then "Usar foto" or "Repetir". The shot is a JPEG sent like a chosen file, so the server reduces and stores it the same way. The camera opens over the form, so what was typed stays. Chrome asks once for the camera.

## Production folder and daily JSON copy (gym-2026-12-18)

- **At the club the program runs from `C:\almacen-production`** (exe, `settings.json`, `data\tienda.db`, `backups\`). Its database starts empty and is changed only through a migration, when the owner asks for a new field; nobody edits it by hand and the demo never touches it.
- **A JSON copy of the whole database each day**, in `backups\` of the program folder, asked by the owner: made the first time the program starts that day (the computer is off at night). Generic (every table, every column), so a new field appears in it without changing the copy. Old files are kept; they are small.
- **The port of production is in `options.json`** next to the exe (8790), asked by the owner: one small file says which address each copy of the program uses. It wins over `settings.json`.

## Fitting the photo (gym-2026-12-18, v1.0.1)

- **Every new photo goes through "Ajustar la foto"** before it is kept, asked by the owner (Martin): the tiles crop photos to a square, so an off-centre product looked wrong. The frame is that square; the photo can be moved so that any point of it comes to the centre, and zoomed from "whole photo visible" to four times "frame filled". The result is a 900 × 900 JPEG with white where the photo does not reach (the server still reduces it to 600). Done in the page with a canvas; nothing changes on the server.

## Returns (gym-2026-12-18, v1.0.2)

- **Returns are made from the statistics**, as the owner (Martin) asked: a "Devolver" button on each sale that still has units to give back. An exchange is a return plus a normal sale.
- **No database change.** A return is a movement of kind `sale` with the opposite quantity pointing to the sale (`reverses`), like an undo, but the sale is not marked undone (`reversed_by` stays empty): the sale keeps its day and the return counts on the day it is made, at the price of the sale. **Since v1.0.5 a returned sale is no sale** (asked by Martin: a seller's sheet showed sales that had been given back): each sale counts only with the units that stayed sold (`units - returned`), on the sale's own day and for its seller, whenever the return was made; `sales_of_day` ("Hoy") counts undos and returns against their sale's day. A return is never a sale of whoever made it; the totals carry it apart (`returns_units`/`returns_cents`, card "Devoluciones", by the day it was made) for information. (v1.0.4 had kept the sale whole and only shown the return apart.) Undo rows are the ones a sale's `reversed_by` names; every other row with `reverses` is a return. Production's database did not need a migration.
- **Partial returns** are allowed, never more than sold. A return is signed with a seller's or the administrator's password and keeps who did it.
- **A return cannot be undone** (sell again instead), and a sale of today that has a return cannot be undone (return the rest instead), so the two never mix.

## Products only by the administrator (gym-2026-12-18, v1.0.3)

- **Adding, editing, removing a product and changing its photo need the administrator password**, asked by the owner (Martin): sellers sell, the administrator keeps the catalogue (prices and stock included). The password is asked before the form opens and sent with every change in the header `X-Admin-Password` (percent-encoded: a header carries ASCII only, and the photo upload has no JSON body); the server checks it on `POST /api/products`, `PUT`/`DELETE /api/products/{id}` and the photo routes.

## Value of the stock (gym-2026-12-18, v1.0.7)

- **"Inventario" in the top bar**, asked by Martin: the value of what is in stock, always in sight. It is computed in the page from the catalogue (units × sale price; a stock below zero counts as nothing), which is reloaded after every sale, return, own use and product edit, so it moves with each of them.
- **At the sale price**: the database has no purchase price. A value at cost would need a new field (`cost_cents`, a migration) and the cost typed for each product; not done unless Martin asks.
- **Only the administrator sees the value** (v1.0.8, asked by Martin): it shows "••••" until the administrator password is typed, then for 30 seconds (or until clicked again), so it is not left in sight of the staff. This hides the figure on screen only: prices and stock of each product are visible to everybody anyway.
