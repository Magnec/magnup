// Android: phone notifications and the background connection (karar 0040).
//
// Wake-up addresses: FCM where Google services exist (and the build has a Firebase
// configuration), otherwise UnifiedPush. Servers send a wake-up **without content**; the
// app then asks each server for what is waiting (`/api/push/pending`) and builds the
// notifications itself. This also runs with the app closed: FCM calls
// [firebaseBackground], UnifiedPush starts `main()` with `--unifiedpush-bg`.
//
// On other platforms everything here is a no-op.

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:firebase_core/firebase_core.dart';
import 'package:firebase_messaging/firebase_messaging.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_local_notifications/flutter_local_notifications.dart';
import 'package:unifiedpush_platform_interface/data/push_endpoint.dart';
import 'package:unifiedpush_platform_interface/unifiedpush_platform_interface.dart';

import '../l10n/l10n.dart';
import 'call_push.dart';
import 'net_limits.dart';
import 'notification_router.dart';
import 'notifier.dart';
import 'plat/plat.dart' as plat;

/// Tests only: run the Android paths (with the `magnup/android` channel mocked).
@visibleForTesting
bool? debugAndroid;

bool get isAndroid => debugAndroid ?? Platform.isAndroid;

/// The UnifiedPush calls we use (the `unifiedpush` umbrella package would also pull in
/// its Linux part, which we do not need).
UnifiedPushPlatform get _up => UnifiedPushPlatform.instance;
const _upInstance = 'magnup';

Future<void> _upInit({
  void Function(PushEndpoint e)? onNewEndpoint,
  void Function(String reason)? onFailed,
  void Function()? onUnregistered,
  void Function(List<int>? body)? onMessage,
}) async {
  await _up.initializeCallback(
    onNewEndpoint: (e, _) async => onNewEndpoint?.call(e),
    onRegistrationFailed: (r, _) async => onFailed?.call(r.name),
    onUnregistered: (_) async => onUnregistered?.call(),
    // Only a body encrypted with this phone's Web Push keys may carry a call; a plain one
    // (anyone who learned the endpoint) counts as a bare wake-up.
    onMessage: (m, _) async => onMessage?.call(m.decrypted ? m.content : null),
  );
  await _up.initializeOnTempUnavailable((_) async {});
}

/// Firebase settings come with the build (`--dart-define-from-file=firebase.json`,
/// see docs/ANDROID.md). Builds without them use UnifiedPush only.
FirebaseOptions? get firebaseOptions {
  const apiKey = String.fromEnvironment('FIREBASE_API_KEY');
  const appId = String.fromEnvironment('FIREBASE_APP_ID');
  const sender = String.fromEnvironment('FIREBASE_SENDER_ID');
  const project = String.fromEnvironment('FIREBASE_PROJECT_ID');
  if (apiKey.isEmpty || appId.isEmpty || sender.isEmpty || project.isEmpty) return null;
  return const FirebaseOptions(apiKey: apiKey, appId: appId, messagingSenderId: sender, projectId: project);
}

/// Where servers send this phone's wake-ups (or, on Windows, the WNS channel, karar 0058).
class WakeAddress {
  const WakeAddress(this.kind, this.target, {this.p256dh, this.auth, this.device = 'Android'});
  final String kind; // fcm | unifiedpush | wns
  final String target;
  final String? p256dh, auth;
  /// The label servers show in the account's device list.
  final String device;

  Map<String, dynamic> toParams() => {
        'kind': kind,
        'target': target,
        if (p256dh != null && auth != null) 'p256dh': p256dh,
        if (p256dh != null && auth != null) 'auth': auth,
        'device': device,
      };
}

class Mobile {
  static const _ch = MethodChannel('magnup/android');

  WakeAddress? address;

  /// A short line for the settings page: how notifications reach this phone.
  String status = '';
  void Function()? onChange;
  bool _fcmListening = false;

  /// Android's API level (0 until known); filled in by [start].
  int androidSdk = 0;

