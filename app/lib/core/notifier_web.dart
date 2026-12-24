// Browser notifications for the web app (karar 0039, docs/BILDIRIMLER-4-2-3.md).
//
// * The permission is asked only when the person presses "Turn on" in the app's own
//   explainer (never on page load: browsers hide or refuse such prompts).
// * Notifications go through the app's service worker (web/magnup_sw.js) where there is
//   one: only those have buttons (Answer / Decline) and they also work on Android
//   Chrome. A click focuses the tab and comes back here as a message.
// * While a call rings the tab rings too: a looping sound, the title and the icon
//   flash. The unread count is in the title and on the icon.
// * Web Push: one service worker registration per account (its server's key), so calls
//   and messages arrive while the tab is closed (as far as the browser runs).

import 'dart:async';
import 'dart:convert';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';
import 'dart:typed_data';

import 'package:web/web.dart' as web;

import 'notification_router.dart';

/// A push subscription's address and keys (for `push.register`).
class WebPushSubscription {
  const WebPushSubscription(this.endpoint, this.p256dh, this.auth);
  final String endpoint, p256dh, auth;
}

class Notifier implements NoticeSink {
  void Function(String payload, String? action)? _onTap;

  /// A click on a call that came by Web Push: the push's own fields (with its `mac`) and
  /// the button ('' for the notification itself). `fromUrl`: it came in the address the
  /// app was opened with (anything can make such a link: buttons need a valid mac).
  void Function(Map<String, dynamic> call, String action, bool fromUrl)? onCallClick;

  web.ServiceWorkerRegistration? _local;

  static bool get _hasNotification {
    try {
      return globalContext.has('Notification');
    } catch (_) {
      return false;
    }
  }

  static bool get _hasServiceWorker {
    try {
      return (web.window.navigator as JSObject).has('serviceWorker') && web.window.isSecureContext;
    } catch (_) {
      return false;
    }
  }

  /// Can this browser show notifications at all (a secure page with the Notification API)?
  bool get supported => _hasNotification && web.window.isSecureContext;

  /// Can it receive Web Push with the tab closed?
  bool get pushSupported => supported && _hasServiceWorker && globalContext.has('PushManager');

  /// 'default' (not asked yet), 'granted', 'denied' or 'unsupported'.
  String get permission {
    if (!supported) return 'unsupported';
    try {
      return web.Notification.permission;
    } catch (_) {
      return 'unsupported';
    }
  }

  /// Asks the browser. Call it only from a click (browsers refuse it otherwise).
  Future<String> requestPermission() async {
    if (!supported) return 'unsupported';
    try {
      final p = await web.Notification.requestPermission().toDart;
      return p.toDart;
    } catch (_) {
      return permission;
    }
  }

  Future<void> init(void Function(String payload, String? action) onTap) async {
    _onTap = onTap;
    if (_hasServiceWorker) {
      try {
        // Messages from the service worker: a click on one of its notifications.
        web.window.navigator.serviceWorker.onmessage = ((web.MessageEvent e) => _onWorkerMessage(e.data, fromUrl: false)).toJS;
        _local = await _register('local');
      } catch (_) {}
    }
    // Opened by a click while no tab was open (the service worker put it in the address).
    try {
      final q = Uri.base.queryParameters['mnotif'];
      if (q != null && q.isNotEmpty) {
        final clean = Uri.base.replace(queryParameters: {...Uri.base.queryParameters}..remove('mnotif'));
        var s = clean.toString();
        if (s.endsWith('?')) s = s.substring(0, s.length - 1);
        web.window.history.replaceState(null, '', s);
        Timer(Duration.zero, () => _onWorkerMessage(q.toJS, fromUrl: true));
      }
    } catch (_) {}
  }

  void _onWorkerMessage(JSAny? data, {required bool fromUrl}) {
    Map<String, dynamic>? m;
    try {
      final d = data.dartify();
      if (d is String) {
        final j = jsonDecode(d);
        if (j is Map) m = j.cast<String, dynamic>();
      } else if (d is Map) {
        m = d.cast<String, dynamic>();
      }
    } catch (_) {
      m = null;
    }
    if (m == null || m['type'] != 'magnup-notif') return;
    final payload = m['payload'] is String ? m['payload'] as String : '';
    var action = m['action'] is String ? m['action'] as String : '';
    if (!NotificationRouter.actions.contains(action)) action = '';
    final call = m['call'];
    if (call is Map && onCallClick != null) {
      onCallClick!(call.map((k, v) => MapEntry('$k', v)), action, fromUrl);
      return;
    }
    // A link cannot press a button for the person: only the notification itself.
    _onTap?.call(payload, fromUrl ? null : action);
  }

