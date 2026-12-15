# Almacén: instala en ESTE ordenador la carpeta descomprimida (C:\Almacen).
# Se lanza con INSTALAR.cmd (doble clic). No toca ningún otro programa.
$ErrorActionPreference = "Stop"
$dir = $PSScriptRoot
Write-Host ""
Write-Host "=== Almacén - instalación en $dir ===" -ForegroundColor Cyan

if (-not [Environment]::Is64BitOperatingSystem) { throw "Windows de 32 bits: esta versión no funciona aquí." }
if ($dir -like "$env:ProgramFiles*" -or $dir -like "${env:ProgramFiles(x86)}*") {
    throw "No la ponga en 'Archivos de programa': mueva la carpeta a C:\Almacen y vuelva a empezar."
}
if (-not (Test-Path "$dir\almacen.exe")) { throw "Falta almacen.exe: descomprima el zip completo." }
if (Get-Process -Name almacen -ErrorAction SilentlyContinue) { throw "Almacén ya está abierto en este ordenador." }

# Files from a zip may carry the 'downloaded' mark; remove it.
Get-ChildItem $dir -Recurse -File | Unblock-File

# Start together with Windows (the program writes its own autostart entry).
$utf8 = New-Object Text.UTF8Encoding $false
if (Test-Path "$dir\settings.json") {
    $s = Get-Content "$dir\settings.json" -Raw -Encoding UTF8 | ConvertFrom-Json
    $s.autostart = $true
    [IO.File]::WriteAllText("$dir\settings.json", ($s | ConvertTo-Json -Depth 10), $utf8)
}

# A shortcut "Almacén" on the desktop, with the program's own icon.
$desktop = [Environment]::GetFolderPath("Desktop")
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path $desktop "Almacén.lnk"))
$link.TargetPath = "$dir\almacen.exe"
$link.WorkingDirectory = $dir
$link.IconLocation = "$dir\almacen.exe,0"
$link.Description = "Almacén: stock, ventas y recepciones"
$link.Save()
Write-Host "Acceso directo en el Escritorio: Almacén"

# A modern browser is needed for the program window.
$browser = $null
foreach ($exe in "chrome.exe", "msedge.exe") {
    foreach ($root in "HKCU:", "HKLM:") {
        $key = "$root\Software\Microsoft\Windows\CurrentVersion\App Paths\$exe"
        $p = (Get-ItemProperty $key -ErrorAction SilentlyContinue).'(default)'
        if ($p -and (Test-Path $p.Trim('"'))) { $browser = $p; break }
    }
    if ($browser) { break }
}
if ($browser) {
    Write-Host "Navegador: $browser"
} else {
    Write-Host ""
    Write-Host "NO hay Google Chrome en este ordenador." -ForegroundColor Yellow
    Write-Host "Instálelo (google.com/chrome) y abra Almacén otra vez." -ForegroundColor Yellow
}

Start-Process -FilePath "$dir\almacen.exe" -WorkingDirectory $dir
Write-Host ""
Write-Host "Almacén arrancado. A partir de ahora se abre solo al encender Windows." -ForegroundColor Green
Write-Host "Los datos quedan en $dir\data\almacen.db y las copias en $dir\copias."
