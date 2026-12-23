// Push to talk while another window is in front (karar 0039).
// X11: the key's state is read from the X server every 20 ms (XQueryKeymap), which does not
// take the key away from other programs. Wayland: the desktop's own "global shortcuts"
// portal (GNOME 48+, KDE Plasma); the desktop asks the person once and then reports presses.
// Where neither works, push to talk works only while Magnup is in front.

import 'dart:async';
import 'dart:ffi';
import 'dart:io';

import 'package:dbus/dbus.dart';
import 'package:ffi/ffi.dart';
import 'package:flutter/services.dart';
import '../l10n/l10n.dart';

typedef _OpenC = Pointer<Void> Function(Pointer<Utf8>);
typedef _OpenD = Pointer<Void> Function(Pointer<Utf8>);
typedef _KeysymC = Uint8 Function(Pointer<Void>, UnsignedLong);
typedef _KeysymD = int Function(Pointer<Void>, int);
typedef _QueryC = Int32 Function(Pointer<Void>, Pointer<Uint8>);
typedef _QueryD = int Function(Pointer<Void>, Pointer<Uint8>);

/// X keysym for a Flutter logical key, or null if we do not know it.
int? keysymFor(LogicalKeyboardKey k) {
  final id = k.keyId;
  if (id >= 0x20 && id < 0x7f) return id; // printable ASCII: same as Latin-1 keysyms
  final table = {
    LogicalKeyboardKey.space: 0x20,
    LogicalKeyboardKey.tab: 0xff09,
    LogicalKeyboardKey.capsLock: 0xffe5,
    LogicalKeyboardKey.shiftLeft: 0xffe1,
    LogicalKeyboardKey.shiftRight: 0xffe2,
    LogicalKeyboardKey.controlLeft: 0xffe3,
    LogicalKeyboardKey.controlRight: 0xffe4,
    LogicalKeyboardKey.altLeft: 0xffe9,
    LogicalKeyboardKey.altRight: 0xffea,
    LogicalKeyboardKey.metaLeft: 0xffeb,
    LogicalKeyboardKey.metaRight: 0xffec,
    LogicalKeyboardKey.insert: 0xff63,
    LogicalKeyboardKey.home: 0xff50,
    LogicalKeyboardKey.end: 0xff57,
    LogicalKeyboardKey.pageUp: 0xff55,
    LogicalKeyboardKey.pageDown: 0xff56,
    LogicalKeyboardKey.pause: 0xff13,
    LogicalKeyboardKey.scrollLock: 0xff14,
    LogicalKeyboardKey.numpad0: 0xffb0,
    LogicalKeyboardKey.numpad1: 0xffb1,
    LogicalKeyboardKey.numpad2: 0xffb2,
    LogicalKeyboardKey.numpad3: 0xffb3,
    LogicalKeyboardKey.numpad4: 0xffb4,
    LogicalKeyboardKey.numpad5: 0xffb5,
    LogicalKeyboardKey.numpad6: 0xffb6,
    LogicalKeyboardKey.numpad7: 0xffb7,
    LogicalKeyboardKey.numpad8: 0xffb8,
    LogicalKeyboardKey.numpad9: 0xffb9,
  };
  for (var i = 0; i < 12; i++) {
    if (id == LogicalKeyboardKey.f1.keyId + i) return 0xffbe + i;
  }
  return table[k];
}

/// Watches one key outside the app. `onChange(down)` fires on press and release.
class GlobalKeyWatcher {
  GlobalKeyWatcher(this.onChange);
  final void Function(bool down) onChange;

  Timer? _timer;
  static Pointer<Void>? _display;
  static _QueryD? _query;
  static _KeysymD? _toCode;
  Pointer<Uint8>? _buf;
  int _keycode = 0;
  bool _down = false;
  DBusClient? _bus;
  StreamSubscription<DBusSignal>? _act, _deact;

  /// What works on this desktop: 'x11', 'portal', or null (only while Magnup is in front).
  String? backend;

  static bool get wayland => Platform.environment['XDG_SESSION_TYPE'] == 'wayland' && (Platform.environment['WAYLAND_DISPLAY'] ?? '').isNotEmpty;

