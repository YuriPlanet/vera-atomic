# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
function Get-FormatNumber([string]$File, [string]$Pattern, [int]$Base = 10) {
    $source = [IO.File]::ReadAllText((Join-Path $root $File))
    $found = [regex]::Match($source, $Pattern)
    if (!$found.Success) { throw "Cannot read format version from $File" }
    [Convert]::ToInt32($found.Groups[1].Value, $Base)
}

# Compare against actual encodings so equally stale headers still fail.
$rules = Get-FormatNumber 'crates/engine-schema/src/rule_compiler/mod.rs' 'const RULES_FORMAT_VERSION: u8 = (\d+);'
$state = Get-FormatNumber 'crates/engine-sim/src/core/hash.rs' 'VERA-SIM-STATE\\x([0-9a-fA-F]{2})' 16
$replay = Get-FormatNumber 'crates/engine-net/src/recording.rs' 'const VERSION: u8 = (\d+);'
$pack = Get-FormatNumber 'crates/engine-schema/src/vrules.rs' 'const VERSION: u16 = (\d+);'
$map = Get-FormatNumber 'crates/engine-client/src/app/bundle.rs' 'VAMAP\\0\\x([0-9a-fA-F]{2})\\0' 16
"Rules V$rules / State Hash V$state / Replay V$replay / .vrules V$pack / VAMAP V$map"
