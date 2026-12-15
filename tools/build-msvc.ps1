# Builds the workspace with the MSVC toolchain on a development machine where
# cargo has no internet access: the toolchain was placed by hand and the
# crates come from `vendor\` (made with `cargo vendor` in Docker).
#
#   powershell -ExecutionPolicy Bypass -File tools\build-msvc.ps1            # debug build
#   powershell -ExecutionPolicy Bypass -File tools\build-msvc.ps1 test       # unit tests
#   powershell -ExecutionPolicy Bypass -File tools\build-msvc.ps1 build -Release
#
# Expected:
#   $Toolchain\bin\cargo.exe       rustc, cargo and rust-std for x86_64-pc-windows-msvc
#   <repo>\vendor\                 crates from `cargo vendor` (refresh after changing Cargo.lock)
#   <repo>\.cargo-home\config.toml points cargo at vendor\ (offline)
# On a machine with normal internet access none of this is needed:
# install Rust with rustup and run `cargo build`.
param(
    [string]$Command = "build",
    [switch]$Release,
    [string]$Toolchain = "D:\rust-msvc\toolchain",
    [string[]]$Extra = @()
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot

foreach ($needed in @("$Toolchain\bin\cargo.exe", "$repo\vendor", "$repo\.cargo-home\config.toml")) {
    if (-not (Test-Path $needed)) { throw "Missing: $needed" }
}

$env:CARGO_HOME = "$repo\.cargo-home"
$env:PATH = "$Toolchain\bin;" + $env:PATH

Set-Location $repo
$arguments = @($Command, "--locked")
if ($Release) { $arguments += "--release" }
$arguments += $Extra
& cargo @arguments
exit $LASTEXITCODE
