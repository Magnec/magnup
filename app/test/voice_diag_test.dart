// The call diagnostics report (4.2.3, docs/SES-SORUNU-4-2-3.md "Tanılama") built from
// made-up statistics: what it says, and what it must never say (addresses, ICE password,
// DTLS fingerprints).

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/voice_diag.dart';

const _offer = 'v=0\r\n'
    'o=- 1 2 IN IP4 127.0.0.1\r\n'
    'a=fingerprint:sha-256 AB:CD:EF:01:23\r\n'
    'm=audio 9 UDP/TLS/RTP/SAVPF 111 63\r\n'
    'c=IN IP4 192.0.2.44\r\n'
    'a=rtcp:9 IN IP4 192.0.2.44\r\n'
    'a=ice-ufrag:abcd\r\n'
    'a=ice-pwd:supersecretpassword\r\n'
    'a=mid:0\r\n'
    'a=sendonly\r\n'
    'a=candidate:1 1 udp 2122260223 192.0.2.44 50000 typ host generation 0\r\n'
    'a=candidate:2 1 udp 1686052607 198.51.100.77 41000 typ srflx raddr 192.0.2.44 rport 50000\r\n'
    'a=candidate:3 1 udp 2122260223 2001:db8:aa:bb:1:2:3:4 50001 typ host\r\n'
    'm=video 0 UDP/TLS/RTP/SAVPF 96\r\n'
    'a=mid:1\r\n'
    'a=inactive\r\n'
    'm=audio 9 UDP/TLS/RTP/SAVPF 111\r\n'
    'a=mid:4\r\n'
    'a=recvonly\r\n';

List<Map<String, dynamic>> _stats({String dtls = 'connected', int sent = 500, int received = 480}) => [
      {'id': 'T01', 'type': 'transport', 'dtlsState': dtls, 'tlsVersion': 'FEFD', 'dtlsCipher': 'TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256', 'srtpCipher': 'AES_CM_128_HMAC_SHA1_80', 'selectedCandidatePairId': 'CP1', 'selectedCandidatePairChanges': 1},
      {'id': 'CP1', 'type': 'candidate-pair', 'state': 'succeeded', 'nominated': true, 'localCandidateId': 'L1', 'remoteCandidateId': 'R1', 'currentRoundTripTime': 0.042, 'bytesSent': 12345, 'bytesReceived': 23456, 'requestsSent': 10, 'responsesReceived': 9, 'consentRequestsSent': 4},
      {'id': 'CP2', 'type': 'candidate-pair', 'state': 'failed', 'localCandidateId': 'L2', 'remoteCandidateId': 'R1'},
      {'id': 'L1', 'type': 'local-candidate', 'candidateType': 'srflx', 'protocol': 'udp', 'address': '198.51.100.77', 'port': 41000, 'networkType': 'wifi'},
      {'id': 'L2', 'type': 'local-candidate', 'candidateType': 'host', 'protocol': 'udp', 'address': '192.0.2.44', 'port': 50000},
      {'id': 'L3', 'type': 'local-candidate', 'candidateType': 'relay', 'protocol': 'udp', 'relayProtocol': 'tcp', 'address': '203.0.113.9', 'port': 3478},
      {'id': 'R1', 'type': 'remote-candidate', 'candidateType': 'host', 'protocol': 'udp', 'address': '203.0.113.200', 'port': 3479},
      {'id': 'C111', 'type': 'codec', 'mimeType': 'audio/opus', 'payloadType': 111, 'sdpFmtpLine': 'minptime=10;useinbandfec=1;usedtx=1'},
      {'id': 'OA', 'type': 'outbound-rtp', 'kind': 'audio', 'mid': '0', 'ssrc': 1111, 'packetsSent': sent, 'bytesSent': sent * 60, 'retransmittedPacketsSent': 0, 'nackCount': 0, 'codecId': 'C111', 'mediaSourceId': 'MS1', 'remoteId': 'RIA'},
      {'id': 'MS1', 'type': 'media-source', 'kind': 'audio', 'audioLevel': 0.02, 'totalAudioEnergy': 1.5, 'totalSamplesDuration': 10.2},
      {'id': 'RIA', 'type': 'remote-inbound-rtp', 'kind': 'audio', 'localId': 'OA', 'packetsLost': 3, 'fractionLost': 0.0, 'roundTripTime': 0.04},
      {'id': 'IA', 'type': 'inbound-rtp', 'kind': 'audio', 'mid': '4', 'ssrc': 2222, 'packetsReceived': received, 'packetsLost': 2, 'jitter': 0.003, 'totalSamplesReceived': 480000, 'concealedSamples': 960, 'audioLevel': 0.1, 'codecId': 'C111'},
    ];

