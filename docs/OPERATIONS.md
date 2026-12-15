# Operations: the club computer

Everything in `tools/gym` is meant to be used with one double-click by somebody who is not technical. Texts on screen are Spanish.

## First installation

1. On the development computer: `tools\build-msvc.ps1 build -Release` (or `cargo build --release`), then `tools\make-out.ps1`. The result is `out\Almacen\` and `out\Almacen-<version>.zip` (exe, `settings.json`, `INSTALAR.cmd`, `instalar.ps1`, `LEEME.txt`).
2. On the club computer: unzip into `C:\` (gives `C:\Almacen`) and double-click `C:\Almacen\INSTALAR.cmd`. It removes the "downloaded" mark from the files, switches on the start with Windows, puts an "Almacén" shortcut with the program icon on the desktop, checks that Chrome or the new Edge is there and starts the program.
3. Optional: load the owner's product list in Ajustes, Importar (CSV or Excel; preview first), or before the first start with `almacen.exe --import-products lista.xlsx --apply`.

The data is `C:\Almacen\data\almacen.db`. Nothing else on the computer is touched: the members program, its folder and its database are never read or written (the only contact will be the read-only member lookup of stage 7).

## Updates

The running program looks every 20 seconds into `C:\Almacen\actualizar\` and into the shared folder of Ajustes, Actualizaciones. A new `almacen.exe` put there (same size twice, a Windows program with the name "almacen" inside) makes the program keep the old exe and a copy of the database in `antes-de-actualizar\<date>`, swap itself and restart. Nothing has to be closed. A file that is not the program is moved aside as `almacen.rechazado.exe`.

From the development computer: `tools\gym\build-update.ps1 -Share "\\<PC>\<share>"` builds the release, makes `out\Almacen-update.zip` (also copied to a USB stick if one is plugged in) and copies the exe into the shared folder; the share is remembered in `run\red.txt`.

The first time (while the installed program does not yet watch the shared folder) double-click `ACTUALIZAR.cmd` in the shared folder, or in the unzipped update on a stick: it replaces the program once, keeps the previous one and the database, and from then on the program watches that folder.

### The shared folder

If the members program already has a shared folder for its own updates, use the same one: each program only takes its own exe. Otherwise `tools\gym\red\CONFIGURAR.cmd` (from a USB stick, asks for administrator permission) creates a local user `almacen` with a random password, hidden from the login screen, shares a folder for it ("red 1" if present, else `C:\AlmacenRed` as "almacen"), updates the program and points it at the folder, and leaves the password on the stick. On the laptop, `tools\gym\red\conectar-red.ps1` stores it in Windows (`cmdkey`) and deletes it from the stick. Anonymous access to a Windows 10 Home share does not work ("Error de sistema 5"), hence the user.

## Backups

- One copy a day at the hour of Ajustes (13:00 by default) or as soon after it as the computer is on; also "Hacer copia ahora". The computer is off at night, so nothing waits for midnight.
- Always into `C:\Almacen\copias\`, plus up to five extra folders (a USB disk, a synced Google Drive or OneDrive folder) chosen in Ajustes.
- Each copy is `almacen-copia-YYYY-MM-DD.zip` (more on the same day get the time): the database (`almacen.db`, plain SQLite), `almacen.json` (every table), the photos and the PDFs. 30 daily and 12 monthly copies are kept; only files with this name pattern are ever deleted.
- Optional zip password (AES-256) in Ajustes. Without it nobody can open the copies, so write it down; the program warns before saving one.
- Restore from Ajustes: pick a copy from the list or another zip. The archive is checked completely first, the current database is kept as `data\antes-de-restaurar-<date>.db`, then the data and files are replaced.
- The top bar shows the last copy: green, orange (no copy yet), red (older than two days, or a folder not available).

## Demo

`almacen.exe --seed-demo 120` makes `data-demo\` with 120 fictional products and a year of history; `almacen.exe --demo` opens it with the badge "DEMO". The demo never registers itself to start with Windows and is not backed up automatically.

## Member lookup and Claude Desktop

- **Member on a sale**: "Socio…" next to "Cliente" on the sale screen searches the members program running on the same computer (`sparta_url` in `settings.json`, `http://127.0.0.1:8777` by default) by member number or name. Read-only; if that program is closed, the search says so.
- **Claude Desktop**: set `"mcp": { "enabled": true }` in `C:\Almacen\settings.json` and add to `claude_desktop_config.json`: `"almacen": { "command": "C:\\Almacen\\almacen.exe", "args": ["--mcp"] }`. Almacén must be running. Claude can read stock and sales and prepare a draft order, which appears in Documentos, Pedidos as "Borrador" until the owner confirms or cancels it.

## Logs

`logs\almacen.log` (10 files of 5 MB at most). The first line of every start names the version. `--check-db` writes `logs\check-db.txt` (integrity, schema version, stock check).
