// Voice and video rooms on Magnup servers (WebRTC). One peer connection to the server's
// SFU: we send our microphone plus two video lines (camera, screen) that carry pictures
// only while switched on. The server adds one incoming line per thing someone else sends
// and renegotiates with `voice.offer` events. Incoming audio is played by WebRTC itself;
// incoming video is drawn by the room's stage (voice_ui.dart).
//
// Since 4.0 (karar 0053 §B, docs/GORUSMELER-UYGULAMA-4-0.md): joining, the microphone and
// the camera start at the same time; signalling runs through one queue; muting stops
// sending; a lost link is repaired (ICE restart, `voice.resume` after the WebSocket comes
// back); pictures nobody looks at are switched off; Android picks the earpiece or the
// loudspeaker and turns the camera off in the background.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:media_kit/media_kit.dart';

import '../l10n/l10n.dart';
import 'app_state.dart';
import 'community_prefs.dart';
import 'models.dart' show ConnState;
import 'plat/plat.dart' as plat;
import 'voice_diag.dart';
import 'voice_signal.dart';
import 'global_keys.dart' if (dart.library.js_interop) 'global_keys_web.dart';

/// A picture from someone in the room (or our own preview).
class VideoFeed {
  VideoFeed({required this.user, required this.kind, required this.renderer, this.local = false});
  final String user;

  /// 'camera' or 'screen'.
  final String kind;
  final RTCVideoRenderer renderer;
  final bool local;
}

class VoiceController {
  VoiceController(this.app) {
    app.onVoiceOffer = _onServerOffer;
    app.onVoiceState = _onState;
    HardwareKeyboard.instance.addHandler(_onKey);
  }

  // ------------------------------------------------------------------ push to talk (karar 0039)

  bool _pttHeld = false;
  Timer? _pttRelease;
  GlobalKeyWatcher? _global;
  Player? _beep;

  /// How push to talk reaches us right now: 'x11', 'portal', or null (only in front).
  String? globalBackend;

  bool get ptt => app.voiceMode == 'ptt';

  /// Am I sending my voice right now?
  bool get transmitting => active && !muted && !held && (!ptt || _pttHeld);

  /// 4.2.2: the call is on hold (Android put it on hold for a phone call, see
  /// docs/ANDROID-ARAMA.md, Telecom): nothing is sent, nothing is heard, until it is taken
  /// off hold. Not the person's own mute: that stays as it was.
  bool held = false;

  void setHeld(bool on) {
    if (held == on) return;
    held = on;
    for (final t in _remoteAudio) {
      t.enabled = !deafened && !on;
    }
    applyVolumes();
    _applyMic();
  }

  /// 4.2.2: what the statistics say about our microphone ([MicHealth]): '' (fine or not
  /// known), 'nosend' (no sound leaves) or 'silent' (only silence leaves). The call screen
  /// says so instead of the other side just hearing nothing.
  String get micProblem => _micHealth.problem;
  final MicHealth _micHealth = MicHealth(checkSilence: plat.isAndroid);

  /// 4.2.3: what the call screen warns about: the path of the sound ([LinkHealth]: 'dtls',
  /// 'direction', 'server', 'incoming') first, then our microphone ('nosend', 'silent').
  String get callProblem => _linkHealth.problem.isNotEmpty ? _linkHealth.problem : _micHealth.problem;
  final LinkHealth _linkHealth = LinkHealth();

  /// 4.2.3, call diagnostics (docs/SES-SORUNU-4-2-3.md "Tanılama"): recent signalling, ICE
  /// and error events of this call, and the last descriptions on each side.
  final VoiceEventLog diagLog = VoiceEventLog();
  String _localSdp = '', _localType = '', _remoteSdp = '', _remoteType = '';

  /// The server answers `voice.diag` (null: not asked yet; false: a server before 4.2.3).
  bool? _serverDiag;
  Map<String, dynamic>? _lastServerDiag;
  String? _serverDiagError;
  int _measureTick = 0;
  String? _dtlsState;

  void _note(String text) {
    diagLog.add(text);
    if (kDebugMode) debugPrint('voice: $text');
  }

  void _noteLocal(String type, String? sdp) {
    _localType = type;
    _localSdp = sdp ?? '';
  }

  void _noteRemote(String type, String? sdp) {
    _remoteType = type;
    _remoteSdp = sdp ?? '';
  }

  /// The mid of our microphone line (from the last offer).
  String _micMid = '';

  LogicalKeyboardKey? get _pttLogical {
    final id = int.tryParse(app.pttKey);
    return id == null ? null : LogicalKeyboardKey.findKeyByKeyId(id);
  }

  bool _onKey(KeyEvent e) {
    if (!active || !ptt) return false;
    final k = _pttLogical;
    if (k == null || e.logicalKey != k) return false;
    // The global watcher already handles it on X11 and the portal.
    if (globalBackend != null) return false;
    if (e is KeyDownEvent) pttPress(true);
    if (e is KeyUpEvent) pttPress(false);
    return false;
  }

  /// Mouse side buttons ('mouse4' back, 'mouse5' forward), from the app's pointer listener.
  void pttMouse(String button, bool down) {
    if (active && ptt && app.pttKey == button) pttPress(down);
  }

  void pttPress(bool down) {
    if (down) {
      _pttRelease?.cancel();
      if (_pttHeld) return;
      _pttHeld = true;
      _applyMic();
      _sound('ptt_on');
    } else {
      _pttRelease?.cancel();
      _pttRelease = Timer(Duration(milliseconds: app.pttReleaseMs), () {
        _pttHeld = false;
        _applyMic();
        _sound('ptt_off');
      });
    }
  }

  Future<void> _sound(String name) async {
    if (!app.pttSounds || muted) return;
    try {
      final p = _beep ??= Player();
      await p.setVolume(45);
      await p.open(Media('asset:///assets/sounds/$name.wav'));
    } catch (_) {}
  }

  void _applyMic() {
    _setMic();
    notifyListeners();
  }

  MediaStreamTrack? get _micTrack => _mic?.getAudioTracks().firstOrNull;

  /// Muting and push to talk stop sending (karar 0053 §B.1): the track is taken off the
  /// sender, so no packets go out at all, instead of 50 silent packets a second.
  ///
  /// Since 4.2.1 the track first sends [micSilenceBeforeOff] of silence: when the packets
  /// stopped in the middle of a word, the listener's jitter buffer stretched the last
  /// syllable into a buzz for up to a quarter of a second (measured with real Chrome,
  /// docs/MEDYA-TESTLERI.md: 6.6 % of the audio heard was invented, 0.9 % with this).
  late final MicGate _micGate = MicGate((on) async {
    final sender = _micSender;
    if (sender == null) throw StateError('no sender');
    final t = _micTrack;
    if (on) {
      t?.enabled = true;
      await sender.replaceTrack(t);
      return;
    }
    if (t != null && micSilenceBeforeOff > Duration.zero) {
      t.enabled = false;
      await Future<void>.delayed(micSilenceBeforeOff);
    }
    await sender.replaceTrack(null);
    t?.enabled = true;
  });

  /// See [_micGate]. The server keeps forwarding a muted microphone for 300 ms.
  static Duration micSilenceBeforeOff = const Duration(milliseconds: 120);

  /// Turns the microphone on or off for others. While the phone's sound is shared on
  /// Android it is mixed into the microphone's audio (karar 0050 §H), so the track stays
  /// on the sender and only the microphone's part is silenced natively.
  void _setMic() {
    final t = _micTrack;
    if (t == null) return;
    t.enabled = true;
    if (_phoneAudio) {
      app.mobile.screenAudioMic(transmitting);
      unawaited(_micGate.set(true));
    } else {
      unawaited(_micGate.set(transmitting));
    }
  }

  /// Voice mode or key changed: (re)start the watcher outside the app.
  Future<void> applyMode() async {
    await _global?.stop();
    _global = null;
    globalBackend = null;
    _pttHeld = false;
    if (active && ptt) {
      final k = _pttLogical;
      if (k != null) {
        final w = GlobalKeyWatcher(pttPress);
        globalBackend = await w.start(k, k.keyLabel);
        _global = w;
      }
    }
    _applyMic();
  }

  // ------------------------------------------------------------------ per-person volume

  /// Incoming audio by lower-case user ("audio" and "screenaudio" lines).
  final Map<String, List<MediaStreamTrack>> _audioBy = {};

  /// Web: a browser plays a remote audio track only through a media element; without one
  /// the packets arrived and nothing was heard (4.2.0 web app: silent calls and rooms,
  /// found with real Chrome, docs/MEDYA-TESTLERI.md). One hidden player per sender (its
  /// stream carries its microphone and screen sound), keyed like [_audioBy].
  ///
  /// Kept as futures, put in place before the player is ready: two tracks of one sender
  /// arriving together (microphone and screen sound in one offer) made two players before,
  /// the first one left playing the same stream a second time, at full volume, until the
  /// page closed.
  final Map<String, Future<RTCVideoRenderer>> _webAudio = {};

  Future<void> _playOnWeb(String user, RTCTrackEvent e) async {
    if (e.streams.isEmpty) return;
    final key = user.isNotEmpty ? user : e.streams.first.id.toLowerCase();
    final gen = _gen;
    final f = _webAudio[key] ??= () async {
      final r = RTCVideoRenderer();
      await r.initialize();
      return r;
    }();
    final r = await f;
    if (gen != _gen || !identical(_webAudio[key], f)) return; // left meanwhile (teardown disposes it)
    // Set again for every new track: the player takes the stream's audio tracks as they
    // are now (a screen's sound comes after the microphone).
    r.srcObject = e.streams.first;
  }

  void applyVolumes() {
    final acc = accountId ?? '';
    _webAudio.forEach((user, f) {
      final mute = deafened || app.userMutedLocally(acc, user);
      unawaited(f.then((r) => r.setVolume(mute ? 0 : app.userVolume(acc, user).clamp(0.0, 1.0))));
    });
    _audioBy.forEach((user, tracks) {
      final mute = deafened || held || app.userMutedLocally(acc, user);
      final vol = app.userVolume(acc, user);
      for (final t in tracks) {
        t.enabled = !mute;
        try {
          Helper.setVolume(vol, t);
        } catch (_) {}
      }
    });
  }

  void notifyListeners() {
    app.changed();
    app.voiceChanged();
  }

