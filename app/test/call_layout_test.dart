import 'dart:math' as math;

// The call screens at phone, tablet and desktop sizes, normal and large text, Turkish and
// English, left-to-right and right-to-left (docs/ARAMA-AKISI.md §5): nothing overflows,
// the buttons are on the screen, can be tapped and do what they say. 4.2.0 owners read
// "there is no answer button".

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/theme.dart';
import 'package:magnup/ui/voice_ui.dart';

import 'okey101_layout_test.dart' show loadFonts;

const sizes = [Size(320, 568), Size(360, 640), Size(412, 915), Size(768, 1024), Size(1280, 800)];

(AppState, List<String>) _app() {
  final app = AppState()..soundEnabled = false;
  final s = AccountSession(AccountInfo(
    id: 'a',
    name: 'Bahçe Sunucusu',
    autoconnect: false,
    settings: ServerSettings(host: 'a.example', nick: 'deniz'),
    magnup: MagnupSettings(server: 'https://a.example', username: 'deniz'),
  ))
    ..nick = 'deniz'
    ..state = ConnState.connected;
  app.sessions['a'] = s;
  final sent = <String>[];
  app.debugCore = (cmd) {
    if (cmd['cmd'] == 'magnup_request') {
      final m = cmd['m'] as String;
      sent.add(m);
      final r = switch (m) {
        'call.accept' => {'room': 'call:9', 'video': false},
        'voice.join' => {'ice_servers': [], 'participants': [], 'trickle': false},
        _ => <String, dynamic>{},
      };
      Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, cmd['req'] as int, r));
    }
    return {'ok': true};
  };
  return (app, sent);
}

/// The app's root as main.dart builds it: the Navigator under a Stack with the call layer.
Future<void> _pump(WidgetTester tester, AppState app, Size size, double scale, {bool rtl = false, Widget? body}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(AppScope(
    state: app,
    child: MaterialApp(
      theme: magnupTheme(),
      builder: (context, child) => MediaQuery(
        data: MediaQuery.of(context).copyWith(textScaler: TextScaler.linear(scale)),
        child: Directionality(
          textDirection: rtl ? TextDirection.rtl : TextDirection.ltr,
          child: Overlay(initialEntries: [OverlayEntry(builder: (_) => Stack(children: [child!, const CallLayer()]))]),
        ),
      ),
      home: Scaffold(body: body ?? const Center(child: Text('chat'))),
    ),
  ));
  await tester.pump(const Duration(milliseconds: 200));
}

Future<void> _leave(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump(const Duration(seconds: 1));
}

/// On the screen, big enough and the top widget where it is drawn.
void _usable(WidgetTester tester, Size size, String key) {
  final f = find.byKey(ValueKey(key));
  expect(f, findsOneWidget, reason: '$key missing');
  final r = tester.getRect(f);
  expect((Offset.zero & size).contains(r.topLeft) && (Offset.zero & size).contains(r.bottomRight - const Offset(0.01, 0.01)), isTrue, reason: '$key off screen: $r');
  expect(r.width >= 44 && r.height >= 44, isTrue, reason: '$key too small: $r');
  expect(f.hitTestable(), findsOneWidget, reason: '$key covered');
}

