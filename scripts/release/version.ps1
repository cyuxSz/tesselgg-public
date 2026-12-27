# La app de Windows no tiene consola. Leer la salida por una tuberia.
param([Parameter(Mandatory)][string] $Executable)

$ErrorActionPreference = 'Stop'
$info = [Diagnostics.ProcessStartInfo]::new($Executable, '--version')
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.RedirectStandardOutput = $true
$info.WorkingDirectory = [IO.Path]::GetDirectoryName($Executable)
$process = [Diagnostics.Process]::Start($info)
try {
    $output = $process.StandardOutput.ReadToEndAsync()
    if (-not $process.WaitForExit(10000)) {
        throw 'El ejecutable no termino con --version en diez segundos.'
    }
    if ($process.ExitCode -ne 0 -or -not $output.Wait(1000)) {
        throw 'Fallo el ejecutable con --version.'
    }
    $output.Result -replace '\r?\n\z', ''
} finally {
    if (-not $process.HasExited) {
        if ($PSVersionTable.PSVersion.Major -ge 7) { $process.Kill($true) }
        else { $process.Kill() }
        [void]$process.WaitForExit(2000)
    }
    $process.Dispose()
}
