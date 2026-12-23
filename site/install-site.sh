#!/bin/sh
# Installs or updates the magnup.com website on the official server.
#
#   ./install-site.sh                       # chat address chat.magnup.com
#   CHAT_DOMAIN=chat.example.com ./install-site.sh
#
# What it does:
#   - Installs Caddy: it serves the magnup.com website and passes the chat address on to
#     magnupd (Caddy gets the certificates).
#   - Switches magnupd to reverse proxy mode (127.0.0.1:8080).
#   - Puts the website files into /var/www/magnup.com.
#   - Serves the one-line installer at https://magnup.com/install.
# This package is only for the official server; people running their own server do not need it.
set -eu

CHAT_DOMAIN="${CHAT_DOMAIN:-chat.magnup.com}"
HERE="$(cd "$(dirname "$0")" && pwd)"
WWW=/var/www/magnup.com
CONF=/etc/magnupd/magnupd.toml

say() { printf '\033[1;38;2;255;100;61m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "run as root"
[ -x /usr/local/bin/magnupd ] || die "Install the server package first (magnupd is missing)"
[ -d "$HERE/www" ] || die "www folder not found"

say "Switching magnupd to reverse proxy mode ($CHAT_DOMAIN)"
if ! grep -q '^mode = "proxy"' "$CONF" 2>/dev/null; then
  cp "$CONF" "$CONF.bak-$(date +%Y%m%d%H%M%S)" 2>/dev/null || true
  cat > "$CONF" <<CONF
# Magnup server, behind a reverse proxy (Caddy). Server name, domain name, e-mail and
# registration rules are changed in the admin panel.
data_dir = "/var/lib/magnupd"
public_url = "https://$CHAT_DOMAIN"

[http]
listen = "127.0.0.1:8080"

[tls]
mode = "proxy"

[voice]
enabled = true
udp_port = 50000
CONF
  chown root:magnupd "$CONF"
  chmod 640 "$CONF"
fi
systemctl restart magnupd
sleep 2
systemctl is-active --quiet magnupd || { journalctl -u magnupd -n 20 --no-pager; die "magnupd did not start"; }

say "Caddy"
export DEBIAN_FRONTEND=noninteractive
command -v caddy >/dev/null 2>&1 || { apt-get update -qq; apt-get install -y -qq caddy >/dev/null; }

say "Website files"
install -d -m 755 "$WWW"
# 2.0 (decision 0048): addresses are English. The old Turkish ones are removed for good:
# /kur, /indir, /protokol, /oyun-api, /sifreleme, /botlar, /maskot.svg and the old picture
# names. Signed APKs that were put into /indir by hand move to /download when this package
# brings none.
if [ -d "$WWW/indir" ]; then
  install -d -m 755 "$WWW/download"
  if ! ls "$HERE/www/download/"*.apk >/dev/null 2>&1; then
    for f in "$WWW/indir/"*.apk; do [ -f "$f" ] && mv "$f" "$WWW/download/" && say "moved: $(basename "$f") → /download"; done
  fi
  rm -rf "$WWW/indir" && say "removed the old /indir"
fi
for old in kur protokol.html oyun-api.html sifreleme.html botlar.html maskot.svg \
           img/gunduz.jpg img/klasik.jpg img/kurulum.jpg img/oyunlar.jpg img/satranc.jpg img/sesli-detay.jpg \
           img/sohbet-detay.jpg img/sohbet.jpg img/tavla.jpg img/topluluk.jpg img/sesli.jpg img/panel-oyunlar.jpg; do
  [ -e "$WWW/$old" ] && rm -f "$WWW/$old" && say "removed old file: /$old"
done
# Old packages do not pile up in /download: a .deb or .apk that is not in this package is
# removed. APKs stay when this package brings none (Android was skipped this time).
if [ -d "$WWW/download" ]; then
  new_apk=0
  ls "$HERE/www/download/"*.apk >/dev/null 2>&1 && new_apk=1
  for f in "$WWW/download/"*.deb "$WWW/download/"*.apk "$WWW/download/"*.sig; do
    [ -f "$f" ] || continue
    n="$(basename "$f")"
    [ -f "$HERE/www/download/$n" ] && continue
    case "$n" in *.apk|*.apk.sig) [ "$new_apk" = 1 ] || continue ;; esac
    rm -f "$f" && say "removed old package: $n"
  done
