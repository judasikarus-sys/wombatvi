# SPDX-License-Identifier: AGPL-3.0-only
# WOMBATVI — reads the runtime's frame lines from one or more game logs and
# summarizes them (P1, 30 fps work). Read-only: it never launches anything.
#
# Lines read (crates/wombatvi-gpu/src/host.rs, frame_times.rs):
#   "<fps> fps, <ms> ms/frame (<cpu> preparing: copies <ms> ms <MB> MB, textures <ms> ms <MB> MB; <gpu> on the GPU; <ms> copying back <MB> MB), <draws> draws/frame"
#   "the card's clock per frame: nothing of ours queued <idle> ms (the card about <busy>% busy ...), <behind> ms of that while the submitting thread was working (the card idle behind us) ...; ... waiting for the card <stood> ms"
#   "frame times: <n> frames, median <ms> ms, p95 <ms>, p99 <ms>, longest <ms>; <n> over 50 ms, <n> over 100 ms"
#
# Example:
#   pwsh -File scripts/Read-WombatFrameLog.ps1 -Log run-A-default.log, run-B-scheduler.log -Csv frame-summary.csv
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string[]]$Log,
    # Windows before this many seconds after the first frame line are left out (loading, warm-up).
    [ValidateRange(0, 3600)][int]$SkipSeconds = 60,
    # Optional: every window of every log as CSV.
    [string]$Csv,
    # Optional: one summary row per log as CSV.
    [string]$SummaryCsv
)
$ErrorActionPreference = 'Stop'
$inv = [Globalization.CultureInfo]::InvariantCulture
$num = '([\d.]+)'
$rxStamp = '^(?<t>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?Z)'
$rxFps = "$num fps, $num ms/frame \($num preparing: copies $num ms $num MB, textures $num ms $num MB; $num on the GPU; $num copying back $num MB\), $num draws/frame"
$rxClock = "card's clock per frame: nothing of ours queued $num ms \(the card about $num% busy.*?\), $num ms of that while the submitting thread was working.*?waiting for the card $num ms"
$rxSpans = "the card's own stamps per frame: $num submissions, working $num ms, idle between them $num ms, the longest $num ms"
$rxTimes ="frame times: (\d+) frames, median $num ms, p95 $num, p99 $num, longest $num; (\d+) over 50 ms, (\d+) over 100 ms"

function D([string]$s) { [double]::Parse($s, $inv) }
function Pct([double[]]$v, [double]$p) {
    if (-not $v -or $v.Count -eq 0) { return [double]::NaN }
    $s = $v | Sort-Object
    $i = [Math]::Min($s.Count - 1, [Math]::Max(0, [int][Math]::Ceiling($p * $s.Count) - 1))
    $s[$i]
}
function F([double]$x) { if ([double]::IsNaN($x)) { 'n/a' } else { $x.ToString('0.0', $inv) } }

