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

  test('4.2.3: an answer that arrives before the call.start reply is read still makes the call active', () async {
    final (app, s, sent) = fakeApp((m, p) => m == 'call.start' ? null : server(m, p));
    // The server's reply and the callee's instant answer come in one batch: the event is
    // read first, while `call.start` still waits for its reply.
    app.debugCore = (cmd) {
      if (cmd['cmd'] == 'magnup_request') {
        final m = cmd['m'] as String;
        sent.add(m);
        final req = cmd['req'] as int;
        if (m == 'call.start') {
          Future<void>.delayed(Duration.zero, () {
            app.debugMagnupEvent(s, 'call.state', {'id': 7, 'room': 'call:7', 'state': 'active'});
            app.debugMagnupReply(s, req, server(m, {})!);
          });
        } else {
          Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, req, server(m, {}) ?? {}));
        }
      }
      return {'ok': true};
    };
    expect(await app.startCall('a', 'ece'), isNull);
    await settle();
    expect(app.call?.state, 'active');
    expect(sent, contains('voice.join'));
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

  // 4.2 (karar 0061 §A.3): "the phone does not ring, even with the app open". A call whose
  // end the app never heard (its connection was down when it ended) stayed in `call` for
  // ever, and every later `call.ringing` was dropped as "busy".

  test('a call whose end was missed does not block the next ring', () async {
    final (app, s, _) = fakeApp(server);
    app.debugMagnupEvent(s, 'call.ringing', {'id': 9, 'room': 'call:9', 'from': 'ece', 'to': 'deniz', 'video': false});
    await app.acceptCall();
    await settle();
    expect(app.call?.state, 'active');
    // The end of call 9 is lost; the same server rings again: it rings only people who
    // are in no call there, so call 9 is over.
    app.debugMagnupEvent(s, 'call.ringing', {'id': 10, 'room': 'call:10', 'from': 'can', 'to': 'deniz', 'video': true});
    expect(app.call?.id, 10);
    expect(app.call?.incoming, isTrue);
    expect(app.call?.state, 'ringing');
  });

  test('a ringing call its server does not repeat after ready is gone', () async {
    AppState.callConfirmWait = const Duration(milliseconds: 40);
    final (app, s, _) = fakeApp(server);
    app.debugMagnupEvent(s, 'call.ringing', {'id': 11, 'room': 'call:11', 'from': 'ece', 'to': 'deniz', 'video': false});
    // Reconnected: the server repeats a call that still rings…
    app.debugCallAfterReady(s, {'server': {'version': '4.2.0'}});
    await Future<void>.delayed(const Duration(milliseconds: 5));
    app.debugMagnupEvent(s, 'call.ringing', {'id': 11, 'room': 'call:11', 'from': 'ece', 'to': 'deniz', 'video': false});
    await settle();
    expect(app.call?.id, 11);
    // …and says nothing about one that ended meanwhile.
    app.debugCallAfterReady(s, {'server': {'version': '4.2.0'}});
    await settle();
    expect(app.call, isNull);
  });

  test('an answered call no longer in its room after ready is gone', () async {
    final (app, s, _) = fakeApp(server);
    app.debugMagnupEvent(s, 'call.ringing', {'id': 12, 'room': 'call:12', 'from': 'ece', 'to': 'deniz', 'video': false});
    await app.acceptCall();
    await settle();
    expect(app.call?.state, 'active');
    app.debugCallAfterReady(s, {'voice_active': {'room': 'call:12', 'call_id': 12}});
    expect(app.call?.id, 12, reason: 'still in its room on the server');
    app.debugCallAfterReady(s, {'voice_active': null});
    expect(app.call, isNull);
  });

  test('a ringing call stops by itself when its end never comes', () async {
    AppState.callRingLimit = const Duration(milliseconds: 60);
    final (app, s, _) = fakeApp(server);
    app.debugMagnupEvent(s, 'call.ringing', {'id': 13, 'room': 'call:13', 'from': 'ece', 'to': 'deniz', 'video': false});
    expect(app.call?.id, 13);
    await Future<void>.delayed(const Duration(milliseconds: 120));
    expect(app.call, isNull);
    // And a new call can be made.
    expect(await app.startCall('a', 'ece'), isNull);
    AppState.callRingLimit = const Duration(seconds: 60);
  });

  test('a call to someone whose phone cannot be woken says so', () async {
    final (app, s, _) = fakeApp((m, p) => m == 'call.start' ? {'id': 14, 'room': 'call:14', 'from': 'deniz', 'to': 'ece', 'video': false, 'online': false, 'push': false} : server(m, p));
    expect(await app.startCall('a', 'ece'), isNull);
    expect(s.buffer('ece').lines.map((l) => l.text).join('\n'), contains('ece'));
    expect(s.buffer('ece').lines.where((l) => l.kind == LineKind.server), isNotEmpty);
  });
}
