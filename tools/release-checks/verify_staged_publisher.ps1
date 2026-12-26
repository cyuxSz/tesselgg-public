#Requires -Version 5.1
<#
.SYNOPSIS
Comprueba los EXE y DLL de una carpeta ya preparada y el publicador esperado.
.DESCRIPTION
Herramienta opcional, solo lectura. Requiere Windows para la comprobacion real.
No compila, firma, empaqueta ni modifica el workflow. Los datos, scripts y el ZIP
no se validan. Use una carpeta de confianza que no cambie durante la comprobacion.
El identificador del certificado se obtiene de una fuente independiente del
paquete. Actualicelo si se rota el certificado.
.EXAMPLE
.\verify_staged_publisher.ps1 -DistDir $stage -ExpectedPublisherThumbprint $pin
#>
[CmdletBinding()]
param([string]$DistDir, [string]$ExpectedPublisherThumbprint)
$ErrorActionPreference = 'Stop'

function ConvertTo-PublisherPin([string]$Value) {
    $normalized = ($Value -replace '\s', '').ToUpperInvariant()
    if ($normalized -cmatch '^[0-9A-F]{40}$') { return $normalized }
}

$expected = ConvertTo-PublisherPin $ExpectedPublisherThumbprint
if (-not $expected) { throw 'Indique ExpectedPublisherThumbprint: 40 caracteres hexadecimales.' }
if ([string]::IsNullOrWhiteSpace($DistDir)) { throw 'Indique la carpeta de staging con DistDir.' }
$stage = Get-Item -LiteralPath $DistDir -Force
if ($stage -isnot [IO.DirectoryInfo]) { throw 'El staging debe ser un directorio de archivos.' }

$pending = [Collections.Generic.Stack[IO.DirectoryInfo]]::new()
$binaries = [Collections.Generic.List[IO.FileInfo]]::new()
$pending.Push($stage)
$hasMain = $false
while ($pending.Count) {
    $dir = $pending.Pop()
    # No seguir enlaces de directorio ni siquiera durante el inventario.
    if ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "No se admiten enlaces en el staging: '$($dir.FullName)'."
    }
    foreach ($entry in (Get-ChildItem -LiteralPath $dir.FullName -Force)) {
        if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "No se admiten enlaces en el staging: '$($entry.FullName)'."
        }
        if ($entry.PSIsContainer) {
            $pending.Push($entry)
        } elseif ($entry.Extension -in '.exe', '.dll') {
            $binaries.Add($entry)
            if ($dir.FullName -eq $stage.FullName -and $entry.Name -ieq 'tesselgg.exe') {
                $hasMain = $true
            }
        }
    }
}
if (-not $hasMain) { throw 'Falta tesselgg.exe en la raiz del staging.' }

foreach ($file in $binaries) {
    $signature = Get-AuthenticodeSignature -LiteralPath $file.FullName -ErrorAction Stop
    if ($null -eq $signature -or $signature.Status -ne 'Valid') {
        throw "Firma no valida en '$($file.FullName)': '$($signature.Status)'."
    }
    $actual = ConvertTo-PublisherPin $signature.SignerCertificate.Thumbprint
    if ($actual -cne $expected) { throw "Publicador distinto del esperado: '$($file.FullName)'." }
}
[pscustomobject]@{ VerifiedBinaries = $binaries.Count }
