"""Browser notifications of the real Flutter web app (run.py's webui_notify scenario,
docs/BILDIRIMLER-4-2-3.md).

The tab is made to look hidden and unfocused (document.visibilityState, hasFocus and the
events the Flutter engine listens to), then:

1. the app's explainer asks for the permission (never at page load) and "Turn on" asks
   the browser;
2. an incoming call shows a notification with Answer / Decline through the service
   worker, the tab rings (a looping sound), its title and icon flash; the caller hangs
   up: the notification, the sound and the title are gone;
3. a private message shows a notification whose data opens that message; the title
   carries the unread count;
4. a click on a notification (the message the service worker posts to the page, as it
   does from `notificationclick`) opens the conversation; the Answer button answers.

What headless Chrome cannot do (a real notification on screen, a real click on it, Web
Push from a push service) is left to the manual checks in the document.
"""
import json
import time
from pathlib import Path

from webui import find, labels, login, semantics_on, wait_find

HOOK = """
(() => {
  if (window.__notifs) return;
  window.__notifs = [];
  window.__plays = [];
  window.__hidden = false;
  const SWR = window.ServiceWorkerRegistration && ServiceWorkerRegistration.prototype;
  if (SWR) {
    const show = SWR.showNotification;
    SWR.showNotification = function (title, opts) {
      const o = opts || {};
      window.__notifs.push({via: 'sw', title, body: o.body, tag: o.tag, actions: (o.actions || []).map(a => a.action),
        requireInteraction: !!o.requireInteraction, data: o.data || null, scope: this.scope});
      return show.call(this, title, opts);
    };
  }
  // Headless Chrome answers "denied" for a permission never asked: the context grants it
  // for real (so the service worker may show notifications) and the page sees "default"
  // until it asks, as a person's browser would.
  window.__perm = 'default';
  window.__asked = 0;
  const N = window.Notification;
  if (N) {
    const Wrapped = function (title, opts) {
      const o = opts || {};
      window.__notifs.push({via: 'page', title, body: o.body, tag: o.tag});
      return new N(title, opts);
    };
    Wrapped.prototype = N.prototype;
    Object.setPrototypeOf(Wrapped, N);
    Object.defineProperty(Wrapped, 'permission', {get: () => window.__perm === 'granted' ? N.permission : window.__perm});
    Wrapped.requestPermission = async () => { window.__asked++; window.__perm = 'granted'; return N.permission; };
    window.Notification = Wrapped;
  }
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () {
    window.__plays.push({src: this.src, loop: this.loop, t: Date.now()});
    return play.call(this);
  };
  const vis = Object.getOwnPropertyDescriptor(Document.prototype, 'visibilityState');
  const hid = Object.getOwnPropertyDescriptor(Document.prototype, 'hidden');
  Object.defineProperty(Document.prototype, 'visibilityState', {get() { return window.__hidden ? 'hidden' : vis.get.call(this); }});
  Object.defineProperty(Document.prototype, 'hidden', {get() { return window.__hidden ? true : hid.get.call(this); }});
  const hasFocus = Document.prototype.hasFocus;
  Document.prototype.hasFocus = function () { return window.__hidden ? false : hasFocus.call(this); };
  window.__setHidden = (h) => {
    window.__hidden = h;
    window.dispatchEvent(new Event(h ? 'blur' : 'focus'));
    document.dispatchEvent(new Event('visibilitychange'));
  };
})();
"""

OPEN_NOTIFS = """
async (tag) => {
  let n = 0;
  for (const r of await navigator.serviceWorker.getRegistrations()) {
    n += (await r.getNotifications(tag ? {tag} : undefined)).length;
  }
  return n;
}
"""

RING_STATE = """
() => {
  const a = [...document.querySelectorAll('audio')];
  const icon = document.querySelector('link[rel="icon"]');
  return {title: document.title, icon: icon ? icon.href.slice(0, 22) : null,
    plays: window.__plays.filter(p => p.src.includes('ring')).length,
    playing: window.__plays.length ? true : false};
}
"""


def wait_until(page, js, arg=None, timeout=20, step=0.3):
    end = time.time() + timeout
    v = None
    while time.time() < end:
        v = page.evaluate(js, arg) if arg is not None else page.evaluate(js)
        if v:
            return v
        time.sleep(step)
    return v


