#Requires -Version 5.1
# Contratos sinteticos: nunca se consulta el almacen de certificados ni se firma.
$ErrorActionPreference = 'Stop'
$verify = Join-Path (Split-Path -Parent $PSScriptRoot) 'verify_staged_publisher.ps1'
$parent = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $parent ('tesselgg-publisher-test-' + [Guid]::NewGuid().ToString('N'))
$stage = Join-Path $root 'stage [local]'
$nested = Join-Path $stage 'plugins'
$main = Join-Path $stage 'tesselgg.exe'
$dll = Join-Path $nested '.audio[1].DLL'
$readme = Join-Path $stage 'README.md'
$pin = '0123456789ABCDEF0123456789ABCDEF01234567'
$other = '123456789ABCDEF0123456789ABCDEF012345678'
$spaced = ' 01234567 89abcdef 01234567 89abcdef 01234567 '
$values = @{}
$seen = [Collections.Generic.List[string]]::new()

function Get-AuthenticodeSignature {
    param([string]$LiteralPath, [string]$ErrorAction)
    $seen.Add($LiteralPath)
    if (-not $values.ContainsKey($LiteralPath)) { throw "Unknown fixture: $LiteralPath" }
    if ($values[$LiteralPath] -is [Exception]) { throw $values[$LiteralPath] }
    return $values[$LiteralPath]
}
function Set-Status($Path, $Status, $Thumbprint) {
    $values[$Path] = [pscustomobject]@{Status = $Status; SignerCertificate = if ($Thumbprint) {
        [pscustomobject]@{Thumbprint = $Thumbprint}
    } else { $null }}
}
function Expect-Error([string]$Pattern, [scriptblock]$Work) {
    try { & $Work | Out-Null } catch {
        if ($_.Exception.Message -match $Pattern) { return }
        throw "Expected '$Pattern', received '$($_.Exception.Message)'."
    }
    throw "Expected error '$Pattern', command succeeded."
}
function Invoke-Check { & $verify -DistDir $stage -ExpectedPublisherThumbprint $spaced }
function Get-FixtureState {
    (Get-ChildItem -LiteralPath $stage -Recurse -Force -File |
        Sort-Object FullName | ForEach-Object {
            $_.FullName + ':' + (Get-FileHash -LiteralPath $_.FullName).Hash
        }) -join '|'
}

try {
    [void][IO.Directory]::CreateDirectory($nested)
    [IO.File]::WriteAllText($main, 'synthetic EXE, not executable')
    [IO.File]::WriteAllText($dll, 'synthetic DLL, not executable')
    [IO.File]::WriteAllText($readme, 'fixture note')
    if ($env:OS -eq 'Windows_NT') {
        [IO.File]::SetAttributes($dll, [IO.FileAttributes]::Hidden)
    }
    $before = Get-FixtureState
    Set-Status $main Valid $pin
    Set-Status $dll Valid $spaced

    Expect-Error 'ExpectedPublisherThumbprint' { & $verify -DistDir $stage }
    Expect-Error '40 caracteres' { & $verify -DistDir $stage -ExpectedPublisherThumbprint ('Z' * 40) }
    Expect-Error 'DistDir' { & $verify -ExpectedPublisherThumbprint $pin }
    Expect-Error 'directorio' { & $verify -DistDir $main -ExpectedPublisherThumbprint $pin }
    if ($seen.Count) { throw 'Invalid arguments reached the signature provider.' }
    'PASS: invalid inputs stop before provider'

    $result = Invoke-Check
    if ($result.VerifiedBinaries -ne 2 -or $seen.Count -ne 2 -or
        $seen -notcontains $main -or $seen -notcontains $dll) { throw 'Incorrect inventory.' }
    'PASS: root main and hidden nested DLL verified by literal path; README not queried'

    foreach ($s in 'NotSigned','HashMismatch','UnknownError') {
        Set-Status $dll $s $pin
        Expect-Error $s { Invoke-Check }
    }
    $values[$dll] = $null
    Expect-Error 'Firma no valida' { Invoke-Check }
    $values[$dll] = [Exception]::new('Fixture: unavailable provider')
    Expect-Error 'unavailable provider' { Invoke-Check }
    'PASS: non-valid status, missing result and provider error all fail'

    foreach ($wrong in @($other, '', 'bad pin')) {
        Set-Status $dll Valid $wrong
        Expect-Error 'Publicador distinto' { Invoke-Check }
    }
    Set-Status $dll Valid $pin
    'PASS: Valid status alone does not permit absent, malformed or different publisher'

    $cli = Join-Path $stage 'tesselgg-cli.exe'
    [IO.File]::Move($main, $cli)
    Expect-Error 'Falta tesselgg.exe' { Invoke-Check }
    [IO.File]::Move($cli, $main)
    'PASS: la app antigua no sustituye al ejecutable principal'

    $moved = Join-Path $nested 'tesselgg.exe'
    [IO.File]::Move($main, $moved)
    $seen.Clear()
    Expect-Error 'Falta tesselgg.exe' { Invoke-Check }
    [IO.File]::Move($moved, $main)
    if ($seen.Count) { throw 'Missing root executable unexpectedly reached provider.' }
    'PASS: a nested tesselgg.exe cannot stand in for the root binary'

    $link = Join-Path $nested 'linked-dir'
    $outside = Join-Path $root 'other-synthetic-dir'
    [void][IO.Directory]::CreateDirectory($outside)
    [IO.File]::WriteAllText((Join-Path $outside 'ignored.exe'), 'synthetic')
    $type = if ($env:OS -eq 'Windows_NT') { 'Junction' } else { 'SymbolicLink' }
    [void](New-Item -ItemType $type -Path $link -Value $outside)
    try {
        $seen.Clear()
        Expect-Error 'enlaces' { Invoke-Check }
        Expect-Error 'enlaces' { & $verify -DistDir $link -ExpectedPublisherThumbprint $pin }
        if ($seen.Count) { throw 'Linked staging inventory reached provider.' }
    } finally { [IO.Directory]::Delete($link) }
    if (-not [IO.File]::Exists((Join-Path $outside 'ignored.exe'))) { throw 'Link target changed.' }
    'PASS: reparse directory and reparse staging root rejected before provider'

    if ((Get-FixtureState) -cne $before) { throw 'Staging contents changed.' }
    'PASS: all original staging files remain unchanged; no output file'
} finally {
    $rootAbs = [IO.Path]::GetFullPath($root)
    if ([IO.Path]::GetDirectoryName($rootAbs).TrimEnd([char[]]@('\','/')) -eq
        $parent.TrimEnd([char[]]@('\','/')) -and
        [IO.Path]::GetFileName($rootAbs) -match '^tesselgg-publisher-test-[0-9a-f]{32}$' -and
        [IO.Directory]::Exists($rootAbs)) {
        [IO.Directory]::Delete($rootAbs, $true)
    }
}
