// Karar 0058 (PROTOCOL §37): the push gateway's WNS toasts open the Windows app with
// `magnup://` links. The link below is exactly what magnup-push builds (see its test
// `toasts_carry_fixed_words_and_escaped_names`), so the gateway and the app agree.

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/call_push.dart';
import 'package:magnup/core/voice.dart' show isLoopbackInput;
import 'package:magnup/core/windows_shell.dart';

void main() {
  const key = 'AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA';

  test('a call toast link carries the call and a mac that checks', () {
    const link = 'magnup://call?type=call&call_id=42&from=ayse&video=true&server=https%3A%2F%2Fchat.example.org'
        '&mac=fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew&action=answer';
    final l = MagnupLink.parse(link)!;
    expect(l.kind, 'call');
    expect(l.action, 'answer');
    final p = l.call!;
    expect(p.callId, 42);
    expect(p.from, 'ayse');
    expect(p.video, isTrue);
    expect(p.server, 'https://chat.example.org');
    expect(callMacOk(key, p), isTrue, reason: 'PROTOCOL §36 test vector');
    expect(accountForCallMac(p, {'hesap': key}), 'hesap');
  });

  test('a changed field or a forged link does not check', () {
    const forged = 'magnup://call?type=call&call_id=43&from=ayse&video=true&server=https%3A%2F%2Fchat.example.org'
        '&mac=fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew&action=answer';
    expect(callMacOk(key, MagnupLink.parse(forged)!.call!), isFalse);
    // `type` cannot be changed through the link: a call link is always a ring.
    const ended = 'magnup://call?type=call_end&call_id=42&server=https%3A%2F%2Fchat.example.org'
        '&mac=4aMDNuF_twM9lRJApA8Q2BtzxCz672gSwLeJfcxVlHU&action=decline';
    final p = MagnupLink.parse(ended)!.call!;
    expect(p.type, 'call');
    expect(callMacOk(key, p), isFalse);
  });

  test('open links, unknown actions and other schemes', () {
    final o = MagnupLink.parse('magnup://open?server=https%3A%2F%2Fchat.example.org')!;
    expect(o.kind, 'open');
    expect(o.server, 'https://chat.example.org');
    expect(o.call, isNull);
    expect(MagnupLink.parse('magnup:call?call_id=1&action=format-disk')!.action, 'open');
    expect(MagnupLink.parse('https://magnup.com/call?call_id=1'), isNull);
    expect(MagnupLink.parse('magnup://settings'), isNull);
    expect(MagnupLink.parse('::'), isNull);
  });

  test('tray menu items for the native side', () {
    const item = TrayItem('status', 'Durum', children: [TrayItem('status.dnd', 'Rahatsız etme', checked: true)]);
    final m = item.toMap();
    expect(m['id'], 'status');
    expect((m['children'] as List).single, containsPair('checked', true));
    expect(const TrayItem.separator().toMap()['separator'], isTrue);
  });

  test('loopback inputs on Linux and Windows', () {
    expect(isLoopbackInput('Monitor of Built-in Audio'), isTrue);
    expect(isLoopbackInput('Stereo Mix (Realtek(R) Audio)'), isTrue);
    expect(isLoopbackInput('Microphone (USB Audio)'), isFalse);
  });
}
