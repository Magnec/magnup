#!/usr/bin/env bash
# Builds the server package:  ./package-server.sh  →  magnup_server-VERSION-linux-amd64.tar.gz
#
# The package holds magnupd, magnup-omni (the support centre's channels and the bridges,
# karar 0062), magnup-wa-bridge (WhatsApp, needs Go 1.26+),
# install.sh (= packaging/server/install.sh) and web/ (the web client). The magnup.com website is a separate package: ./package-site.sh
set -euo pipefail
cd "$(dirname "$0")"
VER="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
# No folder of the machine that builds goes into the programs. OpenSSL writes its own build
# folder into itself: build under a root-owned one for a release (CARGO_TARGET_DIR).
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME/.cargo=/cargo --remap-path-prefix=$PWD=/magnup"
BUILD="${CARGO_TARGET_DIR:-$PWD/target}"
cargo build --release ${CARGO_JOBS:+-j$CARGO_JOBS} -p magnupd -p magnup-omni
OUT="magnup_server-$VER-linux-amd64"
rm -rf "target/$OUT" && mkdir -p "target/$OUT"
cp "$BUILD/release/magnupd" "$BUILD/release/magnup-omni" "target/$OUT/"
( cd wa-bridge && CGO_ENABLED=0 GOOS=linux GOARCH=amd64 "${GO_BIN:-go}" build -trimpath -ldflags "-s -w -X main.buildVersion=$VER" -o "../target/$OUT/magnup-wa-bridge" . )
# Already stripped by the release profile (Cargo.toml); kept for builds with other profiles.
strip "target/$OUT/magnupd" "target/$OUT/magnup-omni" || true
# Web client: every server serves it at its own address (decision 0039).
# Flutter: FLUTTER_BIN, otherwise the one on PATH. /tmp/flutter-sdk is used only if it is
# ours and nobody else can write to it (someone could put a fake flutter into a shared /tmp).
FL="${FLUTTER_BIN:-}"
if [[ -z "$FL" && -d /tmp/flutter-sdk/bin && -O /tmp/flutter-sdk && -O /tmp/flutter-sdk/bin ]] \
   && [[ -z "$(find /tmp/flutter-sdk /tmp/flutter-sdk/bin -maxdepth 0 -perm /022)" ]]; then
  FL=/tmp/flutter-sdk/bin
fi
# From nothing: Flutter's cache remembers another folder of the same checkout and then leaves
# the program itself out without a word.
rm -rf app/build/web app/.dart_tool/flutter_build
( cd app && PATH="${FL:+$FL:}$PATH" flutter build web --release --no-wasm-dry-run --dart-define=MAGNUP_VERSION="$VER" >/dev/null )
for f in index.html main.dart.js flutter_bootstrap.js magnup_sw.js; do
  [[ -s "app/build/web/$f" ]] || { echo "ERROR: the web app was not built ($f is missing)"; exit 1; }
done
cp -r app/build/web "target/$OUT/web"
tar -C app/build -czf "target/magnupd-web-$VER.tar.gz" web
cp packaging/server/install.sh "target/$OUT/install.sh"
chmod +x "target/$OUT/install.sh"
tar -C target -czf "$OUT.tar.gz" "$OUT"
sha256sum "$OUT.tar.gz" > "$OUT.tar.gz.sha256"
tools/sign-release.sh "$OUT.tar.gz"   # if MAGNUP_SIGN_KEY is set (docs/SURUM-IMZA.md)
echo "$OUT.tar.gz"
