# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

#requires -Version 7.0
$ErrorActionPreference = 'Stop'
$metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }

$normal = @{
    'engine-math' = @()
    'engine-schema' = @('sha2')
    'engine-sim' = @('engine-math', 'engine-schema', 'engine-map')
    'engine-net' = @('engine-sim', 'engine-map', 'engine-math', 'engine-schema')
    'engine-assets' = @('num-bigint', 'thiserror')
    'engine-map' = @()
    'engine-render-proto' = @()
    'engine-client' = @('engine-render-proto', 'engine-math')
}
$optionalNormal = @{
    'engine-map' = @('engine-assets')
}
$clientFeatures = @{
    app = @('ab_glyph', 'engine-assets', 'engine-map', 'engine-net', 'engine-schema', 'engine-sim', 'serde_json', 'serde', 'sha2')
    window = @('bytemuck', 'cpal', 'png', 'pollster', 'wgpu', 'winit')
}
$clientFeatureDependencies = $clientFeatures.app + $clientFeatures.window
$development = @{}
$registryVersions = @{
    'engine-schema' = @{ 'sha2' = '^0.10' }
    'engine-assets' = @{ 'num-bigint' = '^0.4'; 'thiserror' = '^2' }
    'engine-client' = @{ 'ab_glyph' = '^0.2'; 'wgpu' = '^30'; 'winit' = '^0.30'; 'pollster' = '^0.4'; 'bytemuck' = '^1'; 'cpal' = '^0.17'; 'png' = '^0.18'; 'serde_json' = '^1'; 'serde' = '^1'; 'sha2' = '^0.10' }
}
$members = @($metadata.packages | Where-Object { $_.id -in $metadata.workspace_members })
$actualNames = @($members.name | Sort-Object)
$expectedNames = @($normal.Keys | Sort-Object)
if (($expectedNames -join ',') -ne ($actualNames -join ',')) { throw "Unexpected workspace members: $actualNames" }

foreach ($package in $members) {
    if ($package.license -cne 'GPL-3.0-only') {
        throw "Unexpected license for $($package.name): $($package.license)"
    }
    $optional = $optionalNormal[$package.name]
    if ($null -eq $optional) { $optional = @() }
    $featureDependencies = if ($package.name -eq 'engine-client') { $clientFeatureDependencies } else { @() }
    foreach ($dependency in $package.dependencies) {
        $allowed = if ($dependency.kind -eq 'dev') { $development[$package.name] } else { $normal[$package.name] + $optional + $featureDependencies }
        $shouldBeOptional = $dependency.name -in $featureDependencies
        if ($dependency.kind -notin @($null, 'dev') -or $dependency.name -notin $allowed -or $dependency.rename -or $dependency.optional -ne $shouldBeOptional -or $dependency.target) {
            throw "Unexpected $($package.name) dependency: $($dependency.name) ($($dependency.kind))"
        }
        $registry = $registryVersions[$package.name]
        if ($null -eq $registry) { $registry = @{} }
        if ($dependency.name -in $registry.Keys) {
            $expectedFeatures = if ($dependency.name -in 'bytemuck', 'serde') { 'derive' } else { '' }
            if ($null -ne $dependency.kind -or $dependency.path -or
                $dependency.source -ne 'registry+https://github.com/rust-lang/crates.io-index' -or
                $dependency.req -ne $registry[$dependency.name] -or
                !$dependency.uses_default_features -or ($dependency.features -join ',') -cne $expectedFeatures) {
                throw "Unexpected external dependency configuration: $($dependency.name)"
            }
            continue
        }
        if (!$dependency.path) { throw "Non-workspace dependency: $($package.name) -> $($dependency.name)" }
        $target = $members | Where-Object { $_.name -eq $dependency.name }
        $expectedPath = [IO.Path]::GetFullPath((Split-Path $target.manifest_path -Parent))
        $actualPath = [IO.Path]::GetFullPath($dependency.path)
        if ($actualPath -ne $expectedPath) {
            throw "$($package.name) dependency $($dependency.name) points outside its workspace member: $actualPath"
        }
    }
    $actualRequiredNormal = @($package.dependencies | Where-Object { $null -eq $_.kind -and !$_.optional -and $_.name -notin $optional } | ForEach-Object { $_.name } | Sort-Object)
    $actualDev = @($package.dependencies | Where-Object { $_.kind -eq 'dev' } | ForEach-Object { $_.name } | Sort-Object)
    if ((@($normal[$package.name] | Sort-Object) -join ',') -ne ($actualRequiredNormal -join ',') -or
        (@($development[$package.name] | Sort-Object) -join ',') -ne ($actualDev -join ',')) {
        throw "Missing dependency in $($package.name)"
    }
    if ($package.name -eq 'engine-client') {
        $featureNames = $package.features.PSObject.Properties.Name | Sort-Object
        if (($featureNames -join ',') -ne 'app,default,window' -or (($package.features.default | Sort-Object) -join ',') -ne 'app,window') {
            throw 'Unexpected engine-client feature set or defaults'
        }
        foreach ($feature in $clientFeatures.Keys) {
            $expected = $clientFeatures[$feature] | ForEach-Object { "dep:$_" } | Sort-Object
            $actual = $package.features.$feature | Sort-Object
            if (($actual -join ',') -cne ($expected -join ',')) { throw "Unexpected engine-client feature dependencies: $feature" }
        }
        $yrCompiler = $package.targets | Where-Object { $_.name -eq 'vera-yr' -and $_.kind -contains 'bin' }
        if (($yrCompiler.'required-features' -join ',') -ne 'app') { throw 'vera-yr requires only app' }
        $headless = $package.targets | Where-Object { $_.name -eq 'vera-headless' -and $_.kind -contains 'bin' }
        $window = $package.targets | Where-Object { $_.name -eq 'vera-client' -and $_.kind -contains 'bin' }
        if (($headless.'required-features' -join ',') -ne 'app' -or (($window.'required-features' | Sort-Object) -join ',') -ne 'app,window') {
            throw 'Unexpected feature requirements for engine-client binary targets'
        }
    }
}
Write-Host 'Workspace members, licenses, and dependency boundaries verified.'

$workspaceRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$rustSources = git -C $workspaceRoot -c core.quotepath=false ls-files --cached --others --exclude-standard -- '*.rs'
if ($LASTEXITCODE -ne 0) { throw 'git ls-files failed' }
# A local rename leaves the old path in the index until the change is staged.
$removed = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
git -C $workspaceRoot -c core.quotepath=false ls-files --deleted -- '*.rs' | ForEach-Object { $null = $removed.Add($_) }
if ($LASTEXITCODE -ne 0) { throw 'git ls-files --deleted failed' }
$forbiddenSimNames = '\b(String|BTreeMap|BTreeSet|HashMap|HashSet|f32|f64|unsafe|rand|rand_core)\b'
$forbiddenSimTime = '\bstd\s*::\s*time\b|\buse\s+std\s*::\s*\{[^;]*\btime\b[^;]*\}'

# Read each file once. Integration tests, build scripts and examples
# have the same license and size limits as production modules.
foreach ($path in $rustSources) {
    if ($removed.Contains($path)) { continue }
    $full = Join-Path $workspaceRoot $path
    $lines = [IO.File]::ReadAllLines($full)
    if (!$lines.Count -or $lines[0..([Math]::Min(11, $lines.Count - 1))] -cnotcontains '// SPDX-License-Identifier: GPL-3.0-only') {
        throw "Rust source needs a GPL-3.0-only SPDX header: $path"
    }
    if ($lines.Count -gt 1000) { throw "Rust source exceeds 1000 lines: $path ($($lines.Count))" }
    if ($lines.Count -gt 800) { Write-Warning "Split before extending: $path ($($lines.Count) lines)" }

    if ($path -cmatch '^crates/[^/]+/tests/[^/]+/main\.rs$') {
        # Cargo discovers main.rs but silently skips unregistered siblings.
        foreach ($file in Get-ChildItem -LiteralPath (Split-Path -Parent $full) -Filter '*.rs' -File) {
            $module = [regex]::Escape($file.BaseName)
            if ($file.Name -cne 'main.rs' -and !($lines -cmatch "^\s*(?:pub(?:\(.+?\))?\s+)?mod\s+$module\s*;")) {
                throw "Unregistered integration test module $($file.Name) in $path"
            }
        }
    }
    if ($path -cnotmatch '^crates/([^/]+)/src/(.+)$') { continue }
    $crate, $relativePath = $Matches[1], $Matches[2]
    if ($crate -eq 'engine-client') {
        # Application INI, session and visual asset adapters require the app feature.
        # Canvas geometry remains independent; its INI integration tests use schema symbols.
        $applicationSource = $relativePath -ceq 'main.rs' -or $relativePath.StartsWith('bin/') -or $relativePath.StartsWith('app/') -or $relativePath.StartsWith('window/') -or
            $relativePath -cmatch '^(ini|session|sidebar|visuals)(\.rs$|/)' -or
            $relativePath -cmatch '^ui_canvas/(model\.rs|context\.rs|assets(_tests)?\.rs|config/|layout/tests\.rs)'
        if (!$applicationSource -and
            ($lines -cmatch '\bengine_(assets|map|net|schema|sim)\b')) {
            throw "engine-client presentation depends on application assembly: $path"
        }
    }
    if ($crate -eq 'engine-sim') {
        $source = @(foreach ($line in $lines) {
            if ($line -cmatch '^\s*(//|/\*|\*|\*/)') { '' } else { $line }
        }) -join "`n"
        $match = [regex]::Match($source, "$forbiddenSimNames|$forbiddenSimTime")
        if ($match.Success) {
            $lineNumber = 1 + [regex]::Matches($source.Substring(0, $match.Index), "`n").Count
            throw "engine-sim prohibited construct at ${path}:${lineNumber}: $($match.Value.Trim())"
        }
    }
}
Write-Host 'Rust licenses, size, test modules and source boundaries verified.'
