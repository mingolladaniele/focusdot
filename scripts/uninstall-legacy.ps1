# Removes the old Tauri focusdot (MSI 0.1.x in C:\Program Files\focusdot) once the native build is
# installed with install.ps1 and approved. Run it only after that OK: afterwards rollback.ps1 has
# nothing to go back to.
#
# What it removes:
#   1. the running Tauri process (only the one in C:\Program Files\focusdot);
#   2. the MSI product, through msiexec /x (Windows asks for administrator rights);
#   3. what the MSI or the WebView may leave behind: C:\Program Files\focusdot, the Start menu
#      folder "focusdot", the WebView2 cache %LOCALAPPDATA%\com.focusdot.desktop (EBWebView);
#   4. the HKCU Run value "focusdot" only if it still points at the Tauri exe, and
#      previous-run.txt of install.ps1 (it points at the Tauri exe).
# What it keeps: the data in %APPDATA%\com.focusdot.desktop\FocusDot (the native build uses it),
# the native build in %LOCALAPPDATA%\Programs\focusdot-rs, its Run value and its toast app id,
# every other startup entry.
# -DryRun prints the plan and changes nothing.
param([switch]$DryRun)
$ErrorActionPreference = "Stop"

$tauriDir = "C:\Program Files\focusdot"
$native = Join-Path $env:LOCALAPPDATA "Programs\focusdot-rs\focusdot.exe"
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$data = Join-Path $env:APPDATA "com.focusdot.desktop\FocusDot"
$leftovers = @(
    $tauriDir,
    (Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs\focusdot"),
    (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\focusdot"),
    (Join-Path $env:LOCALAPPDATA "com.focusdot.desktop"),
    (Join-Path $env:LOCALAPPDATA "Programs\focusdot-rs\previous-run.txt")
)

function Step([string]$what, [scriptblock]$do) {
    if ($DryRun) { Write-Host "[dry run] $what" } else { Write-Host $what; & $do }
}

if (-not (Test-Path $native)) { throw "Native build not found at ${native}: run scripts\install.ps1 first" }
if (-not (Test-Path $data)) { Write-Warning "Data folder $data not found" }

Get-Process focusdot -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$tauriDir*" } | ForEach-Object {
    $p = $_
    Step "Stop Tauri process $($p.Id)" { Stop-Process -Id $p.Id -Force }
}

$products = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*",
    "HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*",
    "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*" -ErrorAction SilentlyContinue |
    Where-Object { $_.DisplayName -eq "focusdot" -and $_.UninstallString -like "MsiExec*" }
foreach ($p in $products) {
    $code = $p.PSChildName
    Step "Uninstall MSI focusdot $($p.DisplayVersion) $code" {
        $r = Start-Process msiexec.exe -ArgumentList "/x", $code, "/qb", "/norestart" -Wait -PassThru
        if ($r.ExitCode -ne 0 -and $r.ExitCode -ne 3010) { throw "msiexec exit code $($r.ExitCode)" }
    }
}
if (-not $products) { Write-Host "No focusdot MSI installed" }

# The WebView2 cache folder sits next to nothing else of ours, but never touch the data folder.
foreach ($path in $leftovers) {
    if ((Test-Path $path) -and -not ($data.StartsWith($path, [StringComparison]::OrdinalIgnoreCase))) {
        Step "Remove $path" { Remove-Item -Recurse -Force $path }
    }
}

$run = (Get-ItemProperty $runKey -ErrorAction SilentlyContinue).focusdot
if ($null -ne $run -and $run -like "*$tauriDir*") {
    Step "Remove Run value focusdot (points at the Tauri exe)" { Remove-ItemProperty $runKey -Name focusdot }
} else {
    Write-Host "Run value focusdot left as is: $run"
}

if (-not (Get-Process focusdot -ErrorAction SilentlyContinue)) {
    Step "Start the native build" { Start-Process $native }
}
Write-Host "Done. Data kept in $data"
