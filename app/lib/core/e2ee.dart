// End-to-end encrypted private messages on Magnup servers (karar 0043 and 0047 §7,
// docs/SIFRELEME.md).
//
// First stage (1.3, "v1"): each person has one X25519 key pair per Magnup account, the
// same on all their devices (the account seed). The public half is on the server
// (`e2ee.keys`); the seed is kept on the device and, locked with the person's recovery
// passphrase (Argon2id → AES-256-GCM), on the server too (`e2ee.backup`). A v1 message
// is AES-256-GCM under HKDF(X25519(mine, theirs)). v1 messages keep opening forever.
//
// Second stage (1.6, "v2", forward secrecy): every device has its own identity keys
// (X25519 + Ed25519), a signed prekey (renewed weekly) and one-time prekeys on the
// server, all vouched for by an account signing key derived from the seed. A message
// body is sealed once under a fresh content key; that key goes to each of the
// recipient's devices and the sender's other devices in a Double Ratchet envelope
// (X3DH to start). v2 is used only when every device of both people runs 1.6 (the
// server reports older apps as `legacy`); otherwise v1.
//
// Ratchet keys are used once, so each device keeps what it opened (a local, encrypted
// cache) and backs it up, encrypted with a key from the seed, to the server in chunks;
// a new device that is unlocked with the recovery passphrase restores that history.

import 'dart:async';
import 'dart:convert';
import 'dart:math';

import 'package:cryptography/cryptography.dart';

import 'e2ee_protocol.dart';
import 'secrets.dart';
import 'plat/plat.dart' as plat;
import '../l10n/l10n.dart';

part 'e2ee_channels.dart';

/// What one Magnup account's encryption looks like on this device.
enum E2eeStatus {
  /// Not known yet (server not asked, or an old server without encryption).
  unknown,

  /// No key on the server: the person has not set up encryption.
  off,

  /// A key is on the server but not on this device: the recovery passphrase opens it.
  locked,

  /// Ready: messages to people with keys are encrypted.
  ready,
}

/// Where the device's secrets and its encrypted state live. The app uses
/// [DefaultE2eeStorage]; tests keep everything in memory.
abstract class E2eeStorage {
  /// Small secrets (the account seed): the OS keyring where there is one.
  Future<String?> secret(String accountId, String kind);
  Future<void> setSecret(String accountId, String kind, String? value);

  /// Larger state (sessions, the cache of opened messages), encrypted by the storage.
  Future<String?> blob(String accountId, String name);
  Future<void> setBlob(String accountId, String name, String? value);

  /// How many characters of opened messages this device keeps.
  int get cacheBudget;
}

/// Keyring (Linux Secret Service, Android Keystore, the browser's secure storage) for
/// the seed and a random storage key; the state itself in the app's folder (on the web
/// in localStorage), AES-256-GCM under that storage key. Without a keyring the secrets
/// fall back to the app's own folder, as in 1.3.
class DefaultE2eeStorage implements E2eeStorage {
  @override
  int get cacheBudget => plat.isWeb ? 1500 * 1024 : 16 * 1024 * 1024;

  Future<String> _path(String file) async => plat.isWeb ? file : '${await plat.appDataDir()}${plat.pathSep}$file';

  @override
  Future<String?> secret(String accountId, String kind) async {
    final v = await Secrets.read(accountId, kind);
    if (v != null) return v;
    final p = await _path('$kind-$accountId.key');
    return plat.fileExists(p) ? plat.readText(p) : null;
  }

  @override
  Future<void> setSecret(String accountId, String kind, String? value) async {
    final ok = await Secrets.write(accountId, kind, value);
    final p = await _path('$kind-$accountId.key');
    if (value == null) {
      plat.deleteFile(p);
    } else if (!ok || !await Secrets.available()) {
      plat.writeText(p, value);
    }
  }

  Future<List<int>> _storeKey(String accountId) async {
    final k = await secret(accountId, 'e2ee-store');
    if (k != null) return base64.decode(k);
    final n = randomBytes(32);
    await setSecret(accountId, 'e2ee-store', base64.encode(n));
    return n;
  }

  @override
  Future<String?> blob(String accountId, String name) async {
    final p = await _path('e2ee2-$name-$accountId.bin');
    if (!plat.fileExists(p)) return null;
    final raw = plat.readText(p);
    if (raw == null || raw.isEmpty) return null;
    try {
      final all = base64.decode(raw);
      final plain = await aesOpen(await _storeKey(accountId), all.sublist(0, 12), all.sublist(12), utf8.encode('magnup-store|$name'));
      return utf8.decode(plain);
    } catch (_) {
      return null;
    }
  }

  @override
  Future<void> setBlob(String accountId, String name, String? value) async {
    final p = await _path('e2ee2-$name-$accountId.bin');
    if (value == null) {
      plat.deleteFile(p);
      return;
    }
    final nonce = randomBytes(12);
    final c = await aesSeal(await _storeKey(accountId), nonce, utf8.encode(value), utf8.encode('magnup-store|$name'));
    plat.writeTextAtomic(p, base64.encode([...nonce, ...c]));
  }
}

/// What an encrypted message holds once opened.
class E2eeContent {
  E2eeContent({this.text = '', this.files = const [], this.voice, this.unverified = false});
  final String text;

  /// A first-stage message that opened, but under a key of the other person this device
  /// has never accepted for them (the server could have made it): shown with a warning.
  final bool unverified;

  /// Encrypted attachments: `{id, k, np, cs, name, mime, size, w?, h?, th?}`.
  final List<Map<String, dynamic>> files;

  /// Voice message details: `{duration, waveform}`.
  final Map<String, dynamic>? voice;

  Map<String, dynamic> toJson() => {'t': text, if (files.isNotEmpty) 'a': files, if (voice != null) 'vo': voice};

  static E2eeContent fromJson(Map<String, dynamic> j) => E2eeContent(
        text: j['t'] as String? ?? '',
        files: [for (final a in (j['a'] as List<dynamic>? ?? const [])) (a as Map).cast<String, dynamic>()],
        voice: (j['vo'] as Map?)?.cast<String, dynamic>(),
      );
}

/// Why a message did not open.
enum E2eeFail {
  /// The key is not on this device yet (recovery passphrase).
  locked,

  /// Sent before this device existed, or its keys are gone: the history backup may have it.
  notForThisDevice,

  /// Broken, tampered with, or for another key.
  broken,

  /// An encrypted channel's message whose sender key has not reached this device (yet).
  waitingKey,

  /// An encrypted channel's message sent before this member joined (or before this
  /// device's copy of the sender key starts): it never opens here.
  beforeJoined,
}

/// A message to `peer` was not encrypted: the conversation had forward secrecy (v2) and
/// would now drop to the first stage with a key their account key does not confirm. The
/// app tells the person, [E2ee.acceptDowngrade]s, and sends only when asked again.
class E2eeHeld implements Exception {
  E2eeHeld(this.peer);
  final String peer;
  @override
  String toString() => 'E2eeHeld($peer)';
}

/// Someone's devices as their account key vouches for them.
class PeerDevices {
  PeerDevices(this.sign, this.legacy, this.devices);
  final List<int>? sign;
  final bool legacy;
  final Map<String, DeviceBundle> devices;
  final DateTime fetched = DateTime.now();
}

/// This device's own keys (second stage).
class DeviceState {
  DeviceState(this.id, this.ik, this.sk);
  final String id;
  final DhKey ik;
  final SignKey sk;

  /// Signed prekeys, newest first: `{id, key, sig, ts}`.
  final List<Map<String, dynamic>> spks = [];
  final Map<int, DhKey> otks = {};
  int nextOtk = 1;

  /// Sessions by the other device's id, the one used for sending first.
  final Map<String, List<RatchetSession>> sessions = {};

  Map<String, dynamic> toJson() => {
        'id': id,
        'ik': ik.toJson(),
        'sk': sk.toJson(),
        'spks': [for (final s in spks) {'id': s['id'], 'key': (s['key'] as DhKey).toJson(), 'sig': s['sig'], 'ts': s['ts']}],
        'otks': {for (final e in otks.entries) '${e.key}': e.value.toJson()},
        'next': nextOtk,
        'sessions': {for (final e in sessions.entries) e.key: [for (final s in e.value) s.toJson()]},
      };

  static DeviceState fromJson(Map<String, dynamic> j) {
    final d = DeviceState(j['id'] as String, DhKey.fromJson((j['ik'] as Map).cast()), SignKey.fromJson((j['sk'] as Map).cast()));
    for (final s in (j['spks'] as List<dynamic>)) {
      final m = (s as Map).cast<String, dynamic>();
      d.spks.add({'id': m['id'], 'key': DhKey.fromJson((m['key'] as Map).cast()), 'sig': m['sig'], 'ts': m['ts']});
    }
    for (final e in (j['otks'] as Map).cast<String, dynamic>().entries) {
      d.otks[int.parse(e.key)] = DhKey.fromJson((e.value as Map).cast());
    }
    d.nextOtk = (j['next'] as num).toInt();
    for (final e in (j['sessions'] as Map).cast<String, dynamic>().entries) {
      d.sessions[e.key] = [for (final s in (e.value as List<dynamic>)) RatchetSession.fromJson((s as Map).cast())];
    }
    return d;
  }
}

