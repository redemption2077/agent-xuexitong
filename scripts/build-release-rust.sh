#!/usr/bin/env bash
# Strip absolute paths in Rust's file!() strings as well as debug symbols.
# Cargo's encoded flag format keeps a path containing spaces a single argument.
set -euo pipefail
cd "$(dirname "$0")/.."
flags=${CARGO_ENCODED_RUSTFLAGS-}
if [[ -z "${CARGO_ENCODED_RUSTFLAGS+x}" && -n "${RUSTFLAGS-}" ]]; then
  # Cargo splits ordinary RUSTFLAGS at spaces.
  read -r -a original <<< "$RUSTFLAGS"
  flags=$(IFS=$'\x1f'; printf '%s' "${original[*]}")
fi
axxt_remap_source() {
  [[ "$1" == /* && "$1" != / ]] || return 0
  if [[ -n "$flags" ]]; then flags+=$'\x1f'; fi
  flags+="--remap-path-prefix=$1=$2"
}
# rustc uses the last match, so put the narrower prefixes last.
axxt_remap_source "${HOME-}" /build/home
axxt_remap_source "$PWD" /build/project
axxt_remap_source "${CARGO_HOME:-$HOME/.cargo}" /build/cargo
axxt_remap_source "${RUSTUP_HOME:-$HOME/.rustup}" /build/rustup
axxt_remap_source "${CARGO_TARGET_DIR:-$PWD/target}" /build/target
export CARGO_ENCODED_RUSTFLAGS="$flags"
exec cargo build --locked --release "$@"
