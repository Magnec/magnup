#!/bin/sh
# Magnup server installer (decision 0035)
#
#   curl -fsSL https://magnup.com/install | sh
#
# No parameters. When it finishes it prints an address; open it in a browser to set the
# server name, domain name, admin account and e-mail there.
# Running it again is safe: it updates the program and leaves settings and data alone.
#
# Debian 12/13 and Ubuntu 22.04/24.04 (amd64).
set -eu

MAGNUP_URL="${MAGNUP_URL:-https://magnup.com}"
CONF=/etc/magnupd/magnupd.toml
DATA=/var/lib/magnupd
BIN=/usr/local/bin/magnupd

say()  { printf '\033[1;38;2;255;100;61m==>\033[0m %s\n' "$*"; }
die()  { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "run as root (sudo -i, then type the command again)"
command -v apt-get >/dev/null 2>&1 || die "This script is for Debian and Ubuntu"
case "$(uname -m)" in
  x86_64|amd64) ARCH=amd64 ;;
  *) die "Only amd64 (x86_64) is supported for now" ;;
esac

# When run from the package (install.sh inside the tar.gz), use the files next to it.
HERE=""
case "$0" in
  */*) HERE="$(cd "$(dirname "$0")" && pwd)" ;;
esac

say "Installing required packages"
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq ca-certificates curl ufw unattended-upgrades >/dev/null

say "User and folders"
id magnupd >/dev/null 2>&1 || useradd --system --home "$DATA" --shell /usr/sbin/nologin magnupd
install -d -o magnupd -g magnupd -m 750 "$DATA" "$DATA/helper"
install -d -o root -g magnupd -m 750 /etc/magnupd
install -d -o magnupd -g magnupd -m 700 /var/backups/magnupd
install -d -m 755 /usr/local/lib/magnupd

say "Program"
if [ -n "$HERE" ] && [ -x "$HERE/magnupd" ]; then
  install -m 755 "$HERE/magnupd" "$BIN.new"
else
  curl -fSL --progress-bar "$MAGNUP_URL/download/magnupd-linux-$ARCH" -o "$BIN.new" || die "Could not download the program ($MAGNUP_URL)"
  chmod 755 "$BIN.new"
fi
"$BIN.new" --version >/dev/null 2>&1 || die "The downloaded program did not run"

say "Web client"
WEB=/usr/share/magnupd/web
rm -rf "$WEB.new" && install -d "$WEB.new"
if [ -n "$HERE" ] && [ -d "$HERE/web" ]; then
  cp -r "$HERE/web/." "$WEB.new/"
elif curl -fsSL "$MAGNUP_URL/download/magnupd-web.tar.gz" | tar -xz -C "$WEB.new" --strip-components=1; then
  :
else
  echo "  (could not download the web client; the server works without it)"
fi
if [ -f "$WEB.new/index.html" ]; then rm -rf "$WEB" && mv "$WEB.new" "$WEB"; else rm -rf "$WEB.new"; fi
systemctl stop magnupd 2>/dev/null || true
mv -f "$BIN.new" "$BIN"
"$BIN" --version

if [ ! -f "$CONF" ]; then
  "$BIN" --config "$CONF" init >/dev/null
  chown root:magnupd "$CONF"
  chmod 640 "$CONF"
fi

say "Service"
cat > /etc/systemd/system/magnupd.service <<'EOF'
[Unit]
Description=Magnup server
Documentation=https://magnup.com
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=magnupd
Group=magnupd
ExecStart=/usr/local/bin/magnupd --config /etc/magnupd/magnupd.toml serve
# Exits when settings change (e.g. a new domain name); systemd restarts it.
Restart=always
RestartSec=2
Environment=RUST_LOG=info
AmbientCapabilities=CAP_NET_BIND_SERVICE
CapabilityBoundingSet=CAP_NET_BIND_SERVICE
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
PrivateTmp=true
PrivateDevices=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictSUIDSGID=true
LockPersonality=true
RestrictNamespaces=true
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
ReadWritePaths=/var/lib/magnupd
# Database, backups and keys must not be readable by other users.
UMask=0027
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
EOF

# The support centre's channels and the bridges to other networks (karar 0062,
# docs/OMNI-IC-PROTOKOL.md, docs/KOPRULER.md): magnup-omni, and magnup-wa-bridge for
# WhatsApp. Both features are off until the owner turns them on in magnupd.toml.
say "Support channels and bridges (off until you turn them on)"
fetch() { # name: from the package, else from the site; not essential
  if [ -n "$HERE" ] && [ -x "$HERE/$1" ]; then
    install -m 755 "$HERE/$1" "/usr/local/bin/$1.new"
  else
    curl -fsSL "$MAGNUP_URL/download/$1-linux-$ARCH" -o "/usr/local/bin/$1.new" && chmod 755 "/usr/local/bin/$1.new"
  fi && "/usr/local/bin/$1.new" --version >/dev/null 2>&1 && mv -f "/usr/local/bin/$1.new" "/usr/local/bin/$1" && return 0
  rm -f "/usr/local/bin/$1.new"
  echo "  (could not install $1; the server works without it)"
  return 1
}
systemctl stop magnup-omni 2>/dev/null || true
fetch magnup-wa-bridge || true
if fetch magnup-omni; then
  id magnup-omni >/dev/null 2>&1 || useradd --system --no-create-home --shell /usr/sbin/nologin magnup-omni
  install -d -o root -g magnup-omni -m 750 /etc/magnup-omni
  # The secret the two programs share: made once, written into both places. A [support]
  # section that is there already is left as it is.
  if [ ! -s /etc/magnup-omni/token ] && ! grep -q '^\[support\]' "$CONF"; then
    TOKEN="$(head -c 33 /dev/urandom | base64 | tr -d '\n')"
    ( umask 077; printf '%s\n' "$TOKEN" > /etc/magnup-omni/token )
    cat >> "$CONF" <<EOF

# Support centre for customers (docs/OMNICHANNEL.md): enabled = true turns it on.
[support]
enabled = false
omni_listen = "127.0.0.1:8092"
omni_token = "$TOKEN"

# People's accounts on other networks and channels linked with them (docs/KOPRULER.md).
# Any of: "telegram", "matrix", "slack", "discord", "whatsapp". Telegram also needs
# telegram_api_id and telegram_api_hash from https://my.telegram.org
[bridges]
networks = []
EOF
    TOKEN=""
  fi
  [ ! -e /etc/magnup-omni/token ] || { chown root:magnup-omni /etc/magnup-omni/token; chmod 640 /etc/magnup-omni/token; }
  cat > /etc/systemd/system/magnup-omni.service <<'EOF'
[Unit]
Description=Magnup support channels and bridges
Documentation=https://magnup.com
After=network-online.target magnupd.service
Wants=network-online.target
ConditionPathExists=/etc/magnup-omni/token

[Service]
Type=simple
User=magnup-omni
Group=magnup-omni
ExecStart=/usr/local/bin/magnup-omni --magnupd http://127.0.0.1:8092 --token-file /etc/magnup-omni/token --wa-helper /usr/local/bin/magnup-wa-bridge
# Keys of linked WhatsApp accounts (/var/lib/magnup-omni), for this service only.
StateDirectory=magnup-omni
StateDirectoryMode=0700
Restart=on-failure
RestartSec=5
Environment=RUST_LOG=info
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
PrivateTmp=true
PrivateDevices=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictSUIDSGID=true
LockPersonality=true
RestrictNamespaces=true
RestrictAddressFamilies=AF_INET AF_INET6
CapabilityBoundingSet=
UMask=0077

[Install]
WantedBy=multi-user.target
EOF
fi

cat > /etc/systemd/system/magnupd-backup.service <<'EOF'
[Unit]
Description=Magnup database backup

[Service]
Type=oneshot
User=magnupd
Group=magnupd
ExecStart=/bin/sh -c '/usr/local/bin/magnupd --config /etc/magnupd/magnupd.toml backup /var/backups/magnupd/magnupd-$(date +%%F).db && find /var/backups/magnupd -name "magnupd-*.db" -mtime +14 -delete'
EOF

cat > /etc/systemd/system/magnupd-backup.timer <<'EOF'
[Unit]
Description=Magnup database backup (nightly)

[Timer]
OnCalendar=*-*-* 04:17:00
RandomizedDelaySec=10min
Persistent=true

[Install]
WantedBy=timers.target
EOF

# Helper that installs Postfix as root when "Send with Postfix" is chosen in the admin panel.
# Status values it writes (read by magnupd, shown in the panel): installing, ready,
# error: postfix did not start, error: postfix could not be installed.
cat > /usr/local/lib/magnupd/helper.sh <<'EOF'
#!/bin/sh
# Runs as root; the folder belongs to magnupd. Nothing here follows a link that magnupd
# could have put in the folder: we work inside the real folder (cd -P + pwd -P check, so a
# swapped path no longer matters), read the request with O_NOFOLLOW|O_NONBLOCK, and write
# the status file with O_EXCL|O_NOFOLLOW after removing the old name (chown -h on the name).
set -u
D=/var/lib/magnupd/helper
cd -P "$D" 2>/dev/null || exit 0
[ "$(pwd -P)" = "$D" ] || { echo "helper: $D is not a plain folder" >&2; exit 1; }
[ "$(stat -c %U .)" = magnupd ] || { echo "helper: $D is not owned by magnupd" >&2; exit 1; }
REQ=postfix.request
[ -e "$REQ" ] || [ -L "$REQ" ] || exit 0
# A regular file owned by magnupd with one link (no symlink, no hard link to another file).
if [ -L "$REQ" ] || [ -z "$(find "$REQ" -maxdepth 0 -type f -user magnupd -links 1 2>/dev/null)" ]; then
  rm -f "$REQ"
  echo "helper: ignored a request that is not a plain file" >&2
  exit 1
fi
HOST="$(dd if="$REQ" iflag=nofollow,nonblock bs=253 count=1 status=none 2>/dev/null | tr -cd 'A-Za-z0-9.-' | sed 's/^[.-]*//')"
rm -f "$REQ"
[ -n "$HOST" ] || HOST=localhost
st() {
  rm -f postfix.status
  printf '%s\n' "$1" | dd of=postfix.status conv=excl oflag=nofollow status=none 2>/dev/null || return 0
  chown -h magnupd:magnupd postfix.status 2>/dev/null || true
}
st "installing"
export DEBIAN_FRONTEND=noninteractive
echo "postfix postfix/main_mailer_type select Internet Site" | debconf-set-selections
echo "postfix postfix/mailname string $HOST" | debconf-set-selections
if apt-get install -y -qq postfix >/dev/null 2>&1; then
  echo "$HOST" > /etc/mailname
  postconf -e "myhostname = $HOST" "inet_interfaces = loopback-only" "inet_protocols = ipv4" \
    "mydestination = localhost" "mynetworks = 127.0.0.0/8" "relayhost =" "smtp_tls_security_level = may"
  systemctl enable postfix >/dev/null 2>&1
  systemctl restart postfix && st "ready" || st "error: postfix did not start"
