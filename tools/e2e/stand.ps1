# Development stand: copies the debug build into run\stand\ and starts it on
# the demo database without a browser window; or stops it.
#
#   powershell -ExecutionPolicy Bypass -File tools\e2e\stand.ps1 start [-Seed 1] [-Fresh]
#   (-Seed with any number makes the demo shop first; -Fresh starts empty)
#   powershell -ExecutionPolicy Bypass -File tools\e2e\stand.ps1 stop
#
# Only the stand's own process is stopped (matched by its full path).
param(
    [string]$Action = "start",
    [int]$Seed = 0,
    [switch]$Fresh,
    [string]$Build = "debug"
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$stand = Join-Path $repo "run\stand"
$exe = Join-Path $stand "almacen.exe"

function Stop-Stand {
    Get-CimInstance Win32_Process -Filter "Name = 'almacen.exe'" |
        Where-Object { $_.ExecutablePath -eq $exe } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force; "stopped $($_.ProcessId)" }
}

if ($Action -eq "stop") { Stop-Stand; exit 0 }

Stop-Stand
Start-Sleep -Milliseconds 300
# -Fresh starts from an empty demo database.
if ($Fresh) { Remove-Item (Join-Path $stand "data-demo") -Recurse -Force -ErrorAction SilentlyContinue }
New-Item -ItemType Directory -Force $stand | Out-Null
Copy-Item (Join-Path $repo "target\$Build\almacen.exe") $exe -Force
if (-not (Test-Path (Join-Path $stand "settings.json"))) {
    Set-Content (Join-Path $stand "settings.json") -Encoding ascii -Value '{ "port": 8787, "autostart": false, "open_browser_on_start": false }'
}
if ($Seed -gt 0) {
    Remove-Item (Join-Path $stand "data-demo") -Recurse -Force -ErrorAction SilentlyContinue
    $p = Start-Process -FilePath $exe -ArgumentList @("--seed-demo") -WindowStyle Hidden -PassThru -Wait
    "seeded ($($p.ExitCode))"
}
Start-Process -FilePath $exe -ArgumentList @("--demo", "--no-browser") -WindowStyle Hidden | Out-Null
for ($i = 0; $i -lt 50; $i++) {
    try {
        $r = Invoke-WebRequest -UseBasicParsing -Uri "http://127.0.0.1:8787/api/bootstrap" -TimeoutSec 2
        if ($r.StatusCode -eq 200) { "stand up on http://127.0.0.1:8787"; exit 0 }
    } catch { Start-Sleep -Milliseconds 200 }
}
throw "the stand did not answer on 8787 (see run\stand\logs\almacen.log)"
