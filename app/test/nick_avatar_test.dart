import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/widgets.dart';

/// A nick's picture comes from the server the nick belongs to, not the selected one.
void main() {
  AccountSession account(String id, String host) => AccountSession(AccountInfo(
        id: id,
        name: host,
        autoconnect: false,
        settings: ServerSettings(host: host, nick: 'deniz'),
        magnup: MagnupSettings(server: 'https://$host', username: 'deniz'),
      ));

  testWidgets('NickAvatar with an account uses that server only', (tester) async {
    final app = AppState()..soundEnabled = false;
    final a = account('a', 'one.example')..avatars['ece'] = 'https://one.example/a.png';
    final b = account('b', 'two.example');
    app.sessions['a'] = a;
    app.sessions['b'] = b;
    app.selectedAccount = 'a';
    await tester.pumpWidget(AppScope(
      state: app,
      child: const MaterialApp(home: Column(children: [NickAvatar(nick: 'ece', accountId: 'b', key: Key('b'))])),
    ));
    final box = tester.widget<Container>(find.descendant(of: find.byKey(const Key('b')), matching: find.byType(Container)).first);
    expect(box.foregroundDecoration, isNull); // letter avatar, not server a's picture
  });
}
