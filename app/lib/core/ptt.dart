// Telsiz channels (karar 0051 §B, docs/TELSIZ.md, PROTOCOL §33): talking (floor, recording,
// upload, `ptt.send`), listening (clips play one after another, also in the background) and
// "Kaçırdıkların". One controller for the whole app, like the radio.

part of 'app_state.dart';

/// What the app knows about one telsiz channel.
class PttInfo {
  bool loaded = false;
  int ttl = 300;
  int maxMs = 60000;
  bool canTalk = true;
  bool canCut = false;
  List<int> ttls = const [300, 3600, 21600, 86400, 259200, 604800, 0];

  /// Who holds the floor (null: nobody), "talking" or "sending", since when.
  String? speaker;
  String speakerState = 'talking';
  DateTime? speakerSince;

  /// A short line for the channel view ("Deniz konuşmanı kesti." …); cleared on the next press.
  String? notice;
}

/// "1 saat", "1 gün", "Süresiz" for a clip lifetime in seconds.
String pttTtlLabel(int secs) => switch (secs) {
      0 => l10n.pttForever,
      300 => l10n.durMinutes(5),
      3600 => l10n.durHours(1),
      21600 => l10n.durHours(6),
      86400 => l10n.durHours(24),
      259200 => l10n.durDays(3),
      604800 => l10n.durDays(7),
      _ => secs < 3600 ? l10n.durMinutes(secs ~/ 60) : secs % 86400 == 0 ? l10n.durDays(secs ~/ 86400) : l10n.durHours((secs / 3600).round()),
    };

class PttController {
  PttController(this.app);
  final AppState app;

  final Map<String, PttInfo> _info = {};
  final Map<String, PttQueue> _queues = {};

  /// Heard floors loaded from the preferences, by window key.
  final Map<String, int> savedFloors = {};

  /// New clips play by themselves in the channel being listened to.
  bool autoplay = true;

  /// The channel listened to (also in the background): account and channel name.
  String? listenAccount;
  String? listenChannel;
  bool get listening => listenAccount != null && listenChannel != null;

  // ---------------------------------------------------------------- talking

  /// Window key while I hold the button: "asking", "talking" or "sending".
  String? talkKey;
  String talkState = '';
  final Stopwatch talkClock = Stopwatch();
  final List<double> levels = [];
  rec.AudioRecorder? _rec;
  StreamSubscription<Uint8List>? _sub;
  final BytesBuilder _pcm = BytesBuilder(copy: false);
  Timer? _limit;
  bool _letGo = false;

  // ---------------------------------------------------------------- playing

  mk.Player? _player;
  final List<StreamSubscription<dynamic>> _playerSubs = [];
  String? playingKey;
  int? playingId;
  Duration playingPos = Duration.zero;
  mk.Player? _beep;
  bool _focused = false;

  /// Android took the sound for a while (a call) or refused it: the queue waits until it is
  /// back (`focusGained`) or, after a refusal, tries again in a while.
  bool _focusPaused = false;
  Timer? _focusRetry;

  PttInfo info(String accountId, String channel) => _info.putIfAbsent(AppState.bufferKey(accountId, channel), PttInfo.new);

  PttQueue queue(String accountId, String channel) {
    final key = AppState.bufferKey(accountId, channel);
    return _queues.putIfAbsent(key, () => PttQueue(floor: savedFloors[key] ?? 0));
  }

  /// The clips in a window, oldest first.
  static List<ChatLine> clips(Buffer b) => [
        for (final l in b.lines)
          if (l.extra?['ptt'] == true && !l.deleted && l.attachments.isNotEmpty && int.tryParse(l.msgid ?? '') != null) l
      ];

  static int durationOf(ChatLine l) => ((l.extra?['voice'] as Map?)?['duration'] as num?)?.toInt() ?? 0;
  static List<int> waveformOf(ChatLine l) => [for (final x in ((l.extra?['voice'] as Map?)?['waveform'] as List? ?? const [])) (x as num).toInt()];

  Set<int> _mine(List<ChatLine> clips) => {for (final l in clips) if (l.isSelf) int.parse(l.msgid!)};

  /// Clips not heard yet on this device.
  List<ChatLine> missed(String accountId, Buffer b) {
    final all = clips(b);
    final ids = queue(accountId, b.name).missed(all.map((l) => int.parse(l.msgid!)), mine: _mine(all)).toSet();
    return [for (final l in all) if (ids.contains(int.parse(l.msgid!))) l];
  }

