// Passkeys outside the browser: Android's Credential Manager (through `passkeys_android`),
// and on Windows the system's own WebAuthn (Windows Hello and security keys, through the
// runner's "magnup/passkeys" channel, app/windows/runner/passkeys_win.cpp).

import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:passkeys_android/passkeys_android.dart';
import 'package:passkeys_platform_interface/types/types.dart';

import 'passkey.dart';
import '../l10n/l10n.dart';

const _winChannel = MethodChannel('magnup/passkeys');

/// The Windows WebAuthn API version (0: none, or not asked yet; see [passkeysInit]).
int _winApi = 0;

/// Whether this device can use passkeys at all.
bool get passkeysSupported => Platform.isAndroid || (Platform.isWindows && _winApi > 0);

/// Asks the platform once whether passkeys work here (Windows: whether webauthn.dll is
/// there, Windows 10 1903 and later). Called at start; elsewhere nothing to ask.
Future<void> passkeysInit() async {
  if (!Platform.isWindows) return;
  try {
    _winApi = await _winChannel.invokeMethod<int>('available') ?? 0;
  } catch (_) {
    _winApi = 0;
  }
}

Never _fail(Object e) {
  final text = e is PlatformException ? '${e.code} ${e.message}' : '$e';
  final t = text.toLowerCase();
  if (t.contains('cancel') || t.contains('no credential') || t.contains('nocredential') || t.contains('no_credential')) {
    throw const PasskeyCancelled();
  }
  if (t.contains('domain') || t.contains('rp id') || t.contains('rpid') || t.contains('asset')) {
    throw PasskeyError(l10n.passkeyNotConfiguredAndroid);
  }
  throw PasskeyError(l10n.passkeyFailedText(text));
}

/// Makes a passkey for `options` (`{publicKey: …}` from the server at `serverHost`, whose
/// relying party it must be). Returns the answer.
Future<Map<String, dynamic>> passkeyCreate(Map<String, dynamic> options, {required String serverHost}) async {
  options = bindPasskeyOptions(options, serverHost, create: true);
  if (!passkeysSupported) throw PasskeyError(l10n.passkeyUnsupported);
  final pk = (options['publicKey'] as Map).cast<String, dynamic>();
  if (Platform.isWindows) return _winCreate(pk, serverHost);
  try {
    final req = RegisterRequestType.fromJson(pk);
    final r = await PasskeysAndroid().register(req);
    return r.toJson();
  } on PasskeyCancelled {
    rethrow;
  } catch (e) {
    _fail(e);
  }
}

/// Signs in with a passkey for `options` (`{publicKey: …}` from the server at
/// `serverHost`, whose relying party it must be).
Future<Map<String, dynamic>> passkeyGet(Map<String, dynamic> options, {required String serverHost}) async {
  options = bindPasskeyOptions(options, serverHost, create: false);
  if (!passkeysSupported) throw PasskeyError(l10n.passkeyUnsupported);
  final pk = (options['publicKey'] as Map).cast<String, dynamic>();
  if (Platform.isWindows) return _winGet(pk, serverHost);
  try {
    final req = AuthenticateRequestType.fromJson(pk);
    final r = await PasskeysAndroid().authenticate(req);
    return r.toJson();
  } on PasskeyCancelled {
    rethrow;
  } catch (e) {
    _fail(e);
  }
}

// ---------------------------------------------------------------- Windows

Uint8List _bytes(String b64url) => base64Url.decode(base64Url.normalize(b64url));

String _b64(Object? bytes) => bytes is Uint8List && bytes.isNotEmpty ? base64Url.encode(bytes).replaceAll('=', '') : '';

Future<Map<String, dynamic>> _winCreate(Map<String, dynamic> pk, String serverHost) async {
  final p = windowsCreateArgs(pk, serverHost);
  final Map<Object?, Object?> r;
  try {
    r = await _winChannel.invokeMapMethod<Object?, Object?>('create', p) ?? const {};
  } on PlatformException catch (e) {
    _winFail(e);
  }
  final id = _b64(r['credentialId']);
  final transport = _transportName((r['transport'] as int?) ?? 0);
  return {
    'id': id,
    'rawId': id,
    'type': 'public-key',
    'extensions': <String, dynamic>{},
    'response': {
      'clientDataJSON': _b64(p['clientData']),
      'attestationObject': _b64(r['attestationObject']),
      'transports': [if (transport != null) transport],
    },
  };
}

