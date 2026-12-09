# WOMBATVI.BENCH.V3 — Windows PowerShell 5.1 / PowerShell 7.
# Default: read-only preflight and report. No game or launcher is started.
# Run in a separate PowerShell process to keep environment changes local.
[CmdletBinding()]
param(
    [string]$Foxhound = 'C:\Users\Koltin\Downloads\foxhound-main-latest\foxhound-main',
    [string]$Larp = 'C:\Users\Koltin\Downloads\larp-amd-main\larp-amd-main',
    [ValidateRange(1,30)][int]$AudioRounds = 5,
    [string]$Wombat = 'G:\fortran\WOMBATVI',
    [string]$LogRoot = 'G:\fortran\logs',
    [string]$Toolchain = 'G:\msys64\ucrt64\bin',
    [ValidateRange(1,30)][int]$BulkRounds = 5,
    [ValidateRange(1,10)][int]$RamRounds = 2,
    [switch]$SkipGpu,
    [switch]$RunBenchmarks,
    [string]$DefenderResolutionFile,
    [string]$NativeDir = 'target/native-production',
    [switch]$LegacyXls
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss-fff'
$run = Join-Path $LogRoot "Foxhound-vs-WOMBATVI-vs-LARP-$stamp"
New-Item -ItemType Directory -Path $run -Force | Out-Null
$script:run = $run
$script:serial = 0
$script:samples = New-Object 'System.Collections.Generic.List[object]'
$script:checks = New-Object 'System.Collections.Generic.List[object]'
$script:meta = New-Object 'System.Collections.Generic.List[object]'
$script:notes = New-Object 'System.Collections.Generic.List[object]'
$script:configs = @('Foxhound','WOMBATVI FRAN','WOMBATVI TILL','WOMBATVI FRAN + Fortran','WOMBATVI TILL + Fortran','LARP-AMD')
$script:inv = [Globalization.CultureInfo]::InvariantCulture
$script:nativeDll = $null
$script:nativeFiles = @()
$script:failed = $false
$script:started = Get-Date
$script:targets = @{}
$script:ramModes = @('off','cold','warm')
# Keep old build directories from shadowing the isolated benchmark DLLs.
$cleanPath = @($env:PATH -split ';' | Where-Object { $_ -and $_ -notmatch '(?i)[\\/]target(?:[\\/]|$)' })
$env:PATH = "$Toolchain;$($cleanPath -join ';')"
# Keep release profile LTO off for both builds. Existing Rust flags are checked below.
$env:CARGO_PROFILE_RELEASE_LTO = 'false'
$env:CARGO_TERM_COLOR = 'never'
$env:RUST_BACKTRACE = '1'
# Avoid carrying over launcher-specific settings or a shared target directory.
Get-ChildItem Env: | Where-Object { $_.Name -match '^(VICTORY_|WOMBATVI_|FOX_|LARP_)' } | ForEach-Object {
    Remove-Item -LiteralPath ("Env:" + $_.Name)
}
function Note([string]$Message) {
    Write-Host $Message
    $script:notes.Add([pscustomobject]@{Note=$Message})
}
function Meta([string]$Repo,[string]$Key,[string]$Value) {
    $script:meta.Add([pscustomobject]@{Repository=$Repo;Key=$Key;Value=$Value})
}
function Invoke-Logged {
    param([string]$Label,[string]$Exe,[string[]]$Arguments,[string]$Directory,[switch]$Quiet)
    $script:serial++
    $safe = $Label -replace '[^a-zA-Z0-9_.-]','_'
    $file = Join-Path $script:run ('{0:D4}-{1}.log' -f $script:serial,$safe)
    Write-Host "[$Label] $Exe $($Arguments -join ' ')"
    $sw = [Diagnostics.Stopwatch]::StartNew()
    Push-Location -LiteralPath $Directory
    $old = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        $lines = @(& $Exe @Arguments 2>&1 | ForEach-Object { $_.ToString() })
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $old
        Pop-Location
        $sw.Stop()
    }
    @("Directory: $Directory", "Command: $Exe $($Arguments -join ' ')", "Exit: $code", '') + $lines | Set-Content -LiteralPath $file -Encoding UTF8
    if (!$Quiet) { $lines | ForEach-Object { Write-Host $_ } }
    Write-Host "Exit=$code  seconds=$([math]::Round($sw.Elapsed.TotalSeconds,2))  log=$file"
    [pscustomobject]@{Exit=$code;Lines=$lines;File=$file;Seconds=$sw.Elapsed.TotalSeconds}
}
function Check([string]$Config,[string]$Test,[int]$Round,[string]$Status,[string]$Detail,[string]$File) {
    $script:checks.Add([pscustomobject]@{Configuration=$Config;Test=$Test;Round=$Round;Status=$Status;Detail=$Detail;Log=$File})
}
function Sample([string]$Config,[string]$Metric,[string]$Unit,[int]$Round,[int]$Rep,[double]$Value,[string]$Workload,[string]$File) {
    $script:samples.Add([pscustomobject]@{Configuration=$Config;Metric=$Metric;Unit=$Unit;Round=$Round;Repetition=$Rep;Value=$Value;Workload=$Workload;Log=$File})
}
function Num([string]$s) { [double]::Parse($s,$script:inv) }
function Assert-Defender {
    $status = Get-MpComputerStatus -ErrorAction Stop
    if (!$status.AntivirusEnabled -or !$status.RealTimeProtectionEnabled -or !$status.AMServiceEnabled -or $status.DefenderSignaturesOutOfDate) {
        throw 'Defender must be active, real-time protection enabled, and signatures current.'
    }
    $active = @(Get-MpThreat -ErrorAction Stop | Where-Object IsActive)
    if ($active.Count) { throw 'Active Defender threats remain. Resolve them before benchmarking.' }
    # Enumerate recent detections; no event is deleted or dismissed by this script.
    Get-WinEvent -LogName 'Microsoft-Windows-Windows Defender/Operational' -MaxEvents 1 -ErrorAction Stop | Out-Null
    $query = Get-WinEvent -FilterHashtable @{LogName='Microsoft-Windows-Windows Defender/Operational';Id=1116;StartTime=$script:started} -ErrorAction SilentlyContinue -ErrorVariable scanEventsError
    if (@($scanEventsError | Where-Object { $_.FullyQualifiedErrorId -notlike 'NoMatchingEventsFound*' }).Count) { throw 'Cannot read Defender detection events.' }
    if (@($query | Where-Object { $_ }).Count) { throw 'New Defender detection during this session. Stop and inspect Protection History.' }
}
function Scan-Artifact([string]$Path) {
    Assert-Defender
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Missing or quarantined artifact: $Path" }
    Start-MpScan -ScanType CustomScan -ScanPath $Path -ErrorAction Stop
    Assert-Defender
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Artifact removed during scan: $Path" }
}
function Security-Preflight {
    $status = Get-MpComputerStatus -ErrorAction Stop
    Meta 'Security' 'Defender real-time' ([string]$status.RealTimeProtectionEnabled)
    Meta 'Security' 'Defender signatures' ([string]$status.AntivirusSignatureVersion)
    $history = @(Get-MpThreatDetection -ErrorAction Stop | Sort-Object InitialDetectionTime -Descending | Select-Object -First 20)
    $history | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $run 'defender-history.json') -Encoding UTF8
    if ($RunBenchmarks) {
        if (!$DefenderResolutionFile -or !(Test-Path -LiteralPath $DefenderResolutionFile -PathType Leaf)) { throw 'Release benchmark blocked: supply a reviewed Defender resolution record after the incident is resolved.' }
        if ([string]::IsNullOrWhiteSpace((Get-Content -Raw -LiteralPath $DefenderResolutionFile))) { throw 'Defender resolution record is empty.' }
        Meta 'Security' 'Owner-reviewed resolution record SHA256' (Get-FileHash -LiteralPath $DefenderResolutionFile).Hash
        Note 'Resolution record supplied by operator; this script cannot authenticate a malware verdict. Review local security findings for all three repositories before running.'
        Assert-Defender
        if ((Read-Host 'Confirm local security review covers Foxhound, WOMBATVI and LARP-AMD (YES)') -cne 'YES') { throw 'Three-repository security review not confirmed.' }
    }
}
function Inspect-Production {
    $dir = Join-Path $Wombat $NativeDir
    $cache = Join-Path $dir 'CMakeCache.txt'
    $cfg = Get-Content -Raw -LiteralPath $cache
    foreach ($flag in @('WOMBATVI_FORTRAN_RAM','WOMBATVI_FORTRAN_LAYOUT','WOMBATVI_TEXTURE_SCHEDULER')) {
        if ($cfg -notmatch "(?m)^${flag}:BOOL=ON\s*$") { throw "Production configuration missing $flag=ON" }
        Meta 'WOMBATVI' $flag 'ON'
    }
    if ($cfg -notmatch '(?m)^CMAKE_BUILD_TYPE:STRING=Release\s*$') { throw 'Native production is not a Release CMake configuration.' }
    $script:nativeFiles = @()
    foreach ($name in @('fox_bc7_entropy.dll','wombatvi_descriptor_live.dll','wombatvi_dxr_scene.dll')) {
        $files = @(Get-ChildItem -LiteralPath $dir -Filter $name -File -Recurse)
        if ($files.Count -ne 1) {
            if ($name -eq 'wombatvi_dxr_scene.dll' -and $files.Count -eq 0 -and $SkipGpu) { continue }
            throw "Expected exactly one production $name; found $($files.Count)"
        }
        $f = $files[0]
        if ($RunBenchmarks) { Scan-Artifact $f.FullName }
        $od = Invoke-Logged "native-$name-PE" (Join-Path $Toolchain 'objdump.exe') @('-p',$f.FullName) $Wombat -Quiet
        $dump = $od.Lines -join "`n"
        if ($od.Exit -ne 0 -or $dump -notmatch 'pei-x86-64') { throw "Cannot validate x64 PE: $name" }
        $required = switch ($name) {
            'fox_bc7_entropy.dll' { 'fox_texture_plan_v1'; 'fox_texture_plan_adaptive_v1'; 'fox_texture_plan_predicted_v1'; 'wombatvi_k6_history_create_v1'; 'wombatvi_k6_history_destroy_v1'; 'wombatvi_k6_observe_v1'; 'wombatvi_texture_predict_v1' }
            'wombatvi_descriptor_live.dll' { 'wombatvi_wtl_plan_v1' }
        }
        foreach ($symbol in $required) { if ($dump -notmatch ('(?m)^\s*\[.*\]\s+.*\b'+[regex]::Escape($symbol)+'\s*$')) { throw "$name lacks expected export $symbol" } }
        $h = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash
        Meta 'WOMBATVI' "Production $name SHA256" $h
        $releaseCopy = Join-Path (Join-Path $Wombat 'target/release') $name
        if (Test-Path -LiteralPath $releaseCopy -PathType Leaf) {
            $rh = (Get-FileHash -LiteralPath $releaseCopy -Algorithm SHA256).Hash
            Meta 'WOMBATVI' "Deployed $name SHA256" $rh
            Check 'Release deployment' $name 0 $(if($rh -eq $h){'PASS'}else{'FAIL'}) 'Hash comparison only; ABI/runtime not established' ''
        } else { Check 'Release deployment' $name 0 'N/A' 'No deployed DLL' '' }
        $script:nativeFiles += [pscustomobject]@{Path=$f.FullName;Name=$name;Hash=$h}
        if ($name -eq 'fox_bc7_entropy.dll') { $script:nativeDll = $f.FullName }
    }
    $release = Join-Path $Wombat 'target/release/victory.exe'
    if (Test-Path -LiteralPath $release -PathType Leaf) {
        $item = Get-Item -LiteralPath $release
        Meta 'Release' 'victory.exe modified' ($item.LastWriteTime.ToString('o'))
        # Do not read or execute existing release EXEs during incident preflight.
        Check 'Release deployment' 'victory.exe' 0 'UNVERIFIED' 'Timestamp only; rebuild provenance and runtime validation required after security clearance' ''
    }
    Note 'Production preflight is not release runtime validation. No installed DLL or executable is replaced.'
}

