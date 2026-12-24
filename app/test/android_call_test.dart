import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/mobile.dart';
import 'package:magnup/core/models.dart';

/// The Dart side of the Android call glue (4.2.1, docs/ANDROID-ARAMA.md), against a mocked
/// `magnup/android` channel.
void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const ch = MethodChannel('magnup/android');
  final calls = <MethodCall>[];
  var headless = false;

  setUp(() {
    debugAndroid = true;
    calls.clear();
    headless = false;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(ch, (c) async {
      calls.add(c);
      return switch (c.method) {
        'engine.headless' => headless,
        'call.show' => true,
        'call.launch' => {
            'action': 'decline',
            'account': 'a',
            'type': 'call',
            'call_id': '12',
            'from': 'ece',
            'from_name': '',
            'video': 'true',
            'server': 'https://one.example',
            'mac': '',
          },
        _ => null,
      };
    });
  });

  tearDown(() {
    debugAndroid = null;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(ch, null);
  });

  AppState app() {
    final a = AppState()..soundEnabled = false;
    a.sessions['a'] = AccountSession(AccountInfo(
      id: 'a',
      name: 'one.example',
      autoconnect: false,
      settings: ServerSettings(host: 'one.example', nick: 'deniz'),
      magnup: MagnupSettings(server: 'https://one.example', username: 'deniz'),
    ))
      ..nick = 'deniz'
      ..state = ConnState.connected;
    a.debugCore = (_) => {'ok': true};
    return a;
  }

  Future<void> settle() => Future<void>.delayed(const Duration(milliseconds: 20));

  test('engine.headless is asked on the channel', () async {
    expect(await Mobile().headless(), isFalse);
    headless = true;
    expect(await Mobile().headless(), isTrue);
  });

  test('a launch from the notification carries its button and account', () async {
    final l = await Mobile().callLaunch();
    expect(l, isNotNull);
    expect(l!.$1.callId, 12);
    expect(l.$1.video, isTrue);
    expect(l.$2, 'decline');
    expect(l.$3, 'a');
  });

  test('leaving the app while the ringing card is up rings with the call notification; back in front takes it away', () async {
    final a = app();
    final s = a.sessions['a']!;
    a.debugMagnupEvent(s, 'call.ringing', {'id': 9, 'room': 'call:9', 'from': 'ece', 'to': 'deniz', 'video': true});
    expect(a.call?.state, 'ringing');
    calls.clear();
    a.setActive(false);
    a.setVisible(false);
    await settle();
    final show = calls.where((c) => c.method == 'call.show').toList();
    expect(show, hasLength(1));
    final args = (show.single.arguments as Map).cast<String, dynamic>();
    expect(args['call_id'], '9');
    expect(args['from'], 'ece');
    expect(args['account'], 'a');
    expect(args['video'], 'true');
    calls.clear();
    a.setActive(true);
    a.setVisible(true);
    await settle();
    expect(calls.where((c) => c.method == 'call.cancel').map((c) => (c.arguments as Map)['id']), [9]);
  });

  test('leaving during an outgoing call does not show an incoming call notification', () async {
    final a = app();
    final s = a.sessions['a']!;
    a.debugMagnupEvent(s, 'call.state', {'id': 4, 'room': 'call:4', 'state': 'ringing', 'to': 'ece'});
    calls.clear();
    a.setActive(false);
    a.setVisible(false);
    await settle();
    expect(calls.where((c) => c.method == 'call.show'), isEmpty);
  });
}
