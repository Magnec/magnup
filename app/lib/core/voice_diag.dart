// Call diagnostics (4.2.3, docs/SES-SORUNU-4-2-3.md "Tanılama"): the plain-text report the
// call screen's "Connection diagnostics" sheet shows and copies. Platform-free (no WebRTC
// types): voice.dart hands over the peer connection's statistics as plain maps, the
// transceivers, the app's own state, the server's `voice.diag` reply and the recent
// signalling events, so the report can be tested with made-up numbers.
//
// The report is a technical record meant to be pasted to whoever looks into a call problem;
// its field names are the W3C statistics names and are not translated. Addresses keep their
// network part only (the last IPv4 octet, the last 64 bits of IPv6 are hidden) and the SDP
// loses its ICE password and DTLS fingerprints.

// The whole file writes that technical record (W3C names, not UI text):
// i18n-ignore-start

/// Recent voice, ICE and renegotiation events of the call, newest last (a small ring).
class VoiceEventLog {
  VoiceEventLog({this.capacity = 40});
  final int capacity;
  final List<(DateTime, String)> _items = [];

  void add(String text, {DateTime? at}) {
    _items.add((at ?? DateTime.now(), text));
    if (_items.length > capacity) _items.removeRange(0, _items.length - capacity);
  }

  void clear() => _items.clear();

  int get length => _items.length;

  /// The last `n` entries as "HH:MM:SS.mmm text".
  List<String> last(int n) => [
        for (final (t, s) in _items.skip(_items.length > n ? _items.length - n : 0)) '${_clock(t)} $s',
      ];
}

String _two(int n) => n.toString().padLeft(2, '0');
String _clock(DateTime t) => '${_two(t.hour)}:${_two(t.minute)}:${_two(t.second)}.${t.millisecond.toString().padLeft(3, '0')}';

/// An IP address with its host part hidden: `203.0.113.x`, `2001:db8:1:2::x`; mDNS names
/// (`….local`, the browser's hidden host addresses) become `mdns`.
String maskIp(String ip) {
  final a = ip.trim();
  if (a.isEmpty) return a;
  if (a.toLowerCase().endsWith('.local')) return 'mdns';
  final v4 = RegExp(r'^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$').firstMatch(a);
  if (v4 != null) return '${v4.group(1)}.${v4.group(2)}.${v4.group(3)}.x';
  if (a.contains(':')) {
    final mapped = RegExp(r'::ffff:(\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3})$', caseSensitive: false).firstMatch(a);
    if (mapped != null) return maskIp(mapped.group(1)!);
    final bare = a.replaceAll('[', '').replaceAll(']', '');
    final halves = bare.split('::');
    final head = halves.first.isEmpty ? <String>[] : halves.first.split(':');
    final tail = halves.length > 1 && halves[1].isNotEmpty ? halves[1].split(':') : <String>[];
    final groups = [...head, if (halves.length > 1) ...List.filled((8 - head.length - tail.length).clamp(0, 8), '0'), ...tail];
    return '${groups.take(4).join(':')}::x';
  }
  return 'x';
}

/// The SDP without secrets: the ICE password and DTLS fingerprints are replaced, addresses
/// in candidates and connection lines are masked.
String redactSdp(String sdp) {
  if (sdp.isEmpty) return sdp;
  final nl = sdp.contains('\r\n') ? '\r\n' : '\n';
  final out = <String>[];
  for (final line in sdp.split(nl)) {
    if (line.startsWith('a=ice-pwd:')) {
      out.add('a=ice-pwd:<redacted>');
    } else if (line.startsWith('a=fingerprint:')) {
      final alg = line.substring('a=fingerprint:'.length).split(' ').first;
      out.add('a=fingerprint:$alg <redacted>');
    } else if (line.startsWith('a=candidate:')) {
      final f = line.split(' ');
      if (f.length > 5) f[4] = maskIp(f[4]);
      for (var i = 0; i + 1 < f.length; i++) {
        if (f[i] == 'raddr') f[i + 1] = maskIp(f[i + 1]);
      }
      out.add(f.join(' '));
    } else if (line.startsWith('c=IN IP')) {
      final f = line.split(' ');
      if (f.length == 3) f[2] = maskIp(f[2]);
      out.add(f.join(' '));
    } else if (line.startsWith('a=rtcp:')) {
      final f = line.split(' ');
      if (f.length == 4) f[3] = maskIp(f[3]);
      out.add(f.join(' '));
    } else {
      out.add(line);
    }
  }
  return out.join('\n').trimRight();
}