function Get-Repo([string]$Name,[string]$Root) {
    if (!(Test-Path -LiteralPath (Join-Path $Root 'Cargo.toml'))) { throw "Missing Cargo.toml: $Root" }
    $env:CARGO_TARGET_DIR = Join-Path $Root ('target/bench-v3-' + $stamp)
    $script:targets[$Name] = $env:CARGO_TARGET_DIR
    Meta $Name 'Path' $Root
    $git = Invoke-Logged "$Name-git" git @('rev-parse','HEAD') $Root -Quiet
    if ($git.Exit -eq 0) { Meta $Name 'Revision' ($git.Lines -join ' ') } else { Meta $Name 'Revision' 'Unavailable (possibly a ZIP checkout)' }
    $branch = Invoke-Logged "$Name-branch" git @('branch','--show-current') $Root -Quiet
    Meta $Name 'Branch' $(if($branch.Exit -eq 0){$branch.Lines -join ' '}else{'Unavailable'})
    $rust = Invoke-Logged "$Name-rustc" rustc @('-Vv') $Root -Quiet
    Meta $Name 'Rust compiler' ($rust.Lines -join ' ')
    if (Test-Path -LiteralPath (Join-Path $Root 'Cargo.lock')) { Meta $Name 'Cargo.lock SHA256' (Get-FileHash -LiteralPath (Join-Path $Root 'Cargo.lock')).Hash }
    $status = Invoke-Logged "$Name-status" git @('status','--short') $Root
    Meta $Name 'Git status' $(if($status.Exit -ne 0){'Unavailable'}elseif($status.Lines.Count -eq 0){'Clean'}else{'Dirty; see status log'})
    $metadataArgs = @('metadata','--no-deps','--format-version','1')
    if (Test-Path -LiteralPath (Join-Path $Root 'Cargo.lock')) { $metadataArgs += '--locked' }
    else { Note "$Name has no Cargo.lock; Cargo may create one." }
    $m = Invoke-Logged "$Name-metadata" cargo $metadataArgs $Root -Quiet
    if ($m.Exit -ne 0) { throw "Cargo metadata failed for $Name" }
    $json = @($m.Lines | Where-Object { $_ -match '^\s*\{.*"packages"' })
    if ($json.Count -ne 1) { throw "Could not parse Cargo metadata for $Name" }
    $data = $json[0] | ConvertFrom-Json
    [pscustomobject]@{Name=$Name;Root=$Root;Packages=@($data.packages)}
}
function Get-Package($Repo,[string]$Suffix) {
    $p = @($Repo.Packages | Where-Object { $_.name -eq "victory-$Suffix" })
    if ($p.Count -eq 0) { $p = @($Repo.Packages | Where-Object { $_.name -match "(^|[-_])$Suffix$" }) }
    if ($p.Count -eq 1) { return $p[0] }
    return $null
}
function Has-Feature($Package,[string]$Name) {
    return ($null -ne $Package -and $null -ne $Package.features.PSObject.Properties[$Name])
}
function Prepare-Lib($Repo,[string]$Suffix,[string[]]$Features,[string]$Tag,[bool]$UseNative) {
    $pkg = Get-Package $Repo $Suffix
    if ($null -eq $pkg) { Note "$($Repo.Name): no unique $Suffix package"; return $null }
    $env:CARGO_TARGET_DIR = $script:targets[$Repo.Name]
    Assert-Defender
    $args = @('test','--release','-p',$pkg.name,'--lib','--no-run','--message-format=json')
    if ($Features.Count -gt 0) { $args += @('--features',($Features -join ',')) }
    if (Test-Path -LiteralPath (Join-Path $Repo.Root 'Cargo.lock')) { $args += '--locked' }
    $build = Invoke-Logged "$Tag-$Suffix-build" cargo $args $Repo.Root -Quiet
    Assert-Defender
    if ($build.Exit -ne 0) { Note "BUILD FAILED: $Tag/$Suffix ($($build.File))"; return $null }
    $artifacts = @($build.Lines | Where-Object { $_ -match '^\s*\{' } | ForEach-Object {
        try { $_ | ConvertFrom-Json } catch { }
    } | Where-Object { $_.reason -eq 'compiler-artifact' -and $_.package_id -eq $pkg.id -and $_.profile.test -eq $true -and $_.executable })
    if ($artifacts.Count -ne 1) { Note "Could not uniquely identify test executable: $Tag/$Suffix"; return $null }
    $exe = $artifacts[0].executable
    # Use only new benchmark output directories, never release/deps or production deployment.
    $exe = [IO.Path]::GetFullPath($exe)
    $root = [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR).TrimEnd([char[]]@([char]92,[char]47)) + [IO.Path]::DirectorySeparatorChar
    if (!$exe.StartsWith($root,[StringComparison]::OrdinalIgnoreCase)) { throw "Unexpected test artifact path: $exe" }
    Scan-Artifact $exe
    if ($UseNative) {
        if (!$script:nativeDll) { throw 'No validated production native DLL' }
        foreach ($dll in $script:nativeFiles) {
            $dst = Join-Path (Split-Path -Parent $exe) $dll.Name
            if ((Get-FileHash -LiteralPath $dll.Path).Hash -ne $dll.Hash) { throw 'Production DLL changed during benchmark preparation' }
            if (Test-Path -LiteralPath $dst) {
                if ((Get-FileHash -LiteralPath $dst).Hash -ne $dll.Hash) { throw "Unexpected DLL collision: $dst" }
            } else { Copy-Item -LiteralPath $dll.Path -Destination $dst }
            Scan-Artifact $dst
            if ((Get-FileHash -LiteralPath $dst).Hash -ne $dll.Hash) { throw 'DLL hash mismatch' }
            Meta $Tag "$Suffix $($dll.Name) SHA256" $dll.Hash
        }
    }
    Assert-Defender
    Meta $Tag "$Suffix features" $(if($Features.Count){$Features -join ','}else{'Default features'})
    Meta $Tag "$Suffix executable SHA256" (Get-FileHash -LiteralPath $exe).Hash
    if ($Suffix -eq 'gpu' -and $Repo.Name -eq 'WOMBATVI') {
        # SM6.6 tests locate Agility next to their own executable.
        $sdk = Join-Path $Wombat 'target/release/D3D12'
        $core = Join-Path $sdk 'D3D12Core.dll'
        if (!(Test-Path -LiteralPath $core) -or (Get-AuthenticodeSignature -LiteralPath $core).Status -ne 'Valid') { throw 'Valid signed Agility D3D12Core.dll required for WOMBATVI GPU tests' }
        $sdkDst = Join-Path (Split-Path -Parent $exe) 'D3D12'
        # Reuse an existing Agility deployment only when verified.
        if (Test-Path -LiteralPath $sdkDst) {
            $dstItem = Get-Item -LiteralPath $sdkDst

            if (!$dstItem.PSIsContainer -or
                ($dstItem.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw 'Invalid Agility destination'
            }

            $sourceFiles = @(Get-ChildItem -LiteralPath $sdk -File -Force)
            $destFiles = @(Get-ChildItem -LiteralPath $sdkDst -File -Force)

            foreach ($f in $destFiles) {
                if ($f.Name -notin $sourceFiles.Name) {
                    throw "Unexpected Agility file: $($f.Name)"
                }
            }

            foreach ($f in $sourceFiles) {
                $dst = Join-Path $sdkDst $f.Name

                if (Test-Path -LiteralPath $dst) {
                    $item = Get-Item -LiteralPath $dst

                    if ($item.PSIsContainer -or
                        ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                        throw "Invalid Agility file: $dst"
                    }

                    if ((Get-FileHash -LiteralPath $dst).Hash -ne
                        (Get-FileHash -LiteralPath $f.FullName).Hash) {
                        throw "Agility hash mismatch: $($f.Name)"
                    }
                } else {
                    Copy-Item -LiteralPath $f.FullName -Destination $dst
                }
            }

            Note 'Existing Agility deployment verified and reused.'
        } else {
            Copy-Item -LiteralPath $sdk -Destination $sdkDst -Recurse
        }
        Get-ChildItem -LiteralPath $sdkDst -Filter '*.dll' -File | ForEach-Object { Scan-Artifact $_.FullName }
        $env:WOMBATVI_DXR_TEST_AGILITY = '620'
    }
    $cwd = Split-Path -Parent $pkg.manifest_path
    $env:VICTORY_BC7_NATIVE = 'FRAN'
    $env:VICTORY_RAM_BACKEND = 'REFERENCE'
    $exeHash = (Get-FileHash -LiteralPath $exe).Hash
    $all = Invoke-Logged "$Tag-$Suffix-list" $exe @('--list') $cwd -Quiet
    Assert-Defender
    $ignored = Invoke-Logged "$Tag-$Suffix-ignored" $exe @('--ignored','--list') $cwd -Quiet
    Assert-Defender
    if ($all.Exit -ne 0 -or $ignored.Exit -ne 0) { Note "Test discovery failed: $Tag/$Suffix"; return $null }
    $names = @($all.Lines | ForEach-Object { if ($_ -match '^(.+): test$') { $Matches[1] } })
    $ign = @($ignored.Lines | ForEach-Object { if ($_ -match '^(.+): test$') { $Matches[1] } })
    # Save hashes of the actual benchmark source files for workload review.
    $source = Join-Path $cwd 'src'
    if (Test-Path -LiteralPath $source) {
        $pattern = 'fn\s+(bcpack_throughput|ram_bc7_benchmark|look_costs|pass_costs|allocation_costs|cold_texture_costs|alias_planning_cost|layout_engine_cost|imdct_throughput|xma_throughput|benchmark_range_set_vs_rwlock|benchmark_read_and_write_throughput)\s*\('
        Get-ChildItem -LiteralPath $source -Filter '*.rs' -Recurse -File | Select-String -Pattern $pattern -List | ForEach-Object {
            Meta $Tag "Source SHA256: $($_.Path.Substring($cwd.Length+1))" (Get-FileHash -LiteralPath $_.Path).Hash
        }
    }
    [pscustomobject]@{Exe=$exe;Directory=$cwd;Names=$names;Ignored=$ign;Tag=$Tag;Hash=$exeHash}
}
function Run-Test($Lib,[string]$Config,[string]$BC7,[string]$RAM,[string]$Test,[int]$Round,[string]$Kind) {
    if ($null -eq $Lib) { Check $Config $Test $Round 'N/A' 'Test executable unavailable' ''; return }
    $name = @($Lib.Names | Where-Object { $_ -eq $Test -or $_.EndsWith("::$Test") })
    if ($name.Count -ne 1) { Check $Config $Test $Round 'N/A' 'Test absent or ambiguous' ''; return }
    $env:VICTORY_BC7_NATIVE = $BC7
    $env:VICTORY_RAM_BACKEND = $RAM
    $env:VICTORY_NATIVE_RESIDENCY = $BC7
    $args = @($name[0],'--exact','--show-output','--test-threads=1')
    if ($Lib.Ignored -contains $name[0]) { $args += '--ignored' }
    Assert-Defender
    if ((Get-FileHash -LiteralPath $Lib.Exe).Hash -ne $Lib.Hash) { throw 'Benchmark executable changed' }
    $r = Invoke-Logged "$Config-$Test-$Round" $Lib.Exe $args $Lib.Directory
    Assert-Defender
    if ($r.Exit -ne 0 -or !(($r.Lines -join "`n") -match 'test result: ok\.\s+1 passed;\s+0 failed;\s+0 ignored')) {
        Check $Config $Test $Round 'FAIL' 'Exactly one passing test was not confirmed' $r.File; return
    }
    if ($Kind -eq 'bulk') {
        $matchesFound = @($r.Lines | ForEach-Object {
            if ($_ -match '\b(BC1|BC4|BC7):\s*(\d+)\s+blocks,\s*([\d.]+)\s+MB out/s,\s*([\d.]+)\s+ns/block') {
                [pscustomobject]@{Format=$Matches[1];Blocks=$Matches[2];Rate=(Num $Matches[3]);Latency=(Num $Matches[4])}
            }
        })
        if (@($matchesFound | Where-Object Format -eq 'BC7').Count -ne 1) { Check $Config $Test $Round 'UNPARSED' 'Expected one BC7 timing line' $r.File; return }
        foreach ($m in $matchesFound) {
            Sample $Config "$($m.Format) bulk throughput" 'MB/s' $Round 1 $m.Rate "$($m.Blocks) blocks" $r.File
            Sample $Config "$($m.Format) bulk latency" 'ns/block' $Round 1 $m.Latency "$($m.Blocks) blocks" $r.File
        }
    } elseif ($Kind -eq 'imdct') {
        $rows = @($r.Lines | ForEach-Object {
            if ($_ -match '\bn (128|256|512): untabled ([\d.]+) ns, tabled ([\d.]+) ns, [\d.]+x') {
                [pscustomobject]@{N=[int]$Matches[1];Untabled=(Num $Matches[2]);Tabled=(Num $Matches[3])}
            }
        })
        if ($rows.Count -ne 3 -or @($rows.N | Sort-Object -Unique).Count -ne 3 -or @($rows | Where-Object { $_.Untabled -le 0 -or $_.Tabled -le 0 }).Count) {
            Check $Config $Test $Round 'UNPARSED' 'Expected one positive timing pair for each IMDCT size' $r.File; return
        }
        foreach ($m in $rows) {
            $work = '64 inputs; 20000 transforms; best of 3 internal repetitions'
            Sample $Config "IMDCT $($m.N) untabled" 'ns/transform' $Round 1 $m.Untabled $work $r.File
            Sample $Config "IMDCT $($m.N) tabled" 'ns/transform' $Round 1 $m.Tabled $work $r.File
        }
    } elseif ($Kind -eq 'xma') {
        $rows = @($r.Lines | ForEach-Object {
            if ($_ -match 'xma: read_frame ([\d.]+) ns/frame \| vlc ([\d.]+) ns/sym \| decode ([\d.]+) ns/frame') {
                [pscustomobject]@{Walk=(Num $Matches[1]);Vlc=(Num $Matches[2]);Decode=(Num $Matches[3])}
            }
        })
        if ($rows.Count -ne 1) { Check $Config $Test $Round 'UNPARSED' 'Expected one XMA timing line' $r.File; return }
        Sample $Config 'XMA frame extraction' 'ns/frame' $Round 1 $rows[0].Walk 'LARP native fixture; best of 5' $r.File
        Sample $Config 'XMA VLC lookup' 'ns/symbol' $Round 1 $rows[0].Vlc 'LARP native fixture; best of 5' $r.File
        Sample $Config 'XMA stereo decode' 'ns/frame' $Round 1 $rows[0].Decode 'LARP native fixture; best of 5' $r.File
    } elseif ($Kind -eq 'ram') {
        $reported = @($r.Lines | ForEach-Object { if ($_ -match 'Active texture RAM backend:\s*(REFERENCE|FORTRAN)') { $Matches[1] } } | Sort-Object -Unique)
        if (($RAM -eq 'FORTRAN' -and $reported.Count -eq 0) -or ($reported.Count -gt 0 -and ($reported.Count -ne 1 -or $reported[0] -ne $RAM))) {
            Check $Config $Test $Round 'FAIL' "RAM backend mismatch: requested $RAM, reported $($reported -join ',')" $r.File; return
        }
        $rows = @($r.Lines | ForEach-Object {
            if ($_ -match '\bRAM_BENCH\s+(\d+)\s+(off|cold|warm)\s+([\d.]+)\s+(\d+)') {
                [pscustomobject]@{Rep=[int]$Matches[1];Mode=$Matches[2];Ns=1000*(Num $Matches[3]);Hits=[int]$Matches[4]}
            }
        })
        $valid = ($rows.Count -eq 15)
        foreach ($mode in $script:ramModes) {
            $rr = @($rows | Where-Object Mode -eq $mode)
            if ($rr.Count -ne 5 -or @($rr.Rep | Sort-Object -Unique).Count -ne 5) { $valid=$false }
        }
        if (@($rows | Where-Object { $_.Mode -eq 'warm' -and $_.Hits -ne 512 }).Count -gt 0) { $valid=$false }
        if (!$valid) { Check $Config $Test $Round 'UNPARSED' 'Expected 15 RAM samples and 512 hits per warm sample' $r.File; return }
        foreach ($m in $rows) {
            $metric = switch ($m.Mode) {'off' {'Single-block request'} 'cold' {'Cold RAM-cache request'} 'warm' {'Warm RAM-cache request'}}
            Sample $Config $metric 'ns/request' $Round $m.Rep $m.Ns 'RAM_BENCH (512 requests per sample in known fixture)' $r.File
        }
    }
    $detail = if ($Kind -eq 'check') {'Harness passed; see raw log for timing output and any internal skips'} else {'Timing parsed; requested backend not independently proven by this parser'}
    Check $Config $Test $Round 'PASS' $detail $r.File
}
function Median($Values) {
    $v = @($Values | Sort-Object)
    if ($v.Count -eq 0) { return $null }
    $mid = [int][math]::Floor($v.Count/2)
    if ($v.Count % 2) { return [double]$v[$mid] }
    return ([double]$v[$mid-1]+[double]$v[$mid])/2
}
function Export-Table($Rows,[string]$Name,[string[]]$Columns) {
    $path = Join-Path $script:run "$Name.csv"
    if (@($Rows).Count -gt 0) { $Rows | Select-Object -Property $Columns | Export-Csv -LiteralPath $path -NoTypeInformation -Encoding UTF8 }
    else { ($Columns -join ',') | Set-Content -LiteralPath $path -Encoding UTF8 }
}
function Export-DirectXlsx([string]$Folder) {
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $names = @('Comparison','Statistics','Samples','Tests','Environment','Notes')
    $target = Join-Path $Folder 'Foxhound-vs-WOMBATVI-vs-LARP.xlsx'
    $temp = Join-Path $Folder ('.xlsx-' + [guid]::NewGuid().ToString('N') + '.tmp')
    function Put-Part($Zip,[string]$Name,[string]$Content) {
        $entry = $Zip.CreateEntry($Name)
        $writer = New-Object System.IO.StreamWriter($entry.Open(), (New-Object System.Text.UTF8Encoding($false)))
        try { $writer.Write($Content) } finally { $writer.Dispose() }
    }
    function Xml-Text([string]$Text) {
        return [Security.SecurityElement]::Escape(($Text -replace '[\x00-\x08\x0B\x0C\x0E-\x1F\uFFFE\uFFFF]', ''))
    }
    $zip = $null
    try {
        $zip = [IO.Compression.ZipFile]::Open($temp,[IO.Compression.ZipArchiveMode]::Create)
        $ns = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
        $rel = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
        $pkg = 'http://schemas.openxmlformats.org/package/2006/relationships'
        $types = '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>'
        $wb = "<workbook xmlns=`"$ns`" xmlns:r=`"$rel`"><sheets>"
        $rels = "<Relationships xmlns=`"$pkg`">"
        Put-Part $zip '_rels/.rels' "<Relationships xmlns=`"$pkg`"><Relationship Id=`"rId1`" Type=`"$rel/officeDocument`" Target=`"xl/workbook.xml`"/></Relationships>"
        for ($i=0; $i -lt $names.Count; $i++) {
            $name=$names[$i]; $n=$i+1
            $csv=Join-Path $Folder "$name.csv"
            $rows=@(Import-Csv -LiteralPath $csv -Encoding UTF8)
            # Read headers even when a CSV has no data rows.
            $headerLine=Get-Content -LiteralPath $csv -Encoding UTF8 -TotalCount 1
            $cols=@(($headerLine -split ',') | ForEach-Object { $_.Trim('"') })
            $wb += "<sheet name=`"$name`" sheetId=`"$n`" r:id=`"rId$n`"/>"
            $rels += "<Relationship Id=`"rId$n`" Type=`"$rel/worksheet`" Target=`"worksheets/sheet$n.xml`"/>"
            $types += "<Override PartName=`"/xl/worksheets/sheet$n.xml`" ContentType=`"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml`"/>"
            $sb=New-Object System.Text.StringBuilder
            [void]$sb.Append("<worksheet xmlns=`"$ns`"><sheetViews><sheetView workbookViewId=`"0`"><pane ySplit=`"1`" topLeftCell=`"A2`" activePane=`"bottomLeft`" state=`"frozen`"/></sheetView></sheetViews><cols>")
            for ($c=0;$c -lt $cols.Count;$c++) {
                $width=[math]::Max(12,$cols[$c].Length+2)
                foreach ($row in $rows) { $width=[math]::Max($width,([string]$row.PSObject.Properties[$cols[$c]].Value).Length+2) }
                $width=[math]::Min(55,$width); $j=$c+1
                [void]$sb.Append("<col min=`"$j`" max=`"$j`" width=`"$width`" customWidth=`"1`"/>")
            }
            [void]$sb.Append('</cols><sheetData>')
            for ($r=0;$r -le $rows.Count;$r++) {
                $rn=$r+1; [void]$sb.Append("<row r=`"$rn`">")
                for ($c=0;$c -lt $cols.Count;$c++) {
                    $addr=([string][char](65+$c))+$rn
                    $v=if ($r -eq 0) { $cols[$c] } else { [string]$rows[$r-1].PSObject.Properties[$cols[$c]].Value }
                    $num=0.0
                    $numeric=$r -gt 0 -and $cols[$c] -in @('Median','Min','Max','Samples','Round','Repetition','Value','Foxhound','WOMBATVI FRAN','WOMBATVI TILL','WOMBATVI FRAN + Fortran','WOMBATVI TILL + Fortran','TILL vs Foxhound %','TILL vs FRAN %','LARP-AMD','FRAN vs Foxhound %','FRAN vs LARP %','LARP vs Foxhound %') -and $name -ne 'Environment'
                    if ($numeric -and [double]::TryParse($v,[Globalization.NumberStyles]::Float,[Globalization.CultureInfo]::InvariantCulture,[ref]$num) -and -not [double]::IsNaN($num) -and -not [double]::IsInfinity($num)) {
                        $nv=$num.ToString('R',[Globalization.CultureInfo]::InvariantCulture)
                        $style=if ($cols[$c] -in @('Samples','Round','Repetition')) { 0 } else { 2 }
                        [void]$sb.Append("<c r=`"$addr`" s=`"$style`"><v>$nv</v></c>")
                    } else {
                        $style=if ($r -eq 0) { 1 } else { 0 }; $safe=Xml-Text $v
                        [void]$sb.Append("<c r=`"$addr`" s=`"$style`" t=`"inlineStr`"><is><t xml:space=`"preserve`">$safe</t></is></c>")
                    }
                }
                [void]$sb.Append('</row>')
            }
            [void]$sb.Append('</sheetData>')
            $last=([string][char](64+$cols.Count))+($rows.Count+1)
            [void]$sb.Append("<autoFilter ref=`"A1:$last`"/></worksheet>")
            Put-Part $zip "xl/worksheets/sheet$n.xml" $sb.ToString()
        }
        Put-Part $zip 'xl/workbook.xml' ($wb+'</sheets></workbook>')
        Put-Part $zip 'xl/_rels/workbook.xml.rels' ($rels+"<Relationship Id=`"rId7`" Type=`"$rel/styles`" Target=`"styles.xml`"/></Relationships>")
        Put-Part $zip '[Content_Types].xml' ($types+'</Types>')
        Put-Part $zip 'xl/styles.xml' '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><color rgb="FFFFFFFF"/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FF204160"/><bgColor indexed="64"/></patternFill></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1"/><xf numFmtId="2" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>'
        $zip.Dispose(); $zip=$null
        Move-Item -LiteralPath $temp -Destination $target -Force
        Write-Host "EXCEL: $target"
    } finally {
        if ($null -ne $zip) { $zip.Dispose() }
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Force -ErrorAction SilentlyContinue }
    }
}

# Excel 2003 reads SpreadsheetML natively; use the honest .xml extension.
function Export-LegacyWorkbook([string]$Folder) {
    $target=Join-Path $Folder 'Foxhound-vs-WOMBATVI-vs-LARP.xml'
    $settings=New-Object System.Xml.XmlWriterSettings
    $settings.Indent=$true
    $settings.Encoding=New-Object System.Text.UTF8Encoding($true)
    $x=[Xml.XmlWriter]::Create($target,$settings)
    $ns='urn:schemas-microsoft-com:office:spreadsheet'
    try {
        $x.WriteStartDocument()
        $x.WriteProcessingInstruction('mso-application','progid="Excel.Sheet"')
        $x.WriteStartElement('Workbook',$ns)
        $x.WriteAttributeString('xmlns','ss',$null,$ns)
        foreach ($name in @('Comparison','Statistics','Samples','Tests','Environment','Notes')) {
            $csv=Join-Path $Folder "$name.csv"
            $rows=@(Import-Csv -LiteralPath $csv -Encoding UTF8)
            $cols=@(((Get-Content -LiteralPath $csv -Encoding UTF8 -TotalCount 1) -split ',') | ForEach-Object { $_.Trim('"') })
            $x.WriteStartElement('Worksheet',$ns); $x.WriteAttributeString('ss','Name',$ns,$name)
            $x.WriteStartElement('Table',$ns)
            for ($i=-1;$i -lt $rows.Count;$i++) {
                $x.WriteStartElement('Row',$ns)
                foreach ($col in $cols) {
                    $v=if($i -lt 0){$col}else{[string]$rows[$i].PSObject.Properties[$col].Value}
                    $v=$v -replace '[\x00-\x08\x0B\x0C\x0E-\x1F\uFFFE\uFFFF]',''
                    $num=0.0
                    $isNum=$i -ge 0 -and $col -in (@('Median','Min','Max','Samples','Round','Repetition','Value','TILL vs Foxhound %','TILL vs FRAN %','FRAN vs Foxhound %','FRAN vs LARP %','LARP vs Foxhound %')+$script:configs) -and [double]::TryParse($v,[Globalization.NumberStyles]::Float,$script:inv,[ref]$num) -and -not [double]::IsNaN($num) -and -not [double]::IsInfinity($num)
                    $x.WriteStartElement('Cell',$ns); $x.WriteStartElement('Data',$ns)
                    $x.WriteAttributeString('ss','Type',$ns,$(if($isNum){'Number'}else{'String'}))
                    if($isNum){$x.WriteString($num.ToString('R',$script:inv))}else{$x.WriteString($v)}
                    $x.WriteEndElement(); $x.WriteEndElement()
                }
                $x.WriteEndElement()
            }
            $x.WriteEndElement(); $x.WriteEndElement()
        }
        $x.WriteEndElement(); $x.WriteEndDocument()
    } finally { $x.Dispose() }
    Write-Host "EXCEL 2003 XML: $target"
}

& {
    try {
        Write-Host "===== FOXHOUND VS WOMBATVI VS LARP-AMD / $stamp ====="
        Meta 'System' 'Date' (Get-Date -Format o)
        Meta 'System' 'CPU' ((Get-CimInstance Win32_Processor | Select-Object -ExpandProperty Name) -join '; ')
        Meta 'System' 'RAM GiB' ([string][math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1GB,2))
        Meta 'System' 'GPU' ((Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name) -join '; ')
        Meta 'System' 'OS' ((Get-CimInstance Win32_OperatingSystem).Caption)
        Meta 'System' 'Rust release LTO' 'false (environment override)'
        foreach ($tool in @('cargo','rustc','g++','gfortran','cmake','ninja')) {
            if (Get-Command $tool -ErrorAction SilentlyContinue) {
                $v = Invoke-Logged "version-$tool" $tool @('--version') $script:run -Quiet
                Meta 'System' $tool ($v.Lines -join ' ')
            } else { Note "Tool missing: $tool" }
        }
        $rf = "$env:RUSTFLAGS $env:CARGO_ENCODED_RUSTFLAGS" -replace [char]31,' '
        Meta 'System' 'Inherited Rust flags' $rf
        if ($rf -match '(?i)(?:-C\s*|--codegen\s+)(?:lto(?:=(?!off\b|no\b|false\b)\S+|(?=\s|$))|linker-plugin-lto)') { throw 'Inherited Rust flags request LTO; remove them before benchmarking.' }
        Security-Preflight
        Inspect-Production
        if (!$RunBenchmarks) { Note 'Preflight only: no compilation or benchmark execution. Resolve Defender and validate release before opting in.'; return }
        $f = Get-Repo 'Foxhound' $Foxhound
        $w = Get-Repo 'WOMBATVI' $Wombat
        $l = Get-Repo 'LARP-AMD' $Larp
        $ff = Prepare-Lib $f 'formats' @() 'Foxhound' $false
        $wa = Prepare-Lib $w 'formats' @() 'WOMBATVI audio default' $false
        $lf = Prepare-Lib $l 'formats' @() 'LARP-AMD' $false
        # Default-feature audio libraries, separate from native BC7 builds.
        for ($i=1;$i -le $AudioRounds;$i++) {
            $order = @(0,1,2); if ($i%2 -eq 0) { $order=@(2,1,0) }
            foreach ($j in $order) {
                switch ($j) {
                    0 { Run-Test $ff 'Foxhound' 'FRAN' 'REFERENCE' 'imdct_throughput' $i 'imdct' }
                    1 { Run-Test $wa 'WOMBATVI FRAN' 'FRAN' 'REFERENCE' 'imdct_throughput' $i 'imdct' }
                    2 { Run-Test $lf 'LARP-AMD' 'FRAN' 'REFERENCE' 'imdct_throughput' $i 'imdct' }
                }
            }
        }
        Note 'IMDCT uses default features in each engine; WOMBATVI FRAN is the baseline column, not a BC7 backend attribution for audio. Compare medians of best-of-three timings; noise and transform implementations still require source review.'
        for ($i=1;$i -le $AudioRounds;$i++) {
            Run-Test $lf 'LARP-AMD' 'FRAN' 'REFERENCE' 'xma_throughput' $i 'xma'
        }
        $lh = Prepare-Lib $l 'hle' @() 'LARP-AMD' $false
        for ($i=1;$i -le $RamRounds;$i++) {
            Run-Test $lh 'LARP-AMD' 'FRAN' 'REFERENCE' 'benchmark_read_and_write_throughput' $i 'check'
        }
        if (!$SkipGpu) {
            $lg = Prepare-Lib $l 'gpu' @() 'LARP-AMD' $false
            for ($i=1;$i -le $BulkRounds;$i++) {
                Run-Test $lg 'LARP-AMD' 'FRAN' 'REFERENCE' 'benchmark_range_set_vs_rwlock' $i 'check'
            }
        }
        Note 'LARP storage and range benchmarks retained in logs; no matched fixtures or complete output grammar supplied. LARP BC7/BC1/BC4 and RAM-cache comparisons remain N/A.' 
        $wfPkg = Get-Package $w 'formats'
        $nativeReady = ($null -ne $script:nativeDll -and (Has-Feature $wfPkg 'native-bc7'))
        if (!$nativeReady) { throw 'WOMBATVI native-bc7 feature unavailable; comparison cannot be trusted.' }
        $wfFeatures = @(); if ($nativeReady) { $wfFeatures = @('native-bc7') }
        $wf = Prepare-Lib $w 'formats' $wfFeatures 'WOMBATVI' $nativeReady
        $fhPkg = Get-Package $f 'hle'
        $whPkg = Get-Package $w 'hle'
        $fhFeatures = @(); if (Has-Feature $fhPkg 'hybrid-preload') { $fhFeatures += 'hybrid-preload' }
        $whFeatures = @(); if (Has-Feature $whPkg 'hybrid-preload') { $whFeatures += 'hybrid-preload' }
        if ($nativeReady) { $whFeatures += "$($wfPkg.name)/native-bc7" }
        $fh = Prepare-Lib $f 'hle' $fhFeatures 'Foxhound' $false
        $wh = Prepare-Lib $w 'hle' $whFeatures 'WOMBATVI' $nativeReady
        $fg=$null; $wg=$null
        if (!$SkipGpu) {
            $fg = Prepare-Lib $f 'gpu' @() 'Foxhound' $false
            $gpuFeatures = @(); if (Has-Feature (Get-Package $w 'gpu') 'hybrid-preload') { $gpuFeatures += 'hybrid-preload' }
            foreach ($feature in @('native-texture-scheduler','native-dxr-test')) { if (Has-Feature (Get-Package $w 'gpu') $feature) { $gpuFeatures += $feature } }
            $wg = Prepare-Lib $w 'gpu' $gpuFeatures 'WOMBATVI' $nativeReady
        }
        if ($nativeReady) {
            Run-Test $wf 'WOMBATVI TILL' 'TILL' 'REFERENCE' 'native_bc7_workspace_matches_reference' 0 'check'
            $gate = @($script:checks | Where-Object { $_.Test -eq 'native_bc7_workspace_matches_reference' -and $_.Status -eq 'PASS' })
            if ($gate.Count -ne 1) { Note 'Native correctness gate not passed; TILL measurements disabled.'; $nativeReady=$false }
        }
        # Interleave/reverse order to reduce thermal and clock bias. All tests are serial.
        for ($i=1;$i -le $BulkRounds;$i++) {
            $order = @(0,1,2); if ($i%2 -eq 0) { $order = @(2,1,0) }
            foreach ($j in $order) {
                switch ($j) {
                    0 { Run-Test $ff 'Foxhound' 'FRAN' 'REFERENCE' 'bcpack_throughput' $i 'bulk' }
                    1 { Run-Test $wf 'WOMBATVI FRAN' 'FRAN' 'REFERENCE' 'bcpack_throughput' $i 'bulk' }
                    2 { if ($nativeReady) { Run-Test $wf 'WOMBATVI TILL' 'TILL' 'REFERENCE' 'bcpack_throughput' $i 'bulk' } else { Check 'WOMBATVI TILL' 'bcpack_throughput' $i 'N/A' 'Native unavailable or correctness gate failed' '' } }
                }
            }
        }
        for ($i=1;$i -le $RamRounds;$i++) {
            $order=@(0,1,2,3,4); if ($i%2 -eq 0) { $order=@(4,3,2,1,0) }
            foreach ($j in $order) {
                $lib=$wh; $bc='FRAN'; $ram='REFERENCE'
                if ($j -eq 0) { $lib=$fh }
                if ($j -in @(2,4)) { $bc='TILL' }
                if ($j -in @(3,4)) { $ram='FORTRAN' }
                if (($bc -eq 'TILL' -or $ram -eq 'FORTRAN') -and !$nativeReady) { Check $script:configs[$j] 'ram_bc7_benchmark' $i 'N/A' 'Native unavailable or correctness gate failed' ''; continue }
                Run-Test $lib $script:configs[$j] $bc $ram 'ram_bc7_benchmark' $i 'ram'
            }
        }
        foreach ($test in @('bcpack_requests_unpack_into_the_destination','bc7_queue_uses_selected_backend_for_raw_and_zlib')) {
            Run-Test $fh 'Foxhound' 'FRAN' 'REFERENCE' $test 0 'check'
            Run-Test $wh 'WOMBATVI FRAN' 'FRAN' 'REFERENCE' $test 0 'check'
            if ($nativeReady) { Run-Test $wh 'WOMBATVI TILL' 'TILL' 'REFERENCE' $test 0 'check' }
        }
        if (!$SkipGpu) {
            foreach ($test in @('texture::allocation_costs::look_costs','texture::allocation_costs::pass_costs','texture::allocation_costs::allocation_costs')) {
                Run-Test $fg 'Foxhound' 'FRAN' 'REFERENCE' $test 0 'check'
                Run-Test $wg 'WOMBATVI FRAN' 'FRAN' 'REFERENCE' $test 0 'check'
                if ($nativeReady) { Run-Test $wg 'WOMBATVI TILL' 'TILL' 'REFERENCE' $test 0 'check' }
            }
            if ($nativeReady) { Run-Test $wg 'WOMBATVI TILL' 'TILL' 'REFERENCE' 'native_admission_matches_reference' 0 'check' }
            foreach ($test in @('alias_planning_cost','layout_engine_cost')) {
                Run-Test $wg 'WOMBATVI TILL + Fortran' 'TILL' 'FORTRAN' $test 0 'check'
            }
            Note 'Alias/layout timing output retained in raw test logs; no unverified timing format is parsed.'
        }
        Note 'No game or launcher was started. GPU tests are headless; inspect logs for device skips and their printed timings.'
        Note 'Archive-dependent cold texture and disk tests are excluded; no game archive path was supplied.'
        Note 'Backend names are requested configurations, not independently verified execution counts. Native fallback counters, if emitted, are in raw logs.'
        Note 'Same test name and printed workload are screening criteria, not proof of identical fixtures. Review source hashes and logs before publishing comparisons.'
    } catch {
        $script:failed = $true
        Note "SUITE INTERRUPTED: $($_.Exception.Message)"
        Check 'Suite' 'Infrastructure' 0 'FAIL' $_.Exception.Message ''
    } finally {
        $stats = @($script:samples | Group-Object Configuration,Metric,Unit,Workload | ForEach-Object {
            $g=$_.Group; $first=$g[0]; $v=@($g.Value)
            [pscustomobject]@{Configuration=$first.Configuration;Metric=$first.Metric;Unit=$first.Unit;Workload=$first.Workload;Samples=$v.Count;Median=(Median $v);Min=($v|Measure-Object -Minimum).Minimum;Max=($v|Measure-Object -Maximum).Maximum}
        })
        $metrics = @('BC7 bulk throughput','BC7 bulk latency','Single-block request','Cold RAM-cache request','Warm RAM-cache request','BC1 bulk throughput','BC1 bulk latency','BC4 bulk throughput','BC4 bulk latency')
        $metrics += @(foreach ($n in @(128,256,512)) { "IMDCT $n untabled"; "IMDCT $n tabled" })
        $metrics += @('XMA frame extraction','XMA VLC lookup','XMA stereo decode')
        $summary = @(foreach ($metric in $metrics) {
            $s=@($stats | Where-Object Metric -eq $metric)
            $unit=if($metric -like 'IMDCT *'){'ns/transform'}elseif($metric -eq 'XMA VLC lookup'){'ns/symbol'}elseif($metric -like 'XMA *'){'ns/frame'}elseif($metric -like '*throughput'){'MB/s'}elseif($metric -like '*bulk latency'){'ns/block'}else{'ns/request'}
            $row=[ordered]@{Metric=$metric;Unit=$unit}
            foreach ($cfg in $script:configs) {
                $hit=@($s | Where-Object Configuration -eq $cfg)
                $row[$cfg]=if($hit.Count -eq 1){$hit[0].Median}else{'N/A'}
            }
            foreach ($base in @('Foxhound','WOMBATVI FRAN')) {
                $a=@($s | Where-Object Configuration -eq $base); $b=@($s | Where-Object Configuration -eq 'WOMBATVI TILL')
                $key=if($base -eq 'Foxhound'){'TILL vs Foxhound %'}else{'TILL vs FRAN %'}
                $row[$key]='N/A'
                $expected = if ($metric -like 'IMDCT *' -or $metric -like 'XMA *') { $AudioRounds } elseif ($metric -like '*bulk*') { $BulkRounds } else { 5*$RamRounds }
                if ($a.Count -eq 1 -and $b.Count -eq 1 -and $a[0].Samples -eq $expected -and $b[0].Samples -eq $expected -and $a[0].Workload -eq $b[0].Workload -and $a[0].Median -gt 0 -and $b[0].Median -gt 0) {
                    # Positive means improvement: throughput increase OR latency reduction.
                    if ($unit -eq 'MB/s') { $row[$key]=100*($b[0].Median/$a[0].Median-1) }
                    else { $row[$key]=100*(1-$b[0].Median/$a[0].Median) }
                }
            }
            foreach ($pair in @('FRAN vs Foxhound %','FRAN vs LARP %','LARP vs Foxhound %')) {
                $row[$pair]='N/A'
                if ($metric -notlike 'IMDCT *') { continue }
                $names = switch ($pair) {
                    'FRAN vs Foxhound %' { 'WOMBATVI FRAN'; 'Foxhound' }
                    'FRAN vs LARP %' { 'WOMBATVI FRAN'; 'LARP-AMD' }
                    'LARP vs Foxhound %' { 'LARP-AMD'; 'Foxhound' }
                }
                $a=@($s | Where-Object Configuration -eq $names[1]); $b=@($s | Where-Object Configuration -eq $names[0])
                if ($a.Count -eq 1 -and $b.Count -eq 1 -and $a[0].Samples -eq $AudioRounds -and $b[0].Samples -eq $AudioRounds -and $a[0].Workload -eq $b[0].Workload -and $a[0].Median -gt 0 -and $b[0].Median -gt 0) {
                    $row[$pair]=100*(1-$b[0].Median/$a[0].Median)
                }
            }
            [pscustomobject]$row
        })
        $summaryCols=@('Metric','Unit')+$script:configs+@('TILL vs Foxhound %','TILL vs FRAN %','FRAN vs Foxhound %','FRAN vs LARP %','LARP vs Foxhound %')
        $statsCols=@('Configuration','Metric','Unit','Workload','Samples','Median','Min','Max')
        $sampleCols=@('Configuration','Metric','Unit','Round','Repetition','Value','Workload','Log')
        $checkCols=@('Configuration','Test','Round','Status','Detail','Log')
        $metaCols=@('Repository','Key','Value')
        Note 'Comparison uses medians. Positive percentage = faster throughput or lower latency. N/A is not zero. Partial sample sets are visible on Statistics and Tests; their comparison percentages are suppressed.'
        Export-Table $summary 'Comparison' $summaryCols
        Export-Table $stats 'Statistics' $statsCols
        Export-Table $script:samples.ToArray() 'Samples' $sampleCols
        Export-Table $script:checks.ToArray() 'Tests' $checkCols
        Export-Table $script:meta.ToArray() 'Environment' $metaCols
        Export-Table $script:notes.ToArray() 'Notes' @('Note')
        $summary | Format-Table -AutoSize | Out-String -Width 240 | Write-Host
        try { Export-DirectXlsx $script:run } catch { Write-Warning "XLSX export failed: $($_.Exception.Message). CSV results are retained." }
        if ($LegacyXls) {
            try { Export-LegacyWorkbook $script:run } catch { Write-Warning "Legacy Excel XML export failed: $($_.Exception.Message). CSV results are retained." }
        }
        Write-Host "RESULTS: $script:run"
    }
} *>&1 | Tee-Object -FilePath (Join-Path $run 'benchmark-master.log')

if ($script:failed -or @($script:checks | Where-Object Status -in @('FAIL','UNPARSED')).Count) { exit 1 }
if ($RunBenchmarks -and ($script:samples.Count -eq 0 -or @($script:checks | Where-Object Status -eq 'N/A').Count)) { exit 2 }
exit 0