  /// The server dropped us from the room (kicked, left the channel, connection lost).
  void _onState(String account, String r, List<Map<String, dynamic>> parts) {
    if (inRoom(account, r) && status == 'connected') {
      final me = app.sessions[account]?.nick?.toLowerCase();
      if (me != null && !parts.any((p) => (p['user'] as String?)?.toLowerCase() == me)) {
        _teardown(sendLeave: false);
        room = null;
        accountId = null;
        status = 'idle';
      }
    }
    notifyListeners();
  }

  final AppState app;

  String? accountId;
  String? room;
  bool muted = false;
  bool deafened = false;
  bool cameraOn = false;
  bool screenOn = false;

  /// 'idle' | 'connecting' | 'connected' | 'failed'
  String status = 'idle';
  String? error;

  RTCPeerConnection? _pc;
  MediaStream? _mic;
  RTCRtpSender? _micSender;

  /// The call's connection and microphone sender, for the device tests
  /// (app/integration_test/android_call_e2e.dart, docs/SES-SORUNU-4-2-3.md).
  RTCPeerConnection? get debugPc => _pc;
  RTCRtpSender? get debugMicSender => _micSender;
  MediaStreamTrack? get debugMicTrack => _micTrack;
  MediaStream? _cam;
  MediaStream? _screen;
  RTCRtpSender? _camSender;
  RTCRtpSender? _screenSender;
  RTCRtpSender? _screenAudioSender;
  MediaStream? _screenAudio;

  /// Sharing the computer's sound along with the screen.
  bool screenAudioOn = false;

  /// Android: the phone's sound is mixed into the microphone's audio (karar 0050 §H).
  bool _phoneAudio = false;
  final List<MediaStreamTrack> _remoteAudio = [];

  /// What the server says each incoming line carries: mid -> {user, kind}.
  final Map<String, Map<String, dynamic>> _lines = {};

  /// Pictures by "user|kind" (lower-case user); ours too, for the preview.
  final Map<String, VideoFeed> feeds = {};

  // ---- which quality of each picture we want (simulcast, karar 0043; "off", karar 0053)
  final Map<String, String> _wantLayer = {};
  Timer? _layersTimer;
  String _sentLayers = '';

  /// The app is in the background (or its window hidden): no pictures are needed.
  bool _background = false;
  Timer? _backgroundTimer;

  /// Android: the camera was switched off because the app went to the background.
  bool _cameraPaused = false;

  /// A tile shows `key`'s picture `px` physical pixels high: ask the server for the
  /// matching quality (small tiles do not need the full picture).
  void reportShown(String key, String kind, double px) {
    final level = layerFor(kind, px);
    if (_wantLayer[key] == level) return;
    final wasOff = !_wantLayer.containsKey(key);
    _wantLayer[key] = level;
    _scheduleLayers(fast: wasOff);
  }

  /// The tile showing `key` went away (another window, scrolled off, closed).
  void reportHidden(String key) {
    if (_wantLayer.remove(key) != null) _scheduleLayers();
  }

  void _scheduleLayers({bool fast = false}) {
    if (_layersTimer?.isActive == true && !fast) return;
    _layersTimer?.cancel();
    _layersTimer = Timer(Duration(milliseconds: fast ? 60 : 600), _sendLayers);
  }

  /// Servers from 4.0 know the "off" level.
  bool get _offSupported {
    final v = app.sessions[accountId]?.serverInfo?['version'];
    return v is String && (int.tryParse(v.split('.').first) ?? 0) >= 4;
  }

  void _sendLayers() {
    if (accountId == null || room == null) return;
    final caps = layerCaps(
      remoteFeeds: [for (final e in feeds.entries) if (!e.value.local) e.key],
      wanted: _wantLayer,
      hidden: _background,
      offSupported: _offSupported,
    );
    final code = (caps.entries.map((e) => '${e.key}=${e.value}').toList()..sort()).join(',');
    if (code == _sentLayers) return;
    _sentLayers = code;
    app.mreq(accountId!, 'voice.layers', {'room': room, 'caps': caps});
  }

  /// The app went to the background (Android: the home screen, another app; desktop: the
  /// window hidden) or came back. In the background no picture is received; on Android the
  /// camera also goes off and the others are told (karar 0053 §B.4), and comes back on
  /// return. A short wait keeps a pulled-down notification shade from flipping things.
  void setBackground(bool bg) {
    _backgroundTimer?.cancel();
    if (!bg) {
      _applyBackground(false);
      return;
    }
    _backgroundTimer = Timer(const Duration(milliseconds: 1500), () => _applyBackground(true));
  }

  void _applyBackground(bool bg) {
    if (_background == bg) return;
    _background = bg;
    if (!active) return;
    _scheduleLayers(fast: true);
    if (!plat.isAndroid) return;
    if (bg && cameraOn) {
      _cameraPaused = true;
      unawaited(toggleCamera());
    } else if (!bg && _cameraPaused) {
      _cameraPaused = false;
      if (!cameraOn) unawaited(toggleCamera());
    }
  }

  bool get active => room != null;

  bool inRoom(String account, String r) => accountId == account && room?.toLowerCase() == r.toLowerCase();

  static String feedKey(String user, String kind) => '${user.toLowerCase()}|$kind';

  /// The other person, when the room is a one-to-one call.
  String? callPeer;

  bool get inCall => room?.startsWith('call:') ?? false;

  // ---- connection
  final SignalQueue _signal = SignalQueue();

  /// Each join gets a number; a join that is overtaken (left, joined elsewhere) stops.
  int _gen = 0;
  List<Map<String, dynamic>> _ice = const [];

  /// Our ICE candidates are sent to the server unless it says it does not need them
  /// (`trickle: false` in the `voice.join` reply). The server is ICE-lite: it learns our
  /// addresses from our connectivity checks, so the candidates are only a courtesy.
  static bool trickleCandidates = true;
  bool _trickle = true;

  /// Opus DTX is asked for by editing the server's SDP when it does not say so itself.
  static bool opusDtx = true;
  String _munge(String sdp) => opusDtx ? withOpusDtx(sdp) : sdp;

  /// The link is being repaired: shown as "Yeniden bağlanıyor…".
  bool reconnecting = false;
  bool _everConnected = false;

  /// The WebSocket of [accountId] is down (media may still flow).
  bool _linkDown = false;
  bool _recovering = false;
  RTCIceConnectionState? _iceState;
  Timer? _iceTimer, _giveUpTimer, _retryTimer, _netTimer;
  DateTime _lastKick = DateTime.fromMillisecondsSinceEpoch(0);

  // ---- a microphone opened early (the person pressed "answer")
  Future<MediaStream>? _warmMic;
  Timer? _warmTimer;

  Future<MediaStream> _openMic() async {
    await CommunityPrefs.instance.load();
    return navigator.mediaDevices.getUserMedia({'audio': CommunityPrefs.instance.micConstraints, 'video': false});
  }

  /// The person answered a call: the microphone opens while `call.accept` travels.
  void warmUp() {
    if (_warmMic != null || active) return;
    final f = _openMic();
    unawaited(f.then((_) {}, onError: (_) {}));
    _warmMic = f;
    _warmTimer = Timer(const Duration(seconds: 15), coolDown);
  }

  /// The early microphone is not needed after all.
  void coolDown() {
    final f = _takeWarmMic();
    unawaited(f?.then(_stopStream, onError: (_) {}));
  }

  Future<MediaStream>? _takeWarmMic() {
    final f = _warmMic;
    _warmMic = null;
    _warmTimer?.cancel();
    return f;
  }

  static Future<void> _stopStream(MediaStream? s) async {
    if (s == null) return;
    for (final t in s.getTracks()) {
      try {
        await t.stop();
      } catch (_) {}
    }
    try {
      await s.dispose();
    } catch (_) {}
  }

