# Handback: branch gym-2026-12-18 (v1.0.0 – v1.0.8)

Work done at the club on 18 December 2026 with the owner, on top of `master2` (`72243a2`, shop-v0.4). Brought back as a git bundle (see "How to merge" below).

## What changed and why

Every point was asked for by the owner; the reasons are in `docs/DECISIONS.md` (sections marked gym-2026-12-18) and the list in `docs/CHANGELOG.md` (v1.0.0).

1. **New products first.** A product just added goes to the top of the catalogue, newest first, until the window is reloaded (page only, nothing stored).
2. **Title bar.** `Sparta Club v1.0.0 [desarrollado por botoscope.com]` in the window title (`app.credit` in `es.json`/`en.json`).
3. **No sale when sold out.** The sale button is grey when the stock is 0 or lower than the units; the server refuses too (`error.out_of_stock`). Own use may still go below zero.
4. **Sellers and passwords.** A sale is signed with a seller's password typed on the product card; own use only with the administrator's (`2007v` until changed). "Ajustes" in the top bar, behind the administrator password: add, rename, new password, remove sellers; change the administrator password. Passwords are stored as SHA-256 hashes. New module `src/db/sellers.rs`, routes `/api/admin/*` in `web/shop_api.rs`.
5. **Database version 3** (migration `sellers` in `db/schema.rs`): table `sellers`, column `movements.seller`. Every movement keeps who signed it; undo copies it.
6. **"¿Para quién?" removed** from the card. `movements.person` stays for old rows; statistics are now by seller (filter, "Por vendedor", "Vendedor" column). `HistoryQuery.person` became `seller`; `History.by_person` became `by_seller`, plus `sellers` for the filter.
7. **No browser password prompts.** Password fields are text drawn as dots (`.secret`, `-webkit-text-security`), and every input gets `autocomplete="off"` in `h()`. The program opens in the club's own Chrome profile, which offered to save the passwords.
8. **Camera.** "Hacer foto con la cámara" on the product form, as in the members program: live picture, take, retake or use; the JPEG is uploaded like a chosen file. The camera opens over the form, which keeps what was typed.
9. **Daily JSON copy.** New module `src/jsondump.rs`: the first time the program starts each day, every table with every row goes to `backups\tienda-YYYY-MM-DD.json` next to the exe (`Paths::json_backups`). Never rewritten, old files kept, none for the demo.
10. **`options.json`** next to the exe (`{ "port": 8790 }`) sets the port and wins over `settings.json` (`Settings::apply_options`).
11. **Version 1.0.0** in `Cargo.toml`/`Cargo.lock`; unused dependency `calamine` removed. Tag `v1.0.0`.
12. Fixed: error toasts ended with the word "null".

13. **v1.0.1** Fit the photo to the tile square before saving ("Ajustar la foto").
14. **v1.0.2** Returns from the statistics ("Devolver"), partial allowed, no database change (a return is a `sale` movement with `reverses` set and the sale not marked undone).
15. **v1.0.3** Only the administrator adds, edits or removes products and photos (`X-Admin-Password`).
16. **v1.0.4** Returns shown apart (card "Devoluciones").
17. **v1.0.5** A returned sale is no sale: sales count only what stayed sold, on the sale's day and for its seller.
18. **v1.0.6** Sellers can take for own use with their own password.
19. **v1.0.7** "Inventario" in the top bar: value of the stock at the sale price.
20. **v1.0.8** The value shows only after the administrator password, for 30 seconds.

## At the club

- Production runs from `C:\almacen-production` on port 8790 (`options.json`), started with Windows, desktop shortcut "Almacén". Its database started empty; change it only through a migration when the owner asks for a new field.
- The development build in `target\release` uses port 8788 and no autostart (its own `settings.json`, not in git).
- The members program (Sparta) uses 8777.
- The build and the copy to production were done with a small `PRODUCCION.cmd` in the working folder (not in git): close the program, `cargo build --release`, copy `almacen.exe` to `C:\almacen-production`, create `settings.json`/`options.json` only if missing, create the desktop shortcut, start.

## Tests

- New unit tests: `db::sellers` (passwords, admin, rename, remove), `db::shop` (sold out, seller kept on undo, statistics by seller), `jsondump` (every table, one file a day, no temporary left), `settings::options_json_sets_the_port`.
- Run on Linux with Windows calls stubbed: all pass except the two Windows-path tests (`logo::relative_paths…`, `paths::demo_data…`), which need Windows. Please run `cargo test` on Windows before merging.
- The API (sellers, passwords, sold out) and the screen (card, Ajustes, statistics, camera with a fake device) were checked in headless Chrome. `tools/e2e/shop.mjs` was not updated for the password on the card: it will need the demo seller password `1234` (or `2007v` for own use).
- Built and run on the club laptop (Windows) by the owner.

## Left to do

- Update `tools/e2e/shop.mjs` for the password field, the removed "¿Para quién?" and the administrator password before the product form.
- `docs/SPEC.md` does not describe sellers, Ajustes, the camera, the JSON copy or `options.json` yet.
- The owner should change the administrator password in Ajustes at the club (the default is in this public repository).
- Optional: let `PRODUCCION.cmd` copy `tienda.db` to `antes-de-actualizar\` before replacing the exe (offered, not decided).

## How to merge

The zip `almacen-completo-*.zip` holds three things; use whichever suits.

1. **`simple-warehouse/`: the whole repository** (full history of GitHub, every branch and tag), with `master2` already fast-forwarded to `gym-2026-12-18` and tags `v1.0.0` … `v1.0.8`; `origin` points to GitHub, the working tree is clean (no `target/`). From inside it:

   ```sh
   git log --oneline origin/master2..master2   # the commits of this handback
   cargo test                                   # on Windows: all must pass
   git push origin master2 gym-2026-12-18 --tags
   ```

2. **`almacen-gym.bundle`** to bring the same into an existing clone:

   ```sh
   git fetch almacen-gym.bundle gym-2026-12-18:gym-2026-12-18 'refs/tags/*:refs/tags/*'
   git switch master2
   git merge --ff-only gym-2026-12-18
   cargo test
   git push origin master2 gym-2026-12-18 --tags
   ```

3. **`patches/`**: the same commits as patches (`git am patches/*.patch` on `master2`).

All three start at `origin/master2` = `72243a2` (shop-v0.4), still the head of `master2` on GitHub on 29 December 2026. If `master2` moved since, merge instead of fast-forwarding.
