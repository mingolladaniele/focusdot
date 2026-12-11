# Prints working set and private bytes of focusdot.exe plus every child process (WebView2 for
# the Tauri build), summed over the tree. Usage: scripts/measure-memory.ps1 [-Samples 5] [-Id <pid>]
param([int]$Samples = 5, [int]$IntervalMs = 1000, [string]$Name = "focusdot", [int]$Id = 0)
$ErrorActionPreference = "Stop"

function Get-Tree([int]$RootId, $All) {
    $ids = @($RootId)
    $queue = [System.Collections.Generic.Queue[int]]::new()
    $queue.Enqueue($RootId)
    while ($queue.Count -gt 0) {
        $parent = $queue.Dequeue()
        foreach ($p in $All | Where-Object { $_.ParentProcessId -eq $parent }) {
            $ids += [int]$p.ProcessId
            $queue.Enqueue([int]$p.ProcessId)
        }
    }
    $ids
}

$root = if ($Id) { Get-Process -Id $Id -ErrorAction Stop } else { Get-Process $Name -ErrorAction Stop | Select-Object -First 1 }
$ws = @(); $priv = @(); $count = 0
for ($i = 0; $i -lt $Samples; $i++) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
    $ids = Get-Tree $root.Id $all
    $procs = $ids | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }
    $count = @($procs).Count
    $ws += ($procs | Measure-Object WorkingSet64 -Sum).Sum
    $priv += ($procs | Measure-Object PrivateMemorySize64 -Sum).Sum
    if ($i -lt $Samples - 1) { Start-Sleep -Milliseconds $IntervalMs }
}
$mb = { param($v) [math]::Round(($v | Measure-Object -Average).Average / 1MB, 1) }
"{0} pid {1}: {2} processes, working set {3} MB, private bytes {4} MB (mean of {5} samples)" -f `
    $root.Path, $root.Id, $count, (& $mb $ws), (& $mb $priv), $Samples