  /// Asks the server for the channel's settings and who talks now.
  Future<void> load(String accountId, String channel) async {
    final r = await app.mreq(accountId, 'ptt.state', {'target': channel});
    final i = info(accountId, channel);
    i.loaded = true;
    if (!r.ok) {
      app.changed();
      return;
    }
    i.ttl = (r.r['ttl'] as num?)?.toInt() ?? i.ttl;
    i.maxMs = (r.r['max_ms'] as num?)?.toInt() ?? i.maxMs;
    i.canTalk = r.r['can_talk'] == true;
    i.canCut = r.r['can_cut'] == true;
    i.ttls = [for (final x in (r.r['ttls'] as List? ?? const [])) (x as num).toInt()];
    if (i.ttls.isEmpty) i.ttls = const [300, 3600, 21600, 86400, 259200, 604800, 0];
    _applySpeaker(i, r.r['speaker'] as Map<String, dynamic>?);
    app.changed();
  }

  void _applySpeaker(PttInfo i, Map<String, dynamic>? sp) {
    i.speaker = sp?['user'] as String?;
    i.speakerState = sp?['state'] as String? ?? 'talking';
    final since = (sp?['since'] as num?)?.toInt();
    i.speakerSince = since == null ? null : DateTime.fromMillisecondsSinceEpoch(since);
  }

  /// The window was opened: settings, and with autoplay on this becomes the channel listened to.
  void opened(AccountSession s, Buffer b) {
    final i = info(s.info.id, b.name);
    if (!i.loaded) unawaited(load(s.info.id, b.name));
    if (autoplay && !(listenAccount == s.info.id && listenChannel?.toLowerCase() == b.name.toLowerCase())) {
      listen(s.info.id, b.name);
    }
  }

  void listen(String accountId, String channel) {
    if (listening && AppState.bufferKey(listenAccount!, listenChannel!) != AppState.bufferKey(accountId, channel)) {
      _stopPlaying();
    }
    listenAccount = accountId;
    listenChannel = channel;
    app._updateService();
    app.changed();
  }

  /// Stops listening: nothing plays by itself any more (the notification goes away).
  void stopListening() {
    listenAccount = null;
    listenChannel = null;
    _stopPlaying();
    app._updateService();
    app.changed();
  }

  void setAutoplay(AccountSession s, Buffer b, bool on) {
    autoplay = on;
    app._savePrefs();
    if (on) {
      listen(s.info.id, b.name);
    } else {
      stopListening();
    }
  }

  bool isListening(String accountId, String channel) =>
      listening && listenAccount == accountId && listenChannel!.toLowerCase() == channel.toLowerCase();

  // ---------------------------------------------------------------- events

  /// `ptt.floor`: someone took or left the floor.
  void onFloor(AccountSession s, Map<String, dynamic> d) {
    final channel = d['target'] as String? ?? '';
    final i = info(s.info.id, channel);
    final before = i.speaker;
    _applySpeaker(i, d['user'] == null ? null : d);
    final me = (s.nick ?? '').toLowerCase();
    final key = AppState.bufferKey(s.info.id, channel);
    final reason = d['reason'] as String?;
    if (talkKey == key && (d['was'] as String? ?? '').toLowerCase() == me) {
      if (reason == 'cut') {
        _notice(i, l10n.pttCutOff(d['by'] ?? l10n.pttAnAdmin));
        _abortTalk();
      } else if (reason == 'timeout' || reason == 'left') {
        _notice(i, l10n.pttTimeUp);
        _abortTalk();
      }
    }
    if (reason == 'max' && talkKey == key && talkState == 'talking') {
      // The server's limit came first: send what was recorded.
      unawaited(release(s.info.id, channel));
    }
    // A short beep when someone else starts talking in the channel I listen to.
    final who = i.speaker;
    if (who != null && who != before && who.toLowerCase() != me && isListening(s.info.id, channel) && i.speakerState == 'talking') {
      _playBeep('ptt_on');
    }
    app.changed();
  }

  /// A line under the button for a few seconds.
  void _notice(PttInfo i, String text) {
    i.notice = text;
    Timer(const Duration(seconds: 8), () {
      if (i.notice == text) {
        i.notice = null;
        app.changed();
      }
    });
  }

