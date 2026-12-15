# Builds the program update for the club computer and puts it in the shared
# folder (the club computer updates itself from there within a minute);
# also out\Almacen-update.zip, copied to a USB stick if one is plugged in.
#
#   powershell -ExecutionPolicy Bypass -File tools\gym\build-update.ps1 [-Share "\\PC\red 1"] [-Offline]
#
# The shared folder is the one the members program already uses for its
# updates (each program only looks for its own exe there), or the one made
# by tools\gym\red\CONFIGURAR.cmd. It is remembered in run\red.txt (not in
# git). ACTUALIZAR.cmd goes along for the first time only, while the
# installed version cannot update itself from that folder yet.
param(
    [string]$Share = "",
    [switch]$Offline
)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$kit = Join-Path $repo "tools\gym"
Set-Location $repo

Write-Host "== Compilando (unos minutos) =="
if ($Offline) {
    & powershell -ExecutionPolicy Bypass -File (Join-Path $repo "tools\build-msvc.ps1") build -Release
} else {
    & cargo build --release
}
if ($LASTEXITCODE -ne 0) { throw "build failed" }

$out = Join-Path $repo "out\Almacen-update"
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item (Join-Path $repo "target\release\almacen.exe") $out
Copy-Item (Join-Path $kit "gym-install\ACTUALIZAR.cmd"), (Join-Path $kit "gym-install\actualizar.ps1") $out
$zip = Join-Path $repo "out\Almacen-update.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
& tar -a -c -f $zip -C (Join-Path $repo "out") Almacen-update
if ($LASTEXITCODE -ne 0) { throw "zip failed" }
"{0}  {1:N1} MB" -f $zip, ((Get-Item $zip).Length / 1MB)

$remember = Join-Path $repo "run\red.txt"
if (-not $Share -and (Test-Path $remember)) { $Share = (Get-Content $remember -Raw).Trim() }
if ($Share) {
    New-Item -ItemType Directory -Force (Split-Path $remember) | Out-Null
    [IO.File]::WriteAllText($remember, $Share)
    if (Test-Path $Share) {
        # The helper files first, the program last: the club computer waits
        # until the copy is complete (same size twice).
        Copy-Item "$out\ACTUALIZAR.cmd", "$out\actualizar.ps1" $Share -Force
        Copy-Item "$out\almacen.exe" (Join-Path $Share "almacen.exe") -Force
        Write-Host "Copiado a $Share : el ordenador del club se actualiza solo en un minuto." -ForegroundColor Green
    } else {
        Write-Host "No se llega a $Share (ordenador apagado o sin red)." -ForegroundColor Yellow
    }
} else {
    Write-Host "Sin carpeta compartida (-Share): lleve el zip en una memoria USB."
}
$usb = Get-Volume | Where-Object { $_.DriveType -eq "Removable" -and $_.DriveLetter } | Select-Object -First 1
if ($usb) {
    $target = "$($usb.DriveLetter):\Almacen-update.zip"
    Copy-Item $zip $target -Force
    Write-Host "Copiado a la memoria USB: $target"
}
