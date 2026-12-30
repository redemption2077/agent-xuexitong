#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
out=${AXXT_OUT:-"$PWD/dist"}/macos
app="$out/Agent Xuexitong.app"
bin="$app/Contents/MacOS"
mkdir -p "$bin" "$app/Contents/Resources" "$out/Agent.iconset"
cargo build --locked --release -p axxt
cp "${CARGO_TARGET_DIR:-$PWD/target}/release/axxt" "$bin/axxt"
cp apps/macos/Info.plist "$app/Contents/"
cp LICENSE THIRD_PARTY.md "$app/Contents/Resources/"
mkdir -p "$app/Contents/Resources/licenses"
cp licenses/*.txt "$app/Contents/Resources/licenses/"
swift apps/apple/Icon.swift macos "$out/Agent.iconset"
iconutil -c icns "$out/Agent.iconset" -o "$app/Contents/Resources/Agent.icns"
swiftc -parse-as-library -file-prefix-map "$HOME=/build" -O -swift-version 5 -framework AppKit -framework WebKit -framework CoreLocation -framework UserNotifications apps/apple/Position.swift apps/apple/OfflineFiles.swift apps/apple/LocalAlerts.swift apps/macos/App.swift -o "$bin/AgentXuexitong"
codesign --force --sign - "$bin/axxt"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"
ditto -c -k --keepParent "$app" "$out/AgentXuexitong-macos-$(uname -m).zip"
echo "$app"
