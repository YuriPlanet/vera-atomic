# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
#requires -Version 7.0
param([ValidateSet('standard','full')][string] $Suite = 'standard')

$ErrorActionPreference = 'Stop'
$baseline = Get-Content "$PSScriptRoot/../baselines/scale-hashes.json" -Raw | ConvertFrom-Json -AsHashtable
if ($baseline.format -cne (& "$PSScriptRoot/format-header.ps1")) { throw 'Stale scale baseline format' }

# Both execution and comparison consume the same explicit list of expected
# outputs. Never infer the matrix from files that happened to be uploaded.
$workers = 1, 4, 8
$scenes = 'mixed', 'fog'
$suites = 'movement-lifecycle', 'combat'
foreach ($pair in @(@('streams', $scenes), @('recordings', $suites))) {
    $entries = $baseline[$pair[0]]
    if ($entries.Count -ne $pair[1].Count) { throw "Unexpected baseline inventory for $($pair[0])" }
    foreach ($key in $pair[1]) {
        if ($entries[$key] -cnotmatch '^[0-9a-f]{64}$') { throw "Missing or invalid SHA256 for $key" }
    }
}
$profiles = @(
    foreach ($scene in $scenes) {
        foreach ($count in $workers) {
            foreach ($observer in 'off', 'on') {
                $name = "m54-$scene-$count-$observer"
                [pscustomobject]@{ Name = $name; Stem = $name; Scene = $scene; Pack = $false }
                if ($observer -eq 'off') {
                    [pscustomobject]@{ Name = $name; Stem = "vrules/$name"; Scene = $scene; Pack = $true }
                }
                if ($Suite -eq 'full' -and $count -gt 1) {
                    [pscustomobject]@{ Name = "$name-serial"; Stem = "$name-serial"; Scene = $scene; Pack = $false }
                }
            }
        }
    }
    $other = @('objects','subcell')
    if ($Suite -eq 'full') { $other += 'mixed','burst','status','production','abilities','yielding' }
    foreach ($name in $other) {
        [pscustomobject]@{ Name = $name; Stem = $name; Scene = $null; Pack = $false }
    }
)
$goldens = foreach ($name in $suites) {
    $file = "$PSScriptRoot/../../crates/engine-client/tests/fixtures/$name-hashes.txt"
    $frames = @(Get-Content -LiteralPath $file)
    if ($frames.Count -ne 500 -or ($frames -cnotmatch '^[0-9a-f]{16}$')) { throw "Invalid golden frames: $name" }
    foreach ($count in $workers) {
        [pscustomobject]@{
            Name = $name; Workers = $count; Stem = "goldens/$count/$name"; Final = $frames[-1]
        }
    }
}
[pscustomobject]@{ Scenes = $scenes; Profiles = $profiles; Goldens = $goldens; Baseline = $baseline }
