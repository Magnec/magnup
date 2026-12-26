// The screen sweep (docs/ARAYUZ-DENETIMI.md): every major screen and dialog is built at
// small and large phones, a phone on its side, a tablet and a desktop, with the text at
// 100%, 160% and the largest size the app allows, in Turkish, English and long right-to-left
// pseudo texts. Any overflow or exception fails, and so does a main action (send, back,
// close, confirm) that is off screen, covered, or smaller than a finger on a phone.

import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/theme.dart';

import '../l10n_pseudo.dart';

/// A screen size, its safe-area padding and the platform it stands for.
class Device {
  const Device(this.name, this.size, {this.padding = EdgeInsets.zero, this.keyboard = 0, this.platform = TargetPlatform.android});
  final String name;
  final Size size;
  final EdgeInsets padding;

  /// The on-screen keyboard's height (0: closed).
  final double keyboard;
  final TargetPlatform platform;

  bool get phone => size.shortestSide < 600;
}

const devices = <Device>[
  Device('320x568', Size(320, 568), padding: EdgeInsets.only(top: 20)),
  Device('360x640', Size(360, 640), padding: EdgeInsets.only(top: 24, bottom: 16)),
  Device('360x640 klavye açık', Size(360, 640), padding: EdgeInsets.only(top: 24), keyboard: 290),
  Device('640x360 yatay', Size(640, 360), padding: EdgeInsets.symmetric(horizontal: 24)),
  Device('800x1280 tablet', Size(800, 1280), padding: EdgeInsets.only(top: 24)),
  Device('1280x800 masaüstü', Size(1280, 800), platform: TargetPlatform.linux),
];

/// 1.0, the app's 160% and the most the app lets the system and its own setting reach
/// together (main.dart clamps at 2.0).
const scales = <double>[1.0, 1.6, 2.0];

enum Lang { tr, en, pseudoRtl }

/// What a case puts on screen.
class SweepCase {
  SweepCase(this.name, {required this.app, this.page, this.open, this.actions = const [], this.full = true, this.wrap = true, this.after, this.readable = const [], this.sideShot = false});

  final String name;

  /// SWEEP_SHOTS also draws it on a phone on its side.
  final bool sideShot;
  final AppState Function() app;

  /// A page to show, or [open] to call on a blank page (a dialog, a sheet, a menu).
  final Widget Function(AppState app)? page;
  final Future<void> Function(BuildContext context, AppState app)? open;

  /// Main actions that must be on screen, not covered and big enough to tap.
  final List<Finder Function()> actions;

  /// Every size × scale; false: only the phone sizes at the largest text and the desktop.
  final bool full;

  /// Put [page] inside a Scaffold.
  final bool wrap;

  /// Texts that must stay readable: on screen and at least 40 px wide (not squeezed away
  /// by buttons beside them).
  final List<Finder Function()> readable;

  /// Runs once the screen is built (open a drawer, tap a tab, type into a field).
  final Future<void> Function(WidgetTester tester)? after;
}

void setLang(Lang lang) {
  switch (lang) {
    case Lang.tr:
      L10n.set(const Locale('tr'));
    case Lang.en:
      L10n.set(const Locale('en'));
    case Lang.pseudoRtl:
      L10n.current = PseudoLocalizations();
  }
}

/// SWEEP_DUMP=file writes every error in full, to find the widget that overflowed.
final File? _dump = Platform.environment['SWEEP_DUMP'] == null ? null : File(Platform.environment['SWEEP_DUMP']!);

/// SWEEP_REPORT=file collects every problem, one per line.
final File? _report = Platform.environment['SWEEP_REPORT'] == null ? null : File(Platform.environment['SWEEP_REPORT']!);

/// Everything that went wrong in one build, collected (the test binding keeps only the first).
class Problems {
  final List<String> list = [];
  void add(String where, String what) {
    list.add('$where: $what');
    _report?.writeAsStringSync('$where: $what\n', mode: FileMode.append);
  }
}

