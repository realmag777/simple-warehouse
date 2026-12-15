# Almacén: replaces the program in C:\Almacen with the almacen.exe next to
# this script. The data are not touched (a copy of the database is kept
# first). Needed only once: afterwards the program updates itself from the
# folder this was started from. Started by ACTUALIZAR.cmd.
$ErrorActionPreference = "Stop"
$src = $PSScriptRoot
$target = "C:\Almacen"
Write-Host ""
Write-Host "=== Almacén - actualización ===" -ForegroundColor Cyan
if (-not (Test-Path "$target\almacen.exe")) { throw "No está instalado en $target." }
if (-not (Test-Path "$src\almacen.exe")) { throw "Falta el nuevo almacen.exe junto a este archivo." }
if ($src.TrimEnd('\') -ieq $target) { throw "Descomprima la actualización en otra carpeta (por ejemplo el Escritorio), no en $target." }

Write-Host "Cerrando Almacén..."
Stop-Process -Name almacen -ErrorAction SilentlyContinue
for ($i = 0; $i -lt 20 -and (Get-Process -Name almacen -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 }
if (Get-Process -Name almacen -ErrorAction SilentlyContinue) { throw "Almacén no se cierra: ciérrelo y repita." }

$stamp = Get-Date -Format "yyyyMMdd-HHmmss"
$keep = "$target\antes-de-actualizar\$stamp"
New-Item -ItemType Directory -Force $keep | Out-Null
Copy-Item "$target\almacen.exe" "$keep\almacen.exe"
if (Test-Path "$target\data\almacen.db") { Copy-Item "$target\data\almacen.db" "$keep\almacen.db" }
Write-Host "Copia de seguridad: $keep"

Get-ChildItem $src -File | Unblock-File
Copy-Item "$src\almacen.exe" "$target\almacen.exe" -Force

# From now on the program also takes its updates from the folder this was
# started from (a shared folder), by its local path on this computer: a
# network path to itself may ask for a password.
$watch = $src
if ($src.StartsWith("\\")) {
    $share = ($src.TrimEnd('\') -split '\\')[3]
    $ErrorActionPreference = "Continue"
    $line = (& net share $share 2>$null) | Where-Object { $_ -match '^(Ruta|Path)\s+' } | Select-Object -First 1
    $ErrorActionPreference = "Stop"
    if ($line) { $watch = ($line -replace '^(Ruta|Path)\s+', '').Trim() }
}
$path = "$target\settings.json"
$s = Get-Content $path -Raw -Encoding UTF8 | ConvertFrom-Json
if ($s.PSObject.Properties.Name -contains "update_dir") { $s.update_dir = $watch } else { $s | Add-Member update_dir $watch }
[IO.File]::WriteAllText($path, ($s | ConvertTo-Json -Depth 10), (New-Object Text.UTF8Encoding $false))
Write-Host "Las próximas actualizaciones se toman de: $watch"
Start-Process -FilePath "$target\almacen.exe" -WorkingDirectory $target
Write-Host ""
Write-Host "Actualizado y arrancado." -ForegroundColor Green
Write-Host "Si algo va mal: la versión anterior y la base están en $keep"