class E2eeAccount {
  E2eeStatus status = E2eeStatus.unknown;
  SimpleKeyPair? keyPair;
  String? myKey;

  /// The account seed while ready (the account signing and history keys come from it).
  List<int>? seed;
  SignKey? account;
  List<int>? histKey;

  /// The locked copy from the server, while `locked`.
  Map<String, dynamic>? backup;

  /// Public keys of others (null: they have none), and when each was fetched.
  final Map<String, String?> peers = {};

  /// First-stage keys accepted for each person: the one in use (`pins`), whether their
  /// account signing key signed it (`signedKeys`), and every key accepted before, newest
  /// first (`keys1`, to open older messages). A key the server reports later must be
  /// signed, or the account key must have changed (reported), to replace the pinned one.
  final Map<String, String> pins = {};
  final Set<String> signedKeys = {};
  final Map<String, List<String>> keys1 = {};

  /// People this device has used v2 with, and those for whom a drop to v1 was accepted.
  final Set<String> v2seen = {};
  final Set<String> downOk = {};
  final Set<String> rejectedNoted = {};
  final Map<String, Future<String?>> keyFetches = {};
  final Map<String, DateTime> fetched = {};
  final Map<String, SecretKey> shared = {};

  // ---- second stage
  DeviceState? device;

  /// One of my sessions still runs an app without per-device keys.
  bool legacySelf = true;
  final Map<String, PeerDevices> peerDevices = {};

  /// Account signing keys first seen for each person (base64), and those compared.
  final Map<String, String> known = {};
  final Map<String, String> verified = {};

  /// The scheme last used with each person (1 or 2).
  final Map<String, int> mode = {};

  /// Opened messages by id: `{h: tag, f: sender, p: the other person, d?: sender device,
  /// t, a?, vo?}`. A hit counts only for the same sender and conversation.
  final Map<String, Map<String, dynamic>> cache = {};
  bool historyBackup = true;
  bool restored = false;
  final List<Map<String, dynamic>> backupQueue = [];

  /// Session repair (karar 0048 §G): messages asked for again `{n, at}`, when requests
  /// went out, which requests this device answered and when.
  final Map<String, Map<String, int>> repairs = {};
  final List<int> repairTimes = [];
  final Set<String> answered = {};
  final List<int> answerTimes = [];
  // ---- encrypted channels (4.2, e2ee_channels.dart)

  /// My device's sender key per channel (by the channel's encryption id).
  final Map<String, ChannelOwnKey> chOwn = {};

  /// Other devices' sender keys: channel id → "user|device" → keys, newest first.
  final Map<String, Map<String, List<SenderKey>>> chKeys = {};

  /// Channels whose members changed: the next message goes under a new sender key.
  final Set<String> chRekey = {};
  Future<int>? chSync;

  /// Channels this device has seen encrypted (kept apart from the state above, so that it
  /// holds also while encryption is locked or set up again): a server that later leaves
  /// `e2ee` out cannot make the app write plain text there.
  final List<ChannelPin> chPins = [];
  Future<void>? chPinsLoad;
  bool chPinsLoaded = false;
  Future<void> chPinsSave = Future.value();

  Timer? _backupTimer, _saveTimer;
  Future<void> _lock = Future.value();
}

class E2ee {
  E2ee(this._request, {E2eeStorage? storage, this.kdfMemory = _argonMemory, this.kdfIterations = _argonIterations, DateTime Function()? clock})
      : storage = storage ?? DefaultE2eeStorage(),
        clock = clock ?? DateTime.now;

  /// The time (tests move it).
  final DateTime Function() clock;
  int get _now => clock().millisecondsSinceEpoch;

  /// Sends a `magnup/1` request for an account: (ok, result).
  final Future<(bool, Map<String, dynamic>)> Function(String accountId, String method, Map<String, dynamic> params) _request;
  final E2eeStorage storage;
  final int kdfMemory, kdfIterations;

  /// Someone's account key changed (`wasVerified`: they had been compared).
  void Function(String accountId, String user, bool wasVerified)? onIdentityChanged;

  /// The server reported a first-stage key for `user` that their account key does not
  /// vouch for; it was not used (once per person and run).
  void Function(String accountId, String user)? onKeyRejected;

  /// A conversation that had forward secrecy goes on at the first stage, under a key
  /// their account key signed (so still unreadable for the server).
  void Function(String accountId, String user)? onDowngrade;

  /// Something worth redrawing changed (a mode changed).
  void Function()? onChanged;

  /// The history backup was restored: locked lines can be tried again.
  void Function(String accountId)? onRestored;

  /// Sender keys of an encrypted channel arrived: its waiting lines can be tried again.
  void Function(String accountId)? onChannelKeys;

  final Map<String, E2eeAccount> accounts = {};
  final _x = X25519();
  final _aes = AesGcm.with256bits();
  final _hkdf = Hkdf(hmac: Hmac.sha256(), outputLength: 32);

  E2eeAccount of(String accountId) => accounts.putIfAbsent(accountId, E2eeAccount.new);

  /// Runs `f` alone for this account: ratchet state changes one step at a time.
  Future<T> _locked<T>(E2eeAccount a, Future<T> Function() f) {
    final prev = a._lock;
    final done = Completer<void>();
    a._lock = done.future;
    return prev.then((_) => f()).whenComplete(done.complete);
  }

  // ---- the seed on this device

  static const _secretKind = 'e2ee';

  Future<String?> _loadSeed(String accountId) => storage.secret(accountId, _secretKind);
  Future<void> _saveSeed(String accountId, String? seed) => storage.setSecret(accountId, _secretKind, seed);

  Future<SimpleKeyPair> _fromSeed(List<int> seed) => _x.newKeyPairFromSeed(seed);

  Future<String> _pub(SimpleKeyPair kp) async => base64.encode((await kp.extractPublicKey()).bytes);

  // ---- state

  /// Asks the server where this account stands, and opens the key on this device if it
  /// is there. Old servers without encryption leave the status `unknown`.
  Future<E2eeStatus> refresh(String accountId) async {
    final a = of(accountId);
    final (ok, r) = await _request(accountId, 'e2ee.backup', {'v': 2});
    if (!ok) return a.status = E2eeStatus.unknown;
    final key = r['key'] as String?;
    if (key == null) {
      // The protocol has no way to turn encryption off: a seed on this device whose key
      // the server no longer reports stays in use rather than falling back to plain text.
      final kept = await _loadSeed(accountId);
      if (kept != null) {
        try {
          final seed = base64.decode(kept);
          final kp = await _fromSeed(seed);
          a
            ..keyPair = kp
            ..myKey = await _pub(kp)
            ..status = E2eeStatus.ready;
          await _open(accountId, seed, r);
          return a.status;
        } catch (_) {}
      }
      a
        ..status = E2eeStatus.off
        ..keyPair = null
        ..seed = null
        ..myKey = null;
      return a.status;
    }
    final seedB64 = await _loadSeed(accountId);
    if (seedB64 != null) {
      try {
        final seed = base64.decode(seedB64);
        final kp = await _fromSeed(seed);
        if (await _pub(kp) == key) {
          a
            ..keyPair = kp
            ..myKey = key
            ..status = E2eeStatus.ready;
          await _open(accountId, seed, r);
          return a.status;
        }
      } catch (_) {}
    }
    a
      ..backup = r['backup'] as Map<String, dynamic>?
      ..myKey = key
      ..keyPair = null
      ..seed = null
      ..status = E2eeStatus.locked;
    return a.status;
  }

  /// With the seed at hand: the account keys, the saved state, and this device published.
  Future<void> _open(String accountId, List<int> seed, Map<String, dynamic> r) async {
    final a = of(accountId);
    a
      ..seed = seed
      ..account = await accountSignKey(seed)
      ..histKey = await historyKey(seed)
      ..legacySelf = r['legacy'] == true;
    await _load(accountId);
    final sign = b64(a.account!.pub);
    final ksig = await _keySig(a);
    // Accounts set up with 1.3–1.5 publish their signing key now (same seed, same key),
    // and accounts set up before 4.1 the signature over their first-stage key (servers
    // before 4.1 neither keep nor report it: `ksig` is then missing from the answer).
    final needSign = r.containsKey('sign') && r['sign'] != sign;
    final needKsig = r.containsKey('ksig') && r['ksig'] != ksig;
    if (r['key'] != null && r['backup'] is Map && (needSign || needKsig)) {
      final (ok, _) = await _request(accountId, 'e2ee.setup', {'key': a.myKey, 'backup': jsonEncode(r['backup']), 'sign': sign, 'ksig': ksig});
      if (!ok && needSign) return;
    }
    if (!r.containsKey('sign')) return; // an older server: first stage only
    await _locked(a, () => _publishDevice(accountId, serverDevice: r['device'] as String?, otksLeft: (r['otks'] as num?)?.toInt()));
  }