/// What each media section of an SDP is, briefly: "0:audio/sendonly 1:video/sendonly
/// 4:audio/recvonly". A rejected section (port 0) says `rejected`.
String sdpSummary(String sdp) {
  final parts = <String>[];
  String? kind, mid, dir;
  var rejected = false;
  void flush() {
    if (kind == null) return;
    parts.add('${mid ?? '?'}:$kind/${rejected ? 'rejected' : (dir ?? 'sendrecv')}');
  }

  for (final raw in sdp.split('\n')) {
    final l = raw.trimRight();
    if (l.startsWith('m=')) {
      flush();
      final f = l.substring(2).split(' ');
      kind = f.first;
      rejected = f.length > 1 && f[1] == '0';
      mid = null;
      dir = null;
    } else if (l.startsWith('a=mid:')) {
      mid = l.substring(6);
    } else if (const ['a=sendrecv', 'a=sendonly', 'a=recvonly', 'a=inactive'].contains(l)) {
      dir = l.substring(2);
    }
  }
  flush();
  return parts.join(' ');
}

/// One transceiver of the peer connection, as voice.dart reads it.
class DiagTransceiver {
  DiagTransceiver({
    required this.mid,
    required this.kind,
    this.direction,
    this.currentDirection,
    this.label = '',
    this.trackId,
    this.trackEnabled,
    this.trackMuted,
    this.trackState,
  });
  final String mid;

  /// 'audio' or 'video' (of the line, from the SDP or the track).
  final String kind;
  final String? direction, currentDirection;

  /// What the line carries: ours ('microphone', 'camera', 'screen', 'screen sound') or whose
  /// incoming line it is ('burak audio').
  final String label;
  final String? trackId;
  final bool? trackEnabled, trackMuted;
  final String? trackState;
}

/// Everything the report is built from.
class DiagInput {
  DiagInput({
    required this.header,
    required this.stats,
    this.transceivers = const [],
    this.flags = const {},
    this.server,
    this.serverError,
    this.events = const [],
    this.localSdp = '',
    this.localType = '',
    this.remoteSdp = '',
    this.remoteType = '',
  });

  /// Ordered "key: value" lines at the top (app, platform, server, room, states).
  final Map<String, String> header;

  /// `RTCPeerConnection.getStats()`: one map per report, with `id` and `type` besides its
  /// values.
  final List<Map<String, dynamic>> stats;
  final List<DiagTransceiver> transceivers;

  /// The app's own state (MicGate, MicHealth, AudioDeviceWatch, audio route, Telecom,
  /// push to talk, mute…).
  final Map<String, Object?> flags;

  /// The server's `voice.diag` reply (PROTOCOL §10.6), or why there is none.
  final Map<String, dynamic>? server;
  final String? serverError;
  final List<String> events;
  final String localSdp, localType, remoteSdp, remoteType;
}

/// The figures of a statistics report that the call screen and [LinkHealth] use.
class StatsDigest {
  StatsDigest(List<Map<String, dynamic>> stats, {String micMid = ''}) {
    for (final r in stats) {
      final id = '${r['id']}';
      byId[id] = r;
    }
    for (final r in stats) {
      switch (r['type']) {
        case 'transport':
          transport ??= r;
        case 'candidate-pair':
          pairs.add(r);
        case 'outbound-rtp':
          final kind = r['kind'] ?? r['mediaType'];
          if (kind == 'audio' && (micMid.isEmpty || '${r['mid'] ?? micMid}' == micMid)) {
            micOut ??= r;
            micPacketsSent = (micPacketsSent ?? 0) + _int(r['packetsSent']);
          }
        case 'inbound-rtp':
          final kind = r['kind'] ?? r['mediaType'];
          if (kind == 'audio') {
            inAudioPackets = (inAudioPackets ?? 0) + _int(r['packetsReceived']);
          }
      }
    }
    final selId = transport?['selectedCandidatePairId'];
    selectedPair = selId != null ? byId['$selId'] : null;
    selectedPair ??= pairs.where((p) => p['selected'] == true).firstOrNull;
    selectedPair ??= pairs.where((p) => p['nominated'] == true && p['state'] == 'succeeded').firstOrNull;
  }

