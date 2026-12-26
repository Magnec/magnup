// The Bridges page (5.0 K7) at every size, theme and text scale: ui_sweep/harness.dart.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/home_page.dart';

import 'bridge_fixture.dart';
import 'okey101_layout_test.dart' show loadFonts;
import 'ui_sweep/harness.dart';

Finder _back() => find.byType(BackButton);

Future<void> _settle(WidgetTester tester) async {
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 400));
}

Future<void> _tap(WidgetTester tester, Finder f) async {
  await tester.ensureVisible(f);
  await tester.pump(const Duration(milliseconds: 300));
  await tester.tap(f);
  await _settle(tester);
}

void main() {
  setUpAll(loadFonts);

  Future<void> manage(WidgetTester tester) => _tap(tester, find.byIcon(Icons.tune));
  Future<void> Function(WidgetTester) connect(String network, [Future<void> Function(WidgetTester)? then]) => (tester) async {
        await _tap(tester, find.text(l10n.bridgeConnect));
        await _tap(tester, find.text(network));
        await then?.call(tester);
      };
  Future<void> Function(WidgetTester) step(String state) => (tester) => _tap(tester, find.textContaining(l10n.bridgeState(state)).first);

  final qr = '2@${'AbCdEfGh1234+/' * 18}';
  sweep([
    SweepCase('köprü: sohbet listesi', app: bridgesAt, page: (_) => const HomePage(), wrap: false, readable: [() => find.text('Ali Kaya')], actions: [() => find.byIcon(Icons.tune)]),
    SweepCase('köprü: sohbet', app: () => bridgesAt(room: 1), page: (_) => const HomePage(), wrap: false, readable: [() => find.text('Ali Kaya')]),
    SweepCase('köprü: şifreli oda', app: () => bridgesAt(room: 5), page: (_) => const HomePage(), wrap: false),
    SweepCase('köprü: hesabı kopuk sohbet', app: () => bridgesAt(room: 4), page: (_) => const HomePage(), wrap: false),
    SweepCase('köprü: hesap yok', app: () => bridgesAt(accounts: []), page: (_) => const HomePage(), wrap: false, actions: [() => find.text(l10n.bridgeConnect)]),
    SweepCase('köprü: hesaplar ve bağlantılar', app: bridgesAt, page: (_) => const HomePage(), wrap: false, after: manage, actions: [_back]),
    SweepCase('köprü: bot ekle', app: bridgesAt, page: (_) => const HomePage(), wrap: false, after: (t) async {
      await manage(t);
      await _tap(t, find.text(l10n.bridgeAddBot));
      await _tap(t, find.text('Discord').last);
    }),
    SweepCase('köprü: kanal eşle', app: bridgesAt, page: (_) => const HomePage(), wrap: false, after: (t) async {
      await manage(t);
      await _tap(t, find.text(l10n.bridgeLinkChannel));
    }),
    SweepCase('köprü: ağ seç', app: () => bridgesAt(accounts: []), page: (_) => const HomePage(), wrap: false, after: (t) => _tap(t, find.text(l10n.bridgeConnect))),
    for (final n in ['Telegram', 'WhatsApp', 'Matrix', 'Slack'])
      SweepCase('köprü: $n bağla', app: () => bridgesAt(accounts: []), page: (_) => const HomePage(), wrap: false, after: connect(n)),
    SweepCase('köprü: kod', app: () => bridgesAt(accounts: [bridgeAccount(1, 'telegram', '+905551112233', 'login', {'kind': 'code', 'wrong': true})]), page: (_) => const HomePage(), wrap: false, after: step('login')),
    SweepCase('köprü: parola', app: () => bridgesAt(accounts: [bridgeAccount(1, 'telegram', '+905551112233', 'login', {'kind': 'password', 'hint': 'ilk evcil hayvan', 'wrong': true})]), page: (_) => const HomePage(), wrap: false, after: step('login')),
    SweepCase('köprü: QR', app: () => bridgesAt(accounts: [bridgeAccount(1, 'whatsapp', 'WhatsApp', 'login', {'kind': 'qr', 'qr': qr})]), page: (_) => const HomePage(), wrap: false, after: step('login')),
    SweepCase('köprü: bağlanamadı', app: () => bridgesAt(accounts: [bridgeAccount(1, 'whatsapp', 'WhatsApp', 'error', null, '@helper')]), page: (_) => const HomePage(), wrap: false, after: step('error')),
  ]);
}
