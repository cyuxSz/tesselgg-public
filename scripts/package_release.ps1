# Make a local, unsigned archive of an existing public build. Builds and uploads nothing.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string] $Executable,
    [Parameter(Mandatory = $true)][string] $OutputDirectory,
    [string] $Workspace = (Split-Path -Parent $PSScriptRoot),
    # A fork must pass where its own source is: the notice has to match the binary it ships with.
    [ValidateScript({
        $uri = $null
        $_ -match '^https://\S+$' -and [Uri]::TryCreate($_, [UriKind]::Absolute, [ref] $uri) -and $uri.Host
    })][string] $SourceUrl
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
$license = Join-Path $root 'LICENSE'
if (-not (Test-Path -LiteralPath $license -PathType Leaf) -or (Get-Item -LiteralPath $license).Length -eq 0 -or
    ((Get-Item -LiteralPath $license).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'The LICENSE text must be a regular, non-empty file; no package was created.'
}
# Select the workspace app, not a dependency with the same name. The full graph feeds the notices.
$target = 'x86_64-pc-windows-msvc'
$metadataJson = & cargo metadata --locked --offline --format-version 1 --filter-platform $target --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed ($LASTEXITCODE)." }
$json = $metadataJson -join [Environment]::NewLine
# Some crates have features that differ only in case; plain objects cannot hold them.
$metadata = if ($PSVersionTable.PSVersion.Major -ge 7) { ConvertFrom-Json $json -AsHashtable } else { ConvertFrom-Json $json }
$apps = @($metadata.packages | Where-Object {
    $_.name -ceq 'tessel-ui-gpui' -and ($metadata.workspace_members -contains $_.id)
})
if ($apps.Count -ne 1 -or $apps[0].version -cnotmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$') {
    throw 'Expected one versioned tessel-ui-gpui workspace member.'
}
$version = $apps[0].version

# Any other program renamed to tesselgg.exe does not answer this.
$answer = & (Join-Path $PSScriptRoot 'release/version.ps1') -Executable $exe.FullName
if ($answer -cne "TesselGG $version") { throw "Expected 'TesselGG $version' from --version; no package was created." }

$notices = & (Join-Path $PSScriptRoot 'release/third_party.ps1') -Metadata $metadata -App $apps[0] -Target $target
$thirdParty = (($notices -join "`n`n") -replace "`r`n", "`n") + "`n"

if (-not $SourceUrl) { $SourceUrl = "https://github.com/cyuxSz/tesselgg-public/tree/v$version" }
# GPL-3.0, section 6: the binary travels with its licence and says where its exact source is.
$source = @"
TesselGG $version
License: GPL-3.0-or-later. The full text is in LICENSE.
Source code of this version: $SourceUrl
"@ -replace "`r`n", "`n"
$members = @(
    @{ Name = 'tesselgg.exe'; Bytes = [IO.File]::ReadAllBytes($exe.FullName) },
    @{ Name = 'LICENSE'; Bytes = [IO.File]::ReadAllBytes($license) },
    @{ Name = 'SOURCE.txt'; Bytes = [Text.Encoding]::UTF8.GetBytes("$source`n") },
    @{ Name = 'THIRD-PARTY.txt'; Bytes = [Text.Encoding]::UTF8.GetBytes($thirdParty) }
)

Add-Type -AssemblyName System.IO.Compression
$destination = [IO.Directory]::CreateDirectory($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory))
$zipPath = Join-Path $destination.FullName ("TesselGG-v{0}-Windows-Binary.zip" -f $version)
if ([IO.File]::Exists($zipPath)) { throw "Archive already exists: $zipPath" }
$temp = Join-Path $destination.FullName (".tesselgg-{0}.tmp" -f [Guid]::NewGuid())
try {
    $stream = [IO.File]::Open($temp, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try {
        $zip = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create, $true)
        try {
            # Never recurse: docs, launch scripts, profiles and unrelated assets do not belong in this ZIP.
            foreach ($member in $members) {
                $entry = $zip.CreateEntry($member.Name, [IO.Compression.CompressionLevel]::Optimal)
                $entry.LastWriteTime = [DateTimeOffset]::new(2000, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
                $entryStream = $entry.Open()
                try { $entryStream.Write($member.Bytes, 0, $member.Bytes.Length) } finally { $entryStream.Dispose() }
            }
        } finally { $zip.Dispose() }
    } finally { $stream.Dispose() }
    [IO.File]::Move($temp, $zipPath) # Never replace another invocation's result.
} finally {
    if ([IO.File]::Exists($temp)) { [IO.File]::Delete($temp) }
}
Write-Output $zipPath
