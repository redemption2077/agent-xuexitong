#!/usr/bin/env bash
# SYNTHETIC. Test the same file!() path that survives symbol stripping in
# dependency diagnostics. No profile, platform call or external crate.
set -euo pipefail
cd "$(dirname "$0")/.."
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export CARGO_TARGET_DIR="$scratch/build with spaces"
export AXXT_SAMPLE_PATH="$CARGO_TARGET_DIR/checkout.rs"
mkdir -p "$scratch/src" "$CARGO_TARGET_DIR"
cat > "$scratch/Cargo.toml" <<'TOML'
[package]
name = "axxt-path-probe"
version = "0.0.0"
edition = "2024"

[workspace]
TOML
printf '%s\n' "fn origin() -> &'static str { file!() }" > "$AXXT_SAMPLE_PATH"
cat > "$scratch/src/main.rs" <<'RS'
include!(env!("AXXT_SAMPLE_PATH"));
fn main() {
    #[cfg(qa_plain)] let flag = "plain";
    #[cfg(qa_encoded)] let flag = "encoded";
    println!("{} {}", origin(), flag);
}
RS
manifest="$scratch/Cargo.toml"
cargo generate-lockfile --offline --manifest-path "$manifest"
axxt_verify_release_probe() {
  scripts/build-release-rust.sh --offline --quiet --manifest-path "$manifest"
  test "$("$CARGO_TARGET_DIR/release/axxt-path-probe")" = "/build/target/checkout.rs $1"
}
unset CARGO_ENCODED_RUSTFLAGS
export RUSTFLAGS="--cfg qa_plain -A unexpected_cfgs"
axxt_verify_release_probe plain
export CARGO_ENCODED_RUSTFLAGS=$'--cfg\x1fqa_encoded\x1f-A\x1funexpected_cfgs'
axxt_verify_release_probe encoded
echo "Release paths and caller flags verified"
