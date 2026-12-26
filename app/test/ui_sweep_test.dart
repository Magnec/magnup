// The screen sweep (docs/ARAYUZ-DENETIMI.md): main screens, pages of a Magnup server,
// settings, and the dialogs, at every size, text size and language of
// test/ui_sweep/harness.dart. Dialogs are in ui_sweep_dialogs_test.dart.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/support_model.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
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
import 'support_fixture.dart';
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

/// "Mine" with nothing in it while twelve others wait; or a workspace without a channel yet.
AppState _waiting({int? conv, bool empty = false}) {
  final app = supportAt(conv: conv);
  final sp = app.sessions.values.first.support;
  sp.filter = SupportFilter.mine;
  if (conv == null) sp.convs.clear();
  if (empty) {
    sp.inboxes.clear();
  } else {
    for (var i = 0; i < 12; i++) {
      sp.waiting[100 + i] = SupportWaiting(mine: false, unread: 1);
    }
  }
  return app;
}

/// Selin (from the site) asks to be called, or is on a call with me.
AppState _site({bool call = false}) {
  final app = supportAt(conv: 3);
  final s = app.sessions.values.first;
  if (call) {
    app.call = CallInfo(accountId: 'a', id: 9, peer: 'visitor~9', video: true, incoming: false, room: 'call:9', state: 'active', guest: const CallGuest('Selin Arslan', 7, 3));
    app.voice.callPeer = 'visitor~9';
  } else {
    s.support.asks.add(SupportAsk(7, 3, 'Selin Arslan', true));
  }
  return app;
}

/// The server's owner stopped the workspace, and it is over its month's plan.
AppState _stopped() {
  final app = supportAt();
  final sp = app.sessions.values.first.support;
  final w = sp.workspaces.first;
  sp.workspaces = [SupportWs(w.id, w.name, w.role, w.settings, w.ai, true, true)];
  return app;
}

