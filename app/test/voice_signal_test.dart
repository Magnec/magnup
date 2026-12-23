import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/call_push.dart';
import 'package:magnup/core/voice_signal.dart';

void main() {
  group('SignalQueue', () {
    test('a server offer waits for our answer', () async {
      final q = SignalQueue();
      final log = <String>[];
      final answer = Completer<void>();
      // Our offer goes out; the server's answer is still on its way.
      final ours = q.run(() async {
        log.add('local offer');
        await answer.future;
        log.add('remote answer applied');
      });
      // Meanwhile the server already renegotiates.
      final theirs = q.run(() async {
        log.add('server offer applied');
        log.add('our answer sent');
      });
      await Future<void>.delayed(Duration.zero);
      expect(log, ['local offer']);
      answer.complete();
      await Future.wait([ours, theirs]);
      expect(log, ['local offer', 'remote answer applied', 'server offer applied', 'our answer sent']);
    });

    test('an error does not stop later steps', () async {
      final q = SignalQueue();
      final log = <String>[];
      final a = q.run<void>(() async => throw 'boom');
      final b = q.run(() async => log.add('b'));
      await expectLater(a, throwsA('boom'));
      await b;
      expect(log, ['b']);
    });

    test('reset skips steps that were waiting', () async {
      final q = SignalQueue();
      final gate = Completer<void>();
      final log = <String>[];
      final a = q.run(() async {
        await gate.future;
        log.add('a');
      });
      final b = q.run(() async => log.add('b'));
      await Future<void>.delayed(Duration.zero); // `a` has started
      q.reset();
      gate.complete();
      await a;
      await expectLater(b, throwsA(isA<SignalCancelled>()));
      expect(log, ['a']);
      await q.run(() async => log.add('c'));
      expect(log, ['a', 'c']);
    });
  });

  group('withOpusDtx', () {
    const answer = 'v=0\r\n'
        'm=audio 9 UDP/TLS/RTP/SAVPF 111\r\n'
        'a=rtpmap:111 opus/48000/2\r\n'
        'a=fmtp:111 minptime=10;useinbandfec=1\r\n'
        'm=video 9 UDP/TLS/RTP/SAVPF 96\r\n'
        'a=rtpmap:96 VP8/90000\r\n';

    test('adds usedtx to the Opus parameters', () {
      final out = withOpusDtx(answer);
      expect(out, contains('a=fmtp:111 minptime=10;useinbandfec=1;usedtx=1\r\n'));
      expect(out, contains('a=rtpmap:96 VP8/90000'));
      expect(out.split('\r\n').length, answer.split('\r\n').length);
    });

    test('leaves an explicit choice alone and is idempotent', () {
      final once = withOpusDtx(answer);
      expect(withOpusDtx(once), once);
      const off = 'a=rtpmap:111 opus/48000/2\na=fmtp:111 usedtx=0\n';
      expect(withOpusDtx(off), off);
    });

    test('adds a parameter line when Opus has none', () {
      const sdp = 'm=audio 9 UDP/TLS/RTP/SAVPF 109\na=rtpmap:109 opus/48000/2\na=sendrecv\n';
      expect(withOpusDtx(sdp), 'm=audio 9 UDP/TLS/RTP/SAVPF 109\na=rtpmap:109 opus/48000/2\na=fmtp:109 usedtx=1\na=sendrecv\n');
    });

    test('no Opus, no change', () {
      const sdp = 'm=video 9 UDP/TLS/RTP/SAVPF 96\r\na=rtpmap:96 VP8/90000\r\n';
      expect(withOpusDtx(sdp), sdp);
    });
  });

  group('layerCaps', () {
    test('pictures without a tile are off; shown ones get their size', () {
      final caps = layerCaps(remoteFeeds: ['ayse|camera', 'ali|camera', 'ali|screen'], wanted: {'ayse|camera': 'h', 'ali|screen': 'l'}, hidden: false, offSupported: true);
      expect(caps, {'ayse|camera': 'h', 'ali|camera': 'off', 'ali|screen': 'l'});
    });

    test('in the background everything is off', () {
      final caps = layerCaps(remoteFeeds: ['ayse|camera', 'ali|screen'], wanted: {'ayse|camera': 'h', 'ali|screen': 'h'}, hidden: true, offSupported: true);
      expect(caps.values.toSet(), {'off'});
    });

    test('older servers get the smallest layer instead of off', () {
      final caps = layerCaps(remoteFeeds: ['ayse|camera'], wanted: const {}, hidden: false, offSupported: false);
      expect(caps, {'ayse|camera': 'l'});
    });

    test('tile size to level', () {
      expect(layerFor('camera', 100), 'l');
      expect(layerFor('camera', 300), 'm');
      expect(layerFor('camera', 720), 'h');
      expect(layerFor('screen', 300), 'l');
      expect(layerFor('screen', 900), 'h');
    });
  });

  group('MicGate', () {
    test('mute takes the track off once; quick toggles end in the last wish', () async {
      final applied = <bool>[];
      final g = MicGate((on) async {
        await Future<void>.delayed(const Duration(milliseconds: 5));
        applied.add(on);
      });
      await g.set(true);
      expect(applied, [true]);
      await g.set(true);
      expect(applied, [true], reason: 'nothing sent twice');
      // Push to talk: press, release, press quickly.
      unawaited(g.set(false));
      unawaited(g.set(true));
      await g.set(false);
      expect(applied.last, false);
      expect(g.applied, false);
    });

    test('forget re-applies after a new track', () async {
      final applied = <bool>[];
      final g = MicGate((on) async => applied.add(on));
      await g.set(true);
      g.forget();
      await g.set(true);
      expect(applied, [true, true]);
    });

    test('a failed step is retried by the next wish', () async {
      var fail = true;
      final applied = <bool>[];
      final g = MicGate((on) async {
        if (fail) throw 'no sender';
        applied.add(on);
      });
      await g.set(false);
      expect(g.applied, isNull);
      fail = false;
      await g.set(false);
      expect(applied, [false]);
    });
  });

  group('pickRoute', () {
    test('audio call defaults to the earpiece, video to the speaker', () {
      expect(pickRoute(available: ['earpiece', 'speaker'], before: const [], current: '', speaker: false), 'earpiece');
      expect(pickRoute(available: ['earpiece', 'speaker'], before: const [], current: '', speaker: true), 'speaker');
    });

    test('a headset that appears takes over; when it goes the default returns', () {
      expect(pickRoute(available: ['earpiece', 'speaker', 'bluetooth'], before: ['earpiece', 'speaker'], current: 'earpiece', speaker: false), 'bluetooth');
      expect(pickRoute(available: ['earpiece', 'speaker'], before: ['earpiece', 'speaker', 'bluetooth'], current: 'bluetooth', speaker: false), 'earpiece');
      expect(pickRoute(available: ['earpiece', 'speaker', 'wired-headset'], before: ['earpiece', 'speaker', 'wired-headset', 'bluetooth'], current: 'bluetooth', speaker: true), 'wired-headset');
    });

    test('the chosen output stays while it exists', () {
      expect(pickRoute(available: ['earpiece', 'speaker', 'bluetooth'], before: ['earpiece', 'speaker', 'bluetooth'], current: 'speaker', speaker: false), 'speaker');
    });

    test('tablets without an earpiece use the speaker', () {
      expect(pickRoute(available: ['speaker'], before: const [], current: '', speaker: false), 'speaker');
    });
  });

  group('CallPush', () {
    test('FCM data (all strings)', () {
      final p = CallPush.fromMap({'type': 'call', 'call_id': '42', 'from': 'ayse', 'from_name': 'Ayşe', 'video': 'true', 'server': 'https://chat.example.org'});
      expect(p, isNotNull);
      expect(p!.callId, 42);
      expect(p.video, isTrue);
      expect(p.title, 'Ayşe');
      expect(p.isEnd, isFalse);
    });

    test('UnifiedPush JSON body, and call_end', () {
      final body = utf8.encode(jsonEncode({'type': 'call', 'call_id': 7, 'from': 'ali', 'video': false, 'server': 'chat.example.org'}));
      final p = CallPush.fromBytes(body)!;
      expect(p.callId, 7);
      expect(p.video, isFalse);
      expect(p.title, 'ali');
      final end = CallPush.fromBytes(utf8.encode('{"type":"call_end","call_id":7}'))!;
      expect(end.isEnd, isTrue);
      expect(end.callId, 7);
    });

    test('plain wake-ups are not calls', () {
      expect(CallPush.fromBytes(utf8.encode('magnup')), isNull);
      expect(CallPush.fromMap({'w': '1'}), isNull);
      expect(CallPush.fromMap({'type': 'call'}), isNull, reason: 'no id');
      expect(CallPush.fromBytes(null), isNull);
    });

    test('round trip through the Android intent fields', () {
      const p = CallPush(type: 'call', callId: 9, from: 'can', fromName: 'Can', video: true, server: 'x.org');
      final back = CallPush.fromMap(p.toMap())!;
      expect(back.callId, 9);
      expect(back.video, isTrue);
      expect(back.server, 'x.org');
    });

    test('server matching', () {
      final accounts = {
        'a1': ['https://chat.example.org/'],
        'a2': ['other.net'],
      };
      expect(accountForServer('chat.example.org', accounts), 'a1');
      expect(accountForServer('HTTPS://OTHER.NET', accounts), 'a2');
      expect(accountForServer('unknown.org', accounts), isNull);
      expect(accountForServer('', {'only': ['x.org']}), 'only');
    });
  });
}