String _short(FlutterErrorDetails d) {
  final first = d.exceptionAsString().split('\n').first;
  // Where the widget that failed was made (`flutter test` tracks widget creation).
  final at = RegExp(r'lib/[\w/]+\.dart:\d+').firstMatch(d.toString())?.group(0) ?? '';
  return at.isEmpty ? first : '$first [$at]';
}

Future<void> sweepOne(WidgetTester tester, SweepCase c, Device d, double scale, Lang lang, Problems out) async {
  final where = '${c.name} · ${d.name} · %${(scale * 100).round()} · ${lang.name}';
  tester.view.physicalSize = d.size;
  tester.view.devicePixelRatio = 1;
  tester.view.padding = FakeViewPadding(left: d.padding.left, top: d.padding.top, right: d.padding.right, bottom: d.padding.bottom);
  tester.view.viewPadding = tester.view.padding;
  tester.view.viewInsets = FakeViewPadding(bottom: d.keyboard);
  debugDefaultTargetPlatformOverride = d.platform;
  setLang(lang);
  final app = c.app();
  final pushes = _Pushes();
  final old = FlutterError.onError;
  final seen = <String>{};
  FlutterError.onError = (details) {
    final s = _short(details);
    if (seen.add(s)) {
      out.add(where, s);
      if (_dump != null) _dump!.writeAsStringSync('==== $where\n${details.toString()}\n', mode: FileMode.append);
    }
  };
  try {
    await tester.pumpWidget(AppScope(
      state: app,
      child: MaterialApp(
        theme: magnupTheme(),
        navigatorObservers: [pushes],
        localizationsDelegates: const [AppLocalizations.delegate, ...GlobalMaterialLocalizations.delegates],
        supportedLocales: L10n.supported,
        locale: lang == Lang.tr ? const Locale('tr') : const Locale('en'),
        builder: (context, child) {
          final mq = MediaQuery.of(context);
          return MediaQuery(
            data: mq.copyWith(textScaler: TextScaler.linear(scale)),
            child: Directionality(textDirection: lang == Lang.pseudoRtl ? TextDirection.rtl : TextDirection.ltr, child: child!),
          );
        },
        home: c.page != null
            ? (c.wrap ? Scaffold(body: c.page!(app)) : c.page!(app))
            : Scaffold(
                // Opened from a button-sized spot at the top corner, like a bell or a menu.
                body: Align(
                  alignment: AlignmentDirectional.topEnd,
                  child: SizedBox.square(
                    dimension: 48,
                    child: Builder(builder: (context) {
                      WidgetsBinding.instance.addPostFrameCallback((_) {
                        c.open!(context, app).ignore();
                      });
                      return const SizedBox.expand();
                    }),
                  ),
                ),
              ),
      ),
    ));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pump(const Duration(milliseconds: 400));
    if (c.after != null) {
      await c.after!(tester);
      await tester.pump(const Duration(milliseconds: 400));
      await tester.pump(const Duration(milliseconds: 400));
    }
    final screen = Offset.zero & d.size;
    // An opened dialog's own buttons (AlertDialog actions) are main actions too.
    final dialogButtons = <Finder Function()>[
      if (c.open != null)
        for (var i = 0; i < find.descendant(of: find.byType(OverflowBar), matching: find.bySubtype<ButtonStyleButton>()).evaluate().length; i++)
          () => find.descendant(of: find.byType(OverflowBar), matching: find.bySubtype<ButtonStyleButton>()).at(i),
    ];
    if (c.open != null && pushes.count == 0) {
      out.add(where, 'nothing opened');
    }
    for (final f in c.readable) {
      final finder = f();
      if (finder.evaluate().isEmpty) {
        out.add(where, 'text not found: ${finder.describeMatch(Plurality.zero)}');
        continue;
      }
      var r = tester.getRect(finder.first);
      if (!screen.inflate(0.5).contains(r.center) && find.ancestor(of: finder.first, matching: find.byType(Scrollable)).evaluate().isNotEmpty) {
        await tester.ensureVisible(finder.first);
        await tester.pump(const Duration(milliseconds: 300));
        r = tester.getRect(finder.first);
      }
      if (r.width < 40 || !screen.inflate(0.5).contains(r.center)) out.add(where, 'text squeezed or off screen: ${finder.describeMatch(Plurality.one)} at $r');
    }
    for (final f in [...c.actions, ...dialogButtons]) {
      final finder = f();
      final found = finder.evaluate().toList();
      if (found.isEmpty) {
        out.add(where, 'action not found: ${finder.describeMatch(Plurality.zero)}');
        continue;
      }
      var r = _tapRect(tester, finder.first);
      var visible = screen.inflate(0.5).contains(r.topLeft) && screen.inflate(0.5).contains(r.bottomRight);
      var hit = finder.hitTestable().evaluate().isNotEmpty;
      // Reachable by scrolling counts, as a person would scroll to it.
      if ((!visible || !hit) && find.ancestor(of: finder.first, matching: find.byType(Scrollable)).evaluate().isNotEmpty) {
        await tester.ensureVisible(finder.first);
        await tester.pump(const Duration(milliseconds: 300));
        r = _tapRect(tester, finder.first);
        visible = screen.inflate(0.5).contains(r.topLeft) && screen.inflate(0.5).contains(r.bottomRight);
        hit = finder.hitTestable().evaluate().isNotEmpty;
      }
      if (!visible) {
        out.add(where, 'action off screen: ${finder.describeMatch(Plurality.one)} at $r');
        continue;
      }
      if (!hit) out.add(where, 'action covered (not hit-testable): ${finder.describeMatch(Plurality.one)} at $r');
      if (d.phone && (r.width < 47.5 || r.height < 47.5)) {
        out.add(where, 'action smaller than 48x48: ${finder.describeMatch(Plurality.one)} ${r.size}');
      }
    }
  } finally {
    FlutterError.onError = old;
    debugDefaultTargetPlatformOverride = null;
  }
  await tester.pumpWidget(const SizedBox());
  // Requests to the (absent) core time out after 30 seconds.
  await tester.pump(const Duration(seconds: 31));
  tester.view.reset();
}

