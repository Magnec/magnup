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

  // ---- 4.2.2 (docs/ANDROID-ARAMA.md)

  List<Map<String, dynamic>> argsOf(String method) =>
      [for (final c in calls.where((c) => c.method == method)) (c.arguments as Map).cast<String, dynamic>()];

  test('the caller hangs up while it rings in the background: notification, ring and Telecom call all go', () async {
    final a = app();
    final s = a.sessions['a']!;
    a.setActive(false);
    a.setVisible(false);
    a.debugMagnupEvent(s, 'call.ringing', {'id': 21, 'room': 'call:21', 'from': 'ece', 'to': 'deniz', 'video': false});
    await settle();
    expect(argsOf('call.show').single['account'], 'a');
    expect(argsOf('call.show').single['call_id'], '21');
    calls.clear();
    a.debugMagnupEvent(s, 'call.state', {'id': 21, 'room': 'call:21', 'state': 'ended', 'reason': 'cancelled'});
    await settle();
    expect(a.call, isNull);
    // The same account and id the notification was shown for (the native key).
    final cancel = argsOf('call.cancel');
    expect(cancel, isNotEmpty);
    expect(cancel.first['id'], 21);
    expect(cancel.first['account'], 'a');
    final end = argsOf('telecom.end');
    expect(end, hasLength(1));
    expect(end.single['call_id'], '21');
    expect(end.single['account'], 'a');
    expect(end.single['reason'], 'missed');
  });

  test('answered on another device: the ringing here goes, Telecom hears "elsewhere"', () async {
    final a = app();
    final s = a.sessions['a']!;
    a.setActive(false);
    a.debugMagnupEvent(s, 'call.ringing', {'id': 22, 'room': 'call:22', 'from': 'ece', 'to': 'deniz', 'video': false});
    await settle();
    calls.clear();
    a.debugMagnupEvent(s, 'call.state', {'id': 22, 'room': 'call:22', 'state': 'answered_elsewhere'});
    await settle();
    expect(argsOf('call.cancel').map((m) => m['id']), contains(22));
    expect(argsOf('telecom.end').single['reason'], 'elsewhere');
  });

  test('the connections do not go to sleep while a call rings; they do after it', () async {
    final saved = AppState.backgroundSleep;
    AppState.backgroundSleep = const Duration(milliseconds: 30);
    addTearDown(() => AppState.backgroundSleep = saved);
    final a = app();
    final cmds = <String>[];
    a.debugCore = (c) {
      cmds.add('${c['cmd']}');
      return {'ok': true};
    };
    final s = a.sessions['a']!;
    a.debugMagnupEvent(s, 'call.ringing', {'id': 24, 'room': 'call:24', 'from': 'ece', 'to': 'deniz', 'video': false});
    a.setActive(false);
    await Future<void>.delayed(const Duration(milliseconds: 120));
    expect(cmds.where((c) => c == 'disconnect'), isEmpty, reason: 'the end of the call must still be able to arrive');
    a.debugMagnupEvent(s, 'call.state', {'id': 24, 'room': 'call:24', 'state': 'ended', 'reason': 'cancelled'});
    await Future<void>.delayed(const Duration(milliseconds: 120));
    expect(cmds.where((c) => c == 'disconnect'), isNotEmpty);
  });

  test('the link of a ringing call drops: it reconnects at once', () async {
    final a = app();
    final cmds = <String>[];
    a.debugCore = (c) {
      cmds.add('${c['cmd']}');
      return {'ok': true};
    };
    final s = a.sessions['a']!;
    a.setActive(false);
    a.debugMagnupEvent(s, 'call.ringing', {'id': 25, 'room': 'call:25', 'from': 'ece', 'to': 'deniz', 'video': false});
    cmds.clear();
    a.debugStatus(s, 'Reconnecting');
    expect(cmds, contains('disconnect'));
    // Not again within a few seconds (the core's own attempt is under way).
    cmds.clear();
    a.debugStatus(s, 'Reconnecting');
    expect(cmds, isNot(contains('disconnect')));
  });

  test('Telecom follows an outgoing call: dialing, active, ended by the other side', () async {
    final a = app();
    final s = a.sessions['a']!;
    a.call = CallInfo(accountId: 'a', id: 30, peer: 'ece', video: true, incoming: false, room: 'call:30');
    a.changed();
    await settle();
    expect(argsOf('telecom.outgoing').single, containsPair('call_id', '30'));
    expect(argsOf('telecom.outgoing').single, containsPair('video', true));
    a.call!.state = 'active';
    a.changed();
    await settle();
    expect(argsOf('telecom.active').single, containsPair('incoming', false));
    calls.clear();
    a.debugMagnupEvent(s, 'call.state', {'id': 30, 'room': 'call:30', 'state': 'ended', 'reason': 'ended'});
    await settle();
    expect(argsOf('telecom.end').single['reason'], 'remote');
    // Sent once.
    a.changed();
    await settle();
    expect(argsOf('telecom.end'), hasLength(1));
  });

  test('Telecom: hang up and hold from a headset or a phone call', () async {
    final a = app();
    a.call = CallInfo(accountId: 'a', id: 31, peer: 'ece', video: false, incoming: true, room: 'call:31');
    a.changed();
    // Another call's button does nothing.
    a.onTelecomAction('hangup', 'a', 99, const {});
    expect(a.call, isNotNull);
    a.onTelecomAction('hangup', 'a', 31, const {});
    await settle();
    expect(a.call, isNull);
    expect(argsOf('telecom.end').single['reason'], 'rejected');
  });

  test('Telecom: a headset answers while the app rings with its own card', () async {
    final a = app();
    final sent = <String>[];
    a.debugCore = (m) {
      if (m['cmd'] == 'magnup_request') sent.add('${m['m']}');
      return {'ok': true};
    };
    a.call = CallInfo(accountId: 'a', id: 32, peer: 'ece', video: false, incoming: true, room: 'call:32');
    a.changed();
    a.onTelecomAction('answer', 'a', 99, const {});
    expect(a.call!.answering, isFalse, reason: 'another call: nothing');
    a.onTelecomAction('answer', 'a', 32, const {});
    expect(a.call!.answering, isTrue);
    await settle();
    // Once only: a second answer does nothing.
    a.onTelecomAction('answer', 'a', 32, const {});
    await settle();
    expect(sent.where((m) => m == 'call.accept').length, lessThanOrEqualTo(1));
  });
}
