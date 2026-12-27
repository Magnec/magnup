#!/usr/bin/env python3
"""End-to-end media tests: real Chrome (libwebrtc) through a local magnupd SFU.

    python3 tools/e2e/run.py                     # every scenario
    python3 tools/e2e/run.py call_voice loss5    # some
    python3 tools/e2e/run.py --list

See tools/e2e/README.md (Turkish) for what each scenario does and the pass criteria.
"""
import argparse
import json
import os
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent


def free_port(kind=socket.SOCK_STREAM):
    s = socket.socket(socket.AF_INET, kind)
    s.bind(("127.0.0.1", 0))
    p = s.getsockname()[1]
    s.close()
    return p


def free_udp_tcp_port():
    # The SFU uses the same number for UDP and TCP.
    for _ in range(50):
        p = free_port(socket.SOCK_DGRAM)
        try:
            t = socket.socket()
            t.bind(("127.0.0.1", p))
            t.close()
            return p
        except OSError:
            continue
    raise RuntimeError("no port")


# ---------------------------------------------------------------------- server


class Server:
    def __init__(self, magnupd, web, workdir, extra_env=None, public_ip="127.0.0.1", public_url=None, tls_mode="none", extra_cfg=""):
        self.magnupd = magnupd
        self.dir = Path(workdir)
        self.http = free_port()
        self.udp = free_udp_tcp_port()
        self.turn = free_udp_tcp_port()
        self.base = f"http://127.0.0.1:{self.http}"
        # What the pages open: the server itself, or the reverse proxy in front (--proxy).
        self.page_base = self.base
        webdir = self.dir / "web"
        webdir.mkdir(parents=True, exist_ok=True)
        if web:
            for f in Path(web).resolve().iterdir():
                (webdir / f.name).symlink_to(f)
        else:
            (webdir / "index.html").write_text("<!doctype html><title>e2e</title>")
        (webdir / "e2e").symlink_to(HERE / "client")
        cfg = f'''
name = "E2E"
public_url = "{public_url or self.base}"
data_dir = "{self.dir / 'data'}"
registration = "open"
skip_setup = true
web_dir = "{webdir}"
[http]
listen = "127.0.0.1:{self.http}"
[tls]
mode = "{tls_mode}"
[voice]
enabled = true
udp_port = {self.udp}
public_ip = "{public_ip}"
tcp = true
turn_port = {self.turn}
ring_seconds = 45
[limits]
requests_per_second = 1000
burst = 2000
connections_per_user = 20
{extra_cfg}'''
        self.cfg = self.dir / "magnupd.toml"
        self.cfg.write_text(cfg)
        self.log = open(self.dir / "magnupd.log", "w")
        env = dict(os.environ, RUST_LOG=os.environ.get("E2E_RUST_LOG", "info"))
        env.update(extra_env or {})
        self.proc = subprocess.Popen([magnupd, "-c", str(self.cfg), "serve"], stdout=self.log, stderr=subprocess.STDOUT, env=env)
        for _ in range(100):
            try:
                urllib.request.urlopen(self.base + "/api/info", timeout=1).read()
                break
            except Exception:
                time.sleep(0.2)
        else:
            raise RuntimeError("magnupd did not start; see " + str(self.dir / "magnupd.log"))

    def stop(self):
        self.proc.send_signal(signal.SIGTERM)
        try:
            self.proc.wait(5)
        except subprocess.TimeoutExpired:
            self.proc.kill()

    def _account(self, name):
        import websocket  # websocket-client (sync: Playwright's sync API owns the event loop)

        ws = websocket.create_connection(self.base.replace("http", "ws") + "/ws", timeout=10)
        n = 0

        def req(m, p):
            nonlocal n
            n += 1
            ws.send(json.dumps({"id": n, "m": m, "p": p}))
            while True:
                f = json.loads(ws.recv())
                if f.get("re") == n:
                    return f

        req("hello", {"protocol": "magnup/1"})
        r = req("auth.register", {"username": name, "email": f"{name}@e2e.test", "password": "parola123"})
        assert r["ok"], r
        subprocess.run([self.magnupd, "-c", str(self.cfg), "user", "verify", name], check=True, capture_output=True)
        r = req("auth.login", {"login": name, "password": "parola123", "device": "e2e"})
        assert r["ok"], r
        ws.close()
        return r["r"]["token"]

    def accounts(self, names):
        return {n: self._account(n) for n in names}


# ---------------------------------------------------------------------- relay


