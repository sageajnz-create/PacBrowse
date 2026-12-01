$ErrorActionPreference = "Stop"

$Repo = "sageajnz-create/PacBrowse"
$SetupUrl = "https://github.com/$Repo/releases/latest/download/PacBrowseSetup.exe"
$OutFile = Join-Path $env:TEMP "PacBrowseSetup.exe"

Write-Host "=== PacBrowse One-Step Installer (Windows) ===" -ForegroundColor Yellow
Write-Host "Downloading PacBrowseSetup.exe..." -ForegroundColor Cyan
Invoke-WebRequest -Uri $SetupUrl -OutFile $OutFile -UseBasicParsing

Write-Host "Launching PacBrowse Setup..." -ForegroundColor Green
Start-Process -FilePath $OutFile
