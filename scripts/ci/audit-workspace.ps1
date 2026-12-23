# Run from the workspace root on a trusted runner with cargo-audit 0.23.0 installed.
# This helper is intentionally not invoked by portable-regression CI; that suite has synthetic locks.
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
if (-not (Test-Path -LiteralPath 'Cargo.lock' -PathType Leaf)) {
    throw 'The workspace Cargo.lock is missing; the advisory scan did not run.'
}
if (-not $env:RUNNER_TEMP -or -not [IO.Path]::IsPathFullyQualified($env:RUNNER_TEMP) -or
    -not (Test-Path -LiteralPath $env:RUNNER_TEMP -PathType Container) -or
    $env:GITHUB_RUN_ID -notmatch '^[0-9]+$' -or $env:GITHUB_RUN_ATTEMPT -notmatch '^[0-9]+$') {
    throw 'An isolated runner directory and numeric run identifiers are required for cargo-audit.'
}
$db = Join-Path $env:RUNNER_TEMP "cargo-audit-advisory-db-${env:GITHUB_RUN_ID}-${env:GITHUB_RUN_ATTEMPT}"
$version = & cargo audit --version
if ($LASTEXITCODE -ne 0 -or ($version -join [Environment]::NewLine).Trim() -cnotmatch '^cargo-audit(?:-audit)? 0\.23\.0$') {
    throw 'cargo-audit 0.23.0 is required; the advisory scan did not run.'
}
& cargo audit --db $db --deny warnings
exit $LASTEXITCODE
