// Small, platform-free pieces of the voice client (voice.dart), kept apart so they can be
// tested without WebRTC: the signalling queue, SDP munging for Opus DTX, the wanted video
// layers per tile, the microphone gate used for muting, and the Android audio route.

import 'dart:async';

/// Runs signalling steps one after another (karar 0053 §B.3): our offer and the server's
/// answer, a server offer and our answer, an ICE restart. A server offer that arrives
/// while our own offer is still waiting for its answer is applied only after that answer,
/// so the peer connection never sees two offers at once.
class SignalQueue {
  Future<void> _tail = Future.value();
  int _gen = 0;

  /// Steps queued before [reset] are skipped (the room was left).
  int get generation => _gen;

  /// Queues `step`; its error is passed to the caller but does not stop later steps.
  Future<T> run<T>(Future<T> Function() step) {
    final gen = _gen;
    final done = Completer<T>();
    _tail = _tail.then((_) async {
      if (gen != _gen) {
        done.completeError(const SignalCancelled());
        return;
      }
      try {
        done.complete(await step());
      } catch (e, st) {
        done.completeError(e, st);
      }
    });
    return done.future;
  }

  /// Forgets what is waiting; steps already queued fail with [SignalCancelled].
  void reset() => _gen++;
}

class SignalCancelled implements Exception {
  const SignalCancelled();
  @override
  String toString() => 'signalling cancelled';
}

/// Asks the other side's Opus encoder for discontinuous transmission (DTX): in silence
/// only a comfort-noise packet every 400 ms instead of 50 packets a second. libwebrtc reads
/// the send parameters from the *remote* description, so this is applied to the server's
/// answers and offers. Lines that already say `usedtx` are left alone.
String withOpusDtx(String sdp) {
  final nl = sdp.contains('\r\n') ? '\r\n' : '\n';
  final lines = sdp.split(nl);
  final opus = <String>{};
  final rtpmap = RegExp(r'^a=rtpmap:(\d+) opus/48000', caseSensitive: false);
  for (final l in lines) {
    final m = rtpmap.firstMatch(l);
    if (m != null) opus.add(m.group(1)!);
  }
  if (opus.isEmpty) return sdp;
  final withFmtp = <String>{};
  final out = <String>[];
  for (final l in lines) {
    var line = l;
    for (final pt in opus) {
      if (line.startsWith('a=fmtp:$pt ')) {
        withFmtp.add(pt);
        if (!line.contains('usedtx=')) line = '$line;usedtx=1';
      }
    }
    out.add(line);
  }
  // An Opus line without parameters gets its own fmtp line after the rtpmap.
  final missing = opus.difference(withFmtp);
  if (missing.isEmpty) return out.join(nl);
  final res = <String>[];
  for (final l in out) {
    res.add(l);
    final m = rtpmap.firstMatch(l);
    if (m != null && missing.contains(m.group(1))) res.add('a=fmtp:${m.group(1)} usedtx=1');
  }
  return res.join(nl);
}

/// The quality asked for each picture (`voice.layers`, karar 0043 and 0053): what its tile
/// needs, or `"off"` when no tile shows it right now or the app is in the background.
/// Servers before 4.0 do not know `"off"` (they read it as the full picture), so they are
/// asked for the smallest layer instead.
Map<String, String> layerCaps({
  required Iterable<String> remoteFeeds,
  required Map<String, String> wanted,
  required bool hidden,
  required bool offSupported,
}) {
  final off = offSupported ? 'off' : 'l';
  return {
    for (final k in remoteFeeds) k: hidden ? off : (wanted[k] ?? off),
  };
}

/// The level for a tile `px` physical pixels high.
String layerFor(String kind, double px) =>
    kind == 'screen' ? (px >= 500 ? 'h' : 'l') : (px >= 480 ? 'h' : px >= 220 ? 'm' : 'l');

/// Muting stops sending (karar 0053 §B.1): the microphone's track is taken off the sender
/// (`replaceTrack(null)`) instead of sending silence. Push to talk and mute change this
/// quickly, so the steps are chained and only the last wish counts; nothing is sent twice.
class MicGate {
  MicGate(this._apply, {this.retryDelay = const Duration(milliseconds: 400), this.retries = 3, this.stepTimeout = const Duration(seconds: 4)});