/// The area a finger can hit: an icon button's tooltip sits inside its padded target, so
/// the button itself is measured.
Rect _tapRect(WidgetTester tester, Finder f) {
  final up = find.ancestor(of: f, matching: find.byWidgetPredicate((w) => w is IconButton || w is ButtonStyleButton || w is PopupMenuButton));
  final el = up.evaluate().toList();
  if (el.isNotEmpty) {
    // The nearest one.
    final rects = [for (var i = 0; i < el.length; i++) tester.getRect(up.at(i))]..sort((a, b) => (a.width * a.height).compareTo(b.width * b.height));
    final own = tester.getRect(f);
    if (rects.first.width < own.width * 3 && rects.first.height < own.height * 3) return rects.first;
  }
  return tester.getRect(f);
}

/// Counts routes pushed over the first page (dialogs, sheets, menus, pages).
class _Pushes extends NavigatorObserver {
  int count = 0;
  @override
  void didPush(Route<dynamic> route, Route<dynamic>? previousRoute) {
    if (previousRoute != null) count++;
  }
}

/// The configurations of one case for a language.
Iterable<(Device, double)> configs(SweepCase c, Lang lang) sync* {
  for (final d in devices) {
    for (final s in scales) {
      if (lang == Lang.en && s != 1.0) continue; // English is shorter than the pseudo texts
      if (!c.full && !(d.phone && s == 2.0) && d.platform != TargetPlatform.linux) continue;
      yield (d, s);
    }
  }
}

/// SWEEP_SHOTS=folder writes a picture of every case instead of checking it, to look at the
/// screens with one's own eyes: desktop (dark and light) and phone, in Turkish.
final String? _shots = Platform.environment['SWEEP_SHOTS'];

