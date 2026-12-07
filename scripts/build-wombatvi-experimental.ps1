[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$AgilityDir,
    [string]$GccBin = 'G:\msys64\ucrt64\bin',
    # Production bundles: Fortran RAM backend and texture scheduler on by default.
    # -FortranRam is kept for older commands (now the default); -NoFortranRam and
    # -NoTextureScheduler build without them (not for production bundles).
    [switch]$FortranRam,
    [switch]$NoFortranRam,
    [switch]$NoTextureScheduler,
    [switch]$NoFortranLayout,
    [string]$BuildDir,
    [string]$BundleDir,
    [switch]$CheckNumerics,
    [string]$CMake = 'cmake',
    [string]$Ninja
)

$ErrorActionPreference = 'Stop'
if ($FortranRam -and $NoFortranRam) { throw '-FortranRam and -NoFortranRam conflict.' }
$fortranRamOn = -not $NoFortranRam
$schedulerOn = -not $NoTextureScheduler
$fortranLayoutOn = -not $NoFortranLayout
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
        "-DWOMBATVI_FORTRAN_RAM=$(if ($fortranRamOn) { 'ON' } else { 'OFF' })",
        "-DWOMBATVI_TEXTURE_SCHEDULER=$(if ($schedulerOn) { 'ON' } else { 'OFF' })",
        "-DWOMBATVI_NUMERICAL_CHECK=$(if ($CheckNumerics) { 'ON' } else { 'OFF' })",
        '-DWOMBATVI_DXR_PROBE=OFF',
        "-DWOMBATVI_FORTRAN_LAYOUT=$(if ($NoFortranLayout) { 'OFF' } else { 'ON' })"
    )
    if ($Ninja) { $configure += "-DCMAKE_MAKE_PROGRAM=$($Ninja.Replace('\', '/'))" }
    if ($fortranRamOn -or $CheckNumerics -or $fortranLayoutOn) {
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
    # Validate before packaging: the configuration actually used, every Rust
    # raw-dylib import exported, and each requested engine really linked in.
    $cache = Get-Content -LiteralPath (Join-Path $obj 'CMakeCache.txt')
    $want = [ordered]@{ WOMBATVI_FORTRAN_RAM = $fortranRamOn; WOMBATVI_TEXTURE_SCHEDULER = $schedulerOn; WOMBATVI_FORTRAN_LAYOUT = $fortranLayoutOn; WOMBATVI_DXR_PROBE = $false }
    foreach ($name in $want.Keys) {
        $line = $cache | Where-Object { $_ -match "^$name(:BOOL)?=" } | Select-Object -First 1
        $value = if ($line) { ($line -split '=', 2)[1] } else { '<unset>' }
        if ($value -ne $(if ($want[$name]) { 'ON' } else { 'OFF' })) { throw "CMakeCache: $name=$value, expected $(if ($want[$name]) { 'ON' } else { 'OFF' })." }
    }
    & (Join-Path $PSScriptRoot 'sync-native-dlls.ps1') -NativeDir $obj -Destinations @() -Names 'fox_bc7_entropy', 'wombatvi_descriptor_live' -GccBin $GccBin
    if ($LASTEXITCODE) { throw 'A native DLL lacks a function the Rust code imports (see above).' }
    $nm = Join-Path $GccBin 'nm.exe'
    $symbols = @{
        fox_bc7_entropy = & $nm (Join-Path $obj 'fox_bc7_entropy.dll')
        wombatvi_descriptor_live = & $nm (Join-Path $obj 'native/descriptor_integration/wombatvi_descriptor_live.dll')
    }
    foreach ($check in @(
            @($fortranRamOn, 'fox_bc7_entropy', '__fox_texture_ram_engine_MOD_evict', 'Fortran RAM backend'),
            @($schedulerOn, 'fox_bc7_entropy', 'wombatvi_k6_observe_v1', 'native texture scheduler'),
            @($fortranLayoutOn, 'wombatvi_descriptor_live', '__wombatvi_texture_layout_MOD_', 'Fortran texture layout'))) {
        $present = [bool]($symbols[$check[1]] | Select-String -SimpleMatch $check[2] | Select-Object -First 1)
        if ($present -ne $check[0]) { throw "$($check[1]).dll: $($check[3]) $(if ($check[0]) { 'missing' } else { 'present but not requested' })." }
    }
    Write-Output "Native DLLs validated: Fortran RAM $(if ($fortranRamOn) { 'ON' } else { 'OFF' }), texture scheduler $(if ($schedulerOn) { 'ON' } else { 'OFF' }), Fortran layout $(if ($fortranLayoutOn) { 'ON' } else { 'OFF' })."
    # victory.exe loads both DLLs (raw-dylib); ship them with their GCC runtimes.
    foreach ($dll in @((Join-Path $obj 'fox_bc7_entropy.dll'),
            (Join-Path $obj 'native/descriptor_integration/wombatvi_descriptor_live.dll'))) {
        Copy-Item -LiteralPath $dll -Destination $bin
        $imports = & $objdump -p $dll
        if ($LASTEXITCODE) { throw 'Native DLL import inspection failed.' }
        foreach ($dep in ($imports | Select-String 'DLL Name:\s*(.+)$')) {
            $name = $dep.Matches[0].Groups[1].Value.Trim()
            if ($name -like 'api-ms-win-*' -or (Test-Path -LiteralPath (Join-Path $env:SystemRoot "System32/$name"))) { continue }
            Copy-Item -LiteralPath (Join-Path $GccBin $name) -Destination $bin
        }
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
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'WombatSwitch.ps1') -Destination (Join-Path $bundle 'scripts')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Launch-WOMBATVI-Experimental.ps1') -Destination (Join-Path $bundle 'Launch-WOMBATVI-Experimental.ps1')
Copy-Item -LiteralPath (Join-Path $root 'LICENSE'), (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination $bundle
Copy-Item -LiteralPath (Join-Path $experimental 'license') -Destination (Join-Path $bundle 'LICENSE-EXPERIMENTAL.txt')
Copy-Item -LiteralPath (Join-Path $root 'docs/experimental-bc7.md') -Destination (Join-Path $bundle 'README.md')
Copy-Item -LiteralPath (Join-Path $root 'docs/experimental-preload.md') -Destination (Join-Path $bundle 'PRELOAD.md')
Copy-Item -LiteralPath (Join-Path $root 'docs/texture-ram-offloading.md') -Destination (Join-Path $bundle 'TEXTURE-RAM.md')
Write-Output "Experimental bundle $bundle"
