// Passkeys in the web app: the browser's navigator.credentials (WebAuthn).

import 'dart:convert';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';
import 'dart:typed_data';

import 'package:web/web.dart' as web;

import 'passkey.dart';
import '../l10n/l10n.dart';

@JS('JSON.parse')
external JSObject _parse(JSString s);

/// Whether this browser can use passkeys (WebAuthn in a secure context).
bool get passkeysSupported => web.window.isSecureContext && globalContext.has('PublicKeyCredential');

/// Nothing to ask in a browser (see the app's passkey_io.dart).
Future<void> passkeysInit() async {}

Uint8List _bytes(String b64url) => base64Url.decode(base64Url.normalize(b64url));

String _b64(JSAny? buffer) {
  if (buffer == null) return '';
  final bytes = (buffer as JSArrayBuffer).toDart.asUint8List();
  return base64Url.encode(bytes).replaceAll('=', '');
}

/// The server's JSON with the binary fields as the browser wants them.
JSObject _options(Map<String, dynamic> pk) {
  final o = _parse(jsonEncode(pk).toJS);
  o['challenge'] = _bytes(pk['challenge'] as String).toJS;
  final user = o['user'] as JSObject?;
  if (user != null) user['id'] = _bytes((pk['user'] as Map)['id'] as String).toJS;
  for (final key in ['excludeCredentials', 'allowCredentials']) {
    final list = pk[key] as List?;
    if (list == null) continue;
    final arr = o[key] as JSArray<JSObject>;
    for (var i = 0; i < list.length; i++) {
      arr.toDart[i]['id'] = _bytes((list[i] as Map)['id'] as String).toJS;
    }
  }
  return o;
}

Never _fail(Object e) {
  final name = e is JSObject && e.has('name') ? '${(e['name'] as JSString?)?.toDart}' : '';
  if (name == 'NotAllowedError' || name == 'AbortError') throw const PasskeyCancelled();
  if (name == 'InvalidStateError') throw PasskeyError(l10n.passkeyExists);
  if (name == 'SecurityError') throw PasskeyError(l10n.passkeyWrongAddress);
  throw PasskeyError(l10n.passkeyFailedCode(name));
}

/// Makes a passkey for `options` (`{publicKey: …}` from the server at `serverHost`, whose
/// relying party it must be). Returns the answer.
Future<Map<String, dynamic>> passkeyCreate(Map<String, dynamic> options, {required String serverHost}) async {
  options = bindPasskeyOptions(options, serverHost, create: true);
  final pk = (options['publicKey'] as Map).cast<String, dynamic>();
  final JSObject cred;
  try {
    final arg = JSObject()..['publicKey'] = _options(pk);
    final r = await web.window.navigator.credentials.create(arg as web.CredentialCreationOptions).toDart;
    if (r == null) throw const PasskeyCancelled();
    cred = r as JSObject;
  } on PasskeyCancelled {
    rethrow;
  } catch (e) {
    _fail(e);
  }
  final resp = cred['response'] as JSObject;
  final transports = resp.has('getTransports') ? (resp.callMethod<JSArray<JSString>>('getTransports'.toJS)).toDart.map((t) => t.toDart).toList() : <String>[];
  return {
    'id': (cred['id'] as JSString).toDart,
    'rawId': _b64(cred['rawId']),
    'type': 'public-key',
    'extensions': <String, dynamic>{},
    'response': {
      'clientDataJSON': _b64(resp['clientDataJSON']),
      'attestationObject': _b64(resp['attestationObject']),
      'transports': transports,
    },
  };
}

/// Signs in with a passkey for `options` (`{publicKey: …}` from the server at
/// `serverHost`, whose relying party it must be).
Future<Map<String, dynamic>> passkeyGet(Map<String, dynamic> options, {required String serverHost}) async {
  options = bindPasskeyOptions(options, serverHost, create: false);
  final pk = (options['publicKey'] as Map).cast<String, dynamic>();
  final JSObject cred;
  try {
    final arg = JSObject()..['publicKey'] = _options(pk);
    final r = await web.window.navigator.credentials.get(arg as web.CredentialRequestOptions).toDart;
    if (r == null) throw const PasskeyCancelled();
    cred = r as JSObject;
  } on PasskeyCancelled {
    rethrow;
  } catch (e) {
    _fail(e);
  }
  final resp = cred['response'] as JSObject;
  final handle = resp['userHandle'];
  return {
    'id': (cred['id'] as JSString).toDart,
    'rawId': _b64(cred['rawId']),
    'type': 'public-key',
    'extensions': <String, dynamic>{},
    'response': {
      'clientDataJSON': _b64(resp['clientDataJSON']),
      'authenticatorData': _b64(resp['authenticatorData']),
      'signature': _b64(resp['signature']),
      if (handle != null && !handle.isUndefinedOrNull) 'userHandle': _b64(handle),
    },
  };
}
