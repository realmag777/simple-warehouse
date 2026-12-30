# Almacén, simple catalogue (branch `master2`)

The gym's shop as one screen of tiles. The complete stock program (receipts, documents, lots, orders, counts, statistics, Personal; spec in the same file on branch `main`, tag `v0.8-simple`) is kept and may come back piece by piece; this branch starts again from what the owner and his sons asked for after trying it:

> At the counter, a bottle of water or a bar is either sold or taken by one of us. We want a button for the second case, so it leaves the stock without being a sale. And the catalogue should show the products by their picture, not only by name.

## 1. What the program does

- **Catalogue.** All products as tiles, like a shop: picture, name, price, units left ("Quedan 12", "Agotado"). Tiles sorted by name; a product just added stays first until the window is reloaded.
- **Search.** One search field on top, by name (and supplier name), accents and case ignored. Enter with one result opens it. Escape clears it.
- **Add.** A green round "+" on top asks for the administrator password and opens the product form: photo, name, sale price, supplier, units in the shop.
- **Supplier.** Typed or picked in the product form; a new name becomes a supplier. There is no supplier screen.
- **A product.** A tile opens the product: big picture, price, units left, supplier, a quantity (− 1 +) and two big buttons:
  - **Vender · amount** (green): a sale at the price of the moment. Not possible for a sold-out product or for more units than are left.
  - **Consumo propio** (orange): taken by the family or staff; leaves the stock, is not a sale.
  - "Editar" (administrator password) opens the form; the form can take the product out of the catalogue (its history stays).
- **Who signs.** Every sale, own use and return is signed with a password typed on the card: a seller's or the administrator's. The password alone says who it is, so no two people share one. The movement keeps the name.
- **Ajustes** (administrator password): add, rename and remove sellers, give them a new password, change the administrator password.
- **Statistics.** "Estadísticas" on the top bar (and today's sales figure): sales and own use of today, yesterday, 7 days, this month or all, filtered by kind and by seller; totals, per seller, the products moved most, and every line with day, time, product, units, amount and seller. An undone action is listed struck through and left out of the totals.
- **Returns.** "Devolver" on a sale in the statistics, of any day, all or part of its units. The units go back into stock; the sale counts only with what stayed sold, on its own day and for its seller. Returns are shown apart.
- **Value of the stock.** "Inventario" on the top bar: units × sale price, hidden until the administrator password is typed, then shown for 30 seconds.
- **Undo.** The message that confirms a sale or an own use offers "Deshacer" for 10 seconds; an action of today can be undone once.
- **Today.** The top bar shows today's sales ("Hoy 62,50 €").
- **Pictures.** A photo from a file or from the laptop's camera, fitted to the square of the tile before it is saved ("Ajustar la foto"). Without a photo the tile still has a picture: a colour of its own and an emoji guessed from the name (water, drink, shake, protein, bar, creatine, gloves…).
- **No other settings on screen.** Club name, logo, start with Windows and backups keep their defaults in `settings.json`; the port can be set in `options.json`.

## 2. Records (the base for documents later)

Every change of stock is a movement in `movements`: sale, own use, or count (the units typed on the product). The stock of a product is the sum of its movements; nothing else stores it. A movement is never changed or deleted: undoing is a movement with the opposite quantity pointing to the first. Each sale and own use keeps the price of the moment. Documents, daily lists and reports can be built from this table without changing it; there is no screen for them yet.

## 3. Data and safety

- Plain SQLite file `data\tienda.db` next to the exe (own file: never the complete version's `almacen.db`). Photos in `fotos\<id>.jpg`.
- Daily backup zip to `copias\` (database, JSON of every table, photos), as in the complete version; restore is kept in the code for support.
- Daily JSON copy of the whole database in `backups\tienda-YYYY-MM-DD.json`, made at the first start of the day.
- Passwords are stored only as hashes. They say who did what at the counter; they do not protect the files on the computer.
- Self-update by dropping a new `almacen.exe` into `actualizar\`; the installer kit of `tools\gym` is unchanged.
- Listens on `127.0.0.1` only; requests from other sites are refused.

## 4. Never

- Never commit real data (product lists, photos of the shop, real `settings.json`).
- Never change or delete a movement; undo it.
- Never open a window on the developer's screen in tests; never listen on `0.0.0.0`.
- No tax logic and no invoices.