  final Map<String, Map<String, dynamic>> byId = {};
  final List<Map<String, dynamic>> pairs = [];
  Map<String, dynamic>? transport;
  Map<String, dynamic>? selectedPair;
  Map<String, dynamic>? micOut;
  int? micPacketsSent;
  int? inAudioPackets;

  String? get dtlsState => transport?['dtlsState'] as String?;

  Map<String, dynamic>? get localCandidate => selectedPair == null ? null : byId['${selectedPair!['localCandidateId']}'];
  Map<String, dynamic>? get remoteCandidate => selectedPair == null ? null : byId['${selectedPair!['remoteCandidateId']}'];

  static int _int(Object? v) => v is num ? v.toInt() : 0;
}

/// What the server's `voice.diag` says, briefly (for the sheet's first lines and
/// [LinkHealth]).
class ServerDiag {
  ServerDiag._(this.peer, this.rtpFromYou, this.audioFromYou, this.videoFromYou, this.audioToYou, this.videoToYou, this.dtls);

  static ServerDiag? from(Map<String, dynamic>? r) {
    if (r == null) return null;
    final you = r['you'];
    if (r['peer'] != true || you is! Map) return ServerDiag._(false, 0, 0, 0, 0, 0, false);
    int n(Object? m, String k) => m is Map && m[k] is num ? (m[k] as num).toInt() : 0;
    return ServerDiag._(true, n(you['packets'], 'rtp'), n(you['audio'], 'frames'), n(you['video'], 'frames'), n(you['to_you'], 'audio'), n(you['to_you'], 'video'), you['dtls'] == true);
  }

  final bool peer;
  final int rtpFromYou, audioFromYou, videoFromYou, audioToYou, videoToYou;
  final bool dtls;
}

String _v(Object? x) {
  if (x == null) return '-';
  if (x is double) return x.toStringAsFixed(x.abs() < 1 ? 4 : 2);
  return '$x';
}

String _fields(Map<String, dynamic>? r, List<String> keys) {
  if (r == null) return '(none)';
  return keys.map((k) => '$k=${_v(r[k])}').join(' ');
}

String _candidate(Map<String, dynamic>? c) {
  if (c == null) return '(none)';
  final addr = '${c['address'] ?? c['ip'] ?? ''}';
  return [
    '${c['candidateType'] ?? '?'}',
    '${c['protocol'] ?? '?'}',
    '${addr.isEmpty ? '?' : maskIp(addr)}:${c['port'] ?? '?'}',
    if (c['relayProtocol'] != null) 'relayProtocol=${c['relayProtocol']}',
    if (c['networkType'] != null) 'network=${c['networkType']}',
    if (c['url'] != null) 'url=${c['url']}',
  ].join(' ');
}

String _countCandidates(List<Map<String, dynamic>> list) {
  if (list.isEmpty) return '(none)';
  final m = <String, int>{};
  for (final c in list) {
    final k = '${c['candidateType'] ?? '?'}/${c['protocol'] ?? '?'}${c['relayProtocol'] != null ? '(${c['relayProtocol']})' : ''}';
    m[k] = (m[k] ?? 0) + 1;
  }
  final keys = m.keys.toList()..sort();
  return keys.map((k) => '$k=${m[k]}').join(' ');
}