  Future<void> _load(String accountId) async {
    final a = of(accountId);
    final s = await storage.blob(accountId, 'state');
    if (s != null) {
      try {
        final j = jsonDecode(s) as Map<String, dynamic>;
        if (j['seedKey'] == a.myKey) {
          a.device = j['device'] == null ? null : DeviceState.fromJson((j['device'] as Map).cast());
          a.known
            ..clear()
            ..addAll(((j['known'] as Map?) ?? const {}).cast<String, String>());
          a.verified
            ..clear()
            ..addAll(((j['verified'] as Map?) ?? const {}).cast<String, String>());
          a.pins
            ..clear()
            ..addAll(((j['pins'] as Map?) ?? const {}).cast<String, String>());
          a.signedKeys
            ..clear()
            ..addAll(((j['signedKeys'] as List?) ?? const []).cast<String>());
          a.keys1
            ..clear()
            ..addAll(((j['keys1'] as Map?) ?? const {}).map((k, v) => MapEntry(k as String, (v as List).cast<String>().toList())));
          a.v2seen
            ..clear()
            ..addAll(((j['v2seen'] as List?) ?? const []).cast<String>());
          a.downOk
            ..clear()
            ..addAll(((j['downOk'] as List?) ?? const []).cast<String>());
          a.historyBackup = j['backup'] != false;
          a.restored = j['restored'] == true;
          a.backupQueue
            ..clear()
            ..addAll([for (final e in (j['queue'] as List<dynamic>? ?? const [])) (e as Map).cast<String, dynamic>()]);
          _loadChannels(a, j);
        }
      } catch (_) {}
    }
    final c = await storage.blob(accountId, 'cache');
    if (c != null) {
      try {
        final j = jsonDecode(c) as Map<String, dynamic>;
        if (j['seedKey'] == a.myKey) {
          a.cache
            ..clear()
            ..addAll(((j['m'] as Map?) ?? const {}).map((k, v) => MapEntry(k as String, (v as Map).cast<String, dynamic>())));
        }
      } catch (_) {}
    }
  }

  /// Writes the state now (before a message that used new ratchet keys goes out).
  Future<void> _save(String accountId) async {
    final a = of(accountId);
    a._saveTimer?.cancel();
    a._saveTimer = null;
    await storage.setBlob(
        accountId,
        'state',
        jsonEncode({
          'seedKey': a.myKey,
          'device': a.device?.toJson(),
          'known': a.known,
          'verified': a.verified,
          'pins': a.pins,
          'signedKeys': a.signedKeys.toList(),
          'keys1': a.keys1,
          'v2seen': a.v2seen.toList(),
          'downOk': a.downOk.toList(),
          'backup': a.historyBackup,
          'restored': a.restored,
          'queue': a.backupQueue,
          ..._saveChannels(a),
        }));
    _trimCache(a);
    await storage.setBlob(accountId, 'cache', jsonEncode({'seedKey': a.myKey, 'm': a.cache}));
  }

  void _saveSoon(String accountId) {
    final a = of(accountId);
    a._saveTimer ??= Timer(const Duration(milliseconds: 400), () {
      a._saveTimer = null;
      unawaited(_locked(a, () => _save(accountId)));
    });
  }

  void _trimCache(E2eeAccount a) {
    var size = 0;
    final ids = a.cache.keys.toList()..sort((x, y) => (int.tryParse(y) ?? 0).compareTo(int.tryParse(x) ?? 0));
    for (final id in ids) {
      size += jsonEncode(a.cache[id]).length + id.length;
      if (size > storage.cacheBudget) a.cache.remove(id);
    }
  }

  // ---- this device's keys

  static const _otkTarget = 50;
  static const _otkLow = 20;
  static const _spkEvery = Duration(days: 7);
  static const _spkKept = 4;

  Future<Map<String, dynamic>> _newSpk(DeviceState d) async {
    final key = await DhKey.generate();
    final id = (d.spks.isEmpty ? 0 : (d.spks.first['id'] as int)) + 1;
    final sig = await d.sk.sign(spkMessage(id, key.pub));
    return {'id': id, 'key': key, 'sig': b64(sig), 'ts': DateTime.now().millisecondsSinceEpoch};
  }

  /// Makes this device (once), renews its signed prekey weekly, keeps ~50 one-time
  /// prekeys on the server, and publishes. Called under the account's lock.
  Future<void> _publishDevice(String accountId, {String? serverDevice, int? otksLeft, bool force = false}) async {
    final a = of(accountId);
    final acct = a.account;
    if (acct == null) return;
    var d = a.device;
    var fresh = false;
    if (d == null) {
      d = a.device = DeviceState(newDeviceId(), await DhKey.generate(), await SignKey.fromSeed(randomBytes(32)));
      fresh = true;
    }
    final now = DateTime.now().millisecondsSinceEpoch;
    final known = serverDevice == d.id;
    var changed = fresh || force || !known;
    if (d.spks.isEmpty || now - (d.spks.first['ts'] as int) > _spkEvery.inMilliseconds) {
      d.spks.insert(0, await _newSpk(d));
      while (d.spks.length > _spkKept) {
        d.spks.removeLast();
      }
      changed = true;
    }
    final left = known ? (otksLeft ?? _otkTarget) : 0;
    final add = <Map<String, dynamic>>[];
    if (left < _otkLow) {
      if (!known) d.otks.clear();
      for (var i = left; i < _otkTarget; i++) {
        final k = await DhKey.generate();
        d.otks[d.nextOtk] = k;
        add.add({'id': d.nextOtk, 'pub': b64(k.pub)});
        d.nextOtk++;
      }
    }
    if (!changed && add.isEmpty) return;
    await _save(accountId);
    final spk = d.spks.first;
    final (ok, r) = await _request(accountId, 'e2ee.device.publish', {
      'id': d.id,
      'ik': b64(d.ik.pub),
      'sk': b64(d.sk.pub),
      'cert': b64(await acct.sign(deviceCertMessage(d.id, d.ik.pub, d.sk.pub))),
      'spk': {'id': spk['id'], 'pub': b64((spk['key'] as DhKey).pub), 'sig': spk['sig']},
      'otks': add,
    });
    if (!ok && r['code'] == 'conflict' && fresh) {
      // Extremely unlikely (a taken random id): try once more with a new device.
      a.device = null;
      return _publishDevice(accountId);
    }
    a.peerDevices.remove(_me(accountId));
  }

  /// The server says this device's one-time prekeys run low.
  Future<void> otksLow(String accountId, String device) async {
    final a = of(accountId);
    if (a.device?.id != device || a.status != E2eeStatus.ready) return;
    final (ok, r) = await _request(accountId, 'e2ee.backup', {'v': 2});
    if (!ok) return;
    await _locked(a, () => _publishDevice(accountId, serverDevice: r['device'] as String?, otksLeft: (r['otks'] as num?)?.toInt()));
  }

  /// My own name on this server (set by the app after `ready`).
  final Map<String, String> names = {};
  String _me(String accountId) => (names[accountId] ?? '').toLowerCase();

  // ---- the recovery passphrase

  static const _argonMemory = 19456; // KiB (OWASP's minimum for Argon2id)
  static const _argonIterations = 2;

  Future<SecretKey> _passKey(String passphrase, List<int> salt, {required int memory, required int iterations}) {
    final argon = Argon2id(parallelism: 1, memory: memory, iterations: iterations, hashLength: 32);
    return argon.deriveKeyFromPassword(password: passphrase, nonce: salt);
  }

  Future<Map<String, dynamic>> _lock(List<int> seed, String passphrase) async {
    final salt = randomBytes(16);
    final key = await _passKey(passphrase, salt, memory: kdfMemory, iterations: kdfIterations);
    final box = await _aes.encrypt(seed, secretKey: key, nonce: randomBytes(12), aad: utf8.encode('magnup-e2ee-backup-v1'));
    return {
      'v': 1,
      'kdf': 'argon2id',
      'm': kdfMemory,
      't': kdfIterations,
      'p': 1,
      'salt': base64.encode(salt),
      'n': base64.encode(box.nonce),
      'c': base64.encode(box.cipherText + box.mac.bytes),
    };
  }

