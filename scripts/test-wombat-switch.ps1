# SPDX-License-Identifier: AGPL-3.0-or-later
# WOMBAT.BOOL: tests of scripts/WombatSwitch.ps1 (every accepted and rejected
# spelling; the same table as wombatvi_formats::switch and
# native/common/wombat_switch.h), and a parse of the scripts that use it.
# Runs in PowerShell 7 and Windows PowerShell 5.1. Exit 0: all passed.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'WombatSwitch.ps1')
$failures = 0
function Expect($Value, $Want) {
    try { $got = ConvertFrom-WombatSwitch -Value $Value -Name 'TEST' } catch { $got = 'rejected' }
    if ($got -ne $Want -or ($null -eq $got) -ne ($null -eq $Want)) {
        Write-Host "FAIL: '$Value' -> $got, expected $Want"
        $script:failures++
    }
}
$a = [char]0x00E5; $A = [char]0x00C5; $ae = [char]0x00C4
foreach ($v in 'TILL', 'till', 'Till', 'tIlL', ' TILL ', "`tTILL`n", '1', ' 1 ', 'on', 'ON', 'true', 'True', 'yes', 'YES') { Expect $v $true }
foreach ($v in 'FRAN', 'fran', 'Fran', 'fRaN', ' FRAN ', "FR${A}N", "fr${a}n", "Fr${a}n", "fR${a}N", " FR${A}N`t", '0', ' 0 ', 'off', 'OFF', 'false', 'False', 'no', 'NO') { Expect $v $false }
foreach ($v in '', ' ', "`t") { Expect $v $null }
Expect $null $null
foreach ($v in '2', '00', '01', '10', '-1', 'TIL', 'TILLL', 'FRANN', 'FRA', 'FR AN', 'enabled', 'disabled', 'y', 'n', 't', 'f', 'TILL1', "FR${ae}N", "FRAN${A}") { Expect $v 'rejected' }
if ((ConvertTo-WombatSwitch -On $true) -ne 'TILL' -or (ConvertTo-WombatSwitch -On $false) -ne 'FRAN') { Write-Host 'FAIL: ConvertTo-WombatSwitch'; $failures++ }
# Environment variables.
$name = 'WOMBATVI_SWITCH_TEST_ONLY_PS'
[Environment]::SetEnvironmentVariable($name, "fr${a}n")
if ((Get-WombatSwitch $name) -ne $false) { Write-Host 'FAIL: Get-WombatSwitch fran'; $failures++ }
[Environment]::SetEnvironmentVariable($name, 'maybe')
try { Get-WombatSwitch $name | Out-Null; Write-Host 'FAIL: maybe accepted'; $failures++ } catch { }
[Environment]::SetEnvironmentVariable($name, $null)
if ($null -ne (Get-WombatSwitch $name)) { Write-Host 'FAIL: unset'; $failures++ }
# The scripts that use it parse.
$repo = Split-Path -Parent $PSScriptRoot
foreach ($script in 'scripts/Launch-WOMBATVI-Experimental.ps1', 'scripts/build-wombatvi-experimental.ps1', 'scripts/WombatSwitch.ps1', 'crates/experimental-memory/tests/compare-reference.ps1') {
    $errors = $null
    [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $repo $script), [ref]$null, [ref]$errors) | Out-Null
    if ($errors) { Write-Host "FAIL: $script does not parse: $($errors[0])"; $failures++ }
}
# The launcher's switch parameters take exactly the canonical and legacy spellings.
$ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $repo 'scripts/Launch-WOMBATVI-Experimental.ps1'), [ref]$null, [ref]$null)
foreach ($p in $ast.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -in 'Backend', 'Preload', 'PreloadCache', 'NativeDetile', 'RamOffload' }) {
    $set = ($p.Attributes | Where-Object { $_.TypeName.Name -eq 'ValidateSet' }).PositionalArguments | ForEach-Object { $_.Value }
    if (($set -join ',') -cne ($script:WombatSwitchSpellings -join ',') -or $p.DefaultValue.Value -cne 'FRAN') {
        Write-Host "FAIL: -$($p.Name.VariablePath.UserPath) takes $($set -join ',') default $($p.DefaultValue.Value)"; $failures++
    }
}
if ($failures) { Write-Host "$failures failure(s)"; exit 1 }
Write-Host "WombatSwitch.ps1: TILL/FRAN/FR${A}N, legacy and rejected spellings, launcher parameters: PASS ($($PSVersionTable.PSVersion))"
