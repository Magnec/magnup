#!/usr/bin/env bash
# Builds Magnup for Android (decision 0040).
#
#   ./build-android.sh          # APKs (one per CPU type) + AAB for Google Play
#   ./build-android.sh --apk    # APKs only
#
# Output: dist/magnup_client-<version>-android-arm64.apk, -armv7.apk, -x86_64.apk and dist/magnup_client-<version>-android.aab
#
# Requirements (docs/ANDROID.md): Rust + Android targets, cargo-ndk, Android SDK + NDK,
# Flutter, Java 17+.
# Signing: with android/key.properties if present (see android-sign.sh); otherwise signed
#       with the debug key: fine for trying out, not for Google Play or the website.
# Notifications (FCM): firebase.json is included in the build if present (see
#       docs/ANDROID.md); otherwise the app gets notifications through UnifiedPush only.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
VERSION="$(grep -m1 '^version' "$ROOT/Cargo.toml" | sed -E 's/.*"(.*)".*/\1/')"
OUT="$ROOT/dist"
NDK_VER="27.0.12077973"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/$NDK_VER}"

for tool in cargo cargo-ndk flutter java; do
  command -v "$tool" >/dev/null || { echo "ERROR: '$tool' not found. See docs/ANDROID.md"; exit 1; }
done
[[ -d "$ANDROID_NDK_HOME" ]] || { echo "ERROR: NDK missing: $ANDROID_NDK_HOME (sdkmanager \"ndk;$NDK_VER\")"; exit 1; }

# No folder of the machine that builds goes into the program.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME/.cargo=/cargo --remap-path-prefix=$ROOT=/magnup"
echo "==> Rust core (arm64, armv7, x86_64)"
JNI="$ROOT/app/android/app/src/main/jniLibs"
rm -rf "$JNI"
(cd "$ROOT" && cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -P 26 -o "$JNI" build --release -p magnup-ffi)

echo "==> Flutter"
cd "$ROOT/app"
DEFINES=()
if [[ -f "$ROOT/firebase.json" ]]; then
  echo "    firebase.json found: FCM notifications on"
  DEFINES=(--dart-define-from-file="$ROOT/firebase.json")
else
  echo "    no firebase.json: UnifiedPush only"
fi
[[ -f android/key.properties ]] || echo "    WARNING: no android/key.properties, signing with the debug key (for testing only)"

mkdir -p "$OUT"
flutter build apk --release --split-per-abi "${DEFINES[@]}"
for pair in arm64-v8a:arm64 armeabi-v7a:armv7 x86_64:x86_64; do
  cp "build/app/outputs/flutter-apk/app-${pair%%:*}-release.apk" "$OUT/magnup_client-$VERSION-android-${pair##*:}.apk"
done
if [[ "${1:-}" != "--apk" ]]; then
  flutter build appbundle --release "${DEFINES[@]}"
  cp build/app/outputs/bundle/release/app-release.aab "$OUT/magnup_client-$VERSION-android.aab"
fi
echo "==> Ready:"
ls -lh "$OUT"/magnup_client-"$VERSION"-android*.apk "$OUT"/magnup_client-"$VERSION"-android.aab 2>/dev/null || true
