// Browser notifications for the web app (karar 0039): the Notification API, asked for
// once. Shown only when the tab is in the background.

import 'dart:js_interop';

import 'package:web/web.dart' as web;

class Notifier {
  bool _ready = false;
  void Function(String payload)? _onTap;

  Future<void> init(void Function(String payload) onTap) async {
    _onTap = onTap;
    try {
      if (web.Notification.permission == 'granted') {
        _ready = true;
      } else if (web.Notification.permission != 'denied') {
        final p = await web.Notification.requestPermission().toDart;
        _ready = p.toDart == 'granted';
      }
    } catch (_) {
      _ready = false;
    }
  }

  Future<void> show({required String title, required String body, required String payload}) async {
    if (!_ready || web.document.visibilityState == 'visible') return;
    try {
      final n = web.Notification(title, web.NotificationOptions(body: body, icon: 'icons/Icon-192.png', tag: payload));
      n.onclick = ((web.Event _) {
        web.window.focus();
        _onTap?.call(payload);
        n.close();
      }).toJS;
    } catch (_) {}
  }
}
