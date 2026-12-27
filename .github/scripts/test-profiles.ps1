# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

#requires -Version 7.0
param([Parameter(Mandatory)][string]$Headless)
$ErrorActionPreference = 'Stop'
$assemble = Join-Path $PSScriptRoot '../../scripts/assemble-profile.ps1'
function Test-Assembly {
    param([string]$Name, [switch]$AllTech, [string]$Reject)
    $stage = [IO.Directory]::CreateTempSubdirectory('atomic-profile-').FullName
    try {
        function Write-Fixture([string]$Path, [string]$Text) {
            $file = Join-Path $stage $Path
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($file))
            [IO.File]::WriteAllText($file, $Text)
        }
        Write-Fixture rules.ini "[#include]`npack=rules/rules.ini"
        Write-Fixture rules/rules.ini "[#include]`nbase=base.ini"
        Write-Fixture rules/base.ini '[Entity:Base]'
        Write-Fixture skirmish.ini '[Skirmish]'
        Write-Fixture testing/all-tech.ini "[SideAliases]`n0=10"
        foreach ($key in 'storage','drivers','ifv','fence') {
            if ($Reject -ne 'missing') { Write-Fixture "rules/profiles/$key.ini" "[Entity:$key]" }
        }
        if ($Reject -eq 'binary') { Write-Fixture runtime.vrules 'compiled' }
        try {
            & $assemble -Stage $stage -Headless $Headless -Profile $Name -AllTech:$AllTech
            if ($Reject -eq 'repeat') { & $assemble -Stage $stage -Headless $Headless -Profile $Name }
        } catch {
            $expected = @{binary='already compiled'; missing='Missing profile'; repeat='unmodified include'}
            if ($Reject -and $_.Exception.Message -match $expected[$Reject]) { return }
            throw
        }
        if ($Reject) { throw "Accepted invalid $Reject" }
        $manifest = [IO.File]::ReadAllText((Join-Path $stage 'rules/rules.ini'))
        $side = [IO.File]::ReadAllText((Join-Path $stage 'skirmish.ini'))
        if (($side -match '0=10') -ne $AllTech.IsPresent) { throw 'Wrong side mapping' }
        foreach ($key in 'storage','drivers','ifv','fence') {
            if (($manifest -match "profile_$key=") -ne ($Name -in @($key,'Extended'))) {
                throw "Wrong selection for $Name / $key"
            }
        }
    } finally {
        if ([IO.Path]::GetFileName($stage).StartsWith('atomic-profile-') -and
            [IO.Path]::GetDirectoryName($stage) -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath())) {
            Remove-Item -Recurse -LiteralPath $stage
        }
    }
}
foreach ($profileName in 'Extended','Storage','Drivers','Fence','IFV','') {
    Test-Assembly $profileName
    Test-Assembly $profileName -AllTech
}
foreach ($failure in 'binary','missing','repeat') { Test-Assembly Storage -Reject $failure }
