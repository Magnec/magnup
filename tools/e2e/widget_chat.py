#!/usr/bin/env python3
"""The site widget's chat in a real browser through a local magnupd: photos and files both ways,
typing and seen marks, a customer the site signed in, and a forged identity.

    python3 tools/e2e/widget_chat.py [--shots DIR]
"""
import argparse
import base64
import hashlib
import hmac
import http.server
import json
import struct
import sys
import tempfile
import threading
import time
import urllib.request
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run import ROOT, Server  # noqa: E402

OPEN = "const s = Element.prototype.attachShadow; Element.prototype.attachShadow = function (o) { return (window.__root = s.call(this, {...o, mode: 'open'})); };"


def png(w=320, h=200):
    row = b"\0" + b"".join(bytes((40 + x * 200 // w, 90, 180)) for x in range(w))
    part = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(row * h)) + part(b"IEND", b"")


class Site:
    """The business's own site; `identity` is written into the page, as its server would."""

    def __init__(self):
        me = self
        me.base = me.key = ""
        me.identity = None

        class H(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                ident = f"<script>window.magnupIdentity = {json.dumps(me.identity)};</script>" if me.identity else ""
                page = f'<!doctype html><meta charset="utf-8"><title>Dükkan</title><body style="background:#eef"><h1>Dükkan</h1>{ident}<script src="{me.base}/support/widget.js" data-key="{me.key}" async></script>'
                self.send_response(200)
                self.send_header("content-type", "text/html; charset=utf-8")
                self.end_headers()
                self.wfile.write(page.encode())

            def log_message(self, *a):
                pass

        s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
        me.port = s.server_address[1]
        threading.Thread(target=s.serve_forever, daemon=True).start()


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
        site = Site()
        site.base = srv.base
        with sync_playwright() as pw:
            chrome = Path(a.chrome)
            b = pw.chromium.launch(executable_path=str(chrome) if chrome.is_file() else None, args=["--no-sandbox"])
            agent = b.new_context().new_page()
            agent.goto(srv.base + "/e2e/client.html")
            agent.evaluate("([b,t]) => E2E.login(b, t, 'deniz')", [srv.base, tok])
            req = lambda m, p: agent.evaluate("([m,p]) => E2E.ok(m,p)", [m, p])
            told = lambda ev: agent.evaluate("(n) => E2E.st.events.filter(e => e.ev === n).map(e => e.d)", ev)
            ws = req("support.ws.create", {"name": "Dükkan"})["workspace"]["id"]
            origin = f"http://127.0.0.1:{site.port}"
            inbox = req("support.inbox.create", {"ws": ws, "kind": "widget", "name": "Dükkan", "config": {"origins": [origin], "greeting": "Merhaba!"}})["id"]
            site.key = req("support.inbox.list", {"ws": ws})["inboxes"][0]["config"]["key"]
            secret = req("support.identity.new", {"ws": ws, "inbox": inbox})["secret"]

            def visit():
                ctx = b.new_context(locale="tr-TR", viewport={"width": 420, "height": 720})
                v = ctx.new_page()
                v.errors, v.said = [], []
                v.on("pageerror", lambda e: v.errors.append(str(e)))
                v.on("console", lambda m: v.said.append(m.text))
                v.add_init_script(OPEN)
                v.goto(origin + "/")
                return v

            def until(v, f, s=10):
                end = time.time() + s
                while time.time() < end:
                    if f():
                        return True
                    v.wait_for_timeout(120)
                return False

            shot = lambda v, n: a.shots and v.screenshot(path=f"{a.shots}/{n}.png")
            v = visit()
            q = v.locator
            q(".btn").click()
            until(v, lambda: q(".agent").count() == 1)
            files = q("input[type=file]")
            files.set_input_files([{"name": "virus.exe", "mimeType": "application/octet-stream", "buffer": b"MZ"}])
            check("a program is refused, in words", until(v, lambda: "Bu tür dosyalar" in q(".list").inner_text()))
            files.set_input_files([{"name": "ürün resmi.png", "mimeType": "image/png", "buffer": png()}, {"name": "fatura.pdf", "mimeType": "application/pdf", "buffer": b"%PDF-1.4 " + b"x" * 5000}])
            check("two files wait in the tray", until(v, lambda: q(".files span").count() == 2))
            shot(v, "chat-1-tray")
            q(".form textarea").fill("Bu üründen istiyorum")
            q(".form button[type=submit]").click()
            check("the photo is shown", until(v, lambda: q(".me img").count() == 1 and v.evaluate("() => __root.querySelector('.me img').naturalWidth === 320")))
            check("the file is a link", "fatura.pdf" in q(".me").inner_text())
            check("the tray is empty again", q(".files span").count() == 0)
            conv = req("support.conv.list", {"ws": ws})["conversations"][0]["id"]
            m = req("support.conv.messages", {"ws": ws, "conversation": conv})["messages"][0]
            check("the agent has both", [f["name"] for f in m["files"]] == ["ürün resmi.png", "fatura.pdf"])

            # Marks.
            req("support.conv.typing", {"ws": ws, "conversation": conv})
            check("the visitor sees typing", until(v, lambda: "yazıyor" in q(".dots").inner_text()))
            req("support.conv.read", {"ws": ws, "conversation": conv})
            check("and that it was seen", until(v, lambda: q(".mark").count() == 1 and q(".mark").inner_text() == "Görüldü"))
            shot(v, "chat-2-seen")
            q(".form textarea").press_sequentially("bir de")
            check("the agent sees typing", until(v, lambda: any(e["user"] is None for e in told("support.typing"))))

            # An agent's file, and that it was read.
            r = urllib.request.Request(f"{srv.base}/api/support/files/{ws}", data=png(200, 120), headers={"Authorization": f"Bearer {tok}", "X-Filename": "katalog.png", "Content-Type": "image/png"})
            f = json.load(urllib.request.urlopen(r))["file"]["id"]
            sent = req("support.msg.send", {"ws": ws, "conversation": conv, "kind": "reply", "text": "Buyurun", "files": [f]})["message"]["id"]
            check("the agent's photo arrives", until(v, lambda: q(".agent img").count() == 1 and v.evaluate("() => __root.querySelector('.agent img').naturalWidth === 200")))
            check("typing stops with the answer", not v.evaluate("() => __root.querySelector('.dots').classList.contains('on')"))
            check("the agent learns it was read", until(v, lambda: any(e["message"] == sent for e in told("support.conv.seen"))))
            shot(v, "chat-3-answer")
            v.reload()
            q(".btn").click()
            check("after a reload it is all there", until(v, lambda: q(".me img").count() == 1 and q(".agent img").count() == 1))
            check("no script errors", not v.errors, str(v.errors))
            v.context.close()

            # Signed in on the site: known on every device.
            exp = int(time.time()) + 3600
            who = {"id": "77", "email": "ayse@example.com", "name": "Ayşe Kaya", "exp": exp}
            who["hash"] = hmac.new(secret.encode(), f"77\nayse@example.com\nAyşe Kaya\n{exp}".encode(), hashlib.sha256).hexdigest()
            site.identity = who
            v = visit()
            v.locator(".btn").click()
            v.locator(".form textarea").fill("Siparişim nerede?")
            v.locator(".form button[type=submit]").click()
            until(v, lambda: v.locator(".me").count() == 1)
            k = [c["contact"] for c in req("support.conv.list", {"ws": ws})["conversations"] if c["contact"]["name"] == "Ayşe Kaya"]
            check("the agent sees who it is, vouched for", len(k) == 1 and k[0]["verified"] is True and k[0]["email"] == "ayse@example.com", str(k))
            v.context.close()
            v = visit()
            v.locator(".btn").click()
            check("another device has the conversation", until(v, lambda: "Siparişim nerede?" in v.locator(".list").inner_text()))
            v.context.close()
            site.identity = {**who, "id": "1"}
            v = visit()
            v.locator(".btn").click()
            check("a forged one is not believed", until(v, lambda: any("magnupIdentity" in s for s in v.said)) and "Siparişim" not in v.locator(".list").inner_text())
            v.context.close()

            # Before the first message: the form, help topics, the logo.
            site.identity = None
            req("support.article.save", {"ws": ws, "title": "Kargo ne zaman gelir?", "text": "1–3 iş günü içinde.\nTakip numarası SMS ile gelir.", "enabled": True})
            logo = "data:image/png;base64," + base64.b64encode(png(64, 64)).decode()
            req("support.inbox.update", {"ws": ws, "inbox": inbox, "config": {"form": "required", "articles": True, "logo": logo}})
            v = visit()
            q = v.locator
            q(".btn").click()
            until(v, lambda: q(".card").count() == 1)
            check("a required form comes first", q(".card").count() == 1 and not q(".form").is_visible())
            check("the logo is shown", until(v, lambda: v.evaluate("() => __root.querySelector('.logo').naturalWidth === 64")))
            shot(v, "chat-4-form")
            q(".card input").nth(1).fill("ece@")
            q(".card .go").click()
            check("a wrong address is said", "denetleyin" in q(".card .bad").inner_text())
            q('.head [aria-label="Yardım konuları"]').click()
            check("help topics open", until(v, lambda: q(".topic").count() == 1))
            q(".card input[type=search]").fill("kargom")
            until(v, lambda: q(".topic").count() == 1, 2)
            q(".topic").click()
            check("a topic is read in place", "iş günü" in q(".card .text").inner_text())
            shot(v, "chat-5-topic")
            q('.head [aria-label="Yardım konuları"]').click()
            q(".card input").nth(0).fill("Ece Kaya")
            q(".card input").nth(1).fill("ece@example.com")
            q(".card .go").click()
            q(".form textarea").fill("Merhaba")
            q(".form button[type=submit]").click()
            check("then the message goes", until(v, lambda: q(".me").count() == 1))
            k = req("support.contact.list", {"ws": ws, "q": "ece@example.com"})["contacts"]
            check("and the agent knows who it is", len(k) == 1 and k[0]["name"] == "Ece Kaya" and k[0]["verified"] is False)
            check("no script errors there either", not v.errors, str(v.errors))
            b.close()
    finally:
        srv.stop()
    print("OK" if ok else "FAILED")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
