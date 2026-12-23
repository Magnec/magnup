// Second-stage encryption building blocks (karar 0047 §7): published test vectors for
// the primitives and Signal's fingerprint, then X3DH + Double Ratchet between devices,
// out-of-order and lost messages, attachments and history chunks.

import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/e2ee_protocol.dart';

List<int> hex(String h) => [for (var i = 0; i < h.length; i += 2) int.parse(h.substring(i, i + 2), radix: 16)];
String toHex(List<int> b) => b.map((x) => x.toRadixString(16).padLeft(2, '0')).join();

/// A device as the tests need it: identity, signing key, one signed and some one-time prekeys.
class Dev {
  Dev(this.id, this.ik, this.sk, this.spk, this.otks);
  final String id;
  final DhKey ik;
  final SignKey sk;
  final DhKey spk;
  final Map<int, DhKey> otks;

  static Future<Dev> make(String id, SignKey account, {int otks = 3}) async {
    final d = Dev(id, await DhKey.generate(), await SignKey.fromSeed(randomBytes(32)), await DhKey.generate(), {
      for (var i = 0; i < otks; i++) i: await DhKey.generate(),
    });
    d.cert = await account.sign(deviceCertMessage(id, d.ik.pub, d.sk.pub));
    d.spkSig = await d.sk.sign(spkMessage(1, d.spk.pub));
    return d;
  }

  late List<int> cert, spkSig;

  DeviceBundle bundle({bool withOtk = true}) {
    final b = DeviceBundle(id: id, ik: ik.pub, sk: sk.pub, cert: cert, spkId: 1, spk: spk.pub, spkSig: spkSig);
    if (withOtk && otks.isNotEmpty) {
      final k = otks.keys.first;
      b
        ..otkId = k
        ..otk = otks[k]!.pub;
    }
    return b;
  }

  /// Bob's side of a first message.
  Future<RatchetSession> answer(String from, List<int> theirIk, Map<String, dynamic> x) async {
    final o = x['o'] as int?;
    final s = await x3dhRespond(
      myDevice: id,
      myIk: ik,
      spk: spk,
      otk: o == null ? null : otks.remove(o),
      theirDevice: from,
      theirIk: theirIk,
      ek: unb64(x['ek'] as String),
    );
    return s;
  }
}

String txt(List<int> b) => utf8.decode(b);
List<int> bytes(String s) => utf8.encode(s);

