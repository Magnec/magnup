// 5.3 (karar 0065): a game table's one address, and the VIPs of a channel.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/core/web_input.dart' show parseInput;
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/game_screen.dart';
import 'package:magnup/ui/guest_ui.dart';
import 'package:magnup/ui/member_list.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/table_link.dart';
import 'package:magnup/ui/theme.dart';

import 'guest_fixture.dart';
import 'guest_test.dart' show done, settle, show;

const key = 'Zk3vQ9sLx7Pq2WnB8tYcRdZk3vQ9sLx7Pq2WnB8tYcR';

Map<String, dynamic> at(int? you, List<String?> seats, {String status = 'waiting', List<bool>? bots, bool guests = false}) =>
    {...table(5, seats, status: status, guests: guests), 'you': you, if (bots != null) 'bots': bots, 'chat': <dynamic>[], 'state': <String, dynamic>{}};

Map<String, dynamic> call({required bool guests}) => {'name': 'Okey', 'game': 'okey', 'by': 'Kerem', 'filled': 1, 'seats': 4, 'status': 'waiting', 'guests': guests};

void main() {
  setUp(() => L10n.set(const Locale('tr')));

  test('only an address of this server, with a key, is a table', () {
    final s = hosting().sessions['m']!;
    s.info.magnup!.server = 'https://chat.bahce.example';
    expect(tableKeyOf('https://chat.bahce.example/table#$key', s), key);
    expect(tableKeyOf('https://CHAT.bahce.example/table/#$key', s), key);
    for (final u in ['http://chat.bahce.example/table#$key', 'https://baska.example/table#$key', 'https://chat.bahce.example:8443/table#$key', 'https://chat.bahce.example/tablet#$key', 'https://chat.bahce.example/table#kisa', 'https://chat.bahce.example/guest#$key', 'magnup://table#$key']) {
      expect(tableKeyOf(u, s), isNull, reason: u);
    }
  });

  testWidgets('sharing: the address, and opening it to guests', (tester) async {
    final sent = <Map<String, dynamic>>[];
    var open = false;
    final app = hosting(sent: sent, answer: (m, p) {
      if (m != 'game.link') return null;
      open |= p['guests'] == true;
      return {'url': 'https://chat.bahce.example/table#$key', 'guests': open, 'may_guests': !open};
    });
    String? copied;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
      if (c.method == 'Clipboard.setData') copied = (c.arguments as Map)['text'] as String?;
      return null;
    });
    await show(tester, app);
    final context = tester.element(find.byType(Scaffold).first);
    showTableLink(context, app.sessions['m']!, 5).ignore();
    await settle(tester);
    expect(find.textContaining('/table#'), findsOneWidget);
    expect(find.text(l10n.tableLinkGuestsHelp), findsOneWidget);
    await tester.tap(find.byKey(const Key('tableGuests')));
    await settle(tester);
    expect(find.text(l10n.tableLinkGuestsOn), findsOneWidget);
    expect(sent.where((x) => x['m'] == 'game.link').last['guests'], true);
    await tester.tap(find.byKey(const Key('tableCopy')));
    await settle(tester);
    expect(copied, 'https://chat.bahce.example/table#$key');
    await done(tester);
  });

  testWidgets('who may share: seated people with an account, before the end', (tester) async {
    final s = hosting().sessions['m']!;
    s.serverInfo!['features'] = ['table_links'];
    expect(canShareTable(s, at(1, ['kerem', 'ben'])), true);
    expect(canShareTable(s, at(1, ['kerem', 'ben'], status: 'playing')), true);
    expect(canShareTable(s, at(null, ['kerem', null])), false);
    expect(canShareTable(s, at(0, ['ben', 'kerem'], status: 'done')), false);
    expect(canShareTable(s, {...at(0, ['ben', 'kerem']), 'tourney': <String, dynamic>{}}), false);
    s.serverInfo!['features'] = <String>[];
    expect(canShareTable(s, at(1, ['kerem', 'ben'])), false, reason: 'an older server');
  });

  testWidgets('with an account: straight to the seat, in a running game the computer\'s', (tester) async {
    for (final (seats, status, bots, joins) in [
      (['kerem', null, null, null], 'waiting', null, true),
      (['kerem', 'Bilgisayar 2', 'ali', 'can'], 'playing', [false, true, false, false], true),
      (['kerem', 'veli', 'ali', 'can'], 'playing', [false, false, false, false], false),
    ]) {
      final sent = <Map<String, dynamic>>[];
      final app = hosting(sent: sent, answer: (m, p) => switch (m) {
            'game.open' => json({'table': at(null, seats, status: status, bots: bots)}),
            'game.join' => json({'table': {...at(1, seats, bots: bots), 'v': 2}}),
            'game.get' || 'game.watch' => json({'table': {...at(joins ? 1 : null, seats, bots: bots), 'v': 3}}),
            _ => null,
          });
      app.sessions['m']!
        ..state = ConnState.connected
        ..nick ??= 'ben';
      app.selectedAccount = 'm';
      app.pendingTable = key;
      await show(tester, app);
      expect(sent.singleWhere((x) => x['m'] == 'game.open')['key'], key);
      expect(sent.where((x) => x['m'] == 'game.join').length, joins ? 1 : 0, reason: '$seats');
      expect(find.byType(GameScreen), findsOneWidget);
      expect(find.text(l10n.tableLinkFull), joins ? findsNothing : findsOneWidget);
      expect(app.pendingTable, isNull, reason: 'used once');
      await done(tester);
    }
  });

  testWidgets('without an account, a table for members: who calls, and the login form', (tester) async {
    final app = atTheDoor(key: null, answer: (m, p) => m == 'auth.table' ? call(guests: false) : null);
    app.sessions['g']!.serverInfo!['features'] = ['guests', 'table_links'];
    app.pendingTable = key;
    await show(tester, app);
    expect(find.text(l10n.tableCallTitle('Kerem', 'Okey')), findsOneWidget);
    expect(find.text(l10n.tableCallLogin), findsOneWidget);
    expect(find.byKey(const Key('guestName')), findsNothing);
    expect(find.byKey(const Key('guestButton')), findsNothing);
    await done(tester);
  });

  testWidgets('without an account, a table open to guests: a name, then the seat', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final app = atTheDoor(key: null, table: true, sent: sent, answer: (m, p) => switch (m) {
          'auth.table' => call(guests: true),
          'auth.guest' => {'token': 't', 'user': {'username': me}},
          'game.join' || 'game.get' => json({'table': {...at(1, ['kerem', me, null, null], guests: true), 'v': 2}}),
          _ => null,
        });
    app.pendingTable = key;
    await show(tester, app);
    expect(find.text(l10n.tableCallGuest), findsOneWidget);
    // Logging in instead, and back: the table is not forgotten.
    await tester.ensureVisible(find.text(l10n.guestHaveAccount));
    await tester.tap(find.text(l10n.guestHaveAccount));
    await settle(tester);
    expect((app.pendingTable, app.pendingGuest), (key, null));
    await tester.ensureVisible(find.byKey(const Key('guestButton')));
    await tester.tap(find.byKey(const Key('guestButton')));
    await settle(tester);
    await tester.enterText(find.byKey(const Key('guestName')), 'Ayşe Yılmaz');
    await tester.ensureVisible(find.byKey(const Key('guestEnter')));
    await tester.tap(find.byKey(const Key('guestEnter')));
    await settle(tester);
    expect(sent.singleWhere((x) => x['m'] == 'auth.guest')['key'], key);
    final s = app.sessions['g']!;
    app.debugMagnupEvent(s, 'ready', ready(tableId: 5, channels: []));
    app.debugMagnupEvent(s, 'game.table', json({'table': at(null, ['kerem', null, null, null], guests: true)}));
    app.changed();
    await settle(tester);
    expect(sent.where((x) => x['m'] == 'game.join').length, 1);
    expect(find.byType(GameScreen), findsOneWidget);
    expect((app.pendingTable, app.pendingGuest), (null, null));
    // Back from the table and a new `ready`: nobody is put in the seat again.
    app.debugMagnupEvent(s, 'ready', ready(tableId: 5, channels: []));
    await settle(tester);
    expect(sent.where((x) => x['m'] == 'game.join').length, 1);
    await done(tester);
  });

  testWidgets('a link that no longer works says so and lets go', (tester) async {
    final app = atTheDoor(key: null, answer: (m, p) => m == 'auth.table' ? {'err': {'code': 'not_found', 'key': 'x', 'msg': 'Bu masa bağlantısı artık geçerli değil'}} : null);
    app.pendingTable = key;
    await show(tester, app);
    expect(find.text('Bu masa bağlantısı artık geçerli değil'), findsOneWidget);
    expect((app.pendingTable, find.byType(GuestDoor).evaluate().length), (null, 0));
    await done(tester);
  });

  testWidgets('VIPs: above everyone else online, under the managers, with a mark', (tester) async {
    final app = hosting();
    final s = app.sessions['m']!;
    final b = s.find('#genel')!;
    app.selectedBuffer = b.name;
    Map<String, dynamic> m(String user, {String role = 'member', bool vip = false}) => json({'user': user, 'role': role, 'muted_until': null, if (vip) 'vip': true});
    for (final u in ['ada', 'bora', 'zuhal', 'yonca']) {
      s.presence[u] = 'online';
    }
    b.members = [];
    for (final x in [m('ada'), m('bora'), m('zuhal', vip: true), m('yonca', role: 'manager', vip: true)]) {
      app.debugMagnupEvent(s, 'member.updated', {'channel': b.name, 'member': x});
    }
    expect([for (final x in b.members) (x.nick, x.role, x.prefixes)], [('yonca', 'Manager', '%+'), ('zuhal', 'Vip', '+'), ('ada', 'Member', ''), ('bora', 'Member', '')]);
    tester.view.physicalSize = const Size(320, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(AppScope(state: app, child: MaterialApp(theme: magnupTheme(), home: const Scaffold(body: MemberList()))));
    await settle(tester);
    double y(String t) => tester.getTopLeft(find.text(t).first).dy;
    expect(find.text('VIP — 1'), findsOneWidget);
    expect(y('yonca') < y('VIP — 1') && y('VIP — 1') < y('zuhal') && y('zuhal') < y('ada'), true);
    expect(find.byTooltip('VIP'), findsNWidgets(2));
    // Given and taken while we watch: said in the channel.
    app.debugMagnupEvent(s, 'member.updated', {'channel': b.name, 'member': m('ada', vip: true)});
    expect(b.lines.last.text, contains(l10n.evNowVip('ada')));
    app.debugMagnupEvent(s, 'member.updated', {'channel': b.name, 'member': m('ada')});
    expect(b.lines.last.text, contains(l10n.evNoLongerVip('ada')));
    // Offline, a VIP is with the others who are away.
    app.debugMagnupEvent(s, 'presence', {'presence': json({'user': 'zuhal', 'status': 'offline'})});
    app.changed();
    await settle(tester);
    expect(find.text('VIP — 1'), findsNothing);
    await done(tester);
  });

  testWidgets('/voice, /vip and /devip give and take the mark', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final app = hosting(sent: sent);
    final s = app.sessions['m']!..state = ConnState.connected;
    final core = app.debugCore!;
    app.debugCore = (c) => c['cmd'] == 'parse_input' ? {'ok': true, 'input': parseInput(c['line'] as String, c['buffer'] as String)} : core(c);
    for (final (line, on) in [('/voice ada', true), ('/vip ada', true), ('/devoice ada', false), ('/devip ada', false)]) {
      sent.clear();
      app.channelCommand(s.info.id, '#genel', line);
      for (var i = 0; i < 4; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(sent.where((x) => x['m'] == 'channel.vip').map((x) => (x['user'], x['on'])), [('ada', on)], reason: line);
      expect(sent.where((x) => x['m'] == 'channel.role'), isEmpty);
    }
    await tester.pump(const Duration(seconds: 40));
  });
}
