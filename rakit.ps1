# Uji, rakit, lalu buat dist\RustCMD-Setup.exe. Butuh Rust dan Inno Setup 6.
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot

$iscc = "$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles |
    ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 tidak ditemukan. Pasang dengan: winget install JRSoftware.InnoSetup' }

cargo test
if ($LASTEXITCODE) { throw 'Tes gagal.' }
cargo build --release
if ($LASTEXITCODE) { throw 'Perakitan gagal.' }
& $iscc /Qp rustcmd.iss
if ($LASTEXITCODE) { throw 'Pembuatan pemasang gagal.' }
