# Working rules for Claude Code in this repository

Working at the club? Read `docs/START-HERE.md` first (get, build, try, install, change, send back). Then `docs/HANDOFF.md` (branches, code map, state), then `docs/SPEC.md` (what the program is), `docs/DECISIONS.md` (choices already made, newest at the end), `docs/LESSONS.md` (pitfalls already met) and `docs/CHANGELOG.md` (where the work stands). `docs/BUILD.md` explains the build.

## What this is

Branch `master2`: Almacén as a simple shop catalogue for the gym counter. Products as tiles with their picture, a search, a green + to add a product, and per product "Vender" (a sale) or "Consumo propio" (taken by the family or staff, out of stock without a sale), with an optional "¿Para quién?" name; "Estadísticas" shows what was sold or taken, when and for whom. One Rust executable (`almacen.exe`), an axum server on `127.0.0.1:8787`, a plain SQLite database next to the exe (`data\tienda.db`), an interface in plain HTML/CSS/JS in Spanish (`ui/es.json`) with English (`ui/en.json`).

Branch `main` keeps the complete stock program (tag `v0.8-simple`). Bring a piece of it back only when the owner asks for it, and keep the catalogue as simple as it is now.

## Never

- Never commit real data: product lists from the club, supplier invoices, photos of the shop, `settings.json` with real values. Real data lives only under `run/` (ignored by git). Check `git status` before every commit.
- Never change or delete a movement of stock; undo it with a new movement.
- Never change data in an update except through a migration (`crates/warehouse/src/db/schema.rs`, one function per version, never by editing the baseline); keep the previous exe and database.
- Never open a window on the developer's screen in tests (headless browser only, `--no-browser`); never listen on `0.0.0.0`.
- Never sign in to GitHub or any account on the club computers.
- Never push or publish without the owner of the repository asking for it.
- Never touch the members program, its folder or its database from this program.
- No tax logic and no invoices.

## How to work

- Small, logical commits with English messages that say what changed and why. A version that goes to the club gets an entry in `docs/CHANGELOG.md` and a tag.
- Interface texts only in `crates/warehouse/ui/es.json` (base) and `en.json`; a test keeps their keys and placeholders in step.
- Money in integer cents, quantities in integer units, stock only from `movements`.
- Decisions go into `docs/DECISIONS.md` with the reason.
- The interface scripts share one global scope: give helpers names of their own.
- Build: `tools\build-msvc.ps1` on the development machine (offline, vendored crates), or plain `cargo build` with internet access. Screen check: `tools\e2e\stand.ps1 start -Seed 1` then `node tools\e2e\shop.mjs` (headless Edge, screenshots in `run\shots\`).
