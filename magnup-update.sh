#!/usr/bin/env bash
# Runs a whole Magnup update in one go. Run it on YOUR OWN computer (Ubuntu):
#
#   ./magnup-update.sh                   # packages in this folder or in your Downloads folder
#   ./magnup-update.sh --dry-run         # shows what it would do without doing anything
#
# What it does, in order:
#   1. Desktop app:   magnup_client-VERSION-linux-amd64.deb  → sudo apt install
#   2. Android:       magnup_client-VERSION-android.tar.gz → sign.sh (with your key)
#   3. Site package:  magnup_site-VERSION.tar.gz + the signed APKs
#   4. Server:        database backup, install magnup_server-VERSION-linux-amd64.tar.gz,
#                     install the website, delete the temporary files on the server
#   (Names from 1.5 and earlier are recognised too: magnupd-…, magnup-site-…, magnup-android-…, magnup_…_amd64.deb)
#   5. Check:         does https://CHAT_ADDRESS/api/info report the new version
#   6. Cleanup:       temporary folders and the downloaded packages are deleted; the signed AAB
#                     and APKs stay in ~/Magnup-releases/VERSION/ (for Google Play)
#
# Options:
#   --server root@1.2.3.4   server address (asked the first time and saved to ~/.magnup/update.conf)
#   --port 22               SSH port
#   --skip-deb              do not install the desktop app
#   --skip-android          do not sign Android (the old APKs in the site package stay on the server)
#   --skip-site             do not install the site package
#   --keep                  do not delete the downloaded packages
#   --yes                   do not ask "Continue?"
#   --dry-run               only show what would be done
#   (The Turkish option names of earlier versions still work for now: --sunucu, --deb-atla,
#   --android-atla, --site-atla, --silme, --evet, --deneme.)
#
# Release signature (docs/SURUM-IMZA.md): if the public key is in MAGNUP_RELEASE_PUBKEY or in
# ~/.magnup/release.pub (base64; the older name ~/.magnup/imza.pub works too), the PACKAGE.sig
# next to each package is checked and unsigned packages are not installed. If MAGNUP_SIGN_KEY
# (path of the secret key) is given, the download files in the site package (signed APKs
# added later included) are signed before they go to the server.
#
# Passwords (SSH, sudo, Android key) are typed on the keyboard only when asked; they are
# never written anywhere. The SSH connection is opened once, the password is asked once.
set -euo pipefail

CONF="$HOME/.magnup/update.conf"
OLD_CONF="$HOME/.magnup/guncelle.conf"   # name used before 4.2
ARCHIVE="$HOME/Magnup-releases"
# Before 4.2 the signed files went to ~/Magnup-yayin: keep one place for all releases.
[[ ! -d "$ARCHIVE" && -d "$HOME/Magnup-yayin" ]] && ARCHIVE="$HOME/Magnup-yayin"
SERVER="" PORT="" DEB=1 ANDROID=1 SITE=1 DELETE=1 YES=0 DRY_RUN=0

if [[ -t 1 ]]; then B=$'\e[1m'; G=$'\e[32m'; Y=$'\e[33m'; R=$'\e[31m'; N=$'\e[0m'; else B="" G="" Y="" R="" N=""; fi
step() { echo; echo "${B}==> $*${N}"; }
info() { echo "    $*"; }
warn() { echo "${Y}    ! $*${N}"; }
die() { echo "${R}ERROR: $*${N}" >&2; exit 1; }
run() { if (( DRY_RUN )); then echo "    [dry run] $*"; else "$@"; fi; }
deprecated() { warn "option $1 is deprecated, use $2"; }

while (( $# )); do
  case "$1" in
    --server) SERVER="$2"; shift ;;
    --port) PORT="$2"; shift ;;
    --skip-deb) DEB=0 ;;
    --skip-android) ANDROID=0 ;;
    --skip-site) SITE=0 ;;
    --keep) DELETE=0 ;;
    --yes) YES=1 ;;
    --dry-run) DRY_RUN=1 ;;
    # Option names before 4.2 (Turkish); accepted for one more release.
    --sunucu) deprecated "$1" --server; SERVER="$2"; shift ;;
    --deb-atla) deprecated "$1" --skip-deb; DEB=0 ;;
    --android-atla) deprecated "$1" --skip-android; ANDROID=0 ;;
    --site-atla) deprecated "$1" --skip-site; SITE=0 ;;
    --silme) deprecated "$1" --keep; DELETE=0 ;;
    --evet) deprecated "$1" --yes; YES=1 ;;
    --deneme) deprecated "$1" --dry-run; DRY_RUN=1 ;;
    -h|--help) sed -n '2,37p' "$0"; exit 0 ;;
    *) die "unknown option: $1 (help: --help)" ;;
  esac
  shift
