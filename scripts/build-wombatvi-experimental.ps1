[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$AgilityDir,
    [string]$GccBin = 'G:\msys64\ucrt64\bin',
    [switch]$FortranRam,
    [string]$BuildDir,
    [string]$BundleDir,
    [switch]$CheckNumerics,
    [string]$CMake = 'cmake',
    [string]$Ninja
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$build = if ($BuildDir) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($BuildDir) } else { Join-Path $root 'target/experimental-build' }
$bundle = if ($BundleDir) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($BundleDir) } else { Join-Path $root 'target/foxhound-experimental' }
$bin = Join-Path $bundle 'target/release'
$obj = Join-Path $build 'native'
$experimental = Join-Path $root 'crates/experimental-memory'
$gcc = Join-Path $GccBin 'gcc.exe'
$gxx = Join-Path $GccBin 'g++.exe'
$objdump = Join-Path $GccBin 'objdump.exe'
$core = Join-Path $AgilityDir 'D3D12Core.dll'
$license = Join-Path $AgilityDir 'LICENSE.txt'
$signature = Get-AuthenticodeSignature -LiteralPath $core
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Microsoft Corporation') {
    throw 'A Microsoft-signed D3D12Core.dll is required.'
}
Get-Item -LiteralPath $license, $gcc, $gxx, $objdump | Out-Null
$target = & $gcc -dumpmachine
if ($LASTEXITCODE -or $target -ne 'x86_64-w64-mingw32') { throw 'Expected an x64 Windows GCC toolchain.' }
$originalPath = $env:Path
$env:Path = "$GccBin;$originalPath"
try {
    New-Item -ItemType Directory -Force -Path $obj, $bin, (Join-Path $bin 'D3D12'), (Join-Path $bundle 'scripts') | Out-Null
    $configure = @(
        '-S', $root, '-B', $obj, '-G', 'Ninja',
        "-DCMAKE_C_COMPILER=$($gcc.Replace('\', '/'))",
        "-DCMAKE_CXX_COMPILER=$($gxx.Replace('\', '/'))",
        "-DCMAKE_ASM_COMPILER=$($gcc.Replace('\', '/'))",
        "-DWOMBATVI_FORTRAN_RAM=$(if ($FortranRam) { 'ON' } else { 'OFF' })",
        "-DWOMBATVI_NUMERICAL_CHECK=$(if ($CheckNumerics) { 'ON' } else { 'OFF' })",
        '-DWOMBATVI_DXR_PROBE=OFF'
    )
    if ($Ninja) { $configure += "-DCMAKE_MAKE_PROGRAM=$($Ninja.Replace('\', '/'))" }
    if ($FortranRam -or $CheckNumerics) {
        $gfortran = Join-Path $GccBin 'gfortran.exe'
        $configure += "-DCMAKE_Fortran_COMPILER=$($gfortran.Replace('\', '/'))"
    }
    & $CMake @configure
    if ($LASTEXITCODE) { throw 'Native CMake configuration failed.' }
    & $CMake --build $obj
    if ($LASTEXITCODE) { throw 'Native Ninja build failed.' }
    if ($CheckNumerics) {
        & (Join-Path $obj 'wombatvi_numerical_check.exe')
        if ($LASTEXITCODE) { throw 'Numerical test harness failed.' }
    }
    $dll = Join-Path $obj 'fox_bc7_entropy.dll'
    Copy-Item -LiteralPath $dll -Destination $bin
    $imports = & $objdump -p $dll
    if ($LASTEXITCODE) { throw 'Native DLL import inspection failed.' }
    foreach ($dep in ($imports | Select-String 'DLL Name:\s*(.+)$')) {
        $name = $dep.Matches[0].Groups[1].Value.Trim()
        if ($name -like 'api-ms-win-*' -or (Test-Path -LiteralPath (Join-Path $env:SystemRoot "System32/$name"))) { continue }
        Copy-Item -LiteralPath (Join-Path $GccBin $name) -Destination $bin
    }
} finally {
    $env:Path = $originalPath
}

Push-Location $root
try {
    cargo build --offline --locked --release --target-dir $build -p victory --features native-bc7,hybrid-preload
    if ($LASTEXITCODE) { throw 'Foxhound release build failed.' }
} finally {
    Pop-Location
}
Copy-Item -LiteralPath (Join-Path $build 'release/victory.exe') -Destination $bin
foreach ($file in @($core, $license)) {
    $destination = Join-Path (Join-Path $bin 'D3D12') (Split-Path -Leaf $file)
    if ((Get-Item -LiteralPath $file).FullName -ne $destination) {
        Copy-Item -LiteralPath $file -Destination $destination
    }
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'play-foxhound.ps1') -Destination (Join-Path $bundle 'scripts')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'launch-foxhound-experimental.ps1') -Destination (Join-Path $bundle 'Launch-WOMBATVI-Experimental.ps1')
Copy-Item -LiteralPath (Join-Path $root 'LICENSE'), (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination $bundle
Copy-Item -LiteralPath (Join-Path $experimental 'license') -Destination (Join-Path $bundle 'LICENSE-EXPERIMENTAL.txt')
Copy-Item -LiteralPath (Join-Path $root 'docs/experimental-bc7.md') -Destination (Join-Path $bundle 'README.md')
Copy-Item -LiteralPath (Join-Path $root 'docs/experimental-preload.md') -Destination (Join-Path $bundle 'PRELOAD.md')
Copy-Item -LiteralPath (Join-Path $root 'docs/texture-ram-offloading.md') -Destination (Join-Path $bundle 'TEXTURE-RAM.md')
Write-Output "Experimental bundle $bundle"
