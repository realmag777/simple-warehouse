# Working rules for Claude Code in this repository

Read `docs/SPEC.md` first (what the program is and the stages), then `docs/DECISIONS.md` (choices already made), `docs/LESSONS.md` (pitfalls already met) and `docs/CHANGELOG.md` (where the work stands). `docs/BUILD.md` explains the build.

## What this is

Almacén (Simple Warehouse) is the stock program of a gym counter: products, suppliers, receipts, sales, stock counts, orders. One Rust executable (`almacen.exe`), an axum server on `127.0.0.1:8787`, a plain SQLite database next to the exe, an interface in plain HTML/CSS/JS in Spanish (`ui/es.json`) with English (`ui/en.json`). It is the sibling of the club's members program and must look and work like it.

## Never

- Never commit real data: product lists from the club, supplier invoices, prices from real documents, customer names, photos of the shop, `settings.json` with real values. Real data lives only under `run/` (ignored by git). Check `git status` before every commit.
- Never edit or delete a saved document of a past day; reverse it with a new document.
- Never change data in an update except through a migration (`crates/warehouse/src/db/schema.rs`, one function per version, never by editing the baseline); keep the previous exe and database.
- Never open a window on the developer's screen in tests (headless browser only, `--no-browser`); never listen on `0.0.0.0`.
- Never sign in to GitHub or any account on the club computers.
- Never push or publish without the owner of the repository asking for it.
- Never touch the members program, its folder or its database from this program; the only contact is a read-only lookup over its local HTTP API.
- No tax logic and no invoices (docs/SPEC.md, 7.2).

## How to work

- One branch per stage (`stage-N-...`), merged into `main` with `--no-ff` after `cargo test` and the headless screen check pass. `main` always builds and runs. Each stage ends with an entry in `docs/CHANGELOG.md`, a commit and a tag (docs/SPEC.md, section 14).
- Small, logical commits with English messages that say what changed and why.
- Interface texts only in `crates/warehouse/ui/es.json` (base) and `en.json`; a test keeps their keys and placeholders in step.
- Money in integer cents, quantities in integer units, stock only from the ledger (`document_lines`).
- Decisions the spec leaves open go into `docs/DECISIONS.md` with the reason.
- Demo data must add up: filters, cards, figures and statistics agree.
- Everything the owner might use stays visible; what he does not use is removed completely (screen, database, code), not hidden.
- Build: `tools\build-msvc.ps1` on the development machine (offline, vendored crates), or plain `cargo build` with internet access. Screen checks: `tools\e2e\stand.ps1 start` then `node tools\e2e\stageN.mjs` (headless Edge, screenshots in `run\shots\`).
