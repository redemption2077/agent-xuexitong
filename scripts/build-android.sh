#!/usr/bin/env bash
# ARM64 local test APK. No Gradle daemon, global SDK changes or production signing.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK}"
: "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to the unpacked NDK}"
: "${JAVA_HOME:?Set JAVA_HOME to a JDK 17+}"
tools="$ANDROID_HOME/build-tools/${ANDROID_BUILD_TOOLS:-36.0.0}"
jar="$ANDROID_HOME/platforms/${ANDROID_PLATFORM:-android-37.0}/android.jar"
case "$(uname -s)" in
  Darwin) host=darwin-x86_64 ;;
  Linux) host=linux-x86_64 ;;
  *) echo "Use macOS or Linux" >&2; exit 1 ;;
esac
bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$host/bin"
export PATH="$JAVA_HOME/bin:$tools:$PATH"
export CC_aarch64_linux_android="$bin/aarch64-linux-android26-clang"
export AR_aarch64_linux_android="$bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
out=${AXXT_OUT:-"$PWD/dist"}/android
mkdir -p "$out"
out=$(cd "$out"; pwd)
scratch=$(mktemp -d "$out/build.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$scratch"/{classes,apk/lib/arm64-v8a}
scripts/build-release-rust.sh --target aarch64-linux-android -p axxt-mobile
cp "${CARGO_TARGET_DIR:-$PWD/target}/aarch64-linux-android/release/libaxxt_mobile.so" "$scratch/apk/lib/arm64-v8a/"
mkdir -p "$scratch/apk/assets/licenses"
cp LICENSE THIRD_PARTY.md "$scratch/apk/assets/"
cp licenses/*.txt "$scratch/apk/assets/licenses/"
cp -R apps/android/res "$scratch/res"
mkdir -p "$scratch/res/drawable-nodpi"
java -Djava.awt.headless=true apps/android/LauncherIcon.java icon.png "$scratch/res/drawable-nodpi/portrait.png"
aapt2 compile --dir "$scratch/res" -o "$scratch/res.zip"
aapt2 link -I "$jar" --manifest apps/android/AndroidManifest.xml -o "$scratch/base.apk" "$scratch/res.zip"
javac -encoding UTF-8 --release 11 -classpath "$jar" -d "$scratch/classes" apps/android/src/org/axxt/client/*.java
d8 --lib "$jar" --min-api 26 --output "$scratch/apk" "$scratch/classes/org/axxt/client/"*.class
(cd "$scratch/apk"; zip -q -r "$scratch/base.apk" lib assets classes.dex)
zipalign -P 16 -f 4 "$scratch/base.apk" "$scratch/aligned.apk"
key=${AXXT_TEST_KEY:-"$out/debug.keystore"}
if [ ! -e "$key" ];then
  (umask 077; keytool -genkeypair -keystore "$key" -storepass android -alias axxt-test -keypass android \
      -keyalg RSA -keysize 2048 -validity 3650 -dname "CN=Agent Xuexitong Local Test")
fi
apk="$out/AgentXuexitong-arm64-test.apk"
apksigner sign --ks "$key" --ks-key-alias axxt-test --ks-pass pass:android --out "$apk" "$scratch/aligned.apk"
apksigner verify --verbose "$apk"
zipalign -c -P 16 4 "$apk"
echo "$apk"
