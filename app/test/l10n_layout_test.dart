// Layout under other languages (docs/COK-DIL.md §7.5): main screens built right-to-left
// and with texts about 40% longer than English (tools/i18n-pseudo.py), on a phone and a
// desktop, must not overflow or throw.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/command_menu.dart';
import 'package:magnup/ui/game_screen.dart';
import 'package:magnup/ui/home_page.dart';
import 'package:magnup/ui/inbox_ui.dart';
import 'package:magnup/ui/onboarding.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/settings_page.dart';
import 'package:magnup/ui/theme.dart';

import 'l10n_pseudo.dart';
import 'okey101_layout_test.dart' show fakeApp, loadFonts, table101;

AppState _app() {
  final app = AppState()..soundEnabled = false;
  final info = AccountInfo(
    id: 'a',
    name: 'Bahçe',
    autoconnect: false,
    settings: ServerSettings(host: 'a.example', nick: 'deniz'),
    magnup: MagnupSettings(server: 'https://a.example', username: 'deniz'),
  );
  final s = AccountSession(info)
    ..nick = 'deniz'
    ..state = ConnState.connected;
  app.sessions['a'] = s;
  return app;
}

InboxGroup _group() {
  final line = ChatLine(time: DateTime.now().subtract(const Duration(minutes: 5)), kind: LineKind.message, from: 'kerem', spans: const [StyledSpan('@deniz akşam geliyor musun?')], msgid: '9');
  return InboxGroup(id: 9, kind: 'mention', buffer: '#genel', line: line, people: ['kerem', 'ece', 'ali'], peopleCount: 5, count: 7, unread: 3);
}

Future<void> _pump(WidgetTester tester, Size size, AppState app, Widget home, {bool rtl = false}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(AppScope(
    state: app,
    child: MaterialApp(
      theme: magnupTheme(),
      builder: (context, child) => Directionality(textDirection: rtl ? TextDirection.rtl : TextDirection.ltr, child: child!),
      home: home,
    ),
  ));
  await tester.pump(const Duration(milliseconds: 300));
}

Future<void> _leave(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump(const Duration(seconds: 1));
}

void main() {
  setUpAll(loadFonts);
  tearDown(() => L10n.set(const Locale('tr')));

  final screens = <(String, AppState Function(), Widget Function())>[
    ('home', AppState.new, () => const HomePage()),
    ('onboarding', AppState.new, () => const OnboardingPage()),
    for (var i = 0; i < 8; i++) ('settings $i', _app, () => SettingsPage(initial: i)),
    ('inbox row', _app, () => Scaffold(body: InboxGroupTile(session: _app().sessions['a']!, group: _group(), onTap: () {}))),
    ('101 okey', () => fakeApp(table101()), () => const GameScreen(accountId: 'm', id: 7)),
    (
      'command menu',
      _app,
      () => Scaffold(
            body: Align(
              alignment: AlignmentDirectional.bottomStart,
              child: CommandMenuView(model: CommandMenuModel.of('/', clientCommands, const [])!, selected: 0, onPick: (_) {}),
            ),
          ),
    ),
  ];

  for (final (mode, rtl) in [('right-to-left', true), ('long texts', false)]) {
    for (final (device, size) in [('phone', const Size(360, 740)), ('desktop', const Size(1280, 800))]) {
      for (final (name, app, home) in screens) {
        testWidgets('$mode, $device: $name', (tester) async {
          if (rtl) {
            L10n.set(const Locale('tr'));
          } else {
            L10n.current = PseudoLocalizations();
          }
          await _pump(tester, size, app(), home(), rtl: rtl);
          expect(tester.takeException(), isNull);
          await _leave(tester);
        });
      }
    }
  }

  test('the language list names each language in itself', () {
    expect(L10n.nameOf(const Locale('tr')), 'Türkçe');
    expect(L10n.nameOf(const Locale('en')), 'English');
    expect(L10n.resolveList(const [Locale('de'), Locale('tr', 'TR')]).languageCode, 'tr');
    expect(L10n.resolveList(const [Locale('fa')]).languageCode, 'en');
  });
}
