# Changelog

Newest first. Each stage of docs/SPEC.md (section 14) ends with an entry and a tag.

## After v1.0.8 (30 December 2026, the program itself unchanged)

- Branch gym-2026-12-18 merged into master2 (fast-forward).
- Screen check brought to v1.0.8: passwords, sold out, sellers, returns, photo fitting, value of the stock (56 checks).
- SPEC, HANDOFF, START-HERE and README describe v1.0.8.

## v1.0.8 (branch gym-2026-12-18)

- "Inventario" shows "••••" until the administrator password is typed (click on it); then the value shows for 30 seconds or until clicked again.

## v1.0.7 (branch gym-2026-12-18)

- "Inventario" in the top bar: the value of the stock at the sale price (units × price, stock below zero counts as nothing), recomputed after every sale, return, own use and edit.

## v1.0.6 (branch gym-2026-12-18)

- Sellers can take for own use with their own password (before: administrator only); the movement keeps who took it.

## v1.0.5 (branch gym-2026-12-18)

- A returned sale is no sale: every sale counts only with the units that stayed sold, on its own day and for the seller who made it, whenever the return was made ("Ventas", "Hoy", "Por vendedor", "Lo más movido"). A return is no sale of whoever made it; "Devoluciones" stays as information.

## v1.0.4 (branch gym-2026-12-18)

- A return is no longer taken off the sales: "Ventas" (and "Hoy" in the top bar, and "Vendió" per seller) count sales only; returns get their own card, "Devoluciones" (money given back and units), shown when there are any.

## v1.0.3 (branch gym-2026-12-18)

- Only the administrator adds, changes, removes products and their photos: the green + and "Editar" ask for the administrator password first; the server refuses these calls without it (`X-Admin-Password`, percent-encoded). Selling, own use and returns are unchanged.

## v1.0.2 (branch gym-2026-12-18)

- Returns (devoluciones) from the statistics: "Devolver" on a sale of any day, all or some of its units, signed with a seller's or the administrator's password. The units go back into stock; the return is listed on its own day ("Devolución", negative units and amount) and the money leaves that day's sales; the sale shows how many were returned. A sale of today with a return can no longer be undone. No database change.

## v1.0.1 (branch gym-2026-12-18)

- Fit the photo before it is saved ("Ajustar la foto"): the square of the tiles, drag to move, slider or mouse wheel to zoom; white where the photo does not reach. Opens for a chosen file and for the camera; "Ajustar foto" fits again the photo a product already has.

## v1.0.0 (branch gym-2026-12-18) — the first version for the club

- Version 1.0.0; from now on each build for the club raises the last number (1.0.1, 1.0.2…).
- Unused dependency `calamine` removed.
- A product just added shows first in the catalogue, newest on top, until the window is reloaded.
- Window title: "Sparta Club v1.0.0 [desarrollado por botoscope.com]".
- A sold-out product cannot be sold (nor more units than are left).
- Sellers: a sale is signed with a seller's password, own use with the administrator's (`2007v` until changed). "Ajustes" (administrator password): add, rename, new password, remove sellers; change the administrator password. Statistics show who sold.
- Database version 3: `sellers`, `movements.seller`. Demo seller Marta, password 1234.
- Fixed: an error message no longer ends in "null".
- "¿Para quién?" removed from the product card; statistics by seller (filter, "Por vendedor", "Vendedor" column) instead of by customer.
- The browser no longer offers to save passwords or suggests earlier entries.
- Product photo from the laptop camera ("Hacer foto con la cámara"), as in the members program.
- `options.json` next to the exe sets the port (production: 8790).
- Daily JSON copy of the whole database in `backups\tienda-YYYY-MM-DD.json`, made at the first start of the day.

## shop-v0.4 (branch master2)

- `docs/START-HERE.md`: working on Almacén at the club with Claude Code (get, build, try, install, change, send back).
- The notice for a browser too old to run the page (from the complete version) is back.

## shop-v0.3 (branch master2)

- "¿Para quién?" on a product: the customer of a sale or who took it for own use; names used before come back as buttons (a later "álex" is the same person as "Álex").
- Statistics: what was sold or taken, when and for whom; period (today, yesterday, 7 days, this month, all), kind and person filters; totals, per person, products moved most, every line.
- Database version 2: `movements.person`. Demo: four days of sales and own use with names.

## shop-v0.2 (branch master2)

- The demo shop has product photos: 28 pictures made with ChatGPT for the demo (no brands, no text), embedded in the exe and saved by `--seed-demo`; two more demo products (protein balls, skipping rope).

## shop-v0.1 (branch master2): the simple catalogue