  /// A call push reached the running app (karar 0053 §B.5). The Android side has already
  /// shown the incoming call notification when the app was not in front.
  void Function(CallPush p)? onCallPush;

  void _pushBody(List<int>? body) {
    final p = CallPush.fromBytes(body);
    if (p != null) {
      onCallPush?.call(p);
    } else {
      fetchPending(foreground: true);
    }
  }

  /// Picks the way per `mode` ('auto' | 'unifiedpush' | 'off'); `distributor` is the
  /// UnifiedPush app the user chose (null: the saved or default one).
  Future<void> start(String mode, String? distributor, {required void Function(WakeAddress? a) onAddress}) async {
    if (!isAndroid) return;
    if (androidSdk == 0) {
      try {
        androidSdk = await _ch.invokeMethod<int>('sdk') ?? 0;
      } catch (_) {}
    }
    void set(WakeAddress? a, String st) {
      address = a;
      status = st;
      onAddress(a);
      onChange?.call();
    }

    if (mode == 'off') {
      try {
        await _up.unregister(_upInstance);
      } catch (_) {}
      set(null, l10n.pushStatusOff);
      return;
    }
    if (mode == 'auto') {
      final t = await _fcmToken(onRefresh: (t) => set(WakeAddress('fcm', t), l10n.pushStatusFcm));
      if (t != null) {
        set(WakeAddress('fcm', t), l10n.pushStatusFcm);
        return;
      }
    }
    // UnifiedPush: a distributor app (ntfy, Sunup, NextPush…) delivers the wake-ups.
    final list = await distributors();
    final saved = await _up.getDistributor();
    final pick = distributor ?? saved ?? (list.isNotEmpty ? list.first : null);
    if (pick == null) {
      set(
        null,
        firebaseOptions == null
            ? l10n.pushStatusNoDistributor
            : l10n.pushStatusNoWay,
      );
      return;
    }
    await _upInit(
      onNewEndpoint: (e) => set(WakeAddress('unifiedpush', e.url, p256dh: e.pubKeySet?.pubKey, auth: e.pubKeySet?.auth), 'UnifiedPush ($pick)'),
      onUnregistered: () => set(null, l10n.pushStatusUnregistered),
      onFailed: (r) => set(null, l10n.pushStatusFailed('$r')),
      onMessage: _pushBody,
    );
    await _up.saveDistributor(pick);
    await _up.register(_upInstance, [], 'Magnup', null);
    status = l10n.pushStatusWaiting(pick);
    onChange?.call();
  }

  /// "Delete everything": the wake-up address is dropped (a new one is made on the next
  /// [start]) and the saved push keys are deleted.
  Future<void> forget() async {
    if (!isAndroid) return;
    try {
      await _up.unregister(_upInstance);
    } catch (_) {}
    try {
      if (firebaseOptions != null && Firebase.apps.isNotEmpty) await FirebaseMessaging.instance.deleteToken();
    } catch (_) {}
    address = null;
    try {
      final f = await _credsFile();
      if (f.existsSync()) f.deleteSync();
    } catch (_) {}
    await _syncCallKeys(const {});
  }

  /// Sends the saved call keys to the Android side (at start).
  Future<void> syncCallKeys() async => _syncCallKeys(await loadCreds());

  Future<String?> _fcmToken({required void Function(String) onRefresh}) async {
    final opts = firebaseOptions;
    if (opts == null) return null;
    try {
      if (Firebase.apps.isEmpty) await Firebase.initializeApp(options: opts);
      final fm = FirebaseMessaging.instance;
      final t = await fm.getToken().timeout(const Duration(seconds: 15));
      if (t == null) return null;
      if (!_fcmListening) {
        _fcmListening = true;
        fm.onTokenRefresh.listen(onRefresh);
        FirebaseMessaging.onMessage.listen((m) {
          final p = CallPush.fromMap(m.data);
          if (p != null) {
            onCallPush?.call(p);
          } else {
            fetchPending(foreground: true);
          }
        });
      }
      return t;
    } catch (_) {
      return null; // no Google services on this phone
    }
  }