# `pwsh -File` passes "a.log,b.log" as one string.
$Log = @($Log | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim().Trim('"') } | Where-Object { $_ })
$windows = [Collections.Generic.List[object]]::new()
$summaries = [Collections.Generic.List[object]]::new()
foreach ($path in $Log) {
    $file = (Resolve-Path -LiteralPath $path).Path
    $first = $null
    $rows = [Collections.Generic.List[object]]::new()
    foreach ($raw in [IO.File]::ReadLines($file)) {
        if ($raw.IndexOf(' fps, ') -lt 0 -and $raw.IndexOf("card's clock") -lt 0 -and $raw.IndexOf("card's own stamps") -lt 0 -and $raw.IndexOf('frame times: ') -lt 0) { continue }
        $line = $raw -replace '\x1b\[[0-?]*[ -/]*[@-~]', ''
        $m = [regex]::Match($line, $rxStamp)
        if (-not $m.Success) { continue }
        $t = [datetime]::Parse($m.Groups['t'].Value, $inv, [Globalization.DateTimeStyles]::AdjustToUniversal)
        if ($null -eq $first) { $first = $t }
        $sec = ($t - $first).TotalSeconds
        if (($m = [regex]::Match($line, $rxFps)).Success) {
            $g = $m.Groups
            $rows.Add([pscustomobject]@{ Log = $file; Seconds = [Math]::Round($sec, 1); Kind = 'fps'
                Fps = D $g[1].Value; MsFrame = D $g[2].Value; Preparing = D $g[3].Value; CopiesMs = D $g[4].Value; CopiesMB = D $g[5].Value
                TexturesMs = D $g[6].Value; TexturesMB = D $g[7].Value; GpuMs = D $g[8].Value; CopyBackMs = D $g[9].Value; Draws = D $g[11].Value })
        } elseif (($m = [regex]::Match($line, $rxClock)).Success) {
            $g = $m.Groups
            $rows.Add([pscustomobject]@{ Log = $file; Seconds = [Math]::Round($sec, 1); Kind = 'clock'
                CardIdleMs = D $g[1].Value; CardBusyPct = D $g[2].Value; IdleBehindUsMs = D $g[3].Value; StoodWaitingMs = D $g[4].Value })
        } elseif (($m = [regex]::Match($line, $rxSpans)).Success) {
            $g = $m.Groups
            $rows.Add([pscustomobject]@{ Log = $file; Seconds = [Math]::Round($sec, 1); Kind = 'spans'
                Submissions = D $g[1].Value; CardWorkingMs = D $g[2].Value; CardIdleBetweenMs = D $g[3].Value; LongestSpanMs = D $g[4].Value })
        } elseif (($m = [regex]::Match($line, $rxTimes)).Success) {
            $g = $m.Groups
            $rows.Add([pscustomobject]@{ Log = $file; Seconds = [Math]::Round($sec, 1); Kind = 'times'
                Frames = [int]$g[1].Value; MedianMs = D $g[2].Value; P95Ms = D $g[3].Value; P99Ms = D $g[4].Value; LongestMs = D $g[5].Value
                Over50 = [int]$g[6].Value; Over100 = [int]$g[7].Value })
        }
    }
    $rows | ForEach-Object { $windows.Add($_) }
    $kept = @($rows | Where-Object Seconds -ge $SkipSeconds)
    $fps = @($kept | Where-Object Kind -eq 'fps')
    $clock = @($kept | Where-Object Kind -eq 'clock')
    $times = @($kept | Where-Object Kind -eq 'times')
    $spans = @($kept | Where-Object Kind -eq 'spans')
    $s = [pscustomobject]@{
        Log = $file
        Windows = $fps.Count
        FpsMedian = Pct ($fps.Fps) 0.5; FpsP10 = Pct ($fps.Fps) 0.1; FpsP90 = Pct ($fps.Fps) 0.9
        MsFrameMedian = Pct ($fps.MsFrame) 0.5
        PreparingMedian = Pct ($fps.Preparing) 0.5; CopiesMsMedian = Pct ($fps.CopiesMs) 0.5; TexturesMsMedian = Pct ($fps.TexturesMs) 0.5
        GpuMsMedian = Pct ($fps.GpuMs) 0.5; CopyBackMsMedian = Pct ($fps.CopyBackMs) 0.5
        CardBusyPctMedian = Pct ($clock.CardBusyPct) 0.5; IdleBehindUsMsMedian = Pct ($clock.IdleBehindUsMs) 0.5; StoodWaitingMsMedian = Pct ($clock.StoodWaitingMs) 0.5
        SubmissionsPerFrame = Pct ($spans.Submissions) 0.5; CardWorkingMsMedian = Pct ($spans.CardWorkingMs) 0.5; CardIdleBetweenMsMedian = Pct ($spans.CardIdleBetweenMs) 0.5
        FrameMedianMs = Pct ($times.MedianMs) 0.5; FrameP95Ms = Pct ($times.P95Ms) 0.5; FrameP99Ms = Pct ($times.P99Ms) 0.5
    }
    $summaries.Add($s)
    Write-Output ('{0}' -f $file)
    Write-Output ('  windows after {0} s: {1} fps, {2} clock, {3} frame-time' -f $SkipSeconds, $fps.Count, $clock.Count, $times.Count)
    if ($fps.Count -eq 0) { Write-Output '  no frame lines after the warm-up: nothing to summarize (not a result).'; continue }
    Write-Output ('  fps median {0} (p10 {1}, p90 {2}); {3} ms/frame' -f (F $s.FpsMedian), (F $s.FpsP10), (F $s.FpsP90), (F $s.MsFrameMedian))
    Write-Output ('  CPU preparing {0} ms (copies {1}, textures {2}); GPU stage {3}; copying back {4}' -f (F $s.PreparingMedian), (F $s.CopiesMsMedian), (F $s.TexturesMsMedian), (F $s.GpuMsMedian), (F $s.CopyBackMsMedian))
    Write-Output ("  card busy {0}%; card idle behind us {1} ms/frame; thread waiting for the card {2} ms/frame" -f (F $s.CardBusyPctMedian), (F $s.IdleBehindUsMsMedian), (F $s.StoodWaitingMsMedian))
    if ($spans.Count -gt 0) {
        Write-Output ("  card's own stamps: {0} submissions/frame, working {1} ms, idle between them {2} ms (VICTORY_CARD_SPANS)" -f (F $s.SubmissionsPerFrame), (F $s.CardWorkingMsMedian), (F $s.CardIdleBetweenMsMedian))
    } else {
        Write-Output "  card's own stamps: none in this log (run with VICTORY_CARD_SPANS=1)"
    }
    Write-Output ('  frame times: median {0} ms, p95 {1}, p99 {2} (medians of windows)' -f (F $s.FrameMedianMs), (F $s.FrameP95Ms), (F $s.FrameP99Ms))
}
if ($Csv) { $windows | Export-Csv -LiteralPath $Csv -NoTypeInformation -Encoding utf8; Write-Output "windows: $Csv" }
if ($SummaryCsv) { $summaries | Export-Csv -LiteralPath $SummaryCsv -NoTypeInformation -Encoding utf8; Write-Output "summary: $SummaryCsv" }