  /// Sets up encryption: a new key, locked with `passphrase`. With `replace`, an earlier
  /// key is thrown away (its messages can no longer be read). Returns an error or null.
  /// Since 4.1 a replacement sends the account `password` (the server asks for it).
  Future<String?> setUp(String accountId, String passphrase, {bool replace = false, String? password}) async {
    final seed = randomBytes(32);
    final kp = await _fromSeed(seed);
    final key = await _pub(kp);
    final backup = await _lock(seed, passphrase);
    final acct = await accountSignKey(seed);
    final sign = b64(acct.pub);
    final ksig = b64(await acct.sign(keySigMessage(base64.decode(key))));
    final (ok, r) = await _request(accountId, 'e2ee.setup', {'key': key, 'backup': jsonEncode(backup), 'sign': sign, 'ksig': ksig, if (replace) 'replace': true, if (replace && password != null) 'password': password});
    if (!ok) return r['msg'] as String? ?? l10n.e2eeEnableFailed;
    await _saveSeed(accountId, base64.encode(seed));
    final a = of(accountId)
      ..keyPair = kp
      ..myKey = key
      ..backup = null
      ..device = null
      ..status = E2eeStatus.ready;
    a.shared.clear();
    a.cache.clear();
    a.backupQueue.clear();
    a.restored = true; // nothing to restore under a new key
    await storage.setBlob(accountId, 'state', null);
    await storage.setBlob(accountId, 'cache', null);
    final (ok2, r2) = await _request(accountId, 'e2ee.backup', {'v': 2});
    await _open(accountId, seed, ok2 ? r2 : {'legacy': true});
    return null;
  }

  /// Opens the key from the server's locked copy. Returns false for a wrong passphrase.
  /// A newly unlocked device then restores the encrypted history backup.
  Future<bool> unlock(String accountId, String passphrase) async {
    final a = of(accountId);
    final b = a.backup;
    if (b == null) return false;
    List<int> seed;
    try {
      final salt = base64.decode(b['salt'] as String);
      final key = await _passKey(passphrase, salt, memory: (b['m'] as num).toInt(), iterations: (b['t'] as num).toInt());
      final all = base64.decode(b['c'] as String);
      final box = SecretBox(all.sublist(0, all.length - 16), nonce: base64.decode(b['n'] as String), mac: Mac(all.sublist(all.length - 16)));
      seed = await _aes.decrypt(box, secretKey: key, aad: utf8.encode('magnup-e2ee-backup-v1'));
      final kp = await _fromSeed(seed);
      if (await _pub(kp) != a.myKey) return false;
      await _saveSeed(accountId, base64.encode(seed));
      a
        ..keyPair = kp
        ..backup = null
        ..status = E2eeStatus.ready;
    } catch (_) {
      return false;
    }
    final (ok, r) = await _request(accountId, 'e2ee.backup', {'v': 2});
    await _open(accountId, seed, ok ? r : {'legacy': true});
    if (!a.restored) unawaited(restoreHistory(accountId));
    return true;
  }

  /// Locks the same key with a new passphrase.
  Future<String?> changePassphrase(String accountId, String passphrase) async {
    final a = of(accountId);
    final seedB64 = await _loadSeed(accountId);
    if (a.status != E2eeStatus.ready || seedB64 == null) return l10n.e2eeEnableHereFirst;
    final backup = await _lock(base64.decode(seedB64), passphrase);
    final (ok, r) = await _request(accountId, 'e2ee.setup',
        {'key': a.myKey, 'backup': jsonEncode(backup), if (a.account != null) ...{'sign': b64(a.account!.pub), 'ksig': await _keySig(a)}});
    return ok ? null : (r['msg'] as String? ?? l10n.commonChangeFailed);
  }

  /// Forgets the key on this device (signing out, wiping). The device leaves the server.
  Future<void> forget(String accountId) async {
    final a = accounts[accountId];
    final d = a?.device;
    if (d != null) {
      try {
        await _request(accountId, 'e2ee.device.remove', {'id': d.id}).timeout(const Duration(seconds: 3));
      } catch (_) {}
    }
    await _saveSeed(accountId, null);
    await storage.setSecret(accountId, 'e2ee-store', null);
    await storage.setBlob(accountId, 'state', null);
    await storage.setBlob(accountId, 'cache', null);
    accounts.remove(accountId);
  }

  // ---- others' keys

  /// The server says someone's keys changed (`e2ee.key`): asked again (and checked) the
  /// next time they are needed, never taken from the event as they are.
  void keyChanged(String accountId, String user) {
    final a = of(accountId);
    final u = user.toLowerCase();
    a.fetched.remove(u);
    a.peerDevices.remove(u);
    a.shared.clear();
  }

  /// This account's signature over its first-stage key (null before the seed is open).
  Future<String?> _keySig(E2eeAccount a) async {
    final acct = a.account, key = a.myKey;
    if (acct == null || key == null) return null;
    return b64(await acct.sign(keySigMessage(base64.decode(key))));
  }

  static Future<bool> _keySigOk(String sign, String key, String ksig) async {
    try {
      return await SignKey.verify(unb64(sign), keySigMessage(unb64(key)), unb64(ksig));
    } catch (_) {
      return false;
    }
  }

  /// Decides which first-stage key to use for `u` from what the server (or the
  /// Yakındakiler member list) reports: `key`, their account signing key `sign` and its
  /// signature `ksig` over the key (4.1). A key signed by their known signing key is
  /// taken. Otherwise the pinned key stays: a key never just goes away (there is no
  /// "off"), and a different key under the same signing key is the server's, not theirs.
  /// Only a first key, or one after a reported identity change, is taken unsigned (first
  /// use, as for the signing key itself).
  Future<String?> _acceptKey(String accountId, String u, String? key, String? sign, String? ksig) async {
    final a = of(accountId);
    if (sign != null) _seeSign(accountId, u, sign);
    final known = a.known[u];
    final pin = a.pins[u];
    if (key == null) return pin;
    if (known != null && ksig != null && await _keySigOk(known, key, ksig)) {
      _pin(accountId, u, key, signed: true);
      return key;
    }
    if (key == pin) return key;
    if (pin != null && known != null) {
      if (a.rejectedNoted.add(u)) onKeyRejected?.call(accountId, u);
      return pin;
    }
    // A person without a signing key (set up with 1.3–1.5) who made a new key.
    if (pin != null) onIdentityChanged?.call(accountId, u, false);
    _pin(accountId, u, key, signed: false);
    return key;
  }

  void _pin(String accountId, String u, String key, {required bool signed}) {
    final a = of(accountId);
    final was = (a.pins[u], a.signedKeys.contains(u));
    a.pins[u] = key;
    if (signed) {
      a.signedKeys.add(u);
    } else if (was.$1 != key) {
      a.signedKeys.remove(u);
    }
    final hist = a.keys1.putIfAbsent(u, () => []);
    if (hist.firstOrNull != key) {
      hist
        ..remove(key)
        ..insert(0, key);
      while (hist.length > 8) {
        hist.removeLast();
      }
    }
    if (was != (key, a.signedKeys.contains(u))) _saveSoon(accountId);
  }

  /// Whether `key` is (or was) accepted as `u`'s first-stage key; asks the server once
  /// when it is not known yet.
  Future<bool> _knownKey(String accountId, String u, String key) async {
    final a = of(accountId);
    if (a.keys1[u]?.contains(key) == true) return true;
    if (a.fetched[u] == null) await peerKey(accountId, u);
    return a.keys1[u]?.contains(key) == true;
  }

  /// Whether the first-stage key in use for `peer` is signed by their account key.
  bool keySigned(String accountId, String peer) {
    final a = of(accountId);
    final u = peer.toLowerCase();
    return a.signedKeys.contains(u) && a.pins[u] != null;
  }

  void devicesChanged(String accountId, String user) => of(accountId).peerDevices.remove(user.toLowerCase());

  /// Notes someone's account signing key; a change is reported once.
  void _seeSign(String accountId, String user, String sign) {
    final a = of(accountId);
    final u = user.toLowerCase();
    if (u == _me(accountId)) return;
    final old = a.known[u];
    if (old == sign) return;
    a.known[u] = sign;
    if (old != null) {
      final was = a.verified.remove(u) != null;
      // A new account key (a new seed): the first-stage key starts again from first use.
      a.pins.remove(u);
      a.signedKeys.remove(u);
      a.v2seen.remove(u);
      a.downOk.remove(u);
      a.rejectedNoted.remove(u);
      onIdentityChanged?.call(accountId, u, was);
    }
    _saveSoon(accountId);
  }

  Future<String?> peerKey(String accountId, String user) async {
    final a = of(accountId);
    final u = user.toLowerCase();
    final when = a.fetched[u];
    if (when != null && DateTime.now().difference(when) < const Duration(minutes: 10)) return a.peers[u];
    // Many lines opening at once ask once.
    final running = a.keyFetches[u];
    if (running != null) return running;
    final f = a.keyFetches[u] = _fetchKey(accountId, user);
    try {
      return await f;
    } finally {
      a.keyFetches.remove(u);
    }
  }