done

# ---------------------------------------------------------------- settings
mkdir -p "$(dirname "$CONF")"
SAVED_SERVER="" SAVED_PORT="" KAYITLI_SUNUCU="" KAYITLI_PORT=""
if [[ -f "$CONF" ]]; then
  # shellcheck disable=SC1090
  source "$CONF"
elif [[ -f "$OLD_CONF" ]]; then
  # shellcheck disable=SC1090
  source "$OLD_CONF"
  SAVED_SERVER="$KAYITLI_SUNUCU" SAVED_PORT="$KAYITLI_PORT"
fi
SERVER="${SERVER:-${SAVED_SERVER:-}}"
PORT="${PORT:-${SAVED_PORT:-22}}"
if [[ -z "$SERVER" ]]; then
  read -r -p "Server address (e.g. root@203.0.113.10): " SERVER
  [[ -n "$SERVER" ]] || die "a server address is required"
fi
[[ "$SERVER" == *@* ]] || SERVER="root@$SERVER"
printf 'SAVED_SERVER=%q\nSAVED_PORT=%q\n' "$SERVER" "$PORT" > "$CONF"

# ---------------------------------------------------------------- find the packages
# The Downloads folder has a localized name (e.g. ~/İndirilenler on a Turkish desktop):
# ask xdg-user-dir, then try the usual names.
DOWNLOADS="$(xdg-user-dir DOWNLOAD 2>/dev/null || true)"
[[ "$DOWNLOADS" == "$HOME" || "$DOWNLOADS" == "$HOME/" ]] && DOWNLOADS=""   # xdg-user-dir prints $HOME when unset
SEARCH=("$PWD" "$(dirname "$(readlink -f "$0")")" ${DOWNLOADS:+"$DOWNLOADS"} "$HOME/Downloads" "$HOME/İndirilenler" "$HOME/Indirilenler")
find_newest() { # newest file matching any of the given patterns
  local pattern f d newest=""
  for pattern in "$@"; do
    for d in "${SEARCH[@]}"; do
      [[ -d "$d" ]] || continue
      for f in "$d"/$pattern; do
        [[ -f "$f" ]] || continue
        if [[ -z "$newest" || "$f" -nt "$newest" ]]; then newest="$f"; fi
      done
    done
  done
  echo "$newest"
}
# New names (1.6, decision 0047) and the old ones.
SERVER_PKG="$(find_newest 'magnup_server-*-linux-amd64.tar.gz' 'magnupd-*-linux-amd64.tar.gz')"
SITE_PKG="$(find_newest 'magnup_site-*.tar.gz' 'magnup-site-*.tar.gz')"
ANDROID_PKG="$(find_newest 'magnup_client-*-android.tar.gz' 'magnup-android-*.tar.gz')"
DEB_PKG="$(find_newest 'magnup_client-*-linux-amd64.deb' 'magnup_*_amd64.deb')"
[[ -n "$SERVER_PKG" ]] || die "magnup_server-VERSION-linux-amd64.tar.gz not found (it must be in this folder or in your Downloads folder)"
VERSION="$(basename "$SERVER_PKG" | sed -E 's/^(magnup_server|magnupd)-(.*)-linux-amd64\.tar\.gz$/\2/')"
# Name of the top folder inside an archive. (The whole list is read: "| head -1" would kill
# tar with SIGPIPE and, because of pipefail, the script would stop silently.)
top_folder() { tar -tzf "$1" | sed -n '1s#/.*##p'; }
# The version in a package's name; the other packages must have exactly the server
# package's version (4.0 does not match 4.0.1).
pkg_version() {
  basename "$1" | sed -E 's/^(magnup_site|magnup-site)-(.*)\.tar\.gz$/\2/; s/^magnup_client-(.*)-android\.tar\.gz$/\1/; s/^magnup-android-(.*)\.tar\.gz$/\1/; s/^magnup_client-(.*)-linux-amd64\.deb$/\1/; s/^magnup_(.*)_amd64\.deb$/\1/'
}
version_matches() { [[ -z "$1" || "$(pkg_version "$1")" == "$VERSION" ]]; }
# Public key of the release signature (raw 32-byte Ed25519, base64): from the environment or
# ~/.magnup/release.pub (older name: ~/.magnup/imza.pub).
SIGN_PUB="${MAGNUP_RELEASE_PUBKEY:-}"
PUB_FILE=""
for f in "$HOME/.magnup/release.pub" "$HOME/.magnup/imza.pub"; do
  if [[ -f "$f" ]]; then PUB_FILE="$f"; break; fi
