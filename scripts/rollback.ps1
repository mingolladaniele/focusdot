# Goes back to the Tauri focusdot installed in C:\Program Files\focusdot after install.ps1.
#
# Stops the native build, restores the HKCU Run value "focusdot" saved by install.ps1 (only if the
# value still points at the native build), and starts the Tauri app again. The data folder is shared
# and stays as it is. -Remove also deletes %LOCALAPPDATA%\Programs\focusdot-rs.
param([switch]$Remove)
$ErrorActionPreference = "Stop"

$target = Join-Path $env:LOCALAPPDATA "Programs\focusdot-rs"
$saved = Join-Path $target "previous-run.txt"
$tauri = "C:\Program Files\focusdot\focusdot.exe"
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

Get-Process focusdot -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$target*" } | Stop-Process -Force
Start-Sleep -Milliseconds 500

$current = (Get-ItemProperty $runKey -ErrorAction SilentlyContinue).focusdot
if ($null -ne $current -and $current -like "$target*") {
    $previous = if (Test-Path $saved) { Get-Content $saved -Raw } else { "$tauri " }
    Set-ItemProperty $runKey -Name focusdot -Value $previous
    Write-Host "Startup entry restored to: $previous"
} else {
    Write-Host "Startup entry not pointing at the native build: untouched"
}

if ($Remove) {
    Remove-Item -Recurse -Force $target
    Write-Host "Removed $target"
} elseif (Test-Path $saved) {
    Remove-Item $saved
}

if (Test-Path $tauri) {
    Start-Process $tauri
    Write-Host "focusdot (Tauri) is running again"
} else {
    Write-Host "Tauri build not found at $tauri"
}
