#!/usr/bin/env bash
# Builds Magnup for Linux and produces a .deb package.
#
#   ./build.sh            # build + package  ->  dist/magnup_client-<version>-linux-amd64.deb
#   ./build.sh --deps     # first installs the required Ubuntu packages (needs sudo)
#
# Requirements: Rust (rustup), Flutter (snap install flutter --classic), dpkg-deb.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
VERSION="$(grep -m1 '^version' "$ROOT/Cargo.toml" | sed -E 's/.*"(.*)".*/\1/')"
ARCH="$(dpkg --print-architecture)"
OUT="$ROOT/dist"
PKG="$OUT/pkgroot"

if [[ "${1:-}" == "--deps" ]]; then
  sudo apt-get update
  sudo apt-get install -y build-essential patchelf clang cmake ninja-build pkg-config \
    libgtk-3-dev libsecret-1-dev liblzma-dev dpkg-dev libwebkit2gtk-4.1-dev
fi

for tool in cargo flutter dpkg-deb; do
  command -v "$tool" >/dev/null || { echo "ERROR: '$tool' not found. See docs/ILK-TUR.md"; exit 1; }
done

# No folder of the machine that builds goes into the program. Flutter still writes the path of
# this checkout into libapp.so and the plugins: build a release from a neutral path.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME/.cargo=/cargo --remap-path-prefix=$ROOT=/magnup"
echo "==> Building the Rust core"
(cd "$ROOT" && cargo build --release -p magnup-ffi)

echo "==> Building the Flutter app"
cd "$ROOT/app"
if [[ ! -d linux ]]; then
  flutter create --platforms=linux --project-name magnup --org com.magnup . >/dev/null
  rm -f test/widget_test.dart
  sed -i 's/"magnup"/"Magnup"/g' linux/runner/my_application.cc
  sed -i 's/gtk_window_set_default_size(window, 1280, 720)/gtk_window_set_default_size(window, 1600, 940)/' linux/runner/my_application.cc
fi
flutter pub get >/dev/null
# External game pages open inside the app (decision 0050 §E): needs WebKitGTK 4.1.
pkg-config --exists webkit2gtk-4.1 || { echo "ERROR: libwebkit2gtk-4.1-dev is not installed (./build.sh --deps)"; exit 1; }
# Public key of the release signature (docs/SURUM-IMZA.md): the updater installs only .debs
# signed with it by itself. Order: MAGNUP_RELEASE_PUBKEY, packaging/release.pub (older
# checkouts: packaging/surum-imza.pub), MAGNUP_SIGN_KEY.
PUB="${MAGNUP_RELEASE_PUBKEY:-}"
for pubfile in "$ROOT/packaging/release.pub" "$ROOT/packaging/surum-imza.pub"; do
  [[ -z "$PUB" && -f "$pubfile" ]] && PUB="$(tr -d ' \n\r' < "$pubfile")"
done
if [[ -n "${MAGNUP_SIGN_KEY:-}" ]]; then
  KPUB="$("$ROOT/tools/sign-release.sh" --pub)"
  [[ -z "$PUB" ]] && PUB="$KPUB"
  [[ "$PUB" == "$KPUB" ]] || { echo "ERROR: MAGNUP_SIGN_KEY does not match the public key to embed ($PUB)"; exit 1; }
fi
if [[ -n "$PUB" ]]; then
  flutter build linux --release --dart-define=MAGNUP_RELEASE_PUBKEY="$PUB"
else
  echo "    warning: no release signing key; this build will not install updates by itself (it opens the download page)"
  flutter build linux --release
fi

BUNDLE="$ROOT/app/build/linux/x64/release/bundle"
cp "${CARGO_TARGET_DIR:-$ROOT/target}/release/libmagnup_ffi.so" "$BUNDLE/lib/"

# The plugins carry the library folders of the machine that built them (RUNPATH): somebody
# with such a folder could have their own library loaded. Only the app's own folder stays.
command -v patchelf >/dev/null || { echo "ERROR: 'patchelf' not found (sudo apt install patchelf)"; exit 1; }
for so in "$BUNDLE"/lib/*.so; do
  if [[ -n "$(patchelf --print-rpath "$so" 2>/dev/null)" ]]; then patchelf --set-rpath '$ORIGIN' "$so"; fi
done

echo "==> Preparing the .deb package"
rm -rf "$PKG"
mkdir -p "$PKG/DEBIAN" "$PKG/opt/magnup" "$PKG/usr/bin" \
  "$PKG/usr/share/applications" "$PKG/usr/share/icons/hicolor/scalable/apps"
cp -a "$BUNDLE/." "$PKG/opt/magnup/"
ln -s /opt/magnup/magnup "$PKG/usr/bin/magnup"
cp "$ROOT/packaging/linux/magnup.desktop" "$PKG/usr/share/applications/"
cp "$ROOT/packaging/linux/magnup.svg" "$PKG/usr/share/icons/hicolor/scalable/apps/"
for s in 16 24 32 48 64 128 256 512; do
  mkdir -p "$PKG/usr/share/icons/hicolor/${s}x${s}/apps"
  cp "$ROOT/packaging/linux/icons/magnup-$s.png" "$PKG/usr/share/icons/hicolor/${s}x${s}/apps/magnup.png"
done
SIZE="$(du -sk "$PKG" | cut -f1)"

cat > "$PKG/DEBIAN/control" <<EOF
Package: magnup
Version: $VERSION
Section: net
Priority: optional
Architecture: $ARCH
Installed-Size: $SIZE
Depends: libgtk-3-0t64 | libgtk-3-0, libsecret-1-0, dbus, libmpv2 | libmpv1, libpulse0, libwebkit2gtk-4.1-0
Maintainer: Magnup <dev@magnup.com>
Homepage: https://magnup.com
Description: Magnup chat app
 Text, voice and video chat. This version also connects to classic IRC
 servers; you can be connected to several servers at once.
EOF

# Refresh the icon cache and menu after install and removal.
cat > "$PKG/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
EOF
cp "$PKG/DEBIAN/postinst" "$PKG/DEBIAN/postrm"
chmod 755 "$PKG/DEBIAN/postinst" "$PKG/DEBIAN/postrm"

# File name per decision 0047; the package's own (apt) name stays "magnup".
DEB="$OUT/magnup_client-${VERSION}-linux-${ARCH}.deb"
dpkg-deb --root-owner-group --build "$PKG" "$DEB" >/dev/null
rm -rf "$PKG"
"$ROOT/tools/sign-release.sh" "$DEB"
echo "==> Ready: $DEB"
echo "    To install:   sudo apt install $DEB"
echo "    To remove:    sudo apt remove magnup"
