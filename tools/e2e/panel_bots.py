#!/usr/bin/env python3
"""The owner renames a bot and a webhook on `/dashboard#bots`, in a real browser: a wrong name
says why and stays open, a right one shows in the list, and the bot's token goes on working.

    python3 tools/e2e/panel_bots.py [--shots DIR]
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


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--magnupd", default=str(ROOT / "target/debug/magnupd"))
    a.add_argument("--chrome", default="/opt/pw-browsers/chromium")
    a.add_argument("--shots", default=tempfile.mkdtemp(prefix="panel-bots-"))
    a = a.parse_args()
    from playwright.sync_api import sync_playwright

    out = Path(a.shots)
    out.mkdir(parents=True, exist_ok=True)
    srv = Server(a.magnupd, None, Path(tempfile.mkdtemp(prefix="panel-botlar-")))
    ok = True

    def check(what, cond, more=""):
        nonlocal ok
        ok &= bool(cond)
        print(("  ok   " if cond else "  FAIL ") + what, more, flush=True)

    try:
        srv.accounts(["sahip"])
        subprocess.run([a.magnupd, "-c", str(srv.cfg), "user", "set-role", "sahip", "owner"], check=True, capture_output=True)
        with sync_playwright() as pw:
            chrome = Path(a.chrome)
            b = pw.chromium.launch(executable_path=str(chrome) if chrome.is_file() else None, args=["--no-sandbox"])
            p = b.new_context(viewport={"width": 1280, "height": 820}, locale="tr-TR").new_page()
            errors = []
            p.on("pageerror", lambda e: errors.append(str(e)[:300]))
            p.goto(srv.base + "/dashboard")
            p.locator("input").first.fill("sahip")
            p.locator("input[type=password]").first.fill("parola123")
            p.keyboard.press("Enter")
            p.wait_for_selector("#side-nav")
            call = lambda path, body: p.evaluate("([p, b]) => api(p, {body: b})", [path, body])
            p.evaluate("() => rpc('channel.join', {name: '#genel'})")
            token = call("/api/admin/bots", {"username": "duyuru", "display_name": "<b>Duyuru</b>", "channels": ["#genel"]})["token"]
            url = call("/api/admin/webhooks", {"username": "github", "channel": "#genel"})["url"]
            p.goto(srv.base + "/dashboard#bots")
            p.wait_for_selector("[data-bname]")
            p.screenshot(path=str(out / "1-liste.png"))
            go = "[role=dialog] [data-ok]"
            p.click("[data-bname]")
            check("its names are there", (p.input_value("#rn-u"), p.input_value("#rn-d")) == ("duyuru", "<b>Duyuru</b>"))
            p.fill("#rn-u", "sahip")
            p.click(go)
            p.wait_for_timeout(500)
            p.screenshot(path=str(out / "2-dolu-ad.png"))
            check("a name in use is said, nothing is lost", p.input_value("#rn-u") == "sahip" and "var" in p.locator("[role=dialog]").inner_text())
            p.fill("#rn-u", "haber-botu")
            p.fill("#rn-d", "Haber Botu")
            p.click(go)
            p.wait_for_selector("b:has-text('Haber Botu')")
            check("the list shows it", "haber-botu" in p.locator("#main").inner_text())
            p.click("[data-hname]")
            p.fill("#rn-d", "GitHub")
            p.click(go)
            p.wait_for_selector("b:has-text('GitHub')")
            p.screenshot(path=str(out / "3-yeni.png"))
            r = urllib.request.urlopen(urllib.request.Request(url, json.dumps({"text": "geldi"}).encode(), {"content-type": "application/json"}))
            check("the webhook's address works", r.status == 200)
            who = p.evaluate("""([u, t]) => new Promise((ok) => { const w = new WebSocket(u); w.onopen = () => { w.send(JSON.stringify({id: 1, m: "hello", p: {protocol: "magnup/1", client: "e2e"}})); w.send(JSON.stringify({id: 2, m: "auth.resume", p: {token: t}})); };
              w.onmessage = (e) => { const f = JSON.parse(e.data); if (f.re === 2) { ok(JSON.stringify(f)); w.close(); } }; })""", [srv.base.replace("http", "ws") + "/ws", token])
            check("the bot's token works, under the new name", '"ok":true' in who and "haber-botu" in who, who[:160])
            p.set_viewport_size({"width": 390, "height": 844})
            p.click("[data-bname]")
            p.wait_for_timeout(300)
            p.screenshot(path=str(out / "4-telefon.png"))
            check("no script errors", not errors, str(errors))
            b.close()
    finally:
        srv.stop()
    print("OK" if ok else "FAILED", out)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