  Future<List<String>> distributors() async {
    if (!isAndroid) return [];
    try {
      return await _up.getDistributors([]);
    } catch (_) {
      return [];
    }
  }

  /// The ongoing notification that keeps the connection (always-connected, voice).
  /// `screen`: the screen is being shared (a "mediaProjection" service, karar 0050 §H).
  /// `ptt`: listening to a telsiz channel (karar 0051 §B): a "mediaPlayback" service whose
  /// notification has a stop button (see [listen]). `nearby`: Yakındakiler (§A).
  /// `keep`: "always connected" is on (the Android side keeps the connection through
  /// reboots and checks it while the phone sleeps only then).
  Future<void> service(bool on, {String title = 'Magnup', String text = '', bool voice = false, bool screen = false, bool nearby = false, bool ptt = false, bool keep = false}) async {
    if (!isAndroid) return;
    try {
      if (on) {
        await _ch.invokeMethod('service.start', {'title': title, 'text': text, 'voice': voice, 'screen': screen, 'nearby': nearby, 'ptt': ptt, 'keep': keep});
      } else {
        await _ch.invokeMethod('service.stop');
      }
    } catch (_) {}
  }

  /// Calls from the Android side: the stop button of the telsiz notification, a lost
  /// audio focus (a phone call starts while a clip plays), the phone's network changed
  /// (Wi-Fi ↔ mobile), and a button of the incoming call notification while the app runs.
  void listen({
    required void Function() onPttStop,
    required void Function(bool transient) onFocusLost,
    required void Function() onFocusGained,
    void Function()? onNetChanged,
    void Function(CallPush p, String action, String? shownFor)? onCallAction,
    void Function(bool on)? onPip,
    void Function(String action, String account, int id, Map<dynamic, dynamic> args)? onTelecom,
    void Function()? onKeepAlive,
  }) {
    if (!isAndroid) return;
    _ch.setMethodCallHandler((call) async {
      switch (call.method) {
        case 'ptt.stop':
          onPttStop();
        case 'ptt.focusLost':
          final a = call.arguments;
          onFocusLost(a is Map && a['transient'] == true);
        case 'ptt.focusGained':
          onFocusGained();
        case 'net.changed':
          onNetChanged?.call();
        case 'call.action':
          final a = call.arguments;
          final p = a is Map ? CallPush.fromMap(a) : null;
          if (p != null) onCallAction?.call(p, '${(a as Map)['action'] ?? 'open'}', _shownFor(a));
        case 'pip.changed':
          final a = call.arguments;
          onPip?.call(a is Map && a['on'] == true);
        // 4.2.2: Android's call system: hang up / hold / mute from a Bluetooth headset, a
        // car or a phone call coming in, and where the sound went.
        case 'telecom.action':
          final a = call.arguments;
          if (a is Map) {
            final id = int.tryParse('${a['call_id'] ?? ''}');
            onTelecom?.call('${a['action'] ?? ''}', '${a['account'] ?? ''}', id ?? 0, a);
          }
        case 'keepalive':
          onKeepAlive?.call();
      }
      return null;
    });
  }

  /// The language chosen in Settings (null: the device's), for the texts the Android side
  /// shows without Flutter (incoming call, background service).
  Future<void> setLocale(String? tag) => _invoke('locale', {'tag': tag});

  Future<T?> _invoke<T>(String method, [Object? args]) async {
    if (!isAndroid) return null;
    try {
      return await _ch.invokeMethod<T>(method, args);
    } catch (_) {
      return null;
    }
  }

  /// The app was opened by the incoming call notification: which call, which button
  /// ('answer', 'decline', or 'open' for the notification itself) and the account the
  /// notification was shown for. Asked once at start.
  Future<(CallPush, String, String?)?> callLaunch() async {
    final a = await _invoke<Map<dynamic, dynamic>>('call.launch');
    final p = CallPush.fromMap(a);
    return p == null ? null : (p, '${a!['action'] ?? 'open'}', _shownFor(a));
  }

