param(
    [Parameter(Mandatory)] [string] $Binary,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [ValidateSet('default', 'objects', 'fog', 'm54')] [string] $Suite = 'default'
)

$ErrorActionPreference = 'Stop'
$executable = (Resolve-Path -LiteralPath $Binary).Path
$destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$profiles = if ($Suite -eq 'objects') { @('objects') } elseif ($Suite -eq 'fog') { @('fog-1', 'fog-4') } elseif ($Suite -eq 'm54') {
    foreach ($scene in @('mixed', 'fog')) {
        foreach ($workers in @(1, 4, 8)) {
            foreach ($observer in @('off', 'on')) {
                "m54-$scene-$workers-$observer"
                if ($workers -gt 1) { "m54-$scene-$workers-$observer-serial" }
            }
        }
    }
} else { @('mixed', 'burst', 'status', 'production', 'abilities', 'yielding', 'mixed-combat-off', 'mixed-combat-on', 'subcell') }
$artifactNames = @('environment.txt') + @($profiles | ForEach-Object { "$_.hashes"; "$_.log" })
if ($Suite -eq 'objects') { $artifactNames += 'objects.vareplay' }
if ($Suite -eq 'm54' -and (Test-Path -LiteralPath (Join-Path $destination 'goldens'))) { throw 'Scale golden artifact directory already exists' }
foreach ($name in $artifactNames) {
    if (Test-Path -LiteralPath (Join-Path $destination $name)) {
        throw "Scale artifact already exists: $name in $destination"
    }
}
New-Item -ItemType Directory -Force -Path $destination | Out-Null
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

$failures = [System.Collections.Generic.List[string]]::new()
foreach ($profile in $profiles) {
    $hashes = Join-Path $destination "$profile.hashes"
    $report = Join-Path $destination "$profile.log"
    $start = [Diagnostics.ProcessStartInfo]::new($executable)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($argument in @('bench', 'm2-scale', $profile, $hashes)) {
        $start.ArgumentList.Add($argument)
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
        if ($Suite -eq 'objects' -and !(Test-Path -LiteralPath (Join-Path $destination 'objects.vareplay') -PathType Leaf)) {
            throw 'Missing objects replay'
        }
    } catch {
        $message = "Scale scenario ${profile}: $($_.Exception.Message)"
        $failures.Add($message)
        $message | Tee-Object -FilePath $report -Append
    } finally {
        if ($null -ne $process) { $process.Dispose() }
    }
}
if ($Suite -eq 'm54') {
    foreach ($workers in @(1, 4, 8)) {
        $goldenDir = Join-Path $destination "goldens/$workers"
        New-Item -ItemType Directory -Path $goldenDir | Out-Null
        foreach ($name in @('movement-lifecycle', 'combat')) {
            $replay = Join-Path $goldenDir "$name.vareplay"
            foreach ($action in @('record', 'verify')) {
                $log = Join-Path $goldenDir "$name-$action.log"
                & $executable $action --suite $name $replay --workers $workers 2>&1 | Tee-Object -FilePath $log
                if ($LASTEXITCODE -ne 0) { $failures.Add("golden $name $action workers=$workers failed") }
            }
        }
    }
}
if ($failures.Count -gt 0) {
    throw "Scale scenarios failed: $($failures -join '; ')"
}
