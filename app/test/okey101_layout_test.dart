import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/ui/game_screen.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/theme.dart';

/// A 101 table in the middle of a hand: my 21 tiles, two players opened.
Map<String, dynamic> table101({bool melds = true}) {
  var id = 0;
  Map<String, dynamic> tile(int c, int n) => {'id': ++id, 'c': c, 'n': n};
  Map<String, dynamic> laid(int c, int n) => {...tile(c, n), 'as': {'c': c, 'n': n}};
  final hand = [
    for (var n = 3; n <= 7; n++) tile(0, n),
    for (var c = 0; c < 4; c++) tile(c, 11),
    tile(1, 2), tile(1, 3), tile(1, 4),
    tile(2, 9), tile(2, 9), tile(3, 1), tile(3, 13), tile(2, 5), tile(0, 12), tile(1, 8), tile(3, 6), tile(2, 10),
  ];
  return {
    'id': 7,
    'kind': 'okey101',
    'status': 'playing',
    'seats': ['deniz', 'ece', 'mert', 'zeynep'],
    'you': 0,
    'turn': 0,
    'place': '#oyun',
    'game': {
      'hand': hand,
      'okey': {'c': 2, 'n': 7},
      'indicator': {'id': 900, 'c': 2, 'n': 6},
      'pile': 41,
      'turn': 0,
      'phase': 'play',
      'discards': [
        [tile(3, 4)],
        [tile(0, 9), tile(1, 1)],
        [tile(2, 3)],
        [tile(3, 12)],
      ],
      'melds': melds
          ? [
              {'owner': 1, 'kind': 'run', 'tiles': [for (var n = 8; n <= 12; n++) laid(1, n)]},
              {'owner': 1, 'kind': 'set', 'tiles': [laid(0, 10), laid(1, 10), laid(3, 10)]},
              {'owner': 1, 'kind': 'run', 'tiles': [for (var n = 1; n <= 4; n++) laid(3, n)]},
              {'owner': 2, 'kind': 'set', 'tiles': [laid(0, 13), laid(1, 13), laid(2, 13), laid(3, 13)]},
              {'owner': 2, 'kind': 'run', 'tiles': [for (var n = 5; n <= 9; n++) laid(0, n)]},
            ]
          : [],
      'opened': [null, 'runs', 'runs', null],
      'counts': [21, 9, 12, 21],
      'totals': [0, 0, 0, 0],
      'hand_no': 1,
      'hands': 3,
      'rules': {},
      'rule': {'open': 101, 'pairs': 5},
    },
  };
}

AppState fakeApp(Map<String, dynamic> t) {
  final app = AppState()..soundEnabled = false;
  final s = AccountSession(AccountInfo(
    id: 'm',
    name: 'Bahçe',
    autoconnect: false,
    settings: ServerSettings(host: 'm.example', nick: 'deniz'),
    magnup: MagnupSettings(server: 'https://m.example', username: 'deniz'),
  ))
    ..nick = 'deniz'
    ..state = ConnState.connected;
  s.tables[7] = t;
  app.sessions['m'] = s;
  return app;
}

Future<void> pumpTable(WidgetTester tester, Size size, {EdgeInsets padding = EdgeInsets.zero, bool melds = true}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  tester.view.padding = FakeViewPadding(left: padding.left, top: padding.top, right: padding.right, bottom: padding.bottom);
  addTearDown(tester.view.reset);
  final app = fakeApp(table101(melds: melds));
  await tester.pumpWidget(AppScope(state: app, child: MaterialApp(theme: magnupTheme(), home: const GameScreen(accountId: 'm', id: 7))));
  await tester.pump(const Duration(milliseconds: 500));
}

Future<void> leave(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump(const Duration(seconds: 1));
}

/// The app's own font, so text is measured as on a phone (the test font is much wider).
Future<void> loadFonts() async {
  final loader = FontLoader('Manrope');
  for (final w in [400, 500, 600, 700, 800]) {
    loader.addFont(File('assets/fonts/Manrope-$w.ttf').readAsBytes().then((b) => ByteData.sublistView(b)));
  }
  await loader.load();
}

void main() {
  setUpAll(loadFonts);

  // Phones on their side (also beside a notch, and a small one), upright, and a desktop.
  for (final (name, size, pad, minTile) in [
    ('740x360 yatay', const Size(740, 360), EdgeInsets.zero, 18.0),
    ('800x360 yatay, çentikli', const Size(800, 360), const EdgeInsets.symmetric(horizontal: 32), 18.0),
    ('640x320 yatay', const Size(640, 320), EdgeInsets.zero, 15.0),
    ('360x740 dikey', const Size(360, 740), const EdgeInsets.only(top: 24), 24.0),
    ('1280x800 masaüstü', const Size(1280, 800), EdgeInsets.zero, 30.0),
  ]) {
    testWidgets('101 fits without overflow: $name', (tester) async {
      await pumpTable(tester, size, padding: pad);
      expect(tester.takeException(), isNull);
      final screen = Offset.zero & size;
      // Every tile of my rack is on screen and big enough to tap.
      for (var id = 1; id <= 21; id++) {
        final r = tester.getRect(find.byKey(ValueKey('t$id')));
        expect(screen.contains(r.topLeft) && screen.contains(r.bottomRight - const Offset(0.1, 0.1)), isTrue, reason: 'tile $id at $r');
        expect(r.width, greaterThanOrEqualTo(minTile), reason: 'tile $id at $r');
      }
      // The melds on the cloth are shown, and the buttons are on screen.
      expect(find.text('ece · seriden açtı'), findsOneWidget);
      for (final label in ['Perlerin 97 / 101', 'Attıkların', 'Soldan']) {
        expect(screen.contains(tester.getCenter(find.text(label))), isTrue, reason: label);
      }
      // A tile can be picked.
      await tester.tap(find.byKey(const ValueKey('t1')));
      await tester.pump();
      expect(tester.takeException(), isNull);
      await leave(tester);
    });
  }
}
