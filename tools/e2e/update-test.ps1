# Self-update check: a release exe runs in run\update-test (real data
# folder, not the demo); another build is dropped into actualizar\; within a
# minute the program keeps the old exe and the database, swaps itself and
# restarts. No window: --no-browser, no autostart, no PDF opening.
#
#   powershell -ExecutionPolicy Bypass -File tools\e2e\update-test.ps1
param([int]$Port = 8789)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$dir = Join-Path $repo "run\update-test"
$exe = Join-Path $dir "almacen.exe"
$release = Join-Path $repo "target\release\almacen.exe"
$other = Join-Path $repo "target\debug\almacen.exe"
foreach ($f in $release, $other) { if (-not (Test-Path $f)) { throw "Missing $f" } }
if (Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue) { throw "Port $Port in use" }

function Stop-Mine {
    Get-CimInstance Win32_Process -Filter "Name = 'almacen.exe'" | Where-Object { $_.ExecutablePath -eq $exe } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
}
Stop-Mine
if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item $release $exe
Set-Content (Join-Path $dir "settings.json") -Encoding ascii -Value "{ `"port`": $Port, `"autostart`": false, `"open_browser_on_start`": false }"
$env:ALMACEN_NO_OPEN = "1"
Start-Process -FilePath $exe -ArgumentList "--no-browser" -WorkingDirectory $dir -WindowStyle Hidden | Out-Null
for ($i = 0; $i -lt 50; $i++) {
    try { Invoke-WebRequest -UseBasicParsing "http://127.0.0.1:$Port/api/bootstrap" -TimeoutSec 2 | Out-Null; break } catch { Start-Sleep -Milliseconds 200 }
}
$before = (Get-FileHash $exe).Hash
"running release build {0}" -f $before.Substring(0, 12)

New-Item -ItemType Directory -Force (Join-Path $dir "actualizar") | Out-Null
Copy-Item $other (Join-Path $dir "actualizar\almacen.exe")
$expected = (Get-FileHash $other).Hash
$ok = $false
for ($i = 0; $i -lt 60; $i++) {
    Start-Sleep -Seconds 2
    $now = (Get-FileHash $exe -ErrorAction SilentlyContinue).Hash
    if ($now -eq $expected) {
        try { Invoke-WebRequest -UseBasicParsing "http://127.0.0.1:$Port/api/bootstrap" -TimeoutSec 2 | Out-Null; $ok = $true; break } catch { }
    }
}
$kept = Get-ChildItem (Join-Path $dir "antes-de-actualizar") -Directory -ErrorAction SilentlyContinue | Select-Object -First 1
$checks = [ordered]@{
    "new exe in place and answering" = $ok
    "old exe kept" = [bool]($kept -and (Test-Path (Join-Path $kept.FullName "almacen.exe")) -and (Get-FileHash (Join-Path $kept.FullName "almacen.exe")).Hash -eq $before)
    "database copy kept" = [bool]($kept -and (Test-Path (Join-Path $kept.FullName "almacen.db")))
    "drop folder empty" = -not (Test-Path (Join-Path $dir "actualizar\almacen.exe"))
    "log says updated" = [bool](Select-String -Path (Join-Path $dir "logs\almacen.log") -Pattern "updated: old exe and database kept" -Quiet)
    "new process started after update" = [bool](Select-String -Path (Join-Path $dir "logs\almacen.log") -Pattern "started after an update" -Quiet)
}
Stop-Mine
Start-Sleep -Milliseconds 500
$failed = 0
foreach ($k in $checks.Keys) { if ($checks[$k]) { "ok    $k" } else { "FAIL  $k"; $failed++ } }
Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
if ($failed) { exit 1 } else { "update test passed" }
