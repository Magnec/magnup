#!/usr/bin/env bash
# Signs release files with Ed25519: writes FILE.sig (raw 64 bytes) for every FILE
# (docs/SURUM-IMZA.md). The path of the secret key must be in the MAGNUP_SIGN_KEY
# environment variable.
#
#   MAGNUP_SIGN_KEY=~/.magnup/signing/magnup-release.pem tools/sign-release.sh FILE...
#   tools/sign-release.sh --pub          # the key's public half (base64), built into the app
#
# Without MAGNUP_SIGN_KEY it warns and does nothing (development build); with
# MAGNUP_SIGN_REQUIRED=1 it fails instead.
set -euo pipefail
KEY="${MAGNUP_SIGN_KEY:-}"
if [[ -z "$KEY" ]]; then
  if [[ "${MAGNUP_SIGN_REQUIRED:-}" == 1 ]]; then echo "ERROR: MAGNUP_SIGN_KEY is not set (signing is required)" >&2; exit 1; fi
  [[ "${1:-}" == --pub ]] && exit 0
  echo "    warning: MAGNUP_SIGN_KEY is not set, not signed: $*" >&2
  exit 0
fi
command -v openssl >/dev/null || { echo "ERROR: openssl missing" >&2; exit 1; }
[[ -f "$KEY" && -r "$KEY" ]] || { echo "ERROR: cannot read MAGNUP_SIGN_KEY: $KEY" >&2; exit 1; }
# Readable by others: refuse (the key would be as good as public).
if [[ -n "$(find "$KEY" -maxdepth 0 -perm /077)" ]]; then
  echo "ERROR: $KEY is readable by others; chmod 600 \"$KEY\"" >&2
  exit 1
fi
if git -C "$(dirname "$KEY")" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  echo "ERROR: $KEY is inside a git repository; move it out of the repository" >&2
  exit 1
fi
pub() { openssl pkey -in "$KEY" -pubout -outform DER | tail -c 32 | base64 -w0; }
if [[ "${1:-}" == --pub ]]; then pub; echo; exit 0; fi
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
openssl pkey -in "$KEY" -pubout -out "$TMP/pub.pem"
for f in "$@"; do
  [[ -f "$f" ]] || { echo "ERROR: no such file: $f" >&2; exit 1; }
  openssl pkeyutl -sign -rawin -inkey "$KEY" -in "$f" -out "$f.sig"
  openssl pkeyutl -verify -rawin -pubin -inkey "$TMP/pub.pem" -in "$f" -sigfile "$f.sig" >/dev/null \
    || { echo "ERROR: could not verify the signature of $f" >&2; exit 1; }
  echo "    signed: $(basename "$f").sig"
done