  Future<String?> _fetchKey(String accountId, String user) async {
    final a = of(accountId);
    final u = user.toLowerCase();
    final (ok, r) = await _request(accountId, 'e2ee.keys', {'users': [user]});
    if (!ok) return a.peers[u] ?? a.pins[u];
    final key = (r['keys'] as Map?)?.values.firstOrNull as String?;
    final sign = (r['sign'] as Map?)?.values.firstOrNull as String?;
    final ksig = (r['ksig'] as Map?)?.values.firstOrNull as String?;
    a.peers[u] = await _acceptKey(accountId, u, key, sign, ksig);
    a.fetched[u] = DateTime.now();
    return a.peers[u];
  }

  /// Someone's verified devices (10 minutes in memory; `e2ee.devices` events clear it).
  Future<PeerDevices?> devicesOf(String accountId, String user, {bool force = false}) async {
    final a = of(accountId);
    final u = user.toLowerCase();
    final c = a.peerDevices[u];
    if (!force && c != null && DateTime.now().difference(c.fetched) < const Duration(minutes: 10)) return c;
    final (ok, r) = await _request(accountId, 'e2ee.devices', {'users': [u]});
    if (!ok) return c;
    final j = ((r['users'] as Map?)?[u] as Map?)?.cast<String, dynamic>();
    if (j == null) return null;
    final signB64 = j['sign'] as String?;
    final isMe = u == _me(accountId);
    // My own devices must carry my own signing key; anyone else's is noted (TOFU) and
    // compared through the safety number.
    if (isMe && (signB64 == null || a.account == null || signB64 != b64(a.account!.pub))) {
      return a.peerDevices[u] = PeerDevices(null, j['legacy'] == true, {});
    }
    if (!isMe && signB64 != null) _seeSign(accountId, u, signB64);
    final sign = signB64 == null ? null : unb64(signB64);
    final devs = <String, DeviceBundle>{};
    if (sign != null) {
      for (final d in (j['devices'] as List<dynamic>? ?? const [])) {
        try {
          final b = DeviceBundle.fromJson((d as Map).cast());
          if (await b.verify(sign)) devs[b.id] = b;
        } catch (_) {}
      }
    }
    return a.peerDevices[u] = PeerDevices(sign, j['legacy'] == true, devs);
  }

  Future<SecretKey> _sharedKey(E2eeAccount a, String myKey, String otherKey) async {
    final id = '$myKey|$otherKey';
    final cached = a.shared[id];
    if (cached != null) return cached;
    final secret = await _x.sharedSecretKey(
      keyPair: a.keyPair!,
      remotePublicKey: SimplePublicKey(base64.decode(otherKey), type: KeyPairType.x25519),
    );
    final keys = [myKey, otherKey]..sort();
    final k = await _hkdf.deriveKey(secretKey: secret, nonce: utf8.encode('magnup-dm-v1'), info: utf8.encode(keys.join('|')));
    a.shared[id] = k;
    return k;
  }

  // ---- Yakındakiler (karar 0051 §A)

  /// This device's end-to-end signing key and device id, when it has one: Yakındakiler
  /// reuses it as the device's nearby key.
  ({List<int> seed, List<int> pub, String device})? nearbyDeviceKey(String accountId) {
    final d = of(accountId).device;
    if (of(accountId).status != E2eeStatus.ready || d == null) return null;
    return (seed: d.sk.seed, pub: d.sk.pub, device: d.id);
  }

  /// My account's X25519 public key (base64) while encryption is ready on this device.
  String? nearbyMyKey(String accountId) => of(accountId).status == E2eeStatus.ready ? of(accountId).myKey : null;

  /// A private Yakındakiler message: the first-stage payload (`{v: 1, n, c, k, r}`) for a
  /// person whose key the app kept from the server's member list, so no network is needed.
  /// The server later stores it in the private chat as it is. Null without keys. The
  /// list's key goes through the same checks as online ([_acceptKey]): with their signing
  /// key and its signature (4.1 servers) it must verify, and it never replaces a key
  /// pinned for them before.
  Future<Map<String, dynamic>?> sealNearby(String accountId, String user, String? listKey, String text, {String? sign, String? ksig}) async {
    final a = of(accountId);
    if (a.status != E2eeStatus.ready || a.keyPair == null || a.myKey == null) return null;
    final theirKey = await _acceptKey(accountId, user.toLowerCase(), listKey, sign, ksig);
    if (theirKey == null) return null;
    final key = await _sharedKey(a, a.myKey!, theirKey);
    final box = await _aes.encrypt(utf8.encode(text), secretKey: key, nonce: randomBytes(12), aad: _aad(a.myKey!, theirKey));
    return {'v': 1, 'n': base64.encode(box.nonce), 'c': base64.encode(box.cipherText + box.mac.bytes), 'k': a.myKey, 'r': theirKey};
  }

  /// Opens a private Yakındakiler message (sent or received) between `from` and `peer`;
  /// null when it cannot. A key not accepted for the other person is marked in the text.
  Future<String?> openNearby(String accountId, Map<String, dynamic> payload, {required String from, required String peer}) async {
    if (of(accountId).status != E2eeStatus.ready) return null;
    final (c, _) = await _decryptV1(accountId, payload, from, peer);
    if (c == null) return null;
    return c.unverified ? '${l10n.e2eeUnverifiedSender} ${c.text}' : c.text;
  }

  static List<int> _aad(String k, String r) => utf8.encode('magnup-dm-v1|$k|$r');
  static List<int> _aadFiles(String k, String r) => utf8.encode('magnup-dm-v1a|$k|$r');

  // ---- safety numbers

  /// The 60-digit safety number with `peer`, or null when either side has no signing key.
  Future<String?> safetyNumber(String accountId, String peer) async {
    final a = of(accountId);
    final mine = a.account;
    if (mine == null) return null;
    await peerKey(accountId, peer);
    final theirs = a.known[peer.toLowerCase()];
    if (theirs == null) return null;
    return safetyNumberOf(mine.pub, _me(accountId), unb64(theirs), peer);
  }

  /// What the QR code holds: both names and keys, to compare on another screen.
  String? safetyCode(String accountId, String peer) {
    final a = of(accountId);
    final mine = a.account, theirs = a.known[peer.toLowerCase()];
    if (mine == null || theirs == null) return null;
    return 'magnup-guvenlik:1:${_me(accountId)}:${b64url(mine.pub)}:${peer.toLowerCase()}:${b64url(unb64(theirs))}';
  }

  /// Compares a QR code scanned from `peer`'s screen with what this device knows (karar
  /// 0048 §G): true when both names and both account keys match, false when it is a
  /// safety code that does not match, null when it is not a safety code at all.
  bool? checkSafetyCode(String accountId, String peer, String scanned) {
    final parts = scanned.trim().split(':');
    if (parts.length != 6 || parts[0] != 'magnup-guvenlik' || parts[1] != '1') return null;
    final a = of(accountId);
    final mine = a.account, theirs = a.known[peer.toLowerCase()];
    if (mine == null || theirs == null) return false;
    // On their screen they come first: their name and key, then mine.
    final want = ['magnup-guvenlik', '1', peer.toLowerCase(), b64url(unb64(theirs)), _me(accountId), b64url(mine.pub)];
    var same = true;
    for (var i = 0; i < 6; i++) {
      same &= i == 2 || i == 4 ? parts[i].toLowerCase() == want[i] : parts[i] == want[i];
    }
    return same;
  }

  bool isVerified(String accountId, String peer) {
    final a = of(accountId);
    final u = peer.toLowerCase();
    return a.verified[u] != null && a.verified[u] == a.known[u];
  }

  Future<void> setVerified(String accountId, String peer, bool on) async {
    final a = of(accountId);
    final u = peer.toLowerCase();
    final k = a.known[u];
    if (on && k != null) {
      a.verified[u] = k;
    } else {
      a.verified.remove(u);
    }
    await _locked(a, () => _save(accountId));
  }

  // ---- messages

  /// Whether a private chat with `peer` goes v2 (2), v1 (1) or unencrypted (0).
  Future<int> modeFor(String accountId, String peer) async {
    final a = of(accountId);
    if (a.status != E2eeStatus.ready || a.keyPair == null) return 0;
    if (await peerKey(accountId, peer) == null) return 0;
    var m = 1;
    if (a.device != null && a.account != null && !a.legacySelf) {
      final p = await devicesOf(accountId, peer);
      final mine = await devicesOf(accountId, _me(accountId));
      if (p != null && p.sign != null && !p.legacy && p.devices.isNotEmpty && mine != null && !mine.legacy) m = 2;
    }
    final u = peer.toLowerCase();
    if (m == 2 && (a.v2seen.add(u) | a.downOk.remove(u))) _saveSoon(accountId);
    if (a.mode[u] != m) {
      a.mode[u] = m;
      onChanged?.call();
    }
    return m;
  }

