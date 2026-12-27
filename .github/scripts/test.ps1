# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

#requires -Version 7.0
param(
    [ValidateNotNullOrEmpty()] [string[]] $Tier = 'ci',
    [string] $Binary,
    [string] $OutputDirectory,
    [ValidateSet('standard', 'full')] [string] $Suite = 'standard',
    [switch] $IncludeFont
)

$ErrorActionPreference = 'Stop'
$workspaceRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
. (Join-Path $PSScriptRoot 'ignored-tests.ps1')

function Invoke-Native([string] $Command, [string[]] $Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Command failed with exit code $LASTEXITCODE" }
}

function Invoke-WorkspaceTests {
    # Captures can request GPU work inside otherwise headless tests.
    $savedArtifacts = $env:VERA_TEST_ARTIFACT_DIR
    try {
        Remove-Item Env:VERA_TEST_ARTIFACT_DIR -ErrorAction SilentlyContinue
        & "$PSScriptRoot/check-docs.ps1"
        & "$PSScriptRoot/check-workspace.ps1"
        # Check baseline metadata and fixture shape without starting a scale run.
        & "$PSScriptRoot/scale-plan.ps1" -Suite full | Out-Null
        Invoke-Native cargo @('fmt', '--all', '--', '--check')
        Invoke-Native cargo @('clippy', '--workspace', '--all-targets', '--locked', '--', '-D', 'warnings')
        Invoke-Native cargo @('test', '--workspace', '--locked')
    } finally { $env:VERA_TEST_ARTIFACT_DIR = $savedArtifacts }
    $dependencies = & cargo tree --locked -p engine-client --no-default-features --features app --edges normal --prefix none
    if ($LASTEXITCODE -ne 0) { throw 'cargo tree failed' }
    if ($dependencies -match '^(wgpu(?:-[^ ]+)?|winit|cpal|alsa(?:-sys)?|rodio|symphonia(?:-[^ ]+)?) ') { throw 'Headless build includes interactive dependencies' }
    Invoke-Native cargo @('build', '--locked', '-p', 'engine-client', '--no-default-features', '--features', 'app', '--bin', 'vera-headless', '--bin', 'vera-yr')
    $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $headless = Join-Path $targetDir ('debug/vera-headless' + $(if ($IsWindows) { '.exe' }))
    & (Join-Path $PSScriptRoot 'test-profiles.ps1') -Headless $headless
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('vera-test-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $temp | Out-Null
    try {
        $packReplay = Join-Path $temp 'skirmish-pack.vareplay'
        Invoke-Native $headless @('run', '--scenario', 'skirmish-pack', '10')
        Invoke-Native $headless @('record', '--scenario', 'skirmish-pack', $packReplay, '10')
        Invoke-Native $headless @('verify', '--scenario', 'skirmish-pack', $packReplay)
        foreach ($scenario in 'movement-lifecycle', 'combat') {
            $replay = Join-Path $temp "$scenario.vareplay"
            Invoke-Native $headless @('record', '--suite', $scenario, $replay)
            Invoke-Native $headless @('verify', '--suite', $scenario, $replay)
        }
    } finally {
        foreach ($name in 'skirmish-pack.vareplay', 'movement-lifecycle.vareplay', 'combat.vareplay') {
            Remove-Item -LiteralPath (Join-Path $temp $name) -Force -ErrorAction SilentlyContinue
        }
        Remove-Item -LiteralPath $temp -Force -ErrorAction SilentlyContinue
    }
}

# Accept both PowerShell arrays and a comma-separated argument to pwsh -File.
[string[]] $tiers = $Tier -split ','
foreach ($name in $tiers) {
    if ($name -notin 'ci', 'gpu', 'retail', 'scale') { throw "Unknown tier '$name'. Use ci, gpu, retail or scale." }
}
Push-Location -LiteralPath $workspaceRoot
try {
    if ('scale' -in $tiers) {
        if ($tiers.Count -ne 1 -or !$Binary -or !$OutputDirectory) {
            throw 'Run scale separately with -Binary and -OutputDirectory. Use the remote workflow for 20,000-entity acceptance.'
        }
        & "$PSScriptRoot/run-m2-scale.ps1" -Binary $Binary -OutputDirectory $OutputDirectory -Suite $Suite
        return
    }
    if ('retail' -in $tiers -and (!$env:VERA_ASSET_ROOT -or ![IO.Path]::IsPathFullyQualified($env:VERA_ASSET_ROOT) -or !(Test-Path -LiteralPath $env:VERA_ASSET_ROOT -PathType Container))) {
        throw 'VERA_ASSET_ROOT must name an existing absolute retail asset directory'
    }
    if ('ci' -in $tiers) { Invoke-WorkspaceTests }
    if ('retail' -in $tiers -and 'ci' -notin $tiers) {
        Invoke-Native cargo @('build', '--locked', '-p', 'engine-client', '--no-default-features', '--features', 'app', '--bin', 'vera-yr')
    }
    # One complete inventory, including ci-only runs. Never run a tier twice.
    $inventory = @(Get-IgnoredTests)
    foreach ($kind in 'gpu', 'retail') {
        if ($kind -in $tiers) {
            Invoke-IgnoredTests -Tier $kind -Inventory $inventory -IncludeFont:$IncludeFont
            $IncludeFont = $false
        }
    }
} finally { Pop-Location }
