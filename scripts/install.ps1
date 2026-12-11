# Installs the native Rust build of focusdot next to the current (Tauri) install, for trying it out.
#
# What it does, in order:
#   1. builds target\release\focusdot.exe (skip with -SkipBuild);
#   2. backs up the data folder to Documents\backups\focusdot-<timestamp>;
#   3. copies the exe to %LOCALAPPDATA%\Programs\focusdot-rs;
#   4. stops the running focusdot (both builds share one single-instance lock);
#   5. only if "Launch on Windows startup" is on (HKCU Run value "focusdot" exists), points that
#      value at the new exe and saves the old value to previous-run.txt for rollback.ps1.
#      StartupApproved and every other Run value are left alone;
#   6. registers the toast app id com.focusdot.desktop under
#      HKCU\Software\Classes\AppUserModelId (name and icon), so notifications work without the
#      Start menu shortcut of the old MSI (the exe also does this at every start);
#   7. starts the new exe.
# The MSI install in C:\Program Files\focusdot can stay or go: scripts\uninstall-legacy.ps1
# removes it. Undo this script with rollback.ps1 (only while the MSI is still installed).
param([switch]$SkipBuild)
$ErrorActionPreference = "Stop"

$repo = Split-Path $PSScriptRoot -Parent
$target = Join-Path $env:LOCALAPPDATA "Programs\focusdot-rs"
$exe = Join-Path $target "focusdot.exe"
$data = Join-Path $env:APPDATA "com.focusdot.desktop\FocusDot"
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

if (-not $SkipBuild) {
    Push-Location $repo
    try { cargo build --release; if ($LASTEXITCODE) { throw "cargo build failed" } } finally { Pop-Location }
}
$built = Join-Path $repo "target\release\focusdot.exe"
if (-not (Test-Path $built)) { throw "missing $built, run without -SkipBuild" }

if (Test-Path $data) {
    $backup = Join-Path ([Environment]::GetFolderPath("MyDocuments")) ("backups\focusdot-" + (Get-Date -Format "yyyy-MM-dd-HHmmss"))
    New-Item -ItemType Directory -Force $backup | Out-Null
    Copy-Item -Recurse $data $backup
    Write-Host "Data backed up to $backup"
}

Get-Process focusdot -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500
New-Item -ItemType Directory -Force $target | Out-Null
Copy-Item $built $exe -Force
Write-Host "Installed $exe"
Copy-Item (Join-Path $repo "resources\icon.ico") (Join-Path $target "icon.ico") -Force

$aumidKey = "HKCU:\Software\Classes\AppUserModelId\com.focusdot.desktop"
New-Item -Force $aumidKey | Out-Null
Set-ItemProperty $aumidKey -Name DisplayName -Value "focusdot"
Set-ItemProperty $aumidKey -Name IconUri -Value (Join-Path $target "icon.ico")
Write-Host "Toast app id registered: $aumidKey"

$current = (Get-ItemProperty $runKey -ErrorAction SilentlyContinue).focusdot
if ($null -ne $current) {
    $saved = Join-Path $target "previous-run.txt"
    if (-not (Test-Path $saved)) { Set-Content -Path $saved -Value $current -NoNewline -Encoding utf8 }
    Set-ItemProperty $runKey -Name focusdot -Value "$exe "
    Write-Host "Startup entry now points at the native build (old value saved in $saved)"
} else {
    Write-Host "Launch on Windows startup is off: startup entries untouched"
}

Start-Process $exe
Write-Host "focusdot (native) is running. To go back: scripts\rollback.ps1"
