import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/links.dart';
import 'package:magnup/core/net_limits.dart';
import 'package:magnup/core/notifier.dart';

/// Limits on what servers send (replies, notification text).
void main() {
  group('readCapped', () {
    test('reads a small reply', () async {
      final b = await readCapped(Stream.fromIterable([
        [1, 2],
        [3]
      ]), max: 10, timeout: const Duration(seconds: 1));
      expect(b, [1, 2, 3]);
    });

    test('stops at the size limit', () async {
      final s = Stream<List<int>>.periodic(Duration.zero, (_) => List.filled(100, 0));
      await expectLater(readCapped(s, max: 1000, timeout: const Duration(seconds: 5)), throwsA(isA<TooLargeException>()));
    });

    test('stops at the deadline when the body never ends', () async {
      final c = StreamController<List<int>>();
      c.add([1]);
      await expectLater(readCapped(c.stream, max: 1000, timeout: const Duration(milliseconds: 50)), throwsA(isA<TimeoutException>()));
      await c.close();
    });
  });

  test('notification body markup is escaped', () {
    expect(escapeNotificationMarkup('<a href="file:///x">hi</a> & <img src="/y"/>'),
        '&lt;a href=&quot;file:///x&quot;&gt;hi&lt;/a&gt; &amp; &lt;img src=&quot;/y&quot;/&gt;');
  });

  test('background notifications are told apart per account', () {
    expect(details('magnup:a', tag: 'magnup:a').android?.tag, 'magnup:a');
  });

  test('only web addresses from servers are opened or played', () {
    for (final ok in ['https://chat.example/f/1.png', 'http://radio.example:8000/live']) {
      expect(isWebUrl(ok), isTrue, reason: ok);
    }
    for (final bad in [
      'intent://scan/#Intent;scheme=zxing;end',
      'file:///etc/passwd',
      'magnup://call?answer=1',
      'smb://host/share',
      'javascript:alert(1)',
      'tel:123',
      'https://',
      '',
      null,
    ]) {
      expect(isWebUrl(bad), isFalse, reason: bad);
    }
  });

  test('opening a non-web address does nothing', () async {
    expect(await openWebUrl('file:///etc/passwd'), isFalse);
    expect(await openWebUrl('intent://x#Intent;end'), isFalse);
  });

  test('local network hosts are recognised (previews wait for a click)', () {
    for (final h in ['192.168.1.1', '10.0.0.5', '172.20.1.1', '127.0.0.1', '169.254.1.1', '100.64.0.1', '[::1]', 'fe80::1', 'fd00::2', 'router', 'printer.local', 'nas.lan', '2130706433', 'localhost', '0.0.0.0']) {
      expect(isLocalNetworkHost(h), isTrue, reason: h);
    }
    for (final h in ['example.com', 'i.imgur.com', '8.8.8.8', '172.32.0.1', '2606:4700::1111']) {
      expect(isLocalNetworkHost(h), isFalse, reason: h);
    }
  });
}
