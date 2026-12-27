#!/usr/bin/env python3
"""5.3 in the panel, in a real browser: the owner looks at the three mail designs and picks one,
an account is edited (a name in use is said, a right one shows), an administrator who is not the
owner cannot touch addresses, and someone with encryption keeps their name.

    python3 tools/e2e/panel_mail_users.py [--shots DIR]
"""
import argparse
import sqlite3
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run import ROOT, Server  # noqa: E402


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--magnupd", default=str(ROOT / "target/debug/magnupd"))
    a.add_argument("--chrome", default="/opt/pw-browsers/chromium")
    a.add_argument("--shots", default=tempfile.mkdtemp(prefix="panel-mail-"))
    a = a.parse_args()
    from playwright.sync_api import sync_playwright

    out = Path(a.shots)
    out.mkdir(parents=True, exist_ok=True)
    srv = Server(a.magnupd, None, Path(tempfile.mkdtemp(prefix="panel-mail-veri-")))
    ok = True

    def check(what, cond, more=""):
        nonlocal ok
        ok &= bool(cond)
        print(("  ok   " if cond else "  FAIL ") + what, more, flush=True)

    try:
        srv.accounts(["sahip", "ayse", "cem", "ece"])
        for who, role in [("sahip", "owner"), ("ayse", "admin")]:
            subprocess.run([a.magnupd, "-c", str(srv.cfg), "user", "set-role", who, role], check=True, capture_output=True)
        db = next(Path(srv.cfg).parent.rglob("magnup.db"), None) or next(Path(srv.cfg).parent.rglob("*.db"))
        with sqlite3.connect(db, timeout=10) as c:
            c.execute("UPDATE users SET e2ee_key = 'QUJD' WHERE uname = 'ece'")
        with sync_playwright() as pw:
            chrome = Path(a.chrome)
            b = pw.chromium.launch(executable_path=str(chrome) if chrome.is_file() else None, args=["--no-sandbox"])
            errors, asked = [], []

            def panel(who, **kw):
                p = b.new_context(viewport={"width": 1280, "height": 900}, locale="tr-TR", **kw).new_page()
                p.on("pageerror", lambda e: errors.append(str(e)[:300]))
                p.on("request", lambda r: asked.append(r.url))
                p.goto(srv.base + "/dashboard")
                p.locator("input").first.fill(who)
                p.locator("input[type=password]").first.fill("parola123")
                p.keyboard.press("Enter")
                p.wait_for_selector("#side-nav")
                return p

            p = panel("sahip")
            # -- the designs
            p.goto(srv.base + "/dashboard#mail")
            p.wait_for_selector("#ml-card")
            frame = p.frame_locator("#ml-view")
            frame.locator("text=482917").first.wait_for()
            check("three designs, the first in use, its button off", p.locator(".ml-o").count() == 3 and p.is_disabled("#ml-save"))
            for d in ["peek", "night", "chat"]:
                p.click(f"[data-d={d}]")
                for k, word in [("verify", "482917"), ("reset", "730264"), ("guest", "Ayşe"), ("changed", "deniz34")]:
                    p.click(f"[data-seg=ml-k] [data-v={k}]")
                    frame.locator(f"text={word} >> visible=true").first.wait_for()
                    for w in ["wide", "phone"]:
                        p.click(f"[data-seg=ml-w] [data-v={w}]")
                        p.wait_for_timeout(250)
                        wide = p.locator("#ml-view").bounding_box()["width"]
                        p.locator("#ml-view").screenshot(path=str(out / f"mail-{d}-{k}-{w}.png"))
                        if w == "phone":
                            check(f"{d}/{k}: phone width", wide <= 375 + 1)
            p.click("[data-seg=ml-w] [data-v=wide]")
            check("nothing is fetched from elsewhere", all(u.startswith((srv.base, "data:", "blob:", "about:")) for u in asked), str([u for u in asked if not u.startswith((srv.base, "data:", "blob:", "about:"))][:3]))
            p.click("[data-d=night]")
            p.click("#ml-save")
            p.wait_for_selector("[data-d=night] .chip:visible")
            check("only the chosen one says it is in use", p.locator(".ml-o .chip:visible").count() == 1)
            check("the choice is kept", p.evaluate("() => api('/api/admin/mail')")["look"]["design"] == "night" and p.is_disabled("#ml-save"))
            p.locator("#ml-card").screenshot(path=str(out / "tasarim-karti.png"))

            # -- an account
            ids = {u["username"]: u["id"] for u in p.evaluate("() => api('/api/admin/users')")["users"]}
            go = "[role=dialog] [data-ok]"

            def edit(q, who):
                q.goto(srv.base + "/dashboard#users")
                q.wait_for_selector("#u-box")
                q.evaluate("id => userDrawer(id)", ids[who])
                q.click("[data-a=edit]")
                q.wait_for_selector("#ue-name")

            edit(p, "cem")
            check("nothing touched: nothing to save", p.is_disabled(go) and p.input_value("#ue-name") == "cem")
            p.fill("#ue-name", "ayse")
            p.fill("#ue-about", "Kahve <b>sever</b>")
            p.click(go)
            p.wait_for_function("() => document.querySelector('[data-err]').textContent")
            p.screenshot(path=str(out / "duzenle-dolu-ad.png"))
            check("a name in use is said, nothing is lost", p.input_value("#ue-about") == "Kahve <b>sever</b>")
            p.fill("#ue-name", "cemal")
            p.fill("#ue-disp", "Cem Yılmaz")
            p.fill("#ue-mail", "cemal@test.dev")
            p.screenshot(path=str(out / "duzenle.png"))
            p.click(go)
            p.wait_for_selector("#dr-t:has-text('cemal')")
            text = p.locator(".dr-b").inner_text()
            check("the drawer shows them", all(x in text for x in ["Cem Yılmaz", "cemal@test.dev", "Kahve <b>sever</b>"]))
            check("and the log says what changed, the address in part", "cem → cemal" in text and "hesabı düzenledi" in text and text.count("cemal@test.dev") == 1)
            p.locator(".dr-b h3").last.scroll_into_view_if_needed()
            p.screenshot(path=str(out / "cekmece.png"))
            edit(p, "ece")
            p.wait_for_timeout(300)
            check("encryption: the name stays", p.is_disabled("#ue-name") and "şifreleme" in p.locator("[role=dialog]").last.inner_text())
            p.screenshot(path=str(out / "duzenle-sifreli.png"))

            q = panel("ayse")
            edit(q, "cem")
            check("an administrator: the address is the owner's to change", q.is_disabled("#ue-mail") and not q.is_disabled("#ue-name"))
            q.keyboard.press("Escape")
            q.evaluate("id => userDrawer(id)", ids["sahip"])
            q.wait_for_selector("#dr-t:has-text('sahip')")
            check("and the owner's account is not theirs", q.locator("[data-a=edit]").count() == 0)
            q.goto(srv.base + "/dashboard#mail")
            q.wait_for_selector("#ml-card")
            q.click("[data-d=chat]")
            check("but the design they may choose", not q.is_disabled("#ml-save"))

            m = panel("sahip", device_scale_factor=2)
            m.set_viewport_size({"width": 390, "height": 844})
            m.goto(srv.base + "/dashboard#mail")
            m.wait_for_selector("#ml-card")
            m.locator("#ml-card").scroll_into_view_if_needed()
            m.wait_for_timeout(600)
            check("no sideways scroll on a phone", m.evaluate("() => document.documentElement.scrollWidth <= innerWidth"))
            m.screenshot(path=str(out / "telefon-mail.png"))
            m.goto(srv.base + "/dashboard#users")
            m.wait_for_selector("#u-box")
            m.evaluate("id => userDrawer(id)", ids["cem"])
            m.click("[data-a=edit]")
            m.wait_for_timeout(400)
            m.screenshot(path=str(out / "telefon-duzenle.png"))
            check("no script errors", not errors, str(errors[:3]))
            b.close()
    finally:
        srv.stop()
    print("shots:", out)
    print("PASSED" if ok else "FAILED")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