fi
cp -a "$HERE/www/." "$WWW/"
# Download list: everything in www/download/ (signed APKs added later included), with
# size and SHA-256; the desktop app reads updates from here.
DL="$WWW/download"
VER="$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$DL/versions.json" 2>/dev/null | sed -n '1p')"
{
  printf '{"version": "%s", "chat": "%s", "notes": "https://magnup.com/changelog", "notes_en": "https://magnup.com/en/changelog", "files": [' "${VER:-}" "$CHAT_DOMAIN"
  sep=""
  for f in "$DL"/*; do
    n="$(basename "$f")"
    [ "$n" = "versions.json" ] && continue
    [ -f "$f" ] || continue
    printf '%s{"name": "%s", "size": %s, "sha256": "%s"}' "$sep" "$n" "$(stat -c %s "$f")" "$(sha256sum "$f" | cut -d' ' -f1)"
    sep=", "
  done
  printf ']}\n'
} > "$WWW/.versions.tmp" && mv "$WWW/.versions.tmp" "$DL/versions.json"
chmod -R a+rX "$WWW"
if [ -d "$HERE/app" ]; then
  say "Web client (app.magnup.com)"
  rm -rf /var/www/app.magnup.com.new && install -d -m 755 /var/www/app.magnup.com.new
  cp -a "$HERE/app/." /var/www/app.magnup.com.new/
  chmod -R a+rX /var/www/app.magnup.com.new
  rm -rf /var/www/app.magnup.com && mv /var/www/app.magnup.com.new /var/www/app.magnup.com
fi

# Gateway for phone notifications (decision 0040). You put the Firebase key in place:
#   /etc/magnup-push/firebase.json  (see docs/ANDROID.md). Without the key the service is
#   installed but not started. Optional, for Windows app notifications (decision 0058):
#   /etc/magnup-push/wns.json  (see docs/WINDOWS.md); without it WNS stays off.
if [ -x "$HERE/magnup-push" ]; then
  say "Notification gateway (push.magnup.com)"
  id magnup-push >/dev/null 2>&1 || useradd --system --no-create-home --shell /usr/sbin/nologin magnup-push
  install -m 755 "$HERE/magnup-push" /usr/local/bin/magnup-push.new
  mv -f /usr/local/bin/magnup-push.new /usr/local/bin/magnup-push
  install -d -o root -g magnup-push -m 750 /etc/magnup-push
  cat > /etc/systemd/system/magnup-push.service <<'UNIT'
[Unit]
Description=Magnup notification gateway (push.magnup.com)
After=network-online.target
Wants=network-online.target
ConditionPathExists=/etc/magnup-push/firebase.json

[Service]
User=magnup-push
ExecStart=/usr/local/bin/magnup-push --listen 127.0.0.1:8090 --key /etc/magnup-push/firebase.json --wns /etc/magnup-push/wns.json
Restart=on-failure
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
PrivateTmp=true

[Install]
WantedBy=multi-user.target
UNIT
  systemctl daemon-reload
  systemctl enable magnup-push >/dev/null 2>&1
  if [ -f /etc/magnup-push/wns.json ]; then
    chown root:magnup-push /etc/magnup-push/wns.json
    chmod 640 /etc/magnup-push/wns.json
  fi
  if [ -f /etc/magnup-push/firebase.json ]; then
    chown root:magnup-push /etc/magnup-push/firebase.json
    chmod 640 /etc/magnup-push/firebase.json
    systemctl restart magnup-push
    sleep 1
    systemctl is-active --quiet magnup-push || { journalctl -u magnup-push -n 20 --no-pager; die "magnup-push did not start"; }
  else
    echo "  No Firebase key: put /etc/magnup-push/firebase.json in place and run 'systemctl start magnup-push'."
  fi
fi

say "Caddy configuration"
# The new configuration is checked first; if it is invalid the old one keeps running.
install -m 644 "$HERE/Caddyfile" /etc/caddy/Caddyfile.new
LOG="$(mktemp)"
if ! CHAT_DOMAIN="$CHAT_DOMAIN" caddy validate --adapter caddyfile --config /etc/caddy/Caddyfile.new >"$LOG" 2>&1; then
  tail -n 15 "$LOG"
  rm -f /etc/caddy/Caddyfile.new "$LOG"
  die "The new Caddy configuration is invalid; the old one was left in place and the site keeps running"
fi
rm -f "$LOG"
mv -f /etc/caddy/Caddyfile.new /etc/caddy/Caddyfile
mkdir -p /etc/systemd/system/caddy.service.d
cat > /etc/systemd/system/caddy.service.d/magnup.conf <<UNIT
[Service]
Environment=CHAT_DOMAIN=$CHAT_DOMAIN
# Admin API socket (Caddyfile: admin unix//run/caddy/admin.sock): only the caddy user
# (and root) can reach it.
RuntimeDirectory=caddy
RuntimeDirectoryMode=0700
UNIT
systemctl daemon-reload
systemctl enable caddy >/dev/null 2>&1
systemctl restart caddy
sleep 3
systemctl is-active --quiet caddy || { journalctl -u caddy -n 30 --no-pager; die "Caddy did not start"; }

URL="$(runuser -u magnupd -- /usr/local/bin/magnupd --config "$CONF" setup-url 2>/dev/null || true)"
echo
printf '\033[1;38;2;255;100;61m%s\033[0m\n' "Website installed."
echo "  Website     : https://magnup.com  (the certificate can take a few seconds on first load)"
echo "  Chat        : https://$CHAT_DOMAIN"
case "$URL" in
  */setup#*|*/kurulum*) echo "  Setup       : $URL" ;;
  *) echo "  Admin       : $URL" ;;
esac
echo "  Logs        : journalctl -u caddy -f"
