#!/usr/bin/env bash
# Run before building. A cached local checkout can hide missing modules.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
ignored=$(git ls-files --cached --ignored --exclude-standard)
if [[ -n "$ignored" ]]; then
  printf 'Tracked paths would be ignored on a fresh add:\n%s\n' "$ignored" >&2
  exit 1
fi
git ls-files --error-unmatch -- icon.png crates/axxt/build.rs apps/apple/Icon.swift \
  apps/android/LauncherIcon.java apps/android/res/mipmap-anydpi-v26/launcher.xml \
  crates/core/src/{profile,messages,inbox}/tests.rs \
  crates/core/src/messages/{native.rs,official.js} crates/core/src/exam/fixture.html \
  crates/core/src/chapters/{content,directory,receipts}.rs crates/core/src/chapters_qa.rs \
  crates/core/src/exam/{entry.js,page.js,list.rs,list_tests.rs,review_browser_tests.rs} \
  scripts/check-embedded-js.cjs scripts/test-release-paths.sh scripts/build-{android,ios,macos,release-rust}.sh scripts/test-{work,discovery}-mcp.cjs \
  apps/{ios,macos}/App.swift apps/ios/Bridge.h apps/android/AndroidManifest.xml \
  apps/android/src/org/axxt/client/MainActivity.java ui/index.html ui/app.js >/dev/null
for name in profile messages inbox; do
  if git check-ignore --no-index -q "crates/core/src/$name/future.rs"; then
    echo "New Rust modules in $name would be ignored" >&2
    exit 1
  fi
  for path in "$name/data" "custom/$name/data" "crates/core/src/$name/private.json"; do
    git check-ignore --no-index -q "$path" || { echo "Unprotected $path" >&2; exit 1; }
  done
done
for path in .env test/rust-session.json user/cookies.json test/operator.json \
  tmp/agent.key test/log.jsonl tmp/chat.sqlite3 user/profiles/a/data \
  tmp/rust-batches.json tmp/accounts.lock tmp/profile-readers.lock; do
  git check-ignore --no-index -q "$path" || { echo "Unprotected $path" >&2; exit 1; }
done
