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

    test('a failed step is tried again by itself (4.2.2)', () async {
      var fails = 2;
      final applied = <bool>[];
      final g = MicGate((on) async {
        if (fails > 0) {
          fails--;
          throw 'native refused';
        }
        applied.add(on);
      }, retryDelay: const Duration(milliseconds: 5));
      await g.set(true);
      expect(g.applied, isNull);
      expect(g.failures, 1);
      await Future<void>.delayed(const Duration(milliseconds: 60));
      expect(applied, [true]);
      expect(g.applied, isTrue);
      expect(g.failures, 0);
    });

    test('4.2.3: a step that never finishes does not block the next ones', () async {
      final applied = <bool>[];
      var hang = true;
      final g = MicGate((on) {
        if (hang) {
          hang = false;
          return Completer<void>().future; // the native side never answers
        }
        applied.add(on);
        return Future<void>.value();
      }, retryDelay: const Duration(milliseconds: 5), stepTimeout: const Duration(milliseconds: 20));
      unawaited(g.set(true));
      await Future<void>.delayed(const Duration(milliseconds: 100));
      expect(applied, [true], reason: 'retried after the stuck step timed out');
      expect(g.applied, isTrue);
      await g.set(false);
      expect(applied, [true, false]);
    });

    test('retries stop after the limit and when the wish changed', () async {
      var tries = 0;
      final g = MicGate((on) async {
        tries++;
        throw 'gone';
      }, retryDelay: const Duration(milliseconds: 2), retries: 2);
      await g.set(true);
      await Future<void>.delayed(const Duration(milliseconds: 60));
      expect(tries, 3, reason: 'the first try and two retries');
    });
  });

  group('AudioDeviceWatch (4.2.3)', () {
    final t0 = DateTime(2026, 12, 24, 12);
    DateTime at(int i) => t0.add(Duration(seconds: 2 * i));

    test('a working call: capture and playout grow, nothing to do', () {
      final w = AudioDeviceWatch();
      for (var i = 0; i < 20; i++) {
        expect(w.sample(capturing: true, captured: 2.0 * i, inPackets: 100 * i, inSamples: 96000 * i, now: at(i)), isFalse);
      }
    });

    test('DTX silence still counts as capture; a silent other side as playout', () {
      final w = AudioDeviceWatch();
      for (var i = 0; i < 20; i++) {
        // Few packets (DTX) and the samples still grow: not a stall.
        expect(w.sample(capturing: true, captured: 2.0 * i, inPackets: 5 * i, inSamples: 96000 * i, now: at(i)), isFalse);
      }
    });

    test('the microphone stops delivering: restart after about 4 s', () {
      final w = AudioDeviceWatch();
      final got = [for (var i = 0; i < 6; i++) w.sample(capturing: true, captured: i < 2 ? 2.0 * i : 2.0, inPackets: 100 * i, inSamples: 96000 * i, now: at(i))];
      expect(got, [false, false, false, true, false, false]);
      expect(w.reason, 'capture');
    });

    test('audio arrives but is not played: restart', () {
      final w = AudioDeviceWatch();
      final got = [for (var i = 0; i < 5; i++) w.sample(capturing: true, captured: 2.0 * i, inPackets: 100 * i, inSamples: i < 2 ? 96000 * i : 96000, now: at(i))];
      expect(got.where((x) => x).length, 1);
      expect(w.reason, 'playout');
    });

    test('muted (not capturing): a still counter is fine', () {
      final w = AudioDeviceWatch();
      for (var i = 0; i < 10; i++) {
        expect(w.sample(capturing: false, captured: 1.0, inPackets: 100 * i, inSamples: 96000 * i, now: at(i)), isFalse);
      }
    });

    test('restarts are spaced and limited', () {
      final w = AudioDeviceWatch(cooldown: const Duration(seconds: 20), maxRestarts: 2);
      var n = 0;
      for (var i = 0; i < 100; i++) {
        if (w.sample(capturing: true, captured: 1.0, inPackets: 100 * i, inSamples: 96000 * i, now: at(i))) n++;
      }
      expect(n, 2);
      expect(w.restarts, 2);
    });
  });

  group('MicHealth', () {
    test('packets that grow with energy: all well', () {
      final h = MicHealth();
      var p = 0;
      var e = 0.0;
      for (var i = 0; i < 10; i++) {
        p += 100;
        e += 0.01;
        expect(h.sample(expected: true, packetsSent: p, energy: e), '');
      }
      expect(h.problem, '');
    });

    test('no outbound audio at all: reattach, then reopen, then say so', () {
      final h = MicHealth();
      final got = [for (var i = 0; i < 7; i++) h.sample(expected: true)];
      expect(got, ['', 'reattach', '', 'reopen', '', 'nosend', '']);
      expect(h.problem, 'nosend');
    });

    test('a stuck packet counter counts like no packets', () {
      final h = MicHealth();
      expect(h.sample(expected: true, packetsSent: 10, energy: 0), '');
      expect(h.sample(expected: true, packetsSent: 10, energy: 0), '');
      expect(h.sample(expected: true, packetsSent: 10, energy: 0), 'reattach');
    });

    test('packets of digital silence: reopen once, then warn; real sound clears it', () {
      final h = MicHealth();
      var p = 0;
      final got = <String>[];
      for (var i = 0; i < 10; i++) {
        p += 50;
        got.add(h.sample(expected: true, packetsSent: p, energy: 0));
      }
      expect(got.where((x) => x.isNotEmpty), ['reopen', 'silent']);
      expect(h.problem, 'silent');
      p += 50;
      h.sample(expected: true, packetsSent: p, energy: 0.5);
      expect(h.problem, '');
    });

    test('muted or push-to-talk released: nothing is expected, nothing is reported', () {
      final h = MicHealth();
      for (var i = 0; i < 10; i++) {
        expect(h.sample(expected: false), '');
      }
      expect(h.problem, '');
    });

    test('a stack without the energy field is only judged by its packets', () {
      final h = MicHealth();
      var p = 0;
      for (var i = 0; i < 12; i++) {
        p += 50;
        expect(h.sample(expected: true, packetsSent: p), '');
      }
    });
  });

  group('MicHealth without the silence check (4.2.3, desktop and web)', () {
    test('zero energy is not called silence; no packets still are', () {
      final h = MicHealth(checkSilence: false);
      var p = 0;
      for (var i = 0; i < 12; i++) {
        p += 50;
        expect(h.sample(expected: true, packetsSent: p, energy: 0), '');
      }
      expect(h.problem, '');
      final acts = [for (var i = 0; i < 6; i++) h.sample(expected: true, packetsSent: p, energy: 0)];
      expect(acts.where((a) => a.isNotEmpty), ['reattach', 'reopen', 'nosend']);
      expect(h.problem, 'nosend');
    });
  });

  group('LinkHealth (4.2.3)', () {
    test('ICE connected but DTLS not: dtls after three samples, gone when connected', () {
      final h = LinkHealth();
      expect(h.sample(iceConnected: true, dtlsState: 'connecting', expectSend: true), '');
      expect(h.sample(iceConnected: true, dtlsState: 'connecting', expectSend: true), '');
      expect(h.sample(iceConnected: true, dtlsState: 'failed', expectSend: true), 'dtls');
      expect(h.sample(iceConnected: true, dtlsState: 'connected', expectSend: true), '');
      // Without ICE nothing is said about DTLS (the reconnect banner speaks then).
      final g = LinkHealth();
      for (var i = 0; i < 5; i++) {
        expect(g.sample(iceConnected: false, dtlsState: 'new', expectSend: true), '');
      }
      // A stack that does not report DTLS: nothing.
      for (var i = 0; i < 5; i++) {
        expect(g.sample(iceConnected: true, expectSend: true), '');
      }
    });

    test('a microphone line negotiated not to send', () {
      final h = LinkHealth();
      for (var i = 0; i < 2; i++) {
        expect(h.sample(iceConnected: true, dtlsState: 'connected', expectSend: true, micDirection: 'inactive'), '');
      }
      expect(h.sample(iceConnected: true, dtlsState: 'connected', expectSend: true, micDirection: 'inactive'), 'direction');
      // Muted: the line's direction does not matter.
      expect(h.sample(iceConnected: true, dtlsState: 'connected', expectSend: false, micDirection: 'inactive'), '');
      for (var i = 0; i < 4; i++) {
        expect(h.sample(iceConnected: true, dtlsState: 'connected', expectSend: true, micDirection: 'sendonly'), '');
      }
    });

    test('we send, the server receives nothing: server after two of its replies', () {
      final h = LinkHealth();
      var sent = 0;
      String step({required int fromYou, bool expect = true, bool reply = true}) {
        sent += 150;
        return h.sample(
          iceConnected: true,
          dtlsState: 'connected',
          expectSend: expect,
          micDirection: 'sendonly',
          micPacketsSent: sent,
          inAudioPackets: 0,
          server: reply ? ServerCounts(audioFromYou: fromYou, audioToYou: 0) : null,
        );
      }

      expect(step(fromYou: 0), '', reason: 'first reply: nothing to compare');
      expect(step(fromYou: 0, reply: false), '');
      expect(step(fromYou: 0), '');
      expect(step(fromYou: 0), 'server');
      expect(step(fromYou: 300), '', reason: 'the server hears us again');
      // Muted in between: that interval does not count.
      expect(step(fromYou: 300, expect: false, reply: false), '');
      expect(step(fromYou: 300), '');
      expect(step(fromYou: 300), '');
      expect(step(fromYou: 300), 'server');
    });

    test('the server forwards audio, none arrives: incoming', () {
      final h = LinkHealth();
      var fwd = 0;
      String step(int inPackets) {
        fwd += 200;
        return h.sample(iceConnected: true, dtlsState: 'connected', expectSend: false, inAudioPackets: inPackets, server: ServerCounts(audioFromYou: 0, audioToYou: fwd));
      }

      expect(step(0), '');
      expect(step(0), '');
      expect(step(0), 'incoming');
      expect(step(180), '');
      // A trickle forwarded (DTX silence) is not enough to judge.
      final g = LinkHealth();
      for (var i = 0; i < 5; i++) {
        expect(g.sample(iceConnected: true, dtlsState: 'connected', expectSend: false, inAudioPackets: 0, server: ServerCounts(audioFromYou: 0, audioToYou: i * 5)), '');
      }
    });

    test('the most basic problem wins, reset forgets', () {
      final h = LinkHealth(after: 1, serverAfter: 1);
      h.sample(iceConnected: true, dtlsState: 'connecting', expectSend: true, micDirection: 'inactive');
      expect(h.problem, 'dtls');
      h.reset();
      expect(h.problem, '');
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
