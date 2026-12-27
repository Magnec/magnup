#!/usr/bin/env python3
"""A game table's one address (5.3) in the real web app: the host copies it from the table; a
member who opens it sits at once; someone without an account sees who calls them, logs in and
sits, or comes in as a guest where the host allowed it; in a running game a computer's place is
taken; and in the member list a VIP stands above the others.

    python3 tools/e2e/webui_table.py [--magnupd PATH] [--web app/build/web] [--shots DIR]
"""
import argparse
import json
import re
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run import ROOT, Server  # noqa: E402
from webui import find, labels, login, semantics_on, wait_find  # noqa: E402


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--magnupd", default=str(ROOT / "target/debug/magnupd"))
    a.add_argument("--web", default=str(ROOT / "app/build/web"))
    a.add_argument("--chrome", default="/opt/pw-browsers/chromium")
    a.add_argument("--shots", default=tempfile.mkdtemp(prefix="masa-"))
    a = a.parse_args()
    from playwright.sync_api import sync_playwright

    out = Path(a.shots)
    out.mkdir(parents=True, exist_ok=True)
    srv = Server(a.magnupd, a.web, tempfile.mkdtemp(prefix="webui-masa-"))
    ok = True

    def check(what, cond, more=""):
        nonlocal ok
        ok &= bool(cond)
        print(("  ok   " if cond else "  FAIL ") + what, more if not cond else "", flush=True)

    try:
        toks = srv.accounts(["deniz", "ali", "veli"])
        subprocess.run([a.magnupd, "-c", str(srv.cfg), "user", "set-role", "deniz", "owner"], check=True, capture_output=True)

        def admin(m, p):
            r = urllib.request.Request(srv.base + "/api/admin/guests", json.dumps({"m": m, "p": p}).encode(), {"Content-Type": "application/json", "Authorization": "Bearer " + toks["deniz"]})
            return json.load(urllib.request.urlopen(r, timeout=10))

        settings = admin("get", {})["settings"]
        settings.update({"enabled": True, "links": True, "invites": True, "open": False})
        settings["called"].update({"play": True, "watch": True})
        admin("save", settings)
        with sync_playwright() as pw:
            chrome = Path(a.chrome)
            b = pw.chromium.launch(executable_path=str(chrome) if chrome.is_file() else None, args=["--no-sandbox"])
            errors = []

            def page_of(who, size, mobile=False):
                ctx = b.new_context(viewport={"width": size[0], "height": size[1]}, locale="tr-TR", has_touch=mobile, is_mobile=mobile, permissions=["clipboard-read", "clipboard-write"])
                p = ctx.new_page()
                p.on("pageerror", lambda e: errors.append(f"{who}: {str(e)[:300]}"))
                return p

            def shot(p, n):
                p.screenshot(path=str(out / f"{n}.png"))

            def text(p):
                return " ".join(labels(p))

            def tap(p, *names, s=15):
                el = wait_find(p, list(names), s)
                exact = p.get_by_role("button", name=names[0], exact=True)
                if exact.count():
                    el = exact.last
                if el is None:
                    shot(p, "eksik")
                    raise RuntimeError(f"{names} not found; there: " + " | ".join(labels(p)[:90]))
                try:
                    el.click(timeout=3000)
                except Exception:
                    r = el.bounding_box()
                    p.mouse.click(r["x"] + r["width"] - 30, r["y"] + r["height"] / 2)
                p.wait_for_timeout(700)

            def until(p, t, s=15):
                end = time.time() + s
                while time.time() < end:
                    if t in text(p):
                        return True
                    p.wait_for_timeout(300)
                shot(p, "beklenen-yok")
                return False

            def fill(p, name, val):
                wait_find(p, [name], 60).click()
                p.wait_for_timeout(300)
                p.keyboard.type(val, delay=30)

            def req_of(who):
                p = b.new_context().new_page()
                p.goto(srv.base + "/e2e/client.html")
                p.evaluate("([b,t,n]) => E2E.login(b, t, n)", [srv.base, toks[who], who])
                return lambda m, x: p.evaluate("([m,p]) => E2E.ok(m,p)", [m, x])

            def tour(p):
                skip = p.get_by_role("button", name="Geç", exact=True)
                if skip.count():
                    skip.first.click()
                    p.wait_for_timeout(800)

            deniz, ali, veli = req_of("deniz"), req_of("ali"), req_of("veli")
            for r in (deniz, ali, veli):
                r("channel.join", {"name": "#genel"})
            seats = lambda t: deniz("game.get", {"id": t})["table"]

            # ---- the host's own screen: the address, from the waiting table
            tb = deniz("game.create", {"kind": "okey", "place": ""})["table"]["id"]
            first = deniz("game.link", {"id": tb})["url"]
            m = page_of("deniz", (1280, 820))
            login(m, srv.page_base, "deniz", out, "ev-sahibi")
            m.goto(first)
            semantics_on(m)
            check("the host's own link opens the table", until(m, "Bağlantıyı paylaş", 40), text(m)[:300])
            shot(m, "1-bekleme")
            tap(m, "Bağlantıyı paylaş")
            m.wait_for_timeout(600)
            shot(m, "2-paylas")
            tap(m, "Bağlantıyı kopyala")
            url = m.evaluate("() => navigator.clipboard.readText()")
            check("one address, its key after #", url == first and re.fullmatch(re.escape(srv.base) + r"/table#[A-Za-z0-9_-]{20,}", url), url)

            # ---- a member who is logged in: sits at once
            v = page_of("ali", (1280, 820))
            login(v, srv.page_base, "ali", out, "uye")
            v.goto(url)
            semantics_on(v)
            until(v, "Bağlantıyı paylaş", 40)
            check("a member sits by opening it", seats(tb)["seats"][1] == "ali", str(seats(tb)["seats"]))
            check("the address bar keeps no key", v.url == srv.base + "/", v.url)
            shot(v, "3-uye-oturdu")
            v.reload()
            semantics_on(v)
            v.wait_for_timeout(4000)
            check("a reload does not open it again", "Bağlantıyı paylaş" not in text(v))

            # ---- not logged in, a table for members: who calls, then log in, then the seat
            n = page_of("veli", (390, 844), True)
            n.goto(url)
            semantics_on(n)
            check("who calls, to what", until(n, "Okey masasına çağırıyor", 60) and "giriş yapın" in text(n), text(n)[:300])
            check("no way in as a guest", find(n, ["Misafir olarak gir"]) is None)
            shot(n, "4-giris")
            fill(n, "Kullanıcı adı ya da e-posta", "veli")
            fill(n, "Parola", "parola123")
            n.keyboard.press("Enter")
            until(n, "Masa", 20)
            n.wait_for_timeout(3000)
            check("logged in: seated", seats(tb)["seats"][2] == "veli", str(seats(tb)["seats"]))
            shot(n, "5-giristen-sonra")

            # ---- the host opens it to guests in the same window
            tap(m, "Kapat")
            deniz("game.leave", {"id": tb})
            tb = deniz("game.create", {"kind": "okey", "place": ""})["table"]["id"]
            url = deniz("game.link", {"id": tb})["url"]
            m.goto(url)
            semantics_on(m)
            until(m, "Bağlantıyı paylaş", 40)
            tap(m, "Bağlantıyı paylaş")
            tap(m, "Hesabı olmayanlar misafir olarak otursun")
            check("open to guests, and says there are no points", until(m, "Masa puansızdır") and seats(tb)["guests"] is True, text(m)[-300:])
            shot(m, "6-misafire-acik")
            tap(m, "Kapat")
            g = page_of("misafir", (390, 844), True)
            g.goto(url)
            semantics_on(g)
            fill(g, "Adınız", "Ayşe Yılmaz")
            shot(g, "7-misafir-kapi")
            tap(g, "Gir")
            g.wait_for_timeout(3500)
            check("a guest writes a name and is in the seat", (seats(tb)["seats"][1] or "").startswith("Ayşe_Yılmaz~"), str(seats(tb)["seats"]))
            shot(g, "8-misafir-oturdu")

            # ---- the game is on, computers in the free seats: a member takes one's place
            deniz("game.start", {"id": tb})
            check("two computers", seats(tb)["bots"] == [False, False, True, True], str(seats(tb)["bots"]))
            v.goto(url)
            semantics_on(v)
            v.wait_for_timeout(9000)
            check("in the middle of the game: the computer's place", seats(tb)["seats"][2] == "ali" and seats(tb)["bots"] == [False, False, False, True], str(seats(tb)["seats"]))
            shot(v, "9-oyunda-oturdu")
            shot(m, "10-ev-sahibi-oyunda")

            # ---- the link in a message opens inside the app
            deniz("game.close", {"id": tb})
            tb = deniz("game.create", {"kind": "xox", "place": ""})["table"]["id"]
            deniz("msg.send", {"target": "#genel", "text": "Gelin: " + deniz("game.link", {"id": tb})["url"]})
            v.goto(srv.page_base + "/")
            semantics_on(v)
            v.wait_for_timeout(5000)
            tour(v)
            tap(v, "#genel", "genel")
            v.wait_for_timeout(1500)
            link = v.locator('[role="link"], a').filter(has_text="/table#")
            if link.count():
                link.last.click()
            else:
                shot(v, "baglanti-yok")
            v.wait_for_timeout(3500)
            check("a tap on it in a channel sits down", seats(tb)["seats"][1] == "ali", str(seats(tb)["seats"]))
            shot(v, "11-sohbetten")
            check("no new page for it", len(v.context.pages) == 1)

            # ---- VIP: above the others who are online
            deniz("channel.vip", {"name": "#genel", "user": "veli", "on": True})
            m.goto(srv.page_base + "/")
            semantics_on(m)
            m.wait_for_timeout(5000)
            tour(m)
            tap(m, "#genel", "genel")
            m.wait_for_timeout(1500)
            t = text(m)
            check("a VIP group above the others", "VIP — 1" in t and "Çevrimiçi —" in t and t.index("VIP — 1") < t.index("Çevrimiçi —"), t[-600:])
            shot(m, "12-vip")

            # ---- a closed table's address
            tb = deniz("game.create", {"kind": "xox", "place": ""})["table"]["id"]
            old = deniz("game.link", {"id": tb})
            deniz("game.close", {"id": tb})
            z = page_of("gec", (1000, 760))
            z.goto(old["url"])
            semantics_on(z)
            check("closed: said, with the login form there", until(z, "artık geçerli değil", 60) and find(z, ["Kullanıcı adı ya da e-posta"]) is not None, text(z)[:300])
            shot(z, "13-kapali")
            check("no script errors", not errors, str(errors[:3]))
            b.close()
    finally:
        srv.stop()
    print("OK" if ok else "FAILED", out)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
