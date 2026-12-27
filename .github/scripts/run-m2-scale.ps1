# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
#requires -Version 7.0
param(
    [Parameter(Mandatory)] [string] $Binary,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [ValidateSet('standard','full')][string] $Suite = 'standard'
)

$ErrorActionPreference = 'Stop'
$executable = (Resolve-Path -LiteralPath $Binary).Path
$destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$plan = & "$PSScriptRoot/scale-plan.ps1" -Suite $Suite
. "$PSScriptRoot/ignored-tests.ps1"
if ((Test-Path -LiteralPath $destination) -and (Get-ChildItem -LiteralPath $destination -Force | Select-Object -First 1)) {
    throw 'Use an empty scale output directory to avoid reusing artifacts'
}
New-Item -ItemType Directory -Force -Path (Join-Path $destination 'vrules') | Out-Null
$environment = Join-Path $destination 'environment.txt'
"os=$([Runtime.InteropServices.RuntimeInformation]::OSDescription) arch=$([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture) logical_processors=$([Environment]::ProcessorCount)" | Set-Content -LiteralPath $environment
git rev-parse HEAD | Add-Content -LiteralPath $environment
rustc -vV | Add-Content -LiteralPath $environment
if ($IsWindows) {
    "processor_identifier=$env:PROCESSOR_IDENTIFIER" | Add-Content -LiteralPath $environment
    Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | Select-Object Name, NumberOfCores, NumberOfLogicalProcessors | Out-String | Add-Content -LiteralPath $environment
} elseif ($IsLinux) {
    lscpu | Add-Content -LiteralPath $environment
}

foreach ($scene in $plan.Scenes) {
    $pack = Join-Path $destination "vrules/$scene.vrules"
    & $executable export scale "m54-$scene-1-off" $pack *> (Join-Path $destination "vrules/$scene-export.log")
    if ($LASTEXITCODE) { throw "RuntimeRules export failed: $scene" }
}

$failures = [System.Collections.Generic.List[string]]::new()
foreach ($profile in $plan.Profiles) {
    $stem = Join-Path $destination $profile.Stem
    $hashes = "$stem.hashes"
    $report = "$stem.log"
    $start = [Diagnostics.ProcessStartInfo]::new($executable)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($argument in @('bench', 'm2-scale', $profile.Name, $hashes)) {
        $start.ArgumentList.Add($argument)
    }
    if ($profile.Pack) {
        $start.ArgumentList.Add('--rules')
        $start.ArgumentList.Add((Join-Path $destination "vrules/$($profile.Scene).vrules"))
    }
    $process = $null
    try {
        $process = [Diagnostics.Process]::Start($start)
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        $peakBytes = 0L
        while (!$process.WaitForExit(25)) {
            $process.Refresh()
            try {
                $peakBytes = [Math]::Max($peakBytes, $process.PeakWorkingSet64)
            } catch [InvalidOperationException] {
                if (!$process.HasExited) { throw }
            }
        }
        $stdout.GetAwaiter().GetResult().TrimEnd() | Tee-Object -FilePath $report
        $errorOutput = $stderr.GetAwaiter().GetResult().TrimEnd()
        if ($errorOutput) { $errorOutput | Tee-Object -FilePath $report -Append }
        "peak_working_set_bytes=$peakBytes" | Tee-Object -FilePath $report -Append
        if ($process.ExitCode -ne 0) { throw "Scale scenario failed: $profile" }
        if ($peakBytes -le 0) { throw "No working set sample for $profile" }
        if (@(Get-Content -LiteralPath $hashes).Count -ne 500) { throw "Expected 500 hashes for $profile" }
        if ($profile.Name -eq 'objects' -and !(Test-Path -LiteralPath (Join-Path $destination 'objects.vareplay') -PathType Leaf)) {
            throw 'Missing objects replay'
        }
    } catch {
        $message = "Scale scenario $($profile.Stem): $($_.Exception.Message)"
        $failures.Add($message)
        $message | Tee-Object -FilePath $report -Append
    } finally {
        if ($null -ne $process) { $process.Dispose() }
    }
}
foreach ($entry in $plan.Goldens) {
    $stem = Join-Path $destination $entry.Stem
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $stem) | Out-Null
    foreach ($action in 'record','verify') {
        & $executable $action --suite $entry.Name "$stem.vareplay" --workers $entry.Workers 2>&1 |
            Tee-Object -FilePath "$stem-$action.log"
        if ($LASTEXITCODE) { $failures.Add("golden $stem $action failed") }
    }
}
$scaleTests = @(Get-IgnoredTests -Scale)
Invoke-IgnoredTests -Tier scale -Inventory $scaleTests | Tee-Object -FilePath (Join-Path $destination 'transform.log')
if ($failures.Count) { throw "Scale scenarios failed: $($failures -join '; ')" }
& "$PSScriptRoot/compare-scale.ps1" -Directory $destination -Suite $Suite
