// Magnup's service worker (docs/BILDIRIMLER-4-2-3.md). It does two things:
//
// 1. Notifications the open page shows (registration.showNotification): only a service
//    worker's notifications have buttons (Answer / Decline) and work on Android Chrome.
//    A click focuses the app's tab and tells it what was clicked.
// 2. Web Push (RFC 8030/8291/8292) while the tab is closed or asleep: the account's server
//    sends a message, mention, private message or incoming call, encrypted for this
//    browser; it is shown here, and a click opens the app at that conversation or call.
//
// One registration per account, with the scope `magnup-sw/<account>/` (a push
// subscription belongs to one server's key), plus `magnup-sw/local/` for the page's own
// notifications. No page lives under these scopes: this worker controls nothing and
// caches nothing; Flutter's own files are not touched.

'use strict';

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));

// The app's address: the part of the scope before `magnup-sw/`.
function appBase() {
  const scope = self.registration.scope;
  const i = scope.indexOf('magnup-sw/');
  return i >= 0 ? scope.substring(0, i) : scope;
}

// The account this registration belongs to ('' for the page's own one).
function scopeAccount() {
  const scope = self.registration.scope;
  const i = scope.indexOf('magnup-sw/');
  if (i < 0) return '';
  const rest = scope.substring(i + 'magnup-sw/'.length).replace(/\/$/, '');
  if (rest === 'local' || rest === '') return '';
  try {
    return decodeURIComponent(rest);
  } catch (_) {
    return '';
  }
}

function payloadOf(t) {
  const p = { v: 1, a: t.a };
  if (t.b) p.b = t.b;
  if (t.m) p.m = String(t.m);
  if (t.c !== undefined && t.c !== null) p.c = Number(t.c);
  return JSON.stringify(p);
}

const icon = () => appBase() + 'icons/Icon-192.png';

// Is one of the app's tabs in front? Then the page shows what it needs itself.
async function appFocused() {
  const list = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
  return list.some((c) => c.focused && c.visibilityState === 'visible');
}

async function onPush(data) {
  const account = scopeAccount();
  if (!account || !data || typeof data !== 'object') return;
  const l = data.l && typeof data.l === 'object' ? data.l : {};
  if (data.type === 'call') {
    const id = Number(data.call_id);
    if (!Number.isFinite(id)) return;
    const tag = 'c:' + account + ':' + id;
    const who = (data.from_name || '').trim() || data.from || '';
    return self.registration.showNotification(l.title || who, {
      body: l.body || '',
      icon: icon(),
      badge: icon(),
      tag,
      renotify: true,
      requireInteraction: true,
      vibrate: [400, 200, 400, 200, 400],
      actions: [
        { action: 'answer', title: l.answer || 'Answer' },
        { action: 'decline', title: l.decline || 'Decline' },
      ],
      data: { payload: payloadOf({ a: account, b: data.from || '', c: id }), call: data, missed: l.missed || '', ts: Date.now() },
    });
  }
  if (data.type === 'call_end') {
    const id = Number(data.call_id);
    const tag = 'c:' + account + ':' + id;
    const open = await self.registration.getNotifications({ tag });
    for (const n of open) n.close();
    // Rang here and nobody answered: a missed call takes its place.
    const rang = open.find((n) => n.data && n.data.call);
    if (rang && (data.reason === 'missed' || data.reason === 'cancelled') && rang.data.missed) {
      return self.registration.showNotification(rang.data.missed, {
        body: rang.body || '',
        icon: icon(),
        badge: icon(),
        tag,
        data: { payload: payloadOf({ a: account, b: rang.data.call.from || '' }) },
      });
    }
    return;
  }
  // A customer's message in a support workspace (5.0): one notification per conversation,
  // a click opens it on the Support page.
  if (data.type === 'support') {
    if (await appFocused()) return;
    const conv = Number(data.conversation);
    if (!Number.isFinite(conv)) return;
    return self.registration.showNotification(data.from || '', {
      body: data.text || '',
      icon: icon(),
      badge: icon(),
      tag: 's:' + account + ':' + conv,
      renotify: true,
      timestamp: Number(data.ts) || Date.now(),
      data: { payload: payloadOf({ a: account, b: '~support', m: 'c' + conv }) },
    });
  }
  if (data.type === 'msg') {
    if (await appFocused()) return;
    const dm = data.dm === true;
    const target = data.target || '';
    const buffer = dm && target.startsWith('@') ? target.substring(1) : target;
    const from = data.from || '';
    const title = dm ? from : from + ' · ' + target;
    return self.registration.showNotification(title, {
      body: data.text || '',
      icon: icon(),
      badge: icon(),
      // One notification per conversation; a new message replaces the last one.
      tag: 'm:' + account + ':' + buffer.toLowerCase(),
      renotify: true,
      timestamp: Number(data.ts) || Date.now(),
      data: { payload: payloadOf({ a: account, b: buffer, m: data.id }) },
    });
  }
}

self.addEventListener('push', (event) => {
  let data = null;
  try {
    data = event.data ? event.data.json() : null;
  } catch (_) {
    data = null;
  }
  event.waitUntil(onPush(data));
});

// A click: the tab comes to the front and the app is told; with no tab open, the app
// opens with the click in its address (`?mnotif=`), and reads it at start.
async function onClick(n, action) {
  const data = n.data || {};
  const msg = { type: 'magnup-notif', payload: data.payload || '', action: action || '', call: data.call || null };
  const list = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
  const base = appBase();
  const ours = list.filter((c) => c.url.startsWith(base));
  const pick = ours.find((c) => c.focused) || ours.find((c) => c.visibilityState === 'visible') || ours[0];
  if (pick) {
    // Declining needs no window in front.
    if (action !== 'decline') {
      try {
        await pick.focus();
      } catch (_) {}
    }
    pick.postMessage(msg);
    return;
  }
  const url = base + '?mnotif=' + encodeURIComponent(JSON.stringify(msg));
  await self.clients.openWindow(url);
}

self.addEventListener('notificationclick', (event) => {
  const n = event.notification;
  n.close();
  event.waitUntil(onClick(n, event.action));
});

// The page asks: close the notifications with this tag (a call that stopped ringing, a
// conversation that was opened).
self.addEventListener('message', (event) => {
  const d = event.data || {};
  if (d.type === 'close' && typeof d.tag === 'string') {
    event.waitUntil(
      self.registration.getNotifications({ tag: d.tag }).then((list) => list.forEach((n) => n.close())),
    );
  }
});