  /// 4.2.1: Dart runs without a screen (Android started it in the background: the
  /// connection service came back after the process was killed, a reboot or an update, or
  /// a call was declined from its notification). The app then counts as in the background.
  Future<bool> headless() async => await _invoke<bool>('engine.headless') ?? false;

  /// The account the Android side showed a call notification for (4.2). Only in its own
  /// token-checked intents, never in a push (so not part of [CallPush]).
  static String? _shownFor(Map<dynamic, dynamic> a) {
    final v = a['account'];
    return v is String && v.isNotEmpty ? v : null;
  }

  /// Rings with the full-screen call notification (a call that arrived over the open
  /// connection while the app is in the background); the same call from a push replaces it.
  /// `account` lets only that account's call_end take the notification away.
  /// Returns whether Android let it ring (false: notifications are off for the app).
  Future<bool> callShow(CallPush p, {String? account}) async => await _invoke<bool>('call.show', {...p.toMap(), if (account != null) 'account': account}) ?? false;

  /// Can an incoming call notification ring at all (4.2)? "ok", "denied" (notifications
  /// are off for Magnup, or Android 13+ was not given the permission), "channel" (the
  /// "Incoming calls" category is off). An older Android side answers nothing: "ok".
  Future<String> notificationState() async => await _invoke<String>('notif.state') ?? 'ok';

  /// Picture in picture (4.2): while on, leaving the app (home button, gesture) shrinks it
  /// into a small window instead of hiding it.
  Future<void> setPip(bool on) => _invoke<void>('pip.auto', {'on': on});

  /// Opens Magnup's notification settings.
  Future<void> openNotificationSettings() => _invoke<void>('notif.open');

  /// Takes `account`'s incoming call notification away (answered, declined, ended).
  Future<void> callCancel(int id, {String? account}) => _invoke<void>('call.cancel', {'id': id, if (account != null) 'account': account});

  /// While a call rings or runs, the app may show over the lock screen and wake it.
  Future<void> lockScreen(bool on) => _invoke<void>('lockscreen', {'on': on});

  /// Earpiece audio calls: the proximity sensor turns the screen off near the ear.
  Future<void> proximity(bool on) => _invoke<void>('proximity', {'on': on});

  /// Android 14+: may incoming calls fill the screen (USE_FULL_SCREEN_INTENT)?
  Future<bool> fullScreenAllowed() async => await _invoke<bool>('fsi.allowed') ?? true;

  /// Opens the system page where full-screen calls are allowed for Magnup.
  Future<void> askFullScreen() => _invoke<void>('fsi.ask');

  /// Android 12+: Bluetooth headsets in calls need the "nearby devices" permission. Asks
  /// once if needed; returns whether it is granted now.
  Future<bool> askBluetooth() async => await _invoke<bool>('perm.bluetooth') ?? false;

  /// Asks for the microphone (and, for a video call, the camera) and waits for the answer
  /// (5.3.1): "granted", "denied", "blocked" (Android does not ask again) or "none" (the app
  /// has no window to ask in).
  Future<String> askMic({bool camera = false}) async {
    if (!isAndroid) return 'granted';
    return await _invoke<String>('perm.media', {'camera': camera}) ?? (await micGranted() ? 'granted' : 'none');
  }

  /// Is the microphone allowed? Without asking.
  Future<bool> micGranted() async => await _invoke<bool>('perm.mic') ?? true;

  /// Magnup's page in Android's settings, where permissions are changed.
  Future<void> openAppSettings() => _invoke<void>('app.settings');

  /// Sends the app back behind (after declining a call from the notification).
  Future<void> toBack() => _invoke<void>('task.back');

