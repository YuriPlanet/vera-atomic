# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

param(
    [Parameter(Mandatory)] [string] $BaselineBinary,
    [Parameter(Mandatory)] [string] $CandidateBinary,
    [Parameter(Mandatory)] [string] $CandidateScaleDirectory,
    [Parameter(Mandatory)] [string] $OutputDirectory
)

$ErrorActionPreference = 'Stop'
$baselineSha = '04dd17e355180eb1741e268ea20c5b423d03167f'
if ((git -C baseline-src rev-parse HEAD).Trim() -cne $baselineSha) { throw 'Unexpected baseline commit' }
$candidateSha = (git rev-parse HEAD).Trim()
if ($candidateSha -notmatch '^[0-9a-f]{40}$') { throw 'Unexpected candidate commit' }
$binary = @{
    baseline = (Resolve-Path -LiteralPath $BaselineBinary).Path
    candidate = (Resolve-Path -LiteralPath $CandidateBinary).Path
}
$candidateScale = (Resolve-Path -LiteralPath $CandidateScaleDirectory).Path
$destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
if (Test-Path -LiteralPath $destination) { throw 'A/B output directory already exists' }
New-Item -ItemType Directory -Path $destination | Out-Null
$environment = Join-Path $destination 'environment.txt'
"baseline=$baselineSha candidate=$candidateSha" | Set-Content -LiteralPath $environment
"os=$([Runtime.InteropServices.RuntimeInformation]::OSDescription) arch=$([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture) logical_processors=$([Environment]::ProcessorCount)" | Add-Content -LiteralPath $environment
rustc -vV | Add-Content -LiteralPath $environment
if ($LASTEXITCODE -ne 0) { throw 'rustc -vV failed' }
if ($IsWindows) {
    "processor_identifier=$env:PROCESSOR_IDENTIFIER" | Add-Content -LiteralPath $environment
    Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | Select-Object Name, NumberOfCores, NumberOfLogicalProcessors | Out-String | Add-Content -LiteralPath $environment
} elseif ($IsLinux) {
    lscpu | Add-Content -LiteralPath $environment
    if ($LASTEXITCODE -ne 0) { throw 'lscpu failed' }
}

$baselineDigests = @{
    mixed = '9c0d3fa45145cb22a5cf453836652c497d2ab91f3afd028a1aa86096fa39d634'
    fog = 'c3b86082852726c15bd21383bcf28c1d0cba1444970a01ebce908c313d246885'
}
$results = [Collections.Generic.List[object]]::new()
foreach ($scene in @('mixed', 'fog')) {
    $reference = @{}
    $candidateFile = Join-Path $candidateScale "m54-$scene-1-off.hashes"
    $reference.candidate = @(Get-Content -LiteralPath $candidateFile)
    foreach ($workers in @(1, 4, 8)) {
        # One warmup and three measured repetitions; reverse the pair on alternate rounds.
        for ($round = 0; $round -le 3; $round++) {
            $order = if ($round % 2 -eq 0) { @('baseline', 'candidate') } else { @('candidate', 'baseline') }
            foreach ($variant in $order) {
                $name = "$scene-$workers-$round-$variant"
                $hashes = Join-Path $destination "$name.hashes"
                $log = Join-Path $destination "$name.log"
                $started = [DateTime]::UtcNow.ToString('o')
                & $binary[$variant] bench m2-scale "m54-$scene-$workers-off" $hashes *> $log
                if ($LASTEXITCODE -ne 0) { throw "A/B scenario failed: $name" }
                $lines = @(Get-Content -LiteralPath $hashes)
                if ($lines.Count -ne 500 -or @($lines | Where-Object { $_ -cnotmatch '^[0-9a-f]{16}$' }).Count) { throw "Invalid hashes: $name" }
                if ($variant -eq 'baseline') {
                    $digest = (Get-FileHash -LiteralPath $hashes -Algorithm SHA256).Hash.ToLowerInvariant()
                    if ($digest -cne $baselineDigests[$scene]) { throw "Baseline digest mismatch: $name" }
                    if (!$reference.ContainsKey('baseline')) { $reference.baseline = $lines }
                }
                if (Compare-Object -ReferenceObject $reference[$variant] -DifferenceObject $lines -SyncWindow 0) { throw "A/B within-version hash mismatch: $name" }
                $output = Get-Content -Raw -LiteralPath $log
                if ($output -notmatch 'frames=500 houses=32 live=20000') { throw "Missing scale evidence: $name" }
                if ($output -notmatch 'step_mean_ns=(\d+) step_p95_ns=(\d+)') { throw "Missing timing: $name" }
                $results.Add([PSCustomObject]@{
                    scene = $scene; workers = $workers; round = $round; warmup = ($round -eq 0)
                    variant = $variant; started_utc = $started
                    step_mean_ns = [long]$Matches[1]; step_p95_ns = [long]$Matches[2]
                })
            }
        }
    }
}
$results | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $destination 'samples.json')

# Record observable work separately from timing samples. The m54 profile does not
# print these counters, and two versions can do different work in 500 frames.
$workload = [Collections.Generic.List[object]]::new()
foreach ($variant in @('baseline', 'candidate')) {
    $hashes = Join-Path $destination "mixed-combat-$variant.hashes"
    $log = Join-Path $destination "mixed-combat-$variant.log"
    & $binary[$variant] bench m2-scale mixed-combat-off $hashes *> $log
    if ($LASTEXITCODE -ne 0) { throw "A/B workload scenario failed: $variant" }
    $lines = @(Get-Content -LiteralPath $hashes)
    if ($lines.Count -ne 500 -or @($lines | Where-Object { $_ -cnotmatch '^[0-9a-f]{16}$' }).Count) { throw "Invalid workload hashes: $variant" }
    $output = Get-Content -Raw -LiteralPath $log
    if ($output -notmatch 'instant_shots=(\d+) charged_shots=(\d+) damage=(\d+) ground_moved=(\d+) air_moved=(\d+) research=(\d+) casts=(\d+) products=(\d+) spent=(\d+)') { throw "Missing workload evidence: $variant" }
    $workload.Add([PSCustomObject]@{
        variant = $variant; instant_shots = [long]$Matches[1]; charged_shots = [long]$Matches[2]
        damage = [long]$Matches[3]; ground_moved = [long]$Matches[4]; air_moved = [long]$Matches[5]
        research = [long]$Matches[6]; casts = [long]$Matches[7]; products = [long]$Matches[8]; spent = [long]$Matches[9]
    })
}
$workload | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $destination 'workload.json')
