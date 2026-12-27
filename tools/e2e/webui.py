"""The real Flutter web app in the call flow (run.py's webui_call scenario).

A test client (client.js) calls a person who is logged in to the real web app. The web
app must ring with an Answer button (screenshots at phone width 390 and desktop width),
the button is clicked, and the call must connect with sound both ways; then decline and
caller-cancel are checked the same way.

The web app's own RTCPeerConnection is watched through an init script, so the test can
read its getStats (is the caller's audio actually played out?).
"""
import time
from pathlib import Path

HOOK = """
(() => {
  const Orig = window.RTCPeerConnection;
  if (!Orig || window.__pcs) return;
  window.__pcs = [];
  const Wrapped = function (...a) { const pc = new Orig(...a); window.__pcs.push(pc); return pc; };
  Wrapped.prototype = Orig.prototype;
  Object.setPrototypeOf(Wrapped, Orig);
  window.RTCPeerConnection = Wrapped;
  window.__media = [];
  const desc = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, 'srcObject');
  Object.defineProperty(HTMLMediaElement.prototype, 'srcObject', {
    set(v) { window.__media.push({tag: this.tagName, tracks: v ? v.getTracks().map(t => t.kind) : []}); desc.set.call(this, v); },
    get() { return desc.get.call(this); },
  });
})();
"""

PC_STATS = """
async () => {
  const out = [];
  for (const pc of (window.__pcs || [])) {
    if (pc.connectionState === 'closed') continue;
    const rep = await pc.getStats();
    const row = {state: pc.connectionState, audio_in: []};
    rep.forEach(s => {
      if (s.type === 'inbound-rtp' && s.kind === 'audio')
        row.audio_in.push({packets: s.packetsReceived, samples: s.totalSamplesReceived, concealed: s.concealedSamples, level: s.audioLevel});
    });
    out.push(row);
  }
  return {pcs: out, media: window.__media || [], audioEls: document.querySelectorAll('audio').length};
}
"""


def semantics_on(page):
    # Flutter web draws on a canvas; its accessibility tree (flt-semantics) is what a
    # test can click. It is switched on by the hidden placeholder button.
    for _ in range(60):
        n = page.evaluate("() => document.querySelectorAll('flt-semantics-placeholder').length")
        if n:
            page.evaluate("() => document.querySelector('flt-semantics-placeholder').click()")
            time.sleep(1)
            return True
        if page.evaluate("() => document.querySelectorAll('flt-semantics').length"):
            return True
        time.sleep(0.5)
    return False


def labels(page):
    return page.evaluate(
        """() => [...document.querySelectorAll('flt-semantics, [role]')].map(e => (e.getAttribute('aria-label') || e.innerText || '').trim()).filter(x => x).slice(0, 400)"""
    )


def find(page, texts):
    for t in texts:
        loc = page.locator(f'[aria-label="{t}"]')
        if loc.count():
            return loc.first
        loc = page.locator(f'flt-semantics[aria-label*="{t}"], [role="button"][aria-label*="{t}"], input[aria-label*="{t}"]')
        if loc.count():
            return loc.first
        loc = page.get_by_role("button", name=t)
        if loc.count():
            return loc.first
        loc = page.get_by_text(t, exact=False)
        if loc.count():
            return loc.first
    return None


def wait_find(page, texts, timeout=20):
    end = time.time() + timeout
    while time.time() < end:
        el = find(page, texts)
        if el is not None:
            return el
        time.sleep(0.5)
    return None


def login(page, base, name, out, tag):
    page.goto(base + "/")
    page.wait_for_load_state("networkidle", timeout=90000)
    semantics_on(page)
    user = wait_find(page, ["Kullanıcı adı ya da e-posta", "Username or email"], 60)
    if user is None:
        page.screenshot(path=str(out / f"{tag}-login-missing.png"))
        raise RuntimeError("login form not found; labels: " + "; ".join(labels(page)[:40]))
    # A field takes a moment to take the keyboard after a click: typed at once, the first
    # letter would be lost.
    user.click()
    time.sleep(0.3)
    page.keyboard.type(name, delay=20)
    pw = find(page, ["Parola", "Password"])
    if pw is not None:
        pw.click()
    else:
        page.keyboard.press("Tab")
    time.sleep(0.3)
    page.keyboard.type("parola123", delay=20)
    page.keyboard.press("Enter")
    # Logged in once the login form is gone.
    for _ in range(60):
        if find(page, ["Kullanıcı adı ya da e-posta", "Username or email"]) is None:
            break
        time.sleep(0.5)
    time.sleep(3)
    page.screenshot(path=str(out / f"{tag}-after-login.png"))