  /// The person was told that a conversation dropped from v2 to the first stage: the next
  /// message goes (see [E2eeHeld]).
  void acceptDowngrade(String accountId, String peer) {
    if (of(accountId).downOk.add(peer.toLowerCase())) _saveSoon(accountId);
  }

  /// The encrypted payload for a private message to `peer`, or null when it cannot be
  /// encrypted (we or they have not set up encryption): then it goes as before. Throws
  /// [E2eeHeld] instead of dropping a v2 conversation to an unconfirmed first-stage key.
  Future<Map<String, dynamic>?> encrypt(String accountId, String peer, E2eeContent content) async {
    final a = of(accountId);
    final m = await modeFor(accountId, peer);
    if (m == 0) return null;
    if (m == 2) {
      final p = await _locked(a, () => _encryptV2(accountId, peer, content));
      if (p != null) return p;
    }
    final u = peer.toLowerCase();
    if (a.v2seen.contains(u) && !a.downOk.contains(u)) {
      if (!keySigned(accountId, u)) throw E2eeHeld(peer);
      a.downOk.add(u);
      _saveSoon(accountId);
      onDowngrade?.call(accountId, u);
    }
    return _encryptV1(accountId, peer, content);
  }

  Future<Map<String, dynamic>?> _encryptV1(String accountId, String peer, E2eeContent content) async {
    final a = of(accountId);
    final their = await peerKey(accountId, peer);
    if (their == null || a.myKey == null) return null;
    final key = await _sharedKey(a, a.myKey!, their);
    final box = await _aes.encrypt(utf8.encode(content.text), secretKey: key, nonce: randomBytes(12), aad: _aad(a.myKey!, their));
    final out = <String, dynamic>{'v': 1, 'n': base64.encode(box.nonce), 'c': base64.encode(box.cipherText + box.mac.bytes), 'k': a.myKey, 'r': their};
    if (content.files.isNotEmpty || content.voice != null) {
      final extra = jsonEncode({if (content.files.isNotEmpty) 'a': content.files, if (content.voice != null) 'vo': content.voice});
      final fb = await _aes.encrypt(utf8.encode(extra), secretKey: key, nonce: randomBytes(12), aad: _aadFiles(a.myKey!, their));
      out['a'] = {'n': base64.encode(fb.nonce), 'c': base64.encode(fb.cipherText + fb.mac.bytes)};
    }
    return out;
  }

  /// Seals the body once and its key for every device of `peer` and my other devices.
  Future<Map<String, dynamic>?> _encryptV2(String accountId, String peer, E2eeContent content) async {
    final a = of(accountId);
    final d = a.device;
    if (d == null) return null;
    final me = _me(accountId);
    final theirs = await devicesOf(accountId, peer);
    final mine = await devicesOf(accountId, me);
    if (theirs == null || mine == null || theirs.devices.isEmpty) return null;
    final targets = <DeviceBundle>[...theirs.devices.values, ...mine.devices.values.where((b) => b.id != d.id)];
    final (ck, nonce, body) = await sealBody(utf8.encode(jsonEncode(content.toJson())), bodyAad(d.id, me, peer));
    final env = await _sealFor(accountId, d, targets, ck);
    // The ratchet moved: on disk before the message leaves.
    await _save(accountId);
    return {'v': 2, 'd': d.id, 'n': b64(nonce), 'c': b64(body), 'e': env};
  }

  /// Seals `plain` in this device's Double Ratchet session with each of `targets` (verified
  /// devices), starting sessions with X3DH where there are none. The caller saves the state
  /// before the envelopes leave.
  Future<Map<String, dynamic>> _sealFor(String accountId, DeviceState d, List<DeviceBundle> targets, List<int> plain) async {
    // One-time prekeys for devices without a session, at most 20 per request.
    final need = [for (final b in targets) if ((d.sessions[b.id] ?? const []).isEmpty) b.id];
    final otks = <String, dynamic>{};
    for (var i = 0; i < need.length; i += 20) {
      final (ok, r) = await _request(accountId, 'e2ee.claim', {'devices': need.sublist(i, min(i + 20, need.length))});
      if (ok) otks.addAll(((r['otks'] as Map?) ?? const {}).cast<String, dynamic>());
    }
    for (final b in targets) {
      if (!need.contains(b.id)) continue;
      final o = (otks[b.id] as Map?)?.cast<String, dynamic>();
      b
        ..otkId = o == null ? null : (o['id'] as num).toInt()
        ..otk = o == null ? null : unb64(o['pub'] as String);
      d.sessions[b.id] = [await x3dhInitiate(myDevice: d.id, myIk: d.ik, b: b)];
    }
    final env = <String, dynamic>{};
    for (final b in targets) {
      env[b.id] = await d.sessions[b.id]!.first.encrypt(plain);
    }
    return env;
  }

  static String _tag(Map<String, dynamic> p) {
    final c = p['c'] as String? ?? '';
    return '${c.length}.${c.length > 24 ? c.substring(c.length - 24) : c}';
  }

  /// Keeps what I sent (my own envelope is not in the message) and backs it up.
  Future<void> remember(String accountId, String msgid, String peer, Map<String, dynamic> payload, E2eeContent content, {int? ts, int? expires}) async {
    final a = of(accountId);
    a.cache[msgid] = {
      'h': _tag(payload),
      'f': _me(accountId),
      'p': peer.toLowerCase(),
      if ((payload['v'] == 2 || payload['v'] == 3) && payload['d'] is String) 'd': payload['d'],
      if (expires != null) 'x': expires,
      ...content.toJson(),
    };
    if (payload['v'] == 2 || payload['v'] == 3) _queueBackup(accountId, msgid, peer.toLowerCase(), _me(accountId), ts, payload, content, expires: expires);
    _saveSoon(accountId);
  }

  /// Opens a payload. `from` sent it; `peer` is the other person of the conversation.
  ///
  /// `expires` (disappearing messages) is kept with what opened, so it goes from this
  /// device and its history backup when the time is up.
  Future<(E2eeContent?, E2eeFail?)> decrypt(String accountId, Map<String, dynamic> p, {String? msgid, String from = '', String peer = '', int? ts, int? expires}) async {
    final a = of(accountId);
    final me = _me(accountId), fromL = from.toLowerCase(), peerL = peer.toLowerCase();
    // In a private chat a message is from me or from the other person, no one else.
    if (fromL.isNotEmpty && peerL.isNotEmpty && fromL != me && fromL != peerL) return (null, E2eeFail.broken);
    final hit = msgid == null ? null : a.cache[msgid];
    if (hit != null && hit['h'] == _tag(p) && _fits(accountId, hit, fromL, peerL)) return (E2eeContent.fromJson(hit), null);
    if (a.status != E2eeStatus.ready || a.keyPair == null) return (null, E2eeFail.locked);
    if (p['v'] == 2) {
      return _locked(a, () async {
        final tag = _tag(p);
        final first = await _decryptV2(accountId, p, msgid, from, peer, ts, tag: tag, expires: expires);
        if (first.$1 != null) return first;
        // The sender sealed it again for this device after a repair request (`r`).
        final again = ((p['r'] as Map?)?[a.device?.id] as Map?)?.cast<String, dynamic>();
        if (again == null || again['v'] != 2) return first;
        final second = await _decryptV2(accountId, again, msgid, from, peer, ts, tag: tag, expires: expires);
        return second.$1 != null ? second : first;
      });
    }
    return _decryptV1(accountId, p, fromL, peerL);
  }

  /// Whether a cached message may stand for a line from `from` in the conversation with
  /// `peer`: the server picks message ids, so a hit counts only for the same sender and
  /// conversation. Entries from before 4.1 carry neither; they are bound on first use.
  bool _fits(String accountId, Map<String, dynamic> hit, String fromL, String peerL) {
    if (fromL.isEmpty || peerL.isEmpty) return hit['f'] == null && hit['p'] == null;
    if (hit['f'] == null && hit['p'] == null) {
      hit['f'] = fromL;
      hit['p'] = peerL;
      _saveSoon(accountId);
      return true;
    }
    return hit['f'] == fromL && hit['p'] == peerL;
  }

