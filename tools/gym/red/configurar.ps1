# Almacén: prepares the club computer so that another computer (the
# developer's laptop) can leave program updates in a shared folder, and
# updates the program now. Run from the USB stick with CONFIGURAR.cmd;
# Windows asks for administrator permission.
#
# If the members program already has its shared folder ("red 1") with its
# own user, nothing here is needed: ACTUALIZAR.cmd started from that folder
# makes Almacén watch it too (each program only takes its own exe).
#
#  1. a local user "almacen" with a random password, only for the shared
#     folder, hidden from the login screen;
#  2. that user may write into the shared folder ("red 1" if it exists,
#     otherwise C:\AlmacenRed shared as "almacen");
#  3. the program in C:\Almacen is updated from the stick and from now on
#     takes updates from that folder by itself;
#  4. the password is left on the stick (clave-red.txt) for the laptop,
#     which stores it in Windows and deletes the file (conectar-red.ps1).
$ErrorActionPreference = "Stop"
$usb = $PSScriptRoot
$target = "C:\Almacen"
$user = "almacen"
function Step($text) { Write-Host ""; Write-Host "== $text ==" -ForegroundColor Cyan }

Step "1. Usuario de red '$user'"
$chars = [char[]]"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789"
$pass = -join (1..16 | ForEach-Object { $chars | Get-Random })
$secure = ConvertTo-SecureString $pass -AsPlainText -Force
if (Get-LocalUser -Name $user -ErrorAction SilentlyContinue) {
    Set-LocalUser -Name $user -Password $secure -PasswordNeverExpires $true
    Write-Host "Ya existía: contraseña nueva."
} else {
    New-LocalUser -Name $user -Password $secure -PasswordNeverExpires -AccountNeverExpires -UserMayNotChangePassword `
        -Description "Almacén: solo para la carpeta compartida" | Out-Null
    Write-Host "Creado."
}
# The built-in "Users" group, by its SID (the name depends on the language).
Add-LocalGroupMember -SID "S-1-5-32-545" -Member $user -ErrorAction SilentlyContinue
# Not shown on the login screen.
$hide = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon\SpecialAccounts\UserList"
New-Item -Path $hide -Force | Out-Null
New-ItemProperty -Path $hide -Name $user -Value 0 -PropertyType DWord -Force | Out-Null

Step "2. Carpeta compartida"
$share = Get-SmbShare | Where-Object { $_.Name -eq "red 1" } | Select-Object -First 1
if (-not $share) { $share = Get-SmbShare | Where-Object { $_.Name -eq "almacen" } | Select-Object -First 1 }
if (-not $share) {
    $path = "C:\AlmacenRed"
    New-Item -ItemType Directory -Force $path | Out-Null
    $share = New-SmbShare -Name "almacen" -Path $path -FullAccess "$env:COMPUTERNAME\$user"
    Write-Host "Creada la carpeta compartida 'almacen' en $path"
}
Grant-SmbShareAccess -Name $share.Name -AccountName "$env:COMPUTERNAME\$user" -AccessRight Change -Force | Out-Null
& icacls $share.Path /grant "${user}:(OI)(CI)M" | Out-Null
if ($LASTEXITCODE -ne 0) { throw "icacls failed on $($share.Path)" }
Write-Host "\\$env:COMPUTERNAME\$($share.Name)  ->  $($share.Path)"

Step "3. Programa Almacén"
if (Test-Path "$target\almacen.exe") {
    Stop-Process -Name almacen -ErrorAction SilentlyContinue
    for ($i = 0; $i -lt 20 -and (Get-Process -Name almacen -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 }
    $stamp = Get-Date -Format "yyyyMMdd-HHmmss"
    $keep = "$target\antes-de-actualizar\$stamp"
    New-Item -ItemType Directory -Force $keep | Out-Null
    Copy-Item "$target\almacen.exe" "$keep\almacen.exe"
    if (Test-Path "$target\data\almacen.db") { Copy-Item "$target\data\almacen.db" "$keep\almacen.db" }
    Write-Host "Copia de seguridad: $keep"
    if (Test-Path "$usb\almacen.exe") {
        Copy-Item "$usb\almacen.exe" "$target\almacen.exe" -Force
        Write-Host "Programa actualizado."
    }
    $settings = "$target\settings.json"
    $s = Get-Content $settings -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($s.PSObject.Properties.Name -contains "update_dir") { $s.update_dir = $share.Path } else { $s | Add-Member update_dir $share.Path }
    [IO.File]::WriteAllText($settings, ($s | ConvertTo-Json -Depth 10), (New-Object Text.UTF8Encoding $false))
    Write-Host "Las actualizaciones llegarán por: $($share.Path)"
    # Started through Explorer so it runs as the normal user, not as administrator.
    Start-Process explorer.exe "$target\almacen.exe"
} else {
    Write-Host "No hay Almacén en $target (no se actualiza nada)." -ForegroundColor Yellow
}

Step "4. Clave para el portátil"
$lines = @($env:COMPUTERNAME, $user, $pass, $share.Name)
[IO.File]::WriteAllLines("$usb\clave-red.txt", $lines)
Write-Host "Guardada en la memoria USB. Lleve la memoria al portátil y ejecute conectar-red.ps1."
Write-Host ""
Write-Host "LISTO." -ForegroundColor Green
