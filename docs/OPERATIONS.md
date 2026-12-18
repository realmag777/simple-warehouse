# Operations: the club computer

Everything in `tools/gym` is meant to be used with one double-click by somebody who is not technical. Texts on screen are Spanish.

## First installation

1. On the development computer: `tools\build-msvc.ps1 build -Release` (or `cargo build --release`), then `tools\make-out.ps1`. The result is `out\Almacen\` and `out\Almacen-<version>.zip` (exe, `settings.json`, `INSTALAR.cmd`, `instalar.ps1`, `LEEME.txt`).
2. On the club computer: unzip into `C:\` (gives `C:\Almacen`) and double-click `C:\Almacen\INSTALAR.cmd`. It removes the "downloaded" mark from the files, switches on the start with Windows, puts an "Almacén" shortcut with the program icon on the desktop, checks that Chrome or the new Edge is there and starts the program.
3. The products are added on screen with the green + (photo, name, price, supplier, units in the shop).

The data is `C:\Almacen\data\tienda.db` (the simple catalogue of branch `master2`; the complete version of branch `main` used `almacen.db`, and the two never share a file). Nothing else on the computer is touched: the members program, its folder and its database are never read or written.

## Updates

The running program looks every 20 seconds into `C:\Almacen\actualizar\` and into the shared folder named in `settings.json` (`update_dir`). A new `almacen.exe` put there (same size twice, a Windows program with the name "almacen" inside) makes the program keep the old exe and a copy of the database in `antes-de-actualizar\<date>`, swap itself and restart. Nothing has to be closed. A file that is not the program is moved aside as `almacen.rechazado.exe`.

From the development computer: `tools\gym\build-update.ps1 -Share "\\<PC>\<share>"` builds the release, makes `out\Almacen-update.zip` (also copied to a USB stick if one is plugged in) and copies the exe into the shared folder; the share is remembered in `run\red.txt`.

The first time (while the installed program does not yet watch the shared folder) double-click `ACTUALIZAR.cmd` in the shared folder, or in the unzipped update on a stick: it replaces the program once, keeps the previous one and the database, and from then on the program watches that folder.

### The shared folder

If the members program already has a shared folder for its own updates, use the same one: each program only takes its own exe. Otherwise `tools\gym\red\CONFIGURAR.cmd` (from a USB stick, asks for administrator permission) creates a local user `almacen` with a random password, hidden from the login screen, shares a folder for it ("red 1" if present, else `C:\AlmacenRed` as "almacen"), updates the program and points it at the folder, and leaves the password on the stick. On the laptop, `tools\gym\red\conectar-red.ps1` stores it in Windows (`cmdkey`) and deletes it from the stick. Anonymous access to a Windows 10 Home share does not work ("Error de sistema 5"), hence the user.

## Backups

- One copy a day at 13:00 (`backup.hour` in `settings.json`) or as soon after it as the computer is on. The computer is off at night, so nothing waits for midnight.
- Always into `C:\Almacen\copias\`, plus up to five extra folders (a USB disk, a synced Google Drive or OneDrive folder) listed in `backup.dirs` of `settings.json`.
- Each copy is `almacen-copia-YYYY-MM-DD.zip` (more on the same day get the time): the database (`tienda.db`, plain SQLite), `almacen.json` (every table) and the photos. 30 daily and 12 monthly copies are kept; only files with this name pattern are ever deleted.
- Optional zip password (AES-256, `backup.password` in `settings.json`). Without it nobody can open the copies, so write it down.
- Restore: the simple catalogue has no screen for it yet. Close the program and copy `tienda.db` (and the photos into `fotos\`) out of the zip into `C:\Almacen\data\`. The code of the checked restore of the complete version is kept for support.

## Port: options.json

- `options.json` next to the exe, `{ "port": 8790 }`, sets the port of that copy of the program and wins over `port` in `settings.json`. Without the file, `settings.json` decides (8787).
- At the club: production `C:\almacen-production` on 8790, the development build (`target\release`) on 8788, the members program (Sparta) on 8777.

## Daily JSON copy

- `backups\tienda-YYYY-MM-DD.json` next to the exe: every table of the database with every row, plain JSON readable without the program.
- Made once a day, the first time the program starts that day (left running past midnight: at the next hourly check). A file already made is never rewritten; old files are not deleted.
- Independent of the zip copies above; the demo makes none.

## Demo

`almacen.exe --seed-demo` makes `data-demo\` with a fictional shop of 28 products with photos and a morning of sales; `almacen.exe --demo` opens it with the badge "DEMO". The demo never registers itself to start with Windows and is not backed up automatically.

## Logs

`logs\almacen.log` (10 files of 5 MB at most). The first line of every start names the version.
