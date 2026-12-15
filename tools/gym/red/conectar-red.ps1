# Laptop: stores in Windows the network password that CONFIGURAR left on
# the USB stick, deletes it from the stick and checks the shared folder.
# Afterwards tools\gym\build-update.ps1 sends updates there by itself.
$ErrorActionPreference = "Stop"
$file = Get-PSDrive -PSProvider FileSystem | ForEach-Object { Join-Path $_.Root "AlmacenRed\clave-red.txt" } |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $file) { throw "No encuentro AlmacenRed\clave-red.txt en ninguna memoria: ¿se ejecutó CONFIGURAR en el otro ordenador?" }
$host_, $user, $pass, $share = Get-Content $file
& cmdkey "/add:$host_" "/user:$host_\$user" "/pass:$pass" | Out-Null
if ($LASTEXITCODE -ne 0) { throw "cmdkey failed" }
Remove-Item $file -Force
$net = "\\$host_\$share"
# Remembered for build-update.ps1, outside git (run\red.txt).
$runDir = Join-Path (Resolve-Path "$PSScriptRoot\..\..\..").Path "run"
New-Item -ItemType Directory -Force $runDir | Out-Null
[IO.File]::WriteAllText("$runDir\red.txt", $net)
if (Test-Path $net) {
    Write-Host "Conectado: $net" -ForegroundColor Green
    Write-Host "A partir de ahora build-update.ps1 deja el programa ahí y el ordenador del club se actualiza solo."
} else {
    Write-Host "Clave guardada, pero no se llega a $net. ¿Está encendido y en la red?" -ForegroundColor Yellow
}