- One screen: products as tiles with picture, name, price and units left; a search on top; a green + adds a product (photo, name, price, supplier, units).
- A product opens with a quantity and two big buttons, Vender and Consumo propio (out of stock without a sale); the confirmation offers Deshacer.
- Today's sales in the top bar.
- New database `data\tienda.db`: suppliers, products, movements (sale, own use, count); stock is the sum of movements.
- Demo shop (`--seed-demo`): 26 products, four suppliers, a morning of sales.
- Kept from the complete version: single exe, local-only server, photos, daily backup, self-update, installer kit. Removed here (still on `main`): receipts, documents, lots, orders, counts, statistics, exports, import, labels, member lookup, MCP, Personal, settings.
- Screen check `tools/e2e/shop.mjs`.

## v0.8-simple (stage 8, after the first look at the gym)

- Simple mode, on by default (Ajustes, General): a start screen with three big buttons (Vender, Recibir mercancía, Personal), two figures on the top bar, fewer filters, no lot code, line discount, total discount or customer on the everyday screens; switching it off shows everything.
- Personal (F4): a list of people of the gym; a person taps their name, scans what they take and presses Apuntar; stock goes down, sales are not touched; a folder per person with what they took each month at sale price and at cost; rename, take off the list, put back.
- Database version 6: table `people`, `documents.person_id`; adjustments keep the sale price of the moment.
- The document list and card name the person ("Consumo de Javi").
- "1 unidad", "1 ud.", "1 unit" instead of the plural for a count of one.
- Screen check `tools/e2e/stage8.mjs`; stages 0-7 open the program in the complete mode.

## v0.7-extras (stage 7)

- Price labels: A4 sheets of 3 × 8 (70 × 37 mm) with name, flavour/size, PVP and an EAN-13 / EAN-8 / Code 128 barcode drawn in the PDF (decoded back with a barcode reader in the check); from the product card, the product list and a receipt; start position on a used sheet.
- Member lookup on a sale: "Socio…" searches the members program on this computer by number or name (read-only, number and name only) and fills the customer; the sale keeps the member number.
- MCP: `almacen.exe --mcp` for Claude Desktop with read tools (products, low stock, expiring lots, sales, best sellers, suppliers) and draft orders that the owner confirms on screen; every other write from MCP is refused.

## v0.6-install (stage 6)