void main() {
  group('primitive test vectors', () {
    test('X25519 (RFC 7748 §6.1)', () async {
      final a = await DhKey.fromPriv(hex('77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a'));
      expect(toHex(a.pub), '8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a');
      final b = await DhKey.fromPriv(hex('5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb'));
      expect(toHex(b.pub), 'de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f');
      expect(toHex(await a.dh(b.pub)), '4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742');
      expect(toHex(await b.dh(a.pub)), '4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742');
    });

    test('X25519 refuses a low-order point', () async {
      final a = await DhKey.generate();
      expect(() => a.dh(List.filled(32, 0)), throwsA(isA<FormatException>()));
    });

    test('Ed25519 (RFC 8032 §7.1, test 1)', () async {
      final k = await SignKey.fromSeed(hex('9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60'));
      expect(toHex(k.pub), 'd75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a');
      final sig = await k.sign(const []);
      expect(toHex(sig),
          'e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b');
      expect(await SignKey.verify(k.pub, const [], sig), isTrue);
      expect(await SignKey.verify(k.pub, const [1], sig), isFalse);
    });

    test('HKDF-SHA256 (RFC 5869 test case 1)', () async {
      final okm = await Future(() async {
        // hkdf() takes its info as text; this vector's info is bytes 0xf0..0xf9, which are
        // not UTF-8, so the vector is checked with the same primitive directly.
        return hkdfBytes(hex('0b' * 22), hex('000102030405060708090a0b0c'), hex('f0f1f2f3f4f5f6f7f8f9'), 42);
      });
      expect(toHex(okm), '3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865');
    });

    // Signal's algorithm (libsignal NumericFingerprintGenerator, version 0, 5200 rounds).
    // The expected value was computed independently with Python's hashlib from the same
    // description; libsignal's own vector could not be confirmed this round.
    test('numeric fingerprint matches an independent implementation', () {
      final alice = hex('0506863bc66d02b40d27b8d49ca7c09e9239236f9d7d25d6fcca5ce13c7064d868');
      final bob = hex('05f781b6fb32fed9ba1cf2de978d4d5da28dc34046ae814402b5c0dbd96fda907b');
      final a = fingerprintHalf(alice, utf8.encode('+14152222222'));
      final b = fingerprintHalf(bob, utf8.encode('+14153333333'));
      final display = a.compareTo(b) <= 0 ? '$a$b' : '$b$a';
      expect(display, '414564553378196282902864582337822330020930390812336076115502');
    });

    test('safety number is the same on both sides and 60 digits', () async {
      final a = await SignKey.fromSeed(randomBytes(32)), b = await SignKey.fromSeed(randomBytes(32));
      final n1 = safetyNumber(a.pub, 'Deniz', b.pub, 'ece');
      final n2 = safetyNumber(b.pub, 'Ece', a.pub, 'deniz');
      expect(n1, n2);
      expect(n1, matches(RegExp(r'^\d{60}$')));
      final c = await SignKey.fromSeed(randomBytes(32));
      expect(safetyNumber(a.pub, 'deniz', c.pub, 'ece'), isNot(n1));
    });
  });

  group('device bundles', () {
    test('a bundle verifies only under its account key and unchanged', () async {
      final account = await SignKey.fromSeed(randomBytes(32));
      final other = await SignKey.fromSeed(randomBytes(32));
      final d = await Dev.make('cihaz-aaaaaaaaaaaaaa', account);
      expect(await d.bundle().verify(account.pub), isTrue);
      expect(await d.bundle().verify(other.pub), isFalse);
      final forged = DeviceBundle(id: d.id, ik: (await DhKey.generate()).pub, sk: d.sk.pub, cert: d.cert, spkId: 1, spk: d.spk.pub, spkSig: d.spkSig);
      expect(await forged.verify(account.pub), isFalse, reason: 'the server swapped the identity key');
      final badSpk = DeviceBundle(id: d.id, ik: d.ik.pub, sk: d.sk.pub, cert: d.cert, spkId: 1, spk: (await DhKey.generate()).pub, spkSig: d.spkSig);
      expect(await badSpk.verify(account.pub), isFalse, reason: 'the server swapped the signed prekey');
    });

    test('account keys come from the seed and differ by purpose', () async {
      final seed = randomBytes(32);
      final s1 = await accountSignKey(seed), s2 = await accountSignKey(seed);
      expect(s1.pub, s2.pub);
      expect(toHex(await historyKey(seed)), isNot(toHex(s1.seed)));
    });
  });

  group('X3DH + Double Ratchet', () {
    late SignKey aliceAcc, bobAcc;
    late Dev a1, b1;
    setUp(() async {
      aliceAcc = await SignKey.fromSeed(randomBytes(32));
      bobAcc = await SignKey.fromSeed(randomBytes(32));
      a1 = await Dev.make('alice-telefon-0001', aliceAcc);
      b1 = await Dev.make('bob-masaustu-00001', bobAcc);
    });

    test('two devices talk both ways, keys move on every message', () async {
      final sa = await x3dhInitiate(myDevice: a1.id, myIk: a1.ik, b: b1.bundle());
      final e1 = await sa.encrypt(bytes('merhaba'));
      expect(e1['x'], isNotNull, reason: 'the first message carries the X3DH header');
      final sb = await b1.answer(a1.id, a1.ik.pub, (e1['x'] as Map).cast());
      expect(b1.otks.length, 2, reason: 'the one-time prekey is used up');
      expect(txt(await sb.decrypt(e1)), 'merhaba');
      final e2 = await sb.encrypt(bytes('selam'));
      expect(txt(await sa.decrypt(e2)), 'selam');
      final e3 = await sa.encrypt(bytes('nasılsın?'));
      expect(e3['x'], isNull, reason: 'Alice heard back: no more X3DH header');
      expect(e3['k'], isNot(e1['k']), reason: 'a new ratchet key after the reply');
      expect(txt(await sb.decrypt(e3)), 'nasılsın?');
      // The same message cannot be opened twice (its key is gone).
      await expectLater(sb.decrypt(e3), throwsA(anything));
    });

    test('works without a one-time prekey', () async {
      final sa = await x3dhInitiate(myDevice: a1.id, myIk: a1.ik, b: b1.bundle(withOtk: false));
      final e1 = await sa.encrypt(bytes('ön anahtarsız'));
      expect((e1['x'] as Map).containsKey('o'), isFalse);
      final sb = await b1.answer(a1.id, a1.ik.pub, (e1['x'] as Map).cast());
      expect(txt(await sb.decrypt(e1)), 'ön anahtarsız');
    });

    test('out of order and lost messages', () async {
      final sa = await x3dhInitiate(myDevice: a1.id, myIk: a1.ik, b: b1.bundle());
      final m = [for (var i = 0; i < 6; i++) await sa.encrypt(bytes('m$i'))];
      // The first message is lost; the third arrives first and still sets up the session.
      final sb = await b1.answer(a1.id, a1.ik.pub, (m[2]['x'] as Map).cast());
      expect(txt(await sb.decrypt(m[2])), 'm2');
      expect(txt(await sb.decrypt(m[5])), 'm5');
      expect(txt(await sb.decrypt(m[1])), 'm1');
      expect(txt(await sb.decrypt(m[4])), 'm4');
      // m0 and m3 never come; the conversation goes on across ratchet steps.
      final r = await sb.encrypt(bytes('aldım'));
      expect(txt(await sa.decrypt(r)), 'aldım');
      final late1 = await sa.encrypt(bytes('yeni zincir'));
      expect(txt(await sb.decrypt(late1)), 'yeni zincir');
      // A message from the old chain, delayed past the step, still opens once.
      expect(txt(await sb.decrypt(m[3])), 'm3');
      expect(sb.skipped.length, 1, reason: 'only m0 is still waiting');
    });

    test('a tampered or replayed envelope fails and leaves the session intact', () async {
      final sa = await x3dhInitiate(myDevice: a1.id, myIk: a1.ik, b: b1.bundle());
      final e1 = await sa.encrypt(bytes('bir'));
      final sb = await b1.answer(a1.id, a1.ik.pub, (e1['x'] as Map).cast());
      await sb.decrypt(e1);
      final e2 = await sa.encrypt(bytes('iki'));
      final bad = Map<String, dynamic>.of(e2)..['i'] = 7;
      await expectLater(sb.decrypt(bad), throwsA(anything));
      final c = unb64(e2['c'] as String)..[0] ^= 1;
      await expectLater(sb.decrypt(Map.of(e2)..['c'] = b64(c)), throwsA(anything));
      expect(txt(await sb.decrypt(e2)), 'iki', reason: 'failed attempts changed nothing');
    });

    test('too big a gap is refused', () async {
      final sa = await x3dhInitiate(myDevice: a1.id, myIk: a1.ik, b: b1.bundle());
      final e1 = await sa.encrypt(bytes('ilk'));
      final sb = await b1.answer(a1.id, a1.ik.pub, (e1['x'] as Map).cast());
      await sb.decrypt(e1);
      final far = await sa.encrypt(bytes('uzak'));
      far['i'] = maxSkip + 5;
      await expectLater(sb.decrypt(far), throwsA(isA<RatchetError>()));
    });

    test('a wrong identity key in the header cannot open the first message', () async {
      final sa = await x3dhInitiate(myDevice: a1.id, myIk: a1.ik, b: b1.bundle());
      final e1 = await sa.encrypt(bytes('gizli'));
      final mallory = await DhKey.generate();
      final sb = await b1.answer(a1.id, mallory.pub, (e1['x'] as Map).cast());
      await expectLater(sb.decrypt(e1), throwsA(anything));
    });

    test('sessions survive a round trip through JSON (storage)', () async {
      var sa = await x3dhInitiate(myDevice: a1.id, myIk: a1.ik, b: b1.bundle());
      final e1 = await sa.encrypt(bytes('kaydet'));
      var sb = await b1.answer(a1.id, a1.ik.pub, (e1['x'] as Map).cast());
      await sb.decrypt(e1);
      sa = RatchetSession.fromJson(jsonDecode(jsonEncode(sa.toJson())) as Map<String, dynamic>);
      sb = RatchetSession.fromJson(jsonDecode(jsonEncode(sb.toJson())) as Map<String, dynamic>);
      final e2 = await sb.encrypt(bytes('geri'));
      expect(txt(await sa.decrypt(e2)), 'geri');
    });

    test('key rotation: a new signed prekey for new sessions, old sessions go on', () async {
      final sa = await x3dhInitiate(myDevice: a1.id, myIk: a1.ik, b: b1.bundle());
      final e1 = await sa.encrypt(bytes('eski'));
      final sb = await b1.answer(a1.id, a1.ik.pub, (e1['x'] as Map).cast());
      await sb.decrypt(e1);
      // Bob rotates his signed prekey (weekly).
      final oldSpk = b1.spk;
      final rotated = Dev(b1.id, b1.ik, b1.sk, await DhKey.generate(), b1.otks)..cert = b1.cert;
      rotated.spkSig = await b1.sk.sign(spkMessage(2, rotated.spk.pub));
      final nb = DeviceBundle(id: b1.id, ik: b1.ik.pub, sk: b1.sk.pub, cert: b1.cert, spkId: 2, spk: rotated.spk.pub, spkSig: rotated.spkSig);
      expect(await nb.verify(bobAcc.pub), isTrue);
      final a2 = await Dev.make('alice-tarayici-002', aliceAcc);
      final s2 = await x3dhInitiate(myDevice: a2.id, myIk: a2.ik, b: nb);
      final f1 = await s2.encrypt(bytes('yeni'));
      expect((f1['x'] as Map)['s'], 2);
      final sb2 = await x3dhRespond(
          myDevice: b1.id, myIk: b1.ik, spk: rotated.spk, theirDevice: a2.id, theirIk: a2.ik.pub, ek: unb64((f1['x'] as Map)['ek'] as String));
      expect(txt(await sb2.decrypt(f1)), 'yeni');
      // The first session never needed the old signed prekey again.
      expect(oldSpk.pub, isNot(rotated.spk.pub));
      final e2 = await sa.encrypt(bytes('hâlâ çalışıyor'));
      expect(txt(await sb.decrypt(e2)), 'hâlâ çalışıyor');
    });

    test('forward secrecy: a stolen session state does not open earlier messages', () async {
      final sa = await x3dhInitiate(myDevice: a1.id, myIk: a1.ik, b: b1.bundle());
      final e1 = await sa.encrypt(bytes('geçmiş'));
      final sb = await b1.answer(a1.id, a1.ik.pub, (e1['x'] as Map).cast());
      await sb.decrypt(e1);
      final r = await sb.encrypt(bytes('cevap'));
      await sa.decrypt(r);
      final e2 = await sa.encrypt(bytes('sonraki'));
      await sb.decrypt(e2);
      // An attacker copies Bob's state now and replays the old ciphertexts.
      final stolen = RatchetSession.fromJson(jsonDecode(jsonEncode(sb.toJson())) as Map<String, dynamic>);
      await expectLater(stolen.decrypt(e1), throwsA(anything));
      await expectLater(stolen.decrypt(e2), throwsA(anything));
    });
  });

  group('attachments and history', () {
    test('files round-trip in chunks; cut or changed files are refused', () async {
      final data = Uint8List.fromList(List<int>.generate(fileChunk * 2 + 123, (i) => i % 251));
      final (enc, meta) = await encryptFile(data);
      expect(enc.length, data.length + 3 * 16);
      expect(await decryptFile(enc, meta), data);
      await expectLater(decryptFile(enc.sublist(0, fileChunk + 16), meta), throwsA(anything), reason: 'cut at a chunk boundary');
      final changed = Uint8List.fromList(enc)..[10] ^= 1;
      await expectLater(decryptFile(changed, meta), throwsA(anything));
      final (empty, m0) = await encryptFile(const []);
      expect(await decryptFile(empty, m0), isEmpty);
    });

    test('history chunks open only with their key and id', () async {
      final key = randomBytes(32);
      final entries = [
        {'id': 12, 'p': 'ece', 'f': 'deniz', 't': 'merhaba'},
      ];
      final data = await sealHistory(key, 'parca-1', entries);
      expect(await openHistory(key, 'parca-1', data), entries);
      await expectLater(openHistory(key, 'parca-2', data), throwsA(anything));
      await expectLater(openHistory(randomBytes(32), 'parca-1', data), throwsA(anything));
    });
  });
}