done
[[ -z "$SIGN_PUB" && -n "$PUB_FILE" ]] && SIGN_PUB="$(tr -d ' \n\r' < "$PUB_FILE")"
SIGN_PEM=""
sign_pem() { # turns the public key into a PEM that openssl reads (once)
  [[ -n "$SIGN_PEM" ]] && return 0
  command -v openssl >/dev/null || die "openssl is needed to check signatures (sudo apt install openssl)"
  SIGN_PEM="$(mktemp)"
  # SubjectPublicKeyInfo for Ed25519 = fixed 12-byte prefix + the raw 32-byte key.
  { printf '\x30\x2a\x30\x05\x06\x03\x2b\x65\x70\x03\x21\x00'; base64 -d <<<"$SIGN_PUB"; } \
    | openssl pkey -pubin -inform DER -out "$SIGN_PEM" 2>/dev/null || die "invalid release signing key: $SIGN_PUB"
}
# Writes FILE.sig with MAGNUP_SIGN_KEY (the secret key).
sign_file() {
  local f="$1"
  command -v openssl >/dev/null || die "openssl is needed to sign (sudo apt install openssl)"
  [[ -r "$MAGNUP_SIGN_KEY" && -z "$(find "$MAGNUP_SIGN_KEY" -maxdepth 0 -perm /077)" ]] \
    || die "MAGNUP_SIGN_KEY cannot be read or is readable by others (chmod 600)"
  openssl pkeyutl -sign -rawin -inkey "$MAGNUP_SIGN_KEY" -in "$f" -out "$f.sig" || die "could not sign $(basename "$f")"
}
# If PACKAGE.sha256 is next to the package (package-*.sh write it) the content must match it;
# otherwise a warning is shown. An unsigned package is signed here if MAGNUP_SIGN_KEY is given
# (when the build was done elsewhere). If PACKAGE.sig exists the signature is checked with the
# public key; when the key is known a signature is required.
verify() {
  [[ -n "$1" ]] || return 0
  if [[ -f "$1.sha256" ]]; then
    ( cd "$(dirname "$1")" && sha256sum -c --status "$(basename "$1").sha256" ) || die "$(basename "$1") is damaged or was changed (.sha256 does not match)"
  else
    warn "$(basename "$1"): no .sha256 next to it, integrity not checked"
  fi
  if [[ ! -f "$1.sig" && -n "${MAGNUP_SIGN_KEY:-}" ]]; then
    sign_file "$1"
    info "$(basename "$1"): signed (MAGNUP_SIGN_KEY)"
  fi
  if [[ -f "$1.sig" && -n "$SIGN_PUB" ]]; then
    sign_pem
    openssl pkeyutl -verify -rawin -pubin -inkey "$SIGN_PEM" -in "$1" -sigfile "$1.sig" >/dev/null 2>&1 \
      || die "$(basename "$1"): release signature does not match (changed, or signed with another key)"
    info "$(basename "$1"): signature OK"
  elif [[ -f "$1.sig" ]]; then
    warn "$(basename "$1"): has a signature but the public key is unknown (~/.magnup/release.pub), not checked"
  elif [[ -n "$SIGN_PUB" ]]; then
    die "$(basename "$1"): no .sig next to it; unsigned packages are not installed (docs/SURUM-IMZA.md)"
  fi
}
(( SITE )) && [[ -z "$SITE_PKG" ]] && { warn "no site package, skipping"; SITE=0; }
(( SITE )) && ! version_matches "$SITE_PKG" && die "the site package ($(basename "$SITE_PKG")) is not the same version as the server ($VERSION)"
(( ANDROID )) && [[ -z "$ANDROID_PKG" ]] && { warn "no Android package, skipping"; ANDROID=0; }
(( ANDROID )) && ! version_matches "$ANDROID_PKG" && die "the Android package ($(basename "$ANDROID_PKG")) is not the same version as the server ($VERSION)"
(( DEB )) && [[ -z "$DEB_PKG" ]] && { warn "no .deb, skipping the desktop app"; DEB=0; }
if (( DEB )); then
  INSTALLED="$(dpkg-query -W -f='${Version}' magnup 2>/dev/null || true)"
  if [[ "$INSTALLED" == "$VERSION" ]]; then info "Desktop app is already $VERSION"; DEB=0; fi
