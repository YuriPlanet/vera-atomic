# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

#requires -Version 5.1
# Offline checks for the Markdown conventions used in this repository.
# Use Git's spelling of tracked paths even on case-insensitive filesystems.
# UTF-8 BOM keeps the format marker readable in Windows PowerShell 5.1.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$tracked = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
$anchors = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
$lengths = [Collections.Generic.Dictionary[string,int]]::new([StringComparer]::Ordinal)
$issues = [Collections.Generic.List[string]]::new()
$links = 0
$fragments = 0

function Get-FormatNumber([string]$File, [string]$Pattern, [int]$Base = 10) {
    $source = [IO.File]::ReadAllText((Join-Path $root $File))
    $found = [regex]::Match($source, $Pattern)
    if (!$found.Success) { throw "Cannot read format version from $File" }
    [Convert]::ToInt32($found.Groups[1].Value, $Base)
}

# Compare against actual encodings so four equally stale headers still fail.
$rules = Get-FormatNumber 'crates/engine-schema/src/rule_compiler/mod.rs' 'const RULES_FORMAT_VERSION: u8 = (\d+);'
$state = Get-FormatNumber 'crates/engine-sim/src/core/hash.rs' 'VERA-SIM-STATE\\x([0-9a-fA-F]{2})' 16
$replay = Get-FormatNumber 'crates/engine-net/src/recording.rs' 'const VERSION: u8 = (\d+);'
$pack = Get-FormatNumber 'crates/engine-schema/src/vrules.rs' 'const VERSION: u16 = (\d+);'
$map = Get-FormatNumber 'crates/engine-client/src/app/bundle.rs' 'VAMAP\\0\\x([0-9a-fA-F]{2})\\0' 16
$header = "Rules V$rules / State Hash V$state / Replay V$replay / .vrules V$pack / VAMAP V$map"
$primary = @('README.md', 'docs/README.md', 'docs/roadmap.md', 'docs/atomic-engine-spec.md')

function Get-HeadingSlug([string]$Text) {
    $title = $Text -creplace '!\[[^\]]*\]\([^)]+\)|<[^>]+>', ''
    $title = $title -creplace '\[([^\]]*)\]\([^)]+\)', '$1'
    $title = [Net.WebUtility]::HtmlDecode($title).Trim().ToLowerInvariant()
    ($title -creplace '[^\p{L}\p{M}\p{N}_ -]', '').Replace(' ', '-')
}

