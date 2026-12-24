// The screen sweep (docs/ARAYUZ-DENETIMI.md): main screens, pages of a Magnup server,
// settings, and the dialogs, at every size, text size and language of
// test/ui_sweep/harness.dart. Dialogs are in ui_sweep_dialogs_test.dart.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/chat_view.dart';
import 'package:magnup/ui/home_page.dart';
import 'package:magnup/ui/onboarding.dart';
import 'package:magnup/ui/settings_page.dart';
import 'package:magnup/ui/theme.dart';
import 'package:magnup/ui/theme_page.dart';
import 'package:magnup/ui/profile_page.dart';
import 'package:magnup/ui/discover_page.dart';

import 'okey101_layout_test.dart' show loadFonts;
import 'ui_sweep/harness.dart';

Finder _send() => find.byTooltip(l10n.commonSend);
Finder _record() => find.byTooltip(l10n.chvRecordVoice);
Finder _menu() => find.byTooltip(l10n.pagesChannelsServers);
Finder _back() => find.byType(BackButton);

/// The window's name in the chat header.
Finder Function() _title(String t) => () => find.descendant(of: find.byType(ChatView), matching: find.text(t));

Future<void> _push(BuildContext context, Widget page) => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => page));

/// #genel as a forum or a walkie-talkie (telsiz) channel.
AppState _kind(String kind) {
  final app = fakeAt('#genel');
  app.sessions['m']!.buffer('#genel').kind = kind;
  return app;
}

void main() {
  setUpAll(loadFonts);

  Future<void> openDrawer(WidgetTester tester) async {
    final menu = _menu();
    if (menu.evaluate().isNotEmpty) await tester.tap(menu.first);
  }

  Future<void> typeHello(WidgetTester tester) async {
    await tester.enterText(find.byType(TextField).last, 'Merhaba, akşam geliyor musun?');
  }

  sweep([
    SweepCase('ana sayfa: kanal', app: () => fakeAt('#genel'), page: (_) => const HomePage(), wrap: false, actions: [_record], readable: [_title('genel')]),
    SweepCase('ana sayfa: kanal, yazı yazılmış', app: () => fakeAt('#genel'), page: (_) => const HomePage(), wrap: false, after: typeHello, actions: [_send]),
    SweepCase('ana sayfa: her türlü mesaj, şifreli kanal (4.2)', app: fakeRich, page: (_) => const HomePage(), wrap: false, actions: [_record], readable: [_title('genel')]),
    SweepCase('ana sayfa: özel sohbet', app: () => fakeAt('zeynep_uzun_bir_kullanici_adi'), page: (_) => const HomePage(), wrap: false, actions: [_record], readable: [_title('zeynep_uzun_bir_kullanici_adi')]),
    SweepCase('ana sayfa: sunucu penceresi', app: () => fakeAt(''), page: (_) => const HomePage(), wrap: false),
    SweepCase('ana sayfa: bağlantı koptu (4.2 şeridi)', app: () => fakeAt('#genel', connected: false), page: (_) => const HomePage(), wrap: false, actions: [
      () => button(l10n.connRetryNow),
    ]),
    SweepCase('ana sayfa: sunucuda arama açık', app: () => fakeAt('#genel')..searchOpen = true, page: (_) => const HomePage(), wrap: false),
    SweepCase('ana sayfa: forum kanalı', app: () => _kind('forum'), page: (_) => const HomePage(), wrap: false),
    SweepCase('ana sayfa: telsiz kanalı', app: () => _kind('ptt'), page: (_) => const HomePage(), wrap: false),
    SweepCase('ana sayfa: IRC kanalı', app: fakeIrc, page: (_) => const HomePage(), wrap: false),
    SweepCase('ana sayfa: sunucu yok', app: fakeEmpty, page: (_) => const HomePage(), wrap: false),
    SweepCase('telefon: çekmece açık', app: () => fakeAt('#genel'), page: (_) => const HomePage(), wrap: false, after: openDrawer, full: false),
    for (final p in ['~home', '~inbox', '~events', '~games', '~radio', '~news', '~rules'])
      SweepCase('sunucu sayfası $p', app: () => fakeAt(p), page: (_) => const HomePage(), wrap: false),
    SweepCase('karşılama (ilk açılış)', app: fakeEmpty, page: (_) => const OnboardingPage(), wrap: false),
    for (var i = 0; i < 8; i++) SweepCase('ayarlar $i', app: () => fakeAt('#genel'), open: (c, _) => _push(c, SettingsPage(initial: i)), actions: [_back]),
    SweepCase('görünüm', app: () => fakeAt('#genel'), open: (c, _) => _push(c, const AppearancePage()), actions: [_back]),
    SweepCase('tema düzenleyici', app: () => fakeAt('#genel'), open: (c, _) => _push(c, ThemeEditorPage(base: MagnupColors.palette)), actions: [_back]),
    SweepCase('profil', app: () => fakeAt('#genel'), open: (c, _) => _push(c, const ProfilePage()), actions: [_back]),
    SweepCase('sunucu keşfet', app: () => fakeAt('#genel'), open: (c, _) => showDiscoverPage(c), actions: [() => find.byTooltip(l10n.commonClose)]),
  ]);
}