  /// Joins `r`. The server's answer, the microphone and (with `camera`, video calls) the
  /// camera are all started at once (karar 0053 §B.3). `quiet`: a caller connecting while
  /// the call still rings; a server before 4.0 refuses that, and then nothing is shown and
  /// the call joins once answered. Returns whether the room was joined.
  Future<bool> join(String account, String r, {String? callPeer, bool camera = false, bool quiet = false}) async {
    if (inRoom(account, r)) {
      if (camera && !cameraOn && _camSender != null) unawaited(toggleCamera());
      return true;
    }
    await leave();
    final gen = ++_gen;
    // An audio restart joins again within the same call: its history is kept.
    if (!_restartingAudio) diagLog.clear();
    _note('join $r${camera ? ' (camera)' : ''}${quiet ? ' (while ringing)' : ''}');
    accountId = account;
    room = r;
    this.callPeer = callPeer;
    status = 'connecting';
    error = null;
    muted = false;
    cameraOn = false;
    screenOn = false;
    reconnecting = false;
    _everConnected = false;
    _linkDown = false;
    notifyListeners();
    // Android: no connection before the microphone is allowed (AppState.micReady).
    if (app.isPhone && !await app.micReady(camera: camera)) {
      if (gen != _gen) return false;
      _note('join failed: no microphone permission');
      error = quiet ? null : l10n.voiceErrMic;
      status = quiet ? 'idle' : 'failed';
      room = null;
      accountId = null;
      if (quiet) this.callPeer = null;
      notifyListeners();
      return false;
    }
    if (gen != _gen) return false;
    final micF = _takeWarmMic() ?? _openMic();
    unawaited(micF.then((_) {}, onError: (_) {}));
    final camF = camera ? _openCameraStream().then<MediaStream?>((s) => s, onError: (_) => null) : null;
    try {
      final j = await app.mreq(account, 'voice.join', {'room': r, 'caps': const ['queue']});
      if (!j.ok) throw _Refused(j.message);
      if (gen != _gen) throw const SignalCancelled();
      _readJoin(j.r);
      final pc = await _createPc();
      if (gen != _gen) {
        await pc.close();
        throw const SignalCancelled();
      }
      _pc = pc;
      await _addLines(pc);
      // Stage listeners and people without the right to speak join muted.
      final mine = (j.r['participants'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>().where((p) => (p['user'] as String?)?.toLowerCase() == app.sessions[account]?.nick?.toLowerCase()).firstOrNull;
      if (mine?['muted'] == true) muted = true;
      // The offer goes out while the microphone may still be opening; its track is put on
      // the sender when it arrives.
      await _signal.run(() => _negotiate(pc));
      final mic = await micF;
      if (gen != _gen) {
        await _stopStream(mic);
        throw const SignalCancelled();
      }
      _mic = mic;
      _micGate.forget();
      _micHealth.reset();
      _audioWatch.reset(newCall: true);
      _setMic();
      // 4.2.2: Android's microphone mute is the whole phone's and outlives the app that set
      // it (another calling app, a phone call, our own earlier call). A muted system
      // microphone records zeros: the other side hears nothing and nothing says why.
      if (plat.isAndroid) unawaited(app.mobile.audioUnmute());
      await applyMode();
      unawaited(_startRoute());
      final cam = await camF;
      if (cam != null) {
        if (gen == _gen) {
          await _useCamera(cam);
        } else {
          await _stopStream(cam);
        }
      }
      return gen == _gen;
    } catch (e) {
      unawaited(micF.then((m) => identical(m, _mic) ? null : _stopStream(m), onError: (_) {}));
      unawaited(camF?.then((c) => identical(c, _cam) ? null : _stopStream(c)));
      if (gen != _gen || e is SignalCancelled) return false;
      final msg = e is _Refused ? e.message : '$e';
      _note('join failed: $msg');
      error = quiet
          ? null
          : msg.contains('NotFound') || msg.contains('getUserMedia') || msg.contains('Unable to getUserMedia') || msg.contains('Permission')
              ? l10n.voiceErrMic
              : msg;
      status = quiet ? 'idle' : 'failed';
      notifyListeners();
      // A caller connecting while it rings (`quiet`) does not say it left: on a 4.0 server
      // leaving a call's room while it rings cancels the call, and answered, ends it
      // (4.0.0 apps did, so a slow or failed early connection hung up the call; karar
      // 0054). The call joins again once it is answered; the new join replaces the place.
      await _teardown(sendLeave: !quiet);
      room = null;
      accountId = null;
      if (quiet) this.callPeer = null;
      notifyListeners();
      return false;
    }
  }

  void _readJoin(Map<String, dynamic> r) {
    final ice = r['ice_servers'];
    if (ice is List) _ice = ice.cast<Map<String, dynamic>>();
    _trickle = trickleCandidates && r['trickle'] != false;
  }

  Future<RTCPeerConnection> _createPc() async {
    final pc = await createPeerConnection({
      'iceServers': _ice,
      'sdpSemantics': 'unified-plan',
      // Keep gathering, so a new network (Wi-Fi ↔ mobile) is found without a new call.
      'continualGatheringPolicy': 'gather_continually',
    });
    pc.onIceCandidate = (c) {
      final cand = c.candidate;
      if (_trickle && cand != null && cand.isNotEmpty && accountId != null && room != null && identical(pc, _pc)) {
        app.mreq(accountId!, 'voice.candidate', {'room': room, 'candidate': cand});
      }
    };
    pc.onConnectionState = (s) => _onPcState(pc, s);
    pc.onIceConnectionState = (s) => _onIceState(pc, s);
    pc.onIceGatheringState = (s) {
      if (identical(pc, _pc)) _note('gathering ${_enumName(s)}');
    };
    pc.onSignalingState = (s) {
      if (identical(pc, _pc)) _note('signaling ${_enumName(s)}');
    };
    pc.onTrack = _onTrack;
    return pc;
  }

  /// Our lines: microphone, camera, screen, screen sound (the server tells them apart by
  /// this order). None carries a track yet.
  Future<void> _addLines(RTCPeerConnection pc) async {
    final mic = await pc.addTransceiver(
      kind: RTCRtpMediaType.RTCRtpMediaTypeAudio,
      init: RTCRtpTransceiverInit(direction: TransceiverDirection.SendOnly),
    );
    _micSender = mic.sender;
    // Simulcast (karar 0043): the camera in three qualities, the screen in two; the
    // server forwards to each viewer the one that fits their link.
    Future<RTCRtpTransceiver> video(List<RTCRtpEncoding> Function() layers) async {
      if (simulcast) {
        try {
          return await pc.addTransceiver(
            kind: RTCRtpMediaType.RTCRtpMediaTypeVideo,
            init: RTCRtpTransceiverInit(direction: TransceiverDirection.SendOnly, sendEncodings: layers()),
          );
        } catch (_) {
          _simulcastFailed = true;
        }
      }
      return pc.addTransceiver(
        kind: RTCRtpMediaType.RTCRtpMediaTypeVideo,
        init: RTCRtpTransceiverInit(direction: TransceiverDirection.SendOnly),
      );
    }

    final cam = await video(_camLayers);
    final scr = await video(_screenLayers);
    final scrAudio = await pc.addTransceiver(
      kind: RTCRtpMediaType.RTCRtpMediaTypeAudio,
      init: RTCRtpTransceiverInit(direction: TransceiverDirection.SendOnly),
    );
    _camSender = cam.sender;
    _screenSender = scr.sender;
    _screenAudioSender = scrAudio.sender;
  }

  /// One offer/answer round started by us: the first one, or an ICE restart (`restart`)
  /// after the network changed or the link came back. Always run through [_signal].
  Future<void> _negotiate(RTCPeerConnection pc, {bool restart = false}) async {
    final acc = accountId, r = room;
    if (!identical(pc, _pc) || acc == null || r == null) return;
    if (restart) await pc.restartIce();
    // The first offer has only our send lines; a later one keeps the server's receive
    // lines as they are.
    final offer = await pc.createOffer(restart ? <String, dynamic>{} : {'offerToReceiveAudio': false});
    await pc.setLocalDescription(offer);
    _noteLocal('offer', offer.sdp);
    _note('offer sent${restart ? ' (ICE restart)' : ''}: ${sdpSummary(offer.sdp ?? '')}');
    // Tell the server which line is which, so others know a camera from a screen.
    // By order (microphone, camera, screen, screen sound): in the browser a sender
    // without a track has no id yet, so ids cannot tell these lines apart.
    const byOrder = ['audio', 'camera', 'screen', 'screenaudio'];
    final labels = <String, String>{};
    final all = await pc.getTransceivers();
    for (var i = 0; i < all.length && i < byOrder.length; i++) {
      final mid = all[i].mid;
      if (mid.isEmpty) continue;
      labels[mid] = byOrder[i];
      if (i == 0) _micMid = mid;
    }
    final a = await app.mreq(acc, 'voice.offer', {'room': r, 'sdp': offer.sdp, 'tracks': labels});
    if (!a.ok) {
      _note('offer refused: ${a.message}');
      // Back to "stable", so a server offer can still be applied.
      try {
        await pc.setLocalDescription(RTCSessionDescription('', 'rollback'));
      } catch (_) {}
      throw _Refused(a.message);
    }
    if (!identical(pc, _pc)) return;
    final answer = _munge(a.r['sdp'] as String);
    _noteRemote('answer', answer);
    _note('answer received: ${sdpSummary(answer)}');
    try {
      await pc.setRemoteDescription(RTCSessionDescription(answer, 'answer'));
    } catch (e) {
      _note('answer not applied: $e');
      rethrow;
    }
  }

  void _onPcState(RTCPeerConnection pc, RTCPeerConnectionState s) {
    if (!identical(pc, _pc)) return;
    _note('connection ${_enumName(s)}');
    if (s == RTCPeerConnectionState.RTCPeerConnectionStateConnected) {
      status = 'connected';
      error = null;
      if (!_everConnected) {
        _everConnected = true;
        _startQuality();
      }
      _repaired();
    } else if (s == RTCPeerConnectionState.RTCPeerConnectionStateFailed) {
      if (_everConnected) {
        unawaited(_recover());
      } else {
        status = 'failed';
        error = l10n.voiceErrConnect;
      }
    }
    notifyListeners();
  }

  void _onIceState(RTCPeerConnection pc, RTCIceConnectionState s) {
    if (!identical(pc, _pc)) return;
    _iceState = s;
    _note('ice ${_enumName(s)}');
    // 4.2.3: statistics start with ICE, not only once the whole connection is up, so a
    // connection whose encryption (DTLS) never comes up is told apart (LinkHealth 'dtls').
    if (_mediaOk && _qualityTimer == null) _startQuality();
    if (!_everConnected) return;
    switch (s) {
      case RTCIceConnectionState.RTCIceConnectionStateDisconnected:
        // Often back by itself within a second or two; after 3 s it is repaired.
        _iceTimer ??= Timer(const Duration(seconds: 3), () {
          _iceTimer = null;
          if (_iceState == RTCIceConnectionState.RTCIceConnectionStateDisconnected) unawaited(_recover());
        });
      case RTCIceConnectionState.RTCIceConnectionStateFailed:
        unawaited(_recover());
      case RTCIceConnectionState.RTCIceConnectionStateConnected:
      case RTCIceConnectionState.RTCIceConnectionStateCompleted:
        _iceTimer?.cancel();
        _iceTimer = null;
        _repaired();
      default:
        break;
    }
  }

  bool get _mediaOk =>
      _iceState == RTCIceConnectionState.RTCIceConnectionStateConnected || _iceState == RTCIceConnectionState.RTCIceConnectionStateCompleted;

  void _setReconnecting(bool on) {
    if (reconnecting == on) return;
    reconnecting = on;
    _giveUpTimer?.cancel();
    _giveUpTimer = null;
    if (on) {
      // The server keeps us 30 s (karar 0053); a little longer here, then it is over.
      _giveUpTimer = Timer(const Duration(seconds: 40), () => unawaited(_lost()));
    } else {
      _retryTimer?.cancel();
    }
    notifyListeners();
  }

  /// Media flows and the server link is up: the repair is done.
  void _repaired() {
    if (reconnecting && !_linkDown && _mediaOk) _setReconnecting(false);
  }

  /// Repairs the media path: first checks the server link (after a network change it may
  /// hang without noticing), then restarts ICE with a new offer.
  Future<void> _recover() async {
    final pc = _pc, acc = accountId;
    if (pc == null || acc == null || !active) return;
    _setReconnecting(true);
    if (_recovering) return;
    _recovering = true;
    _note('repairing the connection${_linkDown ? ' (server link down)' : ''}');
    try {
      if (_linkDown) {
        _kick();
        return; // `ready` resumes the room (onReady)
      }
      final ping = await app.mreq(acc, 'ping', const {}, const Duration(seconds: 4));
      if (!identical(pc, _pc)) return;
      if (!ping.ok) {
        _linkDown = true;
        _kick(now: true);
        return;
      }
      await _signal.run(() => _negotiate(pc, restart: true));
    } catch (_) {
      _retryTimer?.cancel();
      _retryTimer = Timer(const Duration(seconds: 3), () {
        if (reconnecting && identical(pc, _pc)) unawaited(_recover());
      });
    } finally {
      _recovering = false;
    }
  }

  /// The core waits longer and longer between connection attempts; during a call that
  /// is too slow, so it is told to try again now (at most every 3 s).
  void _kick({bool now = false}) {
    final acc = accountId;
    if (acc == null) return;
    final t = DateTime.now();
    if (t.difference(_lastKick) < const Duration(seconds: 3)) return;
    _lastKick = t;
    Future<void>.delayed(Duration(milliseconds: now ? 0 : 500), () {
      final st = app.sessions[acc]?.state;
      if (accountId == acc && _linkDown && st != ConnState.connecting && st != ConnState.connected) app.reconnectNow(acc);
    });
  }

  /// The WebSocket of an account went down or came back (from the core's status).
  void linkChanged(String account, ConnState st) {
    if (account != accountId || !active) return;
    final down = st != ConnState.connected;
    if (down) {
      _linkDown = true;
      _setReconnecting(true);
      if (st == ConnState.reconnecting) _kick();
    }
    // Back up: `ready` follows and [onReady] resumes the room.
  }

  /// The phone's network changed (Android): repair right away instead of waiting for the
  /// old path to time out.
  void networkChanged() {
    if (!active || !_everConnected) return;
    _netTimer?.cancel();
    _netTimer = Timer(const Duration(milliseconds: 800), () => unawaited(_recover()));
  }

  /// `ready` arrived. If it is our account and we are in a room, the WebSocket came back:
  /// resume the room with `voice.resume` and a fresh ICE (karar 0053 §B.2). If the server
  /// still holds this session in a room we no longer have (the app was restarted), leave it
  /// now so others do not see us for another 30 s.
  Future<void> onReady(String account, Object? voiceActive) async {
    final va = voiceActive is Map ? voiceActive : null;
    final vaRoom = va?['room'] as String?;
    if (account != accountId || !active) {
      if (vaRoom != null && accountId == null) app.mreq(account, 'voice.leave', {'room': vaRoom});
      return;
    }
    _linkDown = false;
    final pc = _pc;
    if (pc == null || !_everConnected) return; // still joining: it reports its own errors
    final r = await app.mreq(account, 'voice.resume', {'room': room, 'caps': const ['queue']});
    if (!identical(pc, _pc)) return;
    _note(r.ok ? 'voice.resume ok' : 'voice.resume failed: ${r.code}');
    if (r.ok) {
      _readJoin(r.r);
      try {
        await _signal.run(() => _negotiate(pc, restart: true));
      } catch (_) {
        unawaited(_recover());
      }
      _repaired();
      return;
    }
    // Too late (over 30 s) or a server before 4.0, which ends the stay when the
    // connection drops: a call is over; a room is joined again.
    if (inCall) {
      await _lost();
      return;
    }
    final acc = accountId!, rm = room!, cam = cameraOn, peer = callPeer;
    await _teardown(sendLeave: false);
    room = null;
    accountId = null;
    status = 'idle';
    await join(acc, rm, callPeer: peer, camera: cam);
  }

  /// Could not be repaired in time.
  Future<void> _lost() async {
    if (!active) return;
    final wasCall = inCall;
    await drop();
    error = l10n.voiceErrDropped;
    if (wasCall) app.callLost();
    notifyListeners();
  }

  Future<void> _onTrack(RTCTrackEvent e) async {
    final track = e.track;
    if (track.kind == 'audio') {
      _remoteAudio.add(track);
      final info = _lines[e.transceiver?.mid ?? ''];
      final user = ((info?['user'] as String?) ?? (e.streams.isNotEmpty ? e.streams.first.id : '')).toLowerCase();
      if (user.isNotEmpty) (_audioBy[user] ??= []).add(track);
      track.enabled = !deafened && !held;
      if (plat.isWeb) await _playOnWeb(user, e);
      applyVolumes();
      // flutter_webrtc (re)activates its audio routing when the first sound arrives and then
      // picks its own default output (the loudspeaker); the output chosen for this call wins.
      if (plat.isAndroid && audioRoute.isNotEmpty) {
        final r = audioRoute;
        Timer(const Duration(milliseconds: 300), () {
          if (active && audioRoute == r) unawaited(_applyRoute(r));
        });
      }
      return;
    }
    // Video: whose, and camera or screen? From the server's map, or from the msid
    // ("user" stream, "user-kind" track) if the map is late.
    final mid = e.transceiver?.mid ?? '';
    var info = _lines[mid];
    final streamId = e.streams.isNotEmpty ? e.streams.first.id : '';
    final user = (info?['user'] as String?) ?? streamId;
    final kind = (info?['kind'] as String?) ?? ((track.id ?? '').endsWith('-screen') ? 'screen' : 'camera');
    if (user.isEmpty) return;
    final key = feedKey(user, kind);
    final old = feeds.remove(key);
    if (old != null) {
      old.renderer.srcObject = null;
      await old.renderer.dispose();
    }
    final r = RTCVideoRenderer();
    await r.initialize();
    // Always a stream of its own with just this track: the sender's stream holds their
    // camera and their screen, and a <video> plays only its first video track — a viewer
    // of a screen shared with the camera off saw a black box (karar 0042).
    final stream = await createLocalMediaStream('in-$key-${DateTime.now().microsecondsSinceEpoch}');
    await stream.addTrack(track);
    r.srcObject = stream;
    feeds[key] = VideoFeed(user: user, kind: kind, renderer: r);
    info = null;
    // Off until a tile shows it.
    _scheduleLayers();
    notifyListeners();
  }

  /// The server renegotiates (someone started or stopped sending). Queued behind any
  /// offer of ours that still waits for its answer.
  void _onServerOffer(String account, Map<String, dynamic> d) {
    if (account != accountId || (d['room'] as String?)?.toLowerCase() != room?.toLowerCase()) return;
    _signal.run(() async {
      final pc = _pc;
      if (pc == null || account != accountId) return;
      final tracks = d['tracks'];
      if (tracks is Map) {
        tracks.forEach((k, v) {
          if (v is Map) _lines['$k'] = v.cast<String, dynamic>();
        });
      }
      final offer = _munge(d['sdp'] as String);
      _noteRemote('offer', offer);
      _note('server offer received: ${sdpSummary(offer)}');
      await pc.setRemoteDescription(RTCSessionDescription(offer, 'offer'));
      final answer = await pc.createAnswer();
      await pc.setLocalDescription(answer);
      _noteLocal('answer', answer.sdp);
      _note('answer sent: ${sdpSummary(answer.sdp ?? '')}');
      final sent = await app.mreq(account, 'voice.answer', {'room': room, 'sdp': answer.sdp});
      if (!sent.ok) _note('voice.answer refused: ${sent.code}');
    }).catchError((Object e) {
      if (e is! SignalCancelled) _note('server offer failed: $e');
    });
  }

  /// Ayarlar → Ses changed noise suppression or echo cancellation during a call: a new
  /// microphone track with the new processing replaces the old one (karar 0048).
  Future<String?> applyAudioProcessing() async {
    final sender = _micSender;
    if (sender == null || _mic == null) return null;
    try {
      final s = await navigator.mediaDevices.getUserMedia({'audio': CommunityPrefs.instance.micConstraints, 'video': false});
      final t = s.getAudioTracks().firstOrNull;
      if (t == null) return l10n.voiceErrMicOpen;
      final old = _mic;
      _mic = s;
      _micGate.forget();
      _setMic();
      await _micGate.set(_micGate.wanted);
      await _stopStream(old);
      notifyListeners();
      return null;
    } catch (e) {
      return l10n.voiceErrMicSetting('$e');
    }
  }

  Future<void> toggleMute() async {
    // Android: opening the microphone without its permission (taken back in the settings, or
    // given for that one time only) asks for it again; what cannot be heard does not show as
    // open. The audio device starts afresh then: without the permission it went silent.
    if (muted && app.isPhone && !_restartingAudio && !await app.mobile.micGranted()) {
      if (!await app.micReady() || !active) return;
      muted = false;
      return _restartAudio('microphone allowed again');
    }
    muted = !muted;
    _setMic();
    if (accountId != null && room != null) app.mreq(accountId!, 'voice.mute', {'room': room, 'muted': muted});
    notifyListeners();
  }

  void toggleDeafen() {
    deafened = !deafened;
    for (final t in _remoteAudio) {
      t.enabled = !deafened;
    }
    applyVolumes();
    if (deafened && !muted) toggleMute();
    notifyListeners();
  }

  // ------------------------------------------------------------------ camera and screen

  String get _me => app.sessions[accountId]?.nick ?? 'ben';

  /// Simulcast everywhere since 4.0 (karar 0053 §B.4): flutter_webrtc 1.8 on Android
  /// wraps the hardware VP8 encoder in a simulcast adapter with a software fallback.
  /// [androidSimulcast] switches it off for phones if real devices show trouble; then the
  /// camera is capped at 960×540 / 800 kbit/s (viewers still get it, in one quality).
  static const androidSimulcast = true;
  static bool get simulcastWanted => !plat.isAndroid || androidSimulcast;

  /// This connection could not set up simulcast lines (fell back to one quality).
  bool _simulcastFailed = false;
  bool get simulcast => simulcastWanted && !_simulcastFailed;

  static List<RTCRtpEncoding> _camLayers() => [
        RTCRtpEncoding(rid: 'l', active: true, scaleResolutionDownBy: 4, maxBitrate: 150000),
        RTCRtpEncoding(rid: 'm', active: true, scaleResolutionDownBy: 2, maxBitrate: 450000),
        RTCRtpEncoding(rid: 'h', active: true, scaleResolutionDownBy: 1, maxBitrate: 1200000),
      ];

  static List<RTCRtpEncoding> _screenLayers() => [
        RTCRtpEncoding(rid: 'l', active: true, scaleResolutionDownBy: 2, maxBitrate: 500000, maxFramerate: 8),
        RTCRtpEncoding(rid: 'h', active: true, scaleResolutionDownBy: 1, maxBitrate: 2000000),
      ];

  Future<void> _setBitrate(RTCRtpSender sender, int bps, {double? scaleDown, bool sharp = false, bool smooth = false, int? maxFps}) async {
    try {
      final p = sender.parameters;
      // Screens: keep text readable and let the frame rate drop instead; video keeps its
      // frame rate and lets the picture get a little softer (karar 0042).
      if (sharp) p.degradationPreference = RTCDegradationPreference.MAINTAIN_RESOLUTION;
      if (smooth) p.degradationPreference = RTCDegradationPreference.MAINTAIN_FRAMERATE;
      final enc = p.encodings;
      if (enc == null || enc.isEmpty) {
        p.encodings = [RTCRtpEncoding(maxBitrate: bps, scaleResolutionDownBy: scaleDown, maxFramerate: maxFps)];
      } else if (enc.length > 1) {
        // Simulcast: the top layer gets these settings; the lower ones keep their share
        // and their scale relative to it.
        final base = scaleDown ?? 1.0;
        for (final e in enc) {
          final top = e.rid == 'h';
          final rel = switch (e.rid) { 'l' => enc.length == 2 ? 2.0 : 4.0, 'm' => 2.0, _ => 1.0 };
          e.scaleResolutionDownBy = base * rel;
          if (top) e.maxBitrate = bps;
          if (maxFps != null) e.maxFramerate = top ? maxFps : (e.rid == 'l' && enc.length == 2 ? (maxFps / 2).ceil().clamp(5, 15) : maxFps);
        }
      } else {
        enc[0].maxBitrate = bps;
        if (scaleDown != null) enc[0].scaleResolutionDownBy = scaleDown;
        if (maxFps != null) enc[0].maxFramerate = maxFps;
      }
      await sender.setParameters(p);
    } catch (_) {
      // Not every platform lets us cap the bitrate; the default still works.
    }
  }

  Future<void> _showLocal(String kind, MediaStream? stream) async {
    final key = feedKey(_me, kind);
    final old = feeds.remove(key);
    if (old != null) {
      old.renderer.srcObject = null;
      await old.renderer.dispose();
    }
    if (stream == null) return;
    final r = RTCVideoRenderer();
    await r.initialize();
    r.srcObject = stream;
    feeds[key] = VideoFeed(user: _me, kind: kind, renderer: r, local: true);
  }

  void _media() {
    if (accountId != null && room != null) {
      app.mreq(accountId!, 'voice.media', {'room': room, 'camera': cameraOn, 'screen': screenOn});
    }
  }

  /// Without simulcast (see [simulcast]) a phone's camera is sent smaller, since every
  /// viewer gets the one quality.
  Map<String, dynamic> get _cameraConstraints => {
        'audio': false,
        'video': simulcastWanted
            ? {
                'width': {'ideal': 1280},
                'height': {'ideal': 720},
                'frameRate': {'ideal': 24},
              }
            : {
                'width': {'ideal': 960},
                'height': {'ideal': 540},
                'frameRate': {'ideal': 24},
              },
      };

  Future<MediaStream> _openCameraStream() => navigator.mediaDevices.getUserMedia(_cameraConstraints);

  /// Puts an opened camera on its line (no renegotiation; works before the connection is
  /// up, so a video call's camera opens alongside its microphone).
  Future<void> _useCamera(MediaStream s) async {
    final sender = _camSender;
    final track = s.getVideoTracks().firstOrNull;
    if (sender == null || track == null) {
      await _stopStream(s);
      throw StateError(l10n.voiceErrNoCamera);
    }
    final old = _cam;
    _cam = s;
    await sender.replaceTrack(track);
    if (old != null && !identical(old, s)) await _stopStream(old);
    await _setBitrate(sender, simulcast ? 1200000 : 800000);
    cameraOn = true;
    await _showLocal('camera', s);
    _media();
    // A picture means the phone is held in front, not at the ear (like WhatsApp).
    if (plat.isAndroid && audioRoute == routeEarpiece) {
      _speakerDefault = true;
      await _applyRoute(routeSpeaker);
    }
    _updateProximity();
    notifyListeners();
  }

  /// Turns the camera on or off. Returns an error message, or null.
  Future<String?> toggleCamera() async {
    final sender = _camSender;
    if (sender == null) return l10n.voiceErrJoinFirst;
    if (cameraOn) {
      _cameraPaused = false;
      await sender.replaceTrack(null);
      await _stopStream(_cam);
      _cam = null;
      cameraOn = false;
      await _showLocal('camera', null);
      _media();
      _updateProximity();
      notifyListeners();
      return null;
    }
    try {
      await _useCamera(await _openCameraStream());
      return null;
    } catch (e) {
      return plat.isAndroid
          ? l10n.voiceErrCamera
          : l10n.voiceErrCameraDesktop;
    }
  }

  // ------------------------------------------------------------------ Android audio route

  /// Where call audio plays on Android: 'earpiece', 'speaker', 'bluetooth',
  /// 'wired-headset' (empty elsewhere). Audio-only calls start on the earpiece, video
  /// calls and rooms on the loudspeaker; a headset takes over when it connects.
  String audioRoute = '';
  List<String> audioRoutes = const [];
  bool _speakerDefault = true;
  bool _proximityOn = false;
  static bool _askedBluetooth = false;

  Future<void> _startRoute() async {
    if (!plat.isAndroid || !active) return;
    _speakerDefault = !(inCall && !(app.call?.video ?? false) && !cameraOn);
    // Android 12+ lists Bluetooth headsets only with the "nearby devices" permission.
    if (!_askedBluetooth && app.mobile.androidSdk >= 31) {
      _askedBluetooth = true;
      if (await app.mobile.askBluetooth()) {
        // The list fills in a moment later; ondevicechange brings it.
      }
    }
    navigator.mediaDevices.ondevicechange = (_) => unawaited(_refreshRoutes());
    await _refreshRoutes(initial: true);
  }

  Future<void> _refreshRoutes({bool initial = false}) async {
    if (!plat.isAndroid || !active) return;
    List<String> list;
    try {
      list = {
        for (final d in await navigator.mediaDevices.enumerateDevices())
          if (d.kind == 'audiooutput' && d.deviceId.isNotEmpty) d.deviceId,
      }.toList();
    } catch (_) {
      return;
    }
    final next = pickRoute(available: list, before: initial ? const [] : audioRoutes, current: initial ? '' : audioRoute, speaker: _speakerDefault);
    audioRoutes = list;
    if (initial || next != audioRoute) await _applyRoute(next);
    notifyListeners();
  }

  Future<void> _applyRoute(String r, {bool fromSystem = false}) async {
    audioRoute = r;
    try {
      if (r == routeSpeaker) {
        await Helper.setSpeakerphoneOn(true);
      } else if (r == routeEarpiece) {
        await Helper.setSpeakerphoneOn(false);
        await Helper.selectAudioOutput(routeEarpiece);
      } else {
        await Helper.selectAudioOutput(r);
      }
    } catch (_) {}
    // 4.2.2: a call known to Android's call system (Telecom) is routed there too, so the
    // system and the app agree on where the sound goes (docs/ANDROID-ARAMA.md).
    if (inCall && !fromSystem) unawaited(app.mobile.telecomRoute(r));
    _updateProximity();
  }

  /// Android's call system moved the call's sound (a Bluetooth headset or car connected,
  /// the person picked an output in the system's own call controls).
  void systemRouteChanged(String r) {
    if (!plat.isAndroid || !active || r.isEmpty || r == audioRoute) return;
    if (audioRoutes.isNotEmpty && !audioRoutes.contains(r)) return;
    unawaited(_applyRoute(r, fromSystem: true).then((_) => notifyListeners()));
  }

  /// The person picked an output in the call screen.
  Future<void> selectAudioRoute(String r) async {
    if (r == routeSpeaker || r == routeEarpiece) _speakerDefault = r == routeSpeaker;
    await _applyRoute(r);
    notifyListeners();
  }

  /// Earpiece audio calls: the screen goes dark near the ear (proximity sensor).
  void _updateProximity() {
    final on = plat.isAndroid && active && inCall && audioRoute == routeEarpiece && !cameraOn && !screenOn;
    if (on == _proximityOn) return;
    _proximityOn = on;
    unawaited(app.mobile.proximity(on));
  }

  /// Wayland desktop (Ubuntu's default). The WebRTC library captures there only through
  /// the desktop's own sharing dialog (xdg-desktop-portal + PipeWire), and asking it for
  /// a window list crashes it, so on Wayland we never ask for windows.
  static bool get wayland {
    final env = plat.env;
    return (env['XDG_SESSION_TYPE'] ?? '').toLowerCase() == 'wayland' && (env['WAYLAND_DISPLAY'] ?? '').isNotEmpty;
  }

  /// Screens and windows that can be shared, with thumbnails (X11 only).
  Future<List<DesktopCapturerSource>> screenSources() async {
    try {
      return await desktopCapturer.getSources(
        types: wayland ? [SourceType.Screen] : [SourceType.Screen, SourceType.Window],
        thumbnailSize: ThumbnailSize(320, 180),
      );
    } catch (_) {
      return const [];
    }
  }

  /// Wayland: the desktop asks the user what to share; we just start.
  Future<String?> shareViaDesktop({bool withAudio = false}) async {
    final list = await screenSources();
    if (list.isEmpty) return l10n.voiceErrPortal;
    return shareScreen(list.first, withAudio: withAudio);
  }

  /// The computer's own sound as a microphone-like source: PulseAudio/PipeWire "Monitor of …".
  Future<String?> _monitorDevice() async {
    try {
      final devs = await navigator.mediaDevices.enumerateDevices();
      for (final d in devs) {
        if (d.kind == 'audioinput' && isLoopbackInput(d.label)) return d.deviceId;
      }
    } catch (_) {}
    return null;
  }

  Future<bool> get canShareAudio async => await _monitorDevice() != null;

  /// Shares (or stops sharing) the computer's sound. Returns an error message, or null.
  Future<String?> setScreenAudio(bool on) async {
    final sender = _screenAudioSender;
    if (sender == null) return l10n.voiceErrJoinFirst;
    if (!on) {
      await sender.replaceTrack(null);
      for (final t in _screenAudio?.getTracks() ?? const <MediaStreamTrack>[]) {
        await t.stop();
      }
      await _screenAudio?.dispose();
      _screenAudio = null;
      screenAudioOn = false;
      notifyListeners();
      return null;
    }
    final id = await _monitorDevice();
    if (id == null) return plat.isWindows ? l10n.voiceErrNoStereoMix : l10n.voiceErrNoMonitor;
    try {
      final s = await navigator.mediaDevices.getUserMedia({
        'audio': {
          'deviceId': {'exact': id},
          'echoCancellation': false,
          'noiseSuppression': false,
          'autoGainControl': false,
        },
        'video': false,
      });
      final t = s.getAudioTracks().firstOrNull;
      if (t == null) throw l10n.voiceErrNoAudio;
      _screenAudio = s;
      await sender.replaceTrack(t);
      screenAudioOn = true;
      notifyListeners();
      return null;
    } catch (e) {
      return l10n.voiceErrPcAudio('$e');
    }
  }

  /// How a shared screen is sent, like Google Meet (karar 0042):
  /// "detail" — text and documents: up to 1080p kept sharp, 5–15 frames a second;
  /// "motion" — video and games: 30 frames a second, up to 720p.
  String screenMode = 'detail';

  /// Capture limits: Meet never sends more than 1080p; bigger screens are scaled.
  Map<String, dynamic> get _screenCapture => {
        'width': {'max': 1920},
        'height': {'max': 1080},
        'frameRate': {'ideal': screenMode == 'motion' ? 30 : 15, 'max': 30},
      };

  Future<void> _applyScreenMode() async {
    final sender = _screenSender;
    final track = _screen?.getVideoTracks().firstOrNull;
    if (sender == null || track == null) return;
    plat.setContentHint(track, screenMode == 'motion' ? 'motion' : 'detail');
    // Keep the height within the mode's limit (screens may still arrive larger).
    double? scale;
    try {
      final h = (track.getSettings()['height'] as num?)?.toDouble();
      final limit = screenMode == 'motion' ? 720.0 : 1080.0;
      if (h != null && h > limit) scale = h / limit;
    } catch (_) {}
    if (screenMode == 'motion') {
      await _setBitrate(sender, 3500000, smooth: true, maxFps: 30, scaleDown: scale ?? 1.0);
    } else {
      await _setBitrate(sender, 2000000, sharp: true, maxFps: 15, scaleDown: scale ?? 1.0);
    }
  }

  /// Switches a running share between sharp text and smooth video.
  Future<void> setScreenMode(String mode) async {
    if (mode == screenMode) return;
    screenMode = mode;
    await _applyScreenMode();
    notifyListeners();
  }

  /// Browser: its own picker chooses a screen, window or tab, and whether to send sound.
  Future<String?> shareWeb() async {
    final sender = _screenSender;
    if (sender == null || status != 'connected') return l10n.voiceErrJoinFirst;
    try {
      final s = await navigator.mediaDevices.getDisplayMedia({
        'video': _screenCapture,
        // The tab's or the system's sound as it is: no processing meant for voices.
        'audio': {'echoCancellation': false, 'noiseSuppression': false, 'autoGainControl': false, 'suppressLocalAudioPlayback': false},
        'systemAudio': 'include',
      });
      final track = s.getVideoTracks().firstOrNull;
      if (track == null) throw l10n.voiceErrNoScreen;
      track.onEnded = () => shareScreen(null);
      _screen = s;
      plat.setContentHint(track, screenMode == 'motion' ? 'motion' : 'detail');
      await sender.replaceTrack(track);
      await _applyScreenMode();
      final audio = s.getAudioTracks().firstOrNull;
      if (audio != null && _screenAudioSender != null) {
        await _screenAudioSender!.replaceTrack(audio);
        screenAudioOn = true;
      }
      screenOn = true;
      await _showLocal('screen', s);
      _media();
      notifyListeners();
      return null;
    } catch (e) {
      return l10n.voiceErrScreen('$e');
    }
  }

  /// Android 10+ can send the phone's sound with the screen.
  bool get phoneAudioPossible => plat.isAndroid && app.mobile.androidSdk >= 29;

  /// Android: the system asks what to share (MediaProjection); `withAudio` adds the
  /// phone's sound (karar 0050 §H). Returns an error message, or null (also when the
  /// person said no in the system's dialog).
  Future<String?> shareAndroid({bool withAudio = false}) async {
    final sender = _screenSender;
    if (sender == null || status != 'connected') return l10n.voiceErrJoinFirst;
    try {
      // Consent first, then the "mediaProjection" service, then the capture: the order
      // Android 14 insists on.
      if (!await Helper.requestCapturePermission()) return null;
      await app.screenService(true);
      final s = await navigator.mediaDevices.getDisplayMedia({
        'video': {
          'mandatory': {'frameRate': screenMode == 'motion' ? 30.0 : 15.0, 'maxWidth': 1920, 'maxHeight': 1080},
        },
        'audio': false,
      });
      final track = s.getVideoTracks().firstOrNull;
      if (track == null) throw l10n.voiceErrNoScreen;
      track.onEnded = () => shareScreen(null);
      _screen = s;
      await sender.replaceTrack(track);
      await _applyScreenMode();
      screenOn = true;
      _updateProximity();
      await _showLocal('screen', s);
      _media();
      notifyListeners();
      if (withAudio) return await _startPhoneAudio();
      return null;
    } catch (e) {
      await app.screenService(false);
      return l10n.voiceErrScreen('$e');
    }
  }

  Future<String?> _startPhoneAudio() async {
    // The microphone's part of the mix is set before the track is turned on below, so a
    // muted microphone is not heard for a moment.
    await app.mobile.screenAudioMic(transmitting);
    final err = await app.mobile.screenAudio(true);
    if (err != null) {
      return switch (err) {
        'api' => l10n.voiceErrPhoneAudioApi,
        'permission' => l10n.voiceErrPhoneAudioPerm,
        _ => l10n.voiceErrPhoneAudio,
      };
    }
    _phoneAudio = true;
    screenAudioOn = true;
    _setMic();
    notifyListeners();
    return null;
  }

  Future<void> _stopPhoneAudio() async {
    if (!_phoneAudio) return;
    await app.mobile.screenAudio(false);
    _phoneAudio = false;
    screenAudioOn = false;
    _setMic();
  }

  /// Starts sharing `source`, or stops sharing when `source` is null.
  Future<String?> shareScreen(DesktopCapturerSource? source, {bool withAudio = false}) async {
    final sender = _screenSender;
    if (sender == null || status != 'connected') return l10n.voiceErrJoinFirst;
    if (source == null) {
      await sender.replaceTrack(null);
      for (final t in _screen?.getTracks() ?? const <MediaStreamTrack>[]) {
        await t.stop();
      }
      await _screen?.dispose();
      _screen = null;
      screenOn = false;
      if (plat.isAndroid) {
        await _stopPhoneAudio();
        await app.screenService(false);
        _updateProximity();
      }
      if (screenAudioOn && _screenAudio == null) {
        // Browser sharing: the sound came with the screen stream.
        await _screenAudioSender?.replaceTrack(null);
        screenAudioOn = false;
      } else if (screenAudioOn) {
        await setScreenAudio(false);
      }
      await _showLocal('screen', null);
      _media();
      notifyListeners();
      return null;
    }
    try {
      if (_screen != null) {
        for (final t in _screen!.getTracks()) {
          await t.stop();
        }
        await _screen!.dispose();
      }
      final s = await navigator.mediaDevices.getDisplayMedia({
        'video': {
          'deviceId': {'exact': source.id},
          'mandatory': {'frameRate': screenMode == 'motion' ? 30.0 : 15.0, 'maxWidth': 1920, 'maxHeight': 1080},
        },
        'audio': false,
      });
      final track = s.getVideoTracks().firstOrNull;
      if (track == null) throw l10n.voiceErrNoScreen;
      track.onEnded = () => shareScreen(null);
      _screen = s;
      await sender.replaceTrack(track);
      await _applyScreenMode();
      screenOn = true;
      if (withAudio) {
        final err = await setScreenAudio(true);
        if (err != null) return err;
      }
      await _showLocal('screen', s);
      _media();
      notifyListeners();
      return null;
    } catch (e) {
      return l10n.voiceErrScreen('$e');
    }
  }

  // ------------------------------------------------------------------ leaving

  Future<void> leave() async {
    if (!active) return;
    await _teardown(sendLeave: true);
    room = null;
    accountId = null;
    callPeer = null;
    status = 'idle';
    notifyListeners();
  }

  /// The server already took us out (a call ended): close the connection quietly.
  Future<void> drop() async {
    if (!active) return;
    await _teardown(sendLeave: false);
    room = null;
    accountId = null;
    callPeer = null;
    status = 'idle';
    notifyListeners();
  }

  // ------------------------------------------------------------------ quality

  final quality = VoiceQuality();
  Timer? _qualityTimer;
  int _lastIn = 0, _lastOut = 0, _lastLost = 0, _lastRecv = 0;
  DateTime? _lastAt;
  final Map<String, int> _lastFrames = {};

  void _startQuality() {
    _qualityTimer?.cancel();
    _qualityTimer = Timer.periodic(const Duration(seconds: 2), (_) => _measure());
  }

  Future<void> _measure() async {
    final pc = _pc;
    if (pc == null) return;
    try {
      final reports = await pc.getStats();
      final byId = {for (final r in reports) r.id: r};
      var bytesIn = 0, bytesOut = 0, lost = 0, recv = 0;
      int? micPackets;
      double? micEnergy, micCaptured;
      int? inAudioPackets, inAudioSamples;
      String? dtls;
      final frames = <String, int>{};
      for (final r in reports) {
        final v = r.values;
        num n(String k) => (v[k] as num?) ?? 0;
        switch (r.type) {
          case 'transport':
            dtls ??= v['dtlsState'] as String?;
          case 'inbound-rtp':
            bytesIn += n('bytesReceived').toInt();
            lost += n('packetsLost').toInt();
            recv += n('packetsReceived').toInt();
            if (v['kind'] == 'audio') {
              inAudioPackets = (inAudioPackets ?? 0) + n('packetsReceived').toInt();
              if (v['totalSamplesReceived'] is num) inAudioSamples = (inAudioSamples ?? 0) + n('totalSamplesReceived').toInt();
            }
            if (v['kind'] == 'video') {
              final who = _lines['${v['mid']}']?['user'] as String? ?? '?';
              frames[who] = (frames[who] ?? 0) + n('framesDecoded').toInt();
            }
          case 'outbound-rtp':
            bytesOut += n('bytesSent').toInt();
            // Our microphone line: by its mid, or the only audio line when the stack
            // leaves the mid out.
            final kind = v['kind'] ?? v['mediaType'];
            if (kind == 'audio' && (_micMid.isEmpty || '${v['mid'] ?? _micMid}' == _micMid)) {
              micPackets = (micPackets ?? 0) + n('packetsSent').toInt();
              final src = byId['${v['mediaSourceId']}']?.values;
              final e = src?['totalAudioEnergy'];
              if (e is num) micEnergy = (micEnergy ?? 0) + e.toDouble();
              final d = src?['totalSamplesDuration'];
              if (d is num) micCaptured = (micCaptured ?? 0) + d.toDouble();
            }
          case 'candidate-pair':
            final selected = v['nominated'] == true && v['state'] == 'succeeded';
            if (!selected) break;
            final rtt = v['currentRoundTripTime'];
            if (rtt is num) quality.rttMs = (rtt * 1000).round();
            final local = byId[v['localCandidateId']]?.values;
            if (local != null) {
              final proto = '${local['protocol'] ?? ''}';
              final relay = local['candidateType'] == 'relay';
              final relayProto = '${local['relayProtocol'] ?? proto}';
              quality.route = relay ? 'relay-$relayProto' : proto;
            }
        }
      }
      final now = DateTime.now();
      final last = _lastAt;
      if (last != null) {
        final secs = now.difference(last).inMilliseconds / 1000;
        if (secs > 0) {
          quality.downKbps = ((bytesIn - _lastIn) * 8 / 1000 / secs).round().clamp(0, 1 << 20);
          quality.upKbps = ((bytesOut - _lastOut) * 8 / 1000 / secs).round().clamp(0, 1 << 20);
          final dl = lost - _lastLost, dr = recv - _lastRecv;
          quality.loss = dl + dr > 0 ? (dl / (dl + dr)).clamp(0, 1).toDouble() : 0;
          quality.videoFps
            ..clear()
            ..addAll({for (final e in frames.entries) e.key: ((e.value - (_lastFrames[e.key] ?? e.value)) / secs).round()});
        }
      }
      _lastIn = bytesIn;
      _lastOut = bytesOut;
      _lastLost = lost;
      _lastRecv = recv;
      _lastAt = now;
      _lastFrames
        ..clear()
        ..addAll(frames);
      _dtlsState = dtls;
      _checkMic(micPackets, micEnergy);
      _checkAudioDevice(micCaptured, inAudioPackets, inAudioSamples);
      await _checkLink(pc, micPackets, inAudioPackets);
      notifyListeners();
    } catch (_) {
      // Stats are best effort.
    }
  }

  /// 4.2.2: acts on what [MicHealth] makes of the microphone line's statistics.
  void _checkMic(int? packets, double? energy) {
    // The phone's sound mixed into the microphone (Android screen share) keeps the line
    // busy whatever the microphone does: not judged then.
    // 4.2.3: on every platform ("only silence" is judged on Android only, see MicHealth).
    final expected = status == 'connected' && transmitting && !_phoneAudio && _mic != null && _mediaOk;
    final before = _micHealth.problem;
    final action = _micHealth.sample(expected: expected, packetsSent: packets, energy: energy);
    if (action.isNotEmpty) _note('microphone check: $action');
    switch (action) {
      case 'reattach':
        _micGate.forget();
        unawaited(_micGate.set(transmitting));
      case 'reopen':
        unawaited(_reopenMic());
    }
    if (_micHealth.problem != before) notifyListeners();
  }

  /// Whether our microphone should be leaving right now (for [LinkHealth]).
  bool get _expectSend => status == 'connected' && transmitting && !_phoneAudio && _mic != null && _mediaOk && _micGate.applied == true;

  /// 4.2.3: see [LinkHealth]. Every third sample (6 s) the server is asked what it received
  /// (`voice.diag`, servers from 4.2.3).
  Future<void> _checkLink(RTCPeerConnection pc, int? micPackets, int? inAudioPackets) async {
    final expectSend = _expectSend;
    String? micDirection;
    try {
      final all = await pc.getTransceivers();
      final mic = all.where((t) => t.mid.isNotEmpty && t.mid == _micMid).firstOrNull ?? all.firstOrNull;
      final d = await mic?.getCurrentDirection();
      if (d != null) micDirection = _directionName(d);
    } catch (_) {}
    ServerCounts? server;
    _measureTick++;
    if (_mediaOk && _serverDiag != false && _measureTick % 3 == 0) {
      final r = await _askServer();
      final sd = ServerDiag.from(r);
      if (sd != null && sd.peer) server = ServerCounts(audioFromYou: sd.audioFromYou, audioToYou: sd.audioToYou);
    }
    if (!identical(pc, _pc)) return;
    final before = _linkHealth.problem;
    _linkHealth.sample(
      iceConnected: _mediaOk,
      dtlsState: _dtlsState,
      expectSend: expectSend,
      micDirection: micDirection,
      micPacketsSent: micPackets,
      inAudioPackets: inAudioPackets,
      server: server,
    );
    if (_linkHealth.problem != before) {
      _note('link check: ${_linkHealth.problem.isEmpty ? 'fine' : _linkHealth.problem}');
      notifyListeners();
    }
  }

  /// `voice.diag` (PROTOCOL §10.6). Null when the server cannot say.
  Future<Map<String, dynamic>?> _askServer() async {
    final acc = accountId, r = room;
    if (acc == null || r == null || _serverDiag == false) return null;
    final reply = await app.mreq(acc, 'voice.diag', {'room': r}, const Duration(seconds: 4));
    if (reply.ok) {
      _serverDiag = true;
      _lastServerDiag = reply.r;
      _serverDiagError = null;
      return reply.r;
    }
    _serverDiagError = reply.code.isEmpty ? 'no reply' : reply.code;
    // A server before 4.2.3 does not know the method; it is not asked again in this stay.
    final key = reply.err['key'];
    if (_serverDiag == null && reply.code == 'bad_request' && (key == null || key == 'error.unknown_method')) _serverDiag = false;
    return null;
  }

  /// The connection diagnostics report (the call screen's "Connection diagnostics" sheet):
  /// statistics, transceivers, the server's view and the app's state, as plain text.
  Future<VoiceDiagnostics> diagnostics() async {
    final pc = _pc;
    final acc = accountId;
    final session = app.sessions[acc];
    final stats = <Map<String, dynamic>>[];
    final lines = <DiagTransceiver>[];
    var pcState = '-', iceState = '-', gathering = '-', signaling = '-';
    if (pc != null) {
      try {
        for (final r in await pc.getStats()) {
          stats.add({for (final e in r.values.entries) '${e.key}': e.value, 'id': r.id, 'type': r.type});
        }
      } catch (_) {}
      pcState = _enumName(pc.connectionState);
      iceState = _enumName(pc.iceConnectionState);
      gathering = _enumName(pc.iceGatheringState);
      signaling = _enumName(pc.signalingState);
      try {
        const ours = ['microphone', 'camera', 'screen', 'screen sound'];
        final all = await pc.getTransceivers();
        for (var i = 0; i < all.length; i++) {
          final t = all[i];
          String? dir, cur;
          try {
            dir = _directionName(await t.getDirection());
          } catch (_) {}
          try {
            final c = await t.getCurrentDirection();
            if (c != null) cur = _directionName(c);
          } catch (_) {}
          final track = t.sender.track;
          final info = _lines[t.mid];
          final kind = track?.kind ?? (info?['kind'] == 'camera' || info?['kind'] == 'screen' ? 'video' : (i == 1 || i == 2) ? 'video' : 'audio');
          lines.add(DiagTransceiver(
            mid: t.mid,
            kind: kind,
            direction: dir,
            currentDirection: cur,
            label: i < ours.length ? ours[i] : (info == null ? '' : '${info['user']} ${info['kind']}'),
            trackId: track?.id,
            trackEnabled: track?.enabled,
            trackMuted: track?.muted,
          ));
        }
      } catch (_) {}
    }
    final server = active ? await _askServer() : null;
    final telecom = plat.isAndroid ? await app.mobile.telecomInfo() : const <String, Object?>{};
    final now = DateTime.now();
    final header = <String, String>{
      'time': '${now.toIso8601String()} (UTC${now.timeZoneOffset.isNegative ? '-' : '+'}${now.timeZoneOffset.inHours.abs()})',
      'app': '${app.version} ${plat.isWeb ? 'web' : plat.isAndroid ? 'android' : plat.isWindows ? 'windows' : plat.isLinux ? 'linux' : 'other'}',
      'os': '${plat.osDescription}${plat.isAndroid ? ' (sdk ${app.mobile.androidSdk})' : ''}',
      'server': '${session?.info.name ?? '-'} version=${session?.serverInfo?['version'] ?? '-'}',
      'room': '${room ?? '-'}${callPeer != null ? ' (call with $callPeer)' : ''}',
      'call': app.call == null ? '-' : 'id=${app.call!.id} state=${app.call!.state} video=${app.call!.video}', // i18n-ignore (diagnostics record)
      'status': '$status reconnecting=$reconnecting linkDown=$_linkDown everConnected=$_everConnected',
      'peer connection': 'connectionState=$pcState iceConnectionState=$iceState iceGatheringState=$gathering signalingState=$signaling',
    };
    final flags = <String, Object?>{
      'micMid': _micMid,
      'micGate.wanted': _micGate.wanted,
      'micGate.applied': _micGate.applied,
      'micGate.failures': _micGate.failures,
      'micTrack': _micTrack == null ? 'none' : 'id=${_micTrack!.id} enabled=${_micTrack!.enabled} muted=${_micTrack!.muted}',
      'micHealth.problem': _micHealth.problem,
      'linkHealth.problem': _linkHealth.problem,
      'audioDeviceWatch.restarts': _audioWatch.restarts,
      'audioRoute': audioRoute.isEmpty ? '-' : '$audioRoute of ${audioRoutes.join(',')}',
      if (plat.isAndroid) 'telecom.enabled': app.useTelecom,
      for (final e in telecom.entries) 'telecom.${e.key}': e.value,
      'pushToTalk': ptt,
      'pttHeld': _pttHeld,
      'muted': muted,
      'deafened': deafened,
      'held': held,
      'transmitting': transmitting,
      'camera': cameraOn,
      'screen': screenOn,
      'screenAudio': screenAudioOn,
      'phoneAudio': _phoneAudio,
      'background': _background,
      'remoteAudioTracks': _remoteAudio.length,
      'webAudioPlayers': _webAudio.length,
      'quality': 'route=${quality.route} rttMs=${quality.rttMs} loss=${quality.loss.toStringAsFixed(3)} up=${quality.upKbps} down=${quality.downKbps}',
    };
    final text = buildDiagReport(
      DiagInput(
        header: header,
        stats: stats,
        transceivers: lines,
        flags: flags,
        server: server ?? (_serverDiag == false ? null : _lastServerDiag),
        serverError: _serverDiag == false ? 'server does not support voice.diag' : _serverDiagError,
        events: diagLog.last(20),
        localSdp: _localSdp,
        localType: _localType,
        remoteSdp: _remoteSdp,
        remoteType: _remoteType,
      ),
      micMid: _micMid,
    );
    return VoiceDiagnostics(text: text, server: ServerDiag.from(server), serverSupported: _serverDiag, problem: callProblem);
  }

  /// 4.2.3: see [AudioDeviceWatch]. Android only (where libwebrtc's Java audio device does
  /// not recover by itself).
  final AudioDeviceWatch _audioWatch = AudioDeviceWatch();
  bool _restartingAudio = false;

  /// How many times this call's audio was started again (tests, diagnostics).
  int get audioRestarts => _audioWatch.restarts;

  void _checkAudioDevice(double? captured, int? inPackets, int? inSamples) {
    if (!plat.isAndroid || _restartingAudio) return;
    final capturing = status == 'connected' && transmitting && !_phoneAudio && _mic != null && _mediaOk && _micGate.applied == true;
    if (!_audioWatch.sample(capturing: capturing, captured: captured, inPackets: _mediaOk ? inPackets : null, inSamples: inSamples)) return;
    unawaited(_restartAudio());
  }

  /// The phone's audio device died under the call: the room is joined again with a new peer
  /// connection, which starts recording and playout from scratch (about a second of
  /// silence instead of a silent call). The server keeps our place: the new join replaces
  /// the old one.
  Future<void> _restartAudio([String? why]) async {
    final acc = accountId, rm = room;
    if (acc == null || rm == null || _restartingAudio) return;
    _restartingAudio = true;
    final cam = cameraOn, peer = callPeer, wasMuted = muted, route = audioRoute;
    try {
      final cause = why ?? 'audio device stalled (${_audioWatch.reason})';
      debugPrint('voice: $cause, joining $rm again (${_audioWatch.restarts})');
      _note('$cause, joining again (${_audioWatch.restarts})');
      final restarts = _audioWatch.restarts;
      await _teardown(sendLeave: false);
      room = null;
      accountId = null;
      status = 'idle';
      final ok = await join(acc, rm, callPeer: peer, camera: cam);
      _audioWatch.restarts = restarts;
      if (ok && wasMuted && !muted) await toggleMute();
      if (ok && route.isNotEmpty && audioRoutes.contains(route) && audioRoute != route) await _applyRoute(route);
    } finally {
      _restartingAudio = false;
    }
  }

  /// Opens the microphone again and puts the new track on the sender.
  Future<void> _reopenMic() async {
    final sender = _micSender;
    if (sender == null || _mic == null) return;
    if (plat.isAndroid) await app.mobile.audioUnmute();
    try {
      final s = await _openMic();
      if (!identical(sender, _micSender)) {
        await _stopStream(s);
        return;
      }
      final old = _mic;
      _mic = s;
      _micGate.forget();
      _setMic();
      await _micGate.set(_micGate.wanted);
      await _stopStream(old);
    } catch (_) {}
  }

  Future<void> _teardown({required bool sendLeave}) async {
    _gen++;
    _signal.reset();
    for (final t in [_iceTimer, _giveUpTimer, _retryTimer, _netTimer]) {
      t?.cancel();
    }
    _iceTimer = _giveUpTimer = _retryTimer = _netTimer = null;
    reconnecting = false;
    _everConnected = false;
    _linkDown = false;
    _iceState = null;
    _cameraPaused = false;
    _simulcastFailed = false;
    _micGate.forget();
    if (plat.isAndroid) {
      navigator.mediaDevices.ondevicechange = null;
      audioRoute = '';
      audioRoutes = const [];
      if (_proximityOn) {
        _proximityOn = false;
        unawaited(app.mobile.proximity(false));
      }
    }
    _layersTimer?.cancel();
    _wantLayer.clear();
    _sentLayers = '';
    _qualityTimer?.cancel();
    _qualityTimer = null;
    _lastAt = null;
    _lastFrames.clear();
    quality
      ..rttMs = null
      ..route = ''
      ..videoFps.clear();
    final acc = accountId, r = room;
    if (sendLeave && acc != null && r != null) app.mreq(acc, 'voice.leave', {'room': r});
    await _global?.stop();
    _global = null;
    globalBackend = null;
    _pttHeld = false;
    _audioBy.clear();
    if (plat.isAndroid && (screenOn || _phoneAudio)) {
      await _stopPhoneAudio();
      unawaited(app.screenService(false));
    }
    for (final s in [_mic, _cam, _screen, _screenAudio]) {
      for (final t in s?.getTracks() ?? const <MediaStreamTrack>[]) {
        await t.stop();
      }
      await s?.dispose();
    }
    _mic = _cam = _screen = _screenAudio = null;
    _micSender = null;
    _camSender = _screenSender = _screenAudioSender = null;
    cameraOn = screenOn = screenAudioOn = false;
    for (final f in feeds.values) {
      f.renderer.srcObject = null;
      await f.renderer.dispose();
    }
    feeds.clear();
    final players = _webAudio.values.toList();
    _webAudio.clear();
    for (final f in players) {
      try {
        final r = await f;
        r.srcObject = null;
        await r.dispose();
      } catch (_) {}
    }
    _lines.clear();
    _remoteAudio.clear();
    _micHealth.reset();
    _audioWatch.reset();
    _linkHealth.reset();
    _measureTick = 0;
    _dtlsState = null;
    _lastServerDiag = null;
    _serverDiagError = null;
    _serverDiag = null;
    _micMid = '';
    held = false;
    final pc = _pc;
    _pc = null;
    await pc?.close();
    // 4.2.2: on Android disposed too, not only closed. flutter_webrtc keeps the phone in
    // "call" audio mode (and holds the audio focus) until its last peer connection is
    // disposed; with only close() that never happened: after the first call music played
    // through the call stream, and the next call started with whatever the audio state was.
    if (pc != null && plat.isAndroid) {
      try {
        await pc.dispose();
      } catch (_) {}
    }
  }

  /// Participants of a room as the server reported them ({user, muted, speaking, camera, screen}).
  List<Map<String, dynamic>> participants(String account, String r) =>
      app.sessions[account]?.voice[r.toLowerCase()] ?? const [];

  /// The picture to show for a participant, if they are sending one right now.
  VideoFeed? feedOf(Map<String, dynamic> p, String kind) {
    final on = p[kind] == true;
    if (!on) return null;
    return feeds[feedKey(p['user'] as String? ?? '', kind)];
  }
}


/// What [VoiceController.diagnostics] returns: the report, and the server's counts for the
/// sheet's first lines.
class VoiceDiagnostics {
  VoiceDiagnostics({required this.text, this.server, this.serverSupported, this.problem = ''});
  final String text;
  final ServerDiag? server;

  /// The server answers `voice.diag` (null: not known yet).
  final bool? serverSupported;
  final String problem;
}

/// "RTCIceConnectionState.RTCIceConnectionStateConnected" → "connected".
String _enumName(Object? e) {
  if (e == null) return '-';
  final name = e.toString().split('.').last;
  final m = RegExp(r'^RTC(?:IceConnection|PeerConnection|IceGathering|Signaling)State(.*)$').firstMatch(name);
  final rest = m?.group(1) ?? name;
  return rest.isEmpty ? name : rest[0].toLowerCase() + rest.substring(1);
}

String _directionName(TransceiverDirection d) => switch (d) {
      TransceiverDirection.SendRecv => 'sendrecv',
      TransceiverDirection.SendOnly => 'sendonly',
      TransceiverDirection.RecvOnly => 'recvonly',
      TransceiverDirection.Inactive => 'inactive',
      _ => d.name.toLowerCase(),
    };

class _Refused implements Exception {
  const _Refused(this.message);
  final String message;
  @override
  String toString() => message;
}

/// What the call's connection looks like right now (refreshed every 2 seconds).
class VoiceQuality {
  /// How media travels: 'udp' (direct to the server), 'tcp', or 'relay-udp'/'relay-tcp'
  /// (through the TURN relay, for networks that block the direct way).
  String route = '';
  int? rttMs;
  /// Share of packets lost coming in, 0–1, over the last interval.
  double loss = 0;
  int upKbps = 0, downKbps = 0;
  /// Per person sending video: frames decoded per second (0 = nothing arrives).
  final Map<String, int> videoFps = {};

  /// 3 good, 2 fair, 1 poor, 0 unknown.
  int get level {
    final r = rttMs;
    if (r == null) return 0;
    if (r < 150 && loss < 0.02) return 3;
    if (r < 400 && loss < 0.08) return 2;
    return 1;
  }

  String get routeLabel => switch (route) {
        'udp' => l10n.voiceRouteUdp,
        'tcp' => l10n.voiceRouteTcp,
        'relay-udp' => l10n.voiceRouteRelayUdp,
        'relay-tcp' => l10n.voiceRouteRelayTcp,
        _ => l10n.voiceRouteUnknown,
      };
}

/// An input that records what the computer plays: PulseAudio/PipeWire "Monitor of …" on
/// Linux, the sound card's "Stereo Mix" on Windows (when the driver offers and the user
/// enabled it; karar 0058).
bool isLoopbackInput(String label) {
  final l = label.toLowerCase();
  // Device names as Windows writes them, in English and Turkish (not UI text).
  return l.contains('monitor') || l.contains('stereo mix') || l.contains('stereomix') || l.contains('stereo-mix') || l.contains('stereo karışımı') || l.contains('what u hear') || l.contains('loopback'); // i18n-ignore
}
