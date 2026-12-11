[CmdletBinding()]
param(
    [string]$Game,
    [string]$CacheDir,
    [ValidateSet('TILL', 'FRAN', 'FRÅN', 'On', 'Off')][string]$Backend = 'TILL',
    [ValidateSet('TILL', 'FRAN', 'FRÅN', 'On', 'Off')][string]$Preload = 'FRAN',
    [ValidateSet('TILL', 'FRAN', 'FRÅN', 'On', 'Off')][string]$PreloadCache = 'FRAN',
    [ValidateSet('1440', '3440', '1080to1440', '4k')][string]$Resolution = '1440',
    [ValidateSet('off', 'dlaa', 'quality', 'balanced', 'performance')][string]$Dlss = 'off',
    [switch]$SeriesS,
    [switch]$FrameGen,
    [string]$StreamlineDir,
    [switch]$CaptureBc7,
    [switch]$CompareBc7,
    [switch]$NoPrepare,
    [switch]$Check,
    [string]$RuntimeLog,
    [ValidateRange(1, 256)][int]$PreloadWorkers = 8,
    [ValidateSet('TILL', 'FRAN', 'FRÅN', 'On', 'Off')][string]$NativeDetile = 'FRAN',
    [ValidateSet('TILL', 'FRAN', 'FRÅN', 'On', 'Off')][string]$RamOffload = 'FRAN',
    [ValidateRange(1, 16)][int]$RamCacheGB = 16,
    [ValidateSet('Reference', 'Fortran')][string]$RamBackend = 'Reference',
    [switch]$RamStudy,
    # Start even if wombatvi.exe is older than the last commit to the emulator's source.
    [switch]$AllowStaleBuild,
    [hashtable]$More = @{}
)

$ErrorActionPreference = 'Stop'
# Support both source-tree and packaged WOMBATVI layouts.
$root = if ((Split-Path -Leaf $PSScriptRoot) -ieq 'scripts') {
    Split-Path -Parent $PSScriptRoot
} else {
    $PSScriptRoot
}

$binary = Join-Path $root 'target/release/wombatvi.exe'
$dll = Join-Path $root 'target/release/fox_bc7_entropy.dll'
$agility = Join-Path $root 'target/release/D3D12/D3D12Core.dll'
$play = Join-Path $root 'scripts/play-wombatvi.ps1'

Write-Host '========================================'
Write-Host ' WOMBATVI | Native Experimental'
Write-Host '========================================'
Write-Host "Installation: $root"
Write-Host "Executable:   $binary"
Write-Host "Native DLL:   $dll"
Write-Host "Play script:  $play"
Write-Host '========================================'
foreach ($path in $binary, $dll, $agility, $play) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing bundle file $path" }
}
# Which executable runs, and whether it predates the source (a run of an old
# build reads switches the old way: before WOMBAT.BOOL any value but 0 was on).
$binaryItem = Get-Item -LiteralPath $binary
Write-Host ("Executable built {0:yyyy-MM-dd HH:mm} SHA-256 {1}" -f $binaryItem.LastWriteTime, (Get-FileHash -Algorithm SHA256 -LiteralPath $binary).Hash)
if (Test-Path -LiteralPath (Join-Path $root '.git')) {
    $sourceTime = git -C $root log -1 --format=%ct -- apps crates Cargo.lock
    if (-not $LASTEXITCODE -and $sourceTime) {
        $sourceDate = [DateTimeOffset]::FromUnixTimeSeconds([long]$sourceTime).LocalDateTime
        if ($binaryItem.LastWriteTime -lt $sourceDate) {
            $stale = "wombatvi.exe ({0:yyyy-MM-dd HH:mm}) is older than the last commit to the emulator's source ({1:yyyy-MM-dd HH:mm}): rebuild it (cargo build --release) or pass -AllowStaleBuild" -f $binaryItem.LastWriteTime, $sourceDate
            if ($AllowStaleBuild) { Write-Warning $stale } else { throw $stale }
        }
    }
    foreach ($native in $dll, (Join-Path $root 'target/release/wombatvi_descriptor_live.dll')) {
        if ((Test-Path -LiteralPath $native) -and (Get-Item -LiteralPath $native).LastWriteTime -gt $binaryItem.LastWriteTime) {
            Write-Host "Note: $(Split-Path -Leaf $native) is newer than wombatvi.exe (fine unless its interface changed; the run logs both hashes)"
        }
    }
}
# The experimental runtime folder: WOMBATVI-Experimental, or the legacy FoxhoundExperimental while only
# that one exists (its saves, caches and logs stay in use; nothing is moved).
$runtime = Join-Path $env:LOCALAPPDATA 'WOMBATVI-Experimental'
$legacyRuntime = Join-Path $env:LOCALAPPDATA 'FoxhoundExperimental'
if (-not (Test-Path -LiteralPath $runtime -PathType Container) -and (Test-Path -LiteralPath $legacyRuntime -PathType Container)) { $runtime = $legacyRuntime }
# WOMBAT.BOOL: on/off parameters take TILL or FRAN (FRÅN; legacy On/Off still
# accepted), and WOMBATVI's switches are given TILL or FRAN. Upstream
# switches below (VICTORY_THIN, VICTORY_TEXTURE_NO_WAIT, ...) keep the 1/0
# their parsers read.
$switchHelper = @((Join-Path $PSScriptRoot 'WombatSwitch.ps1'), (Join-Path $PSScriptRoot 'scripts/WombatSwitch.ps1')) |
    Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
