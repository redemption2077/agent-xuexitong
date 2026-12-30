#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/test-release-paths.sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo run --locked --quiet -p axxt --example reference | diff -u docs/COMMANDS.md -
if command -v node >/dev/null; then
  node scripts/check-embedded-js.cjs
  for client in ui/*.js; do
    node --input-type=module --check < "$client"
  done
  for test in scripts/*.cjs; do
    node --check "$test"
  done
  if [[ "${AXXT_TEST_MCP:-}" == 1 ]]; then
    cargo build --locked -p axxt
    python3 scripts/check-qa-matrix.py "${CARGO_TARGET_DIR:-target}/debug/axxt"
    for test in scripts/test-*-mcp.cjs; do
      node "$test"
    done
  fi
fi
if [[ "${AXXT_TEST_CHROME:-}" == 1 ]]; then
  cargo test --locked -p axxt-core -- --ignored --test-threads=1
fi