Future<Map<String, dynamic>> _winGet(Map<String, dynamic> pk, String serverHost) async {
  final p = windowsGetArgs(pk, serverHost);
  final Map<Object?, Object?> r;
  try {
    r = await _winChannel.invokeMapMethod<Object?, Object?>('get', p) ?? const {};
  } on PlatformException catch (e) {
    _winFail(e);
  }
  final id = _b64(r['credentialId']);
  final handle = _b64(r['userHandle']);
  return {
    'id': id,
    'rawId': id,
    'type': 'public-key',
    'extensions': <String, dynamic>{},
    'response': {
      'clientDataJSON': _b64(p['clientData']),
      'authenticatorData': _b64(r['authenticatorData']),
      'signature': _b64(r['signature']),
      if (handle.isNotEmpty) 'userHandle': handle,
    },
  };
}

/// Windows' error names are the W3C ones a browser gives.
Never _winFail(PlatformException e) {
  switch (e.code) {
    case 'NotAllowedError':
      throw const PasskeyCancelled();
    case 'InvalidStateError':
      throw PasskeyError(l10n.passkeyExists);
    case 'unavailable':
      throw PasskeyError(l10n.passkeyUnsupported);
    case 'busy':
      throw PasskeyError(l10n.passkeyBusy);
    default:
      throw PasskeyError(l10n.passkeyFailedCode('${e.code} ${e.message ?? ''}'.trim()));
  }
}

String? _transportName(int bit) => switch (bit) {
      0x01 => 'usb',
      0x02 => 'nfc',
      0x04 => 'ble',
      0x10 => 'internal',
      0x20 => 'hybrid',
      _ => null,
    };

/// The origin put in the client data on Windows: the address the app connected to, as a
/// browser on that server's own web app would report it (`https://chat.example.org`,
/// with a port when it has one). The server checks it against its public address.
String windowsOrigin(String serverHost) {
  var h = serverHost.trim().toLowerCase().replaceFirst(RegExp(r'^[a-z]+://'), '').split('/').first;
  if (h.endsWith(':443')) h = h.substring(0, h.length - 4);
  return 'https://$h';
}

/// `collectedClientData` (WebAuthn §5.8.1), as a browser serialises it.
Uint8List windowsClientData(String type, String challenge, String serverHost) => Uint8List.fromList(utf8.encode(
    jsonEncode({'type': type, 'challenge': challenge, 'origin': windowsOrigin(serverHost), 'crossOrigin': false})));

int _uv(Object? v) => switch (v) {
      'required' => 1,
      'preferred' => 2,
      'discouraged' => 3,
      _ => 0,
    };

/// The "create" arguments for the runner from the server's (already checked) options.
Map<String, Object?> windowsCreateArgs(Map<String, dynamic> pk, String serverHost) {
  final rp = (pk['rp'] as Map?) ?? const {};
  final user = (pk['user'] as Map?) ?? const {};
  final sel = (pk['authenticatorSelection'] as Map?) ?? const {};
  final resident = sel['residentKey'] as String? ?? (sel['requireResidentKey'] == true ? 'required' : 'discouraged');
  return {
    'rpId': rp['id'] as String? ?? rpHostOf(serverHost),
    'rpName': rp['name'] as String? ?? '',
    'userId': _bytes(user['id'] as String? ?? ''),
    'userName': user['name'] as String? ?? '',
    'userDisplayName': user['displayName'] as String? ?? '',
    'algs': [
      for (final p in (pk['pubKeyCredParams'] as List? ?? const []))
        if (p is Map && (p['type'] ?? 'public-key') == 'public-key' && p['alg'] is int) p['alg'] as int,
    ],
    'exclude': [
      for (final c in (pk['excludeCredentials'] as List? ?? const []))
        if (c is Map && c['id'] is String) _bytes(c['id'] as String),
    ],
    'clientData': windowsClientData('webauthn.create', pk['challenge'] as String? ?? '', serverHost),
    'timeout': (pk['timeout'] as num?)?.toInt() ?? 300000,
    'attachment': switch (sel['authenticatorAttachment']) {
      'platform' => 1,
      'cross-platform' => 2,
      _ => 0,
    },
    'uv': _uv(sel['userVerification']),
    'residentKey': resident,
    'attestation': switch (pk['attestation']) {
      'indirect' => 2,
      'direct' || 'enterprise' => 3,
      _ => 1,
    },
  };
}

/// The "get" arguments for the runner from the server's (already checked) options.
Map<String, Object?> windowsGetArgs(Map<String, dynamic> pk, String serverHost) => {
      'rpId': pk['rpId'] as String? ?? rpHostOf(serverHost),
      'allow': [
        for (final c in (pk['allowCredentials'] as List? ?? const []))
          if (c is Map && c['id'] is String) _bytes(c['id'] as String),
      ],
      'clientData': windowsClientData('webauthn.get', pk['challenge'] as String? ?? '', serverHost),
      'timeout': (pk['timeout'] as num?)?.toInt() ?? 300000,
      'uv': _uv(pk['userVerification']),
    };
