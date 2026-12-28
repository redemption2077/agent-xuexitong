#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
arch=${1:?Use aarch64 or x86_64}
case "$arch" in aarch64|x86_64) ;; *) exit 2 ;; esac
src="${CARGO_TARGET_DIR:-$PWD/target}/$arch-unknown-linux-musl/release/axxt"
test -x "$src"
out=${AXXT_OUT:-"$PWD/dist"}/linux-$arch
mkdir -p "$out"
out=$(cd "$out"; pwd)
dir="$out/rootfs"
mkdir -p "$dir/usr/local/bin" "$dir/usr/share/doc/axxt/licenses" "$dir/data/account" "$dir/data/downloads"
chmod 700 "$dir/data" "$dir/data/"*
touch "$dir/data/account/.empty" "$dir/data/downloads/.empty"
cp "$src" "$dir/usr/local/bin/axxt"
cp LICENSE THIRD_PARTY.md "$dir/usr/share/doc/axxt/"
cp licenses/*.txt "$dir/usr/share/doc/axxt/licenses/"
cp deploy/Dockerfile.static "$out/Dockerfile"
cp compose.yaml "$out/"
printf '%s\n' 'Only the contents of rootfs are added to the image.' 'Run ./rootfs/usr/local/bin/axxt --help or docker compose up --build -d' > "$out/README.txt"
(cd "$out"; COPYFILE_DISABLE=1 tar -czf "../axxt-linux-$arch.tar.gz" Dockerfile compose.yaml README.txt rootfs)
