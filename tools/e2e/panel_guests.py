#!/usr/bin/env python3
"""The panel's Guests page (`/dashboard` → Misafirler, 5.2) in a real browser: turning it on,
what guests may do, the button's channels, someone at the door, removing, closing.

    python3 tools/e2e/panel_guests.py [--magnupd PATH] [--shots DIR]
"""
import argparse
import json
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run import ROOT, Server  # noqa: E402

# A guest's page, without the app: comes in with a key and keeps what it hears.
GUEST = """([u, key, name]) => new Promise((ok) => { const w = new WebSocket(u); const g = {seen: [], w}; window.guests = [...(window.guests || []), g];
  w.onopen = () => { w.send(JSON.stringify({id: 1, m: "hello", p: {protocol: "magnup/1", client: "e2e"}})); w.send(JSON.stringify({id: 2, m: "auth.guest", p: {key, name, rules: true}})); };
  w.onmessage = (e) => { const f = JSON.parse(e.data); g.seen.push(f.ev || "re" + f.re); if (f.ev === "guest.admitted") w.send(JSON.stringify({id: 3, m: "auth.resume", p: {token: g.token}})); if (f.re === 2) { g.token = f.r?.token; ok(f); } }; })"""

# One request of the owner's, as their app would send it.
CALL = """([u, m, p]) => new Promise((ok) => { const w = new WebSocket(u); w.onopen = () => { w.send(JSON.stringify({id: 1, m: "hello", p: {protocol: "magnup/1", client: "e2e"}})); w.send(JSON.stringify({id: 2, m: "auth.resume", p: {token: localStorage.getItem("magnup.panel")}})); w.send(JSON.stringify({id: 3, m, p})); };
  w.onmessage = (e) => { const f = JSON.parse(e.data); if (f.re === 3) { ok(f.r); w.close(); } }; })"""


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--magnupd", default=str(ROOT / "target/debug/magnupd"))
    a.add_argument("--chrome", default="/opt/pw-browsers/chromium")
    a.add_argument("--shots", default=tempfile.mkdtemp(prefix="panel-misafir-"))
    a = a.parse_args()
    from playwright.sync_api import sync_playwright

    out = Path(a.shots)
    out.mkdir(parents=True, exist_ok=True)
    srv = Server(a.magnupd, None, Path(tempfile.mkdtemp(prefix="panel-misafir-s-")))
    ok = True

    def check(what, cond, more=""):
        nonlocal ok
        ok &= bool(cond)
        print(("  ok   " if cond else "  FAIL ") + what, more, flush=True)

    try:
        srv.accounts(["sahip"])
        subprocess.run([a.magnupd, "-c", str(srv.cfg), "user", "set-role", "sahip", "owner"], check=True, capture_output=True)
        feats = lambda: json.load(urllib.request.urlopen(srv.base + "/api/info", timeout=5))["features"]
        with sync_playwright() as pw:
            chrome = Path(a.chrome)
            b = pw.chromium.launch(executable_path=str(chrome) if chrome.is_file() else None, args=["--no-sandbox"])
            p = b.new_context(viewport={"width": 1280, "height": 900}, locale="tr-TR").new_page()
            errors = []
            p.on("pageerror", lambda e: errors.append(str(e)[:300]))
            p.goto(srv.base + "/dashboard")
            p.locator("input").first.fill("sahip")
            p.locator("input[type=password]").first.fill("parola123")
            p.keyboard.press("Enter")
            p.wait_for_selector("#side-nav")
            for ch in ["#genel", "#salon", "#duyurular"]:
                p.evaluate("n => rpc('channel.join', {name: n})", ch)
            p.evaluate("() => rpc('role.create', {name: 'Karşılama'})")
            sw = lambda sel: p.locator(sel).evaluate("e => e.click()")
            p.goto(srv.base + "/dashboard#guests")
            p.wait_for_selector("[data-flag=enabled]")
            p.screenshot(path=str(out / "1-kapali.png"))
            check("off at first", "guests" not in feats() and not p.is_checked("[data-flag=enabled]"))
            tab = lambda k: (p.click(f"[data-gutab={k}]"), p.wait_for_selector(f"[data-gutab={k}][aria-selected=true]"))
            sw("[data-flag=enabled]")
            # What they see: a level sets the switches, a switch leaves the level, the preview follows.
            p.wait_for_selector("[data-level=mid][aria-checked=true]")
            phone = lambda: p.inner_text("#gu-phone")
            check("starts balanced: a home, no names", p.is_checked("[data-can='called.home']") and not p.is_checked("[data-can='called.people']") and "Ayşe" not in phone(), phone())
            p.click("[data-level=low]")
            check("narrow: only their place", not p.is_checked("[data-can='called.home']") and p.is_disabled("[data-can='called.people']") and "Yaklaşan" not in phone(), phone())
            p.keyboard.press("ArrowRight")
            p.keyboard.press("ArrowRight")
            check("by keyboard to wide: names too", p.locator("[data-level=high][aria-checked=true]").count() == 1 and "Ayşe" in phone(), phone())
            sw("[data-can='called.people']")
            check("a switch makes it custom", p.locator("[data-level=own][aria-checked=true]").count() == 1 and "Ayşe" not in phone())
            sw("[data-can='called.people']")
            check("and back", p.locator("[data-level=high][aria-checked=true]").count() == 1)
            p.click("[data-pick=read_channels]:has-text('genel')")
            p.click("[data-pick=read_channels]:has-text('duyurular')")
            p.click("[data-pick=read_channels]:has-text('genel')")
            check("a channel to read is in the preview", "duyurular" in phone(), phone())
            p.screenshot(path=str(out / "2-duzeyler.png"), full_page=True)
            p.click("[data-gucol=open_can]")
            check("the button has its own level", p.locator("[data-level=mid][aria-checked=true]").count() == 1 and not p.is_checked("[data-can='open_can.speak']"))
            p.click("[data-pick=open_games]:has-text('Tavla')")
            p.click("[data-gucol=called]")
            tab("ways")
            sw("[data-flag=open]")
            check("nothing happens before Save", "guests" not in feats())
            tab("see")
            p.click("[data-gucol=open_can]")
            p.click("[data-pick=open_games]:has-text('Tavla')")
            p.click("[data-gucol=called]")
            tab("ways")
            p.click("#gu-save")
            p.wait_for_timeout(400)
            check("a button to nowhere is refused, with a reason", "kanal ya da oyun" in p.inner_text("#gu-err"), p.inner_text("#gu-err"))
            p.click("[data-pick=open_channels]:has-text('salon')")
            p.click("[data-pick=roles]:has-text('Karşılama')")
            tab("see")
            p.click("[data-gucol=open_can]")
            p.click("[data-pick=open_games]:has-text('Tavla')")
            p.click("[data-gucol=called]")
            sw("[data-can='called.voice']")
            check("without the room, no speaking", p.is_disabled("[data-can='called.speak']") and not p.is_checked("[data-can='called.speak']"))
            sw("[data-can='called.voice']")
            tab("ways")
            p.fill("[data-num=hours]", "9999")
            p.wait_for_timeout(100)
            check("limits are said while typing", "720" in p.inner_text("#gu-err"))
            p.fill("[data-num=hours]", "48")
            p.screenshot(path=str(out / "2-ayarlar.png"), full_page=True)
            p.click("#gu-save")
            p.wait_for_selector("#gu-save[disabled]")
            f = feats()
            check("on, with the button", "guests" in f and "guest_button" in f, str([x for x in f if x.startswith("guest")]))
            s = p.evaluate("() => guApi('get')")["settings"]
            check("kept as chosen", s["hours"] == 48 and s["open_games"] == ["tavla"] and len(s["open_channels"]) == 1 and len(s["roles"]) == 1 and len(s["read_channels"]) == 1 and s["called"]["people"] is True and s["called"]["history"] is False, json.dumps(s)[:160])
            # Someone at the door.
            link = p.evaluate(CALL, [srv.base.replace("http", "ws") + "/ws", "guest.link.create", {"kind": "link", "channel": "#genel"}])
            r = p.evaluate(GUEST, [srv.base.replace("http", "ws") + "/ws", link["url"].split("#")[1], "Deniz <b>K"])
            check("a name is not markup", r["ok"] is False)
            r = p.evaluate(GUEST, [srv.base.replace("http", "ws") + "/ws", link["url"].split("#")[1], "Deniz Kaya"])
            check("waits at the door", r["r"].get("waiting") is True)
            p.wait_for_selector("[data-gutab=in] .n.warn", timeout=15000)
            tab("in")
            p.wait_for_selector("[data-gin]")
            p.screenshot(path=str(out / "3-kapida.png"))
            p.click("[data-gin]")
            p.wait_for_selector("[data-gban]")
            check("let in", "ready" in p.evaluate("() => guests.at(-1).seen") or p.wait_for_timeout(500) or "ready" in p.evaluate("() => guests.at(-1).seen"))
            p.wait_for_function("() => !document.querySelector('#gu-people').innerText.includes('bağlı değil')")
            p.evaluate("() => scrollTo(0, 0)")
            p.screenshot(path=str(out / "4-iceride.png"))
            p.set_viewport_size({"width": 390, "height": 844})
            p.wait_for_timeout(300)
            for k in ("in", "links", "ways", "see"):
                tab(k)
                wide = p.evaluate("() => document.documentElement.scrollWidth - innerWidth")
                cut = p.evaluate("() => [...document.querySelectorAll('#main .btn, #main .chip, #main .gu-level')].filter(b => { const r = b.getBoundingClientRect(); return r.width && (r.right > innerWidth || r.left < 0); }).map(b => b.textContent)")
                check(f"fits a phone, buttons too: {k}", wide <= 0 and not cut, f"{wide} {cut}")
                p.screenshot(path=str(out / f"5-telefon-{k}.png"), full_page=True)
            p.set_viewport_size({"width": 1280, "height": 900})
            p.click("#gu-close")
            p.click("[role=dialog] [data-ok]")
            p.wait_for_function("() => !document.querySelector('[role=dialog]') && !document.querySelector('[data-flag=enabled]').checked")
            check("closed: they are out and it is off", "guests" not in feats() and "guest.ended" in p.evaluate("() => guests.at(-1).seen"))
            p.goto(srv.base + "/dashboard#audit")
            p.wait_for_timeout(700)
            check("the log says so in words", "misafir girişini kapattı" in p.inner_text("#main"))
            check("no script errors", not errors, str(errors))
            b.close()
    finally:
        srv.stop()
    print("OK" if ok else "FAILED", out)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
