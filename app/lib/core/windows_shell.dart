// The Windows app's shell (karar 0058, docs/WINDOWS.md): the notification-area icon and
// its menu, closing to the tray, the unread mark, `magnup://` links from WNS toasts, the
// WNS channel and the startup task. The native side is
// app/windows/runner/windows_shell.cpp ("magnup/windows" method channel). Everything
// here is a no-op on other platforms.

import 'dart:async';

import 'package:flutter/services.dart';

import 'call_push.dart';
import 'plat/plat.dart' as plat;

/// One entry of the tray menu. `children` makes a submenu.
class TrayItem {
  const TrayItem(this.id, this.label, {this.checked = false, this.enabled = true, this.children = const []}) : separator = false;
  const TrayItem.separator()
      : id = '',
        label = '',
        checked = false,
        enabled = true,
        separator = true,
        children = const [];

  final String id;
  final String label;
  final bool checked;
  final bool enabled;
  final bool separator;
  final List<TrayItem> children;

  Map<String, Object?> toMap() => {
        'id': id,
        'label': label,
        'checked': checked,
        'enabled': enabled,
        'separator': separator,
        if (children.isNotEmpty) 'children': [for (final c in children) c.toMap()],
      };
}

/// A `magnup://` link the app was opened with (a WNS toast or its buttons, PROTOCOL §37).
class MagnupLink {
  const MagnupLink._(this.kind, this.params);

  /// 'open' or 'call'.
  final String kind;
  final Map<String, String> params;

  /// For `call`: 'open', 'answer' or 'decline'.
  String get action {
    final a = params['action'] ?? 'open';
    return const {'open', 'answer', 'decline'}.contains(a) ? a : 'open';
  }

  /// For `open`: the server the toast was about.
  String get server => params['server'] ?? '';

  /// For `call`: the call it announces (its `mac` still has to be checked, §36).
  CallPush? get call => kind == 'call' ? CallPush.fromMap({...params, 'type': 'call'}) : null;

  /// Null for anything that is not one of our links.
  static MagnupLink? parse(String text) {
    final Uri u;
    try {
      u = Uri.parse(text.trim());
    } catch (_) {
      return null;
    }
    if (u.scheme.toLowerCase() != 'magnup') return null;
    // `magnup://call?...` (host) and `magnup:call?...` (path) mean the same.
    final kind = (u.host.isNotEmpty ? u.host : u.path.replaceAll('/', '')).toLowerCase();
    if (kind != 'open' && kind != 'call') return null;
    return MagnupLink._(kind, Map.unmodifiable(u.queryParameters));
  }
}

class WindowsShell {
  static const _ch = MethodChannel('magnup/windows');

  bool get active => plat.isWindows;

  /// Installed from the MSIX package (WNS and the startup task need it).
  bool packaged = false;

  /// Started in the tray (at sign-in, or to decline a call from its toast).
  bool startedHidden = false;

  void Function(String link)? onLink;
  void Function(String id)? onMenu;

  /// Starts listening and returns the links this process was started with.
  Future<List<String>> init() async {
    if (!active) return const [];
    _ch.setMethodCallHandler((call) async {
      switch (call.method) {
        case 'link':
          if (call.arguments is String) onLink?.call(call.arguments as String);
        case 'tray.menu':
          if (call.arguments is String) onMenu?.call(call.arguments as String);
      }
      return null;
    });
    try {
      final r = await _ch.invokeMapMethod<String, Object?>('init');
      packaged = r?['packaged'] == true;
      startedHidden = r?['hidden'] == true;
      return [for (final l in (r?['links'] as List<Object?>? ?? const [])) '$l'];
    } catch (_) {
      return const [];
    }
  }

  String _traySig = '';

  /// Shows or updates the tray icon: its tooltip, the unread mark (also on the taskbar
  /// button, described by `overlay`) and the menu. Unchanged values are not sent again.
  Future<void> tray({required String tooltip, required int unread, required String overlay, required List<TrayItem> items}) async {
    if (!active) return;
    final args = {'tooltip': tooltip, 'unread': unread, 'overlay': overlay, 'items': [for (final i in items) i.toMap()]};
    final sig = args.toString();
    if (sig == _traySig) return;
    _traySig = sig;
    await _invoke('tray', args);
  }

  Future<void> closeToTray(bool on) => _invoke('closeToTray', {'on': on});
  Future<void> show() => _invoke('show');
  Future<void> hide() => _invoke('hide');
  Future<void> quit() => _invoke('quit');

  /// Flashes the taskbar button (an incoming call while the window is in the back).
  Future<void> flash(bool on) => _invoke('flash', {'on': on});

  /// The last reason [wnsChannel] failed ('unpackaged', 'failed:0x…').
  String wnsError = '';

  /// This app's WNS channel URI, or null (see [wnsError]).
  Future<String?> wnsChannel() async {
    if (!active) return null;
    try {
      final uri = await _ch.invokeMethod<String>('wnsChannel');
      wnsError = '';
      return (uri == null || uri.isEmpty) ? null : uri;
    } on PlatformException catch (e) {
      wnsError = e.message ?? e.code;
      return null;
    } catch (e) {
      wnsError = '$e';
      return null;
    }
  }

  /// The startup task's state: enabled, disabled, disabledByUser, disabledByPolicy,
  /// enabledByPolicy, unpackaged or error.
  Future<String> startupState() async => await _invoke<String>('startup.get') ?? 'error';

  /// Turns starting at sign-in on or off; returns the new state.
  Future<String> setStartup(bool on) async {
    if (!active) return 'unpackaged';
    try {
      return await _ch.invokeMethod<String>('startup.set', {'on': on}) ?? 'error';
    } catch (_) {
      return 'error';
    }
  }

  Future<T?> _invoke<T>(String method, [Object? args]) async {
    if (!active) return null;
    try {
      return await _ch.invokeMethod<T>(method, args);
    } catch (_) {
      return null;
    }
  }
}
