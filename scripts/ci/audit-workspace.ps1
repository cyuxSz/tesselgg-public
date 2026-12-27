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
# Transitive crates marked unmaintained, with no known vulnerability and no release of
# their parents without them (checked 2026-12-22). Any other advisory still fails.
$unmaintained = @(
    'RUSTSEC-2026-0543' # chrono: iroh 1.7.0, netwatch 0.20.3
    'RUSTSEC-2026-0370' # zvariant: zbus 5, Linux accessibility through eframe 0.38.1
    'RUSTSEC-2026-0371' # zbus_names: same path
    'RUSTSEC-2026-0372' # zvariant_derive: same path
    # Through gpui-kit 0.13.0, the base of the GPUI interface:
    'RUSTSEC-2024-0384' # instant: gpui-base and gpui-component
    'RUSTSEC-2024-0436' # paste: gpui-component, only while compiling
    'RUSTSEC-2025-0134' # rustls-pemfile: gpui-pre-reqwest, not built on Windows
    'RUSTSEC-2026-0192' # ttf-parser: gpui-pre and fontdb
)
# Known vulnerability with no compatible fix (checked 2026-12-27). Linux only: a local user can cut the app
# off from D-Bus. Needs zbus 6.9, and accesskit_unix 0.24.2 still requires zbus 5. Remove it once
# `cargo update -p zbus` or a newer gpui-kit and eframe leave no zbus below 6.9 in Cargo.lock.
$waiting = @(
    'RUSTSEC-2026-0724' # zbus 5.19.0: gpui-kit 0.13.0 and eframe 0.38.1
)
$ignore = $unmaintained + $waiting | ForEach-Object { '--ignore', $_ }
& cargo audit --db $db --deny warnings @ignore
exit $LASTEXITCODE
