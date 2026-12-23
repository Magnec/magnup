// The cryptographic building blocks of Magnup's second-stage encryption (karar 0047 §7,
// docs/SIFRELEME.md): X3DH key agreement and the Double Ratchet, following Signal's
// published specifications (https://signal.org/docs/specifications/x3dh/ and
// .../doubleratchet/), per device; Signal's numeric fingerprint for safety numbers;
// chunked AES-256-GCM for attachments; the encrypted history backup's chunks.
//
// Nothing here talks to a server or touches storage: the state goes in and out as JSON,
// so the same code is tested in app/test/e2ee_protocol_test.dart. Primitives come from
// the `cryptography` package only (X25519, Ed25519, AES-256-GCM, HMAC-SHA256,
// HKDF-SHA256, SHA-512); nothing is home-made. Keys and plaintext are never logged.

import 'dart:collection';
import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:cryptography/cryptography.dart';

final _x = X25519();
final _ed = Ed25519();
final _aes = AesGcm.with256bits();
final _hmac = Hmac.sha256();
final _rand = Random.secure();

List<int> randomBytes(int n) => List<int>.generate(n, (_) => _rand.nextInt(256));
String b64(List<int> b) => base64.encode(b);
List<int> unb64(String s) => base64.decode(s);
String b64url(List<int> b) => base64Url.encode(b).replaceAll('=', '');

/// A new device id: 16 random bytes, base64url (22 characters).
String newDeviceId() => b64url(randomBytes(16));