/// The report as plain text.
String buildDiagReport(DiagInput d, {String micMid = ''}) {
  final b = StringBuffer();
  final digest = StatsDigest(d.stats, micMid: micMid);
  b.writeln('Magnup connection diagnostics');
  d.header.forEach((k, v) => b.writeln('$k: $v'));

  b.writeln();
  b.writeln('[transport]');
  b.writeln(_fields(digest.transport, const ['dtlsState', 'iceState', 'iceRole', 'tlsVersion', 'dtlsCipher', 'srtpCipher', 'selectedCandidatePairChanges', 'bytesSent', 'bytesReceived', 'packetsSent', 'packetsReceived']));

  b.writeln();
  b.writeln('[selected candidate pair]');
  final pair = digest.selectedPair;
  if (pair == null) {
    b.writeln('(none) pairs=${digest.pairs.length} states=${digest.pairs.map((p) => p['state']).join(',')}');
  } else {
    b.writeln('local:  ${_candidate(digest.localCandidate)}');
    b.writeln('remote: ${_candidate(digest.remoteCandidate)}');
    b.writeln(_fields(pair, const ['state', 'nominated', 'currentRoundTripTime', 'availableOutgoingBitrate', 'bytesSent', 'bytesReceived', 'requestsSent', 'responsesReceived', 'requestsReceived', 'responsesSent', 'consentRequestsSent']));
  }

  b.writeln();
  b.writeln('[candidates]');
  b.writeln('local:  ${_countCandidates(d.stats.where((r) => r['type'] == 'local-candidate').toList())}');
  b.writeln('remote: ${_countCandidates(d.stats.where((r) => r['type'] == 'remote-candidate').toList())}');

  b.writeln();
  b.writeln('[transceivers]');
  if (d.transceivers.isEmpty) b.writeln('(none)');
  final rtp = d.stats.where((r) => r['type'] == 'outbound-rtp' || r['type'] == 'inbound-rtp').toList();
  final used = <Map<String, dynamic>>{};
  for (var i = 0; i < d.transceivers.length; i++) {
    final t = d.transceivers[i];
    b.writeln('#$i mid=${t.mid.isEmpty ? '-' : t.mid} ${t.kind}${t.label.isNotEmpty ? ' (${t.label})' : ''} direction=${_v(t.direction)} currentDirection=${_v(t.currentDirection)}');
    if (t.trackId != null || t.trackEnabled != null) {
      b.writeln('   sender track=${_v(t.trackId)} enabled=${_v(t.trackEnabled)} muted=${_v(t.trackMuted)} readyState=${_v(t.trackState)}');
    } else if (t.direction == 'sendonly' || t.direction == 'sendrecv') {
      b.writeln('   sender track=(none)');
    }
    for (final r in rtp.where((r) => t.mid.isNotEmpty && '${r['mid']}' == t.mid)) {
      used.add(r);
      _rtpLines(b, r, digest);
    }
  }
  // Streams the stack did not tie to a mid (older stacks leave it out).
  final rest = rtp.where((r) => !used.contains(r)).toList();
  if (rest.isNotEmpty) {
    b.writeln('streams without a matching transceiver:');
    for (final r in rest) {
      _rtpLines(b, r, digest);
    }
  }

  b.writeln();
  b.writeln('[server: voice.diag]');
  _serverLines(b, d.server, d.serverError);

  b.writeln();
  b.writeln('[app]');
  d.flags.forEach((k, v) => b.writeln('$k=${_v(v)}'));

  b.writeln();
  b.writeln('[events] (last ${d.events.length})');
  for (final e in d.events) {
    b.writeln(e);
  }
  if (d.events.isEmpty) b.writeln('(none)');

  b.writeln();
  b.writeln('[last local description]${d.localType.isNotEmpty ? ' (${d.localType})' : ''}');
  b.writeln(d.localSdp.isEmpty ? '(none)' : redactSdp(d.localSdp));
  b.writeln();
  b.writeln('[last remote description]${d.remoteType.isNotEmpty ? ' (${d.remoteType})' : ''}');
  b.writeln(d.remoteSdp.isEmpty ? '(none)' : redactSdp(d.remoteSdp));
  return b.toString();
}

