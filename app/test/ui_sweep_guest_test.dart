// The guests' screens (5.2) at every size, theme and text scale: ui_sweep/harness.dart.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/guest_ui.dart';
import 'package:magnup/ui/home_page.dart';
import 'package:magnup/ui/table_link.dart';
import 'package:magnup/ui/mic_permission.dart';

import 'guest_fixture.dart';
import 'okey101_layout_test.dart' show loadFonts;
import 'table_link_vip_test.dart' as tl;
import 'ui_sweep/harness.dart';

Future<void> _tap(WidgetTester tester, Finder f) async {
  await tester.ensureVisible(f);
  await tester.pump(const Duration(milliseconds: 300));
  await tester.tap(f);
  for (var i = 0; i < 3; i++) {
    await tester.pump(const Duration(milliseconds: 300));
  }
}

void main() {
  setUpAll(loadFonts);
  const home = HomePage();
  // A table's link (5.3): on the login screen, and the window that shares it.
  tableDoor({required bool guests}) => atTheDoor(key: null, table: true, answer: (m, p) => m == 'auth.table' ? tl.call(guests: guests) : null)..pendingTable = tl.key;
  sharing({required bool guests, bool may = false}) => hosting(answer: (m, p) => m == 'game.link' ? {'url': 'https://chat.bahce.example/table#${tl.key}', 'guests': guests, 'may_guests': may} : null);
  final rules = 'Birbirinize saygılı olun. Kişisel bilgi paylaşmayın. ' * 8;
  sweep([
    SweepCase('misafir: bağlantıyla', app: () => atTheDoor(approve: true), page: (_) => home, wrap: false, readable: [() => find.byKey(const Key('guestName'))]),
    SweepCase('misafir: kurallar', app: () => atTheDoor(rules: rules, table: true), page: (_) => home, wrap: false),
    SweepCase('misafir: giriş ekranındaki düğme', app: () => atTheDoor(key: null), page: (_) => home, wrap: false),
    SweepCase('misafir: kapıda', app: () => atTheDoor(waiting: true), page: (_) => home, wrap: false),
    SweepCase('misafir: bağlantı geçersiz', app: () => atTheDoor(answer: (m, p) => {'err': {'code': 'not_found', 'key': 'x', 'msg': 'Bu bağlantı artık geçerli değil.'}}), page: (_) => home, wrap: false),
    SweepCase('misafir: ziyaret bitti', app: () => atTheDoor(key: null, ended: 'banned'), page: (_) => home, wrap: false),
    SweepCase('misafir: kanal', app: inside, page: (_) => home, wrap: false, sideShot: true, readable: [() => find.text('Bahçe Topluluğu')]),
    SweepCase('misafir: ana sayfa', app: () => inside(via: 'open', can: community, open: '~home', channels: [channel('#duyurular', perms: 1), channel('#toplanti'), channel('#ses-odası', kind: 'voice')], tables: [table(3, ['kerem', null])], answer: (m, p) => m == 'guest.home' ? json(around()) : null), page: (_) => home, wrap: false, sideShot: true, readable: [() => find.byKey(const Key('guestFirst'))]),
    SweepCase('misafir: ana sayfa, kişilerle', app: () => inside(via: 'open', can: {...community, 'people': true}, open: '~home', channels: [channel('#toplanti-ve-planlama-odası')], answer: (m, p) => m == 'guest.home' ? json(around(people: true)) : null), page: (_) => home, wrap: false),
    SweepCase('misafir: ana sayfa, tek kanal', app: () => inside(can: {...everything, 'home': true, 'play': false, 'watch': false}, open: '~home', channels: [channel('#duyurular', perms: 1)], answer: (m, p) => m == 'guest.home' ? json({'online': 1, 'channels': [], 'people': [], 'events': []}) : null), page: (_) => home, wrap: false),
    SweepCase('misafir: yazamaz', app: () => inside(channels: [channel('#toplanti', perms: 1)], can: {...everything, 'write': false}), page: (_) => home, wrap: false),
    SweepCase('misafir: yerler', app: () => inside(tables: [table(3, ['kerem', null])]), page: (_) => home, wrap: false, after: (t) async {
      final menu = find.byIcon(Icons.menu_rounded);
      if (menu.evaluate().isNotEmpty) await _tap(t, menu);
    }),
    SweepCase('misafir: masalar', app: () => inside(via: 'open', channels: [], open: '~games', tables: [table(3, ['kerem', me, null, null]), table(4, ['zeynep_uzun_bir_kullanici_adi', 'ali'], status: 'playing')]), page: (_) => home, wrap: false),
    SweepCase('misafir: masa yok', app: () => inside(via: 'open', channels: [], open: '~games'), page: (_) => home, wrap: false),
    SweepCase('misafir: masaya çağrıldı', app: () => inside(tableId: 5, channels: [], open: '~games', tables: [table(5, ['kerem', null, null, null])]), page: (_) => home, wrap: false, sideShot: true, actions: [() => find.byKey(const Key('guestSit'))]),
    SweepCase('misafir: hesap aç', app: inside, open: (c, app) => showGuestRegister(c, app.sessions['g']!)),
    SweepCase('misafir: çıkış sorusu', app: inside, page: (_) => home, wrap: false, after: (t) => _tap(t, find.byIcon(Icons.logout_rounded))),
    SweepCase('üye: kapıda biri, içeride biri', app: hosting, page: (_) => home, wrap: false),
    SweepCase('üye: misafir çağır', app: hosting, open: (c, app) => showCallGuest(c, app.sessions['m']!, channel: '#genel')),
    SweepCase('üye: masaya misafir çağır', app: hosting, open: (c, app) => showCallGuest(c, app.sessions['m']!, table: 5)),
    SweepCase('üye: davet ve izinler', app: hosting, open: (c, app) => showCallGuest(c, app.sessions['m']!, channel: '#genel'), after: (t) async {
      await _tap(t, find.text(l10n.guestKindInvite));
      await _tap(t, find.text(l10n.guestWhat));
    }),
    SweepCase('üye: bağlantı hazır', app: hosting, open: (c, app) => showCallGuest(c, app.sessions['m']!, channel: '#genel'), after: (t) => _tap(t, find.byKey(const Key('guestCreate')))),
    SweepCase('masa bağlantısı: giriş', app: () => tableDoor(guests: false), page: (_) => home, wrap: false),
    SweepCase('masa bağlantısı: misafir', app: () => tableDoor(guests: true), page: (_) => home, wrap: false),
    SweepCase('masa bağlantısı: paylaş', app: () => sharing(guests: false, may: true), open: (c, app) => showTableLink(c, app.sessions['m']!, 5)),
    SweepCase('masa bağlantısı: misafire açık', app: () => sharing(guests: true), open: (c, app) => showTableLink(c, app.sessions['m']!, 5)),
    SweepCase('mikrofon izni: soru', app: hosting, open: (c, app) => showMicQuestion(c, app)),
    SweepCase('mikrofon izni: kapalı', app: hosting, open: (c, app) => showMicRefused(c, app)),
    SweepCase('üye: misafiri çıkar', app: hosting, open: (c, app) => removeGuest(c, app.sessions['m']!, me)),
    SweepCase('üye: misafir menüsü', app: hosting, open: (c, app) => showGuestMenu(c, app.sessions['m']!, me, const Offset(100, 100), onKick: null)),
  ]);
}
