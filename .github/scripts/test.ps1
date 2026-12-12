# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

#requires -Version 7.0
param(
    [ValidateSet('ci', 'gpu', 'retail', 'scale')]
    [string] $Tier = 'ci',
    [string] $Binary,
    [string] $OutputDirectory,
    [ValidateSet('default', 'objects', 'fog', 'm54')] [string] $Suite = 'default',
    [switch] $IncludeFont
)

$ErrorActionPreference = 'Stop'
$workspaceRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
. (Join-Path $PSScriptRoot 'ignored-tests.ps1')

function Invoke-Native([string] $Command, [string[]] $Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Command failed with exit code $LASTEXITCODE" }
}

Push-Location -LiteralPath $workspaceRoot
try {
    switch ($Tier) {
        'ci' {
            # Captures can request GPU work inside otherwise headless tests.
            $savedArtifacts = $env:VERA_TEST_ARTIFACT_DIR
            try {
                Remove-Item Env:VERA_TEST_ARTIFACT_DIR -ErrorAction SilentlyContinue
                & "$PSScriptRoot/check-docs.ps1"
                & "$PSScriptRoot/check-workspace.ps1"
                Invoke-Native cargo @('fmt', '--all', '--', '--check')
                Invoke-Native cargo @('clippy', '--workspace', '--all-targets', '--locked', '--', '-D', 'warnings')
                Invoke-Native cargo @('test', '--workspace', '--locked')
            } finally { $env:VERA_TEST_ARTIFACT_DIR = $savedArtifacts }
            Get-IgnoredTests | Out-Null
            $dependencies = & cargo tree --locked -p engine-client --no-default-features --features app --edges normal --prefix none
            if ($LASTEXITCODE -ne 0) { throw 'cargo tree failed' }
            if ($dependencies -match '^(wgpu(?:-[^ ]+)?|winit|cpal|alsa(?:-sys)?|rodio|symphonia(?:-[^ ]+)?) ') { throw 'Headless build includes interactive dependencies' }
            Invoke-Native cargo @('build', '--locked', '-p', 'engine-client', '--no-default-features', '--features', 'app', '--bin', 'vera-headless')
            $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
            $headless = Join-Path $targetDir ('debug/vera-headless' + $(if ($IsWindows) { '.exe' }))
            $temp = Join-Path ([IO.Path]::GetTempPath()) ('vera-test-' + [guid]::NewGuid().ToString('N'))
            New-Item -ItemType Directory -Path $temp | Out-Null
            try {
                $sandboxReplay = Join-Path $temp 'yr-sandbox.vareplay'
                Invoke-Native $headless @('run', '--scenario', 'yr-sandbox', '10')
                Invoke-Native $headless @('record', '--scenario', 'yr-sandbox', $sandboxReplay, '10')
                Invoke-Native $headless @('verify', '--scenario', 'yr-sandbox', $sandboxReplay)
                foreach ($scenario in 'movement-lifecycle', 'combat') {
                    $replay = Join-Path $temp "$scenario.vareplay"
                    Invoke-Native $headless @('record', '--suite', $scenario, $replay)
                    Invoke-Native $headless @('verify', '--suite', $scenario, $replay)
                }
            } finally {
                foreach ($name in 'yr-sandbox.vareplay', 'movement-lifecycle.vareplay', 'combat.vareplay') {
                    Remove-Item -LiteralPath (Join-Path $temp $name) -Force -ErrorAction SilentlyContinue
                }
                Remove-Item -LiteralPath $temp -Force -ErrorAction SilentlyContinue
            }
        }
        'gpu' { Invoke-IgnoredTests -Tier gpu -IncludeFont:$IncludeFont }
        'retail' {
            if (!$env:VERA_ASSET_ROOT -or ![IO.Path]::IsPathFullyQualified($env:VERA_ASSET_ROOT) -or !(Test-Path -LiteralPath $env:VERA_ASSET_ROOT -PathType Container)) {
                throw 'VERA_ASSET_ROOT must name an existing absolute retail asset directory'
            }
            Invoke-IgnoredTests -Tier retail -IncludeFont:$IncludeFont
        }
        'scale' {
            if (!$Binary -or !$OutputDirectory) { throw 'Scale runs require -Binary and -OutputDirectory; use the remote workflow for 20,000-entity acceptance.' }
            if ($Suite -eq 'default' -and (Test-Path -LiteralPath (Join-Path $OutputDirectory 'transform.log'))) {
                throw 'Scale artifact already exists: transform.log'
            }
            & "$PSScriptRoot/run-m2-scale.ps1" -Binary $Binary -OutputDirectory $OutputDirectory -Suite $Suite
            if ($Suite -eq 'default') {
                & cargo test --release --locked -p engine-sim --test topology_and_objects suite::topology_write_conflicts::scale_full_world_transform_reuses_storage_and_external_id_slots -- --ignored --exact --nocapture | Tee-Object -FilePath (Join-Path $OutputDirectory 'transform.log')
                if ($LASTEXITCODE -ne 0) { throw "Scale transformation test failed with exit code $LASTEXITCODE" }
            }
        }
    }
} finally { Pop-Location }
