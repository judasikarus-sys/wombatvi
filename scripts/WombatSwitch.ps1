# SPDX-License-Identifier: AGPL-3.0-or-later
# WOMBAT.BOOL: WOMBATVI on/off switch values for PowerShell, as
# wombatvi_formats::switch and native/common/wombat_switch.h read them.
# Original WOMBATVI code, 2026-12-07. Dot-source it.
#
#   TILL                on  (canonical; what launchers write)
#   FRAN, FRÅN          off (canonical)
#   1 On True Yes       on  (legacy, accepted; not for new configurations)
#   0 Off False No      off (legacy)
#   unset, empty        $null: the default applies
#   anything else       an error (never silently on or off)
# Case and surrounding white space are ignored.

# 'FRÅN' from its code point: Windows PowerShell 5.1 reads a script without a
# byte order mark in the ANSI code page.
$script:WombatFranAlt = 'FR' + [char]0x00C5 + 'N'
$script:WombatOn = @('TILL', '1', 'on', 'true', 'yes')
$script:WombatOff = @('FRAN', $script:WombatFranAlt, '0', 'off', 'false', 'no')

# The spellings a [ValidateSet()] of a launcher switch parameter takes.
$script:WombatSwitchSpellings = @('TILL', 'FRAN', $script:WombatFranAlt, 'On', 'Off')

function ConvertFrom-WombatSwitch {
    [CmdletBinding()]
    [OutputType([bool])]
    param(
        [AllowNull()][AllowEmptyString()][string]$Value,
        [string]$Name = 'switch'
    )
    if ($null -eq $Value) { return $null }
    $v = $Value.Trim()
    if ($v.Length -eq 0) { return $null }
    # -contains compares case-insensitively (invariant culture: Å/å too).
    if ($script:WombatOn -contains $v) { return $true }
    if ($script:WombatOff -contains $v) { return $false }
    throw "$Name='$Value' is not an on/off value: use TILL or FRAN (legacy 1/0 accepted)."
}

function ConvertTo-WombatSwitch {
    [CmdletBinding()]
    [OutputType([string])]
    param([Parameter(Mandatory)][bool]$On)
    if ($On) { 'TILL' } else { 'FRAN' }
}

# What environment variable $Name asks for: $true, $false, or $null (unset or
# empty); an error for any other value.
function Get-WombatSwitch {
    [CmdletBinding()]
    param([Parameter(Mandatory)][string]$Name)
    ConvertFrom-WombatSwitch -Value ([Environment]::GetEnvironmentVariable($Name)) -Name $Name
}
