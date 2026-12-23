#!/usr/bin/env bash
# Creates the Android signing key on YOUR OWN computer (decision 0040).
#
#   ./android-sign.sh
#
# - The key is written to ~/.magnup/magnup-upload.jks; you type the password yourself.
#   (A key made by older versions, ~/.magnup/magnup-yukleme.jks, is used as it is.)
# - app/android/key.properties is written to point at this key.
# - Neither goes into git. BACK UP the key and its password somewhere safe:
#   if they are lost, no update can be published to the app on Google Play.
# - Never write the password anywhere (chat, documents).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
DIR="$HOME/.magnup"
JKS="$DIR/magnup-upload.jks"
# Older versions named the key magnup-yukleme.jks: keep using it, never make a second key.
[[ ! -f "$JKS" && -f "$DIR/magnup-yukleme.jks" ]] && JKS="$DIR/magnup-yukleme.jks"
PROPS="$ROOT/app/android/key.properties"
command -v keytool >/dev/null || { echo "ERROR: keytool missing (Java must be installed: sudo apt install openjdk-17-jdk)"; exit 1; }
if [[ -f "$JKS" ]]; then
  echo "Key already exists: $JKS (not overwritten)"
else
  mkdir -p "$DIR" && chmod 700 "$DIR"
  echo "Creating a new upload key. It asks for the password twice; choose at least 12 characters."
  keytool -genkeypair -v -keystore "$JKS" -storetype PKCS12 -keyalg RSA -keysize 4096 -validity 10000 \
    -alias magnup -dname "CN=Magnup, O=Magnup, C=TR"
  chmod 600 "$JKS"
fi
read -r -s -p "Key password (for key.properties): " PW; echo
umask 077
cat > "$PROPS" <<P
storeFile=$JKS
storePassword=$PW
keyAlias=magnup
keyPassword=$PW
P
unset PW
echo "Written: $PROPS (readable only by you)"
echo "Fingerprint (SHA-256, for Google Play and Firebase):"
keytool -list -v -keystore "$JKS" -alias magnup 2>/dev/null | grep -E "SHA256:" || true
