// The screen sweep (docs/ARAYUZ-DENETIMI.md) for the game tables and the calls: every game
// waiting, starting, in the middle and over, with tables the real server made
// (test/fixtures/game_tables.json, written by crates/magnupd/src/games/mod.rs), and the
// ringing, connecting and running calls and voice rooms.

import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/game_screen.dart';
import 'package:magnup/ui/home_page.dart';
import 'package:magnup/ui/voice_ui.dart';

import 'okey101_layout_test.dart' show loadFonts;
import 'ui_sweep/harness.dart';

final Map<String, dynamic> _tables = jsonDecode(File('test/fixtures/game_tables.json').readAsStringSync()) as Map<String, dynamic>;

AppState _table(String name) {
  final app = fakeAt('#genel');
  final t = jsonDecode(jsonEncode(_tables[name])) as Map<String, dynamic>;
  t['_rx'] = DateTime.now().millisecondsSinceEpoch;
  app.sessions['m']!.tables[7] = t;
  return app;
}

/// The app with the ringing card above it, as main.dart stacks them.
class _WithCalls extends StatelessWidget {
  const _WithCalls();
  @override
  Widget build(BuildContext context) => const Stack(children: [HomePage(), CallLayer()]);
}

AppState _ringing({required bool incoming, bool video = false, bool answering = false}) => fakeAt('#genel')
  ..call = (CallInfo(accountId: 'm', id: 9, peer: 'zeynep_uzun_bir_kullanici_adi', video: video, incoming: incoming, room: 'call:9')..answering = answering);

Map<String, dynamic> _p(String user, {bool muted = false, bool speaking = false, String? quality, bool? speaker, bool hand = false}) => {
      'user': user, 'muted': muted, 'speaking': speaking, 'camera': false, 'screen': false,
      if (quality != null) 'quality': quality,
      if (speaker != null) 'speaker': speaker,
      if (hand) 'hand': true,
    };

/// In a one-to-one call with ece, in her private chat.
AppState _inCall({List<Map<String, dynamic>>? people, String status = 'connected'}) {
  final app = fakeAt('ece');
  final s = app.sessions['m']!;
  s.buffer('ece');
  s.voice['call:9'] = people ?? [_p('deniz'), _p('ece', speaking: true, quality: 'medium')];
  app.call = CallInfo(accountId: 'm', id: 9, peer: 'ece', video: false, incoming: true, room: 'call:9', state: 'active');
  app.voice
    ..accountId = 'm'
    ..room = 'call:9'
    ..callPeer = 'ece'
    ..status = status;
  return app;
}

/// A voice room, joined or not.
AppState _room({required bool here, bool stage = false}) {
  final app = fakeAt('#sesli-sohbet');
  final s = app.sessions['m']!;
  s.buffer('#sesli-sohbet')
    ..voiceRoom = true
    ..joined = true
    ..kind = stage ? 'stage' : 'voice';
  s.voice['#sesli-sohbet'] = [
    if (here) _p('deniz', speaker: stage ? false : null),
    _p('ece', speaking: true, speaker: stage ? true : null),
    _p('zeynep_uzun_bir_kullanici_adi', muted: true, speaker: stage ? true : null),
    _p('kerem', quality: 'poor', speaker: stage ? false : null, hand: stage),
    _p('mert', speaker: stage ? false : null),
  ];
  if (here) {
    app.voice
      ..accountId = 'm'
      ..room = '#sesli-sohbet'
      ..status = 'connected';
  }
  return app;
}

void main() {
  setUpAll(loadFonts);

  Finder hangup() => find.byKey(const ValueKey('call-hangup'));
  Finder decline() => find.byKey(const ValueKey('call-decline'));
  Finder answer() => find.byKey(const ValueKey('call-answer'));
  Finder back() => find.byTooltip(l10n.gameLeaveTable);

  // The curtain over a finished game comes a moment later.
  Future<void> curtain(WidgetTester tester) async {
    for (var i = 0; i < 8; i++) {
      await tester.pump(const Duration(milliseconds: 500));
    }
  }

  // The table's chat: beside the board on a desktop, a sheet on a phone.
  Future<void> openChat(WidgetTester tester) async {
    final b = find.byTooltip(l10n.tabChat);
    if (b.evaluate().isNotEmpty) await tester.tap(b.first);
  }

  sweep([
    SweepCase('gelen arama', app: () => _ringing(incoming: true), page: (_) => const _WithCalls(), wrap: false, sideShot: true, actions: [decline, answer]),
    SweepCase('gelen görüntülü arama', app: () => _ringing(incoming: true, video: true), page: (_) => const _WithCalls(), wrap: false, sideShot: true, actions: [decline, answer]),
    SweepCase('arama yanıtlanıyor', app: () => _ringing(incoming: true, answering: true), page: (_) => const _WithCalls(), wrap: false, actions: [decline]),
    SweepCase('giden arama', app: () => _ringing(incoming: false), page: (_) => const _WithCalls(), wrap: false, sideShot: true, actions: [() => find.byKey(const ValueKey('call-cancel'))]),
    SweepCase('görüşme', app: _inCall, page: (_) => const HomePage(), wrap: false, sideShot: true, actions: [hangup]),
    SweepCase('görüşme: karşı taraf bağlanıyor', app: () => _inCall(people: [_p('deniz')]), page: (_) => const HomePage(), wrap: false, actions: [hangup]),
    SweepCase('görüşme: tam alan', app: () => _inCall()..voiceFocus = true, page: (_) => const HomePage(), wrap: false, sideShot: true, actions: [hangup]),
    SweepCase('ses odası: dışarıda', app: () => _room(here: false), page: (_) => const HomePage(), wrap: false, sideShot: true),
    SweepCase('ses odası: içeride', app: () => _room(here: true), page: (_) => const HomePage(), wrap: false, sideShot: true, actions: [hangup]),
    SweepCase('sahne kanalı', app: () => _room(here: true, stage: true), page: (_) => const HomePage(), wrap: false, actions: [hangup]),
    for (final name in _tables.keys)
      SweepCase('oyun: ${name.replaceAll('/', ' ')}', app: () => _table(name), page: (_) => const GameScreen(accountId: 'm', id: 7), wrap: false, sideShot: true, actions: [if (!name.endsWith('/done')) back]),
    for (final kind in ['okey', 'chess', 'xox', 'quiz', 'king', 'dice'])
      SweepCase('oyun bitti: $kind', app: () => _table('$kind/done'), page: (_) => const GameScreen(accountId: 'm', id: 7), wrap: false, sideShot: true, after: curtain),
    SweepCase('masa sohbeti', app: () => _table('tavla/playing'), page: (_) => const GameScreen(accountId: 'm', id: 7), wrap: false, after: openChat),
  ]);
}
