# Measures Chronos private/working set memory over time.
# Usage:
#   powershell -File scripts\measure-memory.ps1 -Label baseline -OpenSeconds 300 -HiddenSeconds 600
param(
    [string]$Label = "run",
    [int]$OpenSeconds = 300,
    [int]$HiddenSeconds = 600,
    [string]$Exe = "$PSScriptRoot\..\target\release\chronos.exe",
    [int]$IntervalSeconds = 15
)

$ErrorActionPreference = "Stop"
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class ChronosMeasure {
  public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr w, IntPtr l);
  public static IntPtr FindVisible(uint target) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == target && IsWindowVisible(h)) { found = h; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static void CloseWindow(IntPtr h) { PostMessage(h, 0x0010, IntPtr.Zero, IntPtr.Zero); }
}
'@

$outDir = Join-Path $PSScriptRoot "..\testdata"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$csv = Join-Path $outDir "memory-$Label.csv"
"phase,elapsed_s,private_working_set_mb,working_set_mb,private_bytes_mb,cpu_s,handles,threads,alive" | Set-Content $csv

$proc = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds 5

function Sample([string]$phase, [int]$elapsed) {
    $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
    if ($null -eq $p) {
        "$phase,$elapsed,0,0,0,0,0,0,false" | Add-Content $csv
        return
    }
    $p.Refresh()
    $ws = [math]::Round($p.WorkingSet64 / 1MB, 2)
    $priv = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
    $pws = 0
    try {
        $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($proc.Id)" -ErrorAction Stop
        if ($null -ne $perf) { $pws = [math]::Round($perf.WorkingSetPrivate / 1MB, 2) }
    } catch {}
    $cpu = [math]::Round($p.CPU, 2)
    "$phase,$elapsed,$pws,$ws,$priv,$cpu,$($p.HandleCount),$($p.Threads.Count),true" | Add-Content $csv
}

$start = Get-Date
$next = 0
for ($t = 0; $t -lt $OpenSeconds; $t += $IntervalSeconds) {
    Sample "open" $t
    Start-Sleep -Seconds $IntervalSeconds
}

$hwnd = [ChronosMeasure]::FindVisible([uint32]$proc.Id)
if ($hwnd -ne [IntPtr]::Zero) {
    [ChronosMeasure]::CloseWindow($hwnd)
    Write-Output "Sent WM_CLOSE to window $hwnd"
} else {
    Write-Output "WARNING: no visible window found for PID $($proc.Id)"
}
Start-Sleep -Seconds 3

for ($t = 0; $t -lt $HiddenSeconds; $t += $IntervalSeconds) {
    Sample "hidden" $t
    Start-Sleep -Seconds $IntervalSeconds
}

$alive = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
if ($null -ne $alive) { Stop-Process -Id $proc.Id -Force }
Write-Output "CSV: $csv"
Get-Content $csv | Select-Object -Last 5
