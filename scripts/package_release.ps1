# Make a local, unsigned archive of an existing public build. Builds and uploads nothing.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string] $Executable,
    [Parameter(Mandatory = $true)][string] $OutputDirectory,
    [string] $Workspace = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = 'Stop'
$exe = Get-Item -LiteralPath $Executable
if ($exe -isnot [System.IO.FileInfo] -or $exe.Name -cne 'tesselgg.exe' -or
    ($exe.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $exe.Length -eq 0) {
    throw 'Select the regular, non-empty tesselgg.exe produced by your Windows build.'
}
$root = (Get-Item -LiteralPath $Workspace).FullName
$manifest = Join-Path $root 'Cargo.toml'
if (-not (Test-Path -LiteralPath (Join-Path $root 'Cargo.lock') -PathType Leaf)) {
    throw 'A workspace Cargo.lock is required; no package was created.'
}
# Select the workspace CLI, not a dependency with the same name.
$metadataJson = & cargo metadata --locked --offline --no-deps --format-version 1 --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed ($LASTEXITCODE)." }
$metadata = ($metadataJson -join [Environment]::NewLine) | ConvertFrom-Json
$cli = @($metadata.packages | Where-Object {
    $_.name -eq 'tessel-cli' -and ($metadata.workspace_members -contains $_.id)
})
if ($cli.Count -ne 1 -or $cli[0].version -cnotmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$') {
    throw 'Expected one versioned tessel-cli workspace member.'
}

Add-Type -AssemblyName System.IO.Compression
$destination = [IO.Directory]::CreateDirectory($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory))
$zipPath = Join-Path $destination.FullName ("TesselGG-v{0}-Windows-Binary.zip" -f $cli[0].version)
if ([IO.File]::Exists($zipPath)) { throw "Archive already exists: $zipPath" }
$temp = Join-Path $destination.FullName (".tesselgg-{0}.tmp" -f [Guid]::NewGuid())
try {
    $stream = [IO.File]::Open($temp, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try {
        $zip = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create, $true)
        try {
            # Never recurse: docs, launch scripts, profiles and unrelated assets do not belong in this ZIP.
            $entry = $zip.CreateEntry('tesselgg.exe', [IO.Compression.CompressionLevel]::Optimal)
            $entry.LastWriteTime = [DateTimeOffset]::new(2000, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
            $entryStream = $entry.Open()
            try {
                $inputStream = $exe.OpenRead()
                try { $inputStream.CopyTo($entryStream) } finally { $inputStream.Dispose() }
            } finally { $entryStream.Dispose() }
        } finally { $zip.Dispose() }
    } finally { $stream.Dispose() }
    [IO.File]::Move($temp, $zipPath) # Never replace another invocation's result.
} finally {
    if ([IO.File]::Exists($temp)) { [IO.File]::Delete($temp) }
}
Write-Output $zipPath
