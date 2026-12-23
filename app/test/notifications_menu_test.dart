// 4.0.1 (karar 0054): the bell on phones opens a visible list, the server menu holds only
// that server's items, and activity on other servers shows.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/buffer_list.dart';
import 'package:magnup/ui/home_page.dart';
import 'package:magnup/ui/notifications_ui.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/server_rail.dart';
import 'package:magnup/ui/theme.dart';

AppState _app() {
  final app = AppState()..soundEnabled = false;
  for (final (id, name, magnup) in [('irc', 'Libera.Chat', false), ('mg', 'Magnup', true)]) {
    final info = AccountInfo(
      id: id,
      name: name,
      autoconnect: false,
      settings: ServerSettings(host: '$id.example', nick: 'deniz'),
      magnup: magnup ? MagnupSettings(server: 'https://$id.example', username: 'deniz') : null,
    );
    final s = AccountSession(info)
      ..nick = 'deniz'
      ..state = ConnState.connected;
    s.buffer('#genel');
    app.sessions[id] = s;
  }
  app.railLayout.sync(app.sessions.keys);
  app.selectedAccount = 'irc';
  app.selectedBuffer = '#genel';
  return app;
}

Future<void> _pump(WidgetTester tester, Size size, AppState app, Widget home) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(AppScope(state: app, child: MaterialApp(theme: magnupTheme(), home: home)));
  await tester.pump(const Duration(milliseconds: 300));
}

Future<void> _leave(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  // Requests to the (absent) Magnup server time out after 30 s.
  await tester.pump(const Duration(seconds: 31));
}

void _expectOnScreen(WidgetTester tester, Finder f, Size screen) {
  final r = tester.getRect(f);
  expect(r.left >= 0 && r.top >= 0 && r.right <= screen.width && r.bottom <= screen.height, isTrue, reason: '$r is off a $screen screen');
}

void main() {
  const phone = Size(360, 740);

  testWidgets('phone: the bell is in the chat header and opens a visible sheet', (tester) async {
    final app = _app();
    app.notifications.add(AppNotification(accountId: 'mg', buffer: '#genel', title: 'kerem · #genel', body: '@deniz merhaba'));
    await _pump(tester, phone, app, const HomePage());
    final bell = find.byType(NotificationBell);
    expect(bell, findsOneWidget);
    _expectOnScreen(tester, bell, phone);
    await tester.tap(bell);
    await tester.pumpAndSettle();
    expect(find.byType(BottomSheet), findsOneWidget);
    _expectOnScreen(tester, find.byType(NotificationPanel), phone);
    expect(find.text('@deniz merhaba'), findsOneWidget);
    // Tapping a notification opens that server and window.
    await tester.tap(find.text('@deniz merhaba'));
    await tester.pumpAndSettle();
    expect(app.selectedAccount, 'mg');
    expect(app.selectedBuffer, '#genel');
    expect(find.byType(BottomSheet), findsNothing);
    await _leave(tester);
  });

  testWidgets('desktop: a bell at the bottom of the window opens its panel above it', (tester) async {
    final app = _app();
    const size = Size(1280, 800);
    await _pump(
      tester,
      size,
      app,
      const Scaffold(body: Align(alignment: AlignmentDirectional.bottomStart, child: NotificationBell())),
    );
    await tester.tap(find.byType(NotificationBell));
    await tester.pumpAndSettle();
    final panel = find.byType(NotificationPanel);
    expect(panel, findsOneWidget);
    _expectOnScreen(tester, panel, size);
    expect(tester.getRect(panel).bottom <= tester.getRect(find.byType(NotificationBell)).top, isTrue);
    await _leave(tester);
  });

  testWidgets('the server menu of an IRC server: no server list, no Magnup items', (tester) async {
    final app = _app();
    await _pump(tester, const Size(1280, 800), app, const Scaffold(body: SizedBox(width: 300, child: BufferList())));
    await tester.tap(find.byTooltip(l10n.blServerMenu));
    await tester.pumpAndSettle();
    for (final t in [l10n.blServerSettings, l10n.pageRules, l10n.blNearby, l10n.blSafety, l10n.topMyAccount, 'Magnup']) {
      expect(find.text(t), findsNothing, reason: t);
    }
    for (final t in [l10n.blDisconnect, l10n.chanListTitle, l10n.topOperLogin, l10n.ignoreTitle, l10n.srvEdit, l10n.blRemoveServer]) {
      expect(find.text(t), findsOneWidget, reason: t);
    }
    expect(find.byIcon(Icons.radio_button_checked), findsNothing);
    await _leave(tester);
  });

  test('the server menu of a Magnup server: its own items, settings only for staff', () {
    final app = _app();
    final s = app.sessions['mg']!;
    final values = [for (final e in serverMenuEntries(s)) e?.$1];
    expect(values, containsAll(['+disconnect', '+list', '+nearby', '+safety', '+account', '+edit', '+remove']));
    expect(values, isNot(contains('+settings')));
    expect(values, isNot(contains('+ignore')));
    expect(values, isNot(contains('+oper_login')));
    expect(values, isNot(contains('+rules'))); // no rules on this server
    s.safety['rules'] = 'Saygılı olun.';
    expect([for (final e in serverMenuEntries(s)) e?.$1], contains('+rules'));
    s.state = ConnState.disconnected;
    expect([for (final e in serverMenuEntries(s)) e?.$1], containsAllInOrder(['+connect', '+edit', '+remove']));
  });

  testWidgets('activity on another server: rail badge, bell dot, a chip that opens it', (tester) async {
    final app = _app();
    final other = app.sessions['mg']!;
    other.buffer('kerem')
      ..unread = 3
      ..highlighted = true;
    expect(otherServersActive(app), isTrue);
    expect(serverActivity(app, other), (unread: 3, mention: true));
    expect(activityBuffer(app, other), 'kerem');
    // A Magnup inbox count alone (a window this device has not opened) counts too.
    other.buffer('kerem')
      ..unread = 0
      ..highlighted = false;
    other.inboxUnread = 2;
    expect(serverActivity(app, other), (unread: 2, mention: true));
    expect(activityBuffer(app, other), '~inbox');

    await _pump(tester, phone, app, const HomePage());
    // The bell shows a dot without a count (no unread notification yet).
    final badge = tester.widget<Badge>(find.descendant(of: find.byType(NotificationBell), matching: find.byType(Badge)));
    expect(badge.isLabelVisible, isTrue);
    expect(badge.label, isNull);
    await tester.tap(find.byType(NotificationBell));
    await tester.pumpAndSettle();
    expect(find.text(l10n.notifOtherServers), findsOneWidget);
    await tester.tap(find.byType(ActionChip));
    await tester.pumpAndSettle();
    expect(app.selectedAccount, 'mg');
    expect(app.selectedBuffer, '~inbox');
    await _leave(tester);
  });

  testWidgets('the server rail shows the other server badge', (tester) async {
    final app = _app();
    app.sessions['mg']!.buffer('#genel')
      ..unread = 4
      ..highlighted = true;
    await _pump(tester, const Size(1280, 800), app, const Scaffold(body: Row(children: [ServerRail(), Expanded(child: SizedBox())])));
    expect(find.descendant(of: find.byKey(const ValueKey('rail-mg')), matching: find.text('4')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const ValueKey('rail-irc')), matching: find.text('4')), findsNothing);
    await _leave(tester);
  });
}
