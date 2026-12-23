import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';

/// A bot command waiting on one server is not touched by another server's events.
void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  AccountSession account(String id, String host) => AccountSession(AccountInfo(
        id: id,
        name: host,
        autoconnect: false,
        settings: ServerSettings(host: host, nick: 'deniz'),
        magnup: MagnupSettings(server: 'https://$host', username: 'deniz'),
      ))
        ..nick = 'deniz'
        ..state = ConnState.connected;

  test("another server's interaction.state does not get the command line", () async {
    final app = AppState()..soundEnabled = false;
    final a = account('a', 'one.example');
    final b = account('b', 'two.example');
    app.sessions['a'] = a;
    app.sessions['b'] = b;
    app.debugCore = (cmd) {
      if (cmd['cmd'] == 'magnup_request') {
        final s = app.sessions[cmd['id']]!;
        final r = switch (cmd['m']) {
          'command.list' => {
              'commands': [
                {'name': 'secret', 'kind': 'bot', 'bot': 'Bot', 'desc': ''}
              ]
            },
          'command.run' => {
              'interaction': {'id': 5}
            },
          _ => <String, dynamic>{},
        };
        Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, cmd['req'] as int, r));
      }
      return {'ok': true};
    };
    app.select('b', '#genel');
    app.send('/secret token-123');
    await Future<void>.delayed(const Duration(milliseconds: 50));
    // Server a sends a failure for the same id: its line must not carry b's command.
    app.debugMagnupEvent(a, 'interaction.state', {'id': 5, 'state': 'failed', 'target': '#x'});
    final retryA = [for (final buf in a.buffers.values) for (final l in buf.lines) l.extra?['retry']].whereType<String>();
    expect(retryA, isEmpty);
    // b's own failure keeps it.
    app.debugMagnupEvent(b, 'interaction.state', {'id': 5, 'state': 'failed', 'target': '#genel'});
    final retryB = [for (final buf in b.buffers.values) for (final l in buf.lines) l.extra?['retry']].whereType<String>();
    expect(retryB, contains('/secret token-123'));
  });
}
