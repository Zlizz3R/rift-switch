# Measures how much Rift Switch and Blitz load the PC: every second the CPU and memory of each app
# with all its child processes (WebView2 / Electron), into a CSV, and a summary at the end.
#
#   powershell -ExecutionPolicy Bypass -File tools\measure-load.ps1 [-Minutes 30] [-Out load.csv]
#   powershell -ExecutionPolicy Bypass -File tools\measure-load.ps1 -Summary load.csv
#
# Stops after -Minutes or with Ctrl+C (the summary is printed either way). Every second goes into the
# CSV at once, so a measurement stopped any other way is kept too (-Summary prints its numbers). CPU in % of the whole PC
# (all cores) and in % of one core; memory = private bytes (what the app holds for itself).
param(
    [double]$Minutes = 30,
    [string]$Out = "load-$(Get-Date -Format 'yyyyMMdd-HHmmss').csv",
    [string]$Summary = ''
)

$cores = [Environment]::ProcessorCount
# the apps: their main process names; every process below them counts too
$apps = [ordered]@{
    'Rift Switch' = @('rift-switch')
    'Blitz'       = @('Blitz')
}

# the numbers of a measurement: in a game and over all, per app (CPU and memory, average and peak)
function Show-Summary($rows, $file) {
    "$($rows.Count) seconds measured ($cores logical cores) -> $file"
    foreach ($part in @(@{ n = 'in a game'; r = @($rows | Where-Object { [int]$_.game -eq 1 }) }, @{ n = 'all'; r = $rows })) {
        if (-not $part.r.Count) { continue }
        "-- $($part.n) ($($part.r.Count) s)"
        foreach ($app in $apps.Keys) {
            $c = $part.r | ForEach-Object { [double]$_."$app cpu % core" } | Measure-Object -Average -Maximum
            $m = $part.r | ForEach-Object { [double]$_."$app mem MB" } | Measure-Object -Average -Maximum
            '{0,-12} CPU avg {1,6:N1} % of a core ({2:N2} % of the PC), peak {3,6:N1} %   memory avg {4,5:N0} MB, peak {5,5:N0} MB' -f `
                $app, $c.Average, ($c.Average / $cores), $c.Maximum, $m.Average, $m.Maximum
        }
    }
}
if ($Summary) {
    $rows = @(Import-Csv $Summary)
    if ($rows.Count) { Show-Summary $rows $Summary } else { "Nothing in $Summary" }
    return
}

# never part of an app's tree: the Riot Client and League (started by Rift Switch's account switch they
# were its children until 2026-12-11 – and an older Rift Switch still starts them so)
$foreign = '^(RiotClient|Riot Client|League|LeagueClient|LeagueCrashHandler|RiotClientCrashHandler|Crashpad|vgc|vgtray)'
function Get-Trees {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name
    $kids = @{}
    $names = @{}
    foreach ($p in $all) {
        $names[[int]$p.ProcessId] = $p.Name
        if (-not $kids.ContainsKey([int]$p.ParentProcessId)) { $kids[[int]$p.ParentProcessId] = @() }
        $kids[[int]$p.ParentProcessId] += [int]$p.ProcessId
    }
    $trees = @{}
    foreach ($app in $apps.Keys) {
        $roots = $all | Where-Object { $n = $_.Name -replace '\.exe$', ''; $apps[$app] -contains $n } |
            ForEach-Object { [int]$_.ProcessId }
        $seen = New-Object 'System.Collections.Generic.HashSet[int]'
        $todo = New-Object 'System.Collections.Generic.Queue[int]'
        foreach ($r in $roots) { $todo.Enqueue($r) }
        while ($todo.Count) {
            $id = $todo.Dequeue()
            if (-not $seen.Add($id)) { continue }
            if ($kids.ContainsKey($id)) { foreach ($k in $kids[$id]) { if (-not ($names[$k] -match $foreign)) { $todo.Enqueue($k) } } }
        }
        $trees[$app] = @($seen)
    }
    $trees
}

$rows = New-Object System.Collections.Generic.List[object]
$last = @{}
$lastAt = $null
$trees = Get-Trees
$treesAt = Get-Date
$end = (Get-Date).AddMinutes($Minutes)
"Measuring until $($end.ToString('HH:mm:ss')) (Ctrl+C stops early) -> $Out"
try {
    while ((Get-Date) -lt $end) {
        # the trees change (new renderer processes): looked up again every 5 s
        if (((Get-Date) - $treesAt).TotalSeconds -ge 5) { $trees = Get-Trees; $treesAt = Get-Date }
        $now = Get-Date
        $procs = @{}
        foreach ($p in Get-Process) { $procs[$p.Id] = $p }
        $game = [bool]($procs.Values | Where-Object { $_.ProcessName -eq 'League of Legends' })
        $row = [ordered]@{ time = $now.ToString('HH:mm:ss'); game = [int]$game }
        foreach ($app in $apps.Keys) {
            $cpu = 0.0; $mem = 0.0; $n = 0
            foreach ($id in $trees[$app]) {
                $p = $procs[$id]
                if (-not $p) { continue }
                $n++
                $t = $p.TotalProcessorTime.TotalSeconds
                if ($lastAt -and $last.ContainsKey($id)) { $cpu += $t - $last[$id] }
                $last[$id] = $t
                $mem += $p.PrivateMemorySize64
            }
            $secs = if ($lastAt) { ($now - $lastAt).TotalSeconds } else { 0 }
            $core = if ($secs -gt 0) { 100 * $cpu / $secs } else { 0 }
            $row["$app procs"] = $n
            $row["$app cpu % pc"] = [math]::Round($core / $cores, 2)
            $row["$app cpu % core"] = [math]::Round($core, 1)
            $row["$app mem MB"] = [math]::Round($mem / 1MB)
        }
        if ($lastAt) {
            $o = [pscustomobject]$row
            $rows.Add($o)
            # into the file at once: a measurement stopped from outside is kept
            $o | Export-Csv -NoTypeInformation -Encoding utf8 -Append $Out
        }
        $lastAt = $now
        Start-Sleep -Milliseconds 1000
    }
} finally {
    if ($rows.Count) {
        ''
        Show-Summary $rows $Out
    }
}