void _rtpLines(StringBuffer b, Map<String, dynamic> r, StatsDigest d) {
  final codec = d.byId['${r['codecId']}'];
  if (codec != null) b.writeln('   codec ${_fields(codec, const ['mimeType', 'payloadType', 'sdpFmtpLine'])}');
  if (r['type'] == 'outbound-rtp') {
    b.writeln('   outbound-rtp ${_fields(r, const ['ssrc', 'packetsSent', 'bytesSent', 'retransmittedPacketsSent', 'nackCount', 'targetBitrate', 'active'])}');
    final src = d.byId['${r['mediaSourceId']}'];
    if (src != null) b.writeln('   media-source ${_fields(src, const ['audioLevel', 'totalAudioEnergy', 'totalSamplesDuration', 'framesPerSecond'])}');
    final remote = d.byId['${r['remoteId']}'] ??
        d.byId.values.where((x) => x['type'] == 'remote-inbound-rtp' && x['localId'] == r['id']).firstOrNull ??
        d.byId.values.where((x) => x['type'] == 'remote-inbound-rtp' && x['ssrc'] != null && x['ssrc'] == r['ssrc']).firstOrNull;
    if (remote != null) b.writeln('   remote-inbound-rtp ${_fields(remote, const ['packetsLost', 'fractionLost', 'roundTripTime', 'jitter'])}');
  } else {
    b.writeln('   inbound-rtp ${_fields(r, const ['ssrc', 'packetsReceived', 'packetsLost', 'jitter', 'bytesReceived', 'totalSamplesReceived', 'concealedSamples', 'audioLevel', 'framesDecoded'])}');
  }
}

void _serverLines(StringBuffer b, Map<String, dynamic>? r, String? error) {
  if (r == null) {
    b.writeln(error == null || error.isEmpty ? '(not asked)' : '(unavailable: $error)');
    return;
  }
  b.writeln('server_version=${_v(r['server_version'])} peer=${_v(r['peer'])}');
  final you = r['you'];
  if (you is Map) {
    final y = you.cast<String, dynamic>();
    final cand = y['candidate'];
    b.writeln('you: ice=${_v(y['ice_state'])} ice_connected_ms=${_v(y['ice_connected_ms'])} dtls=${_v(y['dtls'])} dtls_connected_ms=${_v(y['dtls_connected_ms'])} age_ms=${_v(y['age_ms'])}');
    if (cand is Map) b.writeln('you: candidate ${cand['protocol']} ${cand['address']} (${cand['scope']})');
    b.writeln('you: packets ${_mapLine(y['packets'])}');
    final streams = y['rtp_streams'];
    if (streams is List && streams.isNotEmpty) {
      b.writeln('you: rtp streams ${streams.whereType<Map>().map((s) => 'ssrc=${s['ssrc']} pt=${s['pt']} packets=${s['packets']}').join('; ')}');
    }
    b.writeln('you: audio ${_mapLine(y['audio'])} | video ${_mapLine(y['video'])}');
    b.writeln('you: forwarded to you ${_mapLine(y['to_you'])} | sent ${_mapLine(y['sent'])}');
    final to = y['to_others'];
    if (to is List && to.isNotEmpty) b.writeln('you: forwarded to others ${to.whereType<Map>().map((t) => '${t['user']} a=${t['audio']} v=${t['video']}').join('; ')}');
    b.writeln('you: muted=${_v(y['muted'])} may_speak=${_v(y['may_speak'])} red=${_v(y['red'])} pending_offer=${_v(y['pending_offer'])}');
    b.writeln('you: codecs ${_v(y['codecs'])}');
    final li = y['lines_in'], lo = y['lines_out'];
    if (li is List) b.writeln('you: lines in ${li.whereType<Map>().map((l) => '${l['mid']}=${l['label']}').join(' ')}');
    if (lo is List) b.writeln('you: lines out ${lo.whereType<Map>().map((l) => '${l['mid']}=${l['user']}/${l['label']}/${l['state']}').join(' ')}');
  }
  final others = r['others'];
  if (others is List) {
    for (final o in others.whereType<Map>()) {
      b.writeln('other ${o['user']}: muted=${_v(o['muted'])} dtls=${_v(o['dtls'])} audio_frames=${_v(o['audio_frames'])} video_frames=${_v(o['video_frames'])} to_you ${_mapLine(o['to_you'])}');
    }
  }
}

String _mapLine(Object? m) => m is Map ? m.entries.map((e) => '${e.key}=${_v(e.value)}').join(' ') : '-';
// i18n-ignore-end
