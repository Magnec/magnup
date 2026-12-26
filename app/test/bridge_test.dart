// Bridges (5.0 K7): events change what is known, and the page asks the server for the right
// things.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/bridge_model.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/home_page.dart';
import 'package:magnup/ui/scope.dart';

import 'bridge_fixture.dart';

void main() {
  group('events', () {
    BridgeData data() => BridgeData()
      ..setList(bridgeList())
      ..setRooms([bridgeRoom(1, 1, 'Ali', last: 'x', ago: 10), bridgeRoom(2, 1, 'Aile', group: true, muted: true, last: 'y', ago: 5)]);

    test('a message moves its room up, is told of once, and is never doubled', () {
      final d = data()..messages[1] = [];
      final r = d.apply('bridge.msg', {'message': bridgeMsg(9, 1, 'selam', ago: 1), 'room': bridgeRoom(1, 1, 'Ali', last: 'selam', ago: 1, unread: 1), 'notify': true});
      expect((r.notify?.text, r.room?.name, d.rooms.first.id, d.unread), ('selam', 'Ali', 1, 1));
      d.apply('bridge.msg', {'message': bridgeMsg(9, 1, 'selam!', ago: 1, edited: true), 'room': bridgeRoom(1, 1, 'Ali', last: 'selam!', ago: 1, unread: 1)});
      expect([for (final m in d.messages[1]!) (m.text, m.edited)], [('selam!', true)]);
      // One that comes late takes its place in time.
      d.apply('bridge.msg', {'message': bridgeMsg(10, 1, 'önce', ago: 3), 'room': bridgeRoom(1, 1, 'Ali', last: 'selam!', ago: 1)});
      expect([for (final m in d.messages[1]!) m.id], [10, 9]);
      d.apply('bridge.msg.gone', {'room': 1, 'id': 10});
      expect([for (final m in d.messages[1]!) m.id], [9]);
    });

    test('a muted room does not count; a removed account takes everything of it along', () {
      final d = data()
        ..only = 1
        ..openRoom = 2
        ..drafts[2] = 'yarım'
        ..messages[2] = [BridgeMsg.fromJson(bridgeMsg(1, 2, 'x'))];
      d.apply('bridge.room', {'room': bridgeRoom(2, 1, 'Aile', group: true, muted: true, unread: 5, last: 'y')});
      expect(d.unread, 0);
      d.apply('bridge.account.removed', {'account': 1});
      expect((d.rooms.length, d.openRoom, d.only, d.drafts.length, d.messages.length, d.account(1)), (0, null, null, 0, 0, null));
    });

    test('what is not as expected is read as nothing', () {
      final d = data();
      for (final e in ['bridge.msg', 'bridge.account', 'bridge.room', 'bridge.bots', 'bridge.msg.gone']) {
        d.apply(e, {'message': 5, 'room': 'x', 'account': [], 'bots': {}});
      }
      expect(d.rooms.length, 2);
      final bot = BridgeBot.fromJson({'id': 1, 'url': 'javascript:alert(1)', 'channels': [5, {'id': 'a', 'name': 'b', 'group': null}]});
      expect((bot.url, bot.channels.single), (null, ('a', 'b')));
    });

    test('a message from another network speaks under its own name', () {
      ChatLine line(Object? b) => ChatLine.plain(LineKind.message, 'x')..extra = {'bridge': b};
      expect(bridgeOf(line({'network': 'discord', 'name': 'Zoe'})), (network: 'discord', name: 'Zoe'));
      expect(bridgeOf(line({'network': 'discord'})), isNull);
      expect(bridgeOf(line('x')), isNull);
    });
  });

  group('page', () {
    final sent = <Map<String, dynamic>>[];
    setUp(sent.clear);

    Future<void> show(WidgetTester tester, app) async {
      tester.view.physicalSize = const Size(1400, 900);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(AppScope(state: app, child: const MaterialApp(localizationsDelegates: AppLocalizations.localizationsDelegates, supportedLocales: AppLocalizations.supportedLocales, home: HomePage())));
      await tester.pump(const Duration(milliseconds: 100));
    }

    Future<void> settle(WidgetTester tester) async {
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
    }

    testWidgets('a chat is opened, read and answered; the draft stays with its chat', (tester) async {
      await show(tester, bridgesAt(sent: sent));
      await tester.tap(find.text('Ali Kaya'));
      await settle(tester);
      expect(sent.map((m) => m['m']), containsAllInOrder(['bridge.messages', 'bridge.read']));
      expect(find.text('Süper'), findsOneWidget);
      await tester.enterText(find.byType(TextField).last, 'yoldayım');
      await tester.tap(find.text('Aile'));
      await settle(tester);
      expect(find.text('yoldayım'), findsNothing);
      await tester.tap(find.text('Ali Kaya').first);
      await settle(tester);
      expect(find.text('yoldayım'), findsOneWidget);
      await tester.tap(find.byType(TextField).last);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await settle(tester);
      expect(sent.last, {'m': 'bridge.send', 'room': 1, 'text': 'yoldayım'});
    });

    testWidgets('Telegram: the number, the code, then connected', (tester) async {
      final app = bridgesAt(accounts: [], sent: sent, answer: (m, p) => m == 'bridge.account.add' ? {'account': bridgeAccount(9, 'telegram', '+905551112233', 'connecting')} : null);
      final s = app.sessions['a']!;
      await show(tester, app);
      await tester.tap(find.text(l10n.bridgeConnect));
      await settle(tester);
      await tester.tap(find.text('Telegram'));
      await settle(tester);
      expect(tester.widget<FilledButton>(find.widgetWithText(FilledButton, l10n.bridgeContinue)).onPressed, isNull);
      await tester.enterText(find.byType(TextField).last, '+905551112233');
      await tester.pump();
      await tester.tap(find.text(l10n.bridgeContinue));
      await settle(tester);
      expect(sent.last, {'m': 'bridge.account.add', 'network': 'telegram', 'phone': '+905551112233'});
      expect(find.text(l10n.bridgeState('connecting')), findsOneWidget);
      app.debugMagnupEvent(s, 'bridge.account', {'account': bridgeAccount(9, 'telegram', '+905551112233', 'login', {'kind': 'code', 'wrong': false})});
      await settle(tester);
      await tester.enterText(find.byKey(const ValueKey('code')), '12345');
      await tester.pump();
      await tester.tap(find.text(l10n.bridgeContinue));
      await settle(tester);
      expect(sent.last, {'m': 'bridge.account.answer', 'account': 9, 'answer': '12345'});
      app.debugMagnupEvent(s, 'bridge.account', {'account': bridgeAccount(9, 'telegram', 'Deniz', 'on')});
      await settle(tester);
      expect(find.text(l10n.bridgeOnText), findsOneWidget);
    });

    testWidgets('WhatsApp is not connected before the risk is accepted', (tester) async {
      await show(tester, bridgesAt(accounts: [], sent: sent));
      await tester.tap(find.text(l10n.bridgeConnect));
      await settle(tester);
      await tester.tap(find.text('WhatsApp'));
      await settle(tester);
      FilledButton go() => tester.widget<FilledButton>(find.widgetWithText(FilledButton, l10n.bridgeContinue));
      expect(go().onPressed, isNull);
      await tester.tap(find.text(l10n.bridgeRiskAccept));
      await tester.pump();
      expect(go().onPressed, isNotNull);
    });
  });
}
