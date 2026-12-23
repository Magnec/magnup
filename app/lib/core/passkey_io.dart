// Passkeys outside the browser: Android's Credential Manager (through `passkeys_android`).

import 'dart:io';

import 'package:flutter/services.dart';
import 'package:passkeys_android/passkeys_android.dart';
import 'package:passkeys_platform_interface/types/types.dart';

import 'passkey.dart';
import '../l10n/l10n.dart';

/// Whether this device can use passkeys at all.
bool get passkeysSupported => Platform.isAndroid;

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
  try {
    final req = RegisterRequestType.fromJson((options['publicKey'] as Map).cast<String, dynamic>());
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
  try {
    final req = AuthenticateRequestType.fromJson((options['publicKey'] as Map).cast<String, dynamic>());
    final r = await PasskeysAndroid().authenticate(req);
    return r.toJson();
  } on PasskeyCancelled {
    rethrow;
  } catch (e) {
    _fail(e);
  }
}