  /// Puts the track on the sender (true) or takes it off (false).
  final Future<void> Function(bool on) _apply;

  /// 4.2.2: a step that failed (the native side refused `replaceTrack` for a moment) is
  /// tried again by itself, up to [retries] times. Before, the microphone stayed off the
  /// sender until the next mute toggle: the other side heard nothing and nothing said so.
  final Duration retryDelay;
  final int retries;

  /// 4.2.3: a step that never finishes (the native side did not answer `replaceTrack`)
  /// counts as failed after this long. Before, every later step (unmute, MicHealth's
  /// reattach and reopen) queued behind it for the rest of the call: the microphone stayed
  /// off the sender and "your microphone's sound is not going out" could not be repaired.
  final Duration stepTimeout;

  Future<void> _chain = Future.value();
  bool _want = false;
  bool? _applied;
  int _failed = 0;
  Timer? _retry;

  bool get wanted => _want;

  /// What the sender carries right now (null: not decided yet).
  bool? get applied => _applied;

  /// How many times in a row the last wish failed (0: it was applied).
  int get failures => _failed;

  Future<void> set(bool on) {
    _want = on;
    return _chain = _chain.then((_) async {
      final want = _want;
      if (_applied == want) return;
      try {
        await _apply(want).timeout(stepTimeout);
        _applied = want;
        _failed = 0;
        _retry?.cancel();
      } catch (_) {
        _failed++;
        if (_failed <= retries) {
          _retry?.cancel();
          _retry = Timer(retryDelay * _failed, () {
            if (_applied != _want) unawaited(set(_want));
          });
        }
      }
    });
  }

  /// A new track (or sender): the next [set] applies again.
  void forget() {
    _applied = null;
    _failed = 0;
    _retry?.cancel();
  }
}

/// What the call statistics say about our own microphone line (4.2.2). Fed every couple
/// of seconds while connected; tells the voice controller what to do when the other side
/// cannot be hearing us:
///
///  - `reattach`: no audio packets leave although the microphone should be on (the track
///    is not on the sender): put it on again;
///  - `reopen`: still nothing, or packets leave but carry digital silence (Android gives
///    an app zeros when the system muted the microphone, another app holds it, or the app
///    records from the background without the right): open the microphone again;
///  - `nosend` / `silent`: it did not help; the call screen says so (once).
///
/// Zero energy is digital silence: a real microphone always hears a little noise, so
/// `totalAudioEnergy` grows even in a quiet room, also with noise suppression.
class MicHealth {
  /// `checkSilence`: judge the energy too ("only silence leaves"). 4.2.3: off where the
  /// microphone's level is not known to be reliable (only Android words that case).
  MicHealth({this.checkSilence = true});
  final bool checkSilence;

  int? _packets;
  double? _energy;
  int _noSend = 0;
  int _silent = 0;
  bool _reopened = false;
  String problem = '';

  /// Starts over (a new microphone, a new connection, unmuted again).
  void reset({bool keepProblem = false}) {
    _packets = null;
    _energy = null;
    _noSend = 0;
    _silent = 0;
    if (!keepProblem) {
      _reopened = false;
      problem = '';
    }
  }

  /// One measurement. `packetsSent`/`energy`: the microphone line's outbound-rtp
  /// `packetsSent` and its media-source `totalAudioEnergy` (null: not in the report, i.e.
  /// nothing is sending on that line). Returns '', 'reattach', 'reopen', 'nosend' or
  /// 'silent'.
  String sample({required bool expected, int? packetsSent, double? energy}) {
    if (!checkSilence) energy = null;
    if (!expected) {
      // Muted, push to talk released, not connected yet: counting starts again on return.
      _packets = packetsSent;
      _energy = energy;
      _noSend = 0;
      _silent = 0;
      return '';
    }
    final prevP = _packets, prevE = _energy;
    _packets = packetsSent;
    _energy = energy;
    final sending = packetsSent != null && prevP != null && packetsSent > prevP;
    if (!sending) {
      // The first sample has nothing to compare with.
      if (prevP != null || packetsSent == null) _noSend++;
      _silent = 0;
    } else {
      _noSend = 0;
      final heard = energy != null && prevE != null && energy > prevE;
      // Some stacks leave the energy out altogether: then nothing can be said about it.
      if (energy == null) {
        _silent = 0;
      } else if (heard) {
        _silent = 0;
        if (problem == 'silent') problem = '';
      } else {
        _silent++;
      }
    }
    if (_noSend == 2) return 'reattach';
    if (_noSend == 4) return 'reopen';
    if (_noSend == 6) {
      problem = 'nosend';
      return 'nosend';
    }
    if (_silent == 4 && !_reopened) {
      _reopened = true;
      return 'reopen';
    }
    if (_silent == 8) {
      problem = 'silent';
      return 'silent';
    }
    if (sending && problem == 'nosend') problem = '';
    return '';
  }
}

