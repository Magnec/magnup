#!/bin/sh
# Run ON THE SERVER as root: shows what a Magnup server announces for voice and video and
# whether it listens and lets the packets in. Changes nothing.
#
#   sh voice-check.sh
#
# Pair it with tools/voice-reach.py run from your own computer: a port can be open here
# and still be blocked by the hosting provider's firewall in its web panel.
set -u
CFG=/etc/magnupd/magnupd.toml
echo "== magnupd"
magnupd --version 2>/dev/null || echo "magnupd not found"
systemctl is-active magnupd 2>/dev/null | sed 's/^/service: /'

echo
echo "== voice settings ($CFG)"
if [ -f "$CFG" ]; then
  awk '/^\[/{s=$0} s=="[voice]" || /^public_url|^\[tls\]|^mode/' "$CFG" | grep -v '^#' | sed 's/^/  /'
else
  echo "  $CFG missing"
fi

echo
echo "== addresses"
echo "  this server's outgoing address: $(ip -4 route get 8.8.8.8 2>/dev/null | awk '{for(i=1;i<=NF;i++) if($i=="src") print $(i+1)}')"
PUB=$(curl -4 -s --max-time 5 https://api.ipify.org 2>/dev/null || true)
echo "  public IPv4 seen from the internet: ${PUB:-unknown}"
HOST=$(sed -n 's/^public_url *= *"https\?:\/\/\([^/:"]*\).*/\1/p' "$CFG" 2>/dev/null | head -1)
if [ -n "$HOST" ]; then
  echo "  DNS of $HOST: $(getent ahostsv4 "$HOST" | awk '{print $1}' | sort -u | tr '\n' ' ')"
fi
echo "  (the announced address must be the public IPv4; set [voice] public_ip if it is not)"

echo
echo "== listening sockets"
ss -lunp 2>/dev/null | grep -E ':(50000|3478)\b' | sed 's/^/  udp /' || true
ss -ltnp 2>/dev/null | grep -E ':(50000|3478|443)\b' | sed 's/^/  tcp /' || true

echo
echo "== server firewall (ufw)"
if command -v ufw >/dev/null 2>&1; then
  ufw status | grep -E 'Status|50000|3478|443' | sed 's/^/  /'
else
  echo "  ufw not installed"
fi
if command -v nft >/dev/null 2>&1; then
  n=$(nft list ruleset 2>/dev/null | grep -cE 'dport (50000|3478)')
  echo "  nftables rules mentioning 50000/3478: $n"
fi

echo
echo "== voice lines in the last 2 hours of the log"
journalctl -u magnupd --since "2 hours ago" --no-pager 2>/dev/null \
  | grep -iE 'ses|voice|ice|dtls|turn|medya|media' | tail -n 25 | sed 's/^/  /'

echo
echo "Next: on your own computer run  python3 voice-reach.py ${HOST:-chat.magnup.com}"
echo "and check the hosting panel's firewall (Hetzner Cloud -> Firewalls) for UDP+TCP 50000 and 3478."
