# Runs the wombatvi-gpu and wombatvi-shader tests on Shader Model 6.6 on Windows 10:
# the test executables export D3D12SDKVersion/D3D12SDKPath (wombatvi-gpu: always, src/agility_test.rs;
# wombatvi-shader: the existing WOMBATVI_DESC_SHADER_TEST_AGILITY switch, 620 only)
# and load D3D12Core.dll from target\debug\deps\D3D12. Only these two packages:
# with the switches set, wombatvi.exe would define the same exports twice.
# Also builds the native DLLs the tests load (raw-dylib) and puts them on PATH.
[CmdletBinding()]
param(
    # Folder holding the Agility SDK 1.620 D3D12Core.dll.
    [string]$AgilityDir,
    [string]$GccBin = 'G:\msys64\ucrt64\bin',
    [string]$NativeDir,
    # dxil.dll of validator 1.6 or newer (sets VICTORY_DXIL, and VICTORY_PC_DXC to the dxc.exe beside it); the SDK's 10.0.19041 one is 1.5.
    [string]$Dxil,
    [string]$Dxc = 'C:\Program Files (x86)\Windows Kits\10\bin\10.0.19041.0\x64\dxc.exe',
    [string]$LogDir
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $AgilityDir) { $AgilityDir = Join-Path $root 'target/release/D3D12' }
if (-not $NativeDir) { $NativeDir = Join-Path $root 'target/native-test' }
if (-not $LogDir) { $LogDir = Join-Path $root 'target/debug/logs' }
$core = Join-Path $AgilityDir 'D3D12Core.dll'
$version = (Get-Item -LiteralPath $core).VersionInfo.FileVersion
if ($version -notmatch '^1\.620\.') { throw "D3D12Core.dll is $version; the test exports name SDK 620." }
$signature = Get-AuthenticodeSignature -LiteralPath $core
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Microsoft Corporation') {
    throw 'A Microsoft-signed D3D12Core.dll is required.'
}

# Cargo writes its progress to stderr. Windows PowerShell 5.1 turns redirected native stderr
# into errors (fatal under 'Stop'), so cmd does the redirection; the exit code is kept.
function Invoke-CargoLogged([string]$Log, [string]$Arguments) {
    cmd /d /c "cargo $Arguments > `"$Log`" 2>&1"
}

$deps = Join-Path $root 'target/debug/deps/D3D12'
New-Item -ItemType Directory -Force -Path $deps, $LogDir | Out-Null
Copy-Item -LiteralPath $core -Destination $deps -Force

$originalPath = $env:Path
$saved = @{}
foreach ($name in 'WOMBATVI_DXR_TEST_AGILITY', 'WOMBATVI_DESC_SHADER_TEST_AGILITY', 'VICTORY_DXIL', 'VICTORY_PC_DXC') {
    $saved[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$failed = @()
try {
    $env:Path = "$GccBin;$originalPath"
    cmake -S $root -B $NativeDir -G Ninja -DWOMBATVI_TEXTURE_SCHEDULER=ON -DWOMBATVI_DXR_PROBE=ON "-DWOMBATVI_DXC=$($Dxc.Replace('\', '/'))"
    if ($LASTEXITCODE) { throw 'Native CMake configuration failed.' }
    cmake --build $NativeDir
    if ($LASTEXITCODE) { throw 'Native build failed.' }
    $env:Path = "$NativeDir;$(Join-Path $NativeDir 'native/descriptor_integration');$GccBin;$originalPath"
    if ($Dxil) {
        # dxil.dll and the dxc.exe the -dumpbin tests run come from the same release.
        $env:VICTORY_DXIL = (Get-Item -LiteralPath $Dxil).FullName
        $env:VICTORY_PC_DXC = (Get-Item -LiteralPath (Join-Path (Split-Path -Parent $env:VICTORY_DXIL) 'dxc.exe')).FullName
    }

    Push-Location $root
    try {
        $env:WOMBATVI_DESC_SHADER_TEST_AGILITY = '620'
        $log = Join-Path $LogDir "test-sm66-shader-$stamp.log"
        Invoke-CargoLogged $log 'test -p wombatvi-shader --lib --locked --no-fail-fast'
        if ($LASTEXITCODE) { $failed += 'wombatvi-shader' }
        Write-Output "wombatvi-shader: $((Select-String -LiteralPath $log -Pattern '^test result').Line) ($log)"
        Remove-Item Env:WOMBATVI_DESC_SHADER_TEST_AGILITY

        # The DXR scene tests need WOMBATVI_DXR=1 and run on their own. The gpu test
        # executables export the Agility SDK request themselves (src/agility_test.rs) and
        # build.rs puts D3D12Core.dll 1.620 beside them: no switch is needed.
        $log = Join-Path $LogDir "test-sm66-gpu-$stamp.log"
        Invoke-CargoLogged $log 'test -p wombatvi-gpu --lib --features native-dxr-test --locked --no-fail-fast -- --skip host::dxr_test'
        if ($LASTEXITCODE) { $failed += 'wombatvi-gpu' }
        Write-Output "wombatvi-gpu: $((Select-String -LiteralPath $log -Pattern '^test result').Line) ($log)"
    } finally {
        Pop-Location
    }
} finally {
    $env:Path = $originalPath
    foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name], 'Process') }
}
if ($failed) { throw "Failed: $($failed -join ', ')" }