/// What the connection's statistics and the server's `voice.diag` (PROTOCOL §10.6) say
/// about the path of the sound, beyond our microphone (4.2.3, docs/SES-SORUNU-4-2-3.md
/// "Tanılama"). Fed with every statistics sample (every 2 s); [problem] is what the call
/// screen says, most basic first:
///
///  - `dtls`: ICE is connected but the encrypted connection (DTLS) is not: no media can
///    flow either way;
///  - `direction`: our microphone line is not negotiated to send (its current direction is
///    `inactive` or `recvonly`);
///  - `server`: our microphone sends packets but the server receives no audio from us
///    (the server's count does not grow between two of its replies);
///  - `incoming`: the server forwards audio to us but none arrives.
///
/// Each needs a few samples in a row, so a moment of renegotiation does not flash a warning.
class LinkHealth {
  LinkHealth({this.after = 3, this.serverAfter = 2});

  /// Samples in a row for `dtls` and `direction` (3: about 6 s).
  final int after;

  /// Server replies in a row for `server` and `incoming`.
  final int serverAfter;

  int _dtls = 0, _dir = 0, _srv = 0, _in = 0;
  int? _micAtServer, _inAtServer;
  ServerCounts? _lastServer;
  bool _expectedAll = true;

  String problem = '';

  void reset() {
    _dtls = _dir = _srv = _in = 0;
    _micAtServer = _inAtServer = null;
    _lastServer = null;
    _expectedAll = true;
    problem = '';
  }

  /// `server`: a new `voice.diag` reply since the last sample (null: none this time).
  String sample({
    required bool iceConnected,
    String? dtlsState,
    required bool expectSend,
    String? micDirection,
    int? micPacketsSent,
    int? inAudioPackets,
    ServerCounts? server,
  }) {
    _dtls = iceConnected && dtlsState != null && dtlsState != 'connected' ? _dtls + 1 : 0;
    final sendDir = micDirection == null || micDirection == 'sendonly' || micDirection == 'sendrecv';
    _dir = iceConnected && expectSend && !sendDir ? _dir + 1 : 0;
    if (!expectSend) _expectedAll = false;
    if (server != null) {
      final prev = _lastServer;
      final mic0 = _micAtServer, in0 = _inAtServer;
      if (prev != null && mic0 != null && micPacketsSent != null) {
        // Our line sent a real amount (more than a DTX trickle) the whole time, the server
        // saw none of it.
        final sent = micPacketsSent - mic0;
        _srv = _expectedAll && sent >= 10 && server.audioFromYou <= prev.audioFromYou ? _srv + 1 : 0;
      } else {
        _srv = 0;
      }
      if (prev != null && in0 != null && inAudioPackets != null) {
        final forwarded = server.audioToYou - prev.audioToYou;
        _in = forwarded >= 10 && inAudioPackets <= in0 ? _in + 1 : 0;
      } else {
        _in = 0;
      }
      _lastServer = server;
      _micAtServer = micPacketsSent;
      _inAtServer = inAudioPackets;
      _expectedAll = expectSend;
    }
    problem = _dtls >= after
        ? 'dtls'
        : _dir >= after
            ? 'direction'
            : _srv >= serverAfter
                ? 'server'
                : _in >= serverAfter
                    ? 'incoming'
                    : '';
    return problem;
  }
}

/// The counters of the server's `voice.diag` reply that [LinkHealth] compares.
class ServerCounts {
  const ServerCounts({required this.audioFromYou, required this.audioToYou});

