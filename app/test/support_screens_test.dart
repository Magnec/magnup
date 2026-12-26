// Screenshots of the support centre with the app's real fonts, for looking at the design
// (docs/OMNICHANNEL.md). Runs only with SHOTS=1:
//   SHOTS=1 flutter test test/support_screens_test.dart   → /tmp/magnup-shots/*.png

import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/support_ui.dart';
import 'package:magnup/ui/theme.dart';

import 'support_fixture.dart';

final _on = Platform.environment['SHOTS'] == '1';

Future<void> _fonts() async {
  final m = FontLoader('Manrope');
  for (final w in [400, 500, 600, 700, 800]) {
    m.addFont(File('assets/fonts/Manrope-$w.ttf').readAsBytes().then((b) => ByteData.sublistView(b)));
  }
  await m.load();
  final sdk = Platform.environment['FLUTTER_ROOT'] ?? '/tmp/flutter-sdk';
  final icons = FontLoader('MaterialIcons')..addFont(File('$sdk/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf').readAsBytes().then((b) => ByteData.sublistView(b)));
  await icons.load();
}

Future<void> _shot(WidgetTester tester, String name, Size size, Widget body, {Palette palette = themeNight}) async {
  MagnupColors.palette = palette;
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  final key = GlobalKey();
  final (app, _) = supportFixture();
  await tester.pumpWidget(AppScope(state: app, child: RepaintBoundary(key: key, child: MaterialApp(debugShowCheckedModeBanner: false, theme: magnupTheme(), locale: const Locale('tr'), localizationsDelegates: AppLocalizations.localizationsDelegates, supportedLocales: AppLocalizations.supportedLocales, home: Scaffold(body: body)))));
  await tester.pump(const Duration(milliseconds: 200));
  expect(tester.takeException(), isNull);
  await _save(tester, key, name);
  tester.view.reset();
}

Future<void> _save(WidgetTester tester, GlobalKey key, String name) async {
  await tester.runAsync(() async {
    final b = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    final img = await b.toImage();
    final png = await img.toByteData(format: ui.ImageByteFormat.png);
    Directory('/tmp/magnup-shots').createSync(recursive: true);
    File('/tmp/magnup-shots/$name.png').writeAsBytesSync(png!.buffer.asUint8List());
  });
}