  /// A new clip arrived in a telsiz channel.
  void onClip(AccountSession s, Buffer b, ChatLine line) {
    final id = int.tryParse(line.msgid ?? '');
    if (id == null || line.extra?['ptt'] != true) return;
    final q = queue(s.info.id, b.name);
    if (line.isSelf) {
      q.markHeard(id);
      return;
    }
    if (autoplay && isListening(s.info.id, b.name)) {
      q.enqueue(id);
      _pump();
    }
  }

  /// A clip expired or was deleted.
  void onGone(String accountId, String channel, int id) {
    final q = _queues[AppState.bufferKey(accountId, channel)];
    q?.remove(id);
    if (playingId == id && playingKey == AppState.bufferKey(accountId, channel)) {
      _stopPlaying();
      _pump();
    }
  }

  /// Connected again: what the server knows now counts.
  void onReady(AccountSession s) {
    final prefix = '${s.info.id}/';
    for (final e in _info.entries) {
      if (e.key.startsWith(prefix)) {
        e.value.loaded = false;
        e.value.speaker = null;
      }
    }
    if (talkKey != null && talkKey!.startsWith(prefix)) _abortTalk();
    if (listenAccount == s.info.id && listenChannel != null) unawaited(load(s.info.id, listenChannel!));
    final open = s.find(app.selectedBuffer);
    if (app.selectedAccount == s.info.id && open != null && open.kind == 'ptt') unawaited(load(s.info.id, open.name));
  }

  // ---------------------------------------------------------------- talking

  /// The button went down. Returns an error to show, or null.
  Future<String?> press(String accountId, String channel) async {
    if (talkKey != null) return talkState == 'sending' ? l10n.pttSendingPrev : null;
    final i = info(accountId, channel);
    i.notice = null;
    if (i.speaker != null) return l10n.pttSpeaking(i.speaker);
    final key = AppState.bufferKey(accountId, channel);
    talkKey = key;
    talkState = 'asking';
    _letGo = false;
    levels.clear();
    app.changed();
    // The microphone opens while the server answers, so the first word is not lost.
    final micErr = await _startMic();
    if (micErr != null) {
      _resetTalk();
      return micErr;
    }
    final r = await app.mreq(accountId, 'ptt.talk', {'target': channel});
    if (talkKey != key) return null; // cut or reset meanwhile
    if (!r.ok) {
      await _stopMic();
      _resetTalk();
      final msg = r.err['msg'] as String? ?? '';
      return r.code == 'conflict' || r.code == 'forbidden' || r.code == 'muted' ? msg : r.message;
    }
    talkState = 'talking';
    talkClock
      ..reset()
      ..start();
    if (app.pttSounds) _playBeep('ptt_on');
    _limit = Timer(Duration(milliseconds: i.maxMs), () => unawaited(release(accountId, channel)));
    app.changed();
    if (_letGo) return release(accountId, channel);
    return null;
  }

  /// The button came up: the clip is uploaded and posted. Returns an error, or null.
  Future<String?> release(String accountId, String channel) async {
    final key = AppState.bufferKey(accountId, channel);
    if (talkKey != key) return null;
    if (talkState == 'asking') {
      _letGo = true;
      return null;
    }
    if (talkState != 'talking') return null;
    _limit?.cancel();
    talkClock.stop();
    final pcm = await _stopMic();
    final ms = (pcm.length / 2 / voiceSampleRate * 1000).round();
    final wave = waveformBars(levels);
    if (ms < 400) {
      // A tap, not a message: let the floor go without a clip.
      _resetTalk();
      await app.mreq(accountId, 'ptt.release', {'target': channel});
      return l10n.pttHoldToTalk;
    }
    talkState = 'sending';
    app.changed();
    unawaited(app.mreq(accountId, 'ptt.release', {'target': channel, 'sending': true}));
    if (app.pttSounds) _playBeep('ptt_off');
    final path = '${await plat.tempDir()}${plat.pathSep}magnup-telsiz-${DateTime.now().millisecondsSinceEpoch}.wav';
    await plat.writeBytes(path, wavFile(pcm));
    String? err;
    final up = await app._mupload(accountId, path, 'file');
    if (talkKey != key) return null; // cut while uploading
    if (!up.ok) {
      err = up.message;
    } else {
      final att = (up.r['attachment'] as Map<String, dynamic>)['id'] as String;
      final r = await app.mreq(accountId, 'ptt.send', {'target': channel, 'attachment': att, 'duration': ms.clamp(1, info(accountId, channel).maxMs), 'waveform': wave});
      if (!r.ok) {
        err = r.code == 'conflict' ? (r.err['msg'] as String? ?? r.message) : r.message;
      } else {
        app._applyMagnupEvent(app.sessions[accountId]!, 'message.new', {'message': r.r['message']});
      }
    }
    try {
      plat.deleteFile(path);
    } catch (_) {}
    if (err != null) unawaited(app.mreq(accountId, 'ptt.release', {'target': channel}));
    _resetTalk();
    return err;
  }