DiagInput _input({List<Map<String, dynamic>>? stats, Map<String, dynamic>? server, String? serverError}) => DiagInput(
      header: {'app': '4.2.3 android', 'room': 'call:12 (call with burak)'},
      stats: stats ?? _stats(),
      transceivers: [
        DiagTransceiver(mid: '0', kind: 'audio', direction: 'sendonly', currentDirection: 'sendonly', label: 'microphone', trackId: 'mic-1', trackEnabled: true, trackMuted: false),
        DiagTransceiver(mid: '1', kind: 'video', direction: 'sendonly', currentDirection: 'inactive', label: 'camera'),
        DiagTransceiver(mid: '4', kind: 'audio', direction: 'recvonly', currentDirection: 'recvonly', label: 'burak audio'),
      ],
      flags: {'micGate.applied': true, 'micHealth.problem': '', 'telecom.enabled': true, 'audioRoute': 'earpiece'},
      server: server,
      serverError: serverError,
      events: ['12:00:00.000 join call:12', '12:00:00.200 offer sent: 0:audio/sendonly'],
      localSdp: _offer,
      localType: 'offer',
      remoteSdp: _offer.replaceAll('a=sendonly', 'a=recvonly'),
      remoteType: 'answer',
    );

void main() {
  test('the report holds the connection, every line and the app state', () {
    final r = buildDiagReport(_input(), micMid: '0');
    for (final s in [
      'dtlsState=connected',
      'tlsVersion=FEFD',
      'srtpCipher=AES_CM_128_HMAC_SHA1_80',
      'selectedCandidatePairChanges=1',
      'local:  srflx udp 198.51.100.x:41000 network=wifi',
      'remote: host udp 203.0.113.x:3479',
      'currentRoundTripTime=0.0420',
      'consentRequestsSent=4',
      'host/udp=1 relay/udp(tcp)=1 srflx/udp=1',
      '#0 mid=0 audio (microphone) direction=sendonly currentDirection=sendonly',
      'sender track=mic-1 enabled=true muted=false',
      'codec mimeType=audio/opus payloadType=111 sdpFmtpLine=minptime=10;useinbandfec=1;usedtx=1',
      'outbound-rtp ssrc=1111 packetsSent=500',
      'media-source audioLevel=0.0200 totalAudioEnergy=1.50 totalSamplesDuration=10.20',
      'remote-inbound-rtp packetsLost=3',
      '#1 mid=1 video (camera) direction=sendonly currentDirection=inactive',
      '#2 mid=4 audio (burak audio)',
      'inbound-rtp ssrc=2222 packetsReceived=480 packetsLost=2',
      'concealedSamples=960',
      'micGate.applied=true',
      'telecom.enabled=true',
      '12:00:00.200 offer sent',
      '[last local description] (offer)',
      '[last remote description] (answer)',
      '(not asked)',
    ]) {
      expect(r, contains(s));
    }
  });

  test('no full address, ICE password or fingerprint gets into the report', () {
    final r = buildDiagReport(_input());
    for (final secret in ['198.51.100.77', '192.0.2.44', '203.0.113.200', '203.0.113.9', 'supersecretpassword', 'AB:CD:EF', '2001:db8:aa:bb:1:2']) {
      expect(r, isNot(contains(secret)), reason: secret);
    }
    expect(r, contains('a=ice-pwd:<redacted>'));
    expect(r, contains('a=fingerprint:sha-256 <redacted>'));
    expect(r, contains('typ srflx raddr 192.0.2.x'));
    expect(r, contains('2001:db8:aa:bb::x 50001 typ host'));
  });

  test("the server's view is summed up, others without addresses", () {
    final server = {
      'room': 'call:12',
      'server_version': '4.2.3',
      'peer': true,
      'you': {
        'ice_state': 'connected',
        'dtls': true,
        'dtls_connected_ms': 480,
        'candidate': {'protocol': 'udp', 'address': '198.51.100.x:41000', 'scope': 'public'},
        'packets': {'stun': 40, 'dtls': 6, 'rtp': 0, 'rtcp': 2, 'other': 0},
        'rtp_streams': <dynamic>[],
        'audio': {'frames': 0, 'bytes': 0, 'dropped': 0},
        'video': {'frames': 0, 'bytes': 0},
        'to_others': <dynamic>[],
        'to_you': {'audio': 900, 'video': 0},
        'red': true,
        'codecs': 'audio: 63 red/48000/2, 111 opus/48000/2',
      },
      'others': [
        {'user': 'burak', 'muted': false, 'dtls': true, 'audio_frames': 950, 'video_frames': 0, 'to_you': {'audio': 900, 'video': 0}},
      ],
    };
    final r = buildDiagReport(_input(server: server));
    expect(r, contains('server_version=4.2.3 peer=true'));
    expect(r, contains('you: candidate udp 198.51.100.x:41000 (public)'));
    expect(r, contains('you: packets stun=40 dtls=6 rtp=0'));
    expect(r, contains('you: forwarded to you audio=900 video=0'));
    expect(r, contains('other burak: muted=false dtls=true audio_frames=950'));
    final d = ServerDiag.from(server)!;
    expect((d.peer, d.audioFromYou, d.audioToYou, d.dtls), (true, 0, 900, true));
    expect(ServerDiag.from({'peer': false})!.peer, isFalse);
    expect(ServerDiag.from(null), isNull);
    expect(buildDiagReport(_input(serverError: 'server does not support voice.diag')), contains('(unavailable: server does not support voice.diag)'));
  });

  test('StatsDigest finds the selected pair, DTLS and the microphone line', () {
    final d = StatsDigest(_stats(dtls: 'connecting', sent: 77, received: 5), micMid: '0');
    expect(d.dtlsState, 'connecting');
    expect(d.micPacketsSent, 77);
    expect(d.inAudioPackets, 5);
    expect(d.localCandidate?['candidateType'], 'srflx');
    // Without a transport report: the nominated, succeeded pair.
    final e = StatsDigest(_stats().where((r) => r['type'] != 'transport').toList());
    expect(e.selectedPair?['id'], 'CP1');
    expect(e.dtlsState, isNull);
    // Nothing at all: the report still builds.
    expect(buildDiagReport(DiagInput(header: const {}, stats: const [])), contains('[selected candidate pair]\n(none)'));
  });

  test('helpers: masking, SDP summary, the event ring', () {
    expect(maskIp('10.1.2.3'), '10.1.2.x');
    expect(maskIp('abcd-1234.local'), 'mdns');
    expect(maskIp('::ffff:192.0.2.1'), '192.0.2.x');
    expect(maskIp('fe80::1'), 'fe80:0:0:0::x');
    expect(sdpSummary(_offer), '0:audio/sendonly 1:video/rejected 4:audio/recvonly');
    final log = VoiceEventLog(capacity: 3);
    for (var i = 0; i < 5; i++) {
      log.add('e$i', at: DateTime(2026, 12, 24, 9, 5, 7, 42));
    }
    expect(log.length, 3);
    expect(log.last(2), ['09:05:07.042 e3', '09:05:07.042 e4']);
    log.clear();
    expect(log.last(20), isEmpty);
  });
}
