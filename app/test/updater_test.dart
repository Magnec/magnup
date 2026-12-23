import 'dart:convert';
import 'dart:io';

import 'package:cryptography/cryptography.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/updater.dart';

List<int> _hex(String h) => [for (var i = 0; i < h.length; i += 2) int.parse(h.substring(i, i + 2), radix: 16)];

void main() {
  test('versions compare as numbers', () {
    expect(compareVersions('1.10.0', '1.9.9') > 0, isTrue);
    expect(compareVersions('2.0.0', '2.0.0'), 0);
    expect(compareVersions('1.6.0', '2.0.0') < 0, isTrue);
  });

  final list = '{"version": "2.0.0", "notes": "https://magnup.com/changelog", "files": ['
      '{"name": "magnup_client-2.0.0-linux-amd64.deb", "size": 22000000, "sha256": "${'ab' * 32}"},'
      '{"name": "magnup_client-1.6.0-linux-amd64.deb", "size": 1, "sha256": "${'cd' * 32}"},'
      '{"name": "magnup_client-2.0.0-android-arm64.apk", "size": 1, "sha256": "${'ef' * 32}"}]}';

  test('offers the newer .deb', () {
    final u = parseVersions(list, '1.6.0')!;
    expect(u.version, '2.0.0');
    expect(u.file, 'magnup_client-2.0.0-linux-amd64.deb');
    expect(u.url.toString(), 'https://magnup.com/download/magnup_client-2.0.0-linux-amd64.deb');
  });

  test('nothing when up to date or without a checksum', () {
    expect(parseVersions(list, '2.0.0'), isNull);
    expect(parseVersions('{"version": "3.0.0", "files": [{"name": "magnup_client-3.0.0-linux-amd64.deb"}]}', '2.0.0'), isNull);
  });

  test('a file name with a folder in it is refused', () {
    final bad = '{"version": "3.0.0", "files": [{"name": "../../x-3.0.0-linux-amd64.deb", "sha256": "${'ab' * 32}"}]}';
    expect(parseVersions(bad, '2.0.0'), isNull);
  });

  test('sha256 hex', () async {
    expect(await sha256Hex('abc'.codeUnits), 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
  });

  group('release signature', () {
    test('RFC 8032 test 1 (raw 64-byte signature, raw 32-byte key)', () async {
      final pub = _hex('d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a');
      final sig = _hex('e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b');
      expect(await verifyReleaseSignature(const [], sig, pub), isTrue);
      expect(await verifyReleaseSignature(const [0], sig, pub), isFalse);
      expect(releasePublicKey(base64.encode(pub)), pub);
    });

    test('throwaway key: good, tampered, wrong key, base64 .sig, garbage', () async {
      final algo = Ed25519();
      final kp = await algo.newKeyPair();
      final pub = (await kp.extractPublicKey()).bytes;
      final other = (await (await algo.newKeyPair()).extractPublicKey()).bytes;
      final data = List<int>.generate(100000, (i) => i * 7 & 0xff);
      final sig = (await algo.sign(data, keyPair: kp)).bytes;
      expect(await verifyReleaseSignature(data, sig, pub), isTrue);
      expect(await verifyReleaseSignature(utf8.encode(base64.encode(sig)), sig, pub), isFalse);
      expect(await verifyReleaseSignature(ascii.encode('${base64.encode(sig)}\n'), sig, pub), isFalse);
      expect(await verifyReleaseSignature(data, ascii.encode('${base64.encode(sig)}\n'), pub), isTrue);
      final bad = [...data]..[500] ^= 1;
      expect(await verifyReleaseSignature(bad, sig, pub), isFalse);
      expect(await verifyReleaseSignature(data, sig, other), isFalse);
      expect(await verifyReleaseSignature(data, sig, null), isFalse);
      expect(await verifyReleaseSignature(data, sig.sublist(1), pub), isFalse);
      expect(await verifyReleaseSignature(data, List.filled(5000, 65), pub), isFalse);
    });

    test('release key: absent or malformed means no automatic install', () {
      expect(releasePublicKey(''), isNull);
      expect(releasePublicKey('not base64!'), isNull);
      expect(releasePublicKey(base64.encode(List.filled(31, 1))), isNull);
      // Tests are built without --dart-define=MAGNUP_RELEASE_PUBKEY.
      expect(canAutoInstall, isFalse);
      expect(parseVersions(list, '1.6.0')!.sigUrl.toString(), 'https://magnup.com/download/magnup_client-2.0.0-linux-amd64.deb.sig');
    });

    // The tools of docs/SURUM-IMZA.md (openssl): a key made and used the way the packaging
    // scripts do it verifies here. The throwaway key lives only in a temporary folder.
    test('openssl-made key and signature verify', () async {
      final which = await Process.run('sh', ['-c', 'command -v openssl']);
      if (which.exitCode != 0) {
        markTestSkipped('openssl not installed');
        return;
      }
      final dir = await Directory.systemTemp.createTemp('magnup-imza-test-');
      try {
        final key = '${dir.path}/k.pem', file = '${dir.path}/f.deb';
        await File(file).writeAsBytes(List<int>.generate(70000, (i) => i * 13 & 0xff));
        Future<void> sh(String cmd) async {
          final r = await Process.run('sh', ['-c', cmd]);
          expect(r.exitCode, 0, reason: '${r.stderr}');
        }
        await sh('openssl genpkey -algorithm ed25519 -out "$key"');
        await sh('openssl pkeyutl -sign -rawin -inkey "$key" -in "$file" -out "$file.sig"');
        final pubB64 = (await Process.run('sh', ['-c', 'openssl pkey -in "$key" -pubout -outform DER | tail -c 32 | base64'])).stdout as String;
        final pub = releasePublicKey(pubB64);
        expect(pub, isNotNull);
        final data = await File(file).readAsBytes();
        final sig = await File('$file.sig').readAsBytes();
        expect(await verifyReleaseSignature(data, sig, pub), isTrue);
        expect(await verifyReleaseSignature([...data, 0], sig, pub), isFalse);
      } finally {
        await dir.delete(recursive: true);
      }
    });
  });
}
