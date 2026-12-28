// Android call test on a real device or emulator (docs/SES-SORUNU-4-2-3.md): the whole app
// runs as it does for people (AppState, its call flow, Telecom, flutter_webrtc's own
// libwebrtc and audio device), and a host script (tools/e2e/android_call.py) drives the
// other side with a headless Chrome. Built as the app's entry point:
//
//   flutter build apk --debug -t integration_test/android_call_e2e.dart \
//       --dart-define=E2E_CTRL=http://10.0.2.2:8799
//
// The script serves its settings at E2E_CTRL (/config), this side reports what it sees
// (/log, /sample, /result) and the script decides whether sound went both ways. Nothing here
// asserts by itself: a test that can only fail inside the phone tells nobody why.

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:media_kit/media_kit.dart';

import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/main.dart' show MagnupApp;

const _ctrl = String.fromEnvironment('E2E_CTRL', defaultValue: 'http://10.0.2.2:8799');

final _http = HttpClient()..connectionTimeout = const Duration(seconds: 5);

Future<dynamic> _send(String method, String path, [Object? body]) async {
  final req = await _http.openUrl(method, Uri.parse('$_ctrl$path'));
  req.headers.contentType = ContentType.json;
  // With a length, not chunked: the host's small HTTP server reads by Content-Length.
  final bytes = body == null ? const <int>[] : utf8.encode(jsonEncode(body));
  req.contentLength = bytes.length;
  req.add(bytes);
  final res = await req.close();
  final text = await res.transform(utf8.decoder).join();
  return text.isEmpty ? null : jsonDecode(text);
}

Future<void> _post(String path, Object body) async {
  try {
    await _send('POST', path, body);
  } catch (_) {}
}

void _log(String s) {
  // ignore: avoid_print
  print('E2E: $s');
  unawaited(_post('/log', {'msg': s}));
}

Future<void> _until(bool Function() ok, int secs, String what) async {
  final end = DateTime.now().add(Duration(seconds: secs));
  while (!ok()) {
    if (DateTime.now().isAfter(end)) throw StateError('timed out: $what');
    await Future<void>.delayed(const Duration(milliseconds: 200));
  }
}

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  MediaKit.ensureInitialized();
  final state = AppState();
  final started = state.start();
  runApp(MagnupApp(state: state));
  try {
    await started;
    await _run(state);
  } catch (e, st) {
    _log('error: $e');
    await _post('/result', {'error': '$e', 'stack': '$st'});
  }
}

Future<Map<String, dynamic>> _config() async {
  for (var i = 0; i < 120; i++) {
    try {
      final c = await _send('GET', '/config');
      if (c is Map<String, dynamic> && c['server'] != null) return c;
    } catch (_) {}
    await Future<void>.delayed(const Duration(milliseconds: 500));
  }
  throw StateError('no config at $_ctrl');
}

Future<void> _run(AppState app) async {
  final cfg = await _config();
  _log('config $cfg');
  if (app.startupError != null) throw StateError('startup: ${app.startupError}');
  app.setUseTelecom(cfg['telecom'] == true);
  var acc = app.sessions.values.where((s) => s.isMagnup).firstOrNull?.info.id;
  if (acc == null) {
    final err = await app.addMagnupAccount(cfg['server'] as String);
    if (err != null) throw StateError('add account: $err');
    acc = app.selectedAccount!;
  }
  final id = acc;
  await _until(() => app.sessions[id]?.state == ConnState.connected, 40, 'connect');
  if (app.sessions[id]!.authRequired) {
    final r = await app.mreq(id, 'auth.login', {'login': cfg['user'], 'password': cfg['password'], 'device': 'android-e2e'});
    if (!r.ok) throw StateError('login: ${r.message}');
  }
  await _until(() => app.sessions[id]?.authRequired == false && app.sessions[id]?.state == ConnState.connected, 40, 'login');
  await Future<void>.delayed(const Duration(seconds: 2));
  _log('logged in');
  await _post('/ready', {});
  if (cfg['direction'] == 'out') {
    final err = await app.startCall(id, cfg['peer'] as String, video: cfg['video'] == true);
    if (err != null) throw StateError('call: $err');
  } else if (cfg['direction'] == 'inbg') {
    // In the background: the host taps Answer on the call notification, as a person does.
    _log('waiting in the background');
  } else {
    await _until(() => app.call?.incoming == true && app.call?.state == 'ringing', 60, 'incoming call');
    await Future<void>.delayed(const Duration(seconds: 1));
    _log('answering');
    await app.acceptCall();
    if (app.micRefused) {
      // Refused: the call still rings here, and is answered once the person allows it.
      _log('mic refused, call ${app.call?.state}');
      await _until(() => app.call?.state == 'ringing', 1, 'the call still rings');
      final end = DateTime.now().add(const Duration(seconds: 40));
      while (!await app.mobile.micGranted() && DateTime.now().isBefore(end)) {
        await Future<void>.delayed(const Duration(milliseconds: 500));
      }
      _log('answering again');
      await app.acceptCall();
    }
  }
  await _until(() => app.call?.state == 'active', 60, 'call active');
  _log('call active');
  await _until(() => app.voice.status == 'connected', 40, 'voice connected');
  _log('voice connected');
  final pc = app.voice.debugPc!;
  final secs = (cfg['secs'] as num?)?.toInt() ?? 15;
  final samples = <Map<String, dynamic>>[];
  for (var i = 0; i < secs; i++) {
    await Future<void>.delayed(const Duration(seconds: 1));
    final s = await _sample(app);
    samples.add(s);
    await _post('/sample', s);
  }
  final local = await pc.getLocalDescription();
  final remote = await pc.getRemoteDescription();
  await _post('/result', {
    'samples': samples,
    'local_sdp': local?.sdp,
    'remote_sdp': remote?.sdp,
  });
  await Future<void>.delayed(const Duration(seconds: 1));
  await app.hangUp();
  _log('done');
}

