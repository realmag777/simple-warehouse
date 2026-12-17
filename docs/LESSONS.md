# Lessons

What went wrong or almost did, and the rule that came out of it. The first part comes from the members program that runs on the same club computer; the second part is from building this one.

## Taken over from the members program

### The club computer

- **Windows 10 Home 1803, never updated since 2019.** Its old Edge cannot show the interface: the program opens Chrome or the new Edge as an app window, and the page itself says "install Chrome" in an old browser.
- **It is switched off at night.** Anything "on a date" (backups, daily snapshots) runs when the program starts and on the hour while it runs, never only at midnight.
- **No logins on the club's computers** (GitHub, accounts). Work travels on USB sticks or through the shared folder.
- **Updates must never touch the data.** The exe replaces itself; the database changes only through migrations; the previous exe and database are kept for every update.
- **Network share access**: anonymous access to a Windows 10 Home share fails ("Error de sistema 5"). A dedicated local user with a random password, stored on the other computer with `cmdkey`, solved it.
- **The database is plain SQLite**, never encrypted: a club must always be able to open its own data, and the program must start on any replacement computer.

### The interface

- **"Guardar" was forgotten** after an action. Here a sale is saved by "Cobrar" itself; there is no separate save.
- **Searching hid things**: an item filtered out by the chip in use did not appear. Search looks through everything; a selector chooses what it searches in.
- **A green message must come at once** after an action, and the screen must show the new state immediately.
- **Watch empty values in comparisons**: two empty strings are equal (an empty barcode must never match another empty barcode).
- Old demo servers kept serving old code during checks: stop them before testing (`tools\e2e\stand.ps1 stop`).

### Numbering

- File names must be valid on Windows (no `<>:"/\|?*`, no trailing dot or space): `safe_name`.
- Numbers run per year without gaps; a "first number" continues another program's numbering only for the very first document; every new year starts at 1.
- A document made outside the program would take a number the program gives again: make them in the program.

### Privacy

- Real data (product lists, invoices, prices from real documents, names, photos) only under `run\`. Check `git status` before every commit.

## Met while building this program

- **Number literals in generated text**: one editing tool turned `2.03` into `2.030` inside an SVG path. Harmless there, but copy exact strings (SVG paths, expected values in tests) from the source file with a script, not by retyping.
- **PowerShell 5 rewrites UTF-8 files as mojibake**: `Get-Content` reads a file without BOM as ANSI and `Set-Content -Encoding utf8` writes it back with a BOM, so "Categorías" became "CategorÃ­as" and the screen check failed. Edit files with the editor tools or Node, never with PowerShell text cmdlets.
- **`h()` must flatten nested arrays fully** (`flat(Infinity)`): a settings tab built with `map(kvRow)` put "[object HTMLSpanElement]" on screen.
- **Remove the demo data only after the stand is stopped** (`stand.ps1 start -Fresh`); deleting it while the program runs leaves the old database in place and the checks count yesterday's products.
- **A slow card can overwrite the next screen**: the document card loaded after the operator had already opened the editor and replaced it. Every screen that waits for the server checks that it is still the one asked for (`S.pane !== pane`) before drawing.
- **SQL with quotes must not pass through a shell-quoted script**: `node -e '...'` in Bash dropped the single quotes of `IN ('sale', 'return_sale')` and four tests failed with "no such column: sale". Write such edits with the editor tool or a script file.
- **`h()` treats 0 as a value**: `disabled: list.length && ...` gave `disabled="0"` and greyed out "Cobrar". Pass booleans to boolean attributes.
- **Money text from `Intl.NumberFormat` uses a no-break space before "€"**: compare with it (or normalise it) in screen checks.
- **Close the headless browser through the protocol and wait for it to exit** before removing its profile; killing it left locked files once.
- **Class names already used by the members program's CSS**: `.count` is the muted counter under the list; a pane called `count` turned grey. New screens get names of their own (`count-pane`).
- **A copy of the members program cannot be run on the development machine without touching its registry**: its start writes or removes its own autostart entry, and an old entry of an earlier session was there. The look was compared by serving its interface files (read-only) with a stand-in API instead.
- **Install scripts with Spanish text need a UTF-8 BOM** (PowerShell 5.1 reads a .ps1 without BOM as ANSI) and CRLF line ends; every .ps1 is parsed with the PowerShell parser before a commit.
- **The interface scripts share one global scope**: a second `function monthLabel` in `staff.js` was silently replaced by the one in `stats.js` (loaded later) and the folder showed "dic". New helpers get a prefix of their screen (`staffMonthLabel`).
- **Screen checks fix the interface mode they test**: `page.open(url, { simple })` sets it before loading; the default (simple) would hide what stages 0-7 check.
- **Ask what the main screen should look like before building the features behind it.** Eight stages of a complete stock program were built from the spec; the owner's family wanted a shop-like screen of pictures with two buttons. A clickable mock of the one everyday screen, shown first, would have found that in a day.
- **A grid of tiles inside a fixed-height scrolling box needs `grid-auto-rows: max-content`**: tiles with `overflow: hidden` have no minimum height, so the rows were squeezed to fit the box instead of scrolling. A flex item with `aspect-ratio` also needs `flex: none` or it shrinks.