Future<void> _shoot(WidgetTester tester, SweepCase c, int no) async {
  Directory(_shots!).createSync(recursive: true);
  setLang(Lang.tr);
  const pc = Size(1280, 800), phone = Size(390, 844);
  for (final (kind, size, palette, platform) in [('masa', pc, themeNight, TargetPlatform.linux), ('gunduz', pc, themeDay, TargetPlatform.linux), ('tel', phone, themeNight, TargetPlatform.android), if (c.sideShot) ('yan', const Size(844, 390), themeNight, TargetPlatform.android)]) {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    debugDefaultTargetPlatformOverride = platform;
    MagnupColors.palette = palette;
    final app = c.app();
    final key = GlobalKey();
    final old = FlutterError.onError;
    FlutterError.onError = (_) {};
    try {
      await tester.pumpWidget(RepaintBoundary(
        key: key,
        child: AppScope(
          state: app,
          child: MaterialApp(
            debugShowCheckedModeBanner: false,
            theme: magnupTheme(),
            localizationsDelegates: const [AppLocalizations.delegate, ...GlobalMaterialLocalizations.delegates],
            supportedLocales: L10n.supported,
            locale: const Locale('tr'),
            home: c.page != null
                ? (c.wrap ? Scaffold(body: c.page!(app)) : c.page!(app))
                : Scaffold(
                    body: Align(
                      alignment: AlignmentDirectional.topEnd,
                      child: SizedBox.square(
                        dimension: 48,
                        child: Builder(builder: (context) {
                          WidgetsBinding.instance.addPostFrameCallback((_) => c.open!(context, app).ignore());
                          return const SizedBox.expand();
                        }),
                      ),
                    ),
                  ),
          ),
        ),
      ));
      for (var i = 0; i < 3; i++) {
        await tester.pump(const Duration(milliseconds: 400));
      }
      if (c.after != null) {
        await c.after!(tester);
        await tester.pump(const Duration(milliseconds: 400));
        await tester.pump(const Duration(milliseconds: 400));
      }
      final name = c.name.replaceAll(RegExp(r'[^\wçğıöşüÇĞİÖŞÜ]+'), '-');
      await tester.runAsync(() async {
        final img = await (key.currentContext!.findRenderObject()! as RenderRepaintBoundary).toImage();
        final png = await img.toByteData(format: ui.ImageByteFormat.png);
        File('$_shots/${no.toString().padLeft(2, '0')}-$name-$kind.png').writeAsBytesSync(png!.buffer.asUint8List());
      });
    } finally {
      FlutterError.onError = old;
      debugDefaultTargetPlatformOverride = null;
    }
    await tester.pumpWidget(const SizedBox());
    for (var i = 0; i < 3; i++) {
      await tester.pump(const Duration(seconds: 31));
    }
  }
  MagnupColors.palette = themeNight;
  tester.view.reset();
}

Future<void> _iconFont() async {
  final sdk = Platform.environment['FLUTTER_ROOT'] ?? '/tmp/flutter-sdk';
  final f = File('$sdk/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf');
  if (f.existsSync()) await (FontLoader('MaterialIcons')..addFont(f.readAsBytes().then((b) => ByteData.sublistView(b)))).load();
}

void sweep(List<SweepCase> cases) {
  if (_shots != null) {
    setUpAll(_iconFont);
    for (final (i, c) in cases.indexed) {
      testWidgets(c.name, (tester) => _shoot(tester, c, i));
    }
    return;
  }
  for (final c in cases) {
    for (final lang in Lang.values) {
      testWidgets('${c.name} (${lang.name})', (tester) async {
        final out = Problems();
        for (final (d, s) in configs(c, lang)) {
          await sweepOne(tester, c, d, s, lang, out);
        }
        // Requests to the (absent) core time out after 30 seconds.
        // (One after another: a page may start a second request when the first fails.)
        for (var i = 0; i < 3; i++) {
          await tester.pump(const Duration(seconds: 31));
        }
        L10n.set(const Locale('tr'));
        if (out.list.isNotEmpty) fail('${out.list.length} problem(s):\n${out.list.join('\n')}');
      });
    }
  }
}

