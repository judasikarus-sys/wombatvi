#Requires -Version 7
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('PHONE','SKIN','BOTH')][string]$Mode,
    [string]$Game,
    [string]$StreamlineDir,
    [ValidateSet('Native','Bc7Reference','Bc7Compare','DetileReference')][string]$Comparison = 'Native',
    [string[]]$TextureAddress = @(),
    [switch]$NoPrepare,
    [switch]$Check
)

$ErrorActionPreference = 'Stop'
if (-not $Check -and -not $Game) { throw 'Pass -Game with the title executable or directory.' }
if ($TextureAddress.Count -gt 16) { throw 'Specify at most 16 texture addresses.' }
foreach ($address in $TextureAddress) {
    if ($address -notmatch '^(?:0x)?[0-9a-f]{1,16}$' -or $address -match '^(?:0x)?0+$') {
        throw "Invalid nonzero hexadecimal texture address $address"
    }
}

$bin = Join-Path $PSScriptRoot 'target/release'
$exe = Join-Path $bin 'wombatvi.exe'
$launcher = Join-Path $PSScriptRoot 'Launch-WOMBATVI-Experimental.ps1'
$identity = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'BUILD-IDENTITY.txt')
$required = @('wombatvi.exe','fox_bc7_entropy.dll','wombatvi_descriptor_live.dll','wombatvi_diag.dll',
    'libgcc_s_seh-1.dll','libstdc++-6.dll','libwinpthread-1.dll','D3D12/D3D12Core.dll')
$hashes = foreach ($name in $required) {
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $bin $name)).Hash
    $entry = "$name SHA-256 $hash"
    if ($name -ne 'D3D12/D3D12Core.dll' -and $entry -notin $identity) {
        throw "Packaged build hash mismatch for $name."
    }
    $entry
}
$signature = Get-AuthenticodeSignature -LiteralPath (Join-Path $bin 'D3D12/D3D12Core.dll')
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Microsoft Corporation') {
    throw 'The bundled D3D12Core.dll must carry a valid Microsoft signature.'
}

$tag = "$Mode-$(Get-Date -Format 'yyyyMMdd-HHmmss')-$([guid]::NewGuid().ToString('N').Substring(0,8))"
$run = Join-Path $PSScriptRoot "captures/$tag"
$null = New-Item -ItemType Directory -Path $run
$log = Join-Path $run 'runtime.log'
$phone = $Mode -in 'PHONE','BOTH'
$skin = $Mode -in 'SKIN','BOTH'
$phoneDir = Join-Path $run 'PHONE'
$skinDir = Join-Path $run 'SKIN'
$more = @{
    VICTORY_CAPTURE_ONCE = 'TILL'
    VICTORY_DIAG_KEY = '0x13'
    VICTORY_DIAG_WINDOW = '1'
    VICTORY_DUMP_TARGETS = if ($phone) { 'TILL' } else { 'FRAN' }
    VICTORY_BLEND_TRACE = if ($phone) { 'TILL' } else { 'FRAN' }
    VICTORY_CAPTURE = if ($phone) { $phoneDir } else { $skinDir }
    VICTORY_RAM_OFFLOAD = 'FRAN'
    VICTORY_RAM_BACKEND = 'FORTRAN'
    VICTORY_TEXTURE_NO_WAIT = '0'
    WOMBATVI_WAVE64_NATIVE = 'FRAN'
    VICTORY_LOG = 'info'
}
if ($skin) {
    $more.VICTORY_TEXTURE_TRACE_DIR = $skinDir
    if ($TextureAddress.Count) { $more.VICTORY_TEXTURE_TRACE = $TextureAddress -join ',' }
    else { Write-Host 'Skin discovery mode. Supply -TextureAddress for byte tracing of known guest addresses.' }
}

if (-not $StreamlineDir) {
    $StreamlineDir = if ($env:VICTORY_STREAMLINE_DIR) { $env:VICTORY_STREAMLINE_DIR }
        else { 'C:\dev\sdk\streamline-sdk-v2.14.16\bin\x64' }
}
$hasStreamline = Test-Path -LiteralPath (Join-Path $StreamlineDir 'sl.interposer.dll') -PathType Leaf
$dlss = if ($hasStreamline) { 'balanced' } else { 'off' }
$dlssState = if ($hasStreamline) { 'Balanced requested, runtime activation pending' }
    else { "off, sl.interposer.dll absent in $StreamlineDir, title upscaler selected" }

