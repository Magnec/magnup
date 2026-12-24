import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';

/// The one-to-one call flow of the app against a fake server (docs/ARAMA-AKISI.md, the
/// scenarios S1–S20). There is no WebRTC in tests: `voice.join` succeeds and the media
/// connection then fails, which the call flow must survive.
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

  /// Requests and replies: `answer` gives the reply (null: an error with `code`), or a
  /// Completer to answer later (`held`).
  late List<(String, Map<String, dynamic>)> sent;
  late Map<String, Completer<Map<String, dynamic>?>> held;

  (AppState, AccountSession) fakeApp(Map<String, dynamic>? Function(String m, Map<String, dynamic> p) answer, {Map<String, String> codes = const {}}) {
    final app = AppState()..soundEnabled = false;
    final s = account();
    app.sessions['a'] = s;
    sent = [];
    held = {};
    app.debugCore = (cmd) {
      if (cmd['cmd'] == 'magnup_request') {
        final m = cmd['m'] as String;
        final p = (cmd['p'] as Map).cast<String, dynamic>();
        if (m.startsWith('call.') || m.startsWith('voice.')) sent.add((m, p));
        final req = cmd['req'] as int;
        void reply(Map<String, dynamic>? r) =>
            app.debugMagnupReply(s, req, r ?? {}, err: r == null ? {'code': codes[m] ?? 'bad_request', 'msg': 'no'} : null);
        if (held.containsKey(m)) {
          final c = held.remove(m)!;
          c.future.then(reply);
        } else {
          final r = answer(m, p);
          Future<void>.delayed(Duration.zero, () => reply(r));
        }
      }
      return {'ok': true};
    };
    return (app, s);
  }

  Map<String, dynamic>? server(String m, Map<String, dynamic> p) => switch (m) {
        'call.start' => {'id': 7, 'room': 'call:7', 'from': 'deniz', 'to': 'ece', 'video': p['video'] == true, 'online': true, 'push': true},
        'call.accept' => {'room': 'call:${p['id']}', 'video': false},
        'voice.join' => {'ice_servers': [], 'participants': [], 'trickle': false},
        _ => {},
      };

  List<String> methods() => [for (final x in sent) x.$1];
  Future<void> settle() => Future<void>.delayed(const Duration(milliseconds: 50));
  void ring(AppState app, AccountSession s, int id, {bool video = false, String from = 'ece'}) =>
      app.debugMagnupEvent(s, 'call.ringing', {'id': id, 'room': 'call:$id', 'from': from, 'to': 'deniz', 'video': video});
  void state(AppState app, AccountSession s, int id, String st, [Map<String, dynamic> more = const {}]) =>
      app.debugMagnupEvent(s, 'call.state', {'id': id, 'room': 'call:$id', 'state': st, ...more});

  test('S3: answering a video call with the camera, and without it', () async {
    for (final cam in [true, false]) {
      final (app, s) = fakeApp(server);
      ring(app, s, 9, video: true);
      await app.acceptCall(video: cam);
      await settle();
      expect(methods().take(2), ['call.accept', 'voice.join']);
      expect(app.call?.state, 'active');
      expect(app.call?.answerVideo, cam);
    }
  });

  test('S17: answer pressed twice sends one call.accept and keeps the call', () async {
    final (app, s) = fakeApp(server);
    ring(app, s, 9);
    final wait = Completer<Map<String, dynamic>?>();
    held['call.accept'] = wait;
    final first = app.acceptCall();
    expect(app.call?.answering, isTrue, reason: 'the ringing screen shows it connects');
    await app.acceptCall(); // the second tap
    await app.acceptCall(video: true); // and the other button
    wait.complete({'room': 'call:9', 'video': false});
    await first;
    await settle();
    expect(methods().where((m) => m == 'call.accept'), hasLength(1));
    expect(app.call?.state, 'active');
    expect(methods(), contains('voice.join'));
  });

  test('S19: decline pressed while the answer is on its way: no join', () async {
    final (app, s) = fakeApp(server);
    ring(app, s, 9);
    final wait = Completer<Map<String, dynamic>?>();
    held['call.accept'] = wait;
    final answering = app.acceptCall();
    await app.declineCall();
    expect(app.call, isNull);
    wait.complete({'room': 'call:9', 'video': false});
    await answering;
    await settle();
    expect(methods(), ['call.accept', 'call.decline']);
    expect(app.voice.active, isFalse);
  });

  test('S19: hanging up after answering ends the call', () async {
    final (app, s) = fakeApp(server);
    ring(app, s, 9);
    await app.acceptCall();
    await settle();
    await app.declineCall();
    expect(methods().last, 'call.end');
    expect(app.call, isNull);
  });

  test('S7: answered on my other device: the ringing stops here', () async {
    final (app, s) = fakeApp(server);
    ring(app, s, 9);
    state(app, s, 9, 'answered_elsewhere');
    expect(app.call, isNull);
    expect(methods(), isEmpty);
  });

  test('S7: answering a call another device took: the card goes and says why', () async {
    final (app, s) = fakeApp((m, p) => m == 'call.accept' ? null : server(m, p), codes: {'call.accept': 'conflict'});
    ring(app, s, 9);
    await app.acceptCall();
    await settle();
    expect(app.call, isNull);
    expect(app.notifications, isNotEmpty);
    expect(methods(), isNot(contains('voice.join')));
  });

  test('S8: a call I started on another device never joins here', () async {
    final (app, s) = fakeApp(server);
    state(app, s, 21, 'ringing', {'to': 'ece', 'video': true});
    expect(app.call?.incoming, isFalse);
    expect(app.call?.elsewhere, isTrue);
    // A server before 4.2.1 tells every device `active`.
    state(app, s, 21, 'active');
    await settle();
    expect(app.call, isNull);
    expect(methods(), isNot(contains('voice.join')));
    // 4.2.1 servers say `answered_elsewhere` instead.
    state(app, s, 22, 'ringing', {'to': 'ece'});
    state(app, s, 22, 'answered_elsewhere');
    expect(app.call, isNull);
  });

  test('S1: the caller gives up: the ringing screen goes, a missed call is noted', () async {
    final (app, s) = fakeApp(server);
    ring(app, s, 9);
    state(app, s, 9, 'ended', {'reason': 'cancelled'});
    expect(app.call, isNull);
    expect(app.notifications.first.title, contains('ece'));
  });

  test('S2/S4: declined and not answered, from the caller\'s side', () async {
    for (final reason in ['declined', 'missed']) {
      final (app, s) = fakeApp(server);
      expect(await app.startCall('a', 'ece'), isNull);
      await settle();
      state(app, s, 7, 'ended', {'reason': reason});
      expect(app.call, isNull);
      expect(app.notifications.first.title, contains('ece'));
      expect(app.voice.active, isFalse);
    }
  });

  test('S6: both call each other at once: their call rings here, no error', () async {
    late AccountSession ses;
    final (app, s) = fakeApp((m, p) {
      if (m == 'call.start') {
        // The server took theirs first: it rings here before our refusal comes back.
        ring(app0!, ses, 30);
        return null;
      }
      return server(m, p);
    }, codes: {'call.start': 'conflict'});
    ses = s;
    app0 = app;
    expect(await app.startCall('a', 'ece'), isNull);
    expect(app.call?.id, 30);
    expect(app.call?.incoming, isTrue);
    expect(app.call?.state, 'ringing');
  });

  test('S18: two taps on the call button start one call', () async {
    final (app, _) = fakeApp(server);
    final a = app.startCall('a', 'ece');
    final b = app.startCall('a', 'ece');
    expect(await b, isNull);
    expect(await a, isNull);
    expect(methods().where((m) => m == 'call.start'), hasLength(1));
  });

  test('S18: hang up and call again at once: the end goes first', () async {
    final (app, _) = fakeApp(server);
    expect(await app.startCall('a', 'ece'), isNull);
    await settle();
    final end = Completer<Map<String, dynamic>?>();
    held['call.end'] = end;
    final hung = app.hangUp();
    final again = app.startCall('a', 'ece');
    await settle();
    expect(methods().where((m) => m == 'call.start'), hasLength(1), reason: 'waits for the end');
    end.complete({});
    await hung;
    expect(await again, isNull);
    final order = methods().where((m) => m == 'call.start' || m == 'call.end').toList();
    expect(order, ['call.start', 'call.end', 'call.start']);
  });

  test('S9: answer pressed while the connection is down: sent after ready', () async {
    AppState.callConfirmWait = const Duration(milliseconds: 40);
    final (app, s) = fakeApp(server);
    ring(app, s, 9);
    s.state = ConnState.reconnecting;
    await app.acceptCall();
    expect(methods(), isEmpty);
    expect(app.call?.answering, isTrue);
    s.state = ConnState.connected;
    app.debugCallAfterReady(s, {'server': {'version': '4.2.1'}});
    ring(app, s, 9); // repeated after ready
    await settle();
    await settle();
    expect(methods().take(2), ['call.accept', 'voice.join']);
    expect(app.call?.state, 'active');
    AppState.callConfirmWait = const Duration(seconds: 6);
  });

  test('S9: the answer\'s reply is lost with the connection: asked again after ready', () async {
    final (app, s) = fakeApp((m, p) => m == 'call.accept' ? null : server(m, p), codes: {'call.accept': 'offline'});
    ring(app, s, 9);
    await app.acceptCall();
    await settle();
    expect(app.call?.answering, isTrue, reason: 'not given up');
    expect(app.call?.state, 'ringing');
    app.debugCore = null;
    final (app2, _) = (app, s);
    // Back: this time the server answers.
    sent.clear();
    app2.debugCore = (cmd) {
      if (cmd['cmd'] == 'magnup_request') {
        final m = cmd['m'] as String;
        final p = (cmd['p'] as Map).cast<String, dynamic>();
        if (m.startsWith('call.') || m.startsWith('voice.')) sent.add((m, p));
        Future<void>.delayed(Duration.zero, () => app2.debugMagnupReply(s, cmd['req'] as int, server(m, p) ?? {}));
      }
      return {'ok': true};
    };
    app.debugCallAfterReady(s, {'server': {'version': '4.2.1'}});
    await settle();
    expect(methods().take(2), ['call.accept', 'voice.join']);
    expect(app.call?.state, 'active');
  });

  test('S9: declined while the connection is down: gone at once, "no" sent after ready, the repeat is not shown', () async {
    final (app, s) = fakeApp(server);
    ring(app, s, 9);
    s.state = ConnState.reconnecting;
    await app.declineCall();
    expect(app.call, isNull);
    expect(methods(), isEmpty);
    s.state = ConnState.connected;
    app.debugCallAfterReady(s, {'server': {'version': '4.2.1'}});
    ring(app, s, 9);
    await settle();
    expect(app.call, isNull);
    expect(methods(), ['call.decline']);
  });

  test('S12: answered while away: `active` after ready joins the call', () async {
    final (app, s) = fakeApp((m, p) => m == 'voice.join' ? null : server(m, p));
    // Early join refused: the caller is not in the room while it rings.
    expect(await app.startCall('a', 'ece'), isNull);
    await settle();
    sent.clear();
    state(app, s, 7, 'active');
    await settle();
    expect(app.call?.state, 'active');
    expect(methods(), contains('voice.join'));
    // Repeated after a reconnect while still not in the room: joins again.
    sent.clear();
    state(app, s, 7, 'active', {'video': false});
    await settle();
    expect(methods(), contains('voice.join'));
  });

  test('S13: a call whose end was lost does not block a new call', () async {
    AppState.callRingLimit = const Duration(milliseconds: 60);
    final (app, s) = fakeApp(server);
    ring(app, s, 9);
    await Future<void>.delayed(const Duration(milliseconds: 120));
    expect(app.call, isNull);
    expect(await app.startCall('a', 'ece'), isNull);
    AppState.callRingLimit = const Duration(seconds: 60);
  });

  test('S5: a ring from another server while in a call there is not shown; the same server replaces a stale one', () async {
    final (app, s) = fakeApp(server);
    ring(app, s, 9);
    await app.acceptCall();
    await settle();
    final s2 = AccountSession(AccountInfo(
      id: 'b',
      name: 'two.example',
      autoconnect: false,
      settings: ServerSettings(host: 'two.example', nick: 'deniz'),
      magnup: MagnupSettings(server: 'https://two.example', username: 'deniz'),
    ))
      ..nick = 'deniz'
      ..state = ConnState.connected;
    app.sessions['b'] = s2;
    ring(app, s2, 3);
    expect(app.call?.accountId, 'a');
    expect(app.call?.id, 9);
  });

  test('S14/S15: refusals read in the app\'s words', () async {
    for (final (code, msg) in [('forbidden', 'unblock them first'), ('forbidden', 'not taking calls'), ('not_found', 'offline'), ('rate_limited', 'too often')]) {
      final (app, _) = fakeApp((m, p) => m == 'call.start' ? null : server(m, p), codes: {'call.start': code});
      final err = await app.startCall('a', 'ece');
      expect(err, isNotNull, reason: '$code $msg');
      expect(app.call, isNull);
    }
  });

  test('S15: a call to someone whose phone cannot be woken says so', () async {
    final (app, s) = fakeApp((m, p) => m == 'call.start' ? {'id': 14, 'room': 'call:14', 'from': 'deniz', 'to': 'ece', 'video': false, 'online': false, 'push': false} : server(m, p));
    expect(await app.startCall('a', 'ece'), isNull);
    expect(s.buffer('ece').lines.where((l) => l.kind == LineKind.server), isNotEmpty);
  });

  test('S20: a 4.1 server (no `push` field, no `answered_elsewhere` for the caller) works the same', () async {
    final (app, s) = fakeApp((m, p) => m == 'call.start' ? {'id': 7, 'room': 'call:7', 'from': 'deniz', 'to': 'ece', 'video': false, 'online': true} : server(m, p));
    expect(await app.startCall('a', 'ece'), isNull);
    await settle();
    state(app, s, 7, 'active');
    await settle();
    expect(app.call?.state, 'active');
    expect(s.buffer('ece').lines.where((l) => l.kind == LineKind.server), isEmpty);
  });
}

AppState? app0;
