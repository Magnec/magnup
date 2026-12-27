#!/usr/bin/env python3
"""A real tab shared with getDisplayMedia, as the web app shares it, and how old the picture a
viewer has is. What is shared carries the time it was drawn, the viewer reads it back:
`late_max` is the longest the viewer stayed behind what was on the shared page.

    python3 tools/e2e/screen_share.py --magnupd PATH [case …] [--chrome PATH]
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import run  # noqa: E402

WATCH = """(key) => {
  const el = E2E.el(key); const c = new OffscreenCanvas(64, 8); const g = c.getContext('2d', {willReadFrequently: true});
  const S = window.SEEN = {t: 0, at: 0, frames: 0, log: [], key};
  const read = () => {
    const w = el.videoWidth, h = el.videoHeight;
    if (w) {
      // The page's width is the picture's width; the strip is 64/720 of its height.
      g.drawImage(el, 0, 0, w, h * 48 / 720, 0, 0, 64, 8);
      const d = g.getImageData(0, 4, 64, 1).data; let t = 0;
      for (let i = 0; i < 32; i++) t = (t * 2 + (d[(i * 2 + 1) * 4] < 128 ? 1 : 0));
      S.frames++;
      if (t !== S.t) { S.t = t; S.at = Date.now() >>> 0; S.log.push([S.at, t]); }
    }
    el.requestVideoFrameCallback(read);
  };
  el.requestVideoFrameCallback(read);
}"""


class Share:
    def __init__(self, ctx, mode="detail", relay=None):
        """A shares a tab with B in a call; `relay`: whose path is impaired ("a" or "b")."""
        self.rl = ctx.relay() if relay else None
        opts = {"portMap": {f"udp:{ctx.server.udp}": self.rl.port}, "udpOnly": True} if relay else None
        # A voice room: unlike a call it goes on when somebody leaves and comes back.
        self.a, self.b = ctx.people("ayse", "burak")
        self.room = f"#ekran{ctx.n}"
        self.a.ok("channel.join", {"name": self.room, "kind": "voice"})
        self.b.ok("channel.join", {"name": self.room})
        self.a.join(self.room, **((opts if relay == "a" else None) or {}))
        self.b.join(self.room, **((opts if relay == "b" else None) or {}))
        assert self.b.wait_tracks([f"{self.a.name}|audio"]), "no call"
        self.tab = ctx.browser.page(ctx.server.page_base + "/e2e/shared.html", 1280, 720)
        self.key = f"{self.a.name}|screen"
        self.start(mode)
        assert self.b.wait_tracks([self.key]), "no screen line"
        self.b.js(WATCH, self.key)
        time.sleep(4)

    def start(self, mode):
        p = self.a.page
        p.evaluate("(m) => { let b = document.getElementById('go'); if (!b) { b = document.createElement('button'); b.id = 'go'; b.textContent = 'x'; b.style = 'position:fixed;top:0;left:0;z-index:99;width:80px;height:40px'; document.body.append(b); } window.SHARE = null; b.onclick = () => { window.SHARE = E2E.shareTab(m).then(() => 'ok', (e) => String(e)); }; }", mode)
        p.click("#go")
        r = p.evaluate("() => window.SHARE")
        assert r == "ok", r

    def show(self, mode, ms=0):
        self.tab.evaluate("([m, ms]) => S.mode(m, ms)", [mode, ms])

    def drawn(self):
        return self.tab.evaluate("() => S.drawn")

    def until_seen(self, limit=20):
        """Seconds until the viewer has what is on the page now (None: not within limit)."""
        t = self.drawn()
        end = time.time() + limit
        while time.time() < end:
            s = self.b.js("() => [SEEN.t, SEEN.at]")
            if s[0] == t:
                return round((s[1] - t) / 1000, 2)
            time.sleep(0.05)
        return None

    def follow(self, secs):
        """While the page keeps changing: how far behind the viewer gets, and its longest stop."""
        self.b.take_stats()
        self.b.js("() => { SEEN.log = []; }")
        self.a.take_stats()
        time.sleep(secs)
        log = self.b.js("() => SEEN.log")
        end = self.b.js("() => Date.now() >>> 0")
        lat = sorted((at - t) / 1000 for at, t in log if 0 <= at - t < 60000)
        stops = [(y[0] - x[0]) / 1000 for x, y in zip(log, log[1:])] + ([(end - log[-1][0]) / 1000] if log else [secs])
        rows = self.b.take_stats()
        v = run.video_metrics(rows, self.key)
        voice = run.audio_metrics(rows, f"{self.a.name}|audio")
        return {"new_pictures": len(log), "late_p50": lat and round(lat[len(lat) // 2], 2), "late_max": lat and round(lat[-1], 2), "longest_stop": round(max(stops), 2), "size": v.get("size"), "keyframes": v.get("keyframes"), "pli": v.get("pli"), "kbps": v.get("kbps"), "voice_concealed": voice.get("concealed_pct")}


CASES = {}


def case(f):
    CASES[f.__name__] = f
    return f


@case
def pages(ctx):
    """Text, a new page every 3 s, then after 15 s of nothing moving."""
    s = Share(ctx)
    r = {}
    for i in range(4):
        s.show("still")
        r[f"page{i}"] = s.until_seen()
        time.sleep(3)
    time.sleep(15)
    s.show("still")
    r["after_15s_still"] = s.until_seen()
    return r


@case
def scroll(ctx):
    """Text changing 10 times a second."""
    s = Share(ctx)
    s.show("page", 100)
    time.sleep(3)
    return s.follow(20)


@case
def video(ctx):
    """A video on the shared page: sharp mode, then smooth."""
    r = {}
    s = Share(ctx)
    s.show("video")
    time.sleep(5)
    r["detail"] = s.follow(15)
    s.a.js("() => E2E.shareMode('motion')")
    time.sleep(3)
    r["motion"] = s.follow(15)
    return r


def _late(ctx, mode):
    s = Share(ctx, mode)
    s.show("still")
    r = {"before": s.until_seen()}
    time.sleep(6)
    # The viewer hides the picture (another window) and comes back: nothing moved meanwhile.
    s.b.js("(k) => E2E.layers({[k]: 'off'})", s.key)
    time.sleep(3)
    s.b.js("() => { SEEN.frames = 0; }")
    t0 = time.time()
    s.b.js("(k) => E2E.layers({[k]: 'h'})", s.key)
    while time.time() - t0 < 15 and not s.b.js("() => SEEN.frames"):
        time.sleep(0.05)
    r["back_after"] = round(time.time() - t0, 2) if s.b.js("() => SEEN.frames") else "never (15 s)"
    # Somebody joins the call's viewer side again while the page is still.
    s.b.js("() => E2E.leave()")
    t0 = time.time()
    s.b.js("([r, o]) => E2E.join(r, o)", [s.room, {}])
    if s.b.wait_tracks([s.key]):
        s.b.js(WATCH, s.key)
        while time.time() - t0 < 20 and not s.b.js("() => SEEN.frames"):
            time.sleep(0.05)
        r["joined_sees_after"] = round(time.time() - t0, 2) if s.b.js("() => SEEN.frames") else "never (20 s)"
    s.show("still")
    r["next_page"] = s.until_seen()
    return r


@case
def still_detail(ctx):
    """Nothing moves; the viewer hides and shows the picture, then joins again (sharp mode)."""
    return _late(ctx, "detail")


@case
def still_motion(ctx):
    """The same in smooth mode."""
    return _late(ctx, "motion")


def _weak(ctx, who, setting, mode="detail", what=("page", 1000)):
    s = Share(ctx, mode, relay=who)
    s.show(*what)
    time.sleep(3)
    r = {"clean": s.follow(8)}
    s.rl.set(**setting)
    r["weak"] = s.follow(25)
    s.rl.set(both={"loss": 0, "burst": 1, "delay": 0, "jitter": 0, "rate": 0})
    r["after"] = s.follow(15)
    r["relay"] = s.rl.stats()
    return r


@case
def up_1000(ctx):
    """The sharer's upload drops to 1 Mbit/s."""
    return _weak(ctx, "a", {"up": {"rate": 1000, "delay": 20}, "down": {"delay": 20}})


