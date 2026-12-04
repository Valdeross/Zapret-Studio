<#
.SYNOPSIS
    Builds Zapret Studio (Frontend + Rust Release Binary) and copies ZapretGUI.exe to the parent Zapret folder.
#>
$ErrorActionPreference = "Stop"

$guiDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$frontendDir = Join-Path $guiDir "frontend"
$zapretRoot = Split-Path -Parent $guiDir

Write-Host "[1/3] Building React + Tailwind frontend..." -ForegroundColor Cyan
Push-Location $frontendDir
try {
    if (-not (Test-Path "node_modules")) {
        npm install
    }
    npm run build
} finally {
    Pop-Location
}

Write-Host "[2/3] Building Rust release binary (ZapretGUI.exe)..." -ForegroundColor Cyan
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$mingwBin = (Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Filter "windres.exe" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1).DirectoryName
$env:PATH = "$cargoBin;$mingwBin;$env:PATH"

Push-Location $guiDir
try {
    cargo test
    cargo build --release
} finally {
    Pop-Location
}

Write-Host "[3/3] Deploying ZapretGUI.exe..." -ForegroundColor Cyan
$releaseExe = Join-Path $guiDir "target\release\ZapretGUI.exe"
$destExe = Join-Path $zapretRoot "ZapretGUI.exe"
Copy-Item -LiteralPath $releaseExe -Destination $destExe -Force

Write-Host "Done! Binary ready at: $destExe" -ForegroundColor Green
