import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/call_push.dart';
import 'package:magnup/core/models.dart';

/// Calls announced by a phone push (karar 0053 §B.5) and the 4.0 `voice.speaking` event.
void main() {
  AccountSession account(String id, String server) => AccountSession(AccountInfo(
        id: id,
        name: server,
        autoconnect: false,
        settings: ServerSettings(host: server, nick: 'deniz'),
        magnup: MagnupSettings(server: 'https://$server', username: 'deniz'),
      ))
        ..nick = 'deniz'
        ..state = ConnState.connected;

  // Each account's call key (4.1): pushes from its server carry a mac under it.
  const keyA = 'AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA';
  const keyB = 'ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8';
  CallPush signed(CallPush p, String key) {
    final m = p.toMap()..['mac'] = callMacOf(key, p);
    return CallPush.fromMap(m)!;
  }

  AppState app41() => AppState()
    ..soundEnabled = false
    ..callKeys.addAll({'a': keyA, 'b': keyB})
    ..callMacAccounts.addAll({'a', 'b'});

  test('a call push rings; call_end stops it', () {
    final app = app41();
    app.sessions['a'] = account('a', 'one.example');
    app.sessions['b'] = account('b', 'two.example');
    app.handleCallPush(signed(const CallPush(type: 'call', callId: 42, from: 'ece', fromName: 'Ece', video: true, server: 'https://two.example/'), keyB), 'ring');
    final c = app.call;
    expect(c, isNotNull);
    expect(c!.accountId, 'b');
    expect(c.id, 42);
    expect(c.peer, 'ece');
    expect(c.incoming, isTrue);
    expect(c.video, isTrue);
    expect(c.state, 'ringing');
    expect(c.room, 'call:42');
    // The same call arriving over the connection is not a second call.
    app.debugMagnupEvent(app.sessions['b']!, 'call.ringing', {'id': 42, 'room': 'call:42', 'from': 'ece', 'to': 'deniz', 'video': true});
    expect(identical(app.call, c), isTrue);
    // Another call meanwhile is ignored (busy).
    app.handleCallPush(signed(const CallPush(type: 'call', callId: 43, from: 'can', server: 'two.example'), keyB), 'ring');
    expect(app.call!.id, 42);
    // Another server's call_end for the same id does not stop it, even when it names
    // the other server; nor does one without a mac.
    app.handleCallPush(signed(const CallPush(type: 'call_end', callId: 42, server: 'one.example'), keyA), 'ring');
    app.handleCallPush(signed(const CallPush(type: 'call_end', callId: 42, server: 'two.example'), keyA), 'ring');
    app.handleCallPush(const CallPush(type: 'call_end', callId: 42, server: 'two.example'), 'ring');
    expect(app.call, isNotNull);
    app.handleCallPush(signed(const CallPush(type: 'call_end', callId: 42, server: 'two.example'), keyB), 'ring');
    expect(app.call, isNull);
  });

  test('the mac names the account, not the server field', () {
    final app = app41();
    // Server a writes another server's address into its push: the call is still a's.
    app.sessions['a'] = account('a', 'one.example')..network = 'two.example';
    app.sessions['b'] = account('b', 'two.example');
    app.handleCallPush(signed(const CallPush(type: 'call', callId: 8, from: 'ece', server: 'two.example'), keyA), 'ring');
    expect(app.call?.accountId, 'a');
  });

  test('a push without a valid mac does not ring (4.1 servers)', () {
    final app = app41();
    app.sessions['a'] = account('a', 'one.example');
    app.sessions['b'] = account('b', 'two.example');
    app.handleCallPush(const CallPush(type: 'call', callId: 8, from: 'ece', server: 'two.example'), 'ring');
    expect(app.call, isNull);
    final forged = CallPush.fromMap({...const CallPush(type: 'call', callId: 8, from: 'ece', server: 'two.example').toMap(), 'mac': 'A' * 43})!;
    app.handleCallPush(forged, 'ring');
    expect(app.call, isNull);
    // A valid mac over other values (the name changed on the way) does not check either.
    final good = signed(const CallPush(type: 'call', callId: 8, from: 'ece', server: 'two.example'), keyB);
    app.handleCallPush(CallPush.fromMap({...good.toMap(), 'from': 'patron'})!, 'ring');
    expect(app.call, isNull);
  });

  test('a server before 4.1 (no call_mac) does not ring from a push; its call comes over the connection', () {
    final app = AppState()..soundEnabled = false;
    final b = account('b', 'two.example');
    app.sessions['b'] = b;
    app.handleCallPush(const CallPush(type: 'call', callId: 4, from: 'ece', server: 'two.example'), 'ring');
    expect(app.call, isNull);
    app.debugMagnupEvent(b, 'call.ringing', {'id': 4, 'room': 'call:4', 'from': 'ece', 'to': 'deniz'});
    expect(app.call?.accountId, 'b');
  });

  test("call.state of one server does not touch another server's call", () {
    final app = AppState()..soundEnabled = false;
    final a = account('a', 'one.example');
    final b = account('b', 'two.example');
    app.sessions['a'] = a;
    app.sessions['b'] = b;
    app.debugMagnupEvent(b, 'call.ringing', {'id': 3, 'room': 'call:3', 'from': 'ece', 'to': 'deniz'});
    expect(app.call?.accountId, 'b');
    app.debugMagnupEvent(a, 'call.state', {'id': 3, 'state': 'ended', 'reason': 'cancelled'});
    app.debugMagnupEvent(a, 'call.state', {'id': 3, 'state': 'answered_elsewhere'});
    expect(app.call?.accountId, 'b');
    app.debugMagnupEvent(b, 'call.state', {'id': 3, 'state': 'answered_elsewhere'});
    expect(app.call, isNull);
  });

  test('an unconfirmed push call does not block a real call from another server', () {
    final app = app41();
    final a = account('a', 'one.example');
    final b = account('b', 'two.example');
    app.sessions['a'] = a;
    app.sessions['b'] = b;
    // A push from server b (b never confirms it); then a real call comes from a.
    app.handleCallPush(signed(const CallPush(type: 'call', callId: 1, from: 'x', server: 'two.example'), keyB), 'ring');
    expect(app.call?.accountId, 'b');
    app.debugMagnupEvent(a, 'call.ringing', {'id': 9, 'room': 'call:9', 'from': 'ece', 'to': 'deniz'});
    expect(app.call?.accountId, 'a');
    expect(app.call?.id, 9);
    // A confirmed call is kept as before.
    app.debugMagnupEvent(b, 'call.ringing', {'id': 1, 'room': 'call:1', 'from': 'x', 'to': 'deniz'});
    expect(app.call?.accountId, 'a');
  });

  test('the notification names its account (two accounts on one server, 4.2)', () {
    final app = app41();
    app.sessions['a'] = account('a', 'one.example');
    app.sessions['b'] = account('b', 'one.example');
    // Shown by the app for account b (a call over the connection: no mac); then opened.
    app.handleCallPush(const CallPush(type: 'call', callId: 6, from: 'x', server: 'https://one.example'), 'open', shownFor: 'b');
    expect(app.call?.accountId, 'b');
    // An account the app does not have falls back to the saved addresses.
    final app2 = app41();
    app2.sessions['a'] = account('a', 'one.example');
    app2.handleCallPush(const CallPush(type: 'call', callId: 7, from: 'x', server: 'https://one.example'), 'open', shownFor: 'zz');
    expect(app2.call?.accountId, 'a');
  });

  test('a push for a server we do not know is ignored', () {
    final app = app41();
    app.sessions['a'] = account('a', 'one.example');
    app.sessions['b'] = account('b', 'two.example');
    app.handleCallPush(const CallPush(type: 'call', callId: 5, from: 'x', server: 'elsewhere.org'), 'ring');
    expect(app.call, isNull);
    // Signed with a key this phone never gave anyone.
    app.handleCallPush(signed(const CallPush(type: 'call', callId: 5, from: 'x', server: 'elsewhere.org'), 'MDEyMzQ1Njc4OTAxMjM0NTY3ODkwMTIzNDU2Nzg5MDE'), 'ring');
    expect(app.call, isNull);
  });

  test('the call mac matches the server (PROTOCOL §36 vector)', () {
    const ring = CallPush(type: 'call', callId: 42, from: 'ayse', fromName: 'Ayşe', video: true, server: 'https://chat.example.org');
    expect(callMacOf(keyA, ring), 'fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew');
    const end = CallPush(type: 'call_end', callId: 42, server: 'https://chat.example.org');
    expect(callMacOf(keyA, end), '4aMDNuF_twM9lRJApA8Q2BtzxCz672gSwLeJfcxVlHU');
    expect(newCallKey().length, 43);
    expect(newCallKey(), isNot(newCallKey()));
  });

  test('voice.speaking updates only the speaking flag', () {
    final app = AppState()..soundEnabled = false;
    final s = account('a', 'one.example');
    app.sessions['a'] = s;
    app.debugMagnupEvent(s, 'voice.state', {
      'room': '#Sohbet',
      'participants': [
        {'user': 'Ece', 'muted': false, 'speaking': false, 'camera': true},
        {'user': 'can', 'muted': true, 'speaking': false},
      ],
    });
    app.debugMagnupEvent(s, 'voice.speaking', {'room': '#sohbet', 'user': 'ece', 'on': true});
    final parts = s.voice['#sohbet']!;
    expect(parts[0]['speaking'], isTrue);
    expect(parts[0]['camera'], isTrue);
    expect(parts[1]['speaking'], isFalse);
    app.debugMagnupEvent(s, 'voice.speaking', {'room': '#sohbet', 'user': 'ece', 'on': false});
    expect(parts[0]['speaking'], isFalse);
  });
}