  /// While a telsiz clip plays, other apps' sound is lowered (transient audio focus).
  /// Returns false when Android refused it (for example during a call): do not play then.
  Future<bool> audioFocus(bool on) async {
    if (!isAndroid) return true;
    try {
      return await _ch.invokeMethod<bool>('audio.focus', {'on': on}) ?? true;
    } catch (_) {
      return true;
    }
  }

  /// The phone's sound with the screen share (Android 10+, karar 0050 §H). Returns null,
  /// or an error code: api (older Android), permission, projection, webrtc, record.
  Future<String?> screenAudio(bool on) async {
    if (!isAndroid) return 'api';
    try {
      if (!on) {
        await _ch.invokeMethod('screenAudio.stop');
        return null;
      }
      return await _ch.invokeMethod<String?>('screenAudio.start');
    } catch (_) {
      return 'record';
    }
  }

  /// While the phone's sound is shared, muting silences only the microphone's part.
  Future<void> screenAudioMic(bool open) async {
    try {
      await _ch.invokeMethod('screenAudio.mic', {'open': open});
    } catch (_) {}
  }

  Future<bool> batteryIgnored() async {
    if (!isAndroid) return true;
    try {
      return await _ch.invokeMethod<bool>('battery.ignored') ?? false;
    } catch (_) {
      return false;
    }
  }

  Future<void> askBattery() async {
    try {
      await _ch.invokeMethod('battery.ask');
    } catch (_) {}
  }

  /// 4.2.2: makes sure the phone's microphone is not muted system-wide (Android keeps that
  /// setting after the app that set it is gone). Returns whether it had been muted.
  Future<bool> audioUnmute() async => await _invoke<bool>('audio.unmute') ?? false;

  // ---- Android's call system (Telecom, self-managed; 4.2.2, docs/ANDROID-ARAMA.md)

  /// Our outgoing call rings at the other end: Android learns we are in a call (a phone
  /// call coming in then puts ours on hold instead of fighting for the microphone).
  Future<void> telecomOutgoing(String account, int id, String peer, bool video) =>
      _invoke<void>('telecom.outgoing', {'account': account, 'call_id': '$id', 'peer': peer, 'video': video});

  /// The call is answered and talking (either direction).
  Future<void> telecomActive(String account, int id, String peer, bool video, bool incoming) =>
      _invoke<void>('telecom.active', {'account': account, 'call_id': '$id', 'peer': peer, 'video': video, 'incoming': incoming});

  /// The call is over: `reason` is local, remote, missed, rejected, elsewhere or error.
  Future<void> telecomEnd(String account, int id, String reason) =>
      _invoke<void>('telecom.end', {'account': account, 'call_id': '$id', 'reason': reason});

  /// The output the call's sound should use (earpiece, speaker, bluetooth, wired-headset).
  /// Settings → Phone: use Android's call system (Telecom) or not (4.2.2).
  Future<void> telecomEnable(bool on) => _invoke<void>('telecom.enable', {'on': on});

  Future<void> telecomRoute(String route) => _invoke<void>('telecom.route', {'route': route});

  /// 4.2.3, call diagnostics: whether Telecom is wanted, supported and registered, its live
  /// calls with their state, and the phone's audio mode, microphone mute and output.
  Future<Map<String, Object?>> telecomInfo() async {
    final m = await _invoke<Map<dynamic, dynamic>>('telecom.info');
    return {for (final e in (m ?? const {}).entries) '${e.key}': e.value};
  }

  /// 4.2.2: a short keep-alive while the phone sleeps with "always connected" on: the
  /// Android side wakes Dart every few minutes ([listen]'s `onKeepAlive`) and keeps the CPU
  /// awake for the given time while Dart checks its connections.
  Future<void> keepAwake(int seconds) => _invoke<void>('wake.hold', {'seconds': seconds});
}

// ---------------------------------------------------------------- saved keys

Future<File> _credsFile() async => File('${await plat.appDataDir()}${Platform.pathSeparator}push.json');