  /// A first-stage message. `k` is the sender's key and `r` the recipient's; the other
  /// person's key must be one accepted for them, otherwise the content is marked
  /// [E2eeContent.unverified] (the server can compute a key with anyone's public key).
  Future<(E2eeContent?, E2eeFail?)> _decryptV1(String accountId, Map<String, dynamic> p, String fromL, String peerL) async {
    final a = of(accountId);
    final k = p['k'] as String?, r = p['r'] as String?;
    if (a.myKey == null || k == null || r == null) return (null, E2eeFail.broken);
    final me = _me(accountId);
    String? other, otherUser;
    if (fromL.isEmpty) {
      other = k == a.myKey ? r : (r == a.myKey ? k : null);
    } else if (fromL == me) {
      // Sent by me (another device of mine): my key is the sender's.
      if (k != a.myKey) return (null, E2eeFail.broken);
      other = r;
      otherUser = peerL.isEmpty ? null : peerL;
    } else {
      if (r != a.myKey) return (null, E2eeFail.broken);
      other = k;
      otherUser = fromL;
    }
    if (other == null) return (null, E2eeFail.broken);
    try {
      final key = await _sharedKey(a, a.myKey!, other);
      final all = base64.decode(p['c'] as String);
      final box = SecretBox(all.sublist(0, all.length - 16), nonce: base64.decode(p['n'] as String), mac: Mac(all.sublist(all.length - 16)));
      final text = utf8.decode(await _aes.decrypt(box, secretKey: key, aad: _aad(k, r)));
      var files = const <Map<String, dynamic>>[];
      Map<String, dynamic>? voice;
      final f = (p['a'] as Map?)?.cast<String, dynamic>();
      if (f != null) {
        final fc = base64.decode(f['c'] as String);
        final fbox = SecretBox(fc.sublist(0, fc.length - 16), nonce: base64.decode(f['n'] as String), mac: Mac(fc.sublist(fc.length - 16)));
        final j = jsonDecode(utf8.decode(await _aes.decrypt(fbox, secretKey: key, aad: _aadFiles(k, r)))) as Map<String, dynamic>;
        files = [for (final x in (j['a'] as List<dynamic>? ?? const [])) (x as Map).cast<String, dynamic>()];
        voice = (j['vo'] as Map?)?.cast<String, dynamic>();
      }
      final ok = otherUser != null && await _knownKey(accountId, otherUser, other);
      return (E2eeContent(text: text, files: files, voice: voice, unverified: !ok), null);
    } catch (_) {
      return (null, E2eeFail.broken);
    }
  }

  Future<(E2eeContent?, E2eeFail?)> _decryptV2(String accountId, Map<String, dynamic> p, String? msgid, String from, String peer, int? ts,
      {required String tag, int? expires}) async {
    final a = of(accountId);
    final hit = msgid == null ? null : a.cache[msgid];
    if (hit != null && hit['h'] == tag && _fits(accountId, hit, from.toLowerCase(), peer.toLowerCase())) return (E2eeContent.fromJson(hit), null);
    final d = a.device;
    if (d == null) return (null, E2eeFail.notForThisDevice);
    final env = ((p['e'] as Map?)?[d.id] as Map?)?.cast<String, dynamic>();
    final sender = p['d'] as String? ?? '';
    if (env == null || sender == d.id) return (null, E2eeFail.notForThisDevice);
    final me = _me(accountId);
    final fromL = from.toLowerCase();
    // Who it was for: me, or (sent from my other device) the other person.
    final to = fromL == me ? peer.toLowerCase() : me;
    final (ck, keep, fail) = await _openEnvelope(accountId, d, fromL, sender, env);
    if (ck == null || keep == null) return (null, fail ?? E2eeFail.broken);
    E2eeContent content;
    try {
      final body = await aesOpen(ck, unb64(p['n'] as String), unb64(p['c'] as String), bodyAad(sender, fromL, to));
      content = E2eeContent.fromJson(jsonDecode(utf8.decode(body)) as Map<String, dynamic>);
    } catch (_) {
      return (null, E2eeFail.broken);
    }
    keep();
    if (msgid != null) {
      final other = to == me ? fromL : to;
      a.cache[msgid] = {'h': tag, 'f': fromL, 'p': other, 'd': sender, if (expires != null) 'x': expires, ...content.toJson()};
      _queueBackup(accountId, msgid, other, fromL, ts, p, content, expires: expires, tag: tag);
      a.repairs.remove(msgid);
    }
    _saveSoon(accountId);
    return (content, null);
  }

  /// Opens a Double Ratchet envelope that `fromL`'s device `sender` made for this device
  /// (a message's content key, or a channel's sender key). Works on copies: returns the
  /// plaintext and a function that keeps the session's new state, to be called once what
  /// is inside checked out.
  Future<(List<int>?, void Function()?, E2eeFail?)> _openEnvelope(String accountId, DeviceState d, String fromL, String sender, Map<String, dynamic> env) async {
    var devs = await devicesOf(accountId, fromL);
    var dev = devs?.devices[sender];
    if (dev == null) {
      devs = await devicesOf(accountId, fromL, force: true);
      dev = devs?.devices[sender];
    }
    if (dev == null) return (null, null, E2eeFail.broken);
    final list = d.sessions[sender] ??= [];
    final x = (env['x'] as Map?)?.cast<String, dynamic>();
    final ek = x?['ek'] as String?;
    final matching = ek == null ? <RatchetSession>[] : list.where((t) => t.baseKey == ek).toList();
    // Work on copies: nothing changes unless the whole message opens.
    List<int>? ck;
    RatchetSession? old, next;
    int? spentOtk;
    if (x == null || matching.isNotEmpty) {
      for (final s in x == null ? list : matching) {
        final copy = RatchetSession.fromJson(s.toJson());
        try {
          ck = await copy.decrypt(env);
          old = s;
          next = copy;
          break;
        } catch (_) {}
      }
    } else {
      // A first message: X3DH as the responder, with the sender's verified identity key.
      try {
        if (!_same(unb64(x['ik'] as String), dev.ik)) return (null, null, E2eeFail.broken);
        final spk = d.spks.where((s) => s['id'] == (x['s'] as num).toInt()).firstOrNull;
        final o = (x['o'] as num?)?.toInt();
        final otk = o == null ? null : d.otks[o];
        if (spk == null || (o != null && otk == null)) return (null, null, E2eeFail.notForThisDevice);
        final s = await x3dhRespond(
          myDevice: d.id,
          myIk: d.ik,
          spk: spk['key'] as DhKey,
          otk: otk,
          theirDevice: sender,
          theirIk: dev.ik,
          ek: unb64(ek!),
        );
        ck = await s.decrypt(env);
        next = s;
        spentOtk = o;
      } catch (_) {
        return (null, null, E2eeFail.broken);
      }
    }
    if (ck == null || next == null) return (null, null, E2eeFail.broken);
    final kept = next;
    void keep() {
      if (spentOtk != null) d.otks.remove(spentOtk);
      // The session that just worked is the one to answer on; at most three per device.
      if (old != null) list.remove(old);
      list.insert(0, kept);
      while (list.length > 3) {
        list.removeLast();
      }
    }

    return (ck, keep, null);
  }

  static bool _same(List<int> x, List<int> y) {
    if (x.length != y.length) return false;
    var d = 0;
    for (var i = 0; i < x.length; i++) {
      d |= x[i] ^ y[i];
    }
    return d == 0;
  }

  // ---- history backup

  static const _chunkChars = 30000;

  void _queueBackup(String accountId, String msgid, String peer, String from, int? ts, Map<String, dynamic> p, E2eeContent c, {int? expires, String? tag}) {
    final a = of(accountId);
    if (!a.historyBackup || a.histKey == null) return;
    if (expires != null && expires <= _now) return;
    final j = c.toJson();
    // Thumbnails are kept only if small; the attachment key is enough to open the file.
    if (jsonEncode(j).length > _chunkChars ~/ 2) {
      j['a'] = [for (final f in c.files) Map<String, dynamic>.of(f)..remove('th')];
    }
    a.backupQueue.add({'id': msgid, 'h': tag ?? _tag(p), 'p': peer, 'f': from, if (ts != null) 'ts': ts, if (expires != null) 'x': expires, ...j});
    if (a.backupQueue.length >= 40) {
      unawaited(flushBackup(accountId));
    } else {
      a._backupTimer ??= Timer(const Duration(seconds: 15), () => unawaited(flushBackup(accountId)));
    }
  }