class Relay:
    """tools/e2e/relay.py in front of the SFU's UDP port for one participant."""

    def __init__(self, sfu_port):
        self.port = free_port(socket.SOCK_DGRAM)
        self.proc = subprocess.Popen(
            [sys.executable, "-u", str(HERE / "relay.py"), str(self.port), "127.0.0.1", str(sfu_port)],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
        )
        assert self.proc.stdout.readline().strip() == "ready"

    def set(self, **kw):
        self.proc.stdin.write(json.dumps(kw) + "\n")
        self.proc.stdin.flush()

    def stats(self):
        self.set(stats=True)
        return json.loads(self.proc.stdout.readline())

    def stop(self):
        self.proc.kill()


# ---------------------------------------------------------------------- browser


class Browser:
    def __init__(self, chrome, speech, headless=True, more=(), without=()):
        from playwright.sync_api import sync_playwright

        self.pw = sync_playwright().start()
        args = [
            "--use-fake-ui-for-media-stream",
            "--use-fake-device-for-media-stream",
            f"--use-file-for-fake-audio-capture={speech}",
            "--autoplay-policy=no-user-gesture-required",
            "--disable-features=WebRtcHideLocalIpsWithMdns",
            "--enable-blink-features=MediaStreamInsertableStreams",
            "--no-sandbox",
            *more,
        ]
        args = [x for x in args if x not in without]
        self.browser = self.pw.chromium.launch(executable_path=chrome, headless=headless, args=args)
        self.pages = []

    def page(self, url, width=900, height=700, mobile=False):
        ctx = self.browser.new_context(
            viewport={"width": width, "height": height},
            device_scale_factor=3 if mobile else 1,
            is_mobile=mobile,
            has_touch=mobile,
            permissions=["microphone", "camera"],
            ignore_https_errors=True,
        )
        p = ctx.new_page()
        p.on("console", lambda m: None)
        p.goto(url)
        self.pages.append(p)
        return p

    def close(self):
        try:
            self.browser.close()
        finally:
            self.pw.stop()


class Client:
    """One test participant: a page running tools/e2e/client/client.js."""

    def __init__(self, browser, server, name, token):
        self.name = name
        self.page = browser.page(server.page_base + "/e2e/client.html")
        self.page.evaluate("([b, t, n]) => E2E.login(b, t, n)", [server.page_base, token, name])

    def js(self, expr, arg=None):
        return self.page.evaluate(expr, arg)

    def join(self, room, **opts):
        return self.js("([r, o]) => E2E.join(r, o)", [room, opts])

    def ok(self, m, p):
        return self.js("([m, p]) => E2E.ok(m, p)", [m, p])

    def wait_event(self, name, ms=15000, pred=None):
        return self.js(f"([n, ms]) => E2E.waitEvent(n, {pred or 'null'}, ms)", [name, ms])

    def take_stats(self):
        return self.js("() => E2E.takeStats()")

    def summary(self):
        return self.js("() => E2E.summary()")

    def logs(self):
        return self.js("() => E2E.logs()")

    def leave(self):
        try:
            self.js("() => E2E.leave()")
        except Exception:
            pass

    def wait_tracks(self, keys, timeout=20):
        end = time.time() + timeout
        while time.time() < end:
            have = set(self.summary()["remote"])
            if all(k in have for k in keys):
                return True
            time.sleep(0.3)
        return False


# ---------------------------------------------------------------------- analysis


def window(rows, start=None, end=None):
    return [r for r in rows if (start is None or r["t"] >= start) and (end is None or r["t"] <= end)]


def audio_metrics(rows, key):
    """Numbers for one received audio stream over the rows (one per second)."""
    rs = [r for r in rows if key in r["in"]]
    if len(rs) < 2:
        return {"error": f"no audio stats for {key}"}
    a, b = rs[0]["in"][key], rs[-1]["in"][key]

    def d(k, x=a, y=b):
        return (y.get(k) or 0) - (x.get(k) or 0)

    total = d("totalSamplesReceived")
    concealed = d("concealedSamples")
    silent = d("silentConcealedSamples")
    acc = d("removedSamplesForAcceleration")
    dec = d("insertedSamplesForDeceleration")
    emitted = d("jitterBufferEmittedCount")
    jbd = d("jitterBufferDelay")
    pk = d("packetsReceived")
    lost = d("packetsLost")
    # The worst second: concealment share of each one-second step.
    worst = 0.0
    longest = 0  # consecutive seconds with > 20 % concealment
    run = 0
    for x, y in zip(rs, rs[1:]):
        tx = (y["in"][key].get("totalSamplesReceived") or 0) - (x["in"][key].get("totalSamplesReceived") or 0)
        cx = (y["in"][key].get("concealedSamples") or 0) - (x["in"][key].get("concealedSamples") or 0)
        sx = (y["in"][key].get("silentConcealedSamples") or 0) - (x["in"][key].get("silentConcealedSamples") or 0)
        share = (cx - sx) / tx if tx > 0 else 1.0
        worst = max(worst, share)
        run = run + 1 if share > 0.2 else 0
        longest = max(longest, run)
    return {
        "secs": round(rs[-1]["t"] - rs[0]["t"], 1),
        "concealed_pct": round(100 * (concealed - silent) / total, 2) if total else None,
        "concealed_all_pct": round(100 * concealed / total, 2) if total else None,
        "concealment_events": d("concealmentEvents"),
        "stretch_pct": round(100 * (acc + dec) / total, 2) if total else None,
        "worst_second_pct": round(100 * worst, 1),
        "bad_seconds_run": longest,
        "jb_delay_ms": round(1000 * jbd / emitted, 1) if emitted else None,
        "jitter_ms": round(1000 * (b.get("jitter") or 0), 1),
        "loss_pct": round(100 * lost / (pk + lost), 2) if (pk + lost) > 0 else 0,
        "fec": d("fecPacketsReceived"),
        "playing": total > 0,
        "level": b.get("audioLevel"),
    }


