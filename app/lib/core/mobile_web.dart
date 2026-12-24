// Web build: no phone notifications or background service (see mobile.dart).

import 'call_push.dart';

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
  Future<void> service(bool on, {String title = 'Magnup', String text = '', bool voice = false, bool screen = false, bool nearby = false, bool ptt = false}) async {}
  void Function(CallPush p)? onCallPush;
  void listen({
    required void Function() onPttStop,
    required void Function(bool transient) onFocusLost,
    required void Function() onFocusGained,
    void Function()? onNetChanged,
    void Function(CallPush p, String action, String? shownFor)? onCallAction,
    void Function(bool on)? onPip,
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
  Future<void> toBack() async {}
  Future<void> forget() async {}
  /// Browsers have no audio focus: always granted.
  Future<bool> audioFocus(bool on) async => true;
  Future<String?> screenAudio(bool on) async => 'api';
  Future<void> screenAudioMic(bool open) async {}
  Future<bool> batteryIgnored() async => true;
  Future<void> askBattery() async {}
}

Future<Map<String, dynamic>> loadCreds() async => {};
Future<void> saveCred(String account, Map<String, dynamic>? cred) async {}
Future<void> deleteCreds() async {}
Future<void> fetchPending({bool foreground = false}) async {}
void registerFirebaseBackground() {}
Future<void> unifiedPushBackground() async {}