  /// Sends the queued entries to the server as encrypted chunks. Disappearing messages go
  /// in chunks of their own that name when the last of them expires: the server deletes
  /// those chunks then (karar 0048 §G).
  Future<void> flushBackup(String accountId) async {
    final a = of(accountId);
    a._backupTimer?.cancel();
    a._backupTimer = null;
    final key = a.histKey;
    if (key == null || a.backupQueue.isEmpty || !a.historyBackup) return;
    final now = _now;
    a.backupQueue.removeWhere((e) => e['x'] is int && (e['x'] as int) <= now);
    final all = List<Map<String, dynamic>>.of(a.backupQueue);
    final lasting = [for (final e in all) if (e['x'] == null) e];
    final passing = [for (final e in all) if (e['x'] != null) e]..sort((x, y) => (x['x'] as int).compareTo(y['x'] as int));
    for (final group in [lasting, passing]) {
      var start = 0;
      while (start < group.length) {
        final part = <Map<String, dynamic>>[];
        var size = 0;
        for (var i = start; i < group.length; i++) {
          final n = jsonEncode(group[i]).length;
          if (part.isNotEmpty && size + n > _chunkChars) break;
          part.add(group[i]);
          size += n;
        }
        final expires = part.every((e) => e['x'] is int) ? part.map((e) => e['x'] as int).reduce(max) : null;
        final id = b64url(randomBytes(16));
        final (ok, _) = await _request(accountId, 'e2ee.history.put', {'id': id, 'data': await sealHistory(key, id, part), if (expires != null) 'expires': expires});
        if (!ok) {
          _saveSoon(accountId);
          return;
        }
        start += part.length;
        for (final e in part) {
          a.backupQueue.remove(e);
        }
      }
    }
    _saveSoon(accountId);
  }

  /// Opens the server's history backup into this device's cache. Returns how many
  /// messages were restored, or null when it could not be read.
  Future<int?> restoreHistory(String accountId) async {
    final a = of(accountId);
    final key = a.histKey;
    if (key == null) return null;
    final (ok, r) = await _request(accountId, 'e2ee.history.list', {});
    if (!ok) return null;
    final ids = [for (final c in (r['chunks'] as List<dynamic>? ?? const [])) (c as Map)['id'] as String];
    var n = 0;
    for (var i = 0; i < ids.length; i += 20) {
      final (ok2, r2) = await _request(accountId, 'e2ee.history.get', {'ids': ids.sublist(i, min(i + 20, ids.length))});
      if (!ok2) return null;
      for (final c in (r2['chunks'] as List<dynamic>? ?? const [])) {
        final m = (c as Map).cast<String, dynamic>();
        try {
          for (final e in await openHistory(key, m['id'] as String, m['data'] as String)) {
            // A disappearing message whose time is up stays gone.
            if (e['x'] is int && (e['x'] as int) <= _now) continue;
            final id = '${e['id']}';
            final cur = a.cache[id];
            if (cur == null || cur['h'] != e['h']) n++;
            a.cache[id] = {
              'h': e['h'],
              if (e['f'] is String) 'f': e['f'],
              if (e['p'] is String) 'p': e['p'],
              if (e['x'] != null) 'x': e['x'],
              't': e['t'] ?? '',
              if (e['a'] != null) 'a': e['a'],
              if (e['vo'] != null) 'vo': e['vo'],
            };
          }
        } catch (_) {
          // A chunk from another key (before a reset) is skipped.
        }
      }
    }
    a.restored = true;
    await _locked(a, () => _save(accountId));
    onRestored?.call(accountId);
    return n;
  }

  /// Turns the history backup on or off; off also deletes it from the server.
  Future<void> setHistoryBackup(String accountId, bool on) async {
    final a = of(accountId);
    a.historyBackup = on;
    if (!on) {
      a.backupQueue.clear();
      await _request(accountId, 'e2ee.history.clear', {});
    }
    await _locked(a, () => _save(accountId));
  }

  // ---- disappearing messages (karar 0048 §G)

  /// A message was deleted or its time is up: what this device opened goes too.
  void forgetMessage(String accountId, String msgid) {
    final a = of(accountId);
    final had = a.cache.remove(msgid) != null;
    final queued = a.backupQueue.length;
    a.backupQueue.removeWhere((e) => '${e['id']}' == msgid);
    a.repairs.remove(msgid);
    if (had || queued != a.backupQueue.length) _saveSoon(accountId);
  }

  /// Drops opened disappearing messages whose time is up; returns their ids.
  List<String> sweepExpired(String accountId) {
    final a = of(accountId);
    final now = _now;
    final gone = [for (final e in a.cache.entries) if (e.value['x'] is int && (e.value['x'] as int) <= now) e.key];
    for (final id in gone) {
      forgetMessage(accountId, id);
    }
    return gone;
  }

  // ---- session repair (karar 0048 §G)

  /// Tries per message, the wait between two, and requests per ten minutes at most.
  static const repairTries = 3;
  static const repairGap = Duration(minutes: 10);
  static const _repairBurst = 20;
  static const _answersPerHour = 30;

  /// A message that did not open can be asked for again when it is a v2 message with an
  /// envelope for this device (the sender meant it for this device; a device that joined
  /// later gets old messages from the history backup instead).
  bool canRepair(String accountId, Map<String, dynamic> p) {
    final d = of(accountId).device;
    if (d == null || p['v'] != 2 || p['d'] == d.id) return false;
    return (p['e'] as Map?)?.containsKey(d.id) == true;
  }

  /// Asks the sender's devices to send message `msgid` again for this device. True while
  /// there is hope (asked now, or a recent request is still out); false once the tries
  /// are used up or it cannot be repaired.
  Future<bool> requestRepair(String accountId, String msgid, Map<String, dynamic> p) async {
    final a = of(accountId);
    final d = a.device;
    final id = int.tryParse(msgid);
    if (d == null || id == null || !canRepair(accountId, p)) return false;
    final now = _now;
    final r = a.repairs[msgid];
    if (r != null) {
      if (now - r['at']! < repairGap.inMilliseconds) return r['n']! <= repairTries;
      if (r['n']! >= repairTries) return false;
    }
    a.repairTimes.removeWhere((t) => now - t > repairGap.inMilliseconds);
    if (a.repairTimes.length >= _repairBurst) return r != null;
    a.repairTimes.add(now);
    a.repairs[msgid] = {'n': (r?['n'] ?? 0) + 1, 'at': now};
    final (ok, res) = await _request(accountId, 'e2ee.repair', {'id': id, 'device': d.id});
    if (!ok) {
      // The server's own limits (or a message it cannot repair): stop asking.
      a.repairs[msgid] = {'n': repairTries + 1, 'at': now};
      return res['code'] == 'rate_limited' && (r?['n'] ?? 0) == 0;
    }
    return true;
  }

  /// Another device could not open message `msgid`, which this device sent: it is sealed
  /// again for that one device in a new session (X3DH with a fresh one-time prekey) and
  /// sent back with `e2ee.resend`. Only for a device the other person's (or my own)
  /// account key vouches for, once per message and device, 30 times an hour at most.
  Future<bool> answerRepair(String accountId, {required String msgid, required String device, required String user, required String sender, required String peer}) async {
    final a = of(accountId);
    final d = a.device;
    final id = int.tryParse(msgid);
    if (d == null || id == null || sender != d.id || a.status != E2eeStatus.ready) return false;
    final hit = a.cache[msgid];
    final me = _me(accountId), u = user.toLowerCase(), peerL = peer.toLowerCase();
    // Only a message this device sent, in the conversation the request names, to the
    // other person of that conversation or to me: the server names message, user and
    // conversation, so each is checked against what this device stored when it sent.
    if (hit == null || hit['f'] != me || hit['d'] != d.id || hit['p'] != peerL || peerL.isEmpty) return false;
    if ((u != me && u != peerL) || device == d.id) return false;
    final once = '$msgid|$device';
    final now = _now;
    a.answerTimes.removeWhere((t) => now - t > const Duration(hours: 1).inMilliseconds);
    if (a.answered.contains(once) || a.answerTimes.length >= _answersPerHour) return false;
    a.answered.add(once);
    a.answerTimes.add(now);
    return _locked(a, () async {
      final devs = await devicesOf(accountId, u, force: true);
      final b = devs?.devices[device];
      if (b == null) return false;
      final (ok, r) = await _request(accountId, 'e2ee.claim', {'devices': [device]});
      final o = ok ? ((r['otks'] as Map?)?[device] as Map?)?.cast<String, dynamic>() : null;
      b
        ..otkId = o == null ? null : (o['id'] as num).toInt()
        ..otk = o == null ? null : unb64(o['pub'] as String);
      final s = await x3dhInitiate(myDevice: d.id, myIk: d.ik, b: b);
      final list = d.sessions[device] ??= [];
      list.insert(0, s);
      while (list.length > 3) {
        list.removeLast();
      }
      final content = E2eeContent.fromJson(hit);
      final (ck, nonce, body) = await sealBody(utf8.encode(jsonEncode(content.toJson())), bodyAad(d.id, me, peerL));
      final env = await s.encrypt(ck);
      await _save(accountId);
      final (sent, _) = await _request(accountId, 'e2ee.resend', {
        'id': id,
        'device': device,
        'e2ee': {'v': 2, 'd': d.id, 'n': b64(nonce), 'c': b64(body), 'e': {device: env}},
      });
      return sent;
    });
  }
}

/// The 60-digit safety number of two people (exposed for the UI and tests).
String safetyNumberOf(List<int> myKey, String me, List<int> theirKey, String them) => safetyNumber(myKey, me, theirKey, them);