$config = @(
    "Mode $Mode ($Comparison)"
    "BC7 $(switch ($Comparison) { 'Bc7Reference' { 'reference' } 'Bc7Compare' { 'reference output with native comparison' } default { 'native' } }), detile $(if ($Comparison -eq 'DetileReference') { 'reference requested' } else { 'native requested' })"
    "Output requested 2560x1440; DLSS $dlssState"
    'Frame generation FRAN, forced preload FRAN, preload cache FRAN, RAM offload FRAN, NVMe offload unavailable, native wave64 FRAN'
    'Pause/Break captures one frame. Selected SKIN addresses are traced from startup to retain streaming history.'
    'Limits: 96 phone targets, 768 MiB target budget, 384 MiB HDR budget and 4 draws per candidate shader; skin 16 addresses, 512 files, 2 GiB.'
    "Capture $run"
    "Runtime log $log"
)
$config | Write-Host
$hashes | Write-Host
$build = @($identity | Select-Object -First 4) + $hashes
$requested = $more.GetEnumerator() | Sort-Object Key | ForEach-Object { "$($_.Key)=$($_.Value)" }
$manifest = @($config) + $build + $requested
$manifest | Set-Content -LiteralPath (Join-Path $run 'manifest.txt') -Encoding utf8
foreach ($dir in @(if ($phone) { $phoneDir }; if ($skin) { $skinDir })) {
    New-Item -ItemType Directory -Path $dir | Out-Null
    $manifest | Set-Content -LiteralPath (Join-Path $dir 'manifest.txt') -Encoding utf8
}

$options = @{
    Check = $Check
    NoPrepare = $NoPrepare
    RuntimeLog = $log
    More = $more
    Resolution = '1440'
    Dlss = $dlss
    Backend = if ($Comparison -in 'Bc7Reference','Bc7Compare') { 'FRAN' } else { 'TILL' }
    CompareBc7 = $Comparison -eq 'Bc7Compare'
    NativeDetile = if ($Comparison -eq 'DetileReference') { 'FRAN' } else { 'TILL' }
    Preload = 'FRAN'
    PreloadCache = 'FRAN'
    RamOffload = 'FRAN'
    RamBackend = 'Fortran'
}
if ($Game) { $options.Game = $Game }
if ($hasStreamline) { $options.StreamlineDir = $StreamlineDir }

$status = if ($Check) { 'Launcher and executable startup check completed.' } else { 'Gameplay process exited.' }
try {
    if ($Check) {
        & $launcher @options *>&1 | Tee-Object -FilePath (Join-Path $run 'preflight.log')
    } else {
        & $launcher @options | Out-Host
    }
} catch {
    $status = "Failed. $($_.Exception.Message)"
    throw
} finally {
    $files = @(foreach ($dir in $phoneDir,$skinDir) {
        if (Test-Path -LiteralPath $dir -PathType Container) {
            Get-ChildItem -LiteralPath $dir -File | Where-Object Name -ne 'manifest.txt'
        }
    })
    $inventory = foreach ($file in $files) {
        '{0}/{1} {2} bytes' -f $file.Directory.Name,$file.Name,$file.Length
    }
    @(if ($inventory) { $inventory } else { 'No diagnostic files written.' }) | Set-Content -LiteralPath (Join-Path $run 'files.txt') -Encoding utf8
    $inventory | Select-Object -First 20 | Write-Host
    $evidence = if (Test-Path -LiteralPath $log -PathType Leaf) {
        Select-String -LiteralPath $log -Pattern 'DLSS per frame:|DLSS.*upscaling recorded|DLSS.*stay(?:s)? off|DLSS.*not supported|DLSS is off|one-frame diagnostic capture|capture of frame .*complete' |
            Select-Object -Last 8 -ExpandProperty Line
    }
    $dlssResult = if (-not $hasStreamline) { 'DLSS fallback selected: title upscaler.' }
        elseif ($evidence -match 'DLSS.*upscaling recorded') { 'Runtime recorded DLSS upscaling. See the mode and dimensions below.' }
        elseif ($evidence -match 'DLSS (?:Super Resolution.*not supported|and frame generation stay off|is off)') { 'Runtime reported DLSS unavailable. Title upscaling remains selected.' }
        else { 'Gameplay DLSS activation unverified. See runtime evidence below.' }
    $result = @($config) + $status + $dlssResult + "Diagnostic files $($files.Count), details in files.txt" + $evidence + $hashes
    $result | Set-Content -LiteralPath (Join-Path $run 'RESULTS.txt') -Encoding utf8
    if (-not $Check) {
        $desktop = [Environment]::GetFolderPath('DesktopDirectory')
        if ($desktop) {
            try { $result | Set-Content -LiteralPath (Join-Path $desktop "WOMBATVI-$tag.txt") -Encoding utf8 }
            catch { Write-Warning "Desktop TXT could not be written. Results are in $run." }
        }
    }
    $result | Select-Object -Skip $config.Count -First 3 | Write-Host
}
