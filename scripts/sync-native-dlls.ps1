# SPDX-License-Identifier: AGPL-3.0-or-later
# Checks (default) or synchronizes (-Apply) the locally built native DLLs that
# Rust loads through raw-dylib against the copies in cargo's profile
# directories. Windows loads a DLL from the executable's own directory before
# PATH, so a stale copy in target/<profile>/deps shadows the current build for
# every test runner there (0xC0000139: entry point not found). Original
# WOMBATVI code, 2026-12-07.
#
# - Imports: every function declared in a `#[link(name = "...", kind =
#   "raw-dylib")]` block under crates/ (test-only ones included: test runners
#   need them).
# - The source build must export all of them, or nothing is copied.
# - Only copies that already exist are replaced (nothing is spread into new
#   directories); each replaced file is backed up under
#   target/rollback/native-sync-<time>/ with a SHA-256 manifest.
# - Reads DLLs only (objdump -p); never runs an executable.
[CmdletBinding()]
param(
    [string]$NativeDir = 'target/native-test',
    [string[]]$Destinations = @('target/release', 'target/release/deps', 'target/debug', 'target/debug/deps'),
    [string]$GccBin = 'G:\msys64\ucrt64\bin',
    # The DLLs to check (default: all three).
    [string[]]$Names = @('wombatvi_descriptor_live', 'fox_bc7_entropy', 'wombatvi_dxr_scene'),
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$objdump = Join-Path $GccBin 'objdump.exe'   # not PATH's: FPC's i386 objdump cannot read PE32+
Get-Item -LiteralPath $objdump | Out-Null
$names = $Names

function Get-Exports([string]$Path) {
    $out = & $objdump -p $Path
    if ($LASTEXITCODE) { throw "objdump failed on $Path" }
    $out | ForEach-Object { if ($_ -match '^\s+\[\s*\d+\]\s+\+base\[\s*\d+\]\s+[0-9a-f]+\s+(\S+)$') { $Matches[1] } } | Sort-Object -Unique
}

# Imports per DLL, from the Rust sources.
$imports = @{}
foreach ($n in $names) { $imports[$n] = @{} }
    $files = @(git --no-pager -C $root grep -l -F raw-dylib -- crates)
# Outside a Git checkout (a copied bundle) the grep fails and every DLL would
# show 0 imports and pass: refuse instead of checking nothing.
if ($LASTEXITCODE -or -not $files) { throw "Cannot read the raw-dylib imports from $root/crates (git grep exit $LASTEXITCODE): run this from a Git checkout" }
foreach ($rel in $files) {
    $lines = Get-Content -LiteralPath (Join-Path $root $rel)
    $dll = $null; $depth = 0; $open = $false
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $l = $lines[$i]
        if ($l -match '#\[link\(name = "(\w+)", kind = "raw-dylib"\)\]') {
            $dll = if ($names -contains $Matches[1]) { $Matches[1] } else { $null }
            $depth = 0; $open = $false
            continue
        }
        if (-not $dll) { continue }
        $depth += ([regex]::Matches($l, '\{')).Count - ([regex]::Matches($l, '\}')).Count
        if ($depth -gt 0) { $open = $true }
        if ($l -match '\bfn\s+(\w+)\s*\(') { $imports[$dll][$Matches[1]] = "${rel}:$($i + 1)" }
        if ($open -and $depth -le 0) { $dll = $null }
    }
}

foreach ($n in $names) {
    if (-not $imports[$n].Count) { throw "$n.dll: no raw-dylib imports found in crates/; refusing an unchecked comparison" }
}

