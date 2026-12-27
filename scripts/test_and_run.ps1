$ErrorActionPreference = "Stop"
cargo test --workspace --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
cargo check --profile release-fast --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
cargo run --locked -p tessel-ui-gpui --bin tesselgg
exit $LASTEXITCODE
