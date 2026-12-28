// Web build: no phone notifications or background service (see mobile.dart). The push
// keys (Web Push, 4.2.3) are kept in the browser's storage.

import 'dart:convert';

import 'call_push.dart';
import 'plat/plat.dart' as plat;

bool get isAndroid => false;

class WakeAddress {
  const WakeAddress(this.kind, this.target, {this.p256dh, this.auth, this.device = 'Android'});
  final String kind;
  final String target;
  final String? p256dh, auth;
  final String device;
  Map<String, dynamic> toParams() => {'kind': kind, 'target': target};
}

class Mobile {
  WakeAddress? address;
  String status = '';
  void Function()? onChange;
  int androidSdk = 0;
  Future<void> start(String mode, String? distributor, {required void Function(WakeAddress? a) onAddress}) async {}
  Future<List<String>> distributors() async => [];
  Future<void> service(bool on, {String title = 'Magnup', String text = '', bool voice = false, bool screen = false, bool nearby = false, bool ptt = false, bool keep = false}) async {}
  void Function(CallPush p)? onCallPush;
  void listen({
    required void Function() onPttStop,
    required void Function(bool transient) onFocusLost,
    required void Function() onFocusGained,
    void Function()? onNetChanged,
    void Function(CallPush p, String action, String? shownFor)? onCallAction,
    void Function(bool on)? onPip,
    void Function(String action, String account, int id, Map<dynamic, dynamic> args)? onTelecom,
    void Function()? onKeepAlive,
  }) {}
  Future<(CallPush, String, String?)?> callLaunch() async => null;
  Future<bool> headless() async => false;
  Future<bool> callShow(CallPush p, {String? account}) async => false;
  Future<String> notificationState() async => 'ok';
  Future<void> setPip(bool on) async {}
  Future<void> openNotificationSettings() async {}
  Future<void> syncCallKeys() async {}
  Future<void> callCancel(int id, {String? account}) async {}
  Future<void> lockScreen(bool on) async {}
  Future<void> proximity(bool on) async {}
  Future<bool> fullScreenAllowed() async => true;
  Future<void> askFullScreen() async {}
  Future<void> setLocale(String? tag) async {}
  Future<bool> askBluetooth() async => false;
  Future<String> askMic({bool camera = false}) async => 'granted';
  Future<bool> micGranted() async => true;
  Future<void> openAppSettings() async {}
  Future<void> toBack() async {}
  Future<void> forget() async {}
  /// Browsers have no audio focus: always granted.
  Future<bool> audioFocus(bool on) async => true;
  Future<String?> screenAudio(bool on) async => 'api';
  Future<void> screenAudioMic(bool open) async {}
  Future<bool> batteryIgnored() async => true;
  Future<void> askBattery() async {}
  Future<bool> audioUnmute() async => false;
  Future<void> telecomOutgoing(String account, int id, String peer, bool video) async {}
  Future<void> telecomActive(String account, int id, String peer, bool video, bool incoming) async {}
  Future<void> telecomEnd(String account, int id, String reason) async {}
  Future<void> telecomEnable(bool on) async {}

  Future<void> telecomRoute(String route) async {}
  Future<Map<String, Object?>> telecomInfo() async => const {};
  Future<void> keepAwake(int seconds) async {}
}

const _credsFile = 'push.json';

/// Per account: {server, name, device, key, call_key}: this browser's Web Push
/// registration with each server (notifier_web.dart, AppState._pushRegister).
Future<Map<String, dynamic>> loadCreds() async {
  try {
    final t = plat.readText(_credsFile);
    if (t == null) return {};
    return (jsonDecode(t) as Map<String, dynamic>?) ?? {};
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
  plat.writeText(_credsFile, jsonEncode(all));
}

Future<void> deleteCreds() async => plat.deleteFile(_credsFile);
Future<void> fetchPending({bool foreground = false}) async {}
void registerFirebaseBackground() {}
Future<void> unifiedPushBackground() async {}
