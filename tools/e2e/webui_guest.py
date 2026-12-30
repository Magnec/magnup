#!/usr/bin/env python3
"""Guests (5.2) in the real web app against a local magnupd: a member calls a guest in from
the channel's menu, lets them in, they write and talk; a reload keeps them inside; a guest
plays at a table; the login screen's button with its puzzle; removing; an account from inside.

    python3 tools/e2e/webui_guest.py [--magnupd PATH] [--web app/build/web] [--shots DIR]
"""
import argparse
import json
import re
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run import ROOT, Server  # noqa: E402
from webui import HOOK, PC_STATS, find, labels, login, semantics_on, wait_find  # noqa: E402


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--magnupd", default=str(ROOT / "target/debug/magnupd"))
    a.add_argument("--web", default=str(ROOT / "app/build/web"))
    a.add_argument("--chrome", default="/opt/pw-browsers/chromium")
    a.add_argument("--shots", default=tempfile.mkdtemp(prefix="misafir-"))
    a = a.parse_args()
    from playwright.sync_api import sync_playwright

    out = Path(a.shots)
    out.mkdir(parents=True, exist_ok=True)
    srv = Server(a.magnupd, a.web, tempfile.mkdtemp(prefix="webui-misafir-"))
    ok = True

    def check(what, cond, more=""):
        nonlocal ok
        ok &= bool(cond)
        print(("  ok   " if cond else "  FAIL ") + what, more if not cond else "", flush=True)

    try:
        import subprocess
        toks = srv.accounts(["deniz", "ali"])
        subprocess.run([a.magnupd, "-c", str(srv.cfg), "user", "set-role", "deniz", "owner"], check=True, capture_output=True)

        def admin(m, p):
            r = urllib.request.Request(srv.base + "/api/admin/guests", json.dumps({"m": m, "p": p}).encode(), {"Content-Type": "application/json", "Authorization": "Bearer " + toks["deniz"]})
            return json.load(urllib.request.urlopen(r, timeout=10))

        settings = admin("get", {})["settings"]
        with sync_playwright() as pw:
            chrome = Path(a.chrome)
            b = pw.chromium.launch(executable_path=str(chrome) if chrome.is_file() else None, args=["--no-sandbox", "--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", "--autoplay-policy=no-user-gesture-required"])
            helper = b.new_context().new_page()
            helper.goto(srv.base + "/e2e/client.html")
            helper.evaluate("([b,t]) => E2E.login(b, t, 'ali')", [srv.base, toks["ali"]])
            req = lambda m, p: helper.evaluate("([m,p]) => E2E.ok(m,p)", [m, p])
            req("channel.join", {"name": "#toplanti"})
            req("channel.join", {"name": "#gizli"})
            req("msg.send", {"target": "#toplanti", "text": "Eski konuşma, misafir görmesin"})

            errors, refused = [], []

            def page_of(who, size, mobile=False):
                ctx = b.new_context(viewport={"width": size[0], "height": size[1]}, locale="tr-TR", has_touch=mobile, is_mobile=mobile, permissions=["microphone", "notifications", "clipboard-read", "clipboard-write"])
                p = ctx.new_page()
                p.add_init_script(HOOK)
                p.on("pageerror", lambda e: errors.append(f"{who}: {str(e)[:300]}"))

                def socket(ws):
                    asked = {}
                    ws.on("framesent", lambda t: isinstance(t, str) and asked.update({json.loads(t).get("id"): json.loads(t).get("m")}))

                    def got(t):
                        f = json.loads(t) if isinstance(t, str) else {}
                        if "re" in f and not f.get("ok", True):
                            refused.append((who, asked.get(f["re"]), (f.get("err") or {}).get("code")))
                    ws.on("framereceived", got)
                p.on("websocket", socket)
                return p

            def shot(p, n):
                p.screenshot(path=str(out / f"{n}.png"))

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
                except Exception:  # its own label lies over it (a switch in a list tile)
                    r = el.bounding_box()
                    p.mouse.click(r["x"] + r["width"] - 30, r["y"] + r["height"] / 2)
                p.wait_for_timeout(700)

            def text(p):
                return " ".join(labels(p))

            def until(p, t, s=12):
                end = time.time() + s
                while time.time() < end:
                    if t in text(p):
                        return True
                    p.wait_for_timeout(300)
                shot(p, "beklenen-yok")
                return False

            def write(p, t):
                p.locator('[aria-label*="kanalına yaz"], textarea').last.click()
                p.wait_for_timeout(200)
                p.keyboard.type(t)
                p.wait_for_timeout(200)
                tap(p, "Gönder")

            def enter(p, url, name, wait=True):
                p.goto(url)
                semantics_on(p)
                el = wait_find(p, ["Adınız"], 60)
                if el is None:
                    shot(p, "ad-yok")
                    raise RuntimeError("no name field: " + " | ".join(labels(p)[:60]))
                el.click()
                p.keyboard.type(name)
                p.wait_for_timeout(200)

            # ---- the member's app calls a guest in
            m = page_of("deniz", (1360, 860))
            settings.update({"enabled": True, "links": True, "invites": True, "open": False})
            settings["called"].update({"play": True, "watch": True, "voice": True, "speak": True, "files": True})
            check("the panel turns it on", admin("save", settings).get("settings", {}).get("enabled") is True)
            login(m, srv.page_base, "deniz", out, "uye")
            m.wait_for_timeout(1500)
            if find(m, ["Parolamı unuttum"]) is not None:  # a key lost while the page was still settling
                m.locator("input").last.fill("parola123")
                m.keyboard.press("Enter")
                m.wait_for_timeout(3000)
            skip = m.get_by_role("button", name="Geç", exact=True)  # the tour
            if skip.count():
                skip.first.click()
            own = b.new_context().new_page()
            own.goto(srv.base + "/e2e/client.html")
            own.evaluate("([b,t]) => E2E.login(b, t, 'deniz')", [srv.base, toks["deniz"]])
            dreq = lambda mm, p: own.evaluate("([m,p]) => E2E.ok(m,p)", [mm, p])
            dreq("channel.join", {"name": "#toplanti"})
            m.wait_for_timeout(1000)
            tap(m, "#toplanti", "toplanti")
            tap(m, "Daha fazla")
            tap(m, "Misafir çağır")
            m.wait_for_timeout(700)
            tap(m, "Girmeden önce bana sorulsun")
            shot(m, "1-cagir")
            tap(m, "Bağlantı oluştur")
            m.wait_for_timeout(800)
            shot(m, "2-hazir")
            tap(m, "Kopyala")
            url = m.evaluate("() => navigator.clipboard.readText()")
            check("a link with its key after #", re.fullmatch(re.escape(srv.base) + r"/guest#[A-Za-z0-9_-]{20,}", url), url)
            tap(m, "Kapat")

            # ---- the guest, on a phone
            g = page_of("misafir", (390, 844), True)
            enter(g, url, "Ayşe Yılmaz")
            check("the address bar keeps no key", g.url == srv.base + "/", g.url)
            check("who calls and where", "#toplanti" in text(g) and "deniz" in text(g), text(g)[:300])
            shot(g, "3-kapi")
            tap(g, "Gir")
            check("waits at the door", until(g, "Kapıdasınız"))
            g.reload()
            semantics_on(g)
            check("a reload at the door keeps the place", until(g, "Kapıdasınız", 40), text(g)[:300])
            check("the member hears it", until(m, "Ayşe Yılmaz kapıda bekliyor"))
            shot(m, "4-kapida")
            tap(m, "İçeri al")
            check("comes in by itself", until(g, "toplanti kanalına yaz") or until(g, "hoş geldin", 2), text(g)[:400])
            write(g, "Merhaba, ben geldim")
            check("the member reads it, marked as a guest", until(m, "Merhaba, ben geldim") and "Misafir" in text(m))
            write(m, "Hoş geldiniz")
            check("and the guest the answer", until(g, "Hoş geldiniz"))
            shot(g, "5-icerde")
            shot(m, "6-uye")
            t = text(g)
            check("nothing from before, no other channel", "Eski konuşma" not in t and "gizli" not in t, t[:300])
            g.reload()
            semantics_on(g)
            check("a reload keeps them inside", until(g, "Hoş geldiniz", 40), text(g)[:300])
            shot(g, "7-yenileme")

            # ---- a voice room: called there, the guest is heard and hears
            req("channel.join", {"name": "#ses", "kind": "voice"})
            dreq("channel.join", {"name": "#ses"})
            admin("save", {**settings, "approve": False})
            settings["approve"] = False
            helper.evaluate("([r, o]) => E2E.join(r, o)", ["#ses", {}])
            vl = dreq("guest.link.create", {"kind": "link", "channel": "#ses"})
            g1 = page_of("sesli", (1200, 800))
            enter(g1, vl["url"], "Mert")
            tap(g1, "Gir")
            tap(g1, "Sese katıl", "Katıl")
            g1.wait_for_timeout(6000)
            shot(g1, "8-ses")
            st = g1.evaluate(PC_STATS)
            heard = [r for x in st["pcs"] if x["state"] == "connected" for r in x["audio_in"] if (r["packets"] or 0) > 50]
            check("the guest hears the room", heard, str(st)[:400])
            check("with no way to a member's menu", find(g1, ["Özel mesaj"]) is None)
            g1.context.close()

            # ---- removed, and told why
            who = admin("get", {})["inside"]
            check("the panel sees them", "Ayşe Yılmaz" in [x["name"] for x in who], str(who)[:300])
            dreq("guest.remove", {"id": next(x["id"] for x in who if x["name"] == "Ayşe Yılmaz")})
            check("removed: the page says so", until(g, "Misafirliğiniz sonlandırıldı"), text(g)[:300])
            shot(g, "9-cikarildi")

            # ---- a game table
            tb = dreq("game.create", {"kind": "xox", "place": "", "guests": True})["table"]["id"]
            inv = dreq("guest.link.create", {"kind": "invite", "table": tb, "name": "Can"})
            g2 = page_of("oyuncu", (1200, 800))
            g2.goto(inv["url"])
            semantics_on(g2)
            wait_find(g2, ["Adınız"], 60)
            shot(g2, "10-masa-kapi")
            tap(g2, "Gir")
            tap(g2, "Otur")
            g2.wait_for_timeout(2500)
            shot(g2, "11-masa")
            view = dreq("game.get", {"id": tb})["table"]
            check("sat down; it starts, without points", view["status"] == "playing" and view["guests"] is True and not view["ratings"] and view["elo"] == [None, None], str(view)[-500:])
            own2 = b.new_context(locale="tr-TR").new_page()
            own2.goto(inv["url"])
            semantics_on(own2)
            check("an invitation works once", until(own2, "yeni bir bağlantı isteyin", 40), text(own2)[:300])
            shot(own2, "12-kullanilmis")
            own2.context.close()

            # ---- the button on the login screen, and an account from inside
            settings.update({"open": True, "open_channels": [c["id"] for c in admin("get", {})["channels"] if c["name"] == "#gizli"], "open_games": ["xox"], "open_slow": 0})
            settings["open_can"].update({"write": True, "play": True, "watch": True, "tables": True})
            r = admin("save", settings)
            check("the button is on", "guest_button" in json.load(urllib.request.urlopen(srv.base + "/api/info"))["features"], str(r)[:300])
            g3 = page_of("dugme", (1200, 800))
            g3.goto(srv.base + "/")
            semantics_on(g3)
            tap(g3, "Misafir olarak gir", s=60)
            wait_find(g3, ["Adınız"], 20).click()
            admin("save", {**settings, "open_can": {**settings["open_can"], "home": True, "shop": True, "people": False}, "read_channels": [c["id"] for c in admin("get", {})["channels"] if c["name"] == "#toplanti"]})
            g3.keyboard.type("Selin")
            shot(g3, "13-dugme")
            tap(g3, "Gir")
            check("in by the button", until(g3, "gizli", 20) and find(g3, ["Oyun masaları"]) is not None, text(g3)[:400])
            t = text(g3)
            check("starts at home: where to write, a game to join", "#gizli kanalına yaz" in t and "Bir oyuna otur" in t, t[:600])
            check("what an account opens", "Hesap açınca açılır" in t and "ses" in t, t[:600])
            shot(g3, "13b-ana-sayfa")
            tap(g3, "#toplanti", "toplanti")
            check("a channel to read, from its beginning, with nothing to write in", until(g3, "Eski konuşma, misafir görmesin") and g3.locator('[aria-label*="kanalına yaz"], textarea').count() == 0, text(g3)[:500])
            shot(g3, "13c-okur")
            tap(g3, "#gizli", "gizli")
            write(g3, "Düğmeyle geldim")
            shot(g3, "14-dugmeyle")
            tap(g3, "Oyun masaları")
            g3.wait_for_timeout(800)
            shot(g3, "15-masalar")
            tap(g3, "Hesap aç")
            for name, val in [("Kullanıcı adı", "selin"), ("E-posta", "selin@e2e.test"), ("Parola", "parola123")]:
                wait_find(g3, [name], 5).click()
                g3.wait_for_timeout(300)
                g3.keyboard.type(val, delay=30)
            tap(g3, "Kayıt ol")
            g3.wait_for_timeout(1000)
            shot(g3, "16-kod")
            check("the code is asked for", "doğrula" in text(g3).lower(), text(g3)[:300])

            code = re.findall(r"\b(\d{6})\b", re.sub(r"\x1b\[[0-9;]*m", "", (srv.dir / "magnupd.log").read_text()).split("selin@e2e.test")[-1])
            wait_find(g3, ["Kod"], 5).click()
            g3.wait_for_timeout(300)
            g3.keyboard.type(code[0] if code else "000000", delay=30)
            tap(g3, "Doğrula")
            check("the page is a member's now (their tour opens)", until(g3, "Geç", 20) and find(g3, ["Çık"]) is None, text(g3)[:300])
            shot(g3, "17-uye-oldu")
            said = [x["from"] for x in dreq("msg.history", {"target": "#gizli"})["messages"] if x["text"] == "Düğmeyle geldim"] if dreq("channel.join", {"name": "#gizli"}) is not None else []
            check("what they wrote is the account's", said == ["selin"], str(said))

            check("no script errors", not errors, str(errors[:3]))
            theirs = [r for r in refused if r[0] in ("misafir", "oyuncu", "dugme", "sesli") and r[1] not in ("auth.resume",)]
            check("the app asks for nothing a guest may not have", not theirs, str(theirs[:12]))
            b.close()
    finally:
        srv.stop()
    print("OK" if ok else "FAILED", out)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