  /// Audio frames the server received from us / forwarded to us, since our connection began.
  final int audioFromYou, audioToYou;
}

/// Whether the phone's audio device still works during a call (4.2.3,
/// docs/SES-SORUNU-4-2-3.md). libwebrtc on Android records and plays through one
/// AudioRecord and one AudioTrack; when the phone's audio system invalidates them (its audio
/// server restarted, a route or mode change the low-latency stream does not survive) the
/// recording thread delivers nothing more and the playout thread stops for good. The call
/// stays connected, nothing goes out (no frames, so no packets: MicHealth's "nosend") and
/// nothing is heard, in both directions, until the call ends. Re-attaching or reopening the
/// microphone does not help: the dead AudioRecord is not replaced while a sending stream
/// exists. Only a new peer connection (all streams gone, the audio device started again)
/// brings sound back.
///
/// Fed with every statistics sample (every 2 s). `captured`: the microphone's media-source
/// `totalSamplesDuration` (seconds the audio device delivered; grows in DTX silence too);
/// `inPackets` / `inSamples`: all incoming audio lines' `packetsReceived` and
/// `totalSamplesReceived` (the latter grows only while the playout thread pulls audio).
/// Returns true when the call's audio should be started again.
class AudioDeviceWatch {
  AudioDeviceWatch({this.after = 2, this.cooldown = const Duration(seconds: 20), this.maxRestarts = 3});

  /// Samples in a row that must show the stall (2: about 4 s).
  final int after;
  final Duration cooldown;
  final int maxRestarts;

  double? _captured;
  int? _inPackets, _inSamples;
  int _capStall = 0, _playStall = 0;
  int restarts = 0;
  DateTime? _last;

  /// What stalled when [sample] last said restart: 'capture', 'playout' or both.
  String reason = '';

  void reset({bool newCall = false}) {
    _captured = null;
    _inPackets = null;
    _inSamples = null;
    _capStall = 0;
    _playStall = 0;
    if (newCall) {
      restarts = 0;
      _last = null;
    }
  }

  bool sample({required bool capturing, double? captured, int? inPackets, int? inSamples, DateTime? now}) {
    final t = now ?? DateTime.now();
    final pc = _captured, pp = _inPackets, ps = _inSamples;
    _captured = captured;
    _inPackets = inPackets;
    _inSamples = inSamples;
    if (capturing && captured != null && pc != null && captured <= pc) {
      _capStall++;
    } else {
      _capStall = 0;
    }
    // Audio keeps arriving (more than a DTX trickle) but none of it is played.
    if (inPackets != null && pp != null && inPackets - pp >= 10 && inSamples != null && ps != null && inSamples <= ps) {
      _playStall++;
    } else {
      _playStall = 0;
    }
    if (_capStall < after && _playStall < after) return false;
    reason = [if (_capStall >= after) 'capture', if (_playStall >= after) 'playout'].join('+');
    _capStall = 0;
    _playStall = 0;
    if (restarts >= maxRestarts) return false;
    if (_last != null && t.difference(_last!) < cooldown) return false;
    _last = t;
    restarts++;
    return true;
  }
}

/// Android audio outputs as flutter_webrtc names them.
const routeSpeaker = 'speaker';
const routeEarpiece = 'earpiece';
const routeBluetooth = 'bluetooth';
const routeWired = 'wired-headset';

/// Where call audio should go after the list of outputs changed: a headset that just
/// appeared takes over (Bluetooth first), the current output stays while it exists,
/// otherwise a headset, otherwise the default (`speaker` true: loudspeaker).
String pickRoute({required List<String> available, required List<String> before, required String current, required bool speaker}) {
  for (final k in const [routeBluetooth, routeWired]) {
    if (available.contains(k) && !before.contains(k)) return k;
  }
  if (current.isNotEmpty && available.contains(current)) return current;
  for (final k in const [routeBluetooth, routeWired]) {
    if (available.contains(k)) return k;
  }
  final def = speaker ? routeSpeaker : routeEarpiece;
  if (available.isEmpty || available.contains(def)) return def;
  return available.contains(routeSpeaker) ? routeSpeaker : available.first;
}
