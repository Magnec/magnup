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
  MicGate(this._apply);

  /// Puts the track on the sender (true) or takes it off (false).
  final Future<void> Function(bool on) _apply;

  Future<void> _chain = Future.value();
  bool _want = false;
  bool? _applied;

  bool get wanted => _want;

  /// What the sender carries right now (null: not decided yet).
  bool? get applied => _applied;

  Future<void> set(bool on) {
    _want = on;
    return _chain = _chain.then((_) async {
      final want = _want;
      if (_applied == want) return;
      try {
        await _apply(want);
        _applied = want;
      } catch (_) {}
    });
  }

  /// A new track (or sender): the next [set] applies again.
  void forget() => _applied = null;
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
