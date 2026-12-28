#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo run --locked --quiet -p axxt --example reference | diff -u docs/COMMANDS.md -
if command -v node >/dev/null; then node --input-type=module --check < ui/app.js; node --input-type=module --check < ui/exams.js; fi
if [[ "${AXXT_TEST_CHROME:-}" == 1 ]]; then cargo test --locked -p axxt-core -- --ignored; fi
