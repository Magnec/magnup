#!/usr/bin/env python3
"""docs/SIPARIS-ENTEGRASYONU.md's sample, as it is in the document, against a real server: a
member with a WhatsApp-like number gets their orders on the customer's card and in a private
note, once; a stranger gets nothing; a wrong signature is refused.

    python3 tools/e2e/order_sample.py
"""
import hashlib
import hmac
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

import websocket

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run import ROOT, Server, free_port  # noqa: E402


def main():
    work = Path(tempfile.mkdtemp(prefix="siparis-"))
    doc = (ROOT / "docs/SIPARIS-ENTEGRASYONU.md").read_text()
    (work / "siparis.js").write_text(re.search(r"```js\n(// siparis\.js\n.*?)```", doc, re.S).group(1))
    srv = Server(str(ROOT / "target/debug/magnupd"), None, work, extra_cfg="[support]\nenabled = true\n[bots]\nallow_private_hosts = true\n")
    shop, ok = None, True

    def check(what, cond, more=""):
        nonlocal ok
        ok &= bool(cond)
        print(("  ok   " if cond else "  FAIL ") + what, "" if cond else more, flush=True)

    try:
        token = srv.accounts(["sahip"])["sahip"]
        ws = websocket.create_connection(srv.base.replace("http", "ws") + "/ws", timeout=10)
        n = 0

        def call(m, p):
            nonlocal n
            n += 1
            ws.send(json.dumps({"id": n, "m": m, "p": p}))
            while True:
                f = json.loads(ws.recv())
                if f.get("re") == n:
                    assert f["ok"], f
                    return f["r"]

        call("hello", {"protocol": "magnup/1"})
        call("auth.resume", {"token": token})
        w = call("support.ws.create", {"name": "Mağaza"})["workspace"]["id"]
        inbox = call("support.inbox.create", {"ws": w, "kind": "api", "name": "Uygulama"})["id"]
        call("support.ws.update", {"ws": w, "settings": {"fields": [{"key": k, "label": k, "for": "contact", "type": "text"} for k in ("son_siparis", "siparis_durumu", "kargo_takip", "beden")]}})
        key = call("support.key.create", {"ws": w, "name": "Mağaza", "access": "write"})["token"]
        port = free_port()
        hook = call("support.webhook.create", {"ws": w, "url": f"http://127.0.0.1:{port}/magnup", "events": ["conversation.created"]})
        shop = subprocess.Popen(["node", str(work / "siparis.js")], env=dict(os.environ, MAGNUP_URL=srv.base, MAGNUP_KEY=key, MAGNUP_HOOK_SECRET=hook["secret"], PORT=str(port), NO_PROXY="*"))
        time.sleep(1)

        def write(sender, phone, text):
            r = urllib.request.Request(f"{srv.base}/api/support/v1/inboxes/{inbox}/messages", json.dumps({"sender": sender, "name": sender, "phone": phone, "text": text}).encode(), {"authorization": f"Bearer {key}", "content-type": "application/json"})
            return json.load(urllib.request.urlopen(r))["conversation"]

        def seen(conv, wait=8):
            """(notes, the customer's fields) once a note is there, or after `wait` seconds."""
            for _ in range(wait * 5):
                notes = [m["text"] for m in call("support.conv.messages", {"ws": w, "conversation": conv})["messages"] if m["kind"] == "note"]
                if notes:
                    break
                time.sleep(0.2)
            k = call("support.conv.get", {"ws": w, "conversation": conv})["conversation"]["contact"]["id"]
            return notes, call("support.contact.get", {"ws": w, "contact": k})["contact"]["attrs"], k

        c = write("uye", "0555 111 22 33", "Siparişim nerede?")
        notes, attrs, k = seen(c)
        check("a private note with the orders", notes == ["Son siparişler:\n#1042 · Kargoda · 349,90 TL\nhttps://kargo.example.com/1042"], notes)
        check("the customer's card", attrs == {"son_siparis": "#1042 · 349,90 TL", "siparis_durumu": "Kargoda", "kargo_takip": "https://kargo.example.com/1042"}, attrs)

        # The same event again: no second note, and what an agent filled in stays.
        call("support.contact.update", {"ws": w, "contact": k, "attrs": {**attrs, "beden": "L"}})
        h = call("support.webhook.list", {"ws": w})["webhooks"][0]["id"]
        d = call("support.webhook.deliveries", {"ws": w, "webhook": h})
        d = next(v for v in d.values() if isinstance(v, list))[0]
        call("support.webhook.resend", {"ws": w, "webhook": h, "delivery": d["id"]})
        time.sleep(3)
        notes, attrs, _ = seen(c)
        check("the same event twice writes one note", len(notes) == 1, notes)
        check("the agent's own field stays", attrs.get("beden") == "L", attrs)

        # The site widget: signed in, known for certain; the same page without signing in, not.
        site = "https://magaza.example.com"
        wid = call("support.inbox.create", {"ws": w, "kind": "widget", "name": "Site", "config": {"origins": [site]}})["id"]
        wkey = next(i for i in call("support.inbox.list", {"ws": w})["inboxes"] if i["id"] == wid)["config"]["key"]
        secret = call("support.identity.new", {"ws": w, "inbox": wid})["secret"]

        def visit(identity):
            v = websocket.create_connection(srv.base.replace("http", "ws") + f"/support/widget/ws?key={wkey}", timeout=10, origin=site)
            v.send(json.dumps({"t": "hello", "name": "Biri", **({"identity": identity} if identity else {})}))
            v.recv()
            v.send(json.dumps({"t": "msg", "id": 1, "text": "Siparişim nerede?"}))
            while json.loads(v.recv())["t"] != "ack":
                pass
            return v, max(c["id"] for c in call("support.conv.list", {"ws": w, "status": "all"})["conversations"])

        exp = int(time.time()) + 3600
        sign = lambda no: {"id": no, "email": "", "name": "", "exp": exp, "hash": hmac.new(secret.encode(), f"{no}\n\n\n{exp}".encode(), hashlib.sha256).hexdigest()}
        v1, c1 = visit(sign("7"))
        notes, _, _ = seen(c1)
        check("signed in on the site: their orders", len(notes) == 1 and "#1042" in notes[0], notes)
        v2, c2 = visit(None)
        v3, c3 = visit(sign("8"))
        check("not signed in, or another member: nothing", (seen(c2, 2)[0], seen(c3, 2)[0], len({c1, c2, c3})) == ([], [], 3))

        notes, attrs, _ = seen(write("yabanci", "+90 555 999 88 77", "Merhaba"), wait=3)
        check("a stranger gets nothing", (notes, attrs) == ([], {}), (notes, attrs))
        try:
            urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:{port}/magnup", b"{}", {"x-magnup-signature": f"t={int(time.time())},v1={'0' * 64}"}))
            code = 200
        except urllib.error.HTTPError as e:
            code = e.code
        check("a wrong signature is refused", code == 401, code)
    finally:
        if shop:
            shop.terminate()
        srv.stop()
    print("OK" if ok else "FAILED", work)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