/// The customers' list answers, and so does a site asking for its secret.
AppState _people() {
  final app = supportAt();
  final s = app.sessions.values.first;
  final base = app.debugCore;
  app.debugCore = (cmd) {
    final r = switch (cmd['m']) {
      'support.contact.list' => {
          'contacts': [for (final (i, n) in ['Ayşe Demir', 'Mehmet Öz', 'Selin Arslan'].indexed) {'id': (i + 1) * 10, 'name': n, 'email': 'cok.uzun.bir.adres.$i@example.com', 'phone': '', 'attrs': <String, dynamic>{}, 'blocked': i == 1, 'verified': i == 0, 'updated': 1000}],
          'more': true,
        },
      'support.identity.new' => {'secret': 'w7Qm2vRk9TzL4bXc8NpJ6hYd3FsGa5Ue'},
      _ => null,
    };
    if (r == null) return base?.call(cmd) ?? {'ok': true};
    Future<void>.microtask(() => app.debugMagnupReply(s, cmd['req'] as int, r));
    return {'ok': true};
  };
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

  // Support → manage, then one of its sections as a person reaches it.
  Future<void> Function(WidgetTester) manage([String Function()? section]) => (tester) async {
        await tester.tap(find.byTooltip(l10n.supportManage));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 400));
        if (section == null) return;
        final t = find.text(section());
        await tester.ensureVisible(t.first);
        await tester.pump(const Duration(milliseconds: 300));
        await tester.tap(t.first);
      };

  // … and an item of the site widget's menu there.
  Future<void> Function(WidgetTester) widgetMenu(String Function() item) => (tester) async {
        Future<void> tap(Finder f) async {
          await tester.ensureVisible(f);
          await tester.pump(const Duration(milliseconds: 300));
          await tester.tap(f);
          await tester.pump();
          await tester.pump(const Duration(milliseconds: 400));
        }

        await manage(() => l10n.supportChannels)(tester);
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 400));
        await tap(find.byTooltip(l10n.supportMore).at(2));
        await tap(find.text(item()).last);
      };

  // Taps one thing after another, waiting for what each opens.
  Future<void> Function(WidgetTester) steps(List<Finder Function()> all) => (tester) async {
        for (final f in all) {
          await tester.pump();
          await tester.pump(const Duration(milliseconds: 400));
          await tester.ensureVisible(f());
          await tester.pump(const Duration(milliseconds: 300));
          await tester.tap(f());
          await tester.pump();
          await tester.pump(const Duration(milliseconds: 400));
        }
        await tester.pump(const Duration(milliseconds: 400));
      };
  List<Finder Function()> listMenu(String Function() item) => [() => find.byTooltip(l10n.supportListMenu), () => find.text(item())];

  // … and one of the API section's "add" buttons.
  Future<void> Function(WidgetTester) apiAdd(String Function() button) => (tester) async {
        await manage(() => l10n.supportApi)(tester);
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 400));
        await tester.ensureVisible(find.byTooltip(button()));
        await tester.pump(const Duration(milliseconds: 300));
        await tester.tap(find.byTooltip(button()));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 400));
      };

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
    SweepCase('destek: konuşma listesi', app: supportAt, page: (_) => const HomePage(), wrap: false, readable: [() => find.text('Ayşe Demir')], actions: [() => find.byTooltip(l10n.supportManage)]),
    SweepCase('destek: konuşma', app: () => supportAt(conv: 1), page: (_) => const HomePage(), wrap: false, readable: [() => find.text('Ayşe Demir')]),
    SweepCase('destek: kimsenin üstlenmediği konuşma', app: () => _waiting(conv: 5), page: (_) => const HomePage(), wrap: false, readable: [() => find.text('Zeynep Kılıç')]),
    SweepCase('destek: ziyaretçi görüşme istiyor', app: _site, page: (_) => const HomePage(), wrap: false, readable: [() => find.text(l10n.supportAskVideo('Selin Arslan'))], actions: [() => button(l10n.callAnswer)]),
    SweepCase('destek: ziyaretçiyle görüşme', app: () => _site(call: true), page: (_) => const HomePage(), wrap: false, readable: [() => find.text('Selin Arslan')]),
    SweepCase('destek: bekleyen var', app: _waiting, page: (_) => const HomePage(), wrap: false, readable: [() => find.text(l10n.supportFresh(12))]),
    SweepCase('destek: kanal yok', app: () => _waiting(empty: true), page: (_) => const HomePage(), wrap: false, full: false),
    SweepCase('destek: balonu düzenle', app: supportAt, page: (_) => const HomePage(), wrap: false, after: widgetMenu(() => l10n.commonEdit)),
    SweepCase('destek: webhook ekle', app: supportAt, page: (_) => const HomePage(), wrap: false, after: apiAdd(() => l10n.supportAddHook)),
    SweepCase('destek: API anahtarı oluştur', app: supportAt, page: (_) => const HomePage(), wrap: false, after: apiAdd(() => l10n.supportAddKey)),
    SweepCase('destek: makale ekle', app: supportAt, page: (_) => const HomePage(), wrap: false, after: (tester) async {
      await manage(() => l10n.supportArticles)(tester);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tap(find.text(l10n.supportAddArticle));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
    }),
    SweepCase('destek: süzgeç', app: supportAt, page: (_) => const HomePage(), wrap: false, after: steps([() => find.byTooltip(l10n.supportNarrow)]), actions: [() => button(l10n.supportNarrowApply)]),
    SweepCase('destek: arama', app: supportAt, page: (_) => const HomePage(), wrap: false, after: steps([() => find.byTooltip(l10n.supportSearch)]), actions: [() => find.byTooltip(l10n.supportSearchClose)]),
    SweepCase('destek: toplu işlem', app: supportAt, page: (_) => const HomePage(), wrap: false, after: steps(listMenu(() => l10n.supportSelectMany)), actions: [() => find.byTooltip(l10n.supportAssign)]),
    SweepCase('destek: durdurulmuş alan', app: _stopped, page: (_) => const HomePage(), wrap: false, readable: [() => find.text(l10n.supportSuspended)]),
    SweepCase('destek: bildirimlerim', app: supportAt, page: (_) => const HomePage(), wrap: false, after: steps(listMenu(() => l10n.supportNotices))),
    SweepCase('destek: kısayollar', app: supportAt, page: (_) => const HomePage(), wrap: false, after: steps(listMenu(() => l10n.supportShortcuts))),
    SweepCase('destek: müşteriler', app: _people, page: (_) => const HomePage(), wrap: false, after: steps(listMenu(() => l10n.supportCustomers)), readable: [() => find.text('Selin Arslan').last]),
    SweepCase('destek: müşteri kartı', app: _people, page: (_) => const HomePage(), wrap: false, after: steps([...listMenu(() => l10n.supportCustomers), () => find.text('Ayşe Demir').last]), readable: [() => find.text(l10n.supportVerified)]),
    SweepCase('destek: müşteri düzenle', app: _people, page: (_) => const HomePage(), wrap: false, after: steps([...listMenu(() => l10n.supportCustomers), () => find.text('Ayşe Demir').last, () => button(l10n.commonEdit)]), actions: [() => button(l10n.commonSave)]),
    SweepCase('destek: hangi kayıt aynı kişi', app: _people, page: (_) => const HomePage(), wrap: false, after: steps([...listMenu(() => l10n.supportCustomers), () => find.text('Ayşe Demir').last, () => find.byTooltip(l10n.supportCustomerMenu), () => find.text(l10n.supportJoin)])),
    SweepCase('destek: makro seç', app: () => supportAt(conv: 1), page: (_) => const HomePage(), wrap: false, after: steps([() => find.byTooltip(l10n.supportMacros)])),
    SweepCase('destek: hazır yanıt', app: supportAt, page: (_) => const HomePage(), wrap: false, after: (tester) async {
      await manage(() => l10n.supportCanned)(tester);
      await steps([() => find.text('/kargo')])(tester);
    }, actions: [() => button(l10n.commonSave)]),
    SweepCase('destek: bekleme kuralı', app: supportAt, page: (_) => const HomePage(), wrap: false, after: (tester) async {
      await manage(() => l10n.supportRules)(tester);
      await steps([() => find.text(l10n.supportAddRule).first])(tester);
    }, actions: [() => button(l10n.commonSave)]),
    SweepCase('destek: makro düzenle', app: supportAt, page: (_) => const HomePage(), wrap: false, after: (tester) async {
      await manage(() => l10n.supportMacros)(tester);
      await steps([() => find.text('Kargoya verildi, kapat')])(tester);
    }, actions: [() => button(l10n.commonSave)]),
    SweepCase('destek: alan düzenle', app: supportAt, page: (_) => const HomePage(), wrap: false, after: (tester) async {
      await manage(() => l10n.supportFields)(tester);
      await steps([() => find.text('Şehir')])(tester);
    }, actions: [() => button(l10n.commonSave)]),
    SweepCase('destek: kanalı kimler görür', app: supportAt, page: (_) => const HomePage(), wrap: false, after: (tester) async {
      await widgetMenu(() => l10n.supportAccess)(tester);
      await steps([() => find.text(l10n.supportAccessSome)])(tester);
    }, actions: [() => button(l10n.commonSave)]),
    SweepCase('destek: imzalı kimlik', app: _people, page: (_) => const HomePage(), wrap: false, after: (tester) async {
      await widgetMenu(() => l10n.supportIdentity)(tester);
      await steps([() => find.text(l10n.supportIdentityStart)])(tester);
    }, actions: [() => button(l10n.commonClose)]),
    SweepCase('destek: yardımcı menüsü', app: () => supportAt(conv: 1), page: (_) => const HomePage(), wrap: false, full: false, after: (tester) async {
      await tester.tap(find.byTooltip(l10n.supportAiAsk));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
    }),
    SweepCase('destek: balonun kodu', app: supportAt, page: (_) => const HomePage(), wrap: false, after: widgetMenu(() => l10n.supportWidgetCode), actions: [() => button(l10n.commonCopy)]),
    SweepCase('destek: yönetim menüsü', app: supportAt, page: (_) => const HomePage(), wrap: false, after: manage(), actions: [_back]),
    for (final (name, title) in <(String, String Function())>[
      ('üyeler', () => l10n.supportMembers),
      ('ekipler', () => l10n.supportTeams),
      ('kanallar', () => l10n.supportChannels),
      ('hazır yanıtlar', () => l10n.supportCanned),
      ('makrolar', () => l10n.supportMacros),
      ('özel alanlar', () => l10n.supportFields),
      ('saklama', () => l10n.supportPrivacy),
      ('kurallar', () => l10n.supportRules),
      ('mesai ve SLA', () => l10n.supportHoursSla),
      ('anket', () => l10n.supportCsatTitle),
      ('raporlar', () => l10n.supportReports),
      ('yapay zekâ', () => l10n.supportAi),
      ('makaleler', () => l10n.supportArticles),
      ('API ve webhook', () => l10n.supportApi),
    ])
      SweepCase('destek yönetimi: $name', app: supportAt, page: (_) => const HomePage(), wrap: false, after: manage(title), actions: [_back]),
    SweepCase('karşılama (ilk açılış)', app: fakeEmpty, page: (_) => const OnboardingPage(), wrap: false),
    for (var i = 0; i < 8; i++) SweepCase('ayarlar $i', app: () => fakeAt('#genel'), open: (c, _) => _push(c, SettingsPage(initial: i)), actions: [_back]),
    SweepCase('görünüm', app: () => fakeAt('#genel'), open: (c, _) => _push(c, const AppearancePage()), actions: [_back]),
    SweepCase('tema düzenleyici', app: () => fakeAt('#genel'), open: (c, _) => _push(c, ThemeEditorPage(base: MagnupColors.palette)), actions: [_back]),
    SweepCase('profil', app: () => fakeAt('#genel'), open: (c, _) => _push(c, const ProfilePage()), actions: [_back]),
    SweepCase('sunucu keşfet', app: () => fakeAt('#genel'), open: (c, _) => showDiscoverPage(c), actions: [() => find.byTooltip(l10n.commonClose)]),
  ]);
}