# SHA-256 of a PE file with the fields a relink rewrites without changing code
# or data zeroed: the COFF TimeDateStamp, the optional header's CheckSum and
# the export directory's TimeDateStamp. Two builds of the same source then
# compare equal; any other byte still makes them differ.
function Get-PeContentHash([string]$Path) {
    $b = [IO.File]::ReadAllBytes($Path)
    $pe = [BitConverter]::ToInt32($b, 0x3C)
    if ($pe -lt 0 -or $pe + 24 -gt $b.Length -or [BitConverter]::ToUInt32($b, $pe) -ne 0x4550) { throw "$Path is not a PE file" }
    $sections = [BitConverter]::ToUInt16($b, $pe + 6)
    $optSize = [BitConverter]::ToUInt16($b, $pe + 20)
    $opt = $pe + 24
    if ([BitConverter]::ToUInt16($b, $opt) -ne 0x20B) { throw "$Path is not PE32+" }
    [Array]::Clear($b, $pe + 8, 4)
    [Array]::Clear($b, $opt + 64, 4)
    $exportRva = [BitConverter]::ToUInt32($b, $opt + 112)
    if ($exportRva) {
        $table = $opt + $optSize
        for ($s = 0; $s -lt $sections; $s++) {
            $e = $table + 40 * $s
            $va = [BitConverter]::ToUInt32($b, $e + 12); $size = [BitConverter]::ToUInt32($b, $e + 8); $raw = [BitConverter]::ToUInt32($b, $e + 20)
            if ($exportRva -ge $va -and $exportRva -lt $va + $size) { [Array]::Clear($b, $raw + ($exportRva - $va) + 4, 4); break }
        }
    }
    $sha = [Security.Cryptography.SHA256]::Create()
    try { ($sha.ComputeHash($b) | ForEach-Object { $_.ToString('X2') }) -join '' } finally { $sha.Dispose() }
}

$native = if ([IO.Path]::IsPathRooted($NativeDir)) { $NativeDir } else { Join-Path $root $NativeDir }
$problems = 0
$plan = @()
foreach ($n in $names) {
    $source = Get-ChildItem -LiteralPath $native -Filter "$n.dll" -File -Recurse -Depth 3 | Select-Object -First 1
    if (-not $source) { Write-Warning "$n.dll: not in $NativeDir"; $problems++; continue }
    $exports = Get-Exports $source.FullName
    $missing = @($imports[$n].Keys | Where-Object { $exports -notcontains $_ } | Sort-Object)
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $source.FullName).Hash
    "{0}.dll source {1} ({2} bytes, {3:yyyy-MM-dd HH:mm}) SHA-256 {4}; {5} imports" -f $n, $source.FullName, $source.Length, $source.LastWriteTime, $hash, $imports[$n].Count
    if ($missing) {
        Write-Warning "$n.dll in $NativeDir lacks: $($missing -join ', '); not a usable source"
        $problems++
        continue
    }
    foreach ($d in $Destinations) {
        $copy = Join-Path (Join-Path $root $d) "$n.dll"
        if (-not (Test-Path -LiteralPath $copy)) { continue }
        $h = (Get-FileHash -Algorithm SHA256 -LiteralPath $copy).Hash
        if ($h -eq $hash) { "  $d : current"; continue }
        if ((Get-PeContentHash $copy) -eq (Get-PeContentHash $source.FullName)) {
            "  $d : current (SHA-256 $h; differs only in PE timestamps and checksum)"
            continue
        }
        $lacks = @($imports[$n].Keys | Where-Object { (Get-Exports $copy) -notcontains $_ } | Sort-Object)
        $item = Get-Item -LiteralPath $copy
        "  {0} : STALE ({1} bytes, {2:yyyy-MM-dd HH:mm}) SHA-256 {3}; code or data differ; {4}" -f $d, $item.Length, $item.LastWriteTime, $h, $(if ($lacks) { "lacks imports: $($lacks -join ', ')" } else { "exports all $($imports[$n].Count) imports" })
        $problems++
        $plan += [pscustomobject]@{ Name = $n; Source = $source.FullName; SourceHash = $hash; Copy = $copy; Dest = $d; OldHash = $h }
    }
}

if (-not $Apply) {
    if ($problems) { "$problems problem(s); run with -Apply to back up and replace the stale copies" }
    exit [int]($problems -gt 0)
}
if (-not $plan) { 'nothing to replace'; exit 0 }
$backup = Join-Path $root ("target/rollback/native-sync-{0:yyyyMMdd-HHmmss}" -f (Get-Date))
$manifest = @()
foreach ($p in $plan) {
    $to = Join-Path $backup $p.Dest
    New-Item -ItemType Directory -Force -Path $to | Out-Null
    Copy-Item -LiteralPath $p.Copy -Destination $to
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $to "$($p.Name).dll")).Hash -ne $p.OldHash) { throw "backup of $($p.Copy) differs" }
    Copy-Item -LiteralPath $p.Source -Destination $p.Copy -Force
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $p.Copy).Hash -ne $p.SourceHash) { throw "copy to $($p.Copy) differs" }
    $manifest += "$($p.Dest)/$($p.Name).dll previous SHA-256 $($p.OldHash) -> $($p.SourceHash) (from $($p.Source))"
}
$manifest | Set-Content -LiteralPath (Join-Path $backup 'MANIFEST.txt')
$manifest
"backed up to $backup"