- Backups: zip with the database, `almacen.json` (every table), photos and PDFs; daily at the hour of Ajustes or as soon after it as the computer is on, into `copias\` and up to five extra folders; 30 daily and 12 monthly kept; optional AES password; "Hacer copia ahora"; restore from the list of copies or another zip, with a safety copy of the current database first; the indicator in the top bar.
- Self-update: a new `almacen.exe` dropped into `actualizar\` or the shared folder of Ajustes, Actualizaciones replaces the running program within a minute, keeping the old exe and the database in `antes-de-actualizar\<date>`; checked end to end with a release build (`tools\e2e\update-test.ps1`).
- Install kit for the club computer (`tools\gym`): `INSTALAR.cmd` (desktop shortcut with the icon, start with Windows, browser check), `ACTUALIZAR.cmd`, `build-update.ps1` (release into the shared folder and a USB stick), `red\CONFIGURAR.cmd` and `conectar-red.ps1` for the shared folder; `tools\make-out.ps1` makes `out\Almacen\` and the zip.
- `--seed-demo N`: a deterministic year of fictional history (suppliers, 120 products, weekly sales rhythm, quieter August, restocking with lots, returns, breakages, a count, open orders, zeros, lows, lots expiring soon), all through the document functions so everything adds up.
- `--check-db`: integrity, products and documents, stock and value, products below zero, average costs against a replay, lots against stock.
- Docs: `HANDOFF.md`, `OPERATIONS.md`, `BUILD.md` (release, delivery, command line), `LESSONS.md`.

## v0.5-reports (stage 5)

- "Estadísticas" in the top bar (same place as in the members program): sales and margin per month for 12 months, stock value at each month's end, best sellers by units and by margin, sales per category and per payment method, purchases per supplier, all for a chosen period; every report as CSV and PDF.
- Caja del día: sales, returns and net per payment method, cash expected in the till, printable daily close.
- Ajustes, Exportar: products with stock and value, suppliers, documents of a period with lines, sales per product per month, history of changes (CSV for a Spanish Excel).
- Ajustes, Importar: a product list from CSV or Excel, previewed (new / updated / skipped with reasons) before it is applied; stock set by a count document; also `--import-products <file> [--apply]`.

## v0.4-lots-orders (stage 4)

- Database version 5: lots (`stock_lots`), their movements (`lot_moves`) and what is left (`v_lots`).
- Receipts take a lot code and an expiry date per line; sales and other outs take the oldest expiry first; an adjustment "caducado" picks its lot; returns and cancellations give units back to their lots.
- Chip "Caducan pronto" (units expiring within the days of Ajustes, Stock) and a lots panel on the product card (expiring soon in orange, expired in red).
- Stock count ("Recuento"): everything, one location or one category; type the units found, see the differences, confirm to make one count document with the differences against the stock of that moment; a blind count sheet as PDF.
- Orders: "Pedir" in the top bar proposes, per supplier, what is at or under its minimum up to its target; one button makes the order (PDF "Pedido" to send); "Recibir" turns an open order into a pre-filled receipt and closes it; empty orders from "Nuevo documento".

## v0.3-sales (stage 3)

- The counter ("Vender", F2): a large scan field with the focus, lines with − / + quantity, price (PVP prefilled, a change is highlighted and logged), line discount and amount; discount on the total; customer; payment buttons (efectivo, tarjeta, Bizum, otro as enabled in Ajustes); change for cash; "Cobrar" by click or F9 only; the last sale stays on screen with "Nota de venta" and "Ver".
- Selling beyond the computed stock is allowed with a warning on the line and after charging (or refused when Ajustes, Stock says so).
- Returns from the sale's card: everything (the sale is cancelled by a reversing return) or some units (a partial return, migration 4); links between a sale and its returns.
- The look checked side by side with the members program: "Activos" is the first chip, the main button starts with "+", the count under the list names what it counts, the search hint shows the "/" key.
- Sales note (nota de venta) PDF; top bar figures: sales today, sales this month, margin this month, stock value, low stock (opens its chip with the same count).

## v0.2-stock-in (stage 2)

- Database version 3: documents and document lines (the stock ledger), view `v_stock`.
- Receipts (albaranes de entrada): supplier, date, their document number, notes; lines by scanning (the same code again raises the quantity), by name search or with a product created on the spot; draft kept until saved; last purchase price and moving average cost updated; same-day edit; correction by a correcting receipt.
- Stock adjustments with direction and reason (merma/rotura, caducado, consumo propio, regalo/promoción, otro) at average cost; returns to the supplier at their unit cost.
- Document list: kind chips, period selector, search by number or party; document card with lines, totals, links between a document and its reversal, history, PDF and Imprimir; cancel with a reason.
- Product card: movements with the stock after each; supplier card: receipts and money spent per month and year.
- PDFs: albarán de entrada, adjustment, return to supplier, and the valued stock list by category; kept in `documentos\<kind>\<year>\`.
- "Recibir" in the top bar (F3).

## v0.1-catalog (stage 1)

- Database version 2: categories, suppliers, products (money in cents, unique internal code, unique barcode when present).
- Products: list with photo, stock dot, PVP; search by name, barcode, internal code or supplier; sort by name, stock, PVP, category, location; chips Todos, Activos (default), Stock bajo, Sin stock, Caducan pronto, Sin movimiento, Inactivos; category filter; a scanned barcode opens its product or offers a new one.
- Product card: name, brand, flavour/size, category, barcode (check digit verified), internal code (generated when empty), location, supplier, purchase price, PVP, average cost, margin (€ and %), minimum and "order up to" stock, active, notes, photo (resized to 600 px), stock and value, movements panel, "Duplicar", history of changes, "Eliminar" only without movements.
- Supplier card: details, terms, notes, active; its products; purchases panel (filled from stage 2).
- Ajustes: Empresa, Ventas (payment methods, note prefix, first number), Stock (default minimum, expiring days, idle days, selling without stock), Categorías (add, rename, order, delete).
- Every change goes to the audit log, field by field; "Guardar" + Ctrl+S with a leave guard.
- The printer button saves the list on screen as an A4 PDF.

## v0.0-shell (stage 0)

- New repository: README, MIT licence, `.gitignore`, `CLAUDE.md`, the specification in `docs/SPEC.md`.
- The shell taken from the members program and adapted: startup order, single instance per folder, `--no-browser`, `--demo`, `--after-update`, `--check-db`; error dialog (silent in debug builds), Chrome/new Edge as an app window, autostart entry `SimpleWarehouse`; folders next to the exe; rotating log `logs\almacen.log` (10 × 5 MB) whose first line of every start names the version; Spanish/English dictionaries with an override file next to the exe; club logo file; plain SQLite with baseline + migrations; the embedded interface bound to 127.0.0.1 with Host/Origin checks.
- The interface: the same `app.css`, top bar with club logo, name and demo badge, the left column with Productos / Proveedores / Documentos, search with "search by", sort, chips, a windowed list and the main button; Ajustes with the General tab (club name, logo, language, port, start with Windows).
- Own icon: a blue crate (`tools\make-icon.ps1` from `ui\icon.svg`).
- Build with the MSVC toolchain offline (`tools\build-msvc.ps1`); headless screen check `tools\e2e\stage0.mjs`.
