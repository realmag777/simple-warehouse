# Assembles the delivery folder out\Almacen and out\Almacen-<version>.zip
# from the release build. Run after `tools\build-msvc.ps1 build -Release`
# (or `cargo build --release`).
#
#   powershell -ExecutionPolicy Bypass -File tools\make-out.ps1
#
# The folder holds what goes to the club computer: almacen.exe, a
# settings.json template, the installer and a short note. No data.
param(
    [string]$SevenZip = "C:\Program Files\7-Zip\7z.exe"
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$release = Join-Path $repo "target\release"
$out = Join-Path $repo "out"
$folder = Join-Path $out "Almacen"

if (-not (Test-Path (Join-Path $release "almacen.exe"))) { throw "Missing almacen.exe: build the release first." }
$manifest = Get-Content (Join-Path $repo "Cargo.toml") -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw "Version not found in Cargo.toml" }
$version = $Matches[1]

if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item (Join-Path $release "almacen.exe") $folder -Force
Copy-Item (Join-Path $repo "settings.example.json") (Join-Path $folder "settings.json") -Force
$kit = Join-Path $repo "tools\gym\gym-install"
Copy-Item (Join-Path $kit "INSTALAR.cmd"), (Join-Path $kit "instalar.ps1"), (Join-Path $kit "LEEME.txt") $folder -Force

$zip = Join-Path $out "Almacen-$version.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
if (Test-Path $SevenZip) {
    & $SevenZip a -tzip -bso0 -bsp0 $zip $folder | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "7-Zip failed with code $LASTEXITCODE" }
} else {
    Compress-Archive -Path $folder -DestinationPath $zip
}

Get-ChildItem $folder -File -Recurse | ForEach-Object {
    "{0,-22} {1,12:N0} bytes  sha256 {2}" -f $_.Name, $_.Length, (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower()
}
"{0,-22} {1,12:N0} bytes" -f (Split-Path $zip -Leaf), (Get-Item $zip).Length
