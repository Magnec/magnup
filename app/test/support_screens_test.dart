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
  const sections = {'uyeler': 'Üyeler', 'ekipler': 'Ekipler', 'kanallar': 'Kanallar', 'hazir': 'Hazır yanıtlar', 'makro': 'Makrolar', 'alan': 'Özel alanlar', 'saklama': 'Saklama ve KVKK', 'kurallar': 'Otomasyon kuralları', 'mesai': 'Mesai saatleri ve SLA', 'anket': 'Memnuniyet anketi', 'raporlar': 'Raporlar'};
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
      await tester.tap(find.byTooltip(l10n.supportManage));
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

  // What the sixth round added: each opened the way a person opens it.
  for (final (kind, size, palette) in [('masa', const Size(1280, 860), themeNight), ('gunduz', const Size(1280, 860), themeDay), ('tel', const Size(360, 760), themeNight)]) {
    testWidgets('daily tools, $kind', (tester) async {
      final (app, s) = supportFixture();
      final small = size.width < 600;
      if (small) s.support.openConv = null;
      app.debugCore = (cmd) {
        if (cmd['cmd'] == 'magnup_request') {
          final r = switch (cmd['m']) {
            'support.contact.list' => {'contacts': [for (final (i, n) in ['Ayşe Demir', 'Mehmet Öz', 'Selin Arslan', 'Can Yıldız', 'Zeynep Kılıç'].indexed) {'id': (i + 1) * 10, 'name': n, 'email': 'musteri$i@example.com', 'phone': '', 'attrs': {}, 'blocked': i == 3, 'verified': i == 0, 'updated': minutesAgo(i * 400)}], 'more': false},
            'support.labels' => {'labels': [{'label': 'kargo', 'count': 121}, {'label': 'iade', 'count': 96}]},
            'support.identity.new' => {'secret': 'w7Qm2vRk9TzL4bXc8NpJ6hYd3FsGa5Ue'},
            'support.member.notify' => {'notify': <String, dynamic>{}},
            _ => <String, dynamic>{},
          };
          Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, cmd['req'] as int, r));
        }
        return {'ok': true};
      };
      MagnupColors.palette = palette;
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      final key = GlobalKey();
      await tester.pumpWidget(AppScope(state: app, child: RepaintBoundary(key: key, child: MaterialApp(debugShowCheckedModeBanner: false, theme: magnupTheme(), locale: const Locale('tr'), localizationsDelegates: AppLocalizations.localizationsDelegates, supportedLocales: AppLocalizations.supportedLocales, home: Scaffold(body: SupportView(session: s))))));
      Future<void> settle() async {
        await tester.pump();
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pump(const Duration(milliseconds: 400));
        await tester.pump(const Duration(milliseconds: 400));
        expect(tester.takeException(), isNull);
      }

      await settle();
      Future<void> shot(String n) => _save(tester, key, '$kind-yeni-$n');
      Future<void> tap(Finder f) async {
        await tester.tap(f);
        await settle();
      }

      Future<void> menu(String item) async {
        await tap(find.byTooltip('Liste işlemleri'));
        await tap(find.text(item));
      }

      await shot('liste');
      await tap(find.byTooltip('Süz'));
      await shot('suz');
      await tester.tapAt(const Offset(5, 5));
      await settle();
      await menu('Birden çok seç');
      await tap(find.text('Mehmet Öz').first);
      await tap(find.text('Can Yıldız').first);
      await shot('toplu');
      await tap(find.byTooltip('Kapat').first);
      await menu('Bildirimlerim');
      await shot('bildirim');
      await tap(find.text('Kapat'));
      await menu('Klavye kısayolları');
      await shot('kisayol');
      await tap(find.text('Kapat'));
      await menu('Müşteriler');
      await shot('musteriler');
      await tap(find.text('Ayşe Demir').last);
      await shot('musteri');
      await tap(find.text('Düzenle'));
      await shot('musteri-duzenle');
      await tap(find.text('Vazgeç'));
      await tap(find.byTooltip('Müşteri işlemleri'));
      await shot('musteri-menu');
      await tap(find.text('Başka kayıtla birleştir'));
      await shot('birlestir');
      await tap(find.text('Vazgeç').last);
      if (small) await tap(find.byType(BackButton).last);
      await tap(find.byType(BackButton).last);
      if (small) await tap(find.text('Ayşe Demir').first);
      if (small) {
        await tap(find.byTooltip(l10n.supportMore));
        await tap(find.text('Ekibe sor'));
      } else {
        await tap(find.byTooltip('Ekibe sor'));
      }
      await tester.enterText(find.byType(TextField).last, '1042 numaralı paket çıktı mı?');
      await settle();
      await shot('ekibe-sor');
      await tap(find.text('Vazgeç').last);
      await tester.enterText(find.byType(TextField).last, 'Merhaba @e');
      await tap(find.text('İç not'));
      await shot('anma');
      await tester.enterText(find.byType(TextField).last, '');
      await tap(find.byTooltip('Makrolar'));
      await shot('makro-sec');
      await tester.tapAt(const Offset(5, 5));
      await settle();
      if (small) await tap(find.byIcon(Icons.arrow_back));
      await tap(find.byTooltip(l10n.supportManage));
      await tester.ensureVisible(find.text('Makrolar').first);
      await tap(find.text('Makrolar').first);
      await tap(find.text('Kargoya verildi, kapat'));
      await shot('makro');
      await tap(small ? find.byTooltip('Kapat').first : find.text('Vazgeç'));
      if (small) await tap(find.byType(BackButton));
      await tester.ensureVisible(find.text('Özel alanlar').first);
      await tap(find.text('Özel alanlar').first);
      await tap(find.text('Şehir'));
      await shot('alan');
      await tap(find.text('Vazgeç'));
      if (small) await tap(find.byType(BackButton));
      await tester.ensureVisible(find.text('Kanallar').first);
      await tap(find.text('Kanallar').first);
      await tester.ensureVisible(find.byTooltip('Diğer işlemler').at(2));
      await tap(find.byTooltip('Diğer işlemler').at(2));
      await shot('kanal-menu');
      await tap(find.text('Kimler görebilir'));
      await tap(find.text('Yalnız seçtiklerim'));
      await shot('erisim');
      await tap(find.text('Vazgeç'));
      await tap(find.byTooltip('Diğer işlemler').at(2));
      await tap(find.text('İmzalı müşteri kimliği'));
      await tap(find.text('Anahtar oluştur'));
      await shot('kimlik');
      await tester.pumpWidget(const SizedBox());
      await tester.pump(const Duration(minutes: 2));
      tester.view.reset();
    }, skip: !_on);
  }
}
