# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
#requires -Version 7.0
<#
.SYNOPSIS
Join the declared asset profiles to observations from stock room tests.
.DESCRIPTION
Use a new directory for each build. Run only on artifacts of successful tests.
A sprite or clip sample records CPU submission. It cannot certify GPU visibility,
natural timing, correct targeting, termination or coverage of other maps.
Only report mode/profile pairs actually observed. A profile never visited in a
room gets one InventoryOnly group, independent of how many modes exist.
GateMatched indicates an authorized style check, independent of pixel visibility.
-RequireClean checks that each mode and each declared profile was observed,
with no unmatched actions or recorded refusals. Unsampled declarations stay
visible in the summary. This switch does not require a mode by profile grid.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$Directory,
    [switch]$RequireClean
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$directoryPath = (Resolve-Path -LiteralPath $Directory).Path
$manifest = Join-Path $directoryPath 'inventory.tsv'
$tab = [char]9
$rows = [System.Collections.Generic.Dictionary[string,int]]::new([StringComparer]::Ordinal)
$rejected = [System.Collections.Generic.List[string]]::new()
$traces = @(Get-ChildItem -LiteralPath $directoryPath -File -Filter 'witness-*.tsv')
$modes = @('Battle', 'FreeForAll')
$visited = [System.Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
$profiles = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
foreach ($trace in $traces) {
    $lineNumber = 0
    foreach ($line in [IO.File]::ReadLines($trace.FullName)) {
        $lineNumber++
        if ($lineNumber -eq 1) {
            if ($line.Split($tab)[3] -cne 'Profile') { throw "Invalid witness header $($trace.Name)" }
            continue
        }
        $fields = $line.Split($tab)
        if ($fields.Length -ne 15 -or $fields[1] -cnotin $modes) {
            throw "Invalid witness $($trace.Name) at line $lineNumber"
        }
        $key = $fields[1, 3, 5, 6, 7] -join $tab
        $bit = switch -CaseSensitive ($fields[8]) {
            'Event' { 1 }
            'Transparent' { 2 }
            'Sprite' { 4 }
            'Clip' { 8 }
            'Gate' { 16 }
            'Rejected' { $rejected.Add($line); 0 }
            default { throw "Invalid evidence $($fields[8])" }
        }
        if (-not $bit) { continue }
        $profile = $fields[3]
        if (-not $visited.ContainsKey($profile)) {
            $visited[$profile] = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
        }
        [void]$visited[$profile].Add($fields[1])
        if ($rows.ContainsKey($key)) { $rows[$key] = $rows[$key] -bor $bit }
        else { $rows[$key] = $bit }
    }
}

$totals = [ordered]@{}
$joined = [Text.StringBuilder]::new()
$header = $null
$probed = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
foreach ($line in [IO.File]::ReadLines($manifest)) {
    if ($null -eq $header) {
        if ($line.Split($tab)[0] -cne 'Profile') { throw 'Invalid manifest header' }
        $header = $line
        [void]$joined.AppendLine("Mode$($tab)Evidence$($tab)$header")
        continue
    }
    $fields = $line.Split($tab)
    if ($fields.Length -ne 14) { throw "Invalid manifest row $line" }
    $profile = $fields[0]
    if ([string]::IsNullOrWhiteSpace($profile)) { throw 'Empty profile' }
    [void]$profiles.Add($profile)
    $observed = if ($visited.ContainsKey($profile)) { $visited[$profile] } else { 'InventoryOnly' }
    foreach ($mode in $observed) {
        $key = $mode + $tab + ($fields[0..3] -join $tab)
        $value = if ($rows.ContainsKey($key)) { $rows[$key] } else { 0 }
        [void]$probed.Add($key)
        $state = if ($value -band 4) { 'SpriteSample' }
            elseif ($value -band 8) { 'ClipSample' }
            elseif ($value -band 16) { 'GateMatched' }
            elseif ($value -band 2) { 'TransparentOnly' }
            elseif ($value -band 1) { 'EventOnly' }
            elseif ($fields[4] -eq 'AuthoredHidden') { 'AuthoredHidden' }
            elseif ($fields[4] -eq 'OptionalAbsent') { 'OptionalAbsent' }
            elseif ($fields[2] -match '^Alternate$') { 'NoProbe' }
            else { 'NoSample' }
        $group = $mode + '/' + $profile
        if (-not $totals.Contains($group)) {
            $totals[$group] = [ordered]@{
                Mode = $mode; Profile = $profile; Rows = 0
                SpriteSample = 0; ClipSample = 0; EventOnly = 0; GateMatched = 0; TransparentOnly = 0
                AuthoredHidden = 0; OptionalAbsent = 0; NoProbe = 0; NoSample = 0
            }
        }
        $totals[$group].Rows++
        $totals[$group][$state]++
        [void]$joined.AppendLine($mode + $tab + $state + $tab + $line)
    }
}
if ($profiles.Count -eq 0) { throw 'Empty animation inventory' }
foreach ($profile in $visited.Keys) {
    if (-not $profiles.Contains($profile)) { throw "Unknown recorded profile $profile" }
}
$summary = @($totals.Values | ForEach-Object { [PSCustomObject]$_ } | Sort-Object Mode, Profile)
$summary | Export-Csv -LiteralPath (Join-Path $directoryPath 'summary.tsv') -Delimiter $tab
[IO.File]::WriteAllText((Join-Path $directoryPath 'coverage.tsv'), $joined.ToString())
[IO.File]::WriteAllLines((Join-Path $directoryPath 'rejected.tsv'), $rejected)
$extra = [System.Collections.Generic.List[string]]::new()
foreach ($key in ($rows.Keys | Sort-Object -CaseSensitive)) {
    if (-not $probed.Contains($key)) { $extra.Add($key) }
}
[IO.File]::WriteAllLines((Join-Path $directoryPath 'unmatched.tsv'), $extra)
Write-Host "Room captures $($traces.Count), rejection records $($rejected.Count), unmatched actions $($extra.Count)"
$summary | Format-Table -AutoSize
# Count each observation once per distinct value. The same tick can be drawn
# more than once, so never add stage samples to infer lost entities or pixels.
$capacity = [ordered]@{}
foreach ($line in $rejected) {
    $fields = $line.Split($tab)
    $stage = $fields[7]
    if ($fields[5] -cne 'Scene' -or $fields[6] -cne 'Capacity' -or
        !$stage -or $fields[9] -cnotmatch '^[1-9][0-9]*$') {
        throw "Invalid capacity record $line"
    }
    if (!$capacity.Contains($stage)) {
        $capacity[$stage] = [ordered]@{ Stage = $stage; Records = 0; Peak = [uint64]0 }
    }
    $capacity[$stage].Records++
    $capacity[$stage].Peak = [Math]::Max([uint64]$capacity[$stage].Peak, [uint64]$fields[9])
}
$limits = @($capacity.Values | ForEach-Object { [PSCustomObject]$_ } | Sort-Object Stage)
if ($limits.Count) { $limits | Format-Table -AutoSize }
if ($RequireClean) {
    $missingModes = @($modes | Where-Object { $_ -cnotin $summary.Mode })
    $unvisited = @($summary | Where-Object Mode -CEQ 'InventoryOnly' | ForEach-Object Profile)
    if ($rejected.Count -or $extra.Count -or $missingModes.Count -or $unvisited.Count) {
        throw ("Animation audit incomplete. Rejections={0}, unmatched={1}, missing modes={2}, unvisited profiles={3}" -f
            $rejected.Count, $extra.Count, ($missingModes -join ','), ($unvisited -join ','))
    }
}
