# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

#requires -Version 7.0
# Cargo's text filters match substrings anywhere in a module path. Classify
# the leaf once, then give libtest the complete, exact names for this binary.
function Get-IgnoredTests([switch] $Scale, [switch] $ClientOnly) {
    [string[]] $scope = if ($Scale) {
        '--release', '-p', 'engine-sim', '--test', 'topology_and_objects'
    } elseif ($ClientOnly) {
        '-p', 'engine-client'
    } else {
        '--workspace'
    }
    $json = & cargo test --locked --no-run --message-format=json-render-diagnostics @scope
    if ($LASTEXITCODE -ne 0) { throw 'Cannot compile test inventory' }
    $artifacts = @($json | ForEach-Object {
        if ($_ -cnotmatch '"executable"\s*:\s*"') { return }
        $item = $_ | ConvertFrom-Json
        if ($item.reason -eq 'compiler-artifact' -and $item.profile.test -and $item.executable) { $item }
    } | Sort-Object executable -Unique)
    if (!$artifacts.Count) { throw 'No test executables discovered' }
    $counts = @{ gpu = 0; retail = 0; font = 0; scale = 0 }
    foreach ($artifact in $artifacts) {
        $exe = $artifact.executable
        $owner = Split-Path -Leaf (Split-Path -Parent $artifact.manifest_path)
        $listing = & $exe --list --ignored
        if ($LASTEXITCODE -ne 0) { throw "Could not list ignored tests: $exe" }
        foreach ($line in $listing) {
            if ($line -cnotmatch '^(.+): test$') { continue }
            $name = $Matches[1]
            $leaf = ($name -split '::')[-1]
            if ($leaf -cnotmatch '^(gpu|retail|font|scale)_.+$') {
                throw "Ignored test must start with gpu_, retail_, font_, or scale_: $name ($exe)"
            }
            $kind = $Matches[1]
            if ($kind -eq 'scale' -and ($owner -ne 'engine-sim' -or $artifact.target.name -ne 'topology_and_objects')) {
                throw "Scale test outside the Release scale target: $name ($exe)"
            }
            if ($kind -ne 'scale' -and $owner -ne 'engine-client') {
                throw "Ignored test outside the client discovery scope: $name ($exe)"
            }
            $counts[$kind]++
            [pscustomobject]@{ Exe = $exe; Tier = $kind; Name = $name }
        }
    }
    if ((!$ClientOnly -and !$counts.scale) -or (!$Scale -and (!$counts.gpu -or !$counts.retail -or !$counts.font))) {
        throw "Incomplete ignored test inventory: $($counts | ConvertTo-Json -Compress)"
    }
    $tiers = if ($Scale) { 'scale' } elseif ($ClientOnly) { 'gpu','retail','font' } else { 'gpu','retail','font','scale' }
    $summary = ($tiers | ForEach-Object { "$_=$($counts[$_])" }) -join ' '
    Write-Host "Ignored tests ($($artifacts.Count) binaries): $summary"
}

# Validate every substring before running anything. A typo must not
# silently turn a requested regression into a successful zero-test run.
function Select-IgnoredTests([object[]] $Inventory, [string[]] $Filter) {
    if (!$Filter.Count) { throw 'Empty ignored test filter' }
    $selected = [Collections.Generic.HashSet[object]]::new()
    foreach ($term in ($Filter -split ',')) {
        if ([string]::IsNullOrWhiteSpace($term)) { throw 'Empty ignored test filter' }
        $found = @($Inventory | Where-Object { $_.Name.Contains($term.Trim()) })
        if (!$found.Count) { throw "No ignored test matches '$term' in the requested tiers." }
        foreach ($test in $found) { $null = $selected.Add($test) }
    }
    $Inventory | Where-Object { $selected.Contains($_) }
}

function Invoke-IgnoredTests(
    [ValidateSet('gpu','retail','scale')] [string] $Tier,
    [object[]] $Inventory
) {
    if (!$Inventory.Count) { throw "No ignored tests selected for $Tier" }
    $saved = $env:VERA_TEST_ARTIFACT_DIR
    $root = if ($saved) { Join-Path $saved ("$Tier-" + [guid]::NewGuid().ToString('N')) }
    try {
        foreach ($run in ($Inventory | Group-Object Exe)) {
            if ($root) {
                $env:VERA_TEST_ARTIFACT_DIR = Join-Path $root ([IO.Path]::GetFileNameWithoutExtension($run.Name))
                New-Item -ItemType Directory -Force -Path $env:VERA_TEST_ARTIFACT_DIR | Out-Null
            }
            $names = @($run.Group.Name)
            & $run.Name --ignored --exact --nocapture --test-threads=1 @names
            if ($LASTEXITCODE -ne 0) { throw "Ignored tests failed: $($run.Name)" }
        }
    } finally { $env:VERA_TEST_ARTIFACT_DIR = $saved }
}