  /// A moderator stops whoever is talking.
  Future<String?> cut(String accountId, String channel) async {
    final r = await app.mreq(accountId, 'ptt.cut', {'target': channel});
    return r.ok ? null : r.message;
  }

  /// A new clip lifetime for the channel (its managers).
  Future<String?> setTtl(String accountId, String channel, int ttl) async {
    final r = await app.mreq(accountId, 'channel.update', {'name': channel, 'ptt_ttl': ttl});
    if (r.ok) info(accountId, channel).ttl = ttl;
    app.changed();
    return r.ok ? null : r.message;
  }

  Future<String?> _startMic() async {
    try {
      final r = _rec ??= rec.AudioRecorder();
      if (!await r.hasPermission()) {
        app.micWasRefused();
        return l10n.micNoPermission;
      }
      _pcm.clear();
      final stream = await r.startStream(const rec.RecordConfig(encoder: rec.AudioEncoder.pcm16bits, sampleRate: voiceSampleRate, numChannels: 1));
      _sub = stream.listen((chunk) {
        if (talkState == 'asking' || talkState == 'talking') {
          _pcm.add(chunk);
          levels.add(pcmPeak(chunk));
          if (levels.length % 3 == 0) app.changed();
        }
      });
      return null;
    } catch (e) {
      return l10n.micOpenFailedShort;
    }
  }

  Future<Uint8List> _stopMic() async {
    try {
      await _rec?.stop();
    } catch (_) {}
    await _sub?.cancel();
    _sub = null;
    return _pcm.takeBytes();
  }

  void _abortTalk() {
    _limit?.cancel();
    unawaited(_stopMic());
    _resetTalk();
  }

  void _resetTalk() {
    _limit?.cancel();
    talkKey = null;
    talkState = '';
    _letGo = false;
    talkClock
      ..stop()
      ..reset();
    app.changed();
  }

  // ---------------------------------------------------------------- playing

  /// Plays one clip now (or stops it if it is the one playing).
  void playOne(String accountId, Buffer b, ChatLine line) {
    final key = AppState.bufferKey(accountId, b.name);
    final id = int.parse(line.msgid!);
    if (playingKey == key && playingId == id) {
      _stopPlaying();
      queue(accountId, b.name).stop();
      return;
    }
    _stopPlaying();
    final q = queue(accountId, b.name)..stop();
    q.pending.add(id);
    _pumpKey = key;
    _pump();
  }

  /// "Hepsini çal": every missed clip, oldest first.
  void playMissed(String accountId, Buffer b) {
    final q = queue(accountId, b.name);
    if (q.enqueueAll(missed(accountId, b).map((l) => int.parse(l.msgid!))) == 0) return;
    _pumpKey = AppState.bufferKey(accountId, b.name);
    _pump();
  }

  /// Marks every clip of the window heard without playing them.
  void markAllHeard(String accountId, Buffer b) {
    final all = clips(b);
    final q = queue(accountId, b.name);
    for (final l in all) {
      q.markHeard(int.parse(l.msgid!));
    }
    q.compact(all.map((l) => int.parse(l.msgid!)), mine: _mine(all));
    _saveFloor(accountId, b.name);
    app.changed();
  }

  void stopPlaying() {
    final k = playingKey;
    _stopPlaying();
    if (k != null) _queues[k]?.stop();
    app.changed();
  }

  /// The queue being played when it is not the listened channel's ("Hepsini çal" elsewhere).
  String? _pumpKey;

  void _pump() {
    if (playingId != null || _focusPaused) return;
    final keys = [
      if (_pumpKey != null) _pumpKey!,
      if (listening) AppState.bufferKey(listenAccount!, listenChannel!),
    ];
    for (final key in keys) {
      final q = _queues[key];
      if (q == null) continue;
      while (true) {
        final id = q.startNext();
        if (id == null) break;
        final line = _findClip(key, id);
        if (line == null) {
          q.finished(id);
          continue;
        }
        unawaited(_play(key, id, line));
        return;
      }
      if (key == _pumpKey) _pumpKey = null;
    }
    unawaited(_setFocus(false));
  }

