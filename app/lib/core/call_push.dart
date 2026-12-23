// A call announced by a phone push (karar 0053 §B.5, docs/TUR-20.md): the server sends
// `{"type":"call","call_id","from","from_name","video","server"}` when the person called has
// no live connection, and `{"type":"call_end","call_id"}` when it stops ringing. FCM carries
// the fields as strings in its data map; UnifiedPush carries the JSON as the message body;
// the Android side hands the same fields to the app when a notification button opens it.
//
// Since 4.1 a server the phone gave a call key (`push.register {call_key}`) adds `mac`:
// HMAC-SHA256 under that key over `magnup-call-v1|type|call_id|from|video|server` (empty
// `from` and `video` for call_end), unpadded base64url (PROTOCOL §36). Only a push whose
// mac checks under one of this phone's call keys rings or ends a ringing call; the key
// that matches names the account, whatever `server` says.

import 'dart:convert';
import 'dart:math';

import 'package:cryptography/cryptography.dart' show SecretKeyData;
import 'package:cryptography/dart.dart' show DartHmac, DartSha256;

class CallPush {
  const CallPush({required this.type, required this.callId, this.from = '', this.fromName = '', this.video = false, this.server = '', this.mac = ''});

  /// 'call' or 'call_end'.
  final String type;
  final int callId;
  final String from;
  final String fromName;
  final bool video;

  /// The server's address (or name) as it gave it; matched against saved accounts.
  final String server;

  /// The server's HMAC under this phone's call key (4.1); empty from older servers.
  final String mac;

  bool get isEnd => type == 'call_end';

  /// Who to show: the display name if there is one.
  String get title => fromName.trim().isNotEmpty ? fromName.trim() : from;

  /// From a map of fields (FCM data, the Android launch intent, decoded JSON); null when it
  /// is not a call push (a plain message wake-up).
  static CallPush? fromMap(Map<dynamic, dynamic>? m) {
    if (m == null) return null;
    final type = '${m['type'] ?? ''}';
    if (type != 'call' && type != 'call_end') return null;
    final id = switch (m['call_id']) {
      num n => n.toInt(),
      String s => int.tryParse(s.trim()),
      _ => null,
    };
    if (id == null) return null;
    final v = m['video'];
    return CallPush(
      type: type,
      callId: id,
      from: '${m['from'] ?? ''}',
      fromName: '${m['from_name'] ?? ''}',
      video: v == true || v == 'true' || v == '1' || v == 1,
      server: '${m['server'] ?? ''}',
      mac: '${m['mac'] ?? ''}',
    );
  }

  /// From a UnifiedPush body (the old wake-ups say just "magnup").
  static CallPush? fromBytes(List<int>? body) {
    if (body == null || body.isEmpty) return null;
    try {
      final j = jsonDecode(utf8.decode(body, allowMalformed: true));
      return j is Map ? fromMap(j) : null;
    } catch (_) {
      return null;
    }
  }

  Map<String, String> toMap() => {
        'type': type,
        'call_id': '$callId',
        'from': from,
        'from_name': fromName,
        'video': video ? 'true' : 'false',
        'server': server,
        if (mac.isNotEmpty) 'mac': mac,
      };

  /// What `mac` covers (PROTOCOL §36).
  String get macMessage => 'magnup-call-v1|$type|$callId|${isEnd ? '' : from}|${isEnd ? '' : (video ? 'true' : 'false')}|$server';
}

/// A new call key for `push.register`: 32 random bytes, unpadded base64url.
String newCallKey() {
  final r = Random.secure();
  return base64Url.encode(List<int>.generate(32, (_) => r.nextInt(256))).replaceAll('=', '');
}

/// The `mac` a server with call key `key` puts on `p`.
String callMacOf(String key, CallPush p) {
  final k = base64Url.decode(base64Url.normalize(key));
  final mac = const DartHmac(DartSha256()).calculateMacSync(utf8.encode(p.macMessage), secretKeyData: SecretKeyData(k), nonce: const []);
  return base64Url.encode(mac.bytes).replaceAll('=', '');
}

/// Does `p.mac` check under `key` (a call key as given to the server)?
bool callMacOk(String key, CallPush p) {
  if (p.mac.isEmpty || key.isEmpty) return false;
  try {
    final want = utf8.encode(callMacOf(key, p));
    final got = utf8.encode(p.mac);
    if (want.length != got.length) return false;
    var diff = 0;
    for (var i = 0; i < want.length; i++) {
      diff |= want[i] ^ got[i];
    }
    return diff == 0;
  } catch (_) {
    return false;
  }
}

/// The account whose call key `p.mac` checks under, or null.
String? accountForCallMac(CallPush p, Map<String, String> keys) {
  for (final e in keys.entries) {
    if (callMacOk(e.value, p)) return e.key;
  }
  return null;
}

/// `https://chat.example.org/` and `chat.example.org` are the same server.
String serverKey(String s) {
  var t = s.trim().toLowerCase();
  for (final p in const ['https://', 'http://', 'wss://', 'ws://']) {
    if (t.startsWith(p)) t = t.substring(p.length);
  }
  while (t.endsWith('/')) {
    t = t.substring(0, t.length - 1);
  }
  return t;
}

/// Which account a push is for: the one whose server matches, else (unless `strict`) the
/// only one there is.
String? accountForServer(String server, Map<String, List<String>> accounts, {bool strict = false}) {
  final want = serverKey(server);
  if (want.isNotEmpty) {
    for (final e in accounts.entries) {
      if (e.value.any((s) => serverKey(s) == want)) return e.key;
    }
  }
  return !strict && accounts.length == 1 ? accounts.keys.first : null;
}