ANSWER = ["Yanıtla", "Answer"]
ANSWER_VIDEO = ["Görüntülü yanıtla", "Answer with video"]
DECLINE = ["Reddet", "Decline"]


def run_webui(ctx):
    from run import Client  # noqa: PLC0415

    out = Path(ctx.out) / "webui"
    out.mkdir(parents=True, exist_ok=True)
    res = {"screens": str(out)}
    for width, height, mobile, tag in ((390, 844, True, "phone"), (1280, 800, False, "desktop")):
        ctx.n += 1
        caller, callee = f"arayan{ctx.n}", f"aranan{ctx.n}"
        toks = ctx.server.accounts([caller, callee])
        bctx = ctx.browser.browser.new_context(
            viewport={"width": width, "height": height},
            device_scale_factor=2 if mobile else 1,
            is_mobile=mobile,
            has_touch=mobile,
            locale="tr-TR",
            permissions=["microphone", "camera", "notifications"],
            ignore_https_errors=True,
        )
        bctx.add_init_script(HOOK)
        page = bctx.new_page()
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)[:300]))
        r = {}
        try:
            login(page, ctx.server.page_base, callee, out, tag)
            a = Client(ctx.browser, ctx.server, caller, toks[caller])
            for kind in ("voice", "video", "decline", "cancel"):
                video = kind == "video"
                call = a.ok("call.start", {"user": callee, "video": video})
                if kind != "cancel" or True:
                    a.join(call["room"], camera=video)
                btn = wait_find(page, ANSWER, 20)
                shot = out / f"{tag}-{kind}-ringing.png"
                page.screenshot(path=str(shot))
                step = {"ringing_shot": shot.name, "answer_button": btn is not None}
                if btn is not None:
                    box = btn.bounding_box()
                    step["answer_box"] = box
                    step["answer_on_screen"] = bool(box and box["x"] >= 0 and box["y"] >= 0 and box["x"] + box["width"] <= width and box["y"] + box["height"] <= height)
                if kind in ("voice", "video") and btn is not None:
                    btn.click()
                    try:
                        st = a.wait_event("call.state", 15000, "(d) => d.state === 'active'")
                        step["active"] = st.get("state") == "active"
                    except Exception as e:  # noqa: BLE001
                        step["active"] = False
                        step["active_err"] = str(e)[:200]
                    step["caller_hears"] = a.wait_tracks([f"{callee}|audio"], 15)
                    time.sleep(6)
                    page.screenshot(path=str(out / f"{tag}-{kind}-in-call.png"))
                    rows = a.take_stats()
                    from run import audio_metrics  # noqa: PLC0415

                    step["caller_hears_callee"] = audio_metrics(rows[-6:], f"{callee}|audio") if rows else None
                    step["webapp_pc"] = page.evaluate(PC_STATS)
                    time.sleep(2)
                    step["webapp_pc_later"] = page.evaluate(PC_STATS)
                    a.ok("call.end", {"id": call["id"]})
                    a.leave()
                elif kind == "decline":
                    d = wait_find(page, DECLINE, 5)
                    step["decline_button"] = d is not None
                    if d is not None:
                        d.click()
                        try:
                            st = a.wait_event("call.state", 10000, "(d) => d.state === 'ended'")
                            step["ended_reason"] = st.get("reason")
                        except Exception as e:  # noqa: BLE001
                            step["ended_reason"] = "timeout " + str(e)[:100]
                    a.leave()
                elif kind == "cancel":
                    a.ok("call.end", {"id": call["id"]})
                    a.leave()
                    time.sleep(2)
                    step["ringing_gone_after_cancel"] = find(page, ANSWER) is None
                    page.screenshot(path=str(out / f"{tag}-cancel-after.png"))
                r[kind] = step
                a.st_reset = a.js("() => { E2E.st.events = []; E2E.st.remote = {}; E2E.st.lines = {}; E2E.st.sentLayers = ''; }")
                time.sleep(3)
        except Exception as e:  # noqa: BLE001
            import traceback

            r["error"] = repr(e)[:500]
            r["trace"] = traceback.format_exc()[-1500:]
            try:
                page.screenshot(path=str(out / f"{tag}-error.png"))
            except Exception:
                pass
        r["page_errors"] = errors[:10]
        res[tag] = r
        bctx.close()
    return res
