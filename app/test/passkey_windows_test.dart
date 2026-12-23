import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/passkey_io.dart';

/// Windows passkeys (karar 0061 D.8): what the app hands to webauthn.dll.
void main() {
  test('the client data names the connected server as origin', () {
    final cd = jsonDecode(utf8.decode(windowsClientData('webauthn.get', 'q9-_x', 'chat.magnup.com'))) as Map;
    expect(cd, {'type': 'webauthn.get', 'challenge': 'q9-_x', 'origin': 'https://chat.magnup.com', 'crossOrigin': false});
    expect(windowsOrigin('Chat.Magnup.com:8443'), 'https://chat.magnup.com:8443');
    expect(windowsOrigin('https://chat.magnup.com:443/'), 'https://chat.magnup.com');
    // The type comes first, as browsers write it.
    expect(utf8.decode(windowsClientData('webauthn.create', 'a', 'x.org')).startsWith('{"type":"webauthn.create"'), isTrue);
  });

  test('create arguments from webauthn-rs options', () {
    final a = windowsCreateArgs({
      'rp': {'id': 'chat.magnup.com', 'name': 'Magnup'},
      'user': {'id': 'AQID', 'name': 'deniz', 'displayName': 'Deniz'},
      'challenge': 'Y2hhbA',
      'pubKeyCredParams': [
        {'type': 'public-key', 'alg': -7},
        {'type': 'public-key', 'alg': -257},
      ],
      'timeout': 300000,
      'excludeCredentials': [
        {'type': 'public-key', 'id': 'BAUG'},
      ],
      'authenticatorSelection': {'residentKey': 'preferred', 'requireResidentKey': false, 'userVerification': 'required'},
      'attestation': 'none',
    }, 'chat.magnup.com');
    expect(a['rpId'], 'chat.magnup.com');
    expect(a['rpName'], 'Magnup');
    expect(a['userId'], Uint8List.fromList([1, 2, 3]));
    expect(a['userName'], 'deniz');
    expect(a['userDisplayName'], 'Deniz');
    expect(a['algs'], [-7, -257]);
    expect(a['exclude'], [Uint8List.fromList([4, 5, 6])]);
    expect(a['uv'], 1);
    expect(a['residentKey'], 'preferred');
    expect(a['attestation'], 1);
    expect(a['attachment'], 0);
    expect(a['timeout'], 300000);
  });

  test('get arguments, with and without a name', () {
    final named = windowsGetArgs({
      'rpId': 'chat.magnup.com',
      'challenge': 'Y2hhbA',
      'allowCredentials': [
        {'type': 'public-key', 'id': 'BAUG'},
      ],
      'userVerification': 'required',
    }, 'chat.magnup.com');
    expect(named['rpId'], 'chat.magnup.com');
    expect(named['allow'], [Uint8List.fromList([4, 5, 6])]);
    expect(named['uv'], 1);
    final nameless = windowsGetArgs({'rpId': 'chat.magnup.com', 'challenge': 'Y2hhbA', 'allowCredentials': []}, 'chat.magnup.com');
    expect(nameless['allow'], isEmpty);
  });
}
