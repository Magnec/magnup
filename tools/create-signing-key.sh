#!/usr/bin/env bash
# Creates the Magnup release signing key (Ed25519) on the project owner's OWN computer
# (docs/SURUM-IMZA.md).
#
#   tools/create-signing-key.sh                  # ~/.magnup/signing/magnup-release.pem
#   tools/create-signing-key.sh /path/key.pem
#
# The secret key exists only in this file (mode 0600); it is never sent anywhere or put
# into the repository. The public key is printed and written to KEY.pub: that one goes
# into the repository (packaging/release.pub) and is built into the app.
set -euo pipefail
KEY="${1:-$HOME/.magnup/signing/magnup-release.pem}"
# Older versions created the key at ~/.magnup/imza/magnup-surum.pem. Releases signed with it
# expect it: do not quietly make a second key next to it.
OLD_KEY="$HOME/.magnup/imza/magnup-surum.pem"
if [[ -z "${1:-}" && -e "$OLD_KEY" ]]; then
  echo "ERROR: a release key already exists at $OLD_KEY (created by an older version);" >&2
  echo "       keep using it (export MAGNUP_SIGN_KEY=$OLD_KEY) or give a path explicitly" >&2
  exit 1
fi
command -v openssl >/dev/null || { echo "ERROR: openssl missing (sudo apt install openssl)" >&2; exit 1; }
[[ -e "$KEY" ]] && { echo "ERROR: $KEY already exists; not overwriting it (releases signed with the old key expect it)" >&2; exit 1; }
DIR="$(dirname "$KEY")"
mkdir -p "$DIR"
chmod 700 "$DIR"
# A key inside a git work tree is one 'git add -A' away from being published.
if git -C "$DIR" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  echo "ERROR: $DIR is inside a git repository; put the key somewhere outside the repository" >&2
  exit 1
fi
umask 077
openssl genpkey -algorithm ed25519 -out "$KEY"
chmod 600 "$KEY"
PUB="$(openssl pkey -in "$KEY" -pubout -outform DER | tail -c 32 | base64 -w0)"
printf '%s\n' "$PUB" > "$KEY.pub"
chmod 644 "$KEY.pub"
echo "Secret key : $KEY   (back it up: an encrypted USB stick or a password manager)"
echo "Public key : $PUB"
echo "             ($KEY.pub; put it into the repository as packaging/release.pub)"
echo
echo "When preparing a release:  export MAGNUP_SIGN_KEY=$KEY"
