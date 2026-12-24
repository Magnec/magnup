// Screen reader check of the main screens (docs/ARAYUZ-DENETIMI.md): everything that can
// be tapped has a name a screen reader can say (Flutter's labeledTapTargetGuideline), on a
// phone and on a desktop.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/home_page.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/theme.dart';

import 'okey101_layout_test.dart' show loadFonts;
import 'ui_sweep/harness.dart';

void main() {
  setUpAll(loadFonts);

  final screens = <(String, AppState Function())>[
    ('kanal, her türlü mesaj', fakeRich),
    ('özel sohbet', () => fakeAt('zeynep_uzun_bir_kullanici_adi')),
    ('sunucu penceresi', () => fakeAt('')),
    ('bağlantı koptu', () => fakeAt('#genel', connected: false)),
    ('ana sayfa', () => fakeAt('~home')),
    ('gelen kutusu', () => fakeAt('~inbox')),
    ('etkinlikler', () => fakeAt('~events')),
    ('oyunlar', () => fakeAt('~games')),
    ('IRC', fakeIrc),
  ];

  for (final (name, app) in screens) {
    for (final size in const [Size(360, 640), Size(1280, 800)]) {
      testWidgets('$name, ${size.width.round()}x${size.height.round()}: every button has a name', (tester) async {
        final semantics = tester.ensureSemantics();
        L10n.set(const Locale('tr'));
        tester.view.physicalSize = size;
        tester.view.devicePixelRatio = 1;
        await tester.pumpWidget(AppScope(state: app(), child: MaterialApp(theme: magnupTheme(), home: const HomePage())));
        await tester.pump(const Duration(milliseconds: 500));
        await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
        await tester.pumpWidget(const SizedBox());
        // Requests to the (absent) core time out after 30 seconds.
        // (One after another: a page may start a second request when the first fails.)
        for (var i = 0; i < 3; i++) {
          await tester.pump(const Duration(seconds: 31));
        }
        tester.view.reset();
        semantics.dispose();
      });
    }
  }
}
