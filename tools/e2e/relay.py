#!/usr/bin/env python3
"""UDP relay that impairs a WebRTC participant's media path (no tc/netem needed).

The test client rewrites the SFU's candidate port to this relay's port, so every packet
between that browser and the SFU (STUN, DTLS, RTP, RTCP) passes through here. Each
direction ("up": browser → SFU, "down": SFU → browser) has its own impairment:

    loss      share of packets dropped at random (0.05 = 5 %)
    burst     mean length of a loss burst in packets (Gilbert model; 1 = independent)
    delay     fixed one-way delay, ms
    jitter    random extra delay, ms (uniform 0..jitter)
    reorder   allow packets to overtake each other (otherwise jitter keeps the order)
    rate      bandwidth cap, kbit/s (0 = none), with a 200 ms drop-tail queue
    blackout  drop everything for this many seconds, starting now (both directions)

Run as a subprocess; settings come as JSON lines on stdin:

    {"up": {"loss": 0.05}, "down": {"loss": 0.05, "jitter": 60}}
    {"blackout": 3}
    {"stats": true}        -> prints a JSON line with counters

    python3 relay.py LISTEN_PORT SFU_HOST SFU_PORT
"""
import asyncio
import json
import random
import sys
import time


class Dir:
    def __init__(self):
        self.loss = 0.0
        self.burst = 1.0
        self.delay = 0.0
        self.jitter = 0.0
        self.reorder = False
        self.rate = 0.0
        self.bad = False  # Gilbert state
        self.last_due = 0.0
        self.queue_free_at = 0.0
        self.sent = 0
        self.dropped = 0
        self.queued_drop = 0
        self.pts = {}  # RTP payload type -> [packets, bytes] (headers are in clear in SRTP)

    def set(self, d):
        for k in ("loss", "burst", "delay", "jitter", "rate"):
            if k in d:
                setattr(self, k, float(d[k]))
        if "reorder" in d:
            self.reorder = bool(d["reorder"])

    def lose(self):
        if self.loss <= 0:
            return False
        if self.burst <= 1:
            return random.random() < self.loss
        # Gilbert: p(good->bad) and p(bad->good) give the wanted mean loss and burst length.
        r = 1.0 / self.burst
        p = self.loss * r / max(1e-9, (1 - self.loss))
        if self.bad:
            if random.random() < r:
                self.bad = False
        else:
            if random.random() < p:
                self.bad = True
        return self.bad

    def note(self, data):
        if len(data) >= 12 and 128 <= data[0] <= 191 and not (192 <= data[1] <= 223):
            pt = data[1] & 0x7F
            c = self.pts.setdefault(pt, [0, 0])
            c[0] += 1
            c[1] += len(data)

    def due(self, now, size):
        """When the packet leaves, or None when it is dropped."""
        if self.lose():
            self.dropped += 1
            return None
        t = now
        if self.rate > 0:
            # Serialisation through a link of `rate` kbit/s with a 200 ms queue.
            start = max(now, self.queue_free_at)
            if start - now > 0.2:
                self.queued_drop += 1
                return None
            self.queue_free_at = start + size * 8 / (self.rate * 1000)
            t = self.queue_free_at
        t += self.delay / 1000 + random.uniform(0, self.jitter) / 1000
        if not self.reorder:
            t = max(t, self.last_due)
            self.last_due = t
        self.sent += 1
        return t


class Relay:
    def __init__(self, loop, listen_port, sfu):
        self.loop = loop
        self.sfu = sfu
        self.up = Dir()
        self.down = Dir()
        self.blackout_until = 0.0
        self.front = None
        self.backs = {}  # browser addr -> transport to SFU
        self.listen_port = listen_port

    async def start(self):
        relay = self

        class Front(asyncio.DatagramProtocol):
            def connection_made(self, tr):
                relay.front = tr

            def datagram_received(self, data, addr):
                relay.from_browser(data, addr)

        await self.loop.create_datagram_endpoint(Front, local_addr=("127.0.0.1", self.listen_port))

    def from_browser(self, data, addr):
        back = self.backs.get(addr)
        if back is None:
            relay = self

            class Back(asyncio.DatagramProtocol):
                def datagram_received(self, d, a):
                    relay.from_sfu(d, addr)

            self.backs[addr] = "pending"
            fut = self.loop.create_datagram_endpoint(Back, local_addr=("127.0.0.1", 0), remote_addr=self.sfu)

            def done(f):
                tr, _ = f.result()
                self.backs[addr] = tr
                tr.sendto(data)

            asyncio.ensure_future(fut).add_done_callback(done)
            return
        if back == "pending":
            return
        self.send(self.up, lambda: back.sendto(data), len(data), data)

    def from_sfu(self, data, addr):
        self.send(self.down, lambda: self.front.sendto(data, addr), len(data), data)

    def send(self, d, fn, size, data=b""):
        d.note(data)
        now = time.monotonic()
        if now < self.blackout_until:
            d.dropped += 1
            return
        t = d.due(now, size)
        if t is None:
            return
        wait = t - now
        if wait <= 0.0005:
            fn()
        else:
            self.loop.call_later(wait, fn)

    def control(self, msg):
        if "up" in msg:
            self.up.set(msg["up"])
        if "down" in msg:
            self.down.set(msg["down"])
        if "both" in msg:
            self.up.set(msg["both"])
            self.down.set(msg["both"])
        if "blackout" in msg:
            self.blackout_until = time.monotonic() + float(msg["blackout"])
        if msg.get("reset"):
            for d in (self.up, self.down):
                d.pts = {}
        if msg.get("stats"):
            out = {
                k: {"sent": v.sent, "dropped": v.dropped, "queue_dropped": v.queued_drop, "pts": {p: [c[0], round(c[1] / c[0])] for p, c in v.pts.items()}}
                for k, v in (("up", self.up), ("down", self.down))
            }
            print(json.dumps(out), flush=True)


async def main():
    port, host, sfu_port = int(sys.argv[1]), sys.argv[2], int(sys.argv[3])
    loop = asyncio.get_running_loop()
    r = Relay(loop, port, (host, sfu_port))
    await r.start()
    print("ready", flush=True)
    reader = asyncio.StreamReader()
    await loop.connect_read_pipe(lambda: asyncio.StreamReaderProtocol(reader), sys.stdin)
    while True:
        line = await reader.readline()
        if not line:
            break
        try:
            r.control(json.loads(line))
        except Exception as e:  # noqa: BLE001
            print(json.dumps({"error": str(e)}), flush=True)


if __name__ == "__main__":
    asyncio.run(main())