if (-not $switchHelper) { throw 'Missing bundle file scripts/WombatSwitch.ps1' }
. $switchHelper
function Test-On([string]$Value) { [bool](ConvertFrom-WombatSwitch -Value $Value) }
function Get-OnOff([bool]$On) { ConvertTo-WombatSwitch -On $On }
function Get-Bit([bool]$On) { ConvertTo-WombatSwitch -On $On }
$backendOn = (Test-On $Backend) -and -not $CompareBc7
Write-Host "BC7 native $(Get-OnOff $backendOn)"
if ($CompareBc7) { Write-Host 'BC7 compare TILL (Rust output)' }
$preloadOn = Test-On $Preload
Write-Host "Hybrid preload $(Get-OnOff $preloadOn)"
$nativeDetileOn = Test-On $NativeDetile
Write-Host "Native texture detile $(Get-OnOff $nativeDetileOn)"
if ($preloadOn) { Write-Host "Hybrid preload CPU workers requested $PreloadWorkers" }
$preloadCacheOn = $preloadOn -and (Test-On $PreloadCache)
Write-Host "Hybrid BC7 cache $(Get-OnOff $preloadCacheOn)"
$ramOn = Test-On $RamOffload
$ramValue = Get-OnOff $ramOn
if (($RamStudy -or $ramOn) -and ($preloadOn -or (Test-On $PreloadCache))) {
    throw 'The RAM texture trial requires hybrid preload and its disk cache off.'
}
Write-Host "Texture RAM cache $ramValue (cap $RamCacheGB GiB, requested backend $RamBackend)"
Write-Host "Display $Resolution DLSS $Dlss Frame Generation $([bool]$FrameGen)"
if ($StreamlineDir) {
    $StreamlineDir = (Resolve-Path -LiteralPath $StreamlineDir).Path
    Write-Host "Streamline directory $StreamlineDir"
}
Write-Host "Experimental runtime $runtime"
$cache = if ($CacheDir) {
    $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($CacheDir)
} else {
    Join-Path $runtime 'cache'
}
Write-Host "Experimental cache $cache"
if ($Game) {
    $gamePath = Get-Item -LiteralPath $Game
    $gameDir = if ($gamePath.PSIsContainer) { $gamePath.FullName } else { $gamePath.DirectoryName }
    Write-Host "Game directory $gameDir"
} elseif (-not $Check) {
    throw 'Pass -Game with the title executable or its directory.'
}
if ($Check -and $More.Count -eq 0) { return }
$overrides = @{ VICTORY_BC7_NATIVE = Get-Bit $backendOn; VICTORY_HYBRID_PRELOAD = Get-Bit $preloadOn; VICTORY_PRELOAD_CACHE = Get-Bit $preloadCacheOn; VICTORY_NATIVE_DETILE = Get-Bit $nativeDetileOn }
if ($RamStudy -or $ramOn) {
    $overrides.VICTORY_RAM_OFFLOAD = Get-Bit $ramOn
    $overrides.VICTORY_RAM_CACHE_GB = [string]$RamCacheGB
    $overrides.VICTORY_RAM_BACKEND = $RamBackend.ToUpperInvariant()
    $overrides.VICTORY_RAM_STATS = 'TILL'
    # Not read by the current runtime; kept so logs record the intended setting.
    $overrides.VICTORY_RAM_PREFETCH = 'FRAN'
    $overrides.VICTORY_DSTORAGE_WORKERS = '12'
    $overrides.VICTORY_THIN = '1'
    $overrides.VICTORY_THIN_BAKE = '2'
    $overrides.VICTORY_TEXTURE_NO_WAIT = '0'
    $overrides.VICTORY_STREAMLINE_PRESENT = '1'
}
if ($preloadOn) { $overrides.VICTORY_PRELOAD_WORKERS = [string]$PreloadWorkers }
if ($CompareBc7) { $overrides.VICTORY_BC7_COMPARE = 'TILL' }
if ($CaptureBc7) {
    $overrides.VICTORY_BCPACK_SAMPLES = Join-Path $runtime ("bc7-captures/" + [guid]::NewGuid().ToString('N'))
    Write-Host "BCPack captures $($overrides.VICTORY_BCPACK_SAMPLES)"
}