/// One look at the call: the statistics that say whether sound goes out and comes in,
/// and the app's own view of its microphone.
Future<Map<String, dynamic>> _sample(AppState app) async {
  final v = app.voice;
  final pc = v.debugPc;
  final out = <String, dynamic>{
    't': DateTime.now().millisecondsSinceEpoch / 1000,
    'status': v.status,
    'muted': v.muted,
    'held': v.held,
    'transmitting': v.transmitting,
    'mic_problem': v.micProblem,
    'audio_restarts': v.audioRestarts,
    'route': v.audioRoute,
    'call': app.call?.state,
    'mic_track': v.debugMicTrack == null ? null : {'id': v.debugMicTrack!.id, 'enabled': v.debugMicTrack!.enabled, 'muted': v.debugMicTrack!.muted},
    'sender_track': v.debugMicSender?.track?.id,
  };
  if (pc == null) return out;
  final reports = await pc.getStats();
  final byId = {for (final r in reports) r.id: r.values};
  final ins = <String, dynamic>{}, outs = <String, dynamic>{};
  for (final r in reports) {
    final x = r.values;
    String codec() => '${byId['${x['codecId']}']?['mimeType'] ?? ''}';
    switch (r.type) {
      case 'outbound-rtp':
        if (x['kind'] != 'audio') break;
        final src = byId['${x['mediaSourceId']}'];
        outs['${x['mid']}'] = {
          'packetsSent': x['packetsSent'],
          'bytesSent': x['bytesSent'],
          'codec': codec(),
          'energy': src?['totalAudioEnergy'],
          'level': src?['audioLevel'],
          // Grows only while the audio device delivers microphone frames (DTX or not).
          'captured': src?['totalSamplesDuration'],
          'active': x['active'],
        };
      case 'inbound-rtp':
        if (x['kind'] != 'audio') break;
        ins['${x['mid']}'] = {
          'packetsReceived': x['packetsReceived'],
          'bytesReceived': x['bytesReceived'],
          'totalSamplesReceived': x['totalSamplesReceived'],
          'concealedSamples': x['concealedSamples'],
          'silentConcealedSamples': x['silentConcealedSamples'],
          'energy': x['totalAudioEnergy'],
          'level': x['audioLevel'],
          'codec': codec(),
          'packetsDiscarded': x['packetsDiscarded'],
        };
      case 'candidate-pair':
        if (x['nominated'] == true && x['state'] == 'succeeded') {
          final lc = byId['${x['localCandidateId']}'];
          final rc = byId['${x['remoteCandidateId']}'];
          out['pair'] = '${lc?['candidateType']}/${lc?['protocol']} ${lc?['address'] ?? lc?['ip']}:${lc?['port']} -> ${rc?['address'] ?? rc?['ip']}:${rc?['port']}';
          out['pair_bytes'] = [x['bytesSent'], x['bytesReceived']];
        }
      case 'transport':
        out['dtls'] = x['dtlsState'];
    }
  }
  out['out'] = outs;
  out['in'] = ins;
  final tr = <Map<String, dynamic>>[];
  for (final t in await pc.getTransceivers()) {
    String? dir;
    try {
      dir = (await t.getCurrentDirection())?.name;
    } catch (_) {}
    tr.add({'mid': t.mid, 'kind': t.receiver.track?.kind ?? t.sender.track?.kind, 'dir': dir, 'sender_track': t.sender.track?.id});
  }
  out['transceivers'] = tr;
  return out;
}
