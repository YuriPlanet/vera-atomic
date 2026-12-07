param(
    [Parameter(Mandatory)] [string] $Binary,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [ValidateSet('default', 'objects', 'fog')] [string] $Suite = 'default'
)

$ErrorActionPreference = 'Stop'
$executable = (Resolve-Path -LiteralPath $Binary).Path
$destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$profiles = if ($Suite -eq 'objects') { @('objects') } elseif ($Suite -eq 'fog') { @('fog-1', 'fog-4') } else { @('mixed', 'burst', 'status', 'production', 'abilities', 'yielding', 'mixed-combat-off', 'mixed-combat-on', 'subcell') }
$artifactNames = @('environment.txt') + @($profiles | ForEach-Object { "$_.hashes"; "$_.log" })
if ($Suite -eq 'objects') { $artifactNames += 'objects.vareplay' }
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
if ($failures.Count -gt 0) {
    throw "Scale scenarios failed: $($failures -join '; ')"
}
