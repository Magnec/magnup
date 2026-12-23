import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/passkey.dart';

/// A server may ask only for its own passkeys (no relaying another server's).
void main() {
  test('rpId must be the server host or a parent domain of it', () {
    expect(rpIdAllowed('chat.magnup.com', 'chat.magnup.com'), isTrue);
    expect(rpIdAllowed('chat.magnup.com', 'https://chat.magnup.com:8443/'), isTrue);
    expect(rpIdAllowed('magnup.com', 'chat.magnup.com'), isTrue);
    expect(rpIdAllowed('chat.magnup.com', 'evil.example'), isFalse);
    expect(rpIdAllowed('other.magnup.com', 'chat.magnup.com'), isFalse);
    expect(rpIdAllowed('com', 'chat.magnup.com'), isFalse);
    expect(rpIdAllowed('xmagnup.com', 'chat.magnup.com'), isFalse);
    expect(rpIdAllowed('', 'chat.magnup.com'), isFalse);
  });

  test('sign-in options for another server are refused', () {
    final opts = {
      'publicKey': {'rpId': 'chat.magnup.com', 'challenge': 'abc'}
    };
    expect(() => bindPasskeyOptions(opts, 'evil.example', create: false), throwsA(isA<PasskeyError>()));
    final ok = bindPasskeyOptions(opts, 'chat.magnup.com', create: false);
    expect((ok['publicKey'] as Map)['rpId'], 'chat.magnup.com');
  });

  test('a missing rpId becomes the server host', () {
    final ok = bindPasskeyOptions({'publicKey': {'challenge': 'abc'}}, 'https://chat.magnup.com', create: false);
    expect((ok['publicKey'] as Map)['rpId'], 'chat.magnup.com');
  });

  test('creating a passkey for another server is refused', () {
    final opts = {
      'publicKey': {
        'rp': {'id': 'chat.magnup.com', 'name': 'Magnup'},
        'challenge': 'abc'
      }
    };
    expect(() => bindPasskeyOptions(opts, 'evil.example', create: true), throwsA(isA<PasskeyError>()));
    expect(((bindPasskeyOptions(opts, 'chat.magnup.com', create: true)['publicKey'] as Map)['rp'] as Map)['id'], 'chat.magnup.com');
    expect(() => passkeyGet(const {'publicKey': {'rpId': 'chat.magnup.com', 'challenge': 'x'}}, serverHost: 'evil.example'), throwsA(isA<PasskeyError>()));
  });
}