@case
def up_2500_video(ctx):
    """A video shared smoothly over 2.5 Mbit/s of upload."""
    return _weak(ctx, "a", {"up": {"rate": 2500, "delay": 20}, "down": {"delay": 20}}, "motion", ("video",))


@case
def down_1000(ctx):
    """The viewer's download drops to 1 Mbit/s."""
    return _weak(ctx, "b", {"down": {"rate": 1000, "delay": 20}, "up": {"delay": 20}})


@case
def down_300(ctx):
    """The viewer's download drops to 300 kbit/s: the voice comes first."""
    return _weak(ctx, "b", {"down": {"rate": 300, "delay": 20}, "up": {"delay": 20}})


@case
def loss_up(ctx):
    """3 % loss in bursts on the sharer's side."""
    return _weak(ctx, "a", {"both": {"loss": 0.03, "burst": 3, "delay": 25}})


@case
def loss_down(ctx):
    """3 % loss in bursts on the viewer's side."""
    return _weak(ctx, "b", {"both": {"loss": 0.03, "burst": 3, "delay": 25}})


@case
def dropout(ctx):
    """The sharer's network goes away for 2 s."""
    s = Share(ctx, relay="a")
    s.show("page", 500)
    time.sleep(3)
    s.rl.set(blackout=2)
    return s.follow(20)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cases", nargs="*")
    ap.add_argument("--magnupd", default=str(run.ROOT / "target/debug/magnupd"))
    ap.add_argument("--chrome", default="/opt/pw-browsers/chromium")
    ap.add_argument("--env", action="append", default=[])
    args = ap.parse_args()
    work = Path(tempfile.mkdtemp(prefix="magnup-ekran-"))
    speech = work / "speech.wav"
    subprocess.run([sys.executable, str(HERE / "speech.py"), str(speech), "60"], check=True, capture_output=True)
    server = run.Server(args.magnupd, "", work, extra_env={"RUST_LOG": "info,magnupd=debug", **dict(e.split("=", 1) for e in args.env)})
    browser = run.Browser(args.chrome, speech, more=["--auto-select-tab-capture-source-by-title=Paylasilan sayfa"], without=["--use-fake-ui-for-media-stream"])  # it would share a made-up screen
    ctx = run.Ctx(args, server, browser, work)
    seen = 0
    try:
        for n in args.cases or CASES:
            print(f"== {n}: {CASES[n].__doc__}", flush=True)
            t0 = time.time()
            try:
                r = CASES[n](ctx)
            except Exception as e:  # noqa: BLE001
                r = {"error": repr(e)[:600]}
            text = (server.dir / "magnupd.log").read_text()[seen:]
            seen += len(text)
            r["_paused"] = text.count("|screen duraklat")
            r["_load"] = round(os.getloadavg()[0], 1)
            r["_took"] = round(time.time() - t0)
            print(json.dumps(r, ensure_ascii=False, indent=1), flush=True)
            ctx.close_pages()
    finally:
        browser.close()
        server.stop()
    print("log:", work)


if __name__ == "__main__":
    main()