/// The button that shows [text] (its whole tap area, not only the text).
Finder button(String text) => find.ancestor(of: find.text(text), matching: find.bySubtype<ButtonStyleButton>());

/// Finds a button or tappable by its tooltip or semantics label.
Finder byTip(String Function() s) => find.byTooltip(s());
Finder byText(String Function() s) => find.text(s());

/// A Magnup session with channels, a private chat, people and messages.
AppState fakeMagnup({bool connected = true, bool owner = true}) {
  final app = AppState()..soundEnabled = false;
  final s = AccountSession(AccountInfo(
    id: 'm',
    name: 'Bahçe Topluluğu',
    autoconnect: false,
    settings: ServerSettings(host: 'chat.bahce.example', nick: 'deniz'),
    magnup: MagnupSettings(server: 'https://chat.bahce.example', username: 'deniz'),
  ))
    ..nick = 'deniz'
    ..serverRole = owner ? 'owner' : 'member'
    ..perms = owner ? 0x7fffffff : 0
    ..state = connected ? ConnState.connected : ConnState.disconnected;
  if (!connected) {
    s.reconnectAttempt = 3;
    s.reconnectAt = DateTime.now().add(const Duration(seconds: 12));
    s.lastError = 'Adres bulunamadı: chat.bahce.example (failed to lookup address information: Name or service not known)';
  }
  s.serverInfo = {'name': 'Bahçe Topluluğu', 'version': '4.2.0', 'features': <String>[]};
  s.network = 'Bahçe Topluluğu';
  final now = DateTime.now();
  final people = ['kerem', 'ece', 'ali', 'zeynep_uzun_bir_kullanici_adi', 'deniz'];
  for (final name in ['#genel', '#duyurular-ve-cok-uzun-bir-kanal-adi', '#oyun']) {
    final b = s.buffer(name)
      ..topic = 'Hoş geldiniz! Kurallar için sabitlenen mesaja bakın. Uzun bir konu başlığı burada sürüp gidiyor.'
      ..perms = owner ? 0x7fffffff : 0
      ..unread = name == '#oyun' ? 128 : 0
      ..members = [for (final p in people) Member(nick: p, role: p == 'deniz' ? 'Founder' : 'Member', prefixes: p == 'deniz' ? '@' : '')];
    for (var i = 0; i < 12; i++) {
      b.lines.add(ChatLine(
        time: now.subtract(Duration(minutes: 60 - i * 4)),
        kind: LineKind.message,
        from: people[i % people.length],
        isSelf: people[i % people.length] == 'deniz',
        spans: [StyledSpan(i.isEven ? 'Merhaba, akşam geliyor musun? ${'çok uzun bir kelimeolmadanbölünemeyecekmetin' * (i == 4 ? 3 : 0)}' : 'Tamam 👍')],
        msgid: '${100 + i}',
      ));
    }
  }
  final dm = s.buffer('zeynep_uzun_bir_kullanici_adi');
  dm.lines.add(ChatLine(time: now, kind: LineKind.message, from: 'zeynep_uzun_bir_kullanici_adi', spans: const [StyledSpan('Selam!')], msgid: '7'));
  app.sessions['m'] = s;
  app.selectedAccount = 'm';
  app.selectedBuffer = '#genel';
  return app;
}

/// The home page with [buffer] open.
AppState fakeAt(String buffer, {bool connected = true, bool owner = true}) {
  final app = fakeMagnup(connected: connected, owner: owner);
  app.selectedBuffer = buffer;
  return app;
}

/// A device with no servers yet.
AppState fakeEmpty() => AppState()..soundEnabled = false;

