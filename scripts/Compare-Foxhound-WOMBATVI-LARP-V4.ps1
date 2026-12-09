#requires -Version 7.2
<#
.SYNOPSIS
  Controlled, headless microbenchmark runner + CSV/Excel report. No security bypass.
.EXAMPLE
  .\Compare-Foxhound-WOMBATVI-LARP-V4.ps1 -DiscoverOnly
.EXAMPLE
  .\Compare-Foxhound-WOMBATVI-LARP-V4.ps1 -Bc7EnvName 'ACTUAL_SOURCE_VARIABLE' -ReviewedSources
.NOTES
  Review source and dependencies before execution. Cargo build scripts execute code.
  Default roots and features are taken from the supplied V3 run. No game is launched.
  Excel desktop COM is optional. CSVs are always exported. Requires PowerShell 7.2+ on Windows.
  Exact BC7 selector and native counter grammar must be confirmed against source.
#>
[CmdletBinding()]
param(
 [string]$Foxhound = "$HOME\Downloads\foxhound-main-latest\foxhound-main",
 [string]$Wombat = 'G:\fortran\WOMBATVI',
 [string]$Larp = "$HOME\Downloads\larp-amd-main\larp-amd-main",
 [string]$OutputRoot = 'G:\fortran\logs',
 [string]$Bc7EnvName,
 [string]$FranValue = 'FRAN', [string]$TillValue = 'TILL',
 [string]$OnValue = 'ON', [string]$OffValue = 'OFF',
 [string]$Toolchain = '1.98.1',
 [ValidateRange(3,50)][int]$Repetitions = 5,
 [ValidateRange(10,7200)][int]$TestTimeoutSec = 180,
 [ValidateRange(60,14400)][int]$BuildTimeoutSec = 1800,
 [string]$ReleaseDirectory,
 [string]$AgilityDirectory,
 [string]$SecurityReviewRecord,
 [switch]$ReviewedSources, [switch]$DiscoverOnly, [switch]$SkipGpu,
 [switch]$NoExcel, [switch]$Offline,
 # Only use after inspecting actual fixture definitions and timed logging in the sources.
 [switch]$ReviewedEquivalentFixtures, [switch]$ReviewedTimedLogging,
 # Optional regexes with named group count; must match real counters from your implementation.
 [string]$NativeCountPattern, [string]$FallbackCountPattern,
 # Optional: set only documented quiet environment switches; logs remain captured.
 [hashtable]$QuietEnvironment = @{},
 [hashtable]$NativeBuildEnvironment = @{}
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This runner targets Windows (D3D12 and Windows test executables).' }
$inv = [Globalization.CultureInfo]::InvariantCulture
function Num([string]$s) { [double]::Parse($s,$inv) }
function Median([double[]]$a) {
 if ($a.Count -eq 0) { return $null }; $b=@($a | Sort-Object); $m=[int][math]::Floor($b.Count/2)
 if ($b.Count % 2) { return [double]$b[$m] }; return ([double]$b[$m-1]+[double]$b[$m])/2
}
function Hash([string]$p) { if(Test-Path -LiteralPath $p -PathType Leaf){ (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash } else { 'MISSING' } }
function SafeName([string]$s) { $s -replace '[^a-zA-Z0-9_.-]','_' }
$roots=[ordered]@{Foxhound=$Foxhound; WOMBATVI=$Wombat; 'LARP-AMD'=$Larp}
if (-not (Test-Path -LiteralPath $Wombat -PathType Container)) { throw "WOMBATVI root missing: $Wombat" }
# Restrict discovery to source files; never execute discovered strings.
$discover = @(Get-ChildItem -LiteralPath (Join-Path $Wombat 'crates') -Recurse -File -Filter '*.rs' |
 Select-String -Pattern '(?i)(?:WOMBATVI|VICTORY|FOX)_[A-Z0-9_]*(?:BC7|BCPACK|ENTROPY|FORTRAN|TEXTURE_SCHEDULER)[A-Z0-9_]*' |
 Select-Object Path,LineNumber,Line)
if ($DiscoverOnly -or [string]::IsNullOrWhiteSpace($Bc7EnvName)) {
 $discover | Format-Table -Wrap -AutoSize | Out-Host
 Write-Host 'Inspect the actual selector and values, then pass -Bc7EnvName, -FranValue and -TillValue.'
 if ($DiscoverOnly) { return }; throw 'No BC7 selector provided. Refusing to invent backend settings.'
}
if ($Bc7EnvName -in @('WOMBATVI_FORTRAN_RAM','WOMBATVI_FORTRAN_LAYOUT','WOMBATVI_TEXTURE_SCHEDULER')){throw 'BC7 selector conflicts with a separate subsystem switch.'}
if ($Bc7EnvName -notmatch '^[A-Za-z_][A-Za-z0-9_]*$' -or $FranValue -eq $TillValue) { throw 'Invalid BC7 selector or identical backend values.' }
if (-not $ReviewedSources) { throw 'Review all three repositories, dependencies and native DLLs first, then explicitly pass -ReviewedSources.' }
foreach($key in $roots.Keys) { $p=$roots[$key]; if(-not(Test-Path -LiteralPath (Join-Path $p 'Cargo.toml') -PathType Leaf)){throw "Missing workspace: $p"} }
$run=Join-Path $OutputRoot ('Foxhound-WOMBATVI-LARP-V4-'+(Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
New-Item -ItemType Directory -Path $run -Force | Out-Null
$logs=Join-Path $run 'raw'; New-Item -ItemType Directory -Path $logs | Out-Null
$discover | Export-Csv (Join-Path $run 'SelectorDiscovery.csv') -NoTypeInformation
$commands=[Collections.Generic.List[object]]::new(); $tests=[Collections.Generic.List[object]]::new(); $samples=[Collections.Generic.List[object]]::new(); $envRows=[Collections.Generic.List[object]]::new(); $dllRows=[Collections.Generic.List[object]]::new(); $plans=[Collections.Generic.List[object]]::new(); $metrics=[ordered]@{}; $notes=[Collections.Generic.List[object]]::new()
function Note([string]$s){$notes.Add([pscustomobject]@{Note=$s})}
function EnvRow($repo,$key,$value){$envRows.Add([pscustomobject]@{Repository=$repo;Key=$key;Value=[string]$value})}
Note 'Observed samples are not proof of equal fixtures. Cross-configuration comparisons are provisional unless fixture review is explicitly recorded.'
Note 'One independent sample = one process median. Internal repeats are retained in Samples, not counted as independent runs.'
Note 'Native DLL observation is best effort: fast processes can finish before module enumeration. Staged hash is not loaded-module proof.'
Note 'No security policy, Defender setting, source file, release file or system-wide environment is modified.'
Note 'Release audit checks only the explicitly supplied directory; no release deployment repair is performed.'
Note 'Native-enabled WOMBATVI builds set the three known Fortran/scheduler switches ON; runtime switches are per child. Review source to confirm whether they are compile-time, runtime, or both.'
Note 'No archive-dependent or real-game benchmarks are included. GPU tests are headless.'
Note 'RAM timing converts V3 printed microseconds/request to ns/request; verify that grammar in current source.'
Note 'Zero-rounded GPU readings are retained but never used as percentage denominators.'
Note 'QuietEnvironment only changes child environment; it does not prove timed logging is disabled.'
EnvRow System Date (Get-Date -Format o); EnvRow System ToolchainRequested $Toolchain; EnvRow System Repetitions $Repetitions
EnvRow System FixtureReview ([bool]$ReviewedEquivalentFixtures); EnvRow System TimedLoggingReview ([bool]$ReviewedTimedLogging)
EnvRow Security OwnerReviewed ([bool]$ReviewedSources)
if($SecurityReviewRecord){EnvRow Security ReviewRecordHash (Hash $SecurityReviewRecord)}
try { EnvRow System CPU ((Get-CimInstance Win32_Processor).Name -join '; '); EnvRow System GPU ((Get-CimInstance Win32_VideoController).Name -join '; '); EnvRow System OS ((Get-CimInstance Win32_OperatingSystem).Caption) } catch { Note "Hardware inventory failed: $_" }
$baseEnv=@{ CARGO_PROFILE_RELEASE_LTO='false'; RUSTFLAGS=''; CARGO_ENCODED_RUSTFLAGS=$null; RUST_TEST_THREADS='1' }
# Clear inherited project switches in children; restore none because parent is never modified.
foreach($e in [Environment]::GetEnvironmentVariables().Keys){if([string]$e -match '^(WOMBATVI|VICTORY|FOX)_'){$baseEnv[[string]$e]=$null}}
foreach($k in $QuietEnvironment.Keys){$baseEnv[$k]=[string]$QuietEnvironment[$k]}
EnvRow System ChildEnvironmentOverrides ($baseEnv|ConvertTo-Json -Compress)
EnvRow WOMBATVI NativeBuildEnvironment ($NativeBuildEnvironment|ConvertTo-Json -Compress)
function Run([string]$label,[string]$exe,[string[]]$argv,[string]$cwd,[hashtable]$extra=@{},[int]$timeout=180,[switch]$ObserveModules){
 $id=$commands.Count+1; $stem='{0:D4}-{1}' -f $id,(SafeName $label); $out=Join-Path $logs ($stem+'.out.log'); $err=Join-Path $logs ($stem+'.err.log'); $mod=Join-Path $logs ($stem+'.modules.csv')
 $psi=[Diagnostics.ProcessStartInfo]::new(); $psi.FileName=$exe; $psi.WorkingDirectory=$cwd; $psi.UseShellExecute=$false; $psi.RedirectStandardOutput=$true; $psi.RedirectStandardError=$true; $psi.CreateNoWindow=$true
 foreach($a in $argv){$psi.ArgumentList.Add([string]$a)}
 foreach($map in @($baseEnv,$extra)){foreach($k in $map.Keys){if($null -eq $map[$k]){[void]$psi.Environment.Remove([string]$k)}else{$psi.Environment[[string]$k]=[string]$map[$k]}}}
 $p=[Diagnostics.Process]::new(); $p.StartInfo=$psi; $watch=[Diagnostics.Stopwatch]::StartNew(); $exit=-999; $timed=$false; $stdout=''; $stderr=''; $seen=@{}; $startError=''
 try{
  if(-not $p.Start()){throw 'Process did not start'}
  $ot=$p.StandardOutput.ReadToEndAsync(); $et=$p.StandardError.ReadToEndAsync()
  while(-not $p.HasExited){
   if($watch.Elapsed.TotalSeconds -ge $timeout){$timed=$true; try{$p.Kill($true)}catch{}; break}
   if($ObserveModules){try{foreach($m in $p.Modules){if($m.ModuleName -match '(?i)fox_bc7_entropy|wombatvi_|d3d12core|d3d12sdklayers'){$seen[$m.FileName]=$m.ModuleName}}}catch{}}
   [void]$p.WaitForExit(30)
  }
  if(-not $p.WaitForExit(5000)){throw 'Child failed to terminate'}
  if(-not [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($ot,$et),5000)){throw 'Output pipes did not close'}
  $stdout=$ot.Result; $stderr=$et.Result; $exit=$p.ExitCode
 }catch{$startError=[string]$_; $stderr += "`nRUNNER: $startError"; try{if(-not $p.HasExited){$p.Kill($true)}}catch{} }finally{$watch.Stop();$p.Dispose()}
 [IO.File]::WriteAllText($out,$stdout); [IO.File]::WriteAllText($err,$stderr)
 $mods=@(foreach($path in $seen.Keys){[pscustomobject]@{Name=$seen[$path];Path=$path;SHA256=(Hash $path)}})
 if($mods.Count){$mods | Export-Csv $mod -NoTypeInformation}
 $commands.Add([pscustomobject]@{Id=$id;Label=$label;Executable=$exe;Arguments=($argv|ConvertTo-Json -Compress);WorkingDirectory=$cwd;Environment=($extra|ConvertTo-Json -Compress);Exit=$exit;Timeout=$timed;Seconds=[math]::Round($watch.Elapsed.TotalSeconds,3);Stdout=$out;Stderr=$err;Modules=if($mods.Count){$mod}else{'Not observed'};RunnerError=$startError})
 $commands[$commands.Count-1] | Export-Csv -LiteralPath (Join-Path $run 'Commands-journal.csv') -NoTypeInformation -Append -Encoding utf8BOM
 Write-Host ('[{0:D4}] {1}: exit {2}, {3:N2}s' -f $id,$label,$exit,$watch.Elapsed.TotalSeconds)
 [pscustomobject]@{Id=$id;Exit=$exit;Timeout=$timed;Text=($stdout+"`n"+$stderr);Out=$stdout;Log=$out;Modules=$mods;Error=$startError}
}
$rustup=(Get-Command rustup -CommandType Application).Source
# Explicit toolchain for both rustc and cargo; no automatic toolchain installation.
$tool=Run 'toolchain' $rustup @('run',$Toolchain,'rustc','-Vv') $Wombat @{} 30
if($tool.Exit -ne 0){throw "Install/select the reviewed Rust toolchain first. See $($tool.Log)"}
EnvRow System Compiler $tool.Out.Trim()
foreach($repo in $roots.Keys){
 $root=$roots[$repo]; EnvRow $repo Path $root; EnvRow $repo CargoLock (Hash (Join-Path $root 'Cargo.lock'))
 if(Get-Command git -ErrorAction SilentlyContinue){
  $g=Run "$repo-revision" 'git' @('rev-parse','HEAD') $root @{} 30; EnvRow $repo Revision $(if($g.Exit -eq 0){$g.Out.Trim()}else{'Unavailable (ZIP/non-Git checkout)'})
  $g=Run "$repo-status" 'git' @('status','--short') $root @{} 30; EnvRow $repo GitStatus $(if($g.Exit -ne 0){'Unavailable'}elseif($g.Out.Trim()){'Dirty; see raw log'}else{'Clean'})
 }
 # A deterministic source manifest covers ZIP checkouts as well as Git worktrees.
 $files=@(foreach($folder in @('crates','apps','native','scripts','.cargo')){ $d=Join-Path $root $folder; if(Test-Path -LiteralPath $d){Get-ChildItem -LiteralPath $d -Recurse -File | Where-Object {$_.Extension -match '^\.(rs|toml|c|cpp|h|hpp|f90|hlsl|ps1|bin|cmake|txt)$' -and $_.FullName -notmatch '[\\/](target|\.git|build|CMakeFiles)[\\/]'}}};foreach($name in @('Cargo.toml','Cargo.lock','rust-toolchain.toml','rust-toolchain')){ $d=Join-Path $root $name;if(Test-Path -LiteralPath $d -PathType Leaf){Get-Item -LiteralPath $d}})
 $manifest=Join-Path $run ((SafeName $repo)+'-source-sha256.csv'); $files | Sort-Object FullName -Unique | ForEach-Object{[pscustomobject]@{Path=[IO.Path]::GetRelativePath($root,$_.FullName);SHA256=(Hash $_.FullName)}} | Export-Csv $manifest -NoTypeInformation
 EnvRow $repo SourceManifestSHA256 (Hash $manifest)
}
$production=[ordered]@{
 'fox_bc7_entropy.dll'=(Join-Path $Wombat 'target\native-production\fox_bc7_entropy.dll');
 'wombatvi_descriptor_live.dll'=(Join-Path $Wombat 'target\native-production\native\descriptor_integration\wombatvi_descriptor_live.dll');
 'wombatvi_dxr_scene.dll'=(Join-Path $Wombat 'target\native-production\wombatvi_dxr_scene.dll')
}
$prodHashes=@{}; foreach($n in $production.Keys){
 $h=Hash $production[$n]; $prodHashes[$n]=$h; $deployed=if($ReleaseDirectory){Join-Path $ReleaseDirectory $n}else{''}; $dh=if($deployed){Hash $deployed}else{'NOT SPECIFIED'}
 $dllRows.Add([pscustomobject]@{Scope='Release audit';DLL=$n;ProductionPath=$production[$n];ProductionSHA256=$h;OtherPath=$deployed;OtherSHA256=$dh;Status=if($h -eq 'MISSING'){'Missing production'}elseif($dh -eq $h){'Match'}elseif($dh -eq 'NOT SPECIFIED'){'Not audited'}elseif($dh -eq 'MISSING'){'Not deployed'}else{'Mismatch'}})
}
if($ReleaseDirectory){foreach($n in @('wombatvi.exe','victory.exe')){EnvRow Release $n (Hash (Join-Path $ReleaseDirectory $n))}}
if($prodHashes['fox_bc7_entropy.dll'] -eq 'MISSING'){Note 'Native BC7 DLL missing; TILL may fail or fall back. Native results must not be published as confirmed.'}
$bins=@{}
function Build($key,$repo,$package,$features){
 $root=$roots[$repo]; $target=Join-Path $run ('build-'+(SafeName $key)); $args2=@('run',$Toolchain,'cargo','test','--release','-p',$package,'--lib','--no-run','--message-format=json','--locked'); if($features){$args2+=@('--features',$features)}; if($Offline){$args2+='--offline'}
 $buildEnv=@{CARGO_TARGET_DIR=$target}
 if($repo -eq 'WOMBATVI' -and $features){
  foreach($k in @('WOMBATVI_FORTRAN_RAM','WOMBATVI_FORTRAN_LAYOUT','WOMBATVI_TEXTURE_SCHEDULER')){$buildEnv[$k]=$OnValue}
  foreach($k in $NativeBuildEnvironment.Keys){if($k -eq 'CARGO_TARGET_DIR'){throw 'NativeBuildEnvironment must not override isolated target directory'};$buildEnv[$k]=$NativeBuildEnvironment[$k]}
 }
 $r=Run "$key-build" $rustup $args2 $root $buildEnv $BuildTimeoutSec
 EnvRow $key Features $(if($features){$features}else{'Default'})
 if($r.Exit -ne 0){Note "$key build failed; dependent tests will be marked unavailable.";return}
 $found=@(foreach($line in ($r.Out -split '\r?\n')){try{$j=ConvertFrom-Json -InputObject $line -AsHashtable -ErrorAction Stop;if($j.reason -eq 'compiler-artifact' -and $j.executable -and $j.profile.test -and $j.target.name -eq ($package -replace '-','_')){$j.executable}}catch{}})
 $found=@($found | Sort-Object -Unique); if($found.Count -ne 1 -or -not(Test-Path -LiteralPath $found[0] -PathType Leaf)){Note "${key}: expected exactly one Cargo test executable; got $($found.Count).";return}
 $exe=$found[0]; $dir=Split-Path -Parent $exe; EnvRow $key ExecutableSHA256 (Hash $exe)
 if($repo -eq 'WOMBATVI'){
  foreach($n in $production.Keys){if($prodHashes[$n] -eq 'MISSING'){continue}; if((Hash $production[$n]) -ne $prodHashes[$n]){throw "Production DLL changed mid-run: $n"}; $dst=Join-Path $dir $n; Copy-Item -LiteralPath $production[$n] -Destination $dst -Force; $h=Hash $dst; if($h -ne $prodHashes[$n]){throw "Staging hash mismatch: $dst"};$dllRows.Add([pscustomobject]@{Scope=$key;DLL=$n;ProductionPath=$production[$n];ProductionSHA256=$prodHashes[$n];OtherPath=$dst;OtherSHA256=$h;Status='Staged hash matches'})}
 }
 if($AgilityDirectory -and $key -match 'gpu$'){
  if(-not(Test-Path -LiteralPath (Join-Path $AgilityDirectory 'D3D12Core.dll') -PathType Leaf)){throw 'AgilityDirectory must contain D3D12Core.dll'}
  $ag=Join-Path $dir 'D3D12';New-Item -ItemType Directory -Path $ag -Force|Out-Null
  foreach($n in @('D3D12Core.dll','d3d12SDKLayers.dll')){$p=Join-Path $AgilityDirectory $n;if(Test-Path -LiteralPath $p){Copy-Item -LiteralPath $p -Destination (Join-Path $ag $n) -Force; EnvRow $key "Agility $n" (Hash (Join-Path $ag $n))}}
 }
 $a=Run "$key-list" $exe @('--list') $root @{} 60; $b=Run "$key-ignored" $exe @('--ignored','--list') $root @{} 60
 if($a.Exit -ne 0 -or $b.Exit -ne 0){Note "$key test discovery failed";return}
 $all=@([regex]::Matches($a.Out,'(?m)^(.+): test\s*$') | ForEach-Object{$_.Groups[1].Value.Trim()}); $ignored=@([regex]::Matches($b.Out,'(?m)^(.+): test\s*$') | ForEach-Object{$_.Groups[1].Value.Trim()})
 $bins[$key]=[pscustomobject]@{Exe=$exe;Root=$root;All=$all;Ignored=$ignored;Repo=$repo}
}
# Separate default audio from native-enabled formats; match V3 features explicitly.
Build 'Fox-formats' Foxhound victory-formats ''; Build 'Wombat-audio' WOMBATVI wombatvi-formats ''; Build 'Larp-formats' 'LARP-AMD' larp-formats ''
Build 'Wombat-formats' WOMBATVI wombatvi-formats 'native-bc7'; Build 'Fox-hle' Foxhound victory-hle ''; Build 'Wombat-hle' WOMBATVI wombatvi-hle 'hybrid-preload,wombatvi-formats/native-bc7'; Build 'Larp-hle' 'LARP-AMD' larp-hle ''
if(-not $SkipGpu){Build 'Fox-gpu' Foxhound victory-gpu ''; Build 'Wombat-gpu' WOMBATVI wombatvi-gpu 'hybrid-preload,native-texture-scheduler,native-dxr-test'; Build 'Larp-gpu' 'LARP-AMD' larp-gpu ''}
$configs=[ordered]@{Foxhound=@{}; 'WOMBATVI audio'=@{}; FRAN=@{}; TILL=@{}; 'FRAN + Fortran'=@{}; 'TILL + Fortran'=@{}; 'LARP-AMD'=@{}}
foreach($c in @('FRAN','TILL','FRAN + Fortran','TILL + Fortran')){
 $configs[$c][$Bc7EnvName]=if($c.StartsWith('FRAN')){$FranValue}else{$TillValue}; $configs[$c]['WOMBATVI_FORTRAN_RAM']=if($c.Contains('Fortran')){$OnValue}else{$OffValue};$configs[$c]['WOMBATVI_FORTRAN_LAYOUT']=if($c.Contains('Fortran')){$OnValue}else{$OffValue};$configs[$c]['WOMBATVI_TEXTURE_SCHEDULER']=$OnValue
 EnvRow $c RequestedEnvironment ($configs[$c]|ConvertTo-Json -Compress)
}
function Plan($config,$bin,$test,$kind,$group,[bool]$correctness=$false){$plans.Add([pscustomobject]@{Config=$config;Bin=$bin;Test=$test;Kind=$kind;Group=$group;Correctness=$correctness})}
foreach($x in @(@('Foxhound','Fox-formats'),@('WOMBATVI audio','Wombat-audio'),@('LARP-AMD','Larp-formats'))){Plan $x[0] $x[1] 'xma::tests::imdct_throughput' imdct audio;Plan $x[0] $x[1] 'xma::tests::xma_throughput' xma xma}
foreach($x in @(@('Foxhound','Fox-formats'),@('FRAN','Wombat-formats'),@('TILL','Wombat-formats'),@('LARP-AMD','Larp-formats'))){Plan $x[0] $x[1] 'bcpack::tests::bcpack_throughput' bc bulk}
foreach($c in @('FRAN','TILL','FRAN + Fortran','TILL + Fortran')){Plan $c 'Wombat-hle' 'modules::dstorage::tests::ram_bc7_benchmark' ram ram}
Plan Foxhound 'Fox-hle' 'modules::dstorage::tests::ram_bc7_benchmark' ram ram;Plan 'LARP-AMD' 'Larp-hle' 'modules::dstorage::tests::ram_bc7_benchmark' ram ram
Plan TILL 'Wombat-formats' 'bcpack::tests::native_bc7_workspace_matches_reference' none correctness $true
foreach($x in @(@('Foxhound','Fox-hle'),@('FRAN','Wombat-hle'),@('TILL','Wombat-hle'))){Plan $x[0] $x[1] 'modules::dstorage::tests::bcpack_requests_unpack_into_the_destination' none correctness $true}
foreach($c in @('FRAN','TILL','FRAN + Fortran','TILL + Fortran')){Plan $c 'Wombat-hle' 'modules::dstorage::tests::bc7_queue_uses_selected_backend_for_raw_and_zlib' none correctness $true}
Plan 'LARP-AMD' 'Larp-hle' 'modules::dstorage::store::tests::benchmark_read_and_write_throughput' storage storage
if(-not $SkipGpu){
 Plan 'LARP-AMD' 'Larp-gpu' 'regions::tests::benchmark_range_set_vs_rwlock' range range
 foreach($x in @(@('Foxhound','Fox-gpu'),@('FRAN','Wombat-gpu'),@('TILL','Wombat-gpu'))){foreach($t in @('look_costs','pass_costs','allocation_costs')){Plan $x[0] $x[1] "texture::allocation_costs::$t" $t $t}}
 Plan TILL 'Wombat-gpu' 'resource::native_admission::native_admission_matches_reference' none correctness $true
 foreach($c in @('TILL','TILL + Fortran')){Plan $c 'Wombat-gpu' 'resource::tests::alias_planning_cost' alias alias;Plan $c 'Wombat-gpu' 'texture::layout_engine::layout_engine_cost' layout layout}
}
function Metric($metric,$unit,$direction,$group){if(-not $metrics.Contains($metric)){$metrics[$metric]=[pscustomobject]@{Unit=$unit;Direction=$direction;Group=$group}}}
function Sample($metric,$unit,$direction,$workload,$value,$internal){
 Metric $metric $unit $direction $plan.Group
 $samples.Add([pscustomobject]@{Metric=$metric;Unit=$unit;Direction=$direction;Workload=$workload;Config=$plan.Config;Run=$rep;Internal=$internal;Value=[double]$value;CommandId=$r.Id;Evidence=$evidence;Log=$r.Log})
}
function ParseSamples($plan,$rep,$r,$evidence){
 $n='[0-9]+(?:\.[0-9]+)?'; $txt=$r.Text
 switch($plan.Kind){
 'imdct' {foreach($m in [regex]::Matches($txt,"(?m)^n (\d+): untabled ($n) ns, tabled ($n) ns,")){ $s=$m.Groups[1].Value; Sample "IMDCT $s untabled" 'ns/transform' low $s (Num $m.Groups[2].Value) 1;Sample "IMDCT $s tabled" 'ns/transform' low $s (Num $m.Groups[3].Value) 1}}
 'xma' {foreach($m in [regex]::Matches($txt,"(?m)^xma: read_frame ($n) ns/frame \| vlc ($n) ns/sym \| decode ($n) ns/frame")){Sample 'XMA frame extraction' 'ns/frame' low 'printed workload not specified' (Num $m.Groups[1].Value) 1;Sample 'XMA VLC lookup' 'ns/symbol' low 'printed workload not specified' (Num $m.Groups[2].Value) 1;Sample 'XMA stereo decode' 'ns/frame' low 'printed workload not specified' (Num $m.Groups[3].Value) 1}}
 'bc' {foreach($m in [regex]::Matches($txt,"(?m)^(BC[147]): (\d+) blocks, ($n) MB out/s, ($n) ns/block")){ $s=$m.Groups[1].Value;$w=$m.Groups[2].Value+' blocks';Sample "$s bulk throughput" 'MB/s' high $w (Num $m.Groups[3].Value) 1;Sample "$s bulk latency" 'ns/block' low $w (Num $m.Groups[4].Value) 1}}
 'ram' {foreach($m in [regex]::Matches($txt,"(?m)^RAM_BENCH (\d+) (off|cold|warm) ($n) (\d+)\s*$")){ $s=$m.Groups[2].Value;$name=@{off='Single-block request';cold='Cold RAM-cache request';warm='Warm RAM-cache request'}[$s];$hits=[int]$m.Groups[4].Value;if(($s -eq 'warm' -and $hits -ne 512) -or ($s -ne 'warm' -and $hits -ne 0)){continue};Sample $name 'ns/request' low "512 requests; hits=$hits" ((Num $m.Groups[3].Value)*1000) ([int]$m.Groups[1].Value)}}
 'storage' {foreach($m in [regex]::Matches($txt,"(?m)^(read \d+T|write \d+K) \(([^)]+)\): old=($n) ms \(($n) MiB/s\) -> new=($n) ms \(($n) MiB/s\), speedup=($n)x")){ $s=$m.Groups[1].Value;$w=$m.Groups[2].Value;Sample "LARP $s old" 'MiB/s' high $w (Num $m.Groups[4].Value) 1;Sample "LARP $s new" 'MiB/s' high $w (Num $m.Groups[6].Value) 1;Sample "LARP $s speedup" 'x' high $w (Num $m.Groups[7].Value) 1}}
 'range' {foreach($m in [regex]::Matches($txt,"(?m)^(.*?queries \(.*?\)): old\(RwLock\)=($n) ms -> new\(RangeSet\)=($n) ms, speedup=($n)x")){ $w=$m.Groups[1].Value;Sample 'LARP RangeSet old' ms low $w (Num $m.Groups[2].Value) 1;Sample 'LARP RangeSet new' ms low $w (Num $m.Groups[3].Value) 1;Sample 'LARP RangeSet speedup' x high $w (Num $m.Groups[4].Value) 1}}
 'look_costs' {foreach($m in [regex]::Matches($txt,"(?m)^(.+?): ($n) us a look")){Sample ('GPU look: '+$m.Groups[1].Value) 'us/look' low $m.Groups[1].Value (Num $m.Groups[2].Value) 1}}
 'pass_costs' {foreach($m in [regex]::Matches($txt,"(?m)^(.+?), ($n) us\s*$")){Sample ('GPU pass: '+$m.Groups[1].Value) us low $m.Groups[1].Value (Num $m.Groups[2].Value) 1}}
 'allocation_costs' {$shape=''; foreach($line in ($txt -split '\r?\n')){if($line -match '^-- (BC\d+ \d+x\d+)'){$shape=$Matches[1]};if($shape -and $line -match "^(.+?), (\d+) thread\(s\): (\d+) in ($n) ms, ($n) us each"){$s=$Matches[1];$threads=$Matches[2];$count=$Matches[3];$ms=Num $Matches[4];Sample "GPU alloc: $shape $s ${threads}T" 'us/op' low "$count operations; $shape; ${threads}T" ($ms*1000/[double]$count) 1}}}
 'layout' {foreach($m in [regex]::Matches($txt,"(?m)^(rust Layout::new|fortran layout \(one call each\)|fortran layout \(batch\)): ($n) ns per layout")){Sample ('Layout: '+$m.Groups[1].Value) 'ns/layout' low 'printed workload not specified' (Num $m.Groups[2].Value) 1};foreach($m in [regex]::Matches($txt,"(?m)^plan \(([^)]+)\): ($n) ns, (\d+) of (\d+) matched")){if($m.Groups[3].Value -eq $m.Groups[4].Value){Sample 'Layout plan' 'ns/plan' low $m.Groups[1].Value (Num $m.Groups[2].Value) 1}}}
 'alias' {foreach($m in [regex]::Matches($txt,"(?m)^(.+?): alias_of ($n) ns \((\d+) entries\); executor measuring pass (?:Some\(($n)\)|None) ns")){ $s=$m.Groups[1].Value;$w=$m.Groups[3].Value+' entries';Sample "Alias: $s" ns low $w (Num $m.Groups[2].Value) 1;if($m.Groups[4].Success){Sample "Alias executor: $s" ns low $w (Num $m.Groups[4].Value) 1}}}
 }
}
function Counter($txt,$pattern){if(-not $pattern){return $null};$m=[regex]::Matches($txt,$pattern);if($m.Count -ne 1 -or -not $m[0].Groups['count'].Success){return $null};[long]$m[0].Groups['count'].Value}
function Execute($plan,$rep){
 $status='';$reason='';$evidence='Not applicable';$r=$null;$native=$null;$fallback=$null;$ann=0;$ramObserved='';$observed='';$before=$samples.Count
 if(-not $bins.ContainsKey($plan.Bin)){$status='Unavailable';$reason='Build/discovery unavailable'}else{
  $b=$bins[$plan.Bin];if($plan.Test -notin $b.All){$status='Unavailable';$reason='Exact test absent'}else{
   $args2=@($plan.Test,'--exact','--show-output','--test-threads=1');if($plan.Test -in $b.Ignored){$args2+='--ignored'}
   $r=Run "$($plan.Config)-$($plan.Kind)-$($plan.Test)-$rep" $b.Exe $args2 $b.Root $configs[$plan.Config] $TestTimeoutSec -ObserveModules
   if($r.Timeout){$status='Timeout';$reason='Process exceeded limit'}elseif($r.Exit -ne 0){$status='Failed';$reason="Exit $($r.Exit)"}elseif($r.Text -notmatch 'test result: ok\.\s+1 passed;\s+0 failed;\s+0 ignored;'){$status='Invalid';$reason='Expected exactly one passed test'}elseif($r.Text -match '(?im)^.*(?:\bskipp(?:ed|ing)\b|no (?:compatible )?(?:D3D12 )?(?:device|adapter)|device unavailable).*$'){$status='Skipped';$reason='Skip/device message found; inspect log'}else{$status='Pass'}
   $ramMatches=@([regex]::Matches($r.Text,'(?im)Active texture RAM backend:\s*(REFERENCE|FORTRAN)')|ForEach-Object{$_.Groups[1].Value.ToUpperInvariant()});$ann=$ramMatches.Count;$ramObserved=(@($ramMatches|Sort-Object -Unique) -join ',')
   $native=Counter $r.Text $NativeCountPattern;$fallback=Counter $r.Text $FallbackCountPattern
   $observed=(@($r.Modules|ForEach-Object{"$($_.Name)=$($_.Path) [$($_.SHA256)]"}) -join '; ')
   if($plan.Config -match '^(FRAN|TILL)' -and $plan.Kind -in @('bc','ram')){
    $evidence='Requested BC7 only';$expectedRam=if($plan.Config.Contains('Fortran')){'FORTRAN'}else{'REFERENCE'}
    if($plan.Kind -eq 'ram' -and $ramObserved -ne $expectedRam){$status='Invalid';$reason="RAM backend expected $expectedRam; observed '$ramObserved'"}
    if($plan.Config.StartsWith('TILL')){
     $loaded=@($r.Modules|Where-Object{$_.Name -ieq 'fox_bc7_entropy.dll'});$matchLoaded=($loaded.Count -eq 1 -and $loaded[0].SHA256 -eq $prodHashes['fox_bc7_entropy.dll'])
     if($loaded.Count -gt 0 -and -not $matchLoaded){$status='Invalid';$reason='Observed native DLL hash/path ambiguity or mismatch';$evidence='Native DLL mismatch'}elseif($null -ne $native -and $native -gt 0 -and $null -ne $fallback -and $fallback -eq 0 -and $matchLoaded){$evidence='Native counter + observed DLL hash'}elseif($null -ne $fallback -and $fallback -gt 0){$evidence='Native fallback observed';if($status -eq 'Pass'){$status='Invalid';$reason='Nonzero native fallback'}}else{$evidence='Native execution unverified'}
    }elseif($null -ne $native -and $native -gt 0){$status='Invalid';$reason='FRAN unexpectedly reports native calls'}elseif($null -ne $native -and $native -eq 0){$evidence='Reference: zero native calls reported'}
    if($plan.Kind -eq 'ram' -and $ann -gt 1 -and -not $ReviewedTimedLogging){$evidence+='; repeated diagnostics, timing provisional'}
   }
   if($status -eq 'Pass' -and -not $plan.Correctness -and $rep -gt 0){ParseSamples $plan $rep $r $evidence;if($samples.Count -eq $before){$status='Invalid';$reason='No recognized timing output'}else{$status='Measured'}}
  }
 }
 $tests.Add([pscustomobject]@{Config=$plan.Config;Test=$plan.Test;Kind=$plan.Kind;Run=$rep;Status=$status;Reason=$reason;CommandId=if($r){$r.Id}else{''};Log=if($r){$r.Log}else{''};NativeCalls=$native;FallbackCalls=$fallback;RAMBackend=$ramObserved;BackendAnnouncements=$ann;Evidence=$evidence;ObservedModules=$observed;Samples=($samples.Count-$before)})
}
# All correctness gates before measurements; warmups excluded; reverse order on even rounds.
foreach($p in @($plans|Where-Object Correctness)){Execute $p 0}
$perf=@($plans|Where-Object{-not $_.Correctness});foreach($p in $perf){Execute $p 0}
for($i=1;$i -le $Repetitions;$i++){ $order=$perf.Clone();if($i%2 -eq 0){[array]::Reverse($order)};foreach($p in $order){Execute $p $i} }
# Reconcile expected metric families, including entirely missing tests.
foreach($s in @(128,256,512)){foreach($t in @('untabled','tabled')){Metric "IMDCT $s $t" 'ns/transform' low audio}}
foreach($s in @('BC1','BC4','BC7')){Metric "$s bulk throughput" 'MB/s' high bulk;Metric "$s bulk latency" 'ns/block' low bulk}
foreach($s in @('Single-block request','Cold RAM-cache request','Warm RAM-cache request')){Metric $s 'ns/request' low ram}
Metric 'XMA frame extraction' 'ns/frame' low xma;Metric 'XMA VLC lookup' 'ns/symbol' low xma;Metric 'XMA stereo decode' 'ns/frame' low xma
foreach($s in @('read 1T','read 8T','write 4K','write 64K')){foreach($t in @('old','new')){Metric "LARP $s $t" 'MiB/s' high storage};Metric "LARP $s speedup" x high storage}
Metric 'LARP RangeSet old' ms low range;Metric 'LARP RangeSet new' ms low range;Metric 'LARP RangeSet speedup' x high range
# Aggregate exactly once per process. Reject duplicate IDs, inconsistent workload, and incomplete RAM repeats.
$process=[Collections.Generic.List[object]]::new()
foreach($g in @($samples | Group-Object Metric,Config,Run)){
 $a=@($g.Group);$first=$a[0];$expected=if($metrics[$first.Metric].Group -eq 'ram'){5}else{1};$unique=@($a.Internal|Sort-Object -Unique);$work=@($a.Workload|Sort-Object -Unique)
 $valid=($a.Count -eq $expected -and $unique.Count -eq $expected -and $work.Count -eq 1 -and ($expected -ne 5 -or ($unique -join ',') -eq '1,2,3,4,5'))
 $process.Add([pscustomobject]@{Metric=$first.Metric;Config=$first.Config;Run=$first.Run;Workload=$first.Workload;InternalN=$a.Count;Median=if($valid){Median @($a.Value)}else{$null};Valid=$valid;Evidence=$first.Evidence;CommandId=$first.CommandId})
}
$process=@($process|Sort-Object Metric,Config,Run)
$stats=[Collections.Generic.List[object]]::new();$lookup=@{};$excelRows=@{}
foreach($metric in $metrics.Keys){
 $def=$metrics[$metric]
 foreach($config in $configs.Keys){
  $planned=@($plans|Where-Object{$_.Config -eq $config -and $_.Group -eq $def.Group -and -not $_.Correctness}).Count -gt 0
  $a=@($process|Where-Object{$_.Metric -eq $metric -and $_.Config -eq $config -and $_.Valid});$values=@($a|ForEach-Object{[double]$_.Median});$work=@($a|ForEach-Object{$_.Workload}|Sort-Object -Unique)
  $status=if(-not $planned){'Not applicable'}elseif($a.Count -eq 0){'N/A'}elseif($a.Count -ne $Repetitions -or $work.Count -ne 1){'Partial / inconsistent'}else{'Complete'}
  $ev=(@($a|ForEach-Object{$_.Evidence}|Sort-Object -Unique) -join '; ')
  $gate=@($tests|Where-Object{$_.Config -eq $config -and $_.Kind -eq 'none' -and $_.Status -ne 'Pass'}).Count -eq 0
  if($config -match '^(FRAN|TILL)' -and $def.Group -in @('bulk','ram','look_costs','pass_costs','allocation_costs','alias','layout')){
   # Do not conflate a selected configuration with actual native calls. GPU selection is not independently verified.
   $confirmed=if($def.Group -in @('bulk','ram')){($a.Count -gt 0 -and ($ev -notmatch 'unverified|Requested|fallback|provisional') -and ($ev -match 'Native counter|Reference: zero'))}else{$false}
   if($def.Group -in @('bulk','ram') -and -not $gate){$confirmed=$false}
  }else{$confirmed=$true}
  $eligible=($status -eq 'Complete' -and $confirmed -and $ReviewedEquivalentFixtures -and ($def.Group -ne 'ram' -or $ReviewedTimedLogging))
  $row=[pscustomobject]@{Metric=$metric;Unit=$def.Unit;Direction=$def.Direction;Config=$config;Expected=if($planned){$Repetitions}else{0};N=$a.Count;Workload=($work -join ' | ');Median=if($values.Count){Median $values}else{$null};Min=if($values.Count){($values|Measure-Object -Minimum).Minimum}else{$null};Max=if($values.Count){($values|Measure-Object -Maximum).Maximum}else{$null};Status=$status;BackendEvidence=$ev;Eligible=$eligible}
  $stats.Add($row);$lookup["$metric|$config"]=$row;$excelRows["$metric|$config"]=$stats.Count+1
 }
}
$pairs=@(@('FRAN','Foxhound'),@('TILL','Foxhound'),@('TILL','FRAN'),@('FRAN + Fortran','FRAN'),@('TILL + Fortran','TILL'),@('TILL + Fortran','FRAN + Fortran'),@('WOMBATVI audio','Foxhound'),@('LARP-AMD','Foxhound'),@('LARP-AMD','WOMBATVI audio'))
$comparison=[Collections.Generic.List[object]]::new();$deltas=[Collections.Generic.List[object]]::new()
foreach($metric in $metrics.Keys){
 $def=$metrics[$metric];$row=[ordered]@{Metric=$metric;Unit=$def.Unit;Direction=$def.Direction}
 foreach($config in $configs.Keys){$s=$lookup["$metric|$config"];$row[$config]=if($s.N){$s.Median}else{'N/A'}}
 foreach($pair in $pairs){$a=$lookup["$metric|$($pair[0])"];$b=$lookup["$metric|$($pair[1])"];$key="$($pair[0]) vs $($pair[1])";$pct=$null
  $reason=if($a.Status -ne 'Complete' -or $b.Status -ne 'Complete'){'Missing or partial'}elseif($a.Workload -ne $b.Workload){'Workload mismatch'}elseif($b.Median -le 0){'Zero baseline'}elseif(-not($a.Eligible -and $b.Eligible)){'Provisional: evidence/review incomplete'}else{'Eligible'}
  # Preserve provisional arithmetic separately; never present it as verified comparison.
  if($a.Status -eq 'Complete' -and $b.Status -eq 'Complete' -and $a.Workload -eq $b.Workload -and $b.Median -gt 0){$pct=if($def.Direction -eq 'high'){($a.Median-$b.Median)/$b.Median}else{($b.Median-$a.Median)/$b.Median}}
  $row[$key]=if($reason -eq 'Eligible'){$pct}else{'N/A'}
  $deltas.Add([pscustomobject]@{Metric=$metric;Candidate=$pair[0];Baseline=$pair[1];ObservedDelta=$pct;VerifiedDelta=if($reason -eq 'Eligible'){$pct}else{$null};Status=$reason})
 }
 $comparison.Add([pscustomobject]$row)
}
Note 'Comparison uses baseline-relative improvement: high=(candidate-baseline)/baseline; low=(baseline-candidate)/baseline. Positive is better. Provisional arithmetic is in Deltas, not in verified comparison columns.'
Note 'LARP internal old/new/speedup rows are not cross-engine measurements. Some GPU and native results remain provisional by design.'
Note 'Correctness tests cannot establish native counter execution in separate benchmark processes. Missing counters are not zero.'
$tables=[ordered]@{Comparison=$comparison;Statistics=$stats;Deltas=$deltas;ProcessSamples=$process;Samples=$samples;Tests=$tests;Commands=$commands;Environment=$envRows;DLLAudit=$dllRows;Notes=$notes}
foreach($name in $tables.Keys){$tables[$name] | Export-Csv -LiteralPath (Join-Path $run "$name.csv") -NoTypeInformation -Encoding utf8BOM}
# Optional native Excel workbook. CSVs stay authoritative if COM is unavailable.
function ColumnName([int]$i){$s='';while($i -gt 0){$i--; $s=[char](65+($i%26))+$s;$i=[int][math]::Floor($i/26)};$s}
function ExcelText($v){if($null -eq $v){return ''};if($v -is [bool]){return [int]$v};if($v -is [string]){if($v.Length -gt 32000){$v=$v.Substring(0,32000)+' [truncated; see CSV]'};return "'"+$v};return [double]$v}
function WriteSheet($sheet,$rows){
 $a=@($rows | ForEach-Object {$_});if(-not $a.Count){$sheet.Cells.Item(1,1)='No rows';return}
 $props=@($a[0].PSObject.Properties.Name);$n=$a.Count+1;$m=$props.Count;$data=[object[,]]::new($n,$m)
 for($j=0;$j -lt $m;$j++){$data[0,$j]=$props[$j]}
 for($i=0;$i -lt $a.Count;$i++){for($j=0;$j -lt $m;$j++){$data[($i+1),$j]=ExcelText $a[$i].($props[$j])}}
 $range=$sheet.Range('A1',("$(ColumnName $m)$n"));$range.Value2=$data
 $head=$sheet.Range('A1',("$(ColumnName $m)1"));$head.Font.Bold=$true;$head.Interior.Color=0x4B3120;$head.Font.Color=0xFFFFFF;$head.RowHeight=30;$head.WrapText=$true
 [void]$range.AutoFilter();[void]$range.Columns.AutoFit();for($j=1;$j -le $m;$j++){if($sheet.Columns.Item($j).ColumnWidth -gt 52){$sheet.Columns.Item($j).ColumnWidth=52}}
 $sheet.Activate();$sheet.Application.ActiveWindow.SplitRow=1;$sheet.Application.ActiveWindow.FreezePanes=$true
}
if(-not $NoExcel){
 $xl=$null;$wb=$null
 try{
  $xl=New-Object -ComObject Excel.Application;$xl.Visible=$false;$xl.DisplayAlerts=$false;$wb=$xl.Workbooks.Add();while($wb.Worksheets.Count -gt 1){$wb.Worksheets.Item($wb.Worksheets.Count).Delete()}
  $sheets=@{};$first=$true
  foreach($name in $tables.Keys){if($first){$sh=$wb.Worksheets.Item(1);$first=$false}else{$sh=$wb.Worksheets.Add([Type]::Missing,$wb.Worksheets.Item($wb.Worksheets.Count))};$sh.Name=$name;$sheets[$name]=$sh;WriteSheet $sh $tables[$name]}
  # Statistics medians/min/max/count are live over the valid ProcessSamples rows; formulas use contiguous sorted spans.
  $psRows=@{};for($i=0;$i -lt $process.Count;$i++){ $p=$process[$i];$k="$($p.Metric)|$($p.Config)";if(-not $psRows.ContainsKey($k)){$psRows[$k]=[Collections.Generic.List[int]]::new()};$psRows[$k].Add($i+2) }
  $sh=$sheets.Statistics
  for($i=0;$i -lt $stats.Count;$i++){$s=$stats[$i];$r=$i+2;$k="$($s.Metric)|$($s.Config)";if($psRows.ContainsKey($k)){$idx=$psRows[$k];$refs="ProcessSamples!F$($idx[0]):F$($idx[$idx.Count-1])";$sh.Cells.Item($r,6).Formula="=COUNT($refs)";foreach($c in @(8,9,10)){$fn=@{8='MEDIAN';9='MIN';10='MAX'}[$c];$sh.Cells.Item($r,$c).Formula=('=IF(COUNT({0})=0,"",{1}({0}))' -f $refs,$fn)}}}
  $sh.Range("H2:J$($stats.Count+1)").NumberFormat='0.000'
  $sh=$sheets.Comparison;$r=1
  foreach($metric in $metrics.Keys){$r++;$c=3;foreach($config in $configs.Keys){$c++;$sr=$excelRows["$metric|$config"];$sh.Cells.Item($r,$c).Formula=('=IF(Statistics!F{0}=0,"N/A",Statistics!H{0})' -f $sr)}
   foreach($pair in $pairs){$c++;$ar=$excelRows["$metric|$($pair[0])"];$br=$excelRows["$metric|$($pair[1])"];$op=if($metrics[$metric].Direction -eq 'high'){"(Statistics!H$ar-Statistics!H$br)"}else{"(Statistics!H$br-Statistics!H$ar)"};$sh.Cells.Item($r,$c).Formula=('=IF(AND(Statistics!M{0}=1,Statistics!M{1}=1,Statistics!F{0}=Statistics!E{0},Statistics!F{1}=Statistics!E{1},Statistics!G{0}=Statistics!G{1},Statistics!H{1}>0),{2}/Statistics!H{1},"N/A")' -f $ar,$br,$op)}
  }
  $sh.Range("D2:J$($comparison.Count+1)").NumberFormat='0.000';$sh.Range("K2:S$($comparison.Count+1)").NumberFormat='0.00%'
  $sh=$sheets.Deltas;if($deltas.Count){$sh.Range("D2:E$($deltas.Count+1)").NumberFormat='0.00%'}
  $sheets.Comparison.Activate();$xl.CalculateFull();$path=Join-Path $run 'Foxhound-WOMBATVI-LARP-V4.xlsx';$wb.SaveAs($path,51);Write-Host "EXCEL: $path"
 }catch{Write-Warning "Excel export failed; CSVs are intact: $_"}finally{if($wb){try{$wb.Close($false)}catch{}};if($xl){try{$xl.Quit()}catch{}};[GC]::Collect();[GC]::WaitForPendingFinalizers()}
}
Write-Host "RESULTS: $run"
$tests | Group-Object Status | Select-Object Name,Count | Format-Table -AutoSize | Out-Host
