// Passwords and client certificate keys live in the OS keyring (libsecret on Linux),
// never in the account file.
//
// On Linux, flutter_secure_storage aborts the whole process (an uncatchable C++
// exception) when no Secret Service is running. So before touching it we ask D-Bus
// whether `org.freedesktop.secrets` exists, and only read when a password was saved.


import 'package:flutter_secure_storage/flutter_secure_storage.dart';

import 'plat/plat.dart' as plat;

class Secrets {
  static const _storage = FlutterSecureStorage();
  static bool? _available;

  static String _key(String accountId, String kind) => 'magnup.$accountId.$kind';

  /// Whether a keyring service can be used on this machine.
  static Future<bool> available() async {
    final cached = _available;
    if (cached != null) return cached;
    return _available = await plat.secretServiceAvailable();
  }

  static Future<String?> read(String accountId, String kind) async {
    if (!await available()) return null;
    try {
      return await _storage.read(key: _key(accountId, kind));
    } catch (_) {
      return null;
    }
  }

  /// Stores or (with an empty value) deletes a password. Returns false if it could not be saved.
  static Future<bool> write(String accountId, String kind, String? value) async {
    if (!await available()) return value == null || value.isEmpty;
    try {
      if (value == null || value.isEmpty) {
        await _storage.delete(key: _key(accountId, kind));
      } else {
        await _storage.write(key: _key(accountId, kind), value: value);
      }
      return true;
    } catch (_) {
      return false;
    }
  }

  static Future<void> deleteAccount(String accountId) async {
    await write(accountId, 'sasl', null);
    await write(accountId, 'server', null);
    await write(accountId, 'certkey', null);
  }

  static Future<void> deleteAll() async {
    if (!await available()) return;
    try {
      await _storage.deleteAll();
    } catch (_) {}
  }
}