/// An IRC session.
AppState fakeIrc() {
  final app = AppState()..soundEnabled = false;
  final s = AccountSession(AccountInfo(
    id: 'i',
    name: 'irc.ayna.org',
    autoconnect: false,
    settings: ServerSettings(host: 'irc.ayna.org', nick: 'Umit'),
  ))
    ..nick = 'Umit'
    ..state = ConnState.connected;
  final b = s.buffer('#sohbet')..topic = 'Sohbet kanalına hoş geldiniz'..members = [const Member(nick: 'Umit', role: 'Op', prefixes: '@'), const Member(nick: 'ayse', role: 'Member', prefixes: ''), const Member(nick: 'mehmet', role: 'Voice', prefixes: '+')];
  for (var i = 0; i < 6; i++) {
    b.lines.add(ChatLine(time: DateTime.now(), kind: LineKind.message, from: i.isEven ? 'ayse' : 'mehmet', spans: const [StyledSpan('selam millet')]));
  }
  app.sessions['i'] = s;
  app.selectedAccount = 'i';
  app.selectedBuffer = '#sohbet';
  return app;
}


/// #genel with every kind of message: a reply, reactions, a picture and a file, a poll,
/// a long link, a thread, a pinned and an edited one; the channel is encrypted (4.2).
AppState fakeRich() {
  final app = fakeMagnup();
  final s = app.sessions['m']!;
  final b = s.buffer('#genel')
    ..e2eeChannel = {'id': 'c1', 'epoch': 2, 'since': DateTime(2026, 12, 1).millisecondsSinceEpoch, 'by': 'deniz'}
    ..disappear = 86400;
  final now = DateTime.now();
  final withReactions = ChatLine(time: now, kind: LineKind.message, from: 'ece', spans: const [StyledSpan('Tepkili bir mesaj')], msgid: '201', replies: 3, lastReply: now)
    ..edited = true
    ..pinned = true;
  for (final e in ['👍', '😂', '❤️', '🎉', '😮', '😢', '🔥', '👀']) {
    for (final n in ['kerem', 'ali', 'zeynep_uzun_bir_kullanici_adi']) {
      withReactions.addReaction(e, n);
    }
  }
  b.lines.addAll([
    withReactions,
    ChatLine(time: now, kind: LineKind.message, from: 'kerem', spans: const [StyledSpan('Buna katılıyorum, ayrıntıları yarın konuşalım mı?')], msgid: '202', replyTo: '201'),
    ChatLine(time: now, kind: LineKind.message, from: 'ali', spans: const [StyledSpan('https://ornek.example/cok/uzun/bir/adres/ki/bolunmeden/devam/ediyor/ve/ekrana/sigmayabilir?soru=evet&cevap=hayir')], msgid: '203'),
    ChatLine(time: now, kind: LineKind.message, from: 'zeynep_uzun_bir_kullanici_adi', spans: const [StyledSpan('')], msgid: '204', attachments: const [
      Attachment(id: '1', url: 'https://ornek.example/a.png', name: 'tatil-fotografi-cok-uzun-bir-dosya-adi.png', size: 2400000, mime: 'image/png', width: 1600, height: 900),
      Attachment(id: '2', url: 'https://ornek.example/b.pdf', name: 'toplanti-notlari-aralik-2026-son-hali.pdf', size: 320000, mime: 'application/pdf'),
    ]),
    ChatLine(time: now, kind: LineKind.message, from: 'deniz', isSelf: true, spans: const [StyledSpan('')], msgid: '205')
      ..poll = {
        'question': 'Bu hafta sonu hangi oyunu oynayalım? Uzun bir soru metni burada sürüyor.',
        'options': [
          {'text': 'Okey', 'votes': 4},
          {'text': 'Tavla, ama yalnız üç sayıya kadar', 'votes': 2},
          {'text': 'Satranç', 'votes': 0},
        ],
        'mine': [0],
        'voters': 6,
        'ends': now.add(const Duration(hours: 5)).millisecondsSinceEpoch,
      },
    ChatLine(time: now, kind: LineKind.notice, spans: const [StyledSpan('kerem kanala katıldı')]),
  ]);
  return app;
}
