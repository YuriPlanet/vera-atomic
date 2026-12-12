# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
#requires -Version 7.0
param(
    [Parameter(Mandatory)][string] $Directory,
    [string] $ReferenceDirectory,
    [ValidateSet('standard','full')][string] $Suite = 'standard'
)
$ErrorActionPreference = 'Stop'
$plan = & "$PSScriptRoot/scale-plan.ps1" -Suite $Suite
$root = (Resolve-Path -LiteralPath $Directory).Path

function Assert-SameFile([string] $First, [string] $Second) {
    if (![Linq.Enumerable]::SequenceEqual([IO.File]::ReadAllBytes($First), [IO.File]::ReadAllBytes($Second))) {
        throw "Byte mismatch: $First vs $Second"
    }
}
function Assert-Baseline([string] $File, [string] $Expected) {
    $digest = (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($digest -cne $Expected) { throw "SHA256 mismatch for $File (expected $Expected, found $digest)" }
}
function Get-TransformHash([string] $Folder) {
    $log = Get-Content -LiteralPath (Join-Path $Folder 'transform.log') -Raw
    $hits = [regex]::Matches($log,'\bfull_world_transform=([0-9a-f]{16})\b')
    if ($hits.Count -ne 1) { throw "Expected one transform hash in $Folder" }
    $hits[0].Groups[1].Value
}

$other = if ($ReferenceDirectory) { (Resolve-Path -LiteralPath $ReferenceDirectory).Path }
foreach ($folder in @($root, $other) | Where-Object { $_ }) {
    foreach ($profile in $plan.Profiles) {
        $file = Join-Path $folder "$($profile.Stem).hashes"
        $frames = [IO.File]::ReadAllLines($file)
        if ($frames.Length -ne 500 -or ($frames -cnotmatch '^[0-9a-f]{16}$')) { throw "Invalid 500-frame stream: $file" }
        if ($profile.Scene) {
            $base = Join-Path $folder "m54-$($profile.Scene)-1-off.hashes"
            if ($file -ne $base) { Assert-SameFile $base $file }
            else { Assert-Baseline $base $plan.Baseline.streams[$profile.Scene] }
        }
        if ($folder -ne $root) { Assert-SameFile $file (Join-Path $root "$($profile.Stem).hashes") }
    }
    foreach ($entry in $plan.Goldens) {
        $stem = Join-Path $folder $entry.Stem
        $file = "$stem.vareplay"
        if ($entry.Workers -eq 1) { Assert-Baseline $file $plan.Baseline.recordings[$entry.Name] }
        else { Assert-SameFile $file (Join-Path $folder "goldens/1/$($entry.Name).vareplay") }
        $log = Get-Content -LiteralPath "$stem-verify.log" -Raw
        if ($log -cnotmatch "\bverified_frames=500\b.*\bfinal_hash=$($entry.Final)\b") {
            throw "Golden verification missing or divergent: $stem"
        }
        if ($folder -ne $root) { Assert-SameFile $file (Join-Path $root "$($entry.Stem).vareplay") }
    }
    $objects = Join-Path $folder 'objects.vareplay'
    if ((Get-Item -LiteralPath $objects).Length -le 0) { throw "Empty replay: $objects" }
    $hash = Get-TransformHash $folder
    if ($folder -eq $root) { $referenceHash = $hash }
    else {
        Assert-SameFile $objects (Join-Path $root 'objects.vareplay')
        if ($hash -cne $referenceHash) { throw "Transform hash mismatch: $hash vs $referenceHash" }
    }
    Write-Host "Verified $folder ($Suite): $($plan.Profiles.Count) streams, $($plan.Goldens.Count) golden replays, objects and transform=$hash"
}
