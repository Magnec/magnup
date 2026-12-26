#!/usr/bin/env python3
"""The owner turns the support centre and bridges on and off in the panel (`/dashboard` →
Destek), in a real browser. The server starts again by itself, as under systemd; magnup-omni
connects once it is on, and customers' conversations outlive an "off".

    python3 tools/e2e/panel_support.py [--shots DIR] [--omni PATH]
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run import ROOT, Server, free_port  # noqa: E402

TOKEN = "deneme-jetonu-yeterince-uzun-0123456789"


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--magnupd", default=str(ROOT / "target/debug/magnupd"))
    a.add_argument("--omni", default=str(ROOT / "target/debug/magnup-omni"))
    a.add_argument("--chrome", default="/opt/pw-browsers/chromium")
    a.add_argument("--shots", default=tempfile.mkdtemp(prefix="panel-"))
    a = a.parse_args()
    from playwright.sync_api import sync_playwright

    out = Path(a.shots)
    out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="panel-destek-"))
    # What systemd's Restart=always does.
    keep = work / "magnupd-surekli"
    keep.write_text(f'#!/bin/bash\n[[ "$*" == *serve* ]] || exec "{a.magnupd}" "$@"\ntrap \'kill $P; exit 0\' TERM\nwhile :; do "{a.magnupd}" "$@" & P=$!; wait $P; sleep 0.5; done\n')
    keep.chmod(0o755)
    port = free_port()
    srv = Server(str(keep), None, work, extra_cfg=f'[support]\nenabled = false\nomni_listen = "127.0.0.1:{port}"\nomni_token = "{TOKEN}"\n[bridges]\nnetworks = []\n')
    (work / "token").write_text(TOKEN)
    omni = subprocess.Popen([a.omni, "--magnupd", f"http://127.0.0.1:{port}", "--token-file", str(work / "token")], stdout=open(work / "omni.log", "w"), stderr=subprocess.STDOUT, env=dict(os.environ, RUST_LOG="info"))
    ok = True

    def check(what, cond, more=""):
        nonlocal ok
        ok &= bool(cond)
        print(("  ok   " if cond else "  FAIL ") + what, more, flush=True)

    try:
        srv.accounts(["sahip"])
        subprocess.run([str(keep), "-c", str(srv.cfg), "user", "set-role", "sahip", "owner"], check=True, capture_output=True)
        info = lambda: json.load(urllib.request.urlopen(srv.base + "/api/info", timeout=5))["features"]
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
            p.goto(srv.base + "/dashboard#support")
            p.wait_for_selector("#sp-turn")
            p.screenshot(path=str(out / "1-kapali.png"))
            check("off, as in the file", "support" not in info())
            p.click("#sp-turn")
            p.wait_for_timeout(300)
            p.screenshot(path=str(out / "2-onay.png"))
            p.click("[role=dialog] [data-ok]")
            p.wait_for_selector("text=Çalışma alanları", timeout=30000)
            check("on, after a restart", "support" in info())
            for _ in range(60):
                p.reload()
                p.wait_for_selector("text=Çalışma alanları")
                if p.locator("text=Çalışıyor").count():
                    break
                time.sleep(1)
            check("magnup-omni is connected", p.locator("text=Çalışıyor").count() == 1)
            p.screenshot(path=str(out / "3-acik.png"))

            p.click("#sp-set")
            p.wait_for_selector("#sp-who")
            p.select_option("#sp-who", "everyone")
            net = lambda n: p.locator(f"label.sw:has([data-net={n}])").click()
            net("matrix")
            net("telegram")
            p.fill("#sp-id", "12")
            p.fill("#sp-hash", "kisa")
            p.screenshot(path=str(out / "4-ayarlar.png"))
            go = "[role=dialog] [data-ok]"
            p.click(go)
            p.wait_for_timeout(500)
            check("a wrong Telegram key is said, nothing is saved", p.locator("#sp-who").count() == 1 and "32 karakter" in p.locator("body").inner_text())
            p.fill("#sp-hash", "0123456789abcdef0123456789abcdef")
            p.click(go)
            p.wait_for_selector("text=Doğrulanmış herkes", timeout=30000)
            t = p.locator("#main").inner_text()
            check("the choices are there", "Telegram, Matrix" in t, t[:200].replace("\n", " | "))
            check("the key is never read back", "0123456789abcdef" not in p.evaluate("async () => JSON.stringify(await api('/api/admin/support'))"))
            check("bridges are on for the apps", "bridges" in info())

            p.locator("label.sw:has(#sp-turn)").click()
            p.wait_for_timeout(300)
            p.click("[role=dialog] [data-ok]")
            p.wait_for_selector("text=Destek merkezi kapalı", timeout=30000)
            check("off again; bridges stay", "support" not in info() and "bridges" in info())
            p.set_viewport_size({"width": 390, "height": 844})
            p.click("#sp-set")
            p.wait_for_selector("#sp-who")
            p.wait_for_timeout(300)
            p.screenshot(path=str(out / "5-telefon.png"))
            check("no script errors", not errors, str(errors))
            b.close()
    finally:
        omni.terminate()
        srv.stop()
    print("OK" if ok else "FAILED", out)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