fi
(( ANDROID && ! SITE )) && warn "the site package will not be installed: the signed APKs only go to $ARCHIVE/$VERSION"

verify "$SERVER_PKG"
(( SITE )) && verify "$SITE_PKG"
(( ANDROID )) && verify "$ANDROID_PKG"
(( DEB )) && verify "$DEB_PKG"

# ---------------------------------------------------------------- tools
for t in ssh scp tar curl; do command -v "$t" >/dev/null || die "'$t' missing (sudo apt install openssh-client curl)"; done
if (( ANDROID )); then
  for t in java keytool jarsigner zip; do
    command -v "$t" >/dev/null || die "'$t' missing. Install: sudo apt install openjdk-17-jdk-headless zip"
  done
fi

# ---------------------------------------------------------------- summary
echo
echo "${B}Magnup $VERSION update${N}"
info "Server:      $SERVER (port $PORT)"
info "Server pkg:  $SERVER_PKG"
(( SITE )) && info "Site pkg:    $SITE_PKG"
(( ANDROID )) && info "Android pkg: $ANDROID_PKG (will be signed)"
(( DEB )) && info "Desktop:     $DEB_PKG${INSTALLED:+ (installed: $INSTALLED)}"
(( DELETE )) && info "Afterwards:  downloaded packages are deleted, signed files stay in $ARCHIVE/$VERSION/"
(( DRY_RUN )) && warn "dry run: nothing will change"
if (( ! YES && ! DRY_RUN )); then
  read -r -p "Continue? [Y/n] " c
  [[ -z "$c" || "$c" =~ ^[YyEe] ]] || { echo "Cancelled."; exit 0; }
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/magnup-update.XXXXXX")"
SSH_SOCKET="$WORK/ssh.sock"
cleanup() {
  ssh -o ControlPath="$SSH_SOCKET" -O exit "$SERVER" >/dev/null 2>&1 || true
  rm -rf "$WORK"
  if [[ -n "$SIGN_PEM" ]]; then rm -f "$SIGN_PEM"; fi
}
trap cleanup EXIT

# ---------------------------------------------------------------- 1. desktop
if (( DEB )); then
  step "1/6 Desktop app ($VERSION)"
  run sudo apt-get install -y "$(readlink -f "$DEB_PKG")"
else
  step "1/6 Desktop app: skipped"
fi

