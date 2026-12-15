# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

# Cargo's text filters match substrings anywhere in a module path. Classify
# the leaf once, then give libtest the complete, exact names for this binary.
function Get-IgnoredTests([switch] $Scale) {
    [string[]] $scope = if ($Scale) { '--release', '-p', 'engine-sim', '--test', 'topology_and_objects' } else { '--workspace' }
    $json = & cargo test --locked --no-run --message-format=json @scope
    if ($LASTEXITCODE -ne 0) { throw 'Cannot compile test inventory' }
    $artifacts = @($json | ForEach-Object {
        $item = $_ | ConvertFrom-Json
        if ($item.reason -eq 'compiler-artifact' -and $item.profile.test -and $item.executable) { $item }
    } | Sort-Object executable -Unique)
    if (!$artifacts.Count) { throw 'No test executables discovered' }
    $counts = @{ gpu = 0; retail = 0; font = 0; scale = 0 }
    foreach ($artifact in $artifacts) {
        $exe = $artifact.executable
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
            if ($kind -eq 'scale' -and $artifact.target.name -ne 'topology_and_objects') {
                throw "Scale test outside the Release scale target: $name ($exe)"
            }
            $counts[$kind]++
            [pscustomobject]@{ Exe = $exe; Tier = $kind; Name = $name }
        }
    }
    if (!$counts.scale -or (!$Scale -and (!$counts.gpu -or !$counts.retail -or !$counts.font))) {
        throw "Incomplete ignored test inventory: $($counts | ConvertTo-Json -Compress)"
    }
    Write-Host "Ignored tests: gpu=$($counts.gpu) retail=$($counts.retail) font=$($counts.font) scale=$($counts.scale)"
}

function Invoke-IgnoredTests(
    [ValidateSet('gpu','retail','scale')] [string] $Tier,
    [object[]] $Inventory = $(Get-IgnoredTests -Scale:($Tier -eq 'scale')),
    [switch] $IncludeFont
) {
    $tests = @($Inventory | Where-Object {
        $_.Tier -eq $Tier -or ($IncludeFont -and $_.Tier -eq 'font')
    })
    if (!$tests.Count) { throw "No ignored tests selected for $Tier" }
    $saved = $env:VERA_TEST_ARTIFACT_DIR
    $root = if ($saved) { Join-Path $saved ("$Tier-" + [guid]::NewGuid().ToString('N')) }
    try {
        foreach ($run in ($tests | Group-Object Exe)) {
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