void main() {
  setUpAll(() async {
    if (_on) await _fonts();
    L10n.set(const Locale('tr'));
  });

  testWidgets('desktop, night', (tester) async {
    final (_, s) = supportFixture();
    await _shot(tester, 'desktop-night', const Size(1440, 900), SupportView(session: s));
  }, skip: !_on);

  testWidgets('desktop, day', (tester) async {
    final (_, s) = supportFixture();
    await _shot(tester, 'desktop-day', const Size(1440, 900), SupportView(session: s), palette: themeDay);
  }, skip: !_on);

  testWidgets('phone: list and conversation', (tester) async {
    final (_, s) = supportFixture();
    s.support.openConv = null;
    await _shot(tester, 'phone-list', const Size(390, 844), SupportView(session: s));
    final (_, s2) = supportFixture();
    await _shot(tester, 'phone-thread', const Size(390, 844), SupportView(session: s2));
  }, skip: !_on);

  // Every section of the manage page, as a person reaches it.
  const sections = {'uyeler': 'Üyeler', 'ekipler': 'Ekipler', 'kanallar': 'Kanallar', 'hazir': 'Hazır yanıtlar', 'kurallar': 'Otomasyon kuralları', 'mesai': 'Mesai saatleri ve SLA', 'anket': 'Memnuniyet anketi', 'raporlar': 'Raporlar'};
  for (final (kind, size, palette) in [('masa', const Size(1280, 900), themeNight), ('gunduz', const Size(1280, 900), themeDay), ('tel', const Size(360, 760), themeNight)]) {
    testWidgets('manage sections, $kind', (tester) async {
      final (app, s) = supportFixture();
      if (size.width < 600) s.support.openConv = null;
      final rules = [
        for (final r in s.support.rules!)
          {'id': r.id, 'name': r.name, 'enabled': r.enabled, 'trigger': r.trigger, 'match': r.any ? 'any' : 'all', 'conditions': r.conditions, 'actions': r.actions, 'stop': r.stop, 'runs': r.runs, 'last_run': r.lastRun}
      ];
      app.debugCore = (cmd) {
        if (cmd['cmd'] == 'magnup_request') {
          final r = switch (cmd['m']) { 'support.report' => supportReportFixture(), 'support.rule.list' => {'rules': rules}, 'support.conv.messages' => {'messages': [{'id': 1, 'conversation': 1, 'kind': 'in', 'text': 'Merhaba, 1042 numaralı siparişim hâlâ gelmedi, ne zaman gelir?', 'created': minutesAgo(4)}, {'id': 2, 'conversation': 1, 'kind': 'out', 'author': 'deniz', 'text': 'Hemen bakıyorum.', 'delivery': 'read', 'created': minutesAgo(3)}, {'id': 3, 'conversation': 1, 'kind': 'out', 'author': 'deniz', 'text': 'Bugün kargoya veriliyor; takip numarası SMS ile gelecek.', 'delivery': 'delivered', 'created': minutesAgo(2)}]}, _ => <String, dynamic>{} };
          Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, cmd['req'] as int, r));
        }
        return {'ok': true};
      };
      MagnupColors.palette = palette;
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      final key = GlobalKey();
      await tester.pumpWidget(AppScope(state: app, child: RepaintBoundary(key: key, child: MaterialApp(debugShowCheckedModeBanner: false, theme: magnupTheme(), locale: const Locale('tr'), localizationsDelegates: AppLocalizations.localizationsDelegates, supportedLocales: AppLocalizations.supportedLocales, home: Scaffold(body: SupportView(session: s))))));
      await tester.pump();
      Future<void> settle() async {
        await tester.pump();
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pump(const Duration(milliseconds: 400));
        await tester.pump(const Duration(milliseconds: 400));
        expect(tester.takeException(), isNull);
      }

      if (size.width < 600) {
        await _save(tester, key, '$kind-liste');
        await tester.tap(find.text('Ayşe Demir'));
        await settle();
        await _save(tester, key, '$kind-konusma');
        await tester.tap(find.text('Ayşe Demir'));
        await settle();
        await _save(tester, key, '$kind-musteri');
        await tester.tapAt(const Offset(180, 40));
        await settle();
        await tester.tap(find.byIcon(Icons.arrow_back));
        await settle();
      }
      await tester.tap(find.byIcon(Icons.tune));
      await settle();
      if (size.width < 600) await _save(tester, key, '$kind-menu');
      for (final MapEntry(key: name, value: title) in sections.entries) {
        await tester.ensureVisible(find.text(title).first);
        await tester.pump();
        await tester.tap(find.text(title).first);
        await settle();
        await _save(tester, key, '$kind-$name');
        if (name == 'mesai' || name == 'raporlar') {
          await tester.dragFrom(Offset(size.width * 0.6, size.height * 0.75), const Offset(0, -560));
          await settle();
          await _save(tester, key, '$kind-$name-2');
        }
        if (name == 'kurallar') {
          await tester.tap(find.text('İadeler iade ekibine'));
          await settle();
          await _save(tester, key, '$kind-kural');
          await tester.tap(size.width < 600 ? find.byTooltip('Kapat').first : find.text('Vazgeç'));
          await settle();
        }
        if (name == 'kanallar' && palette == themeNight) {
          await tester.tap(find.text('Kanal ekle'));
          await settle();
          await _save(tester, key, '$kind-kanal-sec');
          await tester.tap(find.text('WhatsApp').last);
          await settle();
          await _save(tester, key, '$kind-kanal-whatsapp');
          await tester.tap(find.text('Vazgeç'));
          await settle();
        }
        if (size.width < 600) {
          await tester.tap(find.byType(BackButton));
          await settle();
        }
      }
      await tester.pumpWidget(const SizedBox());
      await tester.pump(const Duration(minutes: 2));
      tester.view.reset();
    }, skip: !_on);
  }
}
