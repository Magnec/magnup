#!/usr/bin/env python3
"""The support page of the real web app against a local magnupd: a visitor writes with a photo,
the agent finds the conversation by its words, sends a file and a note back, looks at the
customer's record, and resolves with the keyboard. The team is asked in a channel (5.1).

    python3 tools/e2e/webui_support.py [--web app/build/web] [--shots DIR]
"""
import argparse
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run import ROOT, Server  # noqa: E402
from webui import find, labels, login, wait_find  # noqa: E402
from widget_chat import OPEN, Site, png  # noqa: E402


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--magnupd", default=str(ROOT / "target/debug/magnupd"))
    a.add_argument("--web", default=str(ROOT / "app/build/web"))
    a.add_argument("--chrome", default="/opt/pw-browsers/chromium")
    a.add_argument("--shots", default=tempfile.mkdtemp(prefix="destek-"))
    a = a.parse_args()
    from playwright.sync_api import sync_playwright

    out = Path(a.shots)
    out.mkdir(parents=True, exist_ok=True)
    srv = Server(a.magnupd, a.web, tempfile.mkdtemp(prefix="webui-destek-"), extra_cfg="[support]\nenabled = true\n")
    ok = True

    def check(what, cond, more=""):
        nonlocal ok
        ok &= bool(cond)
        print(("  ok   " if cond else "  FAIL ") + what, more, flush=True)

    try:
        toks = srv.accounts(["deniz", "ali"])
        tok = toks["deniz"]
        site = Site()
        site.base = srv.base
        with sync_playwright() as pw:
            chrome = Path(a.chrome)
            b = pw.chromium.launch(executable_path=str(chrome) if chrome.is_file() else None, args=["--no-sandbox"])
            helper = b.new_context().new_page()
            helper.goto(srv.base + "/e2e/client.html")
            helper.evaluate("([b,t]) => E2E.login(b, t, 'deniz')", [srv.base, tok])
            req = lambda m, p: helper.evaluate("([m,p]) => E2E.ok(m,p)", [m, p])
            # Ali works in the storeroom: in the chat, not in Support.
            req("channel.join", {"name": "#depo"})
            ali = b.new_context().new_page()
            ali.goto(srv.base + "/e2e/client.html")
            ali.evaluate("([b,t]) => E2E.login(b, t, 'ali')", [srv.base, toks["ali"]])
            areq = lambda m, p: ali.evaluate("([m,p]) => E2E.ok(m,p)", [m, p])
            areq("channel.join", {"name": "#depo"})
            ws = req("support.ws.create", {"name": "Dükkan"})["workspace"]["id"]
            origin = f"http://127.0.0.1:{site.port}"
            req("support.inbox.create", {"ws": ws, "kind": "widget", "name": "Site", "config": {"origins": [origin], "greeting": "Merhaba!"}})
            site.key = req("support.inbox.list", {"ws": ws})["inboxes"][0]["config"]["key"]

            def visit(text, photo=False):
                v = b.new_context(locale="tr-TR", viewport={"width": 420, "height": 720}).new_page()
                v.add_init_script(OPEN)
                v.goto(origin + "/")
                v.locator(".btn").click()
                v.wait_for_timeout(600)
                if photo:
                    v.locator("input[type=file]").set_input_files([{"name": "bozuk.png", "mimeType": "image/png", "buffer": png()}])
                    v.wait_for_timeout(600)
                v.locator(".form textarea").fill(text)
                v.locator(".form button[type=submit]").click()
                v.wait_for_timeout(600)
                return v

            v = visit("Lambanın camı kırık geldi", photo=True)
            other = visit("Çalışma saatleriniz nedir?")
            other.context.close()

            ctx = b.new_context(viewport={"width": 1360, "height": 860}, locale="tr-TR", permissions=["notifications"])
            page = ctx.new_page()
            errors, failed = [], []
            page.on("pageerror", lambda e: errors.append(str(e)[:300]))
            page.on("response", lambda r: failed.append((r.status, r.url)) if r.status >= 400 else None)
            login(page, srv.page_base, "deniz", out, "destek")
            shot = lambda n: page.screenshot(path=str(out / f"{n}.png"))

            def tap(*names, s=15):
                el = wait_find(page, list(names), s)
                if el is None:
                    shot("eksik")
                    raise RuntimeError(f"{names} not found; there: " + " | ".join(labels(page)[:90]))
                el.click()
                page.wait_for_timeout(700)

            tap("Geç")
            tap("Destek")
            tap("Tümü")
            page.keyboard.press("/")
            page.wait_for_timeout(500)
            page.keyboard.type("kırık")
            page.wait_for_timeout(1500)
            shot("1-arama")
            there = " ".join(labels(page))
            check("a word finds the conversation", "Lambanın camı" in there and "Çalışma saatleriniz" not in there)
            tap("Lambanın camı kırık geldi")
            page.wait_for_timeout(1500)
            shot("2-konusma")
            check("no picture fails to load", not [f for f in failed if "/support/files/" in f[1]], str(failed[:3]))

            with page.expect_file_chooser(timeout=10000) as fc:
                tap("Dosya ekle")
            fc.value.set_files([{"name": "yedek parça.pdf", "mimeType": "application/pdf", "buffer": b"%PDF-1.4 " + b"x" * 4000}])
            page.wait_for_timeout(1500)
            shot("3-dosya")
            box = page.locator("textarea, input").last
            box.click()
            page.keyboard.type("Yenisini gönderiyoruz")
            page.wait_for_timeout(300)
            dots = v.evaluate("() => __root.querySelector('.dots').classList.contains('on')")
            check("the visitor sees the agent typing", dots)
            page.keyboard.press("Control+Enter")
            v.wait_for_timeout(1500)
            said = v.locator(".list").inner_text()
            check("the answer and its file arrive", "Yenisini gönderiyoruz" in said and "yedek parça.pdf" in said, said[-160:])
            conv = next(c for c in req("support.conv.list", {"ws": ws})["conversations"] if "kırık" in c["last"]["text"] or "Yenisini" in c["last"]["text"])
            files = [f["name"] for m in req("support.conv.messages", {"ws": ws, "conversation": conv["id"]})["messages"] for f in m["files"]]
            check("both files are kept", files == ["bozuk.png", "yedek parça.pdf"], str(files))
            v.wait_for_timeout(500)
            shot("4-yanit")

            # The team is asked in a chat channel, with the customer's photo; the answer comes back.
            tap("Ekibe sor")
            page.wait_for_timeout(600)
            page.keyboard.type("Bu lambadan var mı?")
            tap("bozuk.png")
            shot("5-ekibe-sor")
            tap("Sor")
            page.wait_for_timeout(1500)
            q = areq("msg.history", {"target": "#depo"})["messages"][-1]
            check("the question is in the channel, with the photo", (q["from"], q["text"], [f["name"] for f in q["attachments"]]) == ("deniz", "Bu lambadan var mı?", ["bozuk.png"]), str(q)[:200])
            areq("msg.send", {"target": "#depo", "text": "Rafta 3 tane var", "thread": q["id"]})
            page.wait_for_timeout(1500)
            shot("6-ekip-yaniti")
            there = " ".join(labels(page))
            check("the answer is a note in the conversation", "Rafta 3 tane var" in there and "#depo yanıtı" in there)
            check("the customer sees none of it", "Rafta" not in v.locator(".list").inner_text() and "lambadan" not in v.locator(".list").inner_text())
            tap("Kanalda aç")
            page.wait_for_timeout(2000)
            shot("7-kanal")
            check("its channel opens, saying where answers go", "iç not olarak kaydedilir" in " ".join(labels(page)))
            tap("Konuşmayı aç")
            page.wait_for_timeout(1500)
            shot("8-geri")
            check("and back, without the thread beside it", "#depo yanıtı" in " ".join(labels(page)) and "Dizide yanıtla" not in " ".join(labels(page)) and find(page, ["Dizide yanıtla"]) is None)
            page.locator("textarea, input").last.click()

            # The keyboard: out of the box, resolve.
            page.keyboard.press("Escape")
            page.wait_for_timeout(300)
            page.keyboard.press("e")
            page.wait_for_timeout(1200)
            now = req("support.conv.get", {"ws": ws, "conversation": conv["id"]})["conversation"]["status"]
            check("E resolves", now == "resolved", now)

            tap("Aramayı kapat")
            tap("Liste işlemleri")
            tap("Müşteriler")
            page.wait_for_timeout(1000)
            shot("9-musteriler")
            check("no script errors", not errors, str(errors[:3]))
            b.close()
    finally:
        srv.stop()
    print("OK" if ok else "FAILED", out)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
