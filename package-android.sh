#!/usr/bin/env bash
# Android distribution package:  ./package-android.sh  →  magnup_client-VERSION-android.tar.gz
#
# It holds the APKs, the AAB for Google Play, apksigner.jar and sign.sh. The project owner
# unpacks it on their own computer and signs it with their own key using ./sign.sh
# (decision 0040). Run ./build-android.sh first.
set -euo pipefail
cd "$(dirname "$0")"
VER="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
SIGNER="$(ls -d "$ANDROID_HOME"/build-tools/*/lib/apksigner.jar 2>/dev/null | sort -V | tail -1 || true)"
[[ -n "$SIGNER" ]] || { echo "apksigner.jar not found (Android SDK build-tools)"; exit 1; }
OUT="magnup_client-$VER-android"
rm -rf "target/$OUT" && mkdir -p "target/$OUT"
# x86_64 (Chromebook, emulator) is left out of the package; the AAB on Google Play has it.
# If needed: MAGNUP_X86=1 ./package-android.sh
ABIS="arm64 armv7"; [[ "${MAGNUP_X86:-}" == 1 ]] && ABIS="$ABIS x86_64"
for f in $ABIS; do
  A="dist/magnup_client-$VER-android-$f.apk"
  [[ -f "$A" ]] || { echo "run ./build-android.sh first ($A missing)"; exit 1; }
  cp "$A" "target/$OUT/"
done
[[ -f "dist/magnup_client-$VER-android.aab" ]] && cp "dist/magnup_client-$VER-android.aab" "target/$OUT/"
cp "$SIGNER" "target/$OUT/apksigner.jar"
cp "$(dirname "$(dirname "$SIGNER")")/NOTICE.txt" "target/$OUT/NOTICE-apksigner.txt"
cp packaging/android/sign.sh packaging/android/README.txt "target/$OUT/"
tar -C target -czf "$OUT.tar.gz" "$OUT"
sha256sum "$OUT.tar.gz" > "$OUT.tar.gz.sha256"
tools/sign-release.sh "$OUT.tar.gz"   # if MAGNUP_SIGN_KEY is set (docs/SURUM-IMZA.md)
echo "$OUT.tar.gz"