List<int> _u32(int v) => [(v >> 24) & 0xff, (v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff];

/// A length-prefixed field (one byte of length), so concatenations cannot be ambiguous.
List<int> _lp(List<int> b) => [b.length, ...b];

bool _sameBytes(List<int> a, List<int> b) {
  if (a.length != b.length) return false;
  var d = 0;
  for (var i = 0; i < a.length; i++) {
    d |= a[i] ^ b[i];
  }
  return d == 0;
}

/// HKDF-SHA256 (RFC 5869). A missing salt is 32 zero bytes, as the RFC says.
Future<List<int>> hkdf(List<int> ikm, {List<int>? salt, required String info, required int length}) =>
    hkdfBytes(ikm, salt ?? List<int>.filled(32, 0), utf8.encode(info), length);

Future<List<int>> hkdfBytes(List<int> ikm, List<int> salt, List<int> info, int length) async {
  final k = await Hkdf(hmac: _hmac, outputLength: length).deriveKey(secretKey: SecretKey(ikm), nonce: salt, info: info);
  return k.extractBytes();
}

Future<List<int>> _hmacOf(List<int> key, List<int> data) async => (await _hmac.calculateMac(data, secretKey: SecretKey(key))).bytes;

/// AES-256-GCM: ciphertext with its 16-byte tag appended.
Future<List<int>> aesSeal(List<int> key, List<int> nonce, List<int> plain, List<int> aad) async {
  final box = await _aes.encrypt(plain, secretKey: SecretKey(key), nonce: nonce, aad: aad);
  return [...box.cipherText, ...box.mac.bytes];
}

/// Opens [aesSeal]'s output; throws when the tag does not match.
Future<List<int>> aesOpen(List<int> key, List<int> nonce, List<int> sealed, List<int> aad) async {
  if (sealed.length < 16) throw const FormatException('short ciphertext');
  final box = SecretBox(sealed.sublist(0, sealed.length - 16), nonce: nonce, mac: Mac(sealed.sublist(sealed.length - 16)));
  return _aes.decrypt(box, secretKey: SecretKey(key), aad: aad);
}

// ------------------------------------------------------------------ keys

/// An X25519 key pair.
class DhKey {
  DhKey(this.priv, this.pub);
  final List<int> priv, pub;

  static Future<DhKey> generate() => fromPriv(randomBytes(32));

  static Future<DhKey> fromPriv(List<int> priv) async {
    final kp = await _x.newKeyPairFromSeed(priv);
    return DhKey(await kp.extractPrivateKeyBytes(), (await kp.extractPublicKey()).bytes);
  }

  /// X25519 with someone's public key. An all-zero result (a low-order point) is refused.
  Future<List<int>> dh(List<int> remotePub) async {
    if (remotePub.length != 32) throw const FormatException('bad public key');
    final kp = SimpleKeyPairData(priv, publicKey: SimplePublicKey(pub, type: KeyPairType.x25519), type: KeyPairType.x25519);
    final out = await (await _x.sharedSecretKey(keyPair: kp, remotePublicKey: SimplePublicKey(remotePub, type: KeyPairType.x25519))).extractBytes();
    if (out.every((b) => b == 0)) throw const FormatException('weak key');
    return out;
  }

  Map<String, dynamic> toJson() => {'s': b64(priv), 'p': b64(pub)};
  static DhKey fromJson(Map<String, dynamic> j) => DhKey(unb64(j['s'] as String), unb64(j['p'] as String));
}

/// An Ed25519 signing key (from a 32-byte seed).
class SignKey {
  SignKey(this.seed, this.pub);
  final List<int> seed, pub;

  static Future<SignKey> fromSeed(List<int> seed) async {
    final kp = await _ed.newKeyPairFromSeed(seed);
    return SignKey(seed, (await kp.extractPublicKey()).bytes);
  }

  Future<List<int>> sign(List<int> msg) async => (await _ed.sign(msg, keyPair: await _ed.newKeyPairFromSeed(seed))).bytes;

  static Future<bool> verify(List<int> pub, List<int> msg, List<int> sig) async {
    if (pub.length != 32 || sig.length != 64) return false;
    try {
      return await _ed.verify(msg, signature: Signature(sig, publicKey: SimplePublicKey(pub, type: KeyPairType.ed25519)));
    } catch (_) {
      return false;
    }
  }

  Map<String, dynamic> toJson() => {'s': b64(seed), 'p': b64(pub)};
  static SignKey fromJson(Map<String, dynamic> j) => SignKey(unb64(j['s'] as String), unb64(j['p'] as String));
}

/// The account's signing key and history key, both from the account seed (the 32 bytes
/// the recovery passphrase unlocks, the same on every device).
Future<SignKey> accountSignKey(List<int> seed) async => SignKey.fromSeed(await hkdf(seed, info: 'magnup-account-sign-v2', length: 32));
Future<List<int>> historyKey(List<int> seed) => hkdf(seed, info: 'magnup-history-v2', length: 32);

/// What the account signing key signs over the first-stage (v1) X25519 account key
/// (`ksig`, 4.1): the key is then covered by the safety number like the devices are.
List<int> keySigMessage(List<int> key) => [...utf8.encode('magnup-key-v1'), ...key];

/// What the account key signs for a device: its id and both identity keys.
List<int> deviceCertMessage(String deviceId, List<int> ik, List<int> sk) => [...utf8.encode('magnup-device-v2'), ..._lp(utf8.encode(deviceId)), ...ik, ...sk];

/// What a device's signing key signs for its signed prekey.
List<int> spkMessage(int id, List<int> pub) => [...utf8.encode('magnup-spk-v2'), ..._u32(id), ...pub];

/// A device's public keys as the server hands them out (`e2ee.devices` + `e2ee.claim`).
class DeviceBundle {
  DeviceBundle({required this.id, required this.ik, required this.sk, required this.cert, required this.spkId, required this.spk, required this.spkSig, this.otkId, this.otk});
  final String id;
  final List<int> ik, sk, cert, spk, spkSig;
  final int spkId;
  int? otkId;
  List<int>? otk;

  factory DeviceBundle.fromJson(Map<String, dynamic> j) {
    final s = (j['spk'] as Map).cast<String, dynamic>();
    return DeviceBundle(
      id: j['id'] as String,
      ik: unb64(j['ik'] as String),
      sk: unb64(j['sk'] as String),
      cert: unb64(j['cert'] as String),
      spkId: (s['id'] as num).toInt(),
      spk: unb64(s['pub'] as String),
      spkSig: unb64(s['sig'] as String),
    );
  }

  /// The account key vouches for the device, and the device for its signed prekey.
  Future<bool> verify(List<int> accountSignPub) async =>
      await SignKey.verify(accountSignPub, deviceCertMessage(id, ik, sk), cert) && await SignKey.verify(sk, spkMessage(spkId, spk), spkSig);
}

// ------------------------------------------------------------------ X3DH

List<int> _x3dhAd(List<int> ikA, List<int> ikB, String devA, String devB) =>
    [...utf8.encode('MagnupX3DH'), ...ikA, ...ikB, ..._lp(utf8.encode(devA)), ..._lp(utf8.encode(devB))];

Future<List<int>> _x3dhSecret(List<int> dh1, List<int> dh2, List<int> dh3, List<int>? dh4) =>
    hkdf([...List<int>.filled(32, 0xff), ...dh1, ...dh2, ...dh3, ...?dh4], info: 'MagnupX3DH', length: 32);

/// Starts a session with someone's device (Alice in the spec). The bundle must already
/// be verified. The returned session keeps sending the X3DH header (`x`) until it hears
/// back, so a lost first message does not break it.
Future<RatchetSession> x3dhInitiate({required String myDevice, required DhKey myIk, required DeviceBundle b}) async {
  final ek = await DhKey.generate();
  final dh1 = await myIk.dh(b.spk);
  final dh2 = await ek.dh(b.ik);
  final dh3 = await ek.dh(b.spk);
  final dh4 = b.otk == null ? null : await ek.dh(b.otk!);
  final sk = await _x3dhSecret(dh1, dh2, dh3, dh4);
  final s = await RatchetSession.initAlice(sk, b.spk, _x3dhAd(myIk.pub, b.ik, myDevice, b.id));
  s.pending = {'ik': b64(myIk.pub), 'ek': b64(ek.pub), 's': b.spkId, if (b.otkId != null) 'o': b.otkId};
  s.baseKey = b64(ek.pub);
  return s;
}

/// Answers a first message (Bob in the spec): `theirIk` must already be checked against
/// the sender's verified device.
Future<RatchetSession> x3dhRespond({
  required String myDevice,
  required DhKey myIk,
  required DhKey spk,
  DhKey? otk,
  required String theirDevice,
  required List<int> theirIk,
  required List<int> ek,
}) async {
  final dh1 = await spk.dh(theirIk);
  final dh2 = await myIk.dh(ek);
  final dh3 = await spk.dh(ek);
  final dh4 = otk == null ? null : await otk.dh(ek);
  final sk = await _x3dhSecret(dh1, dh2, dh3, dh4);
  final s = RatchetSession.initBob(sk, spk, _x3dhAd(theirIk, myIk.pub, theirDevice, myDevice));
  s.baseKey = b64(ek);
  return s;
}

// ------------------------------------------------------------------ Double Ratchet

/// Skipped message keys: at most this many in one step, and this many kept per session.
const maxSkip = 1000;
const maxSkippedKept = 2000;

class RatchetError implements Exception {
  const RatchetError(this.message);
  final String message;
  @override
  String toString() => 'RatchetError: $message';
}

/// One Double Ratchet session with one device of someone (or of oneself).
class RatchetSession {
  RatchetSession._();

  late DhKey dhs;
  List<int>? dhr;
  late List<int> rk;
  List<int>? cks, ckr;
  int ns = 0, nr = 0, pn = 0;
  final LinkedHashMap<String, String> skipped = LinkedHashMap();
  late List<int> ad;

  /// The X3DH header, sent with every message until the other side answers.
  Map<String, dynamic>? pending;

  /// The initiator's ephemeral key: identifies the session behind repeated first messages.
  String baseKey = '';
  int used = DateTime.now().millisecondsSinceEpoch;

  static Future<(List<int>, List<int>)> _kdfRk(List<int> rk, List<int> dhOut) async {
    final out = await hkdf(dhOut, salt: rk, info: 'MagnupRatchet', length: 64);
    return (out.sublist(0, 32), out.sublist(32));
  }

  static Future<(List<int>, List<int>)> _kdfCk(List<int> ck) async => (await _hmacOf(ck, const [2]), await _hmacOf(ck, const [1]));

  static Future<RatchetSession> initAlice(List<int> sk, List<int> bobDh, List<int> ad) async {
    final s = RatchetSession._()
      ..dhs = await DhKey.generate()
      ..dhr = bobDh
      ..ad = ad;
    final (rk, ck) = await _kdfRk(sk, await s.dhs.dh(bobDh));
    s
      ..rk = rk
      ..cks = ck;
    return s;
  }

  static RatchetSession initBob(List<int> sk, DhKey spk, List<int> ad) => RatchetSession._()
    ..dhs = spk
    ..rk = sk
    ..ad = ad;

  static List<int> _headerBytes(List<int> dh, int pn, int n) => [...dh, ..._u32(pn), ..._u32(n)];

  static Future<List<int>> _seal(List<int> mk, List<int> plain, List<int> aad) async {
    final k = await hkdf(mk, info: 'MagnupMessageKeys', length: 44);
    return aesSeal(k.sublist(0, 32), k.sublist(32), plain, aad);
  }

  static Future<List<int>> _open(List<int> mk, List<int> sealed, List<int> aad) async {
    final k = await hkdf(mk, info: 'MagnupMessageKeys', length: 44);
    return aesOpen(k.sublist(0, 32), k.sublist(32), sealed, aad);
  }

  /// Encrypts one message: `{k, p, i, c, x?}` (ratchet key, previous chain length,
  /// number, ciphertext, X3DH header while pending).
  Future<Map<String, dynamic>> encrypt(List<int> plain) async {
    final ck = cks;
    if (ck == null) throw const RatchetError('no sending chain yet');
    final (next, mk) = await _kdfCk(ck);
    cks = next;
    final h = _headerBytes(dhs.pub, pn, ns);
    final c = await _seal(mk, plain, [...ad, ...h]);
    final out = {'k': b64(dhs.pub), 'p': pn, 'i': ns, 'c': b64(c), if (pending != null) 'x': pending};
    ns++;
    used = DateTime.now().millisecondsSinceEpoch;
    return out;
  }

  /// Decrypts one envelope. The session changes only when it succeeds.
  Future<List<int>> decrypt(Map<String, dynamic> env) async {
    final t = RatchetSession.fromJson(toJson());
    final out = await t._decrypt(env);
    _take(t);
    return out;
  }

  void _take(RatchetSession t) {
    dhs = t.dhs;
    dhr = t.dhr;
    rk = t.rk;
    cks = t.cks;
    ckr = t.ckr;
    ns = t.ns;
    nr = t.nr;
    pn = t.pn;
    skipped
      ..clear()
      ..addAll(t.skipped);
    pending = t.pending;
    used = DateTime.now().millisecondsSinceEpoch;
  }

  Future<List<int>> _decrypt(Map<String, dynamic> env) async {
    final dh = unb64(env['k'] as String);
    final pnH = (env['p'] as num).toInt(), n = (env['i'] as num).toInt();
    final c = unb64(env['c'] as String);
    final aad = [...ad, ..._headerBytes(dh, pnH, n)];
    final id = '${b64(dh)}|$n';
    final old = skipped.remove(id);
    if (old != null) {
      final plain = await _open(unb64(old), c, aad);
      pending = null;
      return plain;
    }
    if (dhr == null || !_sameBytes(dh, dhr!)) {
      await _skip(pnH);
      // DH ratchet step.
      pn = ns;
      ns = 0;
      nr = 0;
      dhr = dh;
      final (rk1, ckr1) = await _kdfRk(rk, await dhs.dh(dh));
      dhs = await DhKey.generate();
      final (rk2, cks2) = await _kdfRk(rk1, await dhs.dh(dh));
      rk = rk2;
      ckr = ckr1;
      cks = cks2;
    }
    await _skip(n);
    final (next, mk) = await _kdfCk(ckr!);
    ckr = next;
    nr++;
    final plain = await _open(mk, c, aad);
    pending = null;
    return plain;
  }

  Future<void> _skip(int until) async {
    if (nr + maxSkip < until) throw const RatchetError('too many skipped messages');
    final start = ckr;
    if (start == null) return;
    var ck = start;
    while (nr < until) {
      final (next, mk) = await _kdfCk(ck);
      skipped['${b64(dhr!)}|$nr'] = b64(mk);
      ck = next;
      nr++;
    }
    ckr = ck;
    while (skipped.length > maxSkippedKept) {
      skipped.remove(skipped.keys.first);
    }
  }

  Map<String, dynamic> toJson() => {
        'dhs': dhs.toJson(),
        if (dhr != null) 'dhr': b64(dhr!),
        'rk': b64(rk),
        if (cks != null) 'cks': b64(cks!),
        if (ckr != null) 'ckr': b64(ckr!),
        'ns': ns,
        'nr': nr,
        'pn': pn,
        'sk': Map<String, String>.of(skipped),
        'ad': b64(ad),
        if (pending != null) 'x': pending,
        'base': baseKey,
        'used': used,
      };

  static RatchetSession fromJson(Map<String, dynamic> j) {
    final s = RatchetSession._()
      ..dhs = DhKey.fromJson((j['dhs'] as Map).cast<String, dynamic>())
      ..dhr = j['dhr'] == null ? null : unb64(j['dhr'] as String)
      ..rk = unb64(j['rk'] as String)
      ..cks = j['cks'] == null ? null : unb64(j['cks'] as String)
      ..ckr = j['ckr'] == null ? null : unb64(j['ckr'] as String)
      ..ns = (j['ns'] as num).toInt()
      ..nr = (j['nr'] as num).toInt()
      ..pn = (j['pn'] as num).toInt()
      ..ad = unb64(j['ad'] as String)
      ..pending = (j['x'] as Map?)?.cast<String, dynamic>()
      ..baseKey = j['base'] as String? ?? ''
      ..used = (j['used'] as num?)?.toInt() ?? 0;
    s.skipped.addAll(((j['sk'] as Map?) ?? const {}).cast<String, String>());
    return s;
  }
}

// ------------------------------------------------------------------ message bodies

/// The authenticated context of a body: who sent it from which device, to whom.
List<int> bodyAad(String fromDevice, String from, String to) => utf8.encode('magnup-dm-v2|$fromDevice|${from.toLowerCase()}|${to.toLowerCase()}');

/// A message body under a fresh content key; the key itself travels in each device's
/// ratchet envelope. Returns (key, nonce, ciphertext).
Future<(List<int>, List<int>, List<int>)> sealBody(List<int> plain, List<int> aad) async {
  final key = randomBytes(32), nonce = randomBytes(12);
  return (key, nonce, await aesSeal(key, nonce, plain, aad));
}

// ------------------------------------------------------------------ attachments

const fileChunk = 64 * 1024;

List<int> _fileAad(int i, bool last) => [...utf8.encode('magnup-file-v1'), ..._u32(i), last ? 1 : 0];

/// Encrypts a file in 64 KiB chunks with a fresh key. Each chunk's nonce is an 8-byte
/// random prefix and its number; the last chunk is marked, so a cut-off file is refused.
/// Returns the ciphertext and `{k, np, cs}`.
Future<(Uint8List, Map<String, dynamic>)> encryptFile(List<int> data) async {
  final key = randomBytes(32), prefix = randomBytes(8);
  final out = BytesBuilder(copy: false);
  final chunks = data.isEmpty ? 1 : (data.length + fileChunk - 1) ~/ fileChunk;
  for (var i = 0; i < chunks; i++) {
    final part = data.sublist(i * fileChunk, min((i + 1) * fileChunk, data.length));
    out.add(await aesSeal(key, [...prefix, ..._u32(i)], part, _fileAad(i, i == chunks - 1)));
  }
  return (out.takeBytes(), {'k': b64(key), 'np': b64(prefix), 'cs': fileChunk});
}

Future<Uint8List> decryptFile(List<int> data, Map<String, dynamic> meta) async {
  final key = unb64(meta['k'] as String), prefix = unb64(meta['np'] as String);
  final cs = (meta['cs'] as num?)?.toInt() ?? fileChunk;
  final sealed = cs + 16;
  final chunks = data.isEmpty ? 0 : (data.length + sealed - 1) ~/ sealed;
  if (chunks == 0) throw const FormatException('empty');
  final out = BytesBuilder(copy: false);
  for (var i = 0; i < chunks; i++) {
    final part = data.sublist(i * sealed, min((i + 1) * sealed, data.length));
    out.add(await aesOpen(key, [...prefix, ..._u32(i)], part, _fileAad(i, i == chunks - 1)));
  }
  return out.takeBytes();
}

// ------------------------------------------------------------------ history backup

/// One chunk of the history backup: `base64(nonce ‖ AES-256-GCM(entries JSON))`, bound to
/// its id.
Future<String> sealHistory(List<int> key, String chunkId, List<Map<String, dynamic>> entries) async {
  final nonce = randomBytes(12);
  final c = await aesSeal(key, nonce, utf8.encode(jsonEncode({'v': 1, 'm': entries})), utf8.encode('magnup-history-v2|$chunkId'));
  return b64([...nonce, ...c]);
}

Future<List<Map<String, dynamic>>> openHistory(List<int> key, String chunkId, String data) async {
  final all = unb64(data);
  final plain = await aesOpen(key, all.sublist(0, 12), all.sublist(12), utf8.encode('magnup-history-v2|$chunkId'));
  final j = jsonDecode(utf8.decode(plain)) as Map<String, dynamic>;
  return [for (final e in (j['m'] as List<dynamic>)) (e as Map).cast<String, dynamic>()];
}

// ------------------------------------------------------------------ safety numbers

/// Signal's numeric fingerprint for one side: 30 digits from 5200 rounds of SHA-512 over
/// the identity key and a stable identifier (libsignal NumericFingerprintGenerator,
/// fingerprint version 0).
String fingerprintHalf(List<int> key, List<int> stableId, {int iterations = 5200}) {
  final sha = Sha512().toSync();
  var hash = sha.hashSync([0, 0, ...key, ...stableId]).bytes;
  for (var i = 0; i < iterations; i++) {
    hash = sha.hashSync([...hash, ...key]).bytes;
  }
  final sb = StringBuffer();
  for (var i = 0; i < 30; i += 5) {
    var v = 0;
    for (var j = 0; j < 5; j++) {
      v = v * 256 + hash[i + j];
    }
    sb.write((v % 100000).toString().padLeft(5, '0'));
  }
  return sb.toString();
}

/// The 60-digit safety number of two people: the same on both sides (smaller half first).
String safetyNumber(List<int> myKey, String me, List<int> theirKey, String them) {
  final a = fingerprintHalf(myKey, utf8.encode(me.toLowerCase()));
  final b = fingerprintHalf(theirKey, utf8.encode(them.toLowerCase()));
  return a.compareTo(b) <= 0 ? '$a$b' : '$b$a';
}

// ------------------------------------------------------------------ channel sender keys (4.2)

// End-to-end encrypted private channels (karar 0061 §B, docs/SIFRELEME.md "Kanallarda uçtan
// uca şifreleme", PROTOCOL §39), in the manner of Signal's sender keys: each member device
// has its own sender key per channel — a symmetric chain key ratcheted forward once per
// message, and an Ed25519 key that signs every message — and hands it to every other member
// device in the pairwise Double Ratchet sessions above. Only primitives already used here:
// HMAC-SHA256 (chain), HKDF-SHA256 (message keys), AES-256-GCM, Ed25519.
//
//   mk_i = HMAC(ck_i, 0x01), ck_{i+1} = HMAC(ck_i, 0x02)
//   key ‖ nonce = HKDF(mk_i, salt = 0×32, "MagnupChannelMessage", 44)
//   ad = "magnup-ch-v1" ‖ lp(channel id) ‖ lp(sender) ‖ lp(sender device) ‖ lp(key id)
//        ‖ u32(epoch) ‖ u32(i)
//   c  = AES-256-GCM(key, nonce, body, ad)
//   s  = Ed25519(sender key's signing key, "magnup-ch-sig-v1" ‖ ad ‖ c)
//
// Every message key is used once, and its nonce comes from it, so a nonce never repeats
// under a key. The signature is checked before anything else, so another member (who has
// the chain key too) cannot write in someone's name.

/// Iterations a message may jump ahead of the chain, and message keys kept for messages
/// that arrive out of order (per sender key).
const senderMaxSkip = 1000;
const senderSkippedKept = 2000;

List<int> channelAd(String channel, String sender, String device, String keyId, int epoch, int i) => [
      ...utf8.encode('magnup-ch-v1'),
      ..._lp(utf8.encode(channel)),
      ..._lp(utf8.encode(sender.toLowerCase())),
      ..._lp(utf8.encode(device)),
      ..._lp(utf8.encode(keyId)),
      ..._u32(epoch),
      ..._u32(i),
    ];

List<int> _channelSigMessage(List<int> ad, List<int> c) => [...utf8.encode('magnup-ch-sig-v1'), ...ad, ...c];

/// Why a channel message did not open.
class SenderKeyError implements Exception {
  const SenderKeyError(this.message, {this.tooOld = false});
  final String message;

  /// The message is older than the key this device holds (sent before it joined, or its
  /// key was already used): it will never open here.
  final bool tooOld;
  @override
  String toString() => 'SenderKeyError: $message';
}

/// One sender key: ours (with the signing seed) or another device's (public signing key
/// only). `n` is the iteration of the next message; `ck` the chain key for it.
class SenderKey {
  SenderKey({
    required this.id,
    required this.channel,
    required this.user,
    required this.device,
    required this.epoch,
    required this.ck,
    required this.n,
    required this.signPub,
    this.signSeed,
    int? created,
  }) : created = created ?? DateTime.now().millisecondsSinceEpoch;

  final String id, channel, user, device;
  final int epoch;
  List<int> ck;
  int n;
  final List<int> signPub;
  final List<int>? signSeed;
  final int created;

  /// The first iteration this device can open (where its copy of the key started).
  int start = 0;

  /// Message keys of iterations skipped over, by iteration (base64).
  final LinkedHashMap<int, String> skipped = LinkedHashMap();

  /// A new sender key of my device for a channel and epoch.
  static Future<SenderKey> generate({required String channel, required String user, required String device, required int epoch}) async {
    final seed = randomBytes(32);
    final sk = await SignKey.fromSeed(seed);
    return SenderKey(id: b64url(randomBytes(12)), channel: channel, user: user.toLowerCase(), device: device, epoch: epoch, ck: randomBytes(32), n: 0, signPub: sk.pub, signSeed: seed);
  }

  static Future<(List<int>, List<int>)> _step(List<int> ck) async => (await _hmacOf(ck, const [1]), await _hmacOf(ck, const [2]));

  static Future<List<int>> _keys(List<int> mk) => hkdf(mk, info: 'MagnupChannelMessage', length: 44);

  /// Encrypts one body with the next message key and signs it: `{k, ep, i, c, s}`. The
  /// chain moves on; the used key is gone.
  Future<Map<String, dynamic>> encrypt(List<int> plain) async {
    final seed = signSeed;
    if (seed == null) throw const SenderKeyError('not my key');
    final i = n;
    final (mk, next) = await _step(ck);
    ck = next;
    n++;
    final k = await _keys(mk);
    final ad = channelAd(channel, user, device, id, epoch, i);
    final c = await aesSeal(k.sublist(0, 32), k.sublist(32), plain, ad);
    final s = await (await SignKey.fromSeed(seed)).sign(_channelSigMessage(ad, c));
    return {'k': id, 'ep': epoch, 'i': i, 'c': b64(c), 's': b64(s)};
  }

  /// Decrypts message `i`. Nothing changes unless it opens: the signature first, then the
  /// chain on a copy.
  Future<List<int>> decrypt(int i, List<int> c, List<int> sig) async {
    if (i < 0) throw const SenderKeyError('bad iteration');
    final ad = channelAd(channel, user, device, id, epoch, i);
    if (!await SignKey.verify(signPub, _channelSigMessage(ad, c), sig)) throw const SenderKeyError('bad signature');
    List<int> mk;
    var ck2 = ck;
    var n2 = n;
    final add = <int, String>{};
    if (i < n) {
      final old = skipped[i];
      if (old == null) throw const SenderKeyError('old message', tooOld: true);
      mk = unb64(old);
    } else {
      if (i - n > senderMaxSkip) throw const SenderKeyError('too many skipped messages');
      while (n2 < i) {
        final (m, next) = await _step(ck2);
        add[n2] = b64(m);
        ck2 = next;
        n2++;
      }
      final (m, next) = await _step(ck2);
      mk = m;
      ck2 = next;
      n2++;
    }
    final k = await _keys(mk);
    final plain = await aesOpen(k.sublist(0, 32), k.sublist(32), c, ad);
    // Opened: the key of message i is forgotten, the chain moves on.
    if (i < n) {
      skipped.remove(i);
    } else {
      skipped.addAll(add);
      ck = ck2;
      n = n2;
      while (skipped.length > senderSkippedKept) {
        skipped.remove(skipped.keys.first);
      }
    }
    return plain;
  }

  /// What another member device needs to read from now on (the current chain key, not
  /// the earlier ones): the plaintext of a distribution message, sealed in a ratchet
  /// session by the caller.
  Map<String, dynamic> distribution() => {
        't': 'skey',
        'v': 1,
        'ch': channel,
        'u': user,
        'd': device,
        'k': id,
        'ep': epoch,
        'i': n,
        'ck': b64(ck),
        'sp': b64(signPub),
      };

  /// A received distribution message, after the caller checked who sent it.
  static SenderKey fromDistribution(Map<String, dynamic> j) {
    if (j['t'] != 'skey' || j['v'] != 1) throw const FormatException('not a sender key');
    final ck = unb64(j['ck'] as String), sp = unb64(j['sp'] as String);
    if (ck.length != 32 || sp.length != 32) throw const FormatException('bad sender key');
    final n = (j['i'] as num).toInt();
    return SenderKey(
      id: j['k'] as String,
      channel: j['ch'] as String,
      user: (j['u'] as String).toLowerCase(),
      device: j['d'] as String,
      epoch: (j['ep'] as num).toInt(),
      ck: ck,
      n: n,
      signPub: sp,
    )..start = n;
  }

  Map<String, dynamic> toJson() => {
        'id': id,
        'ch': channel,
        'u': user,
        'd': device,
        'ep': epoch,
        'ck': b64(ck),
        'n': n,
        'sp': b64(signPub),
        if (signSeed != null) 'ss': b64(signSeed!),
        'at': created,
        'st': start,
        'sk': {for (final e in skipped.entries) '${e.key}': e.value},
      };

  static SenderKey fromJson(Map<String, dynamic> j) {
    final k = SenderKey(
      id: j['id'] as String,
      channel: j['ch'] as String,
      user: j['u'] as String,
      device: j['d'] as String,
      epoch: (j['ep'] as num).toInt(),
      ck: unb64(j['ck'] as String),
      n: (j['n'] as num).toInt(),
      signPub: unb64(j['sp'] as String),
      signSeed: j['ss'] == null ? null : unb64(j['ss'] as String),
      created: (j['at'] as num?)?.toInt(),
    )..start = (j['st'] as num?)?.toInt() ?? 0;
    for (final e in ((j['sk'] as Map?) ?? const {}).cast<String, String>().entries) {
      k.skipped[int.parse(e.key)] = e.value;
    }
    return k;
  }
}
