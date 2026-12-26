#!/usr/bin/env bash
# Builds the magnup.com website package:  ./package-site.sh  →  magnup_site-VERSION.tar.gz
# Run ./build.sh (the app's .deb) and ./package-server.sh (magnupd) first.
set -euo pipefail
cd "$(dirname "$0")"
VER="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
DEB="dist/magnup_client-${VER}-linux-amd64.deb"
BIN="target/magnup_server-$VER-linux-amd64/magnupd"
[[ -f "$DEB" ]] || { echo "run ./build.sh first"; exit 1; }
[[ -f "$BIN" ]] || { echo "run ./package-server.sh first"; exit 1; }
OUT="magnup_site-$VER"
rm -rf "target/$OUT" && mkdir -p "target/$OUT/www/download"
cp -r site/index.html site/style.css site/site.js site/img site/fonts site/mascot.svg site/brand site/status.json "target/$OUT/www/"
# The /protocol, /game-api, /encryption, /bots, /en/bots, /lua, /en/lua, /changelog, /en/changelog, /servers, /en/servers, /license, /en/license pages; version and method count on the home page (decisions 0045, 0047)
# Since decision 0060 also /privacy, /terms, /imprint, /help, /self-hosting, /brand, /status, /blog (and /en/…), the RSS
# feeds, the brand kit zip and sitemap.xml. Company details come from site/company.json.
python3 site/build_doc.py "target/$OUT/www" | tee "target/$OUT.build.log"
# Every page's JavaScript must parse; otherwise the package is not made.
python3 tools/check-site-js.py "target/$OUT/www"
if grep -q "site/company.json: empty fields" "target/$OUT.build.log"; then
  echo "    warning: site/company.json has empty fields; the legal pages show [to be filled in] for them"
fi
# Bot libraries: magnup.com/sdk/magnup.py and /sdk/magnup.js (decision 0047)
mkdir -p "target/$OUT/www/sdk" && cp sdk/python/magnup.py sdk/js/magnup.js "target/$OUT/www/sdk/"
# The one-line installer: curl -fsSL https://magnup.com/install | sh
cp packaging/server/install.sh "target/$OUT/www/install"
cp "$BIN" "target/$OUT/www/download/magnupd-linux-amd64"
for p in magnup-omni magnup-wa-bridge; do cp "$(dirname "$BIN")/$p" "target/$OUT/www/download/$p-linux-amd64"; done
cp "$DEB" "target/$OUT/www/download/"
# Source code (AGPL-3.0, decision 0049): archive of the last commit, magnup.com/license#source
if [[ -n "$(git status --porcelain)" ]]; then echo "    warning: uncommitted changes are not in the source archive"; fi
git archive --format=tar.gz --prefix="magnup-$VER/" -o "target/$OUT/www/download/magnup_source.tar.gz" HEAD
WEBTGZ="target/magnupd-web-$VER.tar.gz"
[[ -f "$WEBTGZ" ]] || { echo "run ./package-server.sh first (web client)"; exit 1; }
cp "$WEBTGZ" "target/$OUT/www/download/magnupd-web.tar.gz"
# Android APKs: only when signed with the real key (built while app/android/key.properties
# existed). Otherwise the project owner signs the magnup_client-…-android package and puts
# the signed APKs into the site package's www/download/ folder; install-site.sh updates the list.
if [[ -f app/android/key.properties ]]; then
  for f in dist/magnup_client-"$VER"-android-arm64.apk dist/magnup_client-"$VER"-android-armv7.apk; do if [[ -f "$f" ]]; then cp "$f" "target/$OUT/www/download/"; fi; done
else
  echo "    APKs not added (signed with the temporary key): put them into www/download/ after sign.sh"
fi
# Release signatures (docs/SURUM-IMZA.md): with MAGNUP_SIGN_KEY, a FILE.sig next to every
# download; otherwise build.sh's .deb signature (if any) is copied. The updater needs .deb.sig.
if [[ -n "${MAGNUP_SIGN_KEY:-}" ]]; then
  for f in "target/$OUT/www/download/"*; do
    case "$f" in *.sig|*/versions.json) continue ;; esac
    tools/sign-release.sh "$f"
  done
elif [[ -f "$DEB.sig" ]]; then
  cp "$DEB.sig" "target/$OUT/www/download/"
else
  echo "    warning: the .deb is unsigned; desktop apps will not install this version by themselves (docs/SURUM-IMZA.md)"
fi
mkdir -p "target/$OUT/app" && tar -xzf "$WEBTGZ" -C "target/$OUT/app" --strip-components=1
python3 - "$OUT" "$VER" <<'PY'
import json, os, sys
out, ver = sys.argv[1], sys.argv[2]
d = f"target/{out}/www/download"
import hashlib
def sha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()
files = [{"name": n, "size": os.path.getsize(os.path.join(d, n)), "sha256": sha(os.path.join(d, n))} for n in sorted(os.listdir(d)) if n != "versions.json"]
# The desktop app reads this to offer updates (decision 0048).
json.dump({"version": ver, "chat": "chat.magnup.com", "notes": "https://magnup.com/changelog", "notes_en": "https://magnup.com/en/changelog", "files": files},
          open(os.path.join(d, "versions.json"), "w"), ensure_ascii=False)
PY
cargo build --release -p magnup-push
cp "${CARGO_TARGET_DIR:-target}/release/magnup-push" "target/$OUT/" && strip "target/$OUT/magnup-push" || true
cp site/Caddyfile site/install-site.sh site/README.md "target/$OUT/"
tar -C target -czf "$OUT.tar.gz" "$OUT"
sha256sum "$OUT.tar.gz" > "$OUT.tar.gz.sha256"
tools/sign-release.sh "$OUT.tar.gz"
echo "$OUT.tar.gz"