def sw_push(page, bctx, account):
    """Registers the account's worker (as a subscription would) and delivers pushes to it."""
    out = {}
    scope = page.evaluate(
        """async (acc) => {
          const r = await navigator.serviceWorker.register('magnup_sw.js', {scope: 'magnup-sw/' + encodeURIComponent(acc) + '/'});
          for (let i = 0; i < 50 && !r.active; i++) await new Promise(f => setTimeout(f, 100));
          return r.scope;
        }""",
        account,
    )
    cdp = bctx.new_cdp_session(page)
    regs = []
    cdp.on("ServiceWorker.workerRegistrationUpdated", lambda e: regs.extend(e.get("registrations", [])))
    cdp.send("ServiceWorker.enable")
    page.wait_for_timeout(1500)  # lets Playwright deliver the protocol's events
    reg = next((r for r in regs if r.get("scopeURL") == scope), None)
    out["registration"] = bool(reg)
    if not reg:
        out["seen"] = [r.get("scopeURL") for r in regs]
        out["scope"] = scope
        return out
    origin = page.evaluate("() => location.origin")

    def push(data):
        cdp.send("ServiceWorker.deliverPushMessage", {"origin": origin, "registrationId": reg["registrationId"], "data": json.dumps(data)})
        page.wait_for_timeout(1500)

    def notes():
        return page.evaluate(
            "async (s) => { const r = await navigator.serviceWorker.getRegistration(s); return (await r.getNotifications()).map(n => ({title: n.title, body: n.body, tag: n.tag, actions: (n.actions || []).map(a => a.action), data: n.data})); }",
            scope,
        )

    msg = {"type": "msg", "id": 77, "target": "@ece", "dm": True, "from": "ece", "text": "push ile geldi", "ts": 1, "server": origin, "server_name": "E2E"}
    # The app's tab in front: the page shows what it needs, the worker nothing.
    push(msg)
    out["msg_skipped_when_focused"] = not any(x["body"] == "push ile geldi" for x in notes())
    # Another tab in front.
    other = bctx.new_page()
    other.goto("about:blank")
    other.bring_to_front()
    push(msg)
    shown = notes()
    page.bring_to_front()
    other.close()
    m = next((x for x in shown if x["body"] == "push ile geldi"), None)
    out["msg_shown"] = bool(m) and m["tag"] == f"m:{account}:ece" and json.loads(m["data"]["payload"]) == {"v": 1, "a": account, "b": "ece", "m": "77"}
    l = {"title": "ece arıyor", "body": "Sesli arama · E2E", "answer": "Cevapla", "decline": "Reddet", "missed": "Cevapsız arama: ece"}
    push({"type": "call", "call_id": "501", "from": "ece", "from_name": "", "video": "false", "server": origin, "mac": "x", "l": l})
    c = next((x for x in notes() if x["tag"] == f"c:{account}:501"), None)
    out["call"] = c
    out["call_buttons"] = bool(c) and c["actions"] == ["answer", "decline"] and c["title"] == "ece arıyor"
    push({"type": "call_end", "call_id": "501", "reason": "missed", "server": origin})
    after = [x for x in notes() if x["tag"] == f"c:{account}:501"]
    out["missed_after_end"] = len(after) == 1 and after[0]["title"] == "Cevapsız arama: ece" and not after[0]["actions"]
    page.evaluate("async (s) => { const r = await navigator.serviceWorker.getRegistration(s); (await r.getNotifications()).forEach(n => n.close()); await r.unregister(); }", scope)
    return out


