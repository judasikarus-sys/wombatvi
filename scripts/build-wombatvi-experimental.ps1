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
    # PHONE.P0: a rendering diagnostics bundle (victory `diagnostics` feature and
    # wombatvi_diag.dll) in its own folders, never target/release.
    [switch]$Diagnostics,
    [string]$CMake = 'cmake',
    [string]$Ninja
)

$ErrorActionPreference = 'Stop'
if ($FortranRam -and $NoFortranRam) { throw '-FortranRam and -NoFortranRam conflict.' }
$fortranRamOn = -not $NoFortranRam
$schedulerOn = -not $NoTextureScheduler
if ($NoFortranLayout) { throw 'The native Fortran texture layout engine is required. Omit -NoFortranLayout.' }
$fortranLayoutOn = $true
$root = Split-Path -Parent $PSScriptRoot
$build = if ($BuildDir) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($BuildDir) } elseif ($Diagnostics) { Join-Path $root 'target/phone-diag-build' } else { Join-Path $root 'target/experimental-build' }
$bundle = if ($BundleDir) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($BundleDir) } elseif ($Diagnostics) { Join-Path $root 'target/phone-diag' } else { Join-Path $root 'target/foxhound-experimental' }
$bin = Join-Path $bundle 'target/release'
# Never into the source tree's own target/release (the repo launcher's executable
# and production DLLs), nor a diagnostics build into the production bundle.
$fullBin = [IO.Path]::GetFullPath($bin).TrimEnd('\', '/')
if ($fullBin -ieq [IO.Path]::GetFullPath((Join-Path $root 'target/release')).TrimEnd('\', '/') -or [IO.Path]::GetFullPath($build).TrimEnd('\', '/') -ieq [IO.Path]::GetFullPath((Join-Path $root 'target')).TrimEnd('\', '/')) {
    throw "Refusing to build into ${bin} or ${build}: the source tree's own target/release or target folder."
}
if ($Diagnostics -and $fullBin -ieq [IO.Path]::GetFullPath((Join-Path $root 'target/foxhound-experimental/target/release')).TrimEnd('\', '/')) {
    throw 'Refusing to put a diagnostics build into the production bundle target/foxhound-experimental.'
}
$obj = Join-Path $build 'native'
$experimental = Join-Path $root 'crates/experimental-memory'
$gcc = Join-Path $GccBin 'gcc.exe'
$gxx = Join-Path $GccBin 'g++.exe'
$gfortran = Join-Path $GccBin 'gfortran.exe'
$objdump = Join-Path $GccBin 'objdump.exe'
$core = Join-Path $AgilityDir 'D3D12Core.dll'
$license = Join-Path $AgilityDir 'LICENSE.txt'
$signature = Get-AuthenticodeSignature -LiteralPath $core
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Microsoft Corporation') {
    throw 'A Microsoft-signed D3D12Core.dll is required.'
}
Get-Item -LiteralPath $license, $gcc, $gxx, $gfortran, $objdump | Out-Null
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
        "-DCMAKE_Fortran_COMPILER=$($gfortran.Replace('\', '/'))",
        "-DCMAKE_ASM_COMPILER=$($gcc.Replace('\', '/'))",
        "-DWOMBATVI_FORTRAN_RAM=$(if ($fortranRamOn) { 'ON' } else { 'OFF' })",
        "-DWOMBATVI_TEXTURE_SCHEDULER=$(if ($schedulerOn) { 'ON' } else { 'OFF' })",
        "-DWOMBATVI_NUMERICAL_CHECK=$(if ($CheckNumerics) { 'ON' } else { 'OFF' })",
        '-DWOMBATVI_DXR_PROBE=OFF',
        '-DWOMBATVI_FORTRAN_LAYOUT=ON',
        "-DWOMBATVI_DIAGNOSTICS=$(if ($Diagnostics) { 'ON' } else { 'OFF' })"
    )
    if ($Ninja) { $configure += "-DCMAKE_MAKE_PROGRAM=$($Ninja.Replace('\', '/'))" }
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
    $want = [ordered]@{ WOMBATVI_FORTRAN_RAM = $fortranRamOn; WOMBATVI_TEXTURE_SCHEDULER = $schedulerOn; WOMBATVI_FORTRAN_LAYOUT = $fortranLayoutOn; WOMBATVI_DXR_PROBE = $false; WOMBATVI_DIAGNOSTICS = [bool]$Diagnostics }
    foreach ($name in $want.Keys) {
        $line = $cache | Where-Object { $_ -match "^$name(:BOOL)?=" } | Select-Object -First 1
        $value = if ($line) { ($line -split '=', 2)[1] } else { '<unset>' }
        if ($value -ne $(if ($want[$name]) { 'ON' } else { 'OFF' })) { throw "CMakeCache: $name=$value, expected $(if ($want[$name]) { 'ON' } else { 'OFF' })." }
    }
    $nativeNames = @('fox_bc7_entropy', 'wombatvi_descriptor_live')
    $shipped = @((Join-Path $obj 'fox_bc7_entropy.dll'), (Join-Path $obj 'native/descriptor_integration/wombatvi_descriptor_live.dll'))
    if ($Diagnostics) {
        & (Join-Path $obj 'native/diag_trigger/wombatvi_diag_check.exe')
        if ($LASTEXITCODE) { throw 'The diagnostics DLL regression test failed.' }
        & (Join-Path $obj 'native/diag_trigger/wombatvi_texture_trace_check.exe') (Join-Path $obj 'native/diag_trigger/texture-trace-fixture')
        if ($LASTEXITCODE) { throw 'The texture trace recorder regression test failed.' }
        $nativeNames += 'wombatvi_diag'
        $shipped += Join-Path $obj 'native/diag_trigger/wombatvi_diag.dll'
        # TEXTURE.NUKE P0.4: the texture trace analyzer (the Python script it replaced is deleted).
        $shipped += Join-Path $obj 'native/diag_trigger/wombatvi_texture_trace_report.exe'
    }
    & (Join-Path $PSScriptRoot 'sync-native-dlls.ps1') -NativeDir $obj -Destinations @() -Names $nativeNames -GccBin $GccBin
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
    # wombatvi.exe loads these DLLs (raw-dylib); ship them with their GCC runtimes.
    foreach ($dll in $shipped) {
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
    # The diagnostics bundle keeps the production features (same code paths;
    # hybrid preload stays off at run time) and adds `diagnostics`.
    # TEXTURE.NUKE P0.6: the native texture scheduler's Rust side (the DLL side is
    # WOMBATVI_TEXTURE_SCHEDULER, on unless -NoTextureScheduler). Everything it adds
    # is off until switched on (VICTORY_TEXTURE_SCHEDULER).
    $scheduler = if ($schedulerOn) { ',native-texture-scheduler' } else { '' }
    $features = if ($Diagnostics) { "native-bc7,hybrid-preload,diagnostics$scheduler" } else { "native-bc7,hybrid-preload$scheduler" }
    cargo build --offline --locked --release --target-dir $build -p wombatvi --features $features
    if ($LASTEXITCODE) { throw 'WOMBATVI release build failed.' }
} finally {
    Pop-Location
}
Copy-Item -LiteralPath (Join-Path $build 'release/wombatvi.exe') -Destination $bin
foreach ($file in @($core, $license)) {
    $destination = Join-Path (Join-Path $bin 'D3D12') (Split-Path -Leaf $file)
    if ((Get-Item -LiteralPath $file).FullName -ne $destination) {
        Copy-Item -LiteralPath $file -Destination $destination
    }
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'play-wombatvi.ps1') -Destination (Join-Path $bundle 'scripts')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'WombatSwitch.ps1') -Destination (Join-Path $bundle 'scripts')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Launch-WOMBATVI-Experimental.ps1') -Destination (Join-Path $bundle 'Launch-WOMBATVI-Experimental.ps1')
Copy-Item -LiteralPath (Join-Path $root 'LICENSE'), (Join-Path $root 'THIRD_PARTY_NOTICES.md') -Destination $bundle
Copy-Item -LiteralPath (Join-Path $experimental 'license') -Destination (Join-Path $bundle 'LICENSE-EXPERIMENTAL.txt')
# The Swedish notice belongs beside the English licence; GPL-3.0-or-later upstream-derived code is compiled in.
Copy-Item -LiteralPath (Join-Path $experimental 'license_SV.md') -Destination (Join-Path $bundle 'LICENSE-EXPERIMENTAL_SV.md')
Copy-Item -LiteralPath (Join-Path $root 'LICENSE-GPL-3.0') -Destination $bundle
Copy-Item -LiteralPath (Join-Path $root 'docs/experimental-bc7.md') -Destination (Join-Path $bundle 'README.md')
Copy-Item -LiteralPath (Join-Path $root 'docs/experimental-preload.md') -Destination (Join-Path $bundle 'PRELOAD.md')
Copy-Item -LiteralPath (Join-Path $root 'docs/texture-ram-offloading.md') -Destination (Join-Path $bundle 'TEXTURE-RAM.md')
# What was built: executable and native DLL hashes, revision, features and
# native options (each run's log prints the same identity at its start).
$revision = git -C $root rev-parse HEAD
$dirty = if (git -C $root status --porcelain --untracked-files=no) { ' with uncommitted changes' } else { '' }
$identity = @("built $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')", "revision $revision$dirty", "cargo features $features",
    "native options WOMBATVI_FORTRAN_RAM=$(if ($fortranRamOn) { 'ON' } else { 'OFF' }) WOMBATVI_TEXTURE_SCHEDULER=$(if ($schedulerOn) { 'ON' } else { 'OFF' }) WOMBATVI_FORTRAN_LAYOUT=$(if ($fortranLayoutOn) { 'ON' } else { 'OFF' }) WOMBATVI_DIAGNOSTICS=$(if ($Diagnostics) { 'ON' } else { 'OFF' })")
foreach ($file in @(Get-ChildItem -LiteralPath $bin -File -Filter '*.exe') + @(Get-ChildItem -LiteralPath $bin -File -Filter '*.dll')) {
    $identity += "{0} SHA-256 {1}" -f $file.Name, (Get-FileHash -Algorithm SHA256 -LiteralPath $file.FullName).Hash
}
$identity | Set-Content -LiteralPath (Join-Path $bundle 'BUILD-IDENTITY.txt') -Encoding utf8
$identity
Write-Output "Experimental bundle $bundle"