/// Per account: {server, name, device, key}. Read by the background handlers too.
Future<Map<String, dynamic>> loadCreds() async {
  try {
    final f = await _credsFile();
    if (!f.existsSync()) return {};
    return (jsonDecode(f.readAsStringSync()) as Map<String, dynamic>?) ?? {};
  } catch (_) {
    return {};
  }
}

Future<void> saveCred(String account, Map<String, dynamic>? cred) async {
  final all = await loadCreds();
  if (cred == null) {
    all.remove(account);
  } else {
    all[account] = cred;
  }
  final f = await _credsFile();
  f.writeAsStringSync(jsonEncode(all));
  await _syncCallKeys(all);
}

/// Deletes the saved push keys (Windows: "delete everything"; Android uses [Mobile.forget]).
Future<void> deleteCreds() async {
  try {
    final f = await _credsFile();
    if (f.existsSync()) f.deleteSync();
  } catch (_) {}
}

/// The Android side checks call pushes itself (it rings with the app closed): it keeps
/// a copy of each account's call key (4.1, PROTOCOL §36) in the app's private storage.
Future<void> _syncCallKeys(Map<String, dynamic> all) async {
  if (!isAndroid) return;
  final keys = <String, String>{
    for (final e in all.entries)
      if (e.value is Map && (e.value as Map)['call_key'] is String) e.key: (e.value as Map)['call_key'] as String,
  };
  try {
    await const MethodChannel('magnup/android').invokeMethod<void>('call.keys', {'keys': keys});
  } catch (_) {
    // A background isolate has no such channel; the app sends them again when it starts.
  }
}

/// In a background isolate (push with the app closed): the language chosen in Settings
/// (`ui_prefs.json` → `locale`, see AppState), not only the device's.
Future<void> applySavedLocale() async {
  try {
    final f = File('${await plat.appDataDir()}${Platform.pathSeparator}ui_prefs.json');
    if (!f.existsSync()) return;
    final tag = (jsonDecode(f.readAsStringSync()) as Map<String, dynamic>?)?['locale'];
    if (tag is String && tag.isNotEmpty) L10n.set(Locale(tag));
  } catch (_) {}
}

// ---------------------------------------------------------------- fetching

bool _fetching = false;
final _bgNotifier = FlutterLocalNotificationsPlugin();
bool _bgReady = false;

/// Asks every server this phone is registered with for waiting messages and shows them.
/// `foreground`: the app is running (its own notification code may already have them).
Future<void> fetchPending({bool foreground = false}) async {
  if (_fetching) return;
  _fetching = true;
  try {
    final creds = await loadCreds();
    if (creds.isEmpty) return;
    if (!foreground) await applySavedLocale();
    if (!_bgReady) {
      await _bgNotifier.initialize(settings: notificationSettings);
      await _bgNotifier.resolvePlatformSpecificImplementation<AndroidFlutterLocalNotificationsPlugin>()?.createNotificationChannel(messagesChannel);
      _bgReady = true;
    }
    final client = HttpClient()..connectionTimeout = const Duration(seconds: 10);
    // Every server on its own, at the same time and each with a deadline: a slow or
    // hostile server cannot hold up the others' notifications.
    final changes = <String, Map<String, dynamic>?>{};
    await Future.wait([
      for (final e in creds.entries)
        _fetchOne(client, e.key, e.value as Map<String, dynamic>, changes).timeout(_fetchDeadline, onTimeout: () {}),
    ]);
    client.close(force: true);
    for (final c in changes.entries) {
      await saveCred(c.key, c.value);
    }
  } finally {
    _fetching = false;
  }
}

const _fetchDeadline = Duration(seconds: 30);

/// The most a /api/push/pending reply may hold.
const pendingReplyMax = 256 * 1024;

