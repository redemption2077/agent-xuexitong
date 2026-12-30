#!/usr/bin/env bash
# A simulator app or an unsigned device archive. This script never provisions a phone.
set -euo pipefail
cd "$(dirname "$0")/.."
mode=${1:-simulator}
case "$mode" in
  simulator) rust=aarch64-apple-ios-sim; sdk=iphonesimulator; target=arm64-apple-ios16.0-simulator ;;
  device) rust=aarch64-apple-ios; sdk=iphoneos; target=arm64-apple-ios16.0 ;;
  *) echo "Use simulator or device" >&2; exit 2 ;;
esac
export IPHONEOS_DEPLOYMENT_TARGET=16.0
out=${AXXT_OUT:-"$PWD/dist"}/ios-$mode
mkdir -p "$out"
scratch=$(mktemp -d "$out/build.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
app="$scratch/Payload/AgentXuexitong.app"
target_dir=${CARGO_TARGET_DIR:-"$PWD/target"}
mkdir -p "$app"
cargo build --locked --release -p axxt-mobile --target "$rust"
cp apps/ios/Info.plist LICENSE THIRD_PARTY.md "$app/"
if [ "$mode" = device ]; then platform=iPhoneOS; else platform=iPhoneSimulator; fi
plutil -insert CFBundleSupportedPlatforms -json "[\"$platform\"]" "$app/Info.plist"
mkdir -p "$app/licenses"
cp licenses/*.txt "$app/licenses/"
swift apps/apple/Icon.swift ios "$app"
xcrun --sdk "$sdk" swiftc -swift-version 5 -parse-as-library -file-prefix-map "$HOME=/build" -O -sdk "$(xcrun --sdk "$sdk" --show-sdk-path)" -target "$target" \
  -import-objc-header apps/ios/Bridge.h apps/ios/App.swift apps/ios/SignInPane.swift apps/ios/ExamPane.swift apps/ios/OfficialPage.swift apps/apple/Position.swift apps/apple/OfflineFiles.swift apps/apple/LocalAlerts.swift -framework UserNotifications "$target_dir/$rust/release/libaxxt_mobile.a" \
  -framework Security -framework SystemConfiguration -framework UIKit -framework CoreLocation -framework WebKit -o "$app/AgentXuexitong"
xcrun strip -S -x "$app/AgentXuexitong"
if [ "$mode" = simulator ]; then
  codesign --force --sign - "$app"
  ditto -c -k --keepParent "$app" "$scratch/AgentXuexitong-simulator.zip"
  mv "$scratch/AgentXuexitong-simulator.zip" "$out/"
else
  if codesign -d "$app/AgentXuexitong" 2>/dev/null; then codesign --remove-signature "$app/AgentXuexitong"; fi
  ditto -c -k --keepParent "$scratch/Payload" "$scratch/AgentXuexitong-unsigned.ipa"
  mv "$scratch/AgentXuexitong-unsigned.ipa" "$out/"
fi
ditto "$app" "$out/AgentXuexitong.app"
printf '%s\n' "$out/AgentXuexitong.app"