  Future<String?> start(LogicalKeyboardKey key, String label) async {
    await stop();
    if (!Platform.isLinux) return null;
    if (!wayland && Platform.environment['DISPLAY'] != null) {
      if (_startX11(key)) return backend = 'x11';
    }
    if (wayland && await _startPortal(label)) return backend = 'portal';
    return backend = null;
  }

  bool _startX11(LogicalKeyboardKey key) {
    try {
      final sym = keysymFor(key);
      if (sym == null) return false;
      if (_display == null) {
        final lib = DynamicLibrary.open('libX11.so.6');
        final open = lib.lookupFunction<_OpenC, _OpenD>('XOpenDisplay');
        _toCode = lib.lookupFunction<_KeysymC, _KeysymD>('XKeysymToKeycode');
        _query = lib.lookupFunction<_QueryC, _QueryD>('XQueryKeymap');
        final d = open(nullptr);
        if (d == nullptr) return false;
        _display = d;
      }
      _keycode = _toCode!(_display!, sym);
      if (_keycode == 0) return false;
      _buf = calloc<Uint8>(32);
      _timer = Timer.periodic(const Duration(milliseconds: 20), (_) {
        _query!(_display!, _buf!);
        final down = (_buf![_keycode >> 3] >> (_keycode & 7)) & 1 == 1;
        if (down != _down) {
          _down = down;
          onChange(down);
        }
      });
      return true;
    } catch (_) {
      return false;
    }
  }

  Future<bool> _startPortal(String label) async {
    try {
      final bus = _bus = DBusClient.session();
      final portal = DBusRemoteObject(bus, name: 'org.freedesktop.portal.Desktop', path: DBusObjectPath('/org/freedesktop/portal/desktop'));
      const iface = 'org.freedesktop.portal.GlobalShortcuts';
      final sender = bus.uniqueName.substring(1).replaceAll('.', '_');
      Future<Map<String, DBusValue>> request(String method, List<DBusValue> args, String token) async {
        final path = DBusObjectPath('/org/freedesktop/portal/desktop/request/$sender/$token');
        final resp = DBusRemoteObjectSignalStream(object: DBusRemoteObject(bus, name: 'org.freedesktop.portal.Desktop', path: path), interface: 'org.freedesktop.portal.Request', name: 'Response');
        final first = resp.first;
        await portal.callMethod(iface, method, args);
        final sig = await first.timeout(const Duration(seconds: 60));
        if ((sig.values[0] as DBusUint32).value != 0) throw 'cancelled';
        return (sig.values[1] as DBusDict).children.map((k, v) => MapEntry((k as DBusString).value, (v as DBusVariant).value));
      }

      final created = await request(
        'CreateSession',
        [
          DBusDict.stringVariant({'handle_token': const DBusString('magnup1'), 'session_handle_token': const DBusString('magnupptt')}),
        ],
        'magnup1',
      );
      final session = DBusObjectPath((created['session_handle'] as DBusString).value);
      await request(
        'BindShortcuts',
        [
          session,
          DBusArray(DBusSignature('(sa{sv})'), [
            DBusStruct([
              const DBusString('ptt'),
              DBusDict.stringVariant({'description': DBusString(l10n.pttShortcutDescription), 'preferred_trigger': DBusString(label)}),
            ]),
          ]),
          const DBusString(''),
          DBusDict.stringVariant({'handle_token': const DBusString('magnup2')}),
        ],
        'magnup2',
      );
      _act = DBusRemoteObjectSignalStream(object: portal, interface: iface, name: 'Activated').listen((s) {
        if ((s.values[1] as DBusString).value == 'ptt') onChange(true);
      });
      _deact = DBusRemoteObjectSignalStream(object: portal, interface: iface, name: 'Deactivated').listen((s) {
        if ((s.values[1] as DBusString).value == 'ptt') onChange(false);
      });
      return true;
    } catch (_) {
      await _bus?.close();
      _bus = null;
      return false;
    }
  }

  Future<void> stop() async {
    _timer?.cancel();
    _timer = null;
    if (_buf != null) calloc.free(_buf!);
    _buf = null;
    await _act?.cancel();
    await _deact?.cancel();
    await _bus?.close();
    _bus = null;
    _down = false;
  }
}
