import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';

/// The call flow against a fake server connection (karar 0054 §2: "the call ends as soon
/// as the other side answers"). There is no WebRTC in tests, so every connection attempt
/// fails after `voice.join` succeeds, which is exactly a slow or failed early connection.
void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  AccountSession account() => AccountSession(AccountInfo(
        id: 'a',
        name: 'one.example',
        autoconnect: false,
        settings: ServerSettings(host: 'one.example', nick: 'deniz'),
        magnup: MagnupSettings(server: 'https://one.example', username: 'deniz'),
      ))
        ..nick = 'deniz'
        ..state = ConnState.connected;

  /// An app whose requests go to `answer` (method, params) -> reply (null: an error);
  /// call and voice requests are recorded by method name.
  (AppState, AccountSession, List<String>) fakeApp(Map<String, dynamic>? Function(String m, Map<String, dynamic> p) answer) {
    final app = AppState()..soundEnabled = false;
    final s = account();
    app.sessions['a'] = s;
    final sent = <String>[];
    app.debugCore = (cmd) {
      if (cmd['cmd'] == 'magnup_request') {
        final m = cmd['m'] as String;
        if (m.startsWith('call.') || m.startsWith('voice.')) sent.add(m);
        final r = answer(m, (cmd['p'] as Map).cast<String, dynamic>());
        Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, cmd['req'] as int, r ?? {}, err: r == null ? {'code': 'bad_request', 'msg': 'no'} : null));
      }
      return {'ok': true};
    };
    return (app, s, sent);
  }

  Map<String, dynamic>? server(String m, Map<String, dynamic> p) => switch (m) {
        'call.start' => {'id': 7, 'room': 'call:7', 'from': 'deniz', 'to': 'ece', 'video': false, 'online': true},
        'voice.join' => {'ice_servers': [], 'participants': [], 'trickle': false},
        _ => {},
      };

  Future<void> settle() => Future<void>.delayed(const Duration(milliseconds: 50));

  test('a failed early connection of the caller does not hang up; the call joins once answered', () async {
    final (app, s, sent) = fakeApp(server);
    expect(await app.startCall('a', 'ece'), isNull);
    await settle();
    expect(sent, contains('voice.join'));
    // 4.0.0 said `voice.leave` here: on a 4.0 server that cancels a ringing call (and
    // ends an answered one).
    expect(sent, isNot(contains('voice.leave')));
    expect(sent, isNot(contains('call.end')));
    expect(app.call?.state, 'ringing');
    expect(app.voice.active, isFalse);
    // Answered: the caller joins again (a full join this time).
    sent.clear();
    app.debugMagnupEvent(s, 'call.state', {'id': 7, 'room': 'call:7', 'state': 'active'});
    await settle();
    expect(app.call?.state, 'active');
    expect(sent.first, 'voice.join');
    expect(sent, isNot(contains('call.end')));
  });

  test('a refused early join (server before 4.0) stays quiet too', () async {
    final (app, _, sent) = fakeApp((m, p) => m == 'voice.join' ? null : server(m, p));
    expect(await app.startCall('a', 'ece'), isNull);
    await settle();
    expect(sent, isNot(contains('voice.leave')));
    expect(app.call?.state, 'ringing');
    expect(app.voice.error, isNull);
  });

  test('the callee answers, then joins', () async {
    final (app, s, sent) = fakeApp(server);
    app.debugMagnupEvent(s, 'call.ringing', {'id': 9, 'room': 'call:9', 'from': 'ece', 'to': 'deniz', 'video': false});
    expect(app.call?.incoming, isTrue);
    await app.acceptCall();
    await settle();
    expect(sent.take(2), ['call.accept', 'voice.join']);
    expect(sent, isNot(contains('call.end')));
    expect(app.call?.state, 'active');
  });
}
