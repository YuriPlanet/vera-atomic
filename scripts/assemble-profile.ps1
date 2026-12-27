# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

#requires -Version 7.0
# Assemble only in the unpublished staging directory. No runtime INI aliases.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Stage,
    [Parameter(Mandatory)][string]$Headless,
    [switch]$AllTech,
    [ValidateSet('','Storage','Drivers','Fence','IFV','Extended')][string]$Profile
)
$ErrorActionPreference = 'Stop'
$Stage = (Get-Item -LiteralPath $Stage).FullName
$catalog = 'storage','drivers','fence','ifv'
$selected = if (!$Profile) { @() } elseif ($Profile -eq 'Extended') { $catalog } else { $Profile.ToLowerInvariant() }
foreach ($binary in 'runtime.vrules','presets.vrules') {
    if ($Profile -and (Test-Path -LiteralPath (Join-Path $Stage $binary))) {
        throw "$binary is already compiled. Select the source pack for profile assembly."
    }
}
$utf8 = [Text.UTF8Encoding]::new($false, $true)
foreach ($name in $selected) {
    $rules = Join-Path $Stage "rules/profiles/$name.ini"
    if (-not (Test-Path -LiteralPath $rules -PathType Leaf)) { throw "Missing profile rules for $name." }
    foreach ($entry in 'rules/rules','visuals','audio','sidebar') {
        $root = Join-Path $Stage "$entry.ini"
        $folder = if ($entry -eq 'rules/rules') { 'profiles' } else { "$entry/profiles" }
        $relative = "$folder/$name.ini"
        $fragment = Join-Path (Split-Path -Parent $root) $relative
        if (-not (Test-Path -LiteralPath $fragment -PathType Leaf)) { continue }
        $text = [IO.File]::ReadAllText($root, $utf8)
        if ($text -notmatch '(?im)^\s*\[#include\]\s*$' -or
            $text -match '(?im)^\s*\[(?!#include\])' -or
            $text -match "(?im)^\s*profile_$name\s*=") {
            throw "Expected an unmodified include manifest at $entry.ini."
        }
        [IO.File]::AppendAllText($root, "`nprofile_$name=$relative`n", $utf8)
    }
}
if ($AllTech) {
    $manifest = Join-Path $Stage 'skirmish.ini'
    $override = [IO.File]::ReadAllText((Join-Path $Stage 'testing/all-tech.ini'))
    [IO.File]::AppendAllText($manifest, [Environment]::NewLine + $override, [Text.UTF8Encoding]::new($false))
    Write-Host 'All-tech profile active. Choose the USA in the lobby to use the test faction.'
}
if (!$Profile) { return }
$check = Join-Path $Stage ("validate-" + [guid]::NewGuid().ToString('N') + '.vrules')
try {
    & $Headless export skirmish $Stage $check
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $check -PathType Leaf)) {
        throw "Cannot compile profile $Profile."
    }
} finally {
    if (Test-Path -LiteralPath $check -PathType Leaf) { Remove-Item -LiteralPath $check }
}
