#!/usr/bin/env bash
# Signs the Magnup Android packages with YOUR OWN key (decision 0040).
#
#   ./sign.sh
#
# The APKs and the AAB in this folder come signed with a temporary debug key; they must
# not be distributed like that. The script re-signs them with your upload key and writes
# them to the signed/ folder:
#   - signed/magnup_client-VERSION-android-arm64.apk, -armv7.apk  → magnup.com/download (put into the site package)
#   - signed/magnup_client-VERSION-android.aab                   → Google Play Console
#
# If there is no key it creates one first: ~/.magnup/magnup-upload.jks (you choose the
# password). A key made by older versions (~/.magnup/magnup-yukleme.jks) is used as it is.
# BACK UP the key and the password; if they are lost, the same app can no longer be updated.
# The password is not written anywhere; it stays in memory only while this script runs.
#
# Requirements: Java (sudo apt install openjdk-17-jdk-headless) and zip.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
KS="${MAGNUP_KEYSTORE:-}"
if [[ -z "$KS" ]]; then
  KS="$HOME/.magnup/magnup-upload.jks"
  # Older versions named the key magnup-yukleme.jks: keep using it, never make a second key.
  [[ ! -f "$KS" && -f "$HOME/.magnup/magnup-yukleme.jks" ]] && KS="$HOME/.magnup/magnup-yukleme.jks"
fi
ALIAS="${MAGNUP_KEY_ALIAS:-magnup}"
OUT="$HERE/signed"

for t in java keytool jarsigner zip; do
  command -v "$t" >/dev/null || { echo "ERROR: '$t' missing. Install: sudo apt install openjdk-17-jdk-headless zip"; exit 1; }
done

if [[ ! -f "$KS" ]]; then
  echo "No upload key; creating it now: $KS"
  echo "It asks for the password twice. Choose at least 12 characters and save it in a password manager."
  mkdir -p "$(dirname "$KS")" && chmod 700 "$(dirname "$KS")"
  keytool -genkeypair -v -keystore "$KS" -storetype PKCS12 -keyalg RSA -keysize 4096 -validity 10000 \
    -alias "$ALIAS" -dname "CN=Magnup, O=Magnup, C=TR"
  chmod 600 "$KS"
  echo
fi

read -r -s -p "Key password: " MAGNUP_KS_PW; echo
export MAGNUP_KS_PW
keytool -list -keystore "$KS" -alias "$ALIAS" -storepass:env MAGNUP_KS_PW >/dev/null 2>&1 || { echo "ERROR: wrong password or no '$ALIAS' key"; exit 1; }

rm -rf "$OUT" && mkdir -p "$OUT"
shopt -s nullglob
for apk in "$HERE"/*.apk; do
  name="$(basename "$apk")"
  java -jar "$HERE/apksigner.jar" sign --ks "$KS" --ks-key-alias "$ALIAS" \
    --ks-pass env:MAGNUP_KS_PW --key-pass env:MAGNUP_KS_PW --out "$OUT/$name" "$apk"
  java -jar "$HERE/apksigner.jar" verify "$OUT/$name" >/dev/null
  rm -f "$OUT/$name.idsig"
  echo "  signed: signed/$name"
done
for aab in "$HERE"/*.aab; do
  name="$(basename "$aab")"
  cp "$aab" "$OUT/$name"
  # Remove the temporary signature first; Google Play expects a single signer (your upload key).
  zip -q -d "$OUT/$name" 'META-INF/*.SF' 'META-INF/*.RSA' 'META-INF/*.EC' 'META-INF/*.DSA' 'META-INF/MANIFEST.MF' >/dev/null 2>&1 || true
  jarsigner -keystore "$KS" -storepass:env MAGNUP_KS_PW -keypass:env MAGNUP_KS_PW \
    -sigalg SHA256withRSA -digestalg SHA-256 "$OUT/$name" "$ALIAS" >/dev/null
  jarsigner -verify "$OUT/$name" >/dev/null
  echo "  signed: signed/$name"
done
unset MAGNUP_KS_PW

echo
echo "Certificate fingerprint (SHA-256), if Firebase or Google Play asks for it:"
keytool -printcert -jarfile "$(ls "$OUT"/*.apk | head -1)" 2>/dev/null | grep -E "SHA256:" | head -1 || true
echo
echo "Next steps:"
echo "  1. Copy the arm64 and armv7 APKs from signed/ into the site package's www/download/ folder,"
echo "     then install the site package on the server (install-site.sh updates the download list itself)."
echo "  2. Upload signed/*.aab to Google Play Console (Testing → Internal testing)."