void main() {
  setUpAll(loadFonts);
  tearDown(() => L10n.set(const Locale('tr')));

  for (final size in sizes) {
    for (final scale in [1.0, 1.6]) {
      for (final lang in ['tr', 'en']) {
        for (final video in [false, true]) {
          final name = '${size.width.toInt()}x${size.height.toInt()} ×$scale $lang ${video ? 'video' : 'voice'}';

          testWidgets('incoming call: $name', (tester) async {
            L10n.set(Locale(lang));
            final (app, sent) = _app();
            app.call = CallInfo(accountId: 'a', id: 9, peer: 'ece.yilmaz.uzun.bir.isim', video: video, incoming: true, room: 'call:9');
            await _pump(tester, app, size, scale, rtl: lang == 'en' && video && size.width == 360);
            expect(tester.takeException(), isNull);
            _usable(tester, size, 'call-decline');
            _usable(tester, size, 'call-answer');
            if (video) _usable(tester, size, 'call-answer-video');
            // Answer: one call.accept, then the call joins.
            await tester.tap(find.byKey(ValueKey(video ? 'call-answer-video' : 'call-answer')));
            await tester.pump(const Duration(milliseconds: 50));
            await tester.pump(const Duration(milliseconds: 50));
            expect(sent.where((m) => m == 'call.accept'), hasLength(1));
            expect(app.call?.state, 'active');
            expect(app.call?.answerVideo, video);
            expect(find.byKey(const ValueKey('call-answer')), findsNothing, reason: 'the ringing screen goes once answered');
            await _leave(tester);
          });

          testWidgets('incoming call, decline: $name', (tester) async {
            L10n.set(Locale(lang));
            final (app, sent) = _app();
            app.call = CallInfo(accountId: 'a', id: 9, peer: 'ece', video: video, incoming: true, room: 'call:9');
            await _pump(tester, app, size, scale);
            await tester.tap(find.byKey(const ValueKey('call-decline')));
            await tester.pump(const Duration(milliseconds: 50));
            expect(sent, ['call.decline']);
            expect(app.call, isNull);
            expect(find.byKey(const ValueKey('call-decline')), findsNothing);
            await _leave(tester);
          });

          testWidgets('outgoing call: $name', (tester) async {
            L10n.set(Locale(lang));
            final (app, sent) = _app();
            app.call = CallInfo(accountId: 'a', id: 9, peer: 'ece.yilmaz.uzun.bir.isim', video: video, incoming: false, room: 'call:9');
            await _pump(tester, app, size, scale);
            expect(tester.takeException(), isNull);
            _usable(tester, size, 'call-cancel');
            expect(find.byKey(const ValueKey('call-answer')), findsNothing);
            await tester.tap(find.byKey(const ValueKey('call-cancel')));
            await tester.pump(const Duration(milliseconds: 50));
            expect(sent, ['call.end']);
            expect(app.call, isNull);
            await _leave(tester);
          });
        }
      }

      testWidgets('answering (connecting): ${size.width.toInt()}x${size.height.toInt()} ×$scale', (tester) async {
        final (app, _) = _app();
        app.call = CallInfo(accountId: 'a', id: 9, peer: 'ece', video: true, incoming: true, room: 'call:9')..answering = true;
        await _pump(tester, app, size, scale);
        expect(tester.takeException(), isNull);
        _usable(tester, size, 'call-decline');
        expect(find.byKey(const ValueKey('call-answer')), findsNothing, reason: 'no second answer');
        expect(find.byType(CircularProgressIndicator), findsOneWidget);
        await _leave(tester);
      });

      testWidgets('in-call controls: ${size.width.toInt()}x${size.height.toInt()} ×$scale', (tester) async {
        final (app, sent) = _app();
        final s = app.sessions['a']!;
        app.call = CallInfo(accountId: 'a', id: 9, peer: 'ece', video: true, incoming: true, room: 'call:9', state: 'active');
        app.voice
          ..accountId = 'a'
          ..room = 'call:9'
          ..callPeer = 'ece'
          ..status = 'connected';
        final b = s.buffer('ece');
        await _pump(tester, app, size, scale, body: Column(children: [Expanded(child: VoiceRoomPanel(session: s, buffer: b, callRoom: 'call:9'))]));
        expect(tester.takeException(), isNull);
        _usable(tester, size, 'call-hangup');
        // Narrow phones: what does not fit is in the "more" menu, not cut off.
        if (size.width <= 360) {
          _usable(tester, size, 'call-more');
          await tester.tap(find.byKey(const ValueKey('call-more')));
          await tester.pump(const Duration(milliseconds: 300));
          expect(find.byIcon(Icons.screen_share_rounded), findsWidgets);
          await tester.tapAt(const Offset(5, 5));
          await tester.pump(const Duration(milliseconds: 300));
        }
        expect(find.byIcon(Icons.mic_rounded).hitTestable(), findsOneWidget);
        expect(find.byIcon(Icons.videocam_off_rounded).hitTestable(), findsOneWidget);
        // 4.2.3: "Connection diagnostics" in the "more" menu on every size; the sheet opens,
        // fits and closes.
        _usable(tester, size, 'call-more');
        await tester.tap(find.byKey(const ValueKey('call-more')));
        for (var i = 0; i < 6; i++) {
          await tester.pump(const Duration(milliseconds: 100));
        }
        // A long menu on a small phone scrolls.
        await tester.ensureVisible(find.byIcon(Icons.troubleshoot_rounded).last);
        await tester.pump(const Duration(milliseconds: 100));
        await tester.tap(find.byIcon(Icons.troubleshoot_rounded).last);
        for (var i = 0; i < 6; i++) {
          await tester.pump(const Duration(milliseconds: 200));
        }
        expect(tester.takeException(), isNull);
        _usable(tester, size, 'call-diag-copy');
        expect(find.byKey(const ValueKey('call-diag-report')), findsOneWidget);
        expect(sent, contains('voice.diag'));
        _usable(tester, size, 'call-diag-close');
        await tester.tap(find.byKey(const ValueKey('call-diag-close')));
        for (var i = 0; i < 6; i++) {
          await tester.pump(const Duration(milliseconds: 100));
        }
        expect(find.byKey(const ValueKey('call-diag-copy')), findsNothing);
        await tester.tap(find.byKey(const ValueKey('call-hangup')));
        await tester.pump(const Duration(milliseconds: 50));
        expect(sent, contains('call.end'));
        expect(app.call, isNull);
        app.voice
          ..accountId = null
          ..room = null
          ..status = 'idle';
        await _leave(tester);
      });
    }
  }

  // The call area is dark in every theme; with the light theme's own ink the buttons on it
  // could not be seen (5.4).
  for (final theme in builtInThemes) {
    testWidgets('call controls can be seen: ${theme.id}', (tester) async {
      final before = MagnupColors.palette;
      MagnupColors.palette = theme;
      addTearDown(() => MagnupColors.palette = before);
      final (app, _) = _app();
      final s = app.sessions['a']!;
      app.call = CallInfo(accountId: 'a', id: 9, peer: 'ece', video: true, incoming: true, room: 'call:9', state: 'active');
      app.voice
        ..accountId = 'a'
        ..room = 'call:9'
        ..callPeer = 'ece'
        ..status = 'connected';
      await _pump(tester, app, const Size(800, 700), 1, body: Column(children: [Expanded(child: VoiceRoomPanel(session: s, buffer: s.buffer('ece'), callRoom: 'call:9'))]));
      const stage = Color(0xFF090D18);
      double contrast(Color a, Color b) {
        final x = a.computeLuminance(), y = b.computeLuminance();
        return (math.max(x, y) + 0.05) / (math.min(x, y) + 0.05);
      }

      for (final icon in [Icons.mic_rounded, Icons.videocam_off_rounded, Icons.more_horiz_rounded]) {
        final f = find.byIcon(icon).hitTestable();
        expect(f, findsOneWidget);
        final under = tester.widget<Material>(find.ancestor(of: f, matching: find.byType(Material)).first).color!;
        final fg = tester.widget<Icon>(f).color!;
        final bg = Color.alphaBlend(under, stage);
        expect(contrast(Color.alphaBlend(fg, bg), bg), greaterThan(4.5), reason: '$icon in ${theme.id}');
      }
      await _leave(tester);
    });
  }
}
