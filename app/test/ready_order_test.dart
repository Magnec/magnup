import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';

/// Events held while `ready` was gathered come right after it (PROTOCOL §3.3, karar 0052
/// §B1): a message already in the snapshot's unread count is shown but not counted twice.
void main() {
  test('messages sent while ready was gathered are not counted twice', () {
    final app = AppState()..soundEnabled = false;
    final s = AccountSession(AccountInfo(
      id: 'm',
      name: 'Bahçe',
      autoconnect: false,
      settings: ServerSettings(host: 'm.example', nick: 'deniz'),
      magnup: MagnupSettings(server: 'https://m.example', username: 'deniz'),
    ))
      ..nick = 'deniz';
    app.sessions['m'] = s;
    // `ready` said: #genel has 2 unread, the newest being message 11.
    final b = s.buffer('#genel')..unread = 2;
    s.snapshotLast['#genel'] = 11;
    Map<String, dynamic> msg(int id) => {
          'message': {'id': id, 'target': '#genel', 'from': 'ece', 'text': 'selam $id', 'ts': 1000 + id},
        };
    app.debugMagnupEvent(s, 'message.new', msg(11));
    expect(b.unread, 2, reason: 'already counted in ready');
    expect(b.byMsgid('11'), isNotNull, reason: 'still shown');
    app.debugMagnupEvent(s, 'message.new', msg(12));
    expect(b.unread, 3);
    app.debugMagnupEvent(s, 'message.new', msg(12));
    expect(b.unread, 3, reason: 'the same message twice is one');
  });
}