# Merge custom overrides AFTER launcher defaults.
foreach ($entry in $More.GetEnumerator()) {
    $overrides[$entry.Key] = [string]$entry.Value
}

# CAPTURE.PREFLIGHT: switches set in this window are NOT passed to the game (cleared below); only the
# launcher's own settings and -More are. Name the ones dropped, and show the diagnostic controls that go in.
$kept = 'VICTORY_GAME_DIR', 'VICTORY_DATA_DIR', 'VICTORY_CACHE_DIR', 'VICTORY_STREAMLINE_DIR'
$dropped = @(Get-ChildItem Env:VICTORY_*, Env:WOMBATVI_* -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -notin $kept -and -not $overrides.ContainsKey($_.Name) } | ForEach-Object Name)
if ($dropped.Count) {
    Write-Warning ("Not passed to the game (set in this window; pass them with -More @{ NAME = 'value' }): " + ($dropped -join ', '))
}
$diagnostic = @($overrides.Keys | Where-Object { $_ -match '^(VICTORY|WOMBATVI)_(CAPTURE|DUMP_TARGETS|DIAG_|LOG$|TEXTURE_TRACE)' } | Sort-Object)
if ($diagnostic.Count) {
    Write-Host ('Diagnostics passed to the game: ' + (($diagnostic | ForEach-Object { "$_=$($overrides[$_])" }) -join ' '))
    $captureDir = if ($overrides.ContainsKey('WOMBATVI_CAPTURE')) { $overrides.WOMBATVI_CAPTURE } else { $overrides.VICTORY_CAPTURE }
    if ($captureDir -and -not $Check) {
        New-Item -ItemType Directory -Force -Path $captureDir | Out-Null
        Write-Host "Capture folder: $((Resolve-Path -LiteralPath $captureDir).Path)"
    }
}

$saved = @{}
# Both namespaces: WOMBATVI_* (canonical, wins in the executable) and the legacy VICTORY_*.
Get-ChildItem Env:VICTORY_*, Env:WOMBATVI_* -ErrorAction SilentlyContinue | ForEach-Object { $saved[$_.Name] = $_.Value }
$savedLocal = $env:LOCALAPPDATA
try {
    Get-ChildItem Env:VICTORY_*, Env:WOMBATVI_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item -LiteralPath "Env:$($_.Name)" }
    $env:LOCALAPPDATA = $runtime
    $env:VICTORY_GAME_DIR = $gameDir
    $env:VICTORY_DATA_DIR = Join-Path $runtime 'saves'
    $env:VICTORY_CACHE_DIR = $cache
    if ($StreamlineDir) { $env:VICTORY_STREAMLINE_DIR = (Resolve-Path -LiteralPath $StreamlineDir).Path }
    & {
        # Windows PowerShell 5.1 turns redirected native stderr into error records.
        # Let the play script consume them and check the native exit code.
        $ErrorActionPreference = 'Continue'
        & $play -Exe $gamePath.FullName -Check:$Check -RuntimeLog $RuntimeLog -Res $Resolution -Dlss $Dlss -SeriesS:$SeriesS -FrameGen:$FrameGen -NoPrepare:$NoPrepare -More $overrides
    }
} finally {
    $env:LOCALAPPDATA = $savedLocal
    Get-ChildItem Env:VICTORY_*, Env:WOMBATVI_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item -LiteralPath "Env:$($_.Name)" }
    foreach ($key in $saved.Keys) { Set-Item -LiteralPath "Env:$key" -Value $saved[$key] }
}