# ---------------------------------------------------------------- 2. android
SIGNED=""
if (( ANDROID )); then
  step "2/6 Signing the Android packages"
  run tar -xzf "$ANDROID_PKG" -C "$WORK"
  AD="$WORK/$(top_folder "$ANDROID_PKG")"
  # Packages before 4.2 hold imzala.sh, which writes to imzali/.
  SIGN_SCRIPT=sign.sh SIGNED_DIR=signed
  if [[ ! -f "$AD/sign.sh" && -f "$AD/imzala.sh" ]]; then SIGN_SCRIPT=imzala.sh SIGNED_DIR=imzali; fi
  if (( DRY_RUN )); then
    echo "    [dry run] $AD/$SIGN_SCRIPT"
  else
    (cd "$AD" && "./$SIGN_SCRIPT")
    SIGNED="$AD/$SIGNED_DIR"
    ls "$SIGNED"/*.apk >/dev/null 2>&1 || die "no signed APK was produced"
    mkdir -p "$ARCHIVE/$VERSION"
    cp "$SIGNED"/* "$ARCHIVE/$VERSION/"
    info "Signed files: $ARCHIVE/$VERSION/ (you can upload the AAB to Google Play Console)"
  fi
else
  step "2/6 Android: skipped"
fi

# ---------------------------------------------------------------- 3. site
CHAT=""
if (( SITE )); then
  step "3/6 Preparing the site package"
  run tar -xzf "$SITE_PKG" -C "$WORK"
  SITE_FOLDER="$(top_folder "$SITE_PKG")"
  SD="$WORK/$SITE_FOLDER"
  if (( ! DRY_RUN )); then
    [[ -d "$SD/www/download" ]] || die "the site package does not look as expected ($SD/www/download is missing)"
    if [[ -n "$SIGNED" ]]; then
      for abi in arm64 armv7; do
        for f in "$SIGNED"/*"$VERSION"*-"$abi".apk; do
          if [[ -f "$f" ]]; then cp "$f" "$SD/www/download/"; info "added: $(basename "$f")"; fi
        done
      done
    fi
    if [[ -n "${MAGNUP_SIGN_KEY:-}" ]]; then
      info "signing the download files (MAGNUP_SIGN_KEY)"
      for f in "$SD/www/download/"*; do
        case "$f" in *.sig|*/versions.json) continue ;; esac
        [[ -f "$f" ]] && sign_file "$f"
      done
    elif [[ -n "$SIGN_PUB" ]] && ! ls "$SD/www/download/"*.deb.sig >/dev/null 2>&1; then
      warn "the .deb in the site package is unsigned: desktop apps will not install this version by themselves"
    fi
    CHAT="$(sed -n 's/.*"chat": *"\([^"]*\)".*/\1/p' "$SD/www/download/versions.json" 2>/dev/null | sed -n '1p')"
    tar -C "$WORK" -czf "$WORK/site.tar.gz" "$SITE_FOLDER"
  fi
else
  step "3/6 Site: skipped"
fi

# ---------------------------------------------------------------- 4. server
step "4/6 Uploading to the server and installing ($SERVER)"
SSH=(ssh -p "$PORT" -o ControlMaster=auto -o ControlPath="$SSH_SOCKET" -o ControlPersist=10m)
SCP=(scp -P "$PORT" -o ControlMaster=auto -o ControlPath="$SSH_SOCKET" -o ControlPersist=10m)
REMOTE="/root/magnup-update-$VERSION"
run "${SSH[@]}" "$SERVER" "mkdir -p '$REMOTE'"
run "${SCP[@]}" "$SERVER_PKG" "$SERVER:$REMOTE/server.tar.gz"
if (( SITE && ! DRY_RUN )); then "${SCP[@]}" "$WORK/site.tar.gz" "$SERVER:$REMOTE/site.tar.gz"; fi
if (( SITE && DRY_RUN )); then echo "    [dry run] scp site.tar.gz → $SERVER:$REMOTE/"; fi

# The part that runs on the server. It stops if a step fails; the folder on the server stays
# for inspection.
REMOTE_SCRIPT=$(cat <<'REMOTE_END'
set -euo pipefail
REMOTE="$1"; VERSION="$2"; SITE="$3"
say() { echo "    [server] $*"; }
[ "$(id -u)" = 0 ] || { echo "Connect to the server as root (e.g. root@IP)"; exit 1; }
cd "$REMOTE"
# Whatever goes wrong, say where, and do not leave the server stopped.
trap 'echo "    [server] ERROR in line $LINENO: $BASH_COMMAND"' ERR
trap 'C=$?; if [ "$C" != 0 ] && ! systemctl is-active --quiet magnupd; then say "starting magnupd again"; systemctl start magnupd || true; fi' EXIT
DB=/var/lib/magnupd/magnupd.db
if [ -f "$DB" ]; then
  mkdir -p /var/backups/magnupd
  BACKUP="/var/backups/magnupd/before-$VERSION-$(date +%Y%m%d-%H%M%S).db"
  say "database backup: $BACKUP"
  systemctl stop magnupd
  cp -a "$DB" "$BACKUP"
  # This one and the 4 newest before it stay (oncesi-*.db: the name before 4.2; none may be
  # left, which is no error).
  find /var/backups/magnupd -maxdepth 1 -type f \( -name 'before-*.db' -o -name 'oncesi-*.db' \) ! -path "$BACKUP" -printf '%T@ %p\n' \
    | sort -rn | tail -n +5 | cut -d' ' -f2- | xargs -r -d '\n' rm -f
fi
say "installing the server"
tar -xzf server.tar.gz
SERVER_FOLDER="$(tar -tzf server.tar.gz | sed -n '1s#/.*##p')"
( cd "$SERVER_FOLDER" && ./install.sh )
# The official server also publishes the server discovery directory (decision 0048): added once.
TOML=/etc/magnupd/magnupd.toml
if [ -f "$TOML" ] && grep -q 'chat\.magnup\.com' "$TOML" && ! grep -q '^\[directory\]' "$TOML"; then
  printf '\n# Server discovery directory (decision 0048)\n[directory]\nenabled = true\n' >> "$TOML"
  say "server discovery directory turned on ($TOML)"
  systemctl restart magnupd
fi
systemctl is-active --quiet magnupd || systemctl start magnupd
sleep 2
systemctl is-active --quiet magnupd || { journalctl -u magnupd -n 30 --no-pager; echo "magnupd is not running; backup: ${BACKUP:-none}"; exit 1; }
say "magnupd is running: $(magnupd --version 2>/dev/null || true)"
if [ "$SITE" = 1 ]; then
  say "installing the website"
  tar -xzf site.tar.gz
  SITE_FOLDER="$(tar -tzf site.tar.gz | sed -n '1s#/.*##p')"
  # Site packages before 4.2 hold kur-site.sh.
  if [ -f "$SITE_FOLDER/install-site.sh" ]; then
    ( cd "$SITE_FOLDER" && ./install-site.sh )
  else
    ( cd "$SITE_FOLDER" && ./kur-site.sh )
  fi
fi
cd /root && rm -rf "$REMOTE"
say "temporary files deleted"
REMOTE_END
)
if (( DRY_RUN )); then
  echo "    [dry run] on the server: backup → install.sh → install-site.sh → $REMOTE deleted"
else
  printf '%s\n' "$REMOTE_SCRIPT" > "$WORK/remote-install.sh"
  "${SCP[@]}" "$WORK/remote-install.sh" "$SERVER:$REMOTE/remote-install.sh"
  # -t: so you can answer if the scripts on the server ask something.
  "${SSH[@]}" -t "$SERVER" "bash '$REMOTE/remote-install.sh' '$REMOTE' '$VERSION' '$SITE'" \
    || die "the installation on the server stopped halfway. The files are on the server in $REMOTE; the database backup is under /var/backups/magnupd/."
fi

# ---------------------------------------------------------------- 5. check
step "5/6 Check"
if (( DRY_RUN )); then
  echo "    [dry run] curl https://CHAT/api/info"
elif [[ -n "$CHAT" ]]; then
  INFO=""
  for _ in 1 2 3 4 5; do
    INFO="$(curl -fsS --max-time 10 "https://$CHAT/api/info" 2>/dev/null || true)"
    [[ -n "$INFO" ]] && break
    sleep 3
  done
  if [[ "$INFO" == *"\"$VERSION\""* ]]; then
    echo "${G}    https://$CHAT answers, version $VERSION ✓${N}"
  elif [[ -n "$INFO" ]]; then
    warn "https://$CHAT answers but version $VERSION is not shown: $INFO"
  else
    warn "https://$CHAT/api/info did not answer; check on the server with 'journalctl -u magnupd -n 50'"
  fi
  for sub in app push; do
    host="$sub.${CHAT#*.}"
    if curl -fsS --max-time 10 -o /dev/null "https://$host/" 2>/dev/null; then
      info "https://$host ✓"
    elif [[ "$sub" == push ]]; then
      info "https://$host is not working yet: normal until the Firebase key (/etc/magnup-push/firebase.json) is in place"
    else
      warn "https://$host did not answer (check the DNS record)"
    fi
  done
else
  info "chat address unknown (site skipped); the server side was verified above"
fi

# ---------------------------------------------------------------- 6. cleanup
step "6/6 Cleanup"
if (( DELETE )); then
  for f in "$SERVER_PKG" "$SITE_PKG" "$ANDROID_PKG" "$DEB_PKG"; do
    [[ -n "$f" && -f "$f" ]] || continue
    case "$f" in
      "$SITE_PKG") (( SITE )) || continue ;;
      "$ANDROID_PKG") (( ANDROID )) || continue ;;
    esac
    run rm -f "$f"
    info "deleted: $(basename "$f")"
  done
else
  info "downloaded packages left in place (--keep)"
fi
echo
echo "${G}${B}Magnup $VERSION installed.${N}"
(( ANDROID && ! DRY_RUN )) && echo "    For Google Play: $ARCHIVE/$VERSION/magnup_client-$VERSION-android.aab"
echo "    Reload any open Magnup browser tabs once."