function Test-DocTarget([string]$File, [int]$Line, [string]$Href) {
    $location = "$File($Line)"
    if ($Href -match '^(?:file:|[a-z]:[\\/]|\\\\|/(?!/))') {
        $issues.Add("$location local filesystem link")
        return
    }
    if ($Href -match '^(?:[a-z][a-z0-9+.-]*:|//)') { return }
    $script:links++
    $path, $fragment = $Href -split '#', 2
    $path = [Uri]::UnescapeDataString(($path -split '\?', 2)[0])
    $target = $File
    if ($path) {
        $parent = [IO.Path]::GetDirectoryName((Join-Path $root $File))
        if ([IO.Path]::IsPathRooted($path)) {
            $issues.Add("$location rooted link target '$Href'")
            return
        }
        $full = [IO.Path]::GetFullPath([IO.Path]::Combine($parent, $path)).TrimEnd([IO.Path]::DirectorySeparatorChar)
        $target = '.'
        if ($full -cne $root) {
            $prefix = $root + [IO.Path]::DirectorySeparatorChar
            if (!$full.StartsWith($prefix, [StringComparison]::Ordinal)) {
                $issues.Add("$location link outside repository '$Href'")
                return
            }
            $target = $full.Substring($prefix.Length).Replace('\','/')
        }
        if (!$tracked.Contains($target) -or !(Test-Path -LiteralPath $full)) {
            $issues.Add("$location missing or untracked link target '$Href' (check case)")
            return
        }
    }
    if (!$fragment) { return }
    $script:fragments++
    $fragment = [Uri]::UnescapeDataString($fragment)
    if ($anchors.ContainsKey($target) -and $anchors[$target].Contains($fragment)) { return }
    if ($fragment -cmatch '^L([0-9]{1,9})(?:-L([0-9]{1,9}))?$' -and $lengths.ContainsKey($target)) {
        $first = [int]$Matches[1]
        $last = if ($Matches[2]) { [int]$Matches[2] } else { $first }
        if (!$lengths[$target]) {
            $lengths[$target] = [IO.File]::ReadAllLines((Join-Path $root $target)).Length
        }
        if ($first -ge 1 -and $last -ge $first -and $last -le $lengths[$target]) { return }
    }
    $issues.Add("$location missing anchor or invalid line range '$Href'")
}

$files = git -C $root -c core.quotepath=false ls-files --cached
if ($LASTEXITCODE -ne 0) { throw 'git ls-files failed' }
$null = $tracked.Add('.')
foreach ($file in $files) {
    $lengths[$file] = 0
    $path = $file
    while ($path -and $tracked.Add($path) -and $path.Contains('/')) {
        $path = $path.Substring(0, $path.LastIndexOf('/'))
    }
}

# Collect all anchors before resolving forward references. Ignore fenced examples.
$pending = [Collections.Generic.List[object]]::new()
$linkPattern = '(?:\]\(|^\s*\[[^\]]+\]:\s*|href=")(?:<([^>]+)>|((?:[^\s()"]|\([^()]*\))+))'
foreach ($file in $files -clike '*.md') {
    $fullName = Join-Path $root $file
    if (!(Test-Path -LiteralPath $fullName -PathType Leaf)) {
        $issues.Add("$file(1) tracked document missing from working tree")
        continue
    }
    $ids = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $anchors[$file] = $ids
    $fence = $null
    $lineNumber = 0
    $hasHeader = $false
    foreach ($line in [IO.File]::ReadLines($fullName)) {
        $lineNumber++
        if ($line -match 'file://|(?<![a-z0-9])[a-z]:[\\/]|(?<![\w/])/(?:Users|home)/[^/\s]+/') {
            $issues.Add("$file($lineNumber) local absolute path")
        }
        if ($fence) {
            if ($line -match $fence) { $fence = $null }
            continue
        }
        if ($line -match '^\s*(~{3,}|\x60{3,})') {
            $marker = $Matches[1]
            $fence = '^\s*' + $marker[0] + '{' + $marker.Length + ',}\s*$'
            continue
        }
        if ($file -cin $primary -and $line -match '^>\s*\*\*规则与回放格式') {
            $hasHeader = $true
            if (($line -replace '\x60','') -cnotmatch ([regex]::Escape($header) + '\b')) {
                $issues.Add("$file($lineNumber) expected $header")
            }
        }
        if ($line -match '^ {0,3}#{1,6}\s+(.+)$') {
            $slug = Get-HeadingSlug $Matches[1]
            $id = $slug
            for ($i = 1; !$ids.Add($id); $i++) { $id = "$slug-$i" }
        }
        $text = $line -replace '(\x60+).*?\1', ''
        foreach ($tag in [regex]::Matches($text, '<(?:a|span)\s+(?:id|name)=["'']([^"'']+)')) {
            $null = $ids.Add($tag.Groups[1].Value)
        }
        foreach ($match in [regex]::Matches($text, $linkPattern)) {
            $href = $match.Groups[1].Value + $match.Groups[2].Value
            $pending.Add(@($file, $lineNumber, $href))
        }
    }
    if ($file -cin $primary -and !$hasHeader) { $issues.Add("$file(1) missing format header") }
}
foreach ($file in $primary) {
    if (!$anchors.ContainsKey($file)) { $issues.Add("$file(1) missing primary document") }
}
foreach ($entry in $pending) { Test-DocTarget @entry }
if ($issues.Count) {
    foreach ($issue in $issues) { [Console]::Error.WriteLine($issue) }
    throw "Documentation check failed with $($issues.Count) issue(s)."
}
Write-Host "Verified $($anchors.Count) Markdown files, $links relative links, $fragments fragments and $($primary.Count) format headers."
