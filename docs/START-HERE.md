# Start here: Almacén at the club, with Claude Code

This page is for working on Almacén on the club's own computer (or a laptop at the club) together with Claude Code: get the code, build the program, try it, install it, change it with the owner, and send the changes back to the developer.

## 1. Which version

- **Branch `master2` is the version for the club**: the simple catalogue. Products as tiles with their photo, a search, a green + to add a product, and per product **Vender** or **Consumo propio** (taken by the family or staff, out of stock without a sale), each signed with a seller's password, and **Estadísticas** (what was sold or taken, when and by whom, with returns). Version `1.0.8` (tag `v1.0.8`) is the one in use at the club; what was done there is in `docs/HANDBACK.md`.
- Branch `main` is the earlier complete stock program (receipts, documents, lots, orders, counts…). Do not build or install it at the club; pieces of it come back into `master2` only when the owner asks.

What the program does in detail: `docs/SPEC.md`. Code map and state: `docs/HANDOFF.md`. Why things are the way they are: `docs/DECISIONS.md`. Pitfalls already met: `docs/LESSONS.md`. Rules for working in the repository: `CLAUDE.md`.

## 2. Get the code (no sign-in needed)

The repository is public, so cloning needs no GitHub account. Do not sign in to GitHub on the club's computer.

```powershell
git clone https://github.com/realmag777/simple-warehouse.git
cd simple-warehouse
git switch master2
```

## 3. Build on this computer

Needs (once): Rust (`rustup`, toolchain `stable-x86_64-pc-windows-msvc`) and Visual Studio Build Tools with "Desktop development with C++". Internet is needed for the first build (cargo downloads the crates). Ignore `tools\build-msvc.ps1`, `vendor\` and `.cargo-home\`: they are for the developer's offline machine.

```powershell
cargo build --release
cargo test
```

The result is `target\release\almacen.exe`, one file with the interface inside.

## 4. Try it with the demo shop

```powershell
target\release\almacen.exe --seed-demo
target\release\almacen.exe --demo
```

The first line makes `target\release\data-demo\` with 28 fictional products with photos and a few days of sales; the second opens the program on it with a "DEMO" badge. The program opens in its own window (Chrome or the new Edge in app mode, no address bar), like the members program. Close the window and stop the process from the Task Manager, or just leave it: a second start only brings the window back.

## 5. Install it for real

```powershell
powershell -ExecutionPolicy Bypass -File tools\make-out.ps1
```

This makes `out\Almacen\` and `out\Almacen-<version>.zip` (exe, `settings.json`, `INSTALAR.cmd`, `instalar.ps1`, `LEEME.txt`). Copy the folder to `C:\Almacen` (or unzip the zip into `C:\`) and double-click `C:\Almacen\INSTALAR.cmd`: start with Windows, an "Almacén" shortcut on the desktop, and the program opens.

- Data: `C:\Almacen\data\tienda.db` (plain SQLite), photos in `C:\Almacen\fotos\`. A daily backup zip goes to `C:\Almacen\copias\`.
- The club name, port and backup folders are in `C:\Almacen\settings.json` (there is no settings screen).
- Products are added on screen with the green +; photos can come from a phone or the supplier's site.
- Later updates: drop a new `almacen.exe` into `C:\Almacen\actualizar\`; within a minute the program keeps the old one and the database in `antes-de-actualizar\` and restarts. Details: `docs/OPERATIONS.md`.

- At the club the program in use is in `C:\almacen-production` (port 8790), not `C:\Almacen`: see `docs/HANDBACK.md`, "At the club".

## 6. Changing things with the owner

1. Work on a branch of your own: `git switch -c gym-YYYY-MM-DD` (from `master2`).
2. Read `CLAUDE.md` first. The short version: money in integer cents; stock only from `movements`; never change or delete a movement (undo with a new one); schema changes only as a new migration in `crates/warehouse/src/db/schema.rs`; interface texts only in `crates/warehouse/ui/es.json` and `en.json` (same keys in both); keep it as simple as it is.
3. Where things are: the one screen is `crates/warehouse/ui/` (`index.html`, `app.js`, `app.css`); the data and rules are `crates/warehouse/src/db/shop.rs`; the HTTP API is `crates/warehouse/src/web/shop_api.rs`; the demo shop is `crates/warehouse/src/seed.rs`.
4. Check before each commit: `cargo test`. If Node 22+ is on the computer, also the screen check (headless Edge, no window):
   ```powershell
   powershell -ExecutionPolicy Bypass -File tools\e2e\stand.ps1 start -Seed 1
   node tools\e2e\shop.mjs
   powershell -ExecutionPolicy Bypass -File tools\e2e\stand.ps1 stop
   ```
   The stand needs a debug build (`cargo build`) and port 8787 free.
5. Commit in small steps with English messages that say what changed and why. Add what the owner decided to `docs/DECISIONS.md` and a line to `docs/CHANGELOG.md`.
6. Never commit the club's real data (its `tienda.db`, photos of the shop, `settings.json`).

## 7. Sending the changes back

Without signing in to GitHub on the club's computer:

```powershell
git bundle create ..\almacen-gym.bundle origin/master2..HEAD
```

and write `docs/HANDBACK.md` on the branch (commit it before the bundle): what was changed and why, what the owner asked for and decided, what was tested, what is left. Bring `almacen-gym.bundle` to the developer (USB stick, mail); he merges it into `master2` and pushes. (A patch series, `git format-patch origin/master2 -o ..\patches`, works too.)

If the developer is at the club with his own laptop signed in to GitHub, the branch can simply be pushed from there: `git push -u origin gym-YYYY-MM-DD`.

## 8. Open questions for the owner

- Should a sale also say how it was paid (cash, card, Bizum)?
- Is a barcode scanner used at the counter? (Today the search field takes the code as text.)
- Should the staff or family members have a monthly total to settle, or is the record enough?
- What button did the owner want in the members program (Sparta)? That is a change in the other program, not here.

## 9. Known limits of this version

- No screen to restore a backup (copy `tienda.db` out of a zip with the program closed; `docs/OPERATIONS.md`).
- No documents or invoices; the movements table holds everything needed to add them later.
- Every build sent to the club raises the last version number (`Cargo.toml`, `docs/BUILD.md`).