def run_notify(ctx):
    from run import Client  # noqa: PLC0415

    out = Path(ctx.out) / "webui_notify"
    out.mkdir(parents=True, exist_ok=True)
    ctx.n += 1
    caller, callee = f"bildiren{ctx.n}", f"bildirilen{ctx.n}"
    toks = ctx.server.accounts([caller, callee])
    # No notification permission yet: the app must ask through its own explainer.
    bctx = ctx.browser.browser.new_context(viewport={"width": 1280, "height": 800}, locale="tr-TR", permissions=["microphone", "camera", "notifications"])
    bctx.add_init_script(HOOK)
    page = bctx.new_page()
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)[:300]))
    res = {"screens": str(out)}
    try:
        login(page, ctx.server.base, callee, out, "notify")
        res["permission_at_load"] = page.evaluate("() => Notification.permission")
        res["asked_at_load"] = page.evaluate("() => window.__asked")
        # The server tour of a first login covers the window: skipped.
        skip = wait_find(page, ["Geç", "Skip"], 8)
        if skip is not None:
            skip.click()
            time.sleep(1.5)
        banner = wait_find(page, ["tarayıcı bildirimlerini açın", "Turn on browser notifications"], 20)
        res["explainer_shown"] = banner is not None
        page.screenshot(path=str(out / "explainer.png"))
        on = page.get_by_role("button", name="Aç", exact=True)
        res["explainer_button"] = on.count() > 0
        if on.count():
            on.first.click()
            time.sleep(2)
        res["permission_after_click"] = page.evaluate("() => Notification.permission")
        res["asked_after_click"] = page.evaluate("() => window.__asked")
        res["explainer_gone"] = find(page, ["tarayıcı bildirimlerini açın"]) is None
        res["local_worker"] = wait_until(page, "async () => (await navigator.serviceWorker.getRegistrations()).some(r => r.scope.includes('magnup-sw/local/') && r.active)", timeout=15)

        a = Client(ctx.browser, ctx.server, caller, toks[caller])

        # --- a call while the tab is in the background
        page.evaluate("() => window.__setHidden(true)")
        time.sleep(1)
        call = a.ok("call.start", {"user": callee, "video": False})
        n = wait_until(page, "() => window.__notifs.find(n => (n.tag || '').startsWith('c:'))", timeout=20)
        res["call_notification"] = n
        res["call_has_buttons"] = bool(n and n.get("actions") == ["answer", "decline"])
        time.sleep(2.5)
        ring = page.evaluate(RING_STATE)
        titles = set()
        for _ in range(6):
            titles.add(page.evaluate("() => document.title"))
            time.sleep(0.5)
        res["ringing"] = ring
        res["title_flashes"] = any("Arama" in t for t in titles) and len(titles) > 1
        res["icon_marked"] = (ring.get("icon") or "").startswith("data:image/png")
        res["open_call_notifications"] = page.evaluate(OPEN_NOTIFS, n["tag"]) if n else None
        a.ok("call.end", {"id": call["id"]})
        time.sleep(2)
        res["call_notification_closed"] = page.evaluate(OPEN_NOTIFS, n["tag"]) == 0 if n else None
        res["title_after_cancel"] = page.evaluate("() => document.title")
        res["ring_stopped"] = page.evaluate("() => [...document.querySelectorAll('audio')].every(a => a.paused)")
        missed = page.evaluate("() => window.__notifs.filter(n => (n.title || '').includes('Cevapsız'))")
        res["missed_call_notification"] = bool(missed)

        # --- a private message while hidden
        before = len(page.evaluate("() => window.__notifs"))
        a.ok("msg.send", {"target": "@" + callee, "text": "bildirim denemesi 42"})
        m = wait_until(page, "(k) => window.__notifs.slice(k).find(n => (n.body || '').includes('bildirim denemesi'))", before, timeout=15)
        res["message_notification"] = m
        payload = json.loads(m["data"]["payload"]) if m and m.get("data") else None
        res["message_payload"] = payload
        time.sleep(1.5)
        res["title_unread"] = page.evaluate("() => document.title")
        res["title_has_count"] = res["title_unread"].startswith("(")

        # --- the click: the service worker focuses the tab and posts this
        if m:
            page.evaluate(
                "(p) => navigator.serviceWorker.dispatchEvent(new MessageEvent('message', {data: {type: 'magnup-notif', payload: p, action: ''}}))",
                m["data"]["payload"],
            )
            page.evaluate("() => window.__setHidden(false)")
            time.sleep(3)
            semantics_on(page)
            res["message_opened"] = wait_find(page, ["bildirim denemesi 42"], 10) is not None
            res["title_after_read"] = page.evaluate("() => document.title")
            page.screenshot(path=str(out / "message-opened.png"))

        # --- Answer from the notification
        page.evaluate("() => window.__setHidden(true)")
        time.sleep(1)
        before = len(page.evaluate("() => window.__notifs"))
        call = a.ok("call.start", {"user": callee, "video": False})
        a.join(call["room"])
        n2 = wait_until(page, "(k) => window.__notifs.slice(k).find(n => (n.tag || '').startsWith('c:'))", before, timeout=20)
        if n2:
            page.evaluate(
                "(p) => navigator.serviceWorker.dispatchEvent(new MessageEvent('message', {data: {type: 'magnup-notif', payload: p, action: 'answer'}}))",
                n2["data"]["payload"],
            )
            page.evaluate("() => window.__setHidden(false)")
            try:
                st = a.wait_event("call.state", 15000, "(d) => d.state === 'active'")
                res["answered_from_notification"] = st.get("state") == "active"
            except Exception as e:  # noqa: BLE001
                res["answered_from_notification"] = False
                res["answer_err"] = str(e)[:200]
            time.sleep(2)
            page.screenshot(path=str(out / "answered.png"))
            res["call_notification_closed_after_answer"] = page.evaluate(OPEN_NOTIFS, n2["tag"]) == 0
            try:
                a.ok("call.end", {"id": call["id"]})
            except Exception:
                pass
            a.leave()
        # --- the service worker's own Web Push handling (a push delivered over the
        # DevTools protocol, as a push service would)
        if n2:
            res["sw_push"] = sw_push(page, bctx, json.loads(n2["data"]["payload"])["a"])
    except Exception as e:  # noqa: BLE001
        import traceback

        res["error"] = repr(e)[:500]
        res["trace"] = traceback.format_exc()[-1500:]
        try:
            res["labels"] = labels(page)[:40]
            page.screenshot(path=str(out / "error.png"))
        except Exception:
            pass
    res["page_errors"] = errors[:10]
    bctx.close()
    checks = [
        "explainer_shown", "explainer_gone", "call_has_buttons", "title_flashes", "icon_marked", "call_notification_closed",
        "ring_stopped", "title_has_count", "message_opened", "answered_from_notification",
    ]
    sp = res.get("sw_push") or {}
    for k in ("msg_shown", "call_buttons", "missed_after_end"):
        res["sw_" + k] = sp.get(k)
        checks.append("sw_" + k)
    res["ok"] = all(res.get(k) for k in checks) and res.get("asked_at_load") == 0
    res["failed"] = [k for k in checks if not res.get(k)]
    return res
