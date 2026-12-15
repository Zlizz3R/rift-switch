# tools/record-game.ps1 [-Out <folder>] [-Every <seconds>] – records a running League game for teaching a
# detection: the game window as a JPEG every few seconds (the whole window: what is where depends on the HUD),
# with the game time in the file name, and every 5 s the Live Client's player list without any names (champion,
# team, level, items, dead or not) plus the own champion's ult level and ability haste – the truth to check a
# cooldown estimate against. Waits up to 3 hours for the game, stops when it ends. Only looks: no input to the
# game, no window of its own, nothing focused. Only while the game is in front: the window's spot on the screen
# shows whatever lies over it (a recording of 2026-12-15 caught another program's window).
param([string]$Out = "$env:USERPROFILE\Projekte\Rift-Switch-Aufnahmen\game-$(Get-Date -Format yyyyMMdd-HHmmss)", [double]$Every = 1)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class RecWin {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
"@
[RecWin]::SetProcessDPIAware() | Out-Null
# the Live Client answers with its own certificate – Windows PowerShell 5.1's web calls fail on it, curl
# (part of Windows) doesn't
function Get-Live($path) {
  try {
    $j = curl.exe -sk --max-time 2 "https://127.0.0.1:2999/liveclientdata/$path"
    if ($LASTEXITCODE -ne 0 -or -not $j) { return $null }
    return ($j -join "`n") | ConvertFrom-Json
  } catch { return $null }
}
$jpeg = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq 'image/jpeg' }
$q = New-Object System.Drawing.Imaging.EncoderParameters 1
$q.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality), 88L

$until = (Get-Date).AddHours(3)
$game = $null
while (-not $game -and (Get-Date) -lt $until) {
  $game = Get-Process 'League of Legends' -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
  if (-not $game) { Start-Sleep -Seconds 3 }
}
if (-not $game) { "no game within 3 hours"; exit 1 }
New-Item -ItemType Directory -Force $Out | Out-Null
"recording into $Out"
$frames = 0; $lastList = [datetime]::MinValue
$players = New-Object System.Collections.Generic.List[object]
while (-not $game.HasExited) {
  $t0 = Get-Date
  $h = $game.MainWindowHandle
  $r = New-Object RecWin+RECT
  if ($h -ne 0 -and [RecWin]::GetForegroundWindow() -eq $h -and -not [RecWin]::IsIconic($h) -and [RecWin]::GetWindowRect($h, [ref]$r) -and ($r.R - $r.L) -gt 200) {
    $stats = Get-Live 'gamestats'
    $gt = if ($stats) { '{0:000000.0}' -f [double]$stats.gameTime } else { 'nolive' }
    $w = $r.R - $r.L; $hh = $r.B - $r.T
    $bmp = New-Object System.Drawing.Bitmap $w, $hh
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
      $g.CopyFromScreen($r.L, $r.T, 0, 0, (New-Object System.Drawing.Size $w, $hh))
      $bmp.Save((Join-Path $Out ("t{0}-{1:yyyyMMdd-HHmmss-fff}.jpg" -f $gt, $t0)), $jpeg, $q)
      $frames++
    } catch { } finally { $g.Dispose(); $bmp.Dispose() }
    # every 5 s: who has what – no names (the own data folder's rule holds here too)
    if (((Get-Date) - $lastList).TotalSeconds -ge 5 -and $stats) {
      $lastList = Get-Date
      $list = Get-Live 'playerlist'
      $me = Get-Live 'activeplayer'
      if ($list) {
        $players.Add([pscustomobject]@{
          t = [double]$stats.gameTime
          players = @($list | ForEach-Object { [pscustomobject]@{ champ = $_.championName; team = $_.team; pos = $_.position; level = $_.level; dead = $_.isDead; respawn = $_.respawnTimer; items = @($_.items | ForEach-Object { $_.itemID }) } })
          me = if ($me) { [pscustomobject]@{ ult = $me.abilities.R.abilityLevel; haste = $me.championStats.abilityHaste; level = $me.level } } else { $null }
        })
        $players | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 (Join-Path $Out 'players.json')
      }
    }
  }
  $left = $Every - ((Get-Date) - $t0).TotalSeconds
  if ($left -gt 0) { Start-Sleep -Milliseconds ([int]($left * 1000)) }
}
"game over: $frames pictures in $Out"
