#!/usr/bin/env python3
"""The site widget's calls (K3e) in real Chrome through a local magnupd: an agent and a site's
visitor hear and see each other, the visitor asks and is called, and the call survives a broken
socket.

    python3 tools/e2e/widget_call.py [--shots DIR]
"""
import argparse
import http.server
import json
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run import ROOT, Server  # noqa: E402

FAKE = ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", "--autoplay-policy=no-user-gesture-required", "--no-sandbox"]


def site(base, key):
    """The business's own site, on another origin."""
    page = f'<!doctype html><meta charset="utf-8"><title>Dükkan</title><body style="background:#eef"><h1>Dükkan</h1><script src="{base}/support/widget.js" data-key="{key}" async></script>'.encode()

    class H(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.send_header("content-type", "text/html; charset=utf-8")
            self.end_headers()
            self.wfile.write(page)

        def log_message(self, *a):
            pass

    s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=s.serve_forever, daemon=True).start()
    return s


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--magnupd", default=str(ROOT / "target/debug/magnupd"))
    a.add_argument("--chrome", default="/opt/pw-browsers/chromium")
    a.add_argument("--shots")
    a = a.parse_args()
    from playwright.sync_api import sync_playwright

    srv = Server(a.magnupd, None, tempfile.mkdtemp(prefix="widget-"), extra_cfg="[support]\nenabled = true\n")
    ok = True

    def check(what, cond, more=""):
        nonlocal ok
        ok &= bool(cond)
        print(("  ok   " if cond else "  FAIL ") + what, more, flush=True)

    try:
        tok = srv.accounts(["deniz"])["deniz"]
        with sync_playwright() as pw:
            chrome = Path(a.chrome)
            b = pw.chromium.launch(executable_path=str(chrome) if chrome.is_file() else None, args=FAKE)
            agent = b.new_context(permissions=["microphone", "camera"]).new_page()
            agent.goto(srv.base + "/e2e/client.html")
            agent.evaluate("([b,t]) => E2E.login(b, t, 'deniz')", [srv.base, tok])
            req = lambda m, p: agent.evaluate("([m,p]) => E2E.ok(m,p)", [m, p])
            ws = req("support.ws.create", {"name": "Dükkan"})["workspace"]["id"]
            probe = site(srv.base, "x" * 24)
            port = probe.server_address[1]
            probe.shutdown()
            probe.server_close()
            inbox = req("support.inbox.create", {"ws": ws, "kind": "widget", "name": "Dükkan", "config": {"origins": [f"http://127.0.0.1:{port}"], "calls": True, "greeting": "Merhaba!"}})
            key = req("support.inbox.list", {"ws": ws})["inboxes"][0]["config"]["key"]
            http.server.ThreadingHTTPServer.allow_reuse_address = True
            handler = site(srv.base, key)
            port2 = handler.server_address[1]
            req("support.inbox.update", {"ws": ws, "inbox": inbox["id"], "config": {"origins": [f"http://127.0.0.1:{port2}"], "calls": True, "greeting": "Merhaba!"}})

            ctx = b.new_context(permissions=["microphone", "camera"], locale="tr-TR", viewport={"width": 420, "height": 720})
            v = ctx.new_page()
            errors = []
            v.on("pageerror", lambda e: errors.append(str(e)))
            # The widget's Shadow DOM is closed: opened here only so that the test sees in.
            v.add_init_script(
                """const s = Element.prototype.attachShadow; Element.prototype.attachShadow = function (o) { return (window.__root = s.call(this, {...o, mode: 'open'})); };
                const P = window.RTCPeerConnection; window.__pcs = []; window.RTCPeerConnection = function (...a) { const p = new P(...a); window.__pcs.push(p); return p; };
                const W = window.WebSocket; window.__ws = []; window.WebSocket = function (...a) { const w = new W(...a); window.__ws.push(w); return w; };"""
            )
            v.goto(f"http://127.0.0.1:{port2}/")
            shot = lambda n: a.shots and v.screenshot(path=f"{a.shots}/{n}.png")
            q = lambda s: v.locator(s)

            def until(f, s=15):
                end = time.time() + s
                while time.time() < end:
                    if f():
                        return True
                    v.wait_for_timeout(150)
                return False

            q(".btn").click()
            check("the call buttons are there", until(lambda: q('[aria-label="Sesli görüşme iste"]').is_visible()))
            q('[aria-label="Sesli görüşme iste"]').click()
            check("asked to write first", until(lambda: "Önce bir mesaj" in q(".list").inner_text()))
            q(".form textarea").fill("Merhaba, bir sorum var")
            q(".form button[type=submit]").click()
            until(lambda: q(".me").count() == 1)
            conv = req("support.conv.list", {"ws": ws, "status": "open"})["conversations"][0]["id"]

            # The agent calls.
            c = req("call.start", {"ws": ws, "conversation": conv, "video": True})
            check("it rings on the site", until(lambda: "sizi arıyor" in q(".call").inner_text()))
            shot("1-ringing")
            agent.evaluate("([r]) => E2E.join(r, {})", [c["room"]])
            q(".call .yes").last.click()
            check("connected", until(lambda: "0:0" in q(".call").inner_text()), q(".call").inner_text().replace("\n", " · "))
            agent.evaluate("() => E2E.cameraOn()")
            check("the agent's picture is on the site", until(lambda: v.evaluate("() => { const x = __root.querySelector('.pic video'); return x && x.videoWidth > 0 && getComputedStyle(x).display !== 'none'; }")))
            v.wait_for_timeout(2500)
            shot("2-call")
            level = "async (k) => { const p = __pcs[__pcs.length - 1]; let e = 0, f = 0; (await p.getStats()).forEach(s => { if (s.type === 'inbound-rtp' && s.kind === 'audio') e += s.totalAudioEnergy || 0; if (s.type === 'inbound-rtp' && s.kind === 'video') f += s.framesDecoded || 0; }); return [e, f]; }"
            e, f = v.evaluate(level, 0)
            check("the visitor hears and sees", e > 0 and f > 10, f"energy {e:.4f}, frames {f}")
            agent.wait_for_timeout(1200)
            st = agent.evaluate("() => E2E.stats().slice(-1)[0]")
            text = json.dumps(st)
            inbound = agent.evaluate("async () => { let e = 0, f = 0; (await E2E.st.pc.getStats()).forEach(s => { if (s.type === 'inbound-rtp' && s.kind === 'audio') e += s.totalAudioEnergy || 0; if (s.type === 'inbound-rtp' && s.kind === 'video') f += s.framesDecoded || 0; }); return [e, f]; }")
            check("the agent hears and sees", inbound[0] > 0 and inbound[1] > 10, f"energy {inbound[0]:.4f}, frames {inbound[1]}")
            check("no username on the site", "deniz" not in v.evaluate("() => __pcs[__pcs.length-1].remoteDescription.sdp"))

            # Mute and camera.
            q(".call .row button").nth(0).click()
            check("the agent sees the mute", until(lambda: agent.evaluate("() => { const e = E2E.st.events.filter(e => e.ev === 'voice.state').slice(-1)[0]; return e.d.participants.some(p => p.user.startsWith('visitor~') && p.muted && p.camera); }")))
            q(".call .row button").nth(1).click()
            until(lambda: agent.evaluate("() => { const e = E2E.st.events.filter(e => e.ev === 'voice.state').slice(-1)[0]; return e.d.participants.some(p => p.user.startsWith('visitor~') && !p.camera); }"))
            q(".call .row button").nth(1).click()
            check("camera off and on again", until(lambda: agent.evaluate("() => { const e = E2E.st.events.filter(e => e.ev === 'voice.state').slice(-1)[0]; return e.d.participants.some(p => p.user.startsWith('visitor~') && p.camera); }")))

            # The socket breaks.
            v.evaluate("() => __ws[__ws.length - 1].close()")
            v.wait_for_timeout(3000)
            before = v.evaluate(level, 0)
            v.wait_for_timeout(16000)
            after = v.evaluate(level, 0)
            check("a broken socket does not end it", q(".call").is_visible() and after[1] > before[1] + 30, f"frames {before[1]} → {after[1]}")
            q(".call .no").click()
            check("hung up", until(lambda: agent.evaluate("() => E2E.st.events.some(e => e.ev === 'call.state' && e.d.state === 'ended')")))
            check("nothing stays open", v.evaluate("() => __pcs.every(p => p.connectionState === 'closed')"))

            # The visitor asks.
            agent.evaluate("() => { E2E.st.events.length = 0; return E2E.leave().catch(() => 0); }")
            q('[aria-label="Sesli görüşme iste"]').click()
            check("the agent hears of it", until(lambda: agent.evaluate("() => E2E.st.events.some(e => e.ev === 'support.call.asked' && !e.d.over)")))
            shot("3-waiting")
            c = req("call.start", {"ws": ws, "conversation": conv, "video": False})
            agent.evaluate("([r]) => E2E.join(r, {})", [c["room"]])
            check("on at once", until(lambda: "0:0" in q(".call").inner_text()))
            req("call.end", {"id": c["id"]})
            check("the agent hangs up", until(lambda: not q(".call").is_visible()))
            shot("4-after")
            agent.close()
            v.wait_for_timeout(500)
            q('[aria-label="Sesli görüşme iste"]').click()
            check("nobody is here", until(lambda: "kimse yok" in q(".list").inner_text()))
            check("no script errors", not errors, str(errors))
            b.close()
    finally:
        srv.stop()
    print("OK" if ok else "FAILED")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
