param(
    [Parameter(Mandatory)][string]$Executable,
    [ValidateRange(1,86400)][int]$Seconds = 60
)
$ErrorActionPreference = 'Stop'
$app = Start-Process -FilePath (Resolve-Path $Executable).Path -ArgumentList '--lab-soak', "$Seconds" -PassThru
$timer = [Diagnostics.Stopwatch]::StartNew()
$interval = [Math]::Min(30000, [Math]::Max(500, $Seconds * 50))
while (!$app.WaitForExit($interval)) {
    $app.Refresh()
    if ($app.HasExited) { break }
    Write-Output ("elapsed={0:N1}s private={1} workingSet={2} handles={3} cpu={4:N2}s" -f $timer.Elapsed.TotalSeconds, $app.PrivateMemorySize64, $app.WorkingSet64, $app.HandleCount, $app.TotalProcessorTime.TotalSeconds)
    if ($timer.Elapsed.TotalSeconds -gt ($Seconds + 90)) {
        $app.Kill()
        throw 'Lab timeout'
    }
}
if ($app.ExitCode -ne 0 -or $timer.Elapsed.TotalSeconds -lt ($Seconds - 0.1)) { throw "Lab failed ($($app.ExitCode))" }
Write-Output "PASS isolated lab for $Seconds seconds"
