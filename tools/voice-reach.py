#!/usr/bin/env python3
"""Checks from YOUR computer (not the server) whether a Magnup server's voice ports can be
reached from the internet. Calls connect and then stay silent when these are blocked, e.g.
by the hosting provider's firewall in its web panel (separate from the server's own ufw).

    python3 voice-reach.py chat.magnup.com

Only the Python standard library is used. Nothing is changed anywhere.
"""
import os
import socket
import struct
import sys
import time

HOST = sys.argv[1] if len(sys.argv) > 1 else "chat.magnup.com"
MAGIC = 0x2112A442
results = []


def line(ok, what, detail):
    mark = "OK  " if ok else ("??  " if ok is None else "FAIL")
    results.append(ok)
    print(f"  [{mark}] {what:<34} {detail}")


def tcp(port, what):
    t = time.time()
    try:
        with socket.create_connection((HOST, port), timeout=5):
            line(True, what, f"connected in {int((time.time() - t) * 1000)} ms")
    except OSError as e:
        line(False, what, f"no connection ({e.__class__.__name__}: {e})")


def stun(port, what):
    """A STUN Binding request; a Magnup TURN server answers it without a login."""
    tid = os.urandom(12)
    req = struct.pack("!HHI", 0x0001, 0, MAGIC) + tid
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.settimeout(2)
    try:
        for _ in range(3):
            s.sendto(req, (HOST, port))
            try:
                data, _ = s.recvfrom(2048)
            except socket.timeout:
                continue
            if data[8:20] == tid:
                mapped = mapped_address(data)
                line(True, what, f"answered; your public address as the server sees it: {mapped}")
                return
        line(False, what, "no answer (UDP blocked on the way, or the port is closed)")
    except OSError as e:
        line(False, what, f"error: {e}")
    finally:
        s.close()


def mapped_address(data):
    i = 20
    while i + 4 <= len(data):
        typ, ln = struct.unpack("!HH", data[i:i + 4])
        val = data[i + 4:i + 4 + ln]
        if typ == 0x0020 and ln >= 8 and val[1] == 1:  # XOR-MAPPED-ADDRESS, IPv4
            port = struct.unpack("!H", val[2:4])[0] ^ (MAGIC >> 16)
            ip = struct.unpack("!I", val[4:8])[0] ^ MAGIC
            return f"{socket.inet_ntoa(struct.pack('!I', ip))}:{port}"
        i += 4 + ln + ((4 - ln % 4) % 4)
    return "?"


print(f"Magnup voice reachability check for {HOST}")
try:
    addrs = sorted({a[4][0] for a in socket.getaddrinfo(HOST, None)})
    print(f"  DNS: {', '.join(addrs)}")
except OSError as e:
    print(f"  DNS lookup failed: {e}")
    sys.exit(1)
tcp(443, "HTTPS (TCP 443)")
tcp(50000, "voice/video over TCP (TCP 50000)")
tcp(3478, "TURN over TCP (TCP 3478)")
stun(3478, "TURN over UDP (UDP 3478)")
print("  [info] UDP 50000 (the main voice port) can't be probed without a call;")
print("         if UDP 3478 answers, UDP from your network reaches the server.")
print()
if all(r is not False for r in results):
    print("Result: every voice port is reachable from this network.")
else:
    print("Result: some voice ports are NOT reachable. Check the firewall in your hosting")
    print("provider's panel (e.g. Hetzner Cloud → Firewalls) as well as ufw on the server:")
    print("allow TCP 443, UDP+TCP 50000 and UDP+TCP 3478.")
