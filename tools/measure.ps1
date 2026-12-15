# Memory and CPU of a running Rift Switch (and of Blitz, if it runs) every few seconds, as CSV.
# It only looks: no window, nothing started or changed. It ends by itself three minutes after a game,
# or after -Minutes.
#
#   powershell -ExecutionPolicy Bypass -File tools\measure.ps1 -Out docs\plans\messung\game.csv
#
# CPU is in percent of ONE core (100 = one core busy), memory is private memory in MB.
param([string]$Out = 'measure.csv', [int]$Every = 5, [int]$Minutes = 120)

Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Look {
  delegate bool Cb(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Cb c, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  public static uint Front() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return p; }
  // the program's own windows: "+title" shown, "-title" hidden
  public static string[] Titles(uint pid) {
    var l = new List<string>();
    EnumWindows((h, x) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid) { var s = new StringBuilder(200); GetWindowText(h, s, 200);
        if (s.ToString().StartsWith("Rift Switch")) l.Add((IsWindowVisible(h) ? "+" : "-") + s.ToString().Substring(11).Trim()); }
      return true; }, IntPtr.Zero);
    l.Sort(); return l.ToArray();
  }
}
'@

$dir = Split-Path -Parent $Out
if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory $dir | Out-Null }
[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
'time,state,front,rs_mb,rs_cpu,web_n,web_mb,web_cpu,blitz_n,blitz_mb,blitz_cpu,game_mb,game_cpu,threads,handles,windows' | Out-File $Out -Encoding ascii

$before = @{}; $kids = @(); $nextKids = Get-Date; $last = Get-Date; $end = $last.AddMinutes($Minutes); $seen = $false; $gone = $null
# sums of a group: how many, memory, CPU since the last look
function Measure-Group($ps, $sec) {
  $mb = 0; $ms = 0
  foreach ($p in $ps) {
    try { $c = $p.TotalProcessorTime.TotalMilliseconds; $mb += $p.PrivateMemorySize64 / 1MB } catch { continue }
    if ($before.ContainsKey($p.Id)) { $ms += [math]::Max(0, $c - $before[$p.Id]) }
    $before[$p.Id] = $c
  }
  @($ps).Count, [math]::Round($mb, 1), $(if ($sec -gt 0) { [math]::Round($ms / $sec / 10, 1) } else { 0 })
}
while ((Get-Date) -lt $end) {
  $now = Get-Date; $sec = ($now - $last).TotalSeconds; $last = $now
  $all = Get-Process
  $rs = @($all | Where-Object Name -like 'rift-switch*')
  $web = @($all | Where-Object Name -eq 'msedgewebview2')
  # which WebViews are ours: asked seldom (it is the slow part), and at once when their number changes
  if ($now -ge $nextKids -or $web.Count -ne $script:webCount) {
    $kids = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object CommandLine -match 'riftswitch|rift-switch' | ForEach-Object { [int]$_.ProcessId })
    $nextKids = $now.AddSeconds(60); $script:webCount = $web.Count
  }
  $web = @($web | Where-Object { $kids -contains $_.Id })
  $blitz = @($all | Where-Object Name -match '^Blitz')
  # (a game that is over can stay behind as a process without a window)
  $game = @($all | Where-Object { $_.Name -eq 'League of Legends' -and $_.MainWindowHandle -ne 0 })
  $r = Measure-Group $rs $sec; $w = Measure-Group $web $sec; $b = Measure-Group $blitz $sec; $g = Measure-Group $game $sec
  $titles = @(); if ($rs) { $titles = [Look]::Titles([uint32]$rs[0].Id) }
  $front = [Look]::Front()
  $f = if ($game -and $game[0].Id -eq $front) { 'game' } elseif ($rs -and $rs[0].Id -eq $front) { 'rs' } else { 'other' }
  $state = if ($game) { 'game' } elseif ($titles -contains '+') { 'window' } else { 'tray' }
  $thr = if ($rs) { $rs[0].Threads.Count } else { 0 }; $hnd = if ($rs) { $rs[0].HandleCount } else { 0 }
  $inv = [Globalization.CultureInfo]::InvariantCulture
  $row = @($now.ToString('HH:mm:ss'), $state, $f, $r[1], $r[2], $w[0], $w[1], $w[2], $b[0], $b[1], $b[2], $g[1], $g[2], $thr, $hnd, ($titles -join '|')) |
    ForEach-Object { if ($_ -is [double]) { $_.ToString($inv) } else { "$_" } }
  ($row -join ',') | Out-File $Out -Append -Encoding ascii
  if ($game) { $seen = $true; $gone = $null } elseif ($seen) { if (-not $gone) { $gone = $now } elseif (($now - $gone).TotalMinutes -ge 3) { break } }
  Start-Sleep -Seconds $Every
}
"done: $Out"
