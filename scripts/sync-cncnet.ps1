# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateNotNullOrEmpty()]
    [string]$TargetDir,
    [string]$Pack = (Join-Path $PSScriptRoot '../crates/engine-client/scenarios/skirmish-pack'),
    [ValidateSet('Storage','Drivers','Fence','IFV','Extended')][string]$Profile,
    [switch]$AllTech
)

$ErrorActionPreference = 'Stop'
$workspaceRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$destination = (Get-Item -LiteralPath $TargetDir).FullName
$sourcePack = (Get-Item -LiteralPath $Pack).FullName
if (-not (Test-Path -LiteralPath $destination -PathType Container)) { throw 'TargetDir must be a directory.' }
if (-not (Test-Path -LiteralPath $sourcePack -PathType Container)) { throw 'Pack must be a directory.' }
if (-not (Test-Path -LiteralPath (Join-Path $sourcePack 'skirmish.ini') -PathType Leaf)) { throw 'Pack is missing skirmish.ini.' }
if (-not ((Test-Path -LiteralPath (Join-Path $sourcePack 'runtime.vrules') -PathType Leaf) -or
          (Test-Path -LiteralPath (Join-Path $sourcePack 'rules.ini') -PathType Leaf))) { throw 'Pack is missing rules.ini or runtime.vrules.' }

$installedPack = Join-Path $destination 'atomic-pack'
$installedExe = Join-Path $destination 'vera-client.exe'
$id = [guid]::NewGuid().ToString('N')
$stagedPack = Join-Path $destination "atomic-pack-staging-$id"
$stagedExe = Join-Path $destination "vera-client-staging-$id.exe"
$previousPack = Join-Path $destination "atomic-pack-previous-$id"
$previousExe = Join-Path $destination "vera-client-previous-$id.exe"
$installedTool = Join-Path $destination 'vera-yr.exe'
$stagedTool = Join-Path $destination "vera-yr-staging-$id.exe"
$previousTool = Join-Path $destination "vera-yr-previous-$id.exe"
$activatedTool = $false
$copyPack = $sourcePack -ine $installedPack
if ($Profile -and -not $copyPack) { throw 'Profile assembly requires a separate source pack.' }
$testProfile = Join-Path $sourcePack 'testing/all-tech.ini'
if ($AllTech -and (-not $copyPack -or -not (Test-Path -LiteralPath $testProfile -PathType Leaf))) {
    throw 'AllTech requires a separate source pack with testing/all-tech.ini.'
}
$separator = [IO.Path]::DirectorySeparatorChar
if ($copyPack -and ($destination.StartsWith($sourcePack.TrimEnd($separator) + $separator, [StringComparison]::OrdinalIgnoreCase) -or
                   $destination -ieq $sourcePack -or
                   $sourcePack.StartsWith($installedPack + $separator, [StringComparison]::OrdinalIgnoreCase))) {
    throw 'Pack and the installation directory overlap.'
}
if (Test-Path -LiteralPath $installedPack) {
    $currentPack = Get-Item -LiteralPath $installedPack -Force
    if (-not $currentPack.PSIsContainer -or ($currentPack.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'atomic-pack must be an ordinary directory.'
    }
}

Push-Location -LiteralPath $workspaceRoot
$savedBuildGit = $env:VERA_BUILD_GIT
try {
    $env:VERA_BUILD_GIT = 'dev'
    if (Get-Command git -CommandType Application -ErrorAction SilentlyContinue) {
        $revision = & git rev-parse --short HEAD 2>$null
        if ($LASTEXITCODE -eq 0 -and $revision -match '^[0-9a-f]{4,40}$') { $env:VERA_BUILD_GIT = $revision }
    }
    $metadata = & cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata exited with $LASTEXITCODE." }
    $buildOutput = ($metadata | ConvertFrom-Json).target_directory
    $bins = @('--bin','vera-client','--bin','vera-yr')
    if ($Profile) { $bins += @('--bin','vera-headless') }
    & cargo build --locked --release -p engine-client @bins
    if ($LASTEXITCODE -ne 0) { throw "cargo build exited with $LASTEXITCODE." }
} finally {
    $env:VERA_BUILD_GIT = $savedBuildGit
    Pop-Location
}

$savedPack = $false
$activatedPack = $false
try {
    Copy-Item -LiteralPath (Join-Path $buildOutput 'release/vera-client.exe') -Destination $stagedExe
    Copy-Item -LiteralPath (Join-Path $buildOutput 'release/vera-yr.exe') -Destination $stagedTool
    if ($copyPack) {
        Copy-Item -LiteralPath $sourcePack -Destination $stagedPack -Recurse
        if ($Profile -or $AllTech) {
            & (Join-Path $PSScriptRoot 'assemble-profile.ps1') -Stage $stagedPack -Profile $Profile -AllTech:$AllTech `
                -Headless (Join-Path $buildOutput 'release/vera-headless.exe')
        }
        if (Test-Path -LiteralPath $installedPack) {
            Move-Item -LiteralPath $installedPack -Destination $previousPack
            $savedPack = $true
        }
        Move-Item -LiteralPath $stagedPack -Destination $installedPack
        $activatedPack = $true
    }
    if (Test-Path -LiteralPath $installedTool) {
        [IO.File]::Replace($stagedTool, $installedTool, $previousTool)
    } else {
        Move-Item -LiteralPath $stagedTool -Destination $installedTool
    }
    $activatedTool = $true
    if (Test-Path -LiteralPath $installedExe) {
        [IO.File]::Replace($stagedExe, $installedExe, $previousExe)
    } else {
        Move-Item -LiteralPath $stagedExe -Destination $installedExe
    }
} catch {
    if ($activatedTool) {
        if (Test-Path -LiteralPath $previousTool) {
            [IO.File]::Replace($previousTool, $installedTool, $stagedTool)
        } else {
            Move-Item -LiteralPath $installedTool -Destination $stagedTool
        }
    }
    if ($activatedPack) { Move-Item -LiteralPath $installedPack -Destination $stagedPack }
    if ($savedPack) { Move-Item -LiteralPath $previousPack -Destination $installedPack }
    throw
} finally {
    if (Test-Path -LiteralPath $stagedTool -PathType Leaf) { Remove-Item -LiteralPath $stagedTool }
    if (Test-Path -LiteralPath $stagedExe -PathType Leaf) { Remove-Item -LiteralPath $stagedExe }
}
if (Test-Path -LiteralPath $previousTool -PathType Leaf) { Remove-Item -LiteralPath $previousTool }
if (Test-Path -LiteralPath $previousExe -PathType Leaf) { Remove-Item -LiteralPath $previousExe }
if ($savedPack) { Write-Host "Previous pack kept at $previousPack" }
Write-Host "Installed $installedExe, $installedTool and $installedPack"