def video_metrics(rows, key):
    rs = [r for r in rows if key in r["in"]]
    if len(rs) < 2:
        return {"error": f"no video stats for {key}"}
    a, b = rs[0]["in"][key], rs[-1]["in"][key]

    def d(k):
        return (b.get(k) or 0) - (a.get(k) or 0)

    secs = rs[-1]["t"] - rs[0]["t"]
    return {
        "secs": round(secs, 1),
        "fps": round(d("framesDecoded") / secs, 1) if secs else None,
        "freezes": d("freezeCount"),
        "freeze_s": round(d("totalFreezesDuration"), 2),
        "pauses": d("pauseCount"),
        "dropped": d("framesDropped"),
        "keyframes": d("keyFramesDecoded"),
        "pli": d("pliCount"),
        "nack": d("nackCount"),
        "loss_pct": round(100 * d("packetsLost") / max(1, d("packetsReceived") + d("packetsLost")), 2),
        "size": f'{b.get("frameWidth")}x{b.get("frameHeight")}',
        "shown": f'{b.get("videoWidth")}x{b.get("videoHeight")}',
        "kbps": round(8 * d("bytesReceived") / secs / 1000) if secs else None,
    }


def pair_metrics(rows):
    ps = [r["pair"] for r in rows if r.get("pair")]
    if not ps:
        return {}
    rtts = [p["rtt"] for p in ps if p.get("rtt") is not None]
    bw = [p["availableOutgoingBitrate"] for p in ps if p.get("availableOutgoingBitrate")]
    return {
        "path": f'{ps[-1]["local"]}->{ps[-1]["remote"]}',
        "rtt_ms": round(1000 * sorted(rtts)[len(rtts) // 2], 1) if rtts else None,
        "out_kbps": round(sorted(bw)[len(bw) // 2] / 1000) if bw else None,
    }


def states_ok(rows):
    bad = [r for r in rows if r["pc"] not in ("connected",)]
    return {"not_connected_s": len(bad)}


def recovery_time(rows, key, after):
    """Seconds from `after` until a full second without concealment (audio is back)."""
    rs = [r for r in rows if key in r["in"]]
    for x, y in zip(rs, rs[1:]):
        if x["t"] < after:
            continue
        tx = (y["in"][key].get("totalSamplesReceived") or 0) - (x["in"][key].get("totalSamplesReceived") or 0)
        cx = (y["in"][key].get("concealedSamples") or 0) - (x["in"][key].get("concealedSamples") or 0)
        sx = (y["in"][key].get("silentConcealedSamples") or 0) - (x["in"][key].get("silentConcealedSamples") or 0)
        if tx > 0 and (cx - sx) / tx < 0.05:
            return round(x["t"] - after, 1)
    return None


# ---------------------------------------------------------------------- scenarios

SCENARIOS = {}


def scenario(fn):
    SCENARIOS[fn.__name__] = fn
    return fn


class Ctx:
    def __init__(self, args, server, browser, out):
        self.args = args
        self.server = server
        self.browser = browser
        self.out = out
        self.n = 0
        self.relays = []

    def people(self, *names):
        self.n += 1
        names = [f"{x}{self.n}" for x in names]
        toks = self.server.accounts(names)
        return [Client(self.browser, self.server, n, toks[n]) for n in names]

    def dump(self, name, data):
        (Path(self.out) / f"{name}.json").write_text(json.dumps(data, indent=1))

    def relay(self):
        r = Relay(self.server.udp)
        self.relays.append(r)
        return r

    def close_pages(self):
        for p in self.browser.pages:
            try:
                p.context.close()
            except Exception:
                pass
        self.browser.pages = []
        for r in self.relays:
            r.stop()
        self.relays = []


def measure(clients, secs):
    for c in clients:
        c.take_stats()
    time.sleep(secs)
    return {c.name: c.take_stats() for c in clients}


def voice_call(ctx, video=False, a_opts=None, b_opts=None):
    a, b = ctx.people("ayse", "burak")
    r = a.ok("call.start", {"user": b.name, "video": video})
    room = r["room"]
    # The caller joins while it rings (4.0+), as the app does.
    a.join(room, camera=video, **(a_opts or {}))
    b.wait_event("call.ringing")
    b.ok("call.accept", {"id": r["id"]})
    b.join(room, camera=video, **(b_opts or {}))
    keys_a = [f"{b.name}|audio"] + ([f"{b.name}|camera"] if video else [])
    keys_b = [f"{a.name}|audio"] + ([f"{a.name}|camera"] if video else [])
    ok = a.wait_tracks(keys_a) and b.wait_tracks(keys_b)
    return a, b, room, ok


def call_result(a, b, rows, video=False):
    res = {
        f"{b.name}->{a.name} audio": audio_metrics(rows[a.name], f"{b.name}|audio"),
        f"{a.name}->{b.name} audio": audio_metrics(rows[b.name], f"{a.name}|audio"),
        f"{a.name} pair": pair_metrics(rows[a.name]),
        f"{b.name} pair": pair_metrics(rows[b.name]),
        "disconnected_s": states_ok(rows[a.name])["not_connected_s"] + states_ok(rows[b.name])["not_connected_s"],
    }
    if video:
        res[f"{b.name}->{a.name} video"] = video_metrics(rows[a.name], f"{b.name}|camera")
        res[f"{a.name}->{b.name} video"] = video_metrics(rows[b.name], f"{a.name}|camera")
    return res


@scenario
def call_voice(ctx):
    """1:1 voice call between two test clients, clean network, 30 s."""
    t0 = time.time()
    a, b, room, ok = voice_call(ctx)
    setup = round(time.time() - t0, 1)
    if not ok:
        return {"error": "tracks did not arrive", "logs_a": a.logs()[-30:], "logs_b": b.logs()[-30:]}
    time.sleep(3)
    rows = measure([a, b], ctx.args.secs)
    res = call_result(a, b, rows)
    res["setup_s"] = setup
    return res


@scenario
def call_video(ctx):
    """1:1 video call (both cameras, simulcast), clean network."""
    a, b, room, ok = voice_call(ctx, video=True)
    if not ok:
        return {"error": "tracks did not arrive", "logs_a": a.logs()[-30:], "logs_b": b.logs()[-30:]}
    # The first seconds of the call on their own: does the picture start and stay?
    time.sleep(8)
    start = {c.name: c.take_stats() for c in (a, b)}
    rows = measure([a, b], ctx.args.secs)
    res = call_result(a, b, rows, video=True)
    res["start_8s"] = {
        f"{b.name}->{a.name}": video_metrics(start[a.name], f"{b.name}|camera"),
        f"{a.name}->{b.name}": video_metrics(start[b.name], f"{a.name}|camera"),
    }
    # Seconds from joining to the first picture of the other side.
    res["first_frame_s"] = {a.name: a.js("() => E2E.firstFrames()"), b.name: b.js("() => E2E.firstFrames()")}
    return res


@scenario
def call_nodtx(ctx):
    """1:1 voice call with Opus DTX off (compare with call_voice)."""
    a, b, room, ok = voice_call(ctx, a_opts={"dtx": False}, b_opts={"dtx": False})
    if not ok:
        return {"error": "tracks did not arrive"}
    time.sleep(3)
    rows = measure([a, b], ctx.args.secs)
    return call_result(a, b, rows)


def impaired_call(ctx, setting, video=False, secs=None, label=""):
    """B's path goes through the relay with `setting` (both directions)."""
    rl = ctx.relay()
    port = ctx.server.udp
    a, b, room, ok = voice_call(ctx, video=video, b_opts={"portMap": {f"udp:{port}": rl.port}, "udpOnly": True})
    if not ok:
        return {"error": "tracks did not arrive", "logs_b": b.logs()[-40:]}
    time.sleep(3)
    rl.set(**setting)
    time.sleep(2)
    rows = measure([a, b], secs or ctx.args.secs)
    res = call_result(a, b, rows, video=video)
    res["relay"] = rl.stats()
    res["setting"] = setting
    return res


def _loss(p):
    def f(ctx):
        return impaired_call(ctx, {"both": {"loss": p / 100}})

    f.__doc__ = f"1:1 voice call, {p} % random loss both ways on one side."
    f.__name__ = f"loss{p}"
    return f


for _p in (1, 5, 10):
    scenario(_loss(_p))


@scenario
def burst5(ctx):
    """5 % loss in bursts (mean 3 packets) both ways on one side."""
    return impaired_call(ctx, {"both": {"loss": 0.05, "burst": 3}})


@scenario
def jitter(ctx):
    """30–100 ms of jitter (40 ms base + 0..60 ms) both ways, order kept."""
    return impaired_call(ctx, {"both": {"delay": 40, "jitter": 60}})


@scenario
def reorder(ctx):
    """Jitter 0..50 ms with reordering, plus 2 % loss."""
    return impaired_call(ctx, {"both": {"delay": 20, "jitter": 50, "reorder": True, "loss": 0.02}})


@scenario
def bw300_video(ctx):
    """Video call with one side capped to 300 kbit/s both ways (audio must survive)."""
    return impaired_call(ctx, {"both": {"rate": 300, "delay": 20}}, video=True, secs=max(ctx.args.secs, 30))


@scenario
def bw1000_video(ctx):
    """Video call with one side capped to 1 Mbit/s both ways."""
    return impaired_call(ctx, {"both": {"rate": 1000, "delay": 20}}, video=True, secs=max(ctx.args.secs, 30))


@scenario
def fec_probe(ctx):
    """Does the sender add Opus in-band FEC? Audio packet sizes on B's uplink: clean, with
    5 % loss on B's uplink, with 5 % loss on B's downlink only (DTX off)."""
    rl = ctx.relay()
    port = ctx.server.udp
    a, b, room, ok = voice_call(ctx, a_opts={"dtx": False}, b_opts={"portMap": {f"udp:{port}": rl.port}, "udpOnly": True, "dtx": False})
    if not ok:
        return {"error": "tracks did not arrive"}
    res = {}
    for name, setting in (("clean", {"both": {"loss": 0}}), ("up5", {"up": {"loss": 0.05}, "down": {"loss": 0}}), ("up12", {"up": {"loss": 0.12}, "down": {"loss": 0}}), ("down5", {"up": {"loss": 0}, "down": {"loss": 0.05}})):
        rl.set(**setting)
        time.sleep(4)
        rl.set(reset=True)
        rows = measure([a, b], 12)
        st = rl.stats()
        res[name] = {
            "up_pts": st["up"]["pts"],
            "down_pts": st["down"]["pts"],
            "a_hears_b": audio_metrics(rows[a.name], f"{b.name}|audio"),
            "b_hears_a": audio_metrics(rows[b.name], f"{a.name}|audio"),
            "b_rr_audio": [v for r in rows[b.name] for k, v in r["out"].items() if k.startswith("rin:audio")][-3:],
        }
    return res


def _p2p(ctx, red, loss):
    page = ctx.browser.page(ctx.server.base + "/e2e/client.html")
    addr = page.evaluate("(o) => P2P.setup(o)", {"red": red})
    r = Relay.__new__(Relay)
    r.port = free_port(socket.SOCK_DGRAM)
    r.proc = subprocess.Popen([sys.executable, "-u", str(HERE / "relay.py"), str(r.port), addr["ip"], str(addr["port"])], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    assert r.proc.stdout.readline().strip() == "ready"
    ctx.relays.append(r)
    page.evaluate("(p) => P2P.connect(p)", r.port)
    time.sleep(4)
    r.set(both={"loss": loss / 100})
    time.sleep(2)
    page.evaluate("() => P2P.takeStats()")
    time.sleep(ctx.args.secs)
    rows = page.evaluate("() => P2P.takeStats()")
    m = audio_metrics(rows, "peer|audio")
    m["relay"] = r.stats()
    return m


@scenario
def p2p_ref(ctx):
    """Reference without the SFU: Chrome to Chrome over the relay, 5 % loss, Opus vs Opus+RED."""
    return {"opus_loss5": _p2p(ctx, False, 5), "red_loss5": _p2p(ctx, True, 5), "red_loss10": _p2p(ctx, True, 10)}


@scenario
def blackout(ctx):
    """3 s blackout on one side during a video call: no drop, audio back within 2 s."""
    rl = ctx.relay()
    port = ctx.server.udp
    a, b, room, ok = voice_call(ctx, video=True, b_opts={"portMap": {f"udp:{port}": rl.port}, "udpOnly": True})
    if not ok:
        return {"error": "tracks did not arrive"}
    time.sleep(5)
    for c in (a, b):
        c.take_stats()
    time.sleep(5)
    t_black = b.js("() => performance.now() / 1000")
    t_black_a = a.js("() => performance.now() / 1000")
    rl.set(blackout=3)
    time.sleep(15)
    rows = {c.name: c.take_stats() for c in (a, b)}
    res = call_result(a, b, rows, video=True)
    ctx.dump("blackout-rows", {"t_black_b": t_black, "t_black_a": t_black_a, "rows": rows})
    res["recovery_b_hears_a_s"] = recovery_time(rows[b.name], f"{a.name}|audio", t_black + 3)
    res["recovery_a_hears_b_s"] = recovery_time(rows[a.name], f"{b.name}|audio", t_black_a + 3)
    res["restarts"] = {a.name: a.summary()["restarts"], b.name: b.summary()["restarts"]}
    res["b_states"] = [x for x in b.js("() => E2E.st.states")][-8:]
    return res


@scenario
def blackout_long(ctx):
    """12 s blackout on one side (ICE goes disconnected, the client restarts ICE)."""
    rl = ctx.relay()
    port = ctx.server.udp
    a, b, room, ok = voice_call(ctx, b_opts={"portMap": {f"udp:{port}": rl.port}, "udpOnly": True})
    if not ok:
        return {"error": "tracks did not arrive"}
    time.sleep(5)
    for c in (a, b):
        c.take_stats()
    t_black = b.js("() => performance.now() / 1000")
    rl.set(blackout=12)
    time.sleep(25)
    rows = {c.name: c.take_stats() for c in (a, b)}
    res = call_result(a, b, rows)
    res["recovery_b_hears_a_s"] = recovery_time(rows[b.name], f"{a.name}|audio", t_black + 12)
    res["restarts"] = {a.name: a.summary()["restarts"], b.name: b.summary()["restarts"]}
    res["b_states"] = b.js("() => E2E.st.states")[-10:]
    res["call_alive"] = b.summary()["pc"]
    return res


@scenario
def tcp_only(ctx):
    """1:1 call where one side reaches the SFU only over ICE-TCP."""
    a, b, room, ok = voice_call(ctx, b_opts={"tcpOnly": True})
    if not ok:
        return {"error": "tracks did not arrive", "logs_b": b.logs()[-40:]}
    time.sleep(3)
    rows = measure([a, b], ctx.args.secs)
    return call_result(a, b, rows)


@scenario
def turn_udp(ctx):
    """One side through the server's TURN over UDP only (relay policy)."""
    a, b, room, ok = voice_call(ctx, b_opts={"relayOnly": True, "turnUrlFilter": "transport=udp"})
    if not ok:
        return {"error": "tracks did not arrive", "logs_b": b.logs()[-40:]}
    time.sleep(3)
    rows = measure([a, b], ctx.args.secs)
    return call_result(a, b, rows)


@scenario
def turn_tcp(ctx):
    """One side through the server's TURN over TCP only (relay policy)."""
    a, b, room, ok = voice_call(ctx, b_opts={"relayOnly": True, "turnUrlFilter": "transport=tcp"})
    if not ok:
        return {"error": "tracks did not arrive", "logs_b": b.logs()[-40:]}
    time.sleep(3)
    rows = measure([a, b], ctx.args.secs)
    return call_result(a, b, rows)


@scenario
def turn_tcp_loss(ctx):
    """TURN-TCP with the TURN server's UDP leg clean; video, to load the TCP path."""
    a, b, room, ok = voice_call(ctx, video=True, b_opts={"relayOnly": True, "turnUrlFilter": "transport=tcp"})
    if not ok:
        return {"error": "tracks did not arrive"}
    time.sleep(5)
    rows = measure([a, b], ctx.args.secs)
    res = call_result(a, b, rows, video=True)
    # Seconds from joining to the first picture of the other side.
    res["first_frame_s"] = {a.name: a.js("() => E2E.firstFrames()"), b.name: b.js("() => E2E.firstFrames()")}
    return res


@scenario
def room4(ctx):
    """Voice room with 4 people, two cameras; a late joiner mid-call (renegotiation)."""
    ppl = ctx.people("ali", "bek", "can", "dur")
    room = f"#oda{ctx.n}"
    ppl[0].ok("channel.join", {"name": room, "kind": "voice"})
    for p in ppl[1:]:
        p.ok("channel.join", {"name": room})
    small = {"width": {"ideal": 640}, "height": {"ideal": 360}, "frameRate": {"ideal": 24}}
    ppl[0].join(room)
    ppl[1].join(room)
    ppl[2].join(room)
    ppl[0].js("(c) => E2E.cameraOn(c)", small)
    ppl[1].js("(c) => E2E.cameraOn(c)", small)
    time.sleep(4)
    # Late joiner while others talk and send video.
    t0 = time.time()
    ppl[3].join(room)
    want = [f"{p.name}|audio" for p in ppl[:3]] + [f"{ppl[0].name}|camera", f"{ppl[1].name}|camera"]
    ok = ppl[3].wait_tracks(want, 25)
    late = round(time.time() - t0, 1)
    time.sleep(3)
    rows = measure(ppl, ctx.args.secs)
    res = {"late_joiner_ok": ok, "late_joiner_s": late, "late_joiner_first_frames_s": ppl[3].js("() => E2E.firstFrames()")}
    for p in ppl:
        for q in ppl:
            if p is q:
                continue
            m = audio_metrics(rows[p.name], f"{q.name}|audio")
            res[f"{q.name}->{p.name} audio"] = m
        for q in ppl[:2]:
            if p is not q:
                res[f"{q.name}->{p.name} video"] = video_metrics(rows[p.name], f"{q.name}|camera")
    res["disconnected_s"] = sum(states_ok(rows[p.name])["not_connected_s"] for p in ppl)
    return res


@scenario
def rotation(ctx):
    """A camera whose frames are tagged 90° (a phone held upright): the viewer must show it portrait."""
    a, b = ctx.people("tel", "pc")
    r = a.ok("call.start", {"user": b.name, "video": True})
    a.join(r["room"], camera=True, rotated=90)
    b.wait_event("call.ringing")
    b.ok("call.accept", {"id": r["id"]})
    b.join(r["room"])
    ok = b.wait_tracks([f"{a.name}|camera"])
    time.sleep(6)
    rows = measure([b], 5)
    v = video_metrics(rows[b.name], f"{a.name}|camera")
    v["sender_rotation_unsupported"] = a.summary().get("rotationUnsupported")
    v["tracks_ok"] = ok
    v["sender_log"] = a.logs()[-15:]
    v["sender_out"] = [r["out"] for r in a.take_stats()][-1:]
    w, h = (int(x) if x != "None" else 0 for x in v.get("shown", "0x0").split("x"))
    v["portrait"] = h > w
    return v


@scenario
def screen(ctx):
    """Screen share (synthetic 1080p text page) next to a camera."""
    a, b, room, ok = voice_call(ctx)
    a.js("() => E2E.screenOn()")
    okv = b.wait_tracks([f"{a.name}|screen"])
    time.sleep(6)
    rows = measure([a, b], ctx.args.secs)
    res = call_result(a, b, rows)
    res["screen"] = video_metrics(rows[b.name], f"{a.name}|screen")
    res["screen_ok"] = okv
    return res


def _mute_cycle(ctx, mode):
    a, b, room, ok = voice_call(ctx)
    time.sleep(2)
    b.take_stats()
    for _ in range(5):
        a.js("(m) => E2E.setMuted(true, m)", mode)
        time.sleep(2)
        a.js("(m) => E2E.setMuted(false, m)", mode)
        time.sleep(2)
    rows = {b.name: b.take_stats()}
    return audio_metrics(rows[b.name], f"{a.name}|audio")


@scenario
def mute_cycle(ctx):
    """Mute/unmute every 2 s, two ways: the track off the sender (replaceTrack(null), the
    app until 4.2.0) and the track muted in place (enabled=false). What does the listener
    hear around each change (concealment = the jitter buffer inventing sound)?"""
    return {m: _mute_cycle(ctx, m) for m in ("replace", "enabled", "enabled-nosignal", "soft")}


# ---------------------------------------------------------------------- the real web app


def flutter_semantics(page):
    page.wait_for_selector("flt-semantics-placeholder, flt-glass-pane, flutter-view", state="attached", timeout=60000)
    page.evaluate("""() => { const p = document.querySelector('flt-semantics-placeholder'); if (p) p.click(); }""")
    time.sleep(1)


def click_label(page, labels, timeout=15):
    end = time.time() + timeout
    while time.time() < end:
        for lab in labels:
            loc = page.locator(f'[aria-label="{lab}"], flt-semantics[role="button"]:has-text("{lab}"), [role="button"]:has-text("{lab}")')
            if loc.count() > 0:
                try:
                    loc.first.click(timeout=2000)
                    return lab
                except Exception:
                    pass
        time.sleep(0.5)
    return None


def webapp_login(ctx, page, name, token):
    # The app keeps its accounts in local storage; logging in through the UI is the
    # robust way. Fill the login form by semantics.
    pass


@scenario
def webui_call(ctx):
    """The real web app rings for an incoming call (phone and desktop width), the Answer
    button is clicked, and the call connects; then decline and cancel."""
    if not ctx.args.web:
        return {"skipped": "no --web build"}
    from webui import run_webui

    return run_webui(ctx)


@scenario
def webui_notify(ctx):
    """The real web app in a background tab: the permission explainer, a call notification
    with Answer/Decline, the tab ringing and flashing, a message notification, a click
    opening the conversation and answering the call."""
    if not ctx.args.web:
        return {"skipped": "no --web build"}
    from webui_notify import run_notify

    return run_notify(ctx)


# ---------------------------------------------------------------------- main


def host_ip():
    """This host's network address (not loopback): the media address a public server has."""
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        s.connect(("8.8.8.8", 80))
        return s.getsockname()[0]
    except OSError:
        return "127.0.0.1"
    finally:
        s.close()


def start_caddy(work, https, http):
    """Caddy terminating TLS in front of magnupd, as on the official server
    (docs/SUNUCU-KURULUM.md: `chat.example.com { reverse_proxy 127.0.0.1:8080 }`)."""
    cf = Path(work) / "Caddyfile"
    cf.write_text(f"""{{
\tadmin off
\tauto_https disable_redirects
\tstorage file_system {work}/caddy
\tskip_install_trust
}}
https://localhost:{https} {{
\ttls internal
\treverse_proxy 127.0.0.1:{http}
}}
""")
    log = open(Path(work) / "caddy.log", "w")
    p = subprocess.Popen(["caddy", "run", "--config", str(cf), "--adapter", "caddyfile"], stdout=log, stderr=subprocess.STDOUT, env=dict(os.environ, HOME=str(work), XDG_DATA_HOME=str(work)))
    for _ in range(50):
        try:
            socket.create_connection(("127.0.0.1", https), timeout=1).close()
            return p
        except OSError:
            time.sleep(0.2)
    raise RuntimeError("caddy did not start; see caddy.log")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("scenarios", nargs="*")
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--magnupd", default=os.environ.get("MAGNUPD", ""))
    ap.add_argument("--web", default=os.environ.get("E2E_WEB", ""), help="Flutter web build folder (for webui_*)")
    ap.add_argument("--chrome", default=os.environ.get("CHROME", "/usr/bin/google-chrome"))
    ap.add_argument("--secs", type=int, default=20, help="measurement window per scenario")
    ap.add_argument("--out", default="")
    ap.add_argument("--headful", action="store_true")
    ap.add_argument("--keep", action="store_true", help="keep the work folder")
    ap.add_argument("--proxy", action="store_true", help="production topology: magnupd in tls.mode=proxy behind Caddy (HTTPS, internal certificate), media on this host's network address")
    args = ap.parse_args()
    if args.list:
        for k, f in SCENARIOS.items():
            print(f"{k:16} {f.__doc__}")
        return
    if not args.magnupd:
        for c in (os.environ.get("CARGO_TARGET_DIR", str(ROOT / "target")) + "/debug/magnupd", str(ROOT / "target/debug/magnupd")):
            if Path(c).exists():
                args.magnupd = c
                break
    if not args.magnupd:
        sys.exit("magnupd not found: build it (cargo build -p magnupd) or pass --magnupd")
    names = args.scenarios or [k for k in SCENARIOS]
    work = Path(tempfile.mkdtemp(prefix="magnup-e2e-"))
    speech = work / "speech.wav"
    subprocess.run([sys.executable, str(HERE / "speech.py"), str(speech), "60"], check=True, capture_output=True)
    sys.path.insert(0, str(HERE))
    caddy = None
    if args.proxy:
        ip = host_ip()
        https = free_port()
        server = Server(args.magnupd, args.web, work, public_ip=ip, public_url=f"https://localhost:{https}", tls_mode="proxy")
        caddy = start_caddy(work, https, server.http)
        server.page_base = f"https://localhost:{https}"
        print(f"proxy: https://localhost:{https} -> {server.base}, media on {ip}", flush=True)
    else:
        server = Server(args.magnupd, args.web, work)
    browser = Browser(args.chrome, speech, headless=not args.headful)
    ctx = Ctx(args, server, browser, work)
    out = Path(args.out) if args.out else work / "results.json"
    results = {}
    try:
        for n in names:
            f = SCENARIOS[n]
            print(f"== {n}: {f.__doc__}", flush=True)
            load0 = os.getloadavg()[0]
            t0 = time.time()
            try:
                r = f(ctx)
            except Exception as e:  # noqa: BLE001
                import traceback

                r = {"error": repr(e), "trace": traceback.format_exc()[-2000:]}
            r["_load"] = round((load0 + os.getloadavg()[0]) / 2, 2)
            r["_took_s"] = round(time.time() - t0, 1)
            results[n] = r
            print(json.dumps(r, indent=1, ensure_ascii=False), flush=True)
            ctx.close_pages()
            out.write_text(json.dumps(results, indent=1, ensure_ascii=False))
    finally:
        browser.close()
        server.stop()
        if caddy:
            caddy.kill()
        print(f"results: {out}  (work folder {work})")
        if not args.keep and not args.out:
            pass
        elif not args.keep:
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
