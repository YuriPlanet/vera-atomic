# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

#requires -Version 7.0
[CmdletBinding()]
param(
    [string]$Scenario = 'skirmish-pack',
    [string]$Assets = $env:VERA_ASSET_ROOT,
    [string]$Scene,
    [switch]$Record,
    [string]$RecordingPath,
    [int]$Frames = 1000,
    [switch]$SubframeInterpolation
)

$ErrorActionPreference = 'Stop'
$workspaceRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
if ([string]::IsNullOrWhiteSpace($Assets)) {
    throw 'Set VERA_ASSET_ROOT or supply -Assets with your YR asset directory.'
}
if (-not (Test-Path -LiteralPath $Assets -PathType Container)) {
    throw "Asset directory does not exist: $Assets"
}
$assetsPath = (Resolve-Path -LiteralPath $Assets).Path
if ($RecordingPath -and -not $Record) {
    throw '-RecordingPath requires -Record.'
}

Push-Location -LiteralPath $workspaceRoot
$savedBuildGit = $env:VERA_BUILD_GIT
try {
    $env:VERA_BUILD_GIT = 'dev'
    if (Get-Command git -CommandType Application -ErrorAction SilentlyContinue) {
        $revision = & git rev-parse --short HEAD 2>$null
        if ($LASTEXITCODE -eq 0 -and $revision -match '^[0-9a-f]{4,40}$') { $env:VERA_BUILD_GIT = $revision }
    }
    $scenarioArgs = @('--scenario', $Scenario, '--assets', $assetsPath)
    if ($Scene) { $scenarioArgs += @('--scene', $Scene) }

    $cargoRun = @('run', '--locked')
    if (-not $PSBoundParameters['Debug']) { $cargoRun += '--release' }
    $clientArgs = $cargoRun + @('-p', 'engine-client', '--bin', 'vera-client', '--') + $scenarioArgs
    if ($SubframeInterpolation) { $clientArgs += '--subframe-interpolation' }
    if ($Record) {
        if ($Frames -lt 1) { throw '-Frames must be positive.' }
        if (-not $RecordingPath) {
            $outputDir = Join-Path $workspaceRoot 'target/manual-recordings'
            New-Item -ItemType Directory -Force -Path $outputDir | Out-Null
            $RecordingPath = Join-Path $outputDir (('skirmish-pack-{0}-{1}.vareplay' -f (Get-Date -Format 'yyyyMMdd-HHmmss-fff'), [guid]::NewGuid().ToString('N')))
        }
        if (Test-Path -LiteralPath $RecordingPath) {
            throw "Recording path already exists: $RecordingPath"
        }
        $clientArgs += @('--record', $RecordingPath, '--frames', "$Frames")
    }
    & cargo @clientArgs
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    if ($Record) {
        if (-not (Test-Path -LiteralPath $RecordingPath -PathType Leaf)) {
            throw "No recording was created: $RecordingPath"
        }
        $verifyArgs = $cargoRun + @('-p', 'engine-client', '--no-default-features', '--features', 'app', '--bin', 'vera-headless', '--', 'verify') + $scenarioArgs + @($RecordingPath)
        & cargo @verifyArgs
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        Write-Host "Recording verified: $RecordingPath"
    }
} finally {
    $env:VERA_BUILD_GIT = $savedBuildGit
    Pop-Location
}