else
  st "error: postfix could not be installed"
fi
EOF
chmod 755 /usr/local/lib/magnupd/helper.sh

cat > /etc/systemd/system/magnupd-helper.path <<'EOF'
[Unit]
Description=Magnup helper requests

[Path]
PathExists=/var/lib/magnupd/helper/postfix.request

[Install]
WantedBy=multi-user.target
EOF

cat > /etc/systemd/system/magnupd-helper.service <<'EOF'
[Unit]
Description=Magnup helper (Postfix installation)

[Service]
Type=oneshot
ExecStart=/usr/local/lib/magnupd/helper.sh
EOF

systemctl daemon-reload
systemctl enable --now magnupd-helper.path >/dev/null 2>&1
systemctl enable --now magnupd-backup.timer >/dev/null 2>&1
systemctl enable magnupd >/dev/null 2>&1
systemctl restart magnupd
if [ -f /etc/systemd/system/magnup-omni.service ]; then
  systemctl enable magnup-omni >/dev/null 2>&1
  # Inactive until /etc/magnup-omni/token exists (docs/OMNI-IC-PROTOKOL.md).
  systemctl restart magnup-omni 2>/dev/null || true
fi

say "Firewall"
ufw allow OpenSSH >/dev/null
ufw allow 80/tcp >/dev/null
ufw allow 443/tcp >/dev/null
ufw allow 50000/udp >/dev/null
ufw allow 50000/tcp >/dev/null   # voice/video for networks where UDP is blocked (ICE-TCP)
ufw allow 3478/udp >/dev/null    # TURN
ufw allow 3478/tcp >/dev/null    # TURN (TCP)
ufw --force enable >/dev/null
dpkg-reconfigure -f noninteractive unattended-upgrades >/dev/null 2>&1 || true

sleep 3
if ! systemctl is-active --quiet magnupd; then
  journalctl -u magnupd -n 30 --no-pager
  die "magnupd did not start (see the log above)"
fi

URL="$(runuser -u magnupd -- "$BIN" --config "$CONF" setup-url 2>/dev/null || true)"
echo
printf '\033[1;38;2;255;100;61m%s\033[0m\n' "Magnup server is running."
echo
case "$URL" in
  */setup#*|*/kurulum*)
    echo "  Open this address in your browser to finish setup:"
    echo
    printf '    \033[1m%s\033[0m\n' "$URL"
    echo
    echo "  (The address works once. If you lose it: cat $DATA/setup-token)"
    ;;
  *)
    echo "  Admin panel: $URL"
    ;;
esac
echo
echo "  If your hosting provider's panel has its own firewall, open these there too:"
echo "  TCP 22, 80, 443 and UDP 50000"
echo