  static String _scopeFor(String name) => 'magnup-sw/${Uri.encodeComponent(name)}/';

  Future<web.ServiceWorkerRegistration?> _register(String name) async {
    if (!_hasServiceWorker) return null;
    try {
      final reg = await web.window.navigator.serviceWorker.register('magnup_sw.js'.toJS, web.RegistrationOptions(scope: _scopeFor(name))).toDart;
      // pushManager.subscribe and showNotification need the worker running.
      for (var i = 0; i < 50 && reg.active == null; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 100));
      }
      return reg.active == null ? null : reg;
    } catch (_) {
      return null;
    }
  }

  bool get _hidden {
    try {
      return web.document.visibilityState != 'visible' || !web.document.hasFocus();
    } catch (_) {
      return true;
    }
  }

  @override
  Future<void> showNotice(Notice n) async {
    if (permission != 'granted') return;
    // The app decided the person is not looking; the page checks once more.
    if (!_hidden) return;
    final reg = _local;
    if (reg != null) {
      try {
        await reg
            .showNotification(
              n.title,
              web.NotificationOptions(
                body: n.body,
                icon: 'icons/Icon-192.png',
                badge: 'icons/Icon-192.png',
                tag: n.tag,
                renotify: true,
                requireInteraction: n.isCall,
                vibrate: (n.isCall ? [400, 200, 400, 200, 400] : [200]).map((x) => x.toJS).toList().toJS,
                actions: n.hasActions
                    ? [
                        web.NotificationAction(action: 'answer', title: n.answerLabel),
                        web.NotificationAction(action: 'decline', title: n.declineLabel),
                      ].toJS
                    : <web.NotificationAction>[].toJS,
                data: {'payload': n.payload}.jsify(),
              ),
            )
            .toDart;
        return;
      } catch (_) {
        // fall back to a page notification
      }
    }
    try {
      final note = web.Notification(
        n.title,
        web.NotificationOptions(body: n.body, icon: 'icons/Icon-192.png', tag: n.tag, renotify: true, requireInteraction: n.isCall),
      );
      _page[n.tag] = note;
      note.onclick = ((web.Event _) {
        web.window.focus();
        _onTap?.call(n.payload, null);
        note.close();
      }).toJS;
      note.onclose = ((web.Event _) {
        if (identical(_page[n.tag], note)) _page.remove(n.tag);
      }).toJS;
    } catch (_) {}
  }

  /// Page notifications (no service worker), by tag.
  final Map<String, web.Notification> _page = {};

  @override
  Future<void> closeNotice(String tag) async {
    _page.remove(tag)?.close();
    if (!_hasServiceWorker || permission != 'granted') return;
    try {
      final regs = (await web.window.navigator.serviceWorker.getRegistrations().toDart).toDart;
      for (final r in regs) {
        if (!r.scope.contains('magnup-sw/')) continue;
        final list = (await r.getNotifications(web.GetNotificationOptions(tag: tag)).toDart).toDart;
        for (final x in list) {
          x.close();
        }
      }
    } catch (_) {}
  }

  Future<void> closeConversation(String account, String buffer) => closeNotice(NotificationRouter.convTag(account, buffer));

  // ------------------------------------------------------------ the tab while it rings

  web.HTMLAudioElement? _ring;
  Timer? _flash;
  String _callTitle = '';
  String _baseTitle = '';
  bool _flashOn = false;
  int _unread = 0;

  /// True while the browser refused to start the ringing sound (no click on the page
  /// yet): the tab only flashes.
  bool ringBlocked = false;

  @override
  void ringStart(String title, {bool sound = true}) {
    _callTitle = title;
    if (sound) {
      try {
        final a = _ring ??= web.HTMLAudioElement()
          ..src = 'assets/assets/sounds/ring.wav'
          ..loop = true
          ..preload = 'auto';
        a.currentTime = 0;
        a.play().toDart.then((_) => ringBlocked = false, onError: (Object _) => ringBlocked = true);
      } catch (_) {
        ringBlocked = true;
      }
    }
    _flash?.cancel();
    _baseTitle = web.document.title;
    _flashOn = false;
    _drawIcon(call: true);
    _flash = Timer.periodic(const Duration(milliseconds: 1000), (_) {
      final now = web.document.title;
      if (now != _callTitle) _baseTitle = now; // the app changed its title meanwhile
      _flashOn = !_flashOn;
      // Flashing only while the person is elsewhere; in front the ringing card shows.
      web.document.title = _hidden && _flashOn ? _callTitle : _baseTitle;
    });
    if (_hidden) web.document.title = _callTitle;
  }

  @override
  void ringStop() {
    try {
      _ring?.pause();
    } catch (_) {}
    _flash?.cancel();
    _flash = null;
    if (_callTitle.isNotEmpty && web.document.title == _callTitle) web.document.title = _baseTitle;
    _callTitle = '';
    _drawIcon(call: false);
  }

  static final _countPrefix = RegExp(r'^\(\d+\+?\) ');

  /// The title with the count in front ("(3) Server · Magnup"). Set here and not only by
  /// the widget tree: Flutter draws no frames while the tab is hidden, so the app's own
  /// title would change only when the person is back.
  static String withCount(String title, int n) {
    final bare = title.replaceFirst(_countPrefix, '');
    return n > 0 ? '(${n > 99 ? '99+' : n}) $bare' : bare;
  }

  @override
  void setUnread(int n) {
    _unread = n;
    if (_flash == null) {
      _drawIcon(call: false);
      try {
        final t = withCount(web.document.title, n);
        if (t != web.document.title) web.document.title = t;
      } catch (_) {}
    } else {
      _baseTitle = withCount(_baseTitle, n);
    }
  }

  web.HTMLImageElement? _baseIcon;
  String? _baseHref;

  /// The tab's icon: the app's icon with a green dot while a call rings, a red dot with
  /// the count when something unread waits.
  void _drawIcon({required bool call}) {
    try {
      final link = web.document.querySelector('link[rel="icon"]') as web.HTMLLinkElement?;
      if (link == null) return;
      _baseHref ??= link.href;
      if (!call && _unread == 0) {
        link.href = _baseHref!;
        return;
      }
      final img = _baseIcon ??= (web.HTMLImageElement()..src = _baseHref!);
      void paint() {
        final c = web.HTMLCanvasElement()
          ..width = 64
          ..height = 64;
        final g = c.getContext('2d') as web.CanvasRenderingContext2D;
        g.drawImage(img, 0, 0, 64, 64);
        g.beginPath();
        g.arc(46, 46, 18, 0, 6.2832);
        g.fillStyle = (call ? '#22C55E' : '#EF4444').toJS;
        g.fill();
        g.fillStyle = '#FFFFFF'.toJS;
        g.textAlign = 'center';
        g.textBaseline = 'middle';
        g.font = 'bold ${call ? 22 : 20}px sans-serif';
        g.fillText(call ? '\u260E' : (_unread > 99 ? '99+' : '$_unread'), 46, 47);
        link.href = c.toDataURL('image/png');
      }

      if (img.complete && img.naturalWidth > 0) {
        paint();
      } else {
        img.onload = ((web.Event _) => paint()).toJS;
      }
    } catch (_) {}
  }

  // ------------------------------------------------------------ Web Push

  /// Subscribes `account`'s registration to its server's key (`vapidKey`, base64url of
  /// the uncompressed P-256 point). An older subscription to another key is replaced.
  Future<WebPushSubscription?> pushSubscribe(String account, String vapidKey) async {
    if (!pushSupported || permission != 'granted') return null;
    final reg = await _register(account);
    if (reg == null) return null;
    try {
      final key = _unb64(vapidKey);
      var sub = await reg.pushManager.getSubscription().toDart;
      if (sub != null) {
        final had = sub.options.applicationServerKey?.toDart.asUint8List();
        if (had == null || !_same(had, key)) {
          await sub.unsubscribe().toDart;
          sub = null;
        }
      }
      sub ??= await reg.pushManager.subscribe(web.PushSubscriptionOptionsInit(userVisibleOnly: true, applicationServerKey: key.toJS)).toDart;
      final p = sub.getKey('p256dh')?.toDart.asUint8List();
      final a = sub.getKey('auth')?.toDart.asUint8List();
      if (p == null || a == null) return null;
      return WebPushSubscription(sub.endpoint, _b64(p), _b64(a));
    } catch (_) {
      return null;
    }
  }

  /// Ends `account`'s subscription and removes its registration.
  Future<void> pushUnsubscribe(String account) async {
    if (!_hasServiceWorker) return;
    try {
      final regs = (await web.window.navigator.serviceWorker.getRegistrations().toDart).toDart;
      for (final r in regs) {
        if (!r.scope.endsWith(_scopeFor(account))) continue;
        final sub = await r.pushManager.getSubscription().toDart;
        if (sub != null) await sub.unsubscribe().toDart;
        await r.unregister().toDart;
      }
    } catch (_) {}
  }

  static bool _same(Uint8List a, Uint8List b) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (a[i] != b[i]) return false;
    }
    return true;
  }

  static Uint8List _unb64(String s) => base64Url.decode(base64Url.normalize(s.trim()));
  static String _b64(Uint8List b) => base64Url.encode(b).replaceAll('=', '');
}
