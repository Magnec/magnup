// Decrypted attachments: the in-memory cache needs the file key, and on disk they go
// into a folder only this user can open.

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/e2ee_protocol.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/core/plat/plat_io.dart' as plat_io;
import 'package:magnup/ui/e2ee_media.dart';

void main() {
  test('the decrypted-file cache key includes the file key, not only the server id', () {
    Attachment att(String k) => Attachment(id: 'ek1', url: 'https://x/ek1', name: 'a.jpg', size: 1, mime: 'image/jpeg', enc: {'k': k, 'np': 'bnA=', 'cs': 65536});
    expect(e2eeCacheKey(att('a2V5MQ==')), isNot(e2eeCacheKey(att('a2V5Mg=='))));
    expect(e2eeCacheKey(att('a2V5MQ==')), e2eeCacheKey(att('a2V5MQ==')));
  });

  test('decrypted files go into a new private folder (0700) under the temporary folder', () async {
    final base = await Directory.systemTemp.createTemp('magnup-test-');
    try {
      final a = await plat_io.openFilesDir(base);
      final b = await plat_io.openFilesDir(base);
      expect(a.path, isNot(b.path), reason: 'not a fixed, guessable name');
      expect(a.path.split(Platform.pathSeparator).last, startsWith('magnup-acik-'));
      if (Platform.isLinux || Platform.isMacOS) expect(a.statSync().mode & 0x1ff, 0x1c0);
    } finally {
      base.deleteSync(recursive: true);
    }
  });

  test('an encrypted download stops past the size the message names', () async {
    final plain = List<int>.generate(200 * 1024 + 5, (i) => i & 0xff);
    final (data, key) = await encryptFile(plain);
    final enc = {...key, 'size': plain.length};
    final limit = encryptedSizeLimit(enc);
    expect(limit, greaterThanOrEqualTo(data.length));
    expect(limit, lessThan(data.length + 8192));
    expect(encryptedSizeLimit({'k': 'x'}), 1 << 30, reason: 'no size: the hard cap');
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((r) {
      r.response.add(data);
      r.response.close();
    });
    try {
      final uri = Uri.parse('http://127.0.0.1:${server.port}/ek');
      expect(await plat_io.httpGetBytes(uri, maxBytes: limit), data);
      expect(await plat_io.httpGetBytes(uri, maxBytes: 1000), isNull);
    } finally {
      await server.close(force: true);
    }
  });
}