  ChatLine? _findClip(String key, int id) {
    final slash = key.indexOf('/');
    final s = app.sessions[key.substring(0, slash)];
    final b = s?.find(key.substring(slash + 1));
    if (b == null) return null;
    final line = b.byMsgid('$id');
    return line == null || line.deleted || line.attachments.isEmpty ? null : line;
  }

  Future<void> _play(String key, int id, ChatLine line) async {
    playingKey = key;
    playingId = id;
    playingPos = Duration.zero;
    app.changed();
    if (!await _setFocus(true)) {
      // Refused (a call is going on): the clip goes back to the front of the queue.
      if (playingKey == key && playingId == id) {
        playingKey = null;
        playingId = null;
        _queues[key]
          ?..playing = null
          ..pending.insert(0, id);
      }
      _focusPaused = true;
      _focusRetry?.cancel();
      _focusRetry = Timer(const Duration(seconds: 10), () {
        _focusPaused = false;
        _pump();
      });
      app.changed();
      return;
    }
    if (playingKey != key || playingId != id) return; // stopped meanwhile
    try {
      var p = _player;
      if (p == null) {
        p = _player = mk.Player();
        _playerSubs.add(p.stream.position.listen((v) {
          playingPos = v;
          app.changed();
        }));
        _playerSubs.add(p.stream.completed.listen((done) {
          if (done) _finished();
        }));
        _playerSubs.add(p.stream.error.listen((_) => _finished()));
      }
      // Only a web address from the server (no local files or other protocols).
      final url = line.attachments.first.url;
      if (!isWebUrl(url)) return _finished();
      await p.open(mk.Media(url));
    } catch (_) {
      _finished();
    }
  }

  void _finished() {
    final key = playingKey, id = playingId;
    if (key == null || id == null) return;
    playingKey = null;
    playingId = null;
    final q = _queues[key];
    if (q != null) {
      q.finished(id);
      final slash = key.indexOf('/');
      final s = app.sessions[key.substring(0, slash)];
      final b = s?.find(key.substring(slash + 1));
      if (b != null) {
        final all = clips(b);
        q.compact(all.map((l) => int.parse(l.msgid!)), mine: _mine(all));
        _saveFloor(s!.info.id, b.name);
      }
    }
    app.changed();
    _pump();
  }

  void _stopPlaying({bool keepFocus = false}) {
    final key = playingKey, id = playingId;
    playingKey = null;
    playingId = null;
    if (key != null && id != null) _queues[key]?.playing = null;
    try {
      unawaited(_player?.stop());
    } catch (_) {}
    if (!keepFocus) unawaited(_setFocus(false));
  }

  /// Asks for (or gives back) the audio focus. False: Android refused it.
  Future<bool> _setFocus(bool on) async {
    if (!on) {
      _focusPaused = false;
      _focusRetry?.cancel();
    }
    if (_focused == on) return true;
    _focused = on;
    final ok = await app.mobile.audioFocus(on);
    if (on && !ok) _focused = false;
    return ok || !on;
  }

  /// The phone took the sound: stop, keep the queue. After a transient loss (a call) the
  /// request is kept and the queue goes on when Android gives the sound back
  /// ([focusGained]); new clips wait meanwhile instead of playing into the call.
  void focusLost([bool transient = false]) {
    final key = playingKey, id = playingId;
    _stopPlaying(keepFocus: transient);
    if (key != null && id != null) _queues[key]?.pending.insert(0, id);
    if (transient) {
      _focusPaused = true;
      _focusRetry?.cancel();
    }
    app.changed();
  }

  /// Android gave the sound back (the call ended): the queue goes on.
  void focusGained() {
    if (!_focusPaused) return;
    _focusPaused = false;
    _focusRetry?.cancel();
    _pump();
  }

  void _playBeep(String name) {
    try {
      final p = _beep ??= mk.Player();
      unawaited(p.setVolume(60));
      unawaited(p.open(mk.Media('asset:///assets/sounds/$name.wav')));
    } catch (_) {}
  }

  void _saveFloor(String accountId, String channel) {
    final key = AppState.bufferKey(accountId, channel);
    final q = _queues[key];
    if (q == null || savedFloors[key] == q.floor) return;
    savedFloors[key] = q.floor;
    app._savePrefs();
  }
}
