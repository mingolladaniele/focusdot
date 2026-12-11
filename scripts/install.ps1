# Installs focusdot for the current user, no administrator rights needed.
#
# Run it from the release zip (focusdot.exe and icon.ico next to this script) or from a clone of
# the repo (it builds target\release\focusdot.exe first; skip the build with -SkipBuild).
#
# What it does, in order:
#   1. backs up the data folder to Documents\backups\focusdot-<timestamp>;
#   2. stops the running focusdot and copies the exe and icon to %LOCALAPPDATA%\Programs\focusdot-rs;
#   3. registers the toast app id com.focusdot.desktop under HKCU\Software\Classes\AppUserModelId
#      (the exe also does this at every start), so notifications need no Start menu shortcut;
#   4. only if "Launch at startup" is on (HKCU Run value "focusdot" exists), points that value at
#      the new exe. StartupApproved and every other Run value are left alone;
#   5. starts focusdot (tray only: look for the circle icon).
# An old MSI install (0.1.x) can be removed afterwards with scripts\uninstall-legacy.ps1.
param([switch]$SkipBuild)
$ErrorActionPreference = "Stop"

$here = $PSScriptRoot
$repo = Split-Path $here -Parent
$target = Join-Path $env:LOCALAPPDATA "Programs\focusdot-rs"
$exe = Join-Path $target "focusdot.exe"
$data = Join-Path $env:APPDATA "com.focusdot.desktop\FocusDot"
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

if (Test-Path (Join-Path $here "focusdot.exe")) {
    $built = Join-Path $here "focusdot.exe"
    $icon = Join-Path $here "icon.ico"
} else {
    if (-not $SkipBuild) {
        Push-Location $repo
        try { cargo build --release; if ($LASTEXITCODE) { throw "cargo build failed" } } finally { Pop-Location }
    }
    $built = Join-Path $repo "target\release\focusdot.exe"
    $icon = Join-Path $repo "resources\icon.ico"
    if (-not (Test-Path $built)) { throw "missing $built, run without -SkipBuild" }
}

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
if (Test-Path $icon) { Copy-Item $icon (Join-Path $target "icon.ico") -Force }
Write-Host "Installed $exe"

$aumidKey = "HKCU:\Software\Classes\AppUserModelId\com.focusdot.desktop"
New-Item -Force $aumidKey | Out-Null
Set-ItemProperty $aumidKey -Name DisplayName -Value "focusdot"
Set-ItemProperty $aumidKey -Name IconUri -Value (Join-Path $target "icon.ico")
Write-Host "Toast app id registered: $aumidKey"

$current = (Get-ItemProperty $runKey -ErrorAction SilentlyContinue).focusdot
if ($null -ne $current) {
    Set-ItemProperty $runKey -Name focusdot -Value "$exe "
    Write-Host "Startup entry points at $exe"
} else {
    Write-Host "Launch at startup is off: startup entries untouched"
}

Start-Process $exe
Write-Host "focusdot is running in the tray."
