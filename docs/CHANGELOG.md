# Changelog

Newest first. Each stage of docs/SPEC.md (section 14) ends with an entry and a tag.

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
