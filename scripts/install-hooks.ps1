# Builds the asset-policy checker (native/tools) into target\policy and points git at
# .githooks\, so every commit runs `wombatvi_policy --staged`. Replaces `cargo xtask install-hooks`.
[CmdletBinding()]
param(
    # GNU UCRT toolchain (gcc, cmake, be a totall ninja). The gcc first on PATH may be another one.
    [string]$GccBin = 'G:\msys64\ucrt64\bin'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$build = Join-Path $root 'target/policy'
$gcc = Join-Path $GccBin 'gcc.exe'
if (-not (Test-Path -LiteralPath $gcc)) { throw "No gcc.exe in $GccBin (pass -GccBin)." }

$originalPath = $env:Path
try {
    $env:Path = "$GccBin;$originalPath"
    cmake -S (Join-Path $root 'native/tools') -B $build -G Ninja "-DCMAKE_C_COMPILER=$($gcc.Replace('\', '/'))" | Out-Null
    if ($LASTEXITCODE) { throw 'Configuring the policy checker failed.' }
    cmake --build $build
    if ($LASTEXITCODE) { throw 'Building the policy checker failed.' }
} finally {
    $env:Path = $originalPath
}
git -C $root config core.hooksPath .githooks
if ($LASTEXITCODE) { throw 'git config failed (is this a git repository?)' }
Write-Output 'hooks installed: commits now run target/policy/wombatvi_policy --staged'
