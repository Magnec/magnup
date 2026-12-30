// 5.3.1: on a freshly installed phone the microphone is asked for before anything of a call is
// set up. WebRTC's audio device that tried to record while the permission window was still up
// stayed silent until the app was started again (docs/ANDROID-ARAMA.md).

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/mobile.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/home_page.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/theme.dart';

import 'guest_fixture.dart';
import 'guest_test.dart' show settle;

void main() {
  const ch = MethodChannel('magnup/android');
  const rtc = MethodChannel('FlutterWebRTC.Method');
  final native = <String>[], media = <String>[];
  late Completer<String> answer;
  var granted = false;

  setUp(() {
    L10n.set(const Locale('tr'));
    debugAndroid = true;
    native.clear();
    media.clear();
    answer = Completer();
    granted = false;
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(ch, (c) async {
      native.add(c.method);
      return switch (c.method) {
        'perm.media' => granted ? 'granted' : await answer.future,
        'perm.mic' => granted,
        _ => null,
      };
    });
    m.setMockMethodCallHandler(rtc, (c) async {
      media.add(c.method);
      throw PlatformException(code: 'test');
    });
  });
  tearDown(() {
    debugAndroid = null;
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(ch, null);
    m.setMockMethodCallHandler(rtc, null);
  });

  AppState app(List<Map<String, dynamic>> sent) {
    answer = Completer(); // in the test's own clock
    final a = hosting(sent: sent, answer: (m, p) => m == 'call.start' ? {'id': 7, 'room': 'call:7'} : null)
      ..soundEnabled = false
      ..selectedAccount = 'm'
      ..micAsked = true;
    a.sessions['m']!
      ..state = ConnState.connected
      ..nick = 'ben';
    return a;
  }

  Iterable<Object?> asked(List<Map<String, dynamic>> sent) => sent.map((x) => x['m']).where((m) => '$m'.startsWith('call.') || '$m'.startsWith('voice.'));
  Future<void> beat(WidgetTester t) async {
    for (var i = 0; i < 6; i++) {
      await t.pump(const Duration(milliseconds: 20));
    }
  }

  Future<T> done<T>(WidgetTester t, Future<T> f) async {
    T? v;
    var ok = false;
    unawaited(f.then((x) {
      v = x;
      ok = true;
    }));
    for (var i = 0; i < 100 && !ok; i++) {
      await t.pump(const Duration(milliseconds: 20));
    }
    expect(ok, true, reason: 'it never finished');
    return v as T;
  }

  testWidgets('calling: the other phone rings only after the answer', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final a = app(sent);
    unawaited(a.startCall('m', 'ada'));
    await beat(tester);
    expect(native, contains('perm.media'));
    expect((asked(sent).length, media.length), (0, 0), reason: 'nothing before the answer');
    granted = true;
    answer.complete('granted');
    await beat(tester);
    expect(asked(sent).first, 'call.start');
    unawaited(a.voice.leave());
    await tester.pump(const Duration(minutes: 2));
  });

  testWidgets('calling, refused: no call, and the page is told', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final a = app(sent);
    answer.complete('denied');
    expect(await done(tester, a.startCall('m', 'ada')), isNull);
    expect((asked(sent).length, media.length, a.call, a.micRefused), (0, 0, null, true));
    // Allowed later: calling works, nothing is stuck.
    granted = true;
    unawaited(a.startCall('m', 'ada'));
    await beat(tester);
    expect(asked(sent).first, 'call.start');
    unawaited(a.voice.leave());
    await tester.pump(const Duration(minutes: 2));
  });

  testWidgets('answering, refused: the card stays and can be answered again', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final a = app(sent);
    a.call = CallInfo(accountId: 'm', id: 9, peer: 'ada', video: false, incoming: true, room: 'call:9');
    answer.complete('blocked');
    await done(tester, a.acceptCall());
    expect((a.call?.state, a.call?.answering, a.micRefused), ('ringing', false, true));
    expect((asked(sent).length, media.length), (0, 0));
    granted = true;
    unawaited(a.acceptCall());
    await beat(tester);
    expect(asked(sent).first, 'call.accept');
    unawaited(a.voice.leave());
    await tester.pump(const Duration(minutes: 2));
  });

  testWidgets('a voice room: nothing of the connection before the answer', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final a = app(sent);
    final joined = a.voice.join('m', '#genel');
    await beat(tester);
    expect((asked(sent).length, media.length, a.voice.status), (0, 0, 'connecting'));
    answer.complete('denied');
    expect(await done(tester, joined), false);
    expect((asked(sent).length, media.length, a.voice.error, a.voice.active), (0, 0, l10n.voiceErrMic, false));
    // Left while the window was up: the answer starts nothing.
    answer = Completer();
    final again = a.voice.join('m', '#genel');
    await beat(tester);
    await done(tester, a.voice.leave());
    granted = true;
    answer.complete('granted');
    expect(await done(tester, again), false);
    expect(media.where((m) => m == 'getUserMedia' || m == 'createPeerConnection'), isEmpty);
    await tester.pump(const Duration(minutes: 1));
  });

  testWidgets('opening the microphone in a room asks again where the permission is gone (5.4)', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final a = app(sent);
    final v = a.voice
      ..accountId = 'm'
      ..room = '#genel'
      ..status = 'connected'
      ..muted = true;
    answer.complete('denied');
    await done(tester, v.toggleMute());
    expect(native, containsAllInOrder(['perm.mic', 'perm.media']));
    expect((v.muted, a.micRefused, asked(sent).length), (true, true, 0), reason: 'what nobody hears does not show as open');
    // Allowed now: the room is entered again, so that the audio device starts afresh.
    a.micRefused = false;
    answer = Completer();
    unawaited(v.toggleMute());
    await beat(tester);
    granted = true;
    answer.complete('granted');
    await beat(tester);
    expect(asked(sent).first, 'voice.join');
    await done(tester, v.leave());
    // With the permission there is nothing to ask, and closing never asks.
    native.clear();
    sent.clear();
    v
      ..accountId = 'm'
      ..room = '#genel'
      ..muted = true;
    await done(tester, v.toggleMute());
    expect((v.muted, native.contains('perm.media'), asked(sent).toList().join(',')), (false, false, 'voice.mute'));
    granted = false;
    await done(tester, v.toggleMute());
    expect((v.muted, native.contains('perm.media')), (true, false));
    await done(tester, v.leave());
    await tester.pump(const Duration(minutes: 2));
  });

  testWidgets('in the room with another device: this one says so and lets go (5.4)', (tester) async {
    final a = app([]);
    final v = a.voice
      ..accountId = 'm'
      ..room = '#genel'
      ..status = 'connected';
    a.debugMagnupEvent(a.sessions['m']!, 'voice.moved', {'room': '#baska'});
    await beat(tester);
    expect(v.active, true, reason: 'another room');
    a.debugMagnupEvent(a.sessions['m']!, 'voice.moved', {'room': '#genel'});
    await beat(tester);
    expect((v.active, a.toasts.first.title), (false, l10n.voiceMoved));
    await tester.pump(const Duration(minutes: 1));
  });

  Future<void> home(WidgetTester tester, AppState a) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(AppScope(state: a, child: MaterialApp(theme: magnupTheme(), home: const HomePage())));
    await settle(tester);
    await tester.pump(const Duration(seconds: 2));
    await settle(tester);
  }

  testWidgets('after the first login it is asked once', (tester) async {
    final a = app([])..micAsked = false;
    await home(tester, a);
    expect(find.text(l10n.micAskTitle), findsOneWidget);
    expect(native, isNot(contains('perm.media')), reason: 'Android asks only after our own words');
    await tester.tap(find.byKey(const Key('micYes')));
    await settle(tester);
    expect(native, contains('perm.media'));
    expect(a.micAsked, true);
    a.changed();
    await tester.pump(const Duration(seconds: 2));
    await settle(tester);
    expect(find.text(l10n.micAskTitle), findsNothing);
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(minutes: 1));
  });

  testWidgets('already allowed (an update): no question', (tester) async {
    granted = true;
    final a = app([])..micAsked = false;
    await home(tester, a);
    expect((find.text(l10n.micAskTitle).evaluate().length, a.micAsked), (0, true));
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(minutes: 1));
  });

  testWidgets('refused: how to allow it, and the way there', (tester) async {
    final a = app([]);
    await home(tester, a);
    a.micWasRefused();
    await settle(tester);
    expect(find.text(l10n.micRefusedTitle), findsOneWidget);
    await tester.tap(find.byKey(const Key('micYes')));
    await settle(tester);
    expect(native, contains('app.settings'));
    expect(find.text(l10n.micRefusedTitle), findsNothing);
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(minutes: 1));
  });
}