/// One server's waiting messages. `changes` collects what to write back to push.json.
Future<void> _fetchOne(HttpClient client, String account, Map<String, dynamic> c, Map<String, Map<String, dynamic>?> changes) async {
  try {
    final req = await client.postUrl(Uri.parse('${c['server']}/api/push/pending'));
    req.headers.set('authorization', 'Push ${c['device']}.${c['key']}');
    final res = await req.close().timeout(const Duration(seconds: 15));
    if (res.statusCode == 404) {
      changes[account] = null; // the server forgot this phone; the app re-registers
      return;
    }
    final raw = await readCapped(res, max: pendingReplyMax, timeout: const Duration(seconds: 15));
    if (res.statusCode != 200) return;
    final j = jsonDecode(utf8.decode(raw, allowMalformed: true)) as Map<String, dynamic>;
    final server = (j['server'] as String?) ?? (c['name'] as String? ?? '');
    var shown = 0;
    for (final it in (j['items'] as List<dynamic>? ?? []).whereType<Map<String, dynamic>>().take(50)) {
      // A customer's message in a support workspace (5.0): one notification per
      // conversation, opening it; its ids never meet a chat message's.
      if (it['type'] == 'support') {
        final conv = it['conversation'];
        if (conv is! num) continue;
        await _bgNotifier.show(
          id: 0x40000000 | (conv.toInt() & 0x3fffffff),
          title: it['from'] as String? ?? '',
          body: it['text'] as String? ?? '',
          notificationDetails: details(NotificationRouter.groupOf(account), tag: NotificationRouter.groupOf(account)),
          payload: NotifTarget(account: account, buffer: '~support', msgid: 'c${conv.toInt()}').encode(),
        );
        shown++;
        continue;
      }
      final dm = it['dm'] == true;
      final target = it['target'] as String? ?? '';
      final from = it['from'] as String? ?? '';
      final title = dm ? from : '$from · $target';
      final buffer = dm ? (target.startsWith('@') ? target.substring(1) : target) : target;
      final id = it['id'];
      if (id is! num) continue;
      // A tap opens this conversation at this message (notification_router.dart).
      await _bgNotifier.show(
        id: id.toInt() & 0x7fffffff,
        title: title,
        body: it['text'] as String? ?? '',
        notificationDetails: details(NotificationRouter.groupOf(account), tag: NotificationRouter.groupOf(account)),
        payload: NotifTarget(account: account, buffer: buffer, msgid: '${id.toInt()}').encode(),
      );
      shown++;
    }
    // One summary per server: its notifications fold into one group.
    if (shown > 0) await showAndroidSummary(_bgNotifier, NotificationRouter.groupOf(account), title: server.isNotEmpty ? server : null);
    if (server.isNotEmpty && server != c['name']) changes[account] = {...c, 'name': server};
  } catch (_) {
    // offline, the server is down or its reply too slow or too large: the messages wait
    // there for the next wake-up
  }
}

/// FCM with the app closed (registered in `main`).
@pragma('vm:entry-point')
Future<void> firebaseBackground(RemoteMessage message) async {
  WidgetsFlutterBinding.ensureInitialized();
  final opts = firebaseOptions;
  if (opts != null && Firebase.apps.isEmpty) await Firebase.initializeApp(options: opts);
  // A call push was already shown by the Android side (CallPushReceiver).
  if (CallPush.fromMap(message.data) != null) return;
  await fetchPending();
}

void registerFirebaseBackground() {
  if (!isAndroid || firebaseOptions == null) return;
  FirebaseMessaging.onBackgroundMessage(firebaseBackground);
}

/// `main(['--unifiedpush-bg'])`: started by the UnifiedPush service with the app closed.
/// No window; just answer the wake-up.
Future<void> unifiedPushBackground() async {
  WidgetsFlutterBinding.ensureInitialized();
  await _upInit(
    // A call push was already shown by the Android side (MagnupPushService); a plain
    // wake-up fetches the waiting messages.
    onMessage: (body) {
      if (CallPush.fromBytes(body) == null) fetchPending();
    },
    // A new address while closed: forget the old keys so the app registers it on start.
    onNewEndpoint: (_) async {
      final f = await _credsFile();
      if (f.existsSync()) f.deleteSync();
    },
  );
}
