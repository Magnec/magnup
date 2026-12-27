// Guests (5.2, karar 0064): names, coming in, the guest's app, and what members see.

import 'dart:convert';

import 'package:cryptography/dart.dart' show DartSha256;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/guest.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/guest_ui.dart';
import 'package:magnup/ui/home_page.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/theme.dart';

import 'guest_fixture.dart';

Future<void> show(WidgetTester tester, AppState app, {Size size = const Size(1280, 800)}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(AppScope(state: app, child: MaterialApp(theme: magnupTheme(), home: const HomePage())));
  await settle(tester);
}

Future<void> settle(WidgetTester tester) async {
  for (var i = 0; i < 5; i++) {
    await tester.pump(const Duration(milliseconds: 200));
  }
}

/// Timers of requests and notices run out before the test ends.
Future<void> done(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump(const Duration(seconds: 40));
}

void main() {
  setUp(() => L10n.set(const Locale('tr')));

  test('names: a guest is told from an account, and read back from the username', () {
    expect((isGuestName(me), shownName(me), shownNameTagged(me)), (true, 'Ayşe Yılmaz', 'Ayşe Yılmaz (Misafir)'));
    for (final n in ['deniz', 'visitor~12', 'a~1', 'ayse~12', '']) {
      expect((isGuestName(n), shownName(n), shownNameTagged(n)), (false, n, n), reason: n);
    }
    final t = tableNames({'seats': ['deniz', me, null]});
    expect(t['seats'], ['deniz', 'Ayşe Yılmaz (Misafir)', null]);
    expect(usersOf(t), ['deniz', me, null]);
  });

  test('the puzzle', () async {
    final r = await solveGuestPuzzle({'salt': 'tuz', 'bits': 10});
    final h = const DartSha256().hashSync(utf8.encode('${r['salt']}:${r['n']}')).bytes;
    expect((h[0], h[1] >> 6), (0, 0));
  });

  testWidgets('a link opens on its place; a name and the rules let them in', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final app = atTheDoor(rules: 'Nazik olun.', sent: sent, answer: (m, p) => m == 'auth.guest' ? {'token': 't', 'user': {'username': me}} : null);
    await show(tester, app);
    expect(find.textContaining('#toplanti-ve-planlama'), findsOneWidget);
    expect(find.textContaining('Kerem'), findsWidgets);
    await tester.tap(find.byKey(const Key('guestEnter')));
    await settle(tester);
    expect(find.text(l10n.guestNameShort), findsOneWidget);
    await tester.enterText(find.byKey(const Key('guestName')), 'Ayşe Yılmaz');
    await tester.tap(find.byKey(const Key('guestEnter')));
    await settle(tester);
    expect(find.text(l10n.guestRulesFirst), findsOneWidget);
    expect(sent.where((x) => x['m'] == 'auth.guest'), isEmpty);
    await tester.tap(find.byKey(const Key('guestRules')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('guestEnter')));
    await settle(tester);
    final asked = sent.singleWhere((x) => x['m'] == 'auth.guest');
    expect((asked['key'], asked['name'], asked['rules'], asked['puzzle']), ('anahtar', 'Ayşe Yılmaz', true, null));
    // `ready` turns the page into the guest's app, and the key is used up.
    app.debugMagnupEvent(app.sessions['g']!, 'ready', ready());
    await settle(tester);
    expect(find.byType(GuestPage), findsOneWidget);
    expect(app.pendingGuest, isNull);
    await done(tester);
  });

  testWidgets('the button asks for a solved puzzle, and says why a name is refused', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final app = atTheDoor(key: null, sent: sent, answer: (m, p) => m == 'auth.guest' ? {'err': {'code': 'conflict', 'key': 'guest.err.name_taken', 'msg': 'Bu ad kullanılıyor'}} : null);
    await show(tester, app);
    await tester.tap(find.byKey(const Key('guestButton')));
    await settle(tester);
    await tester.enterText(find.byKey(const Key('guestName')), 'Kerem');
    await tester.tap(find.byKey(const Key('guestEnter')));
    await settle(tester);
    final asked = sent.singleWhere((x) => x['m'] == 'auth.guest');
    expect((asked.containsKey('key'), (asked['puzzle'] as Map)['salt']), (false, 'tuz'));
    expect(find.text('Bu ad kullanılıyor'), findsOneWidget);
    expect(sent.where((x) => x['m'] == 'auth.guest.info').length, 2, reason: 'a new puzzle for the next try');
    await done(tester);
  });

  testWidgets('no button where the server has none', (tester) async {
    final app = atTheDoor(key: null);
    app.sessions['g']!.serverInfo!['features'] = ['guests'];
    await show(tester, app);
    expect(find.byKey(const Key('guestButton')), findsNothing);
    await done(tester);
  });

  testWidgets('waiting at the door, then in, or turned down', (tester) async {
    final sent = <Map<String, dynamic>>[];
    var waiting = true;
    final app = atTheDoor(approve: true, sent: sent, answer: (m, p) => m == 'auth.guest' ? {'token': 'jeton', 'waiting': waiting} : null);
    final s = app.sessions['g']!;
    await show(tester, app);
    await tester.enterText(find.byKey(const Key('guestName')), 'Ayşe');
    await tester.tap(find.byKey(const Key('guestEnter')));
    await settle(tester);
    expect((find.text(l10n.guestWaitTitle).evaluate().length, s.guestWait), (1, 'jeton'));
    waiting = false;
    app.debugMagnupEvent(s, 'guest.admitted', {});
    await settle(tester);
    expect(sent.last, containsPair('token', 'jeton'));
    expect(s.guestWait, isNull);
    s.guestWait = 'jeton';
    app.debugMagnupEvent(s, 'guest.refused', {'reason': 'refused'});
    app.changed();
    await settle(tester);
    expect(find.text(l10n.guestEndRefused), findsOneWidget);
    await done(tester);
  });

  testWidgets('inside there is the channel and nothing of the rest', (tester) async {
    final app = inside();
    await show(tester, app);
    expect(find.byType(GuestPage), findsOneWidget);
    expect(find.text('Teşekkürler, sesim geliyor mu?'), findsOneWidget);
    expect(find.textContaining('~4821'), findsNothing);
    for (final i in [Icons.search, Icons.push_pin_outlined, Icons.more_vert, Icons.group_outlined, Icons.notifications_outlined]) {
      expect(find.byIcon(i), findsNothing, reason: '$i');
    }
    // What is written on the button is what they may do.
    await tester.tap(find.byTooltip(l10n.chvSendFile));
    app.debugMagnupEvent(app.sessions['g']!, 'guest.perms', {'can': {...everything, 'files': false}, 'perms': 0x7fffffff});
    app.changed();
    await settle(tester);
    expect(find.byTooltip(l10n.chvSendFile), findsNothing);
    app.debugMagnupEvent(app.sessions['g']!, 'guest.perms', {'can': {...everything, 'write': false}, 'perms': 0});
    app.changed();
    await settle(tester);
    await done(tester);
  });

  testWidgets('called to a table: only the table', (tester) async {
    final app = inside(tableId: 5, channels: [], open: '', tables: [table(5, ['kerem', null, null, null])]);
    await show(tester, app, size: const Size(390, 844));
    expect(find.byKey(const Key('guestSit')), findsOneWidget);
    expect(find.text(l10n.gSit), findsOneWidget);
    expect(find.text(l10n.guestCasual), findsOneWidget);
    await done(tester);
  });

  testWidgets('a visit that ended says why on the login screen', (tester) async {
    final app = inside();
    final s = app.sessions['g']!;
    await show(tester, app);
    app.debugMagnupEvent(s, 'guest.ended', {'reason': 'removed'});
    s.authRequired = true;
    app.changed();
    await settle(tester);
    expect(find.byType(GuestPage), findsNothing);
    expect(find.text(l10n.guestEndRemoved), findsOneWidget);
    await done(tester);
  });

  testWidgets('an account from inside: register, code, and the visit is over', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final app = inside(sent: sent, answer: (m, p) => m == 'auth.register' ? {'pending': true} : null);
    await show(tester, app);
    await tester.tap(find.text(l10n.guestMakeAccount));
    await settle(tester);
    final fields = find.descendant(of: find.byType(AlertDialog), matching: find.byType(TextField));
    await tester.enterText(fields.at(0), 'ayse');
    await tester.enterText(fields.at(1), 'ayse@example.com');
    await tester.enterText(fields.at(2), 'parola123');
    await tester.tap(find.text(l10n.loginSignUp));
    await settle(tester);
    expect(find.text(l10n.loginVerifyTitle), findsOneWidget);
    await tester.enterText(find.descendant(of: find.byType(AlertDialog), matching: find.byType(TextField)), '123456');
    await tester.tap(find.text(l10n.loginVerify));
    await settle(tester);
    expect(sent.singleWhere((x) => x['m'] == 'auth.verify'), allOf(containsPair('username', 'ayse'), containsPair('code', '123456')));
    expect(find.byType(AlertDialog), findsNothing);
    await done(tester);
  });

  testWidgets('another link while inside asks first; the same link does not', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final app = inside(sent: sent);
    app.pendingGuest = 'baska';
    await show(tester, app);
    expect(find.text(l10n.guestOtherTitle), findsOneWidget);
    await tester.tap(find.text(l10n.guestOtherStay));
    await settle(tester);
    expect((app.pendingGuest, sent.any((x) => x['m'] == 'auth.logout')), (null, false));
    await done(tester);
  });

  testWidgets('a member with a guest link is told, and keeps their app', (tester) async {
    final app = hosting();
    final s = app.sessions['m']!;
    app.pendingGuest = 'anahtar';
    app.debugMagnupEvent(s, 'ready', json({...ready(channels: []), 'user': {'username': 'deniz', 'role': 'member'}, 'guest': null, 'guests': {'invite': true}}));
    expect((app.pendingGuest, s.guest, s.mayCallGuests), (null, null, true));
    expect(app.notifications.any((n) => n.body == l10n.guestMemberLink), isTrue);
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 40));
  });

  testWidgets('members: the mark, who waits, letting in', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final app = hosting(sent: sent);
    await show(tester, app);
    expect(find.byType(GuestTag), findsWidgets);
    expect(find.text(l10n.guestHere(1)), findsOneWidget);
    expect(find.text(l10n.guestAtDoor('Can Öz')), findsOneWidget);
    await tester.tap(find.byKey(const Key('admit-7')));
    await settle(tester);
    expect(sent.any((x) => x['m'] == 'guest.admit' && x['id'] == 7), isTrue);
    expect(find.text(l10n.guestAtDoor('Can Öz')), findsNothing);
    await done(tester);
  });

  testWidgets('members: removing a guest from their name', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final app = hosting(sent: sent);
    await show(tester, app);
    await tester.tap(find.text('Ayşe Yılmaz').first);
    await settle(tester);
    // Nothing of a member's menu.
    expect((find.text(l10n.pplSendMsg).evaluate().length, find.text(l10n.chvVoiceCall).evaluate().length), (0, 0));
    await tester.tap(find.text(l10n.guestRemove));
    await settle(tester);
    await tester.tap(find.text(l10n.guestRemoveBan));
    await settle(tester);
    expect(sent.singleWhere((x) => x['m'] == 'guest.remove'), allOf(containsPair('id', 8), containsPair('ban', true)));
    await done(tester);
  });

  testWidgets('calling a guest: a link with less than the panel allows', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final app = hosting(sent: sent);
    await show(tester, app);
    final context = tester.element(find.byType(HomePage));
    showCallGuest(context, app.sessions['m']!, channel: '#genel').ignore();
    await settle(tester);
    expect(find.text(l10n.guestMyLinks), findsOneWidget);
    await tester.tap(find.text(l10n.guestWhat));
    await settle(tester);
    // Only what the panel allows is offered.
    expect(find.text(l10n.guestCanVideo), findsNothing);
    await tester.ensureVisible(find.text(l10n.guestCanFiles));
    await tester.tap(find.text(l10n.guestCanFiles));
    await tester.pump();
    await tester.tap(find.byKey(const Key('guestCreate')));
    await settle(tester);
    final asked = sent.singleWhere((x) => x['m'] == 'guest.link.create');
    expect([asked['kind'], asked['channel'], asked['can'], asked['hours'], asked['uses'], asked['approve']], ['link', '#genel', {'files': false}, 24, 20, false]);
    expect(find.textContaining('/guest#'), findsOneWidget);
    await done(tester);
  });
}
