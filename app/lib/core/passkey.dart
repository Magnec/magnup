// Passkeys and security keys (WebAuthn, karar 0048 §G, docs/GUVENLIK.md): the browser's
// own WebAuthn in the web app, Android's Credential Manager in the Android app. The Linux
// desktop app has neither (Flutter offers no WebAuthn there): password and code stay.
//
// The server (webauthn-rs) makes the options and checks the answers; the app only passes
// them between the server and the platform, as JSON in the WebAuthn format.

import '../l10n/l10n.dart';

export 'passkey_io.dart' if (dart.library.js_interop) 'passkey_web.dart';

/// The person closed the passkey window, or no passkey was there.
class PasskeyCancelled implements Exception {
  const PasskeyCancelled();
}

/// Something else went wrong; `message` is Turkish, for the person.
class PasskeyError implements Exception {
  const PasskeyError(this.message);
  final String message;
  @override
  String toString() => message;
}

/// The host name of a server address (`https://chat.example.org:8443/` → `chat.example.org`).
String rpHostOf(String serverHost) {
  var h = serverHost.trim().toLowerCase().replaceFirst(RegExp(r'^[a-z]+://'), '').split('/').first;
  if (!h.startsWith('[')) h = h.split(':').first;
  while (h.endsWith('.')) {
    h = h.substring(0, h.length - 1);
  }
  return h;
}

/// May the server at `serverHost` ask for a passkey of `rpId`? Only its own name, or a
/// parent domain of it (as the browser allows a page). Otherwise one server could ask
/// for another server's passkey and pass the answer on to log in there as the person.
bool rpIdAllowed(String rpId, String serverHost) {
  final host = rpHostOf(serverHost);
  final rp = rpHostOf(rpId);
  if (host.isEmpty || rp.isEmpty) return false;
  if (rp == host) return true;
  return rp.contains('.') && host.endsWith('.$rp');
}

/// The server's `{publicKey: …}` options, checked against the server they came from:
/// the relying party id (`rpId` to sign in, `rp.id` to make one) must belong to
/// `serverHost`; when missing, it is set to it. Throws [PasskeyError] otherwise.
Map<String, dynamic> bindPasskeyOptions(Map<String, dynamic> options, String serverHost, {required bool create}) {
  final pk = Map<String, dynamic>.from((options['publicKey'] as Map?) ?? const {});
  final host = rpHostOf(serverHost);
  if (create) {
    final rp = Map<String, dynamic>.from((pk['rp'] as Map?) ?? const {});
    final id = rp['id'];
    if (id == null || (id is String && id.isEmpty)) {
      rp['id'] = host;
    } else if (id is! String || !rpIdAllowed(id, host)) {
      throw PasskeyError(l10n.passkeyOtherServer);
    }
    pk['rp'] = rp;
  } else {
    final id = pk['rpId'];
    if (id == null || (id is String && id.isEmpty)) {
      pk['rpId'] = host;
    } else if (id is! String || !rpIdAllowed(id, host)) {
      throw PasskeyError(l10n.passkeyOtherServer);
    }
  }
  return {...options, 'publicKey': pk};
}
