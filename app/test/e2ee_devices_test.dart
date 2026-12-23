// The second-stage message flow end to end (karar 0047 §7), each device an `E2ee` with
// its own storage, all talking to an in-memory stand-in for the server's e2ee.* methods:
// two and three devices, a device that joins later, out-of-order delivery, older apps
// (v1), the history backup on a new device, identity changes.

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/e2ee.dart';

class MemStorage implements E2eeStorage {
  final Map<String, String> data = {};
  @override
  int get cacheBudget => 1 << 20;
  @override
  Future<String?> secret(String a, String k) async => data['s:$a:$k'];
  @override
  Future<void> setSecret(String a, String k, String? v) async => v == null ? data.remove('s:$a:$k') : data['s:$a:$k'] = v;
  @override
  Future<String?> blob(String a, String n) async => data['b:$a:$n'];
  @override
  Future<void> setBlob(String a, String n, String? v) async => v == null ? data.remove('b:$a:$n') : data['b:$a:$n'] = v;
}

/// What the server keeps for encryption, per user (lower case).
class FakeServer {
  final Map<String, Map<String, dynamic>> users = {};
  final Map<String, Map<String, dynamic>> devices = {}; // id -> {user, session, ...}
  final Map<String, List<Map<String, dynamic>>> otks = {};
  final Map<String, Map<String, String>> history = {};
  final Map<int, int> sessionV = {}; // session -> 1 | 2
  final Map<int, String> sessionUser = {};
  final Map<String, int?> historyExpires = {};
  final List<Map<String, dynamic>> repairs = [];
  final List<Map<String, dynamic>> resent = [];
  int claims = 0;

  Map<String, dynamic> u(String name) => users.putIfAbsent(name, () => {});

  Future<(bool, Map<String, dynamic>)> call(String user, int session, String m, Map<String, dynamic> p) async {
    sessionUser[session] = user;
    final me = u(user);
    switch (m) {
      case 'e2ee.backup':
        sessionV[session] = p['v'] == 2 ? 2 : 1;
        final dev = devices.entries.where((e) => e.value['session'] == session).firstOrNull;
        return (
          true,
          {
            'key': me['key'],
            'backup': me['backup'] == null ? null : jsonDecode(me['backup'] as String),
            if (p['v'] == 2) ...{
              'sign': me['sign'],
              'ksig': me['ksig'],
              'legacy': _legacy(user),
              if (dev != null) 'device': dev.key,
              if (dev != null) 'otks': otks[dev.key]?.length ?? 0,
            },
          }
        );
      case 'e2ee.setup':
        final keyChanges = me['key'] != null && me['key'] != p['key'];
        final signChanges = p['sign'] != null && me['sign'] != null && me['sign'] != p['sign'];
        if ((keyChanges || signChanges) && p['replace'] != true) return (false, {'code': 'conflict', 'msg': 'conflict'});
        // 4.1: a replacement needs the account password.
        if ((keyChanges || signChanges) && p['password'] == null) return (false, {'code': 'password_required', 'msg': 'password_required'});
        if ((keyChanges || signChanges) && p['password'] != 'hesap-parolasi') return (false, {'code': 'unauthorized', 'msg': 'unauthorized'});
        me['key'] = p['key'];
        me['backup'] = p['backup'];
        if (p['sign'] != null) me['sign'] = p['sign'];
        if (p['ksig'] != null) {
          me['ksig'] = p['ksig'];
        } else if (keyChanges || signChanges) {
          me.remove('ksig');
        }
        if (keyChanges || signChanges) devices.removeWhere((_, d) => d['user'] == user);
        return (true, <String, dynamic>{});
      case 'e2ee.keys':
        final names = (p['users'] as List).cast<String>();
        return (
          true,
          {
            'keys': {for (final n in names) n: users[n.toLowerCase()]?['key']},
            'sign': {for (final n in names) n: users[n.toLowerCase()]?['sign']},
            'ksig': {for (final n in names) n: users[n.toLowerCase()]?['ksig']},
          }
        );
      case 'e2ee.device.publish':
        if (me['sign'] == null) return (false, {'code': 'bad_request', 'msg': 'no sign'});
        final id = p['id'] as String;
        final old = devices[id];
        if (old == null) {
          devices.removeWhere((_, d) => d['session'] == session);
          devices[id] = {'user': user, 'session': session};
        }
        devices[id]!.addAll({'ik': p['ik'], 'sk': p['sk'], 'cert': p['cert'], 'spk': p['spk']});
        final list = otks.putIfAbsent(id, () => []);
        list.addAll((p['otks'] as List).cast<Map<String, dynamic>>());
        return (true, {'otks': list.length});
      case 'e2ee.device.remove':
        devices.remove(p['id']);
        return (true, <String, dynamic>{});
      case 'e2ee.devices':
        final out = <String, dynamic>{};
        for (final n in (p['users'] as List).cast<String>()) {
          final x = users[n.toLowerCase()];
          out[n] = x == null
              ? null
              : {
                  'sign': x['sign'],
                  'ksig': x['ksig'],
                  'legacy': _legacy(n.toLowerCase()),
                  'devices': [
                    for (final e in devices.entries)
                      if (e.value['user'] == n.toLowerCase()) {'id': e.key, 'ik': e.value['ik'], 'sk': e.value['sk'], 'cert': e.value['cert'], 'spk': e.value['spk'], 'updated': 0},
                  ],
                };
        }
        return (true, {'users': out});
      case 'e2ee.claim':
        final out = <String, dynamic>{};
        for (final d in (p['devices'] as List).cast<String>()) {
          final l = otks[d];
          out[d] = l == null || l.isEmpty ? null : l.removeAt(0);
          claims++;
        }
        return (true, {'otks': out});
      case 'e2ee.history.put':
        history.putIfAbsent(user, () => {})[p['id'] as String] = p['data'] as String;
        historyExpires[p['id'] as String] = p['expires'] as int?;
        return (true, <String, dynamic>{});
      case 'e2ee.repair':
        repairs.add({'user': user, ...p});
        return (true, <String, dynamic>{});
      case 'e2ee.resend':
        resent.add({'user': user, ...p});
        return (true, <String, dynamic>{});
      case 'e2ee.history.list':
        return (true, {'chunks': [for (final id in (history[user] ?? {}).keys) {'id': id}]});
      case 'e2ee.history.get':
        return (true, {'chunks': [for (final id in (p['ids'] as List).cast<String>()) if (history[user]?[id] != null) {'id': id, 'data': history[user]![id]}]});
      case 'e2ee.history.clear':
        history.remove(user);
        return (true, <String, dynamic>{});
    }
    return (false, {'code': 'bad_request', 'msg': 'unknown $m'});
  }

  bool _legacy(String user) => sessionV.entries.any((e) => e.value == 1 && sessionUser[e.key] == user);

  /// What the server stores and hands out for a message: the payload as JSON.
  Map<String, dynamic> relay(Map<String, dynamic> payload) => jsonDecode(jsonEncode(payload)) as Map<String, dynamic>;
}

var _session = 0;

/// One device of one person.
class Device {
  Device(this.server, this.user) : session = ++_session {
    e2ee = E2ee((acc, m, p) => server.call(user, session, m, p), storage: storage, kdfMemory: 64, kdfIterations: 1);
    e2ee.names[acc] = user;
    e2ee.onIdentityChanged = (_, u, was) => changes.add('$u:$was');
    e2ee.onKeyRejected = (_, u) => changes.add('$u:rejected');
    e2ee.onDowngrade = (_, u) => changes.add('$u:v1');
  }
  final FakeServer server;
  final String user;
  final int session;
  final MemStorage storage = MemStorage();
  late E2ee e2ee;
  final List<String> changes = [];
  static const acc = 'acc';

  Future<void> setUp() async => expect(await e2ee.setUp(acc, 'kurtarma-sifresi-1'), isNull);

  Future<void> unlock() async {
    expect(await e2ee.refresh(acc), E2eeStatus.locked);
    expect(await e2ee.unlock(acc, 'kurtarma-sifresi-1'), isTrue);
  }

  Future<Map<String, dynamic>> send(String to, String text, {String? id}) async {
    final p = await e2ee.encrypt(acc, to, E2eeContent(text: text));
    expect(p, isNotNull);
    if (id != null) await e2ee.remember(acc, id, to, p!, E2eeContent(text: text));
    return server.relay(p!);
  }

  Future<String?> read(Map<String, dynamic> p, {required String id, required String from, required String peer}) async {
    final (c, _) = await e2ee.decrypt(acc, p, msgid: id, from: from, peer: peer);
    return c?.text;
  }

  E2eeAccount get a => e2ee.of(acc);
}

void main() {
  late FakeServer srv;
  setUp(() => srv = FakeServer());

  test('two people, one device each: v2 both ways, keys move on', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    expect(await deniz.e2ee.modeFor(Device.acc, 'ece'), 2);
    final p1 = await deniz.send('ece', 'merhaba', id: '1');
    expect(p1['v'], 2);
    expect((p1['e'] as Map).keys, [ece.a.device!.id]);
    expect(await ece.read(p1, id: '1', from: 'deniz', peer: 'deniz'), 'merhaba');
    final p2 = await ece.send('deniz', 'selam', id: '2');
    expect(await deniz.read(p2, id: '2', from: 'ece', peer: 'ece'), 'selam');
    // A message seen again (history reload) comes from the cache, not the ratchet.
    expect(await ece.read(p1, id: '1', from: 'deniz', peer: 'deniz'), 'merhaba');
    // The server cannot move a message into another conversation.
    final p3 = await deniz.send('ece', 'sadece Ece', id: '3');
    expect(await ece.read(p3, id: '3', from: 'kerem', peer: 'kerem'), isNull);
  });

  test('three devices: the other person\'s two and my own other device all read it', () async {
    final deniz1 = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz1.setUp();
    await ece.setUp();
    final deniz2 = Device(srv, 'deniz');
    await deniz2.unlock();
    final ece2 = Device(srv, 'ece');
    await ece2.unlock();
    final p = await deniz1.send('ece', 'herkese', id: '10');
    expect((p['e'] as Map).length, 3, reason: 'Ece ×2 and Deniz\'s other device');
    expect(await ece.read(p, id: '10', from: 'deniz', peer: 'deniz'), 'herkese');
    expect(await ece2.read(p, id: '10', from: 'deniz', peer: 'deniz'), 'herkese');
    expect(await deniz2.read(p, id: '10', from: 'deniz', peer: 'ece'), 'herkese');
    // The sending device keeps its own copy.
    expect(await deniz1.read(p, id: '10', from: 'deniz', peer: 'ece'), 'herkese');
    // Replies reach every device too.
    final r = await ece2.send('deniz', 'aldık', id: '11');
    expect(await deniz1.read(r, id: '11', from: 'ece', peer: 'ece'), 'aldık');
    expect(await deniz2.read(r, id: '11', from: 'ece', peer: 'ece'), 'aldık');
    expect(await ece.read(r, id: '11', from: 'ece', peer: 'deniz'), 'aldık');
  });

  test('out of order and lost messages through the whole flow', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    final ps = [for (var i = 0; i < 5; i++) await deniz.send('ece', 'm$i')];
    expect(await ece.read(ps[3], id: '23', from: 'deniz', peer: 'deniz'), 'm3');
    expect(await ece.read(ps[1], id: '21', from: 'deniz', peer: 'deniz'), 'm1');
    expect(await ece.read(ps[4], id: '24', from: 'deniz', peer: 'deniz'), 'm4');
    // ps[0] and ps[2] are lost; the conversation goes on.
    final r = await ece.send('deniz', 'devam');
    expect(await deniz.read(r, id: '25', from: 'ece', peer: 'ece'), 'devam');
    expect(await ece.read(ps[2], id: '22', from: 'deniz', peer: 'deniz'), 'm2', reason: 'late, still opens once');
  });

  test('state survives a restart (storage), one-time prekeys are used once', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    final before = srv.otks[ece.a.device!.id]!.length;
    final p1 = await deniz.send('ece', 'bir');
    expect(srv.otks[ece.a.device!.id]!.length, before - 1);
    expect(await ece.read(p1, id: '31', from: 'deniz', peer: 'deniz'), 'bir');
    await Future<void>.delayed(const Duration(milliseconds: 600)); // the debounced save
    // Ece's app restarts: a new E2ee over the same storage.
    final again = E2ee((acc, m, p) => srv.call('ece', ece.session, m, p), storage: ece.storage, kdfMemory: 64, kdfIterations: 1);
    again.names[Device.acc] = 'ece';
    expect(await again.refresh(Device.acc), E2eeStatus.ready);
    expect(again.of(Device.acc).device!.id, ece.a.device!.id);
    final p2 = await deniz.send('ece', 'iki');
    final (c, _) = await again.decrypt(Device.acc, p2, msgid: '32', from: 'deniz', peer: 'deniz');
    expect(c?.text, 'iki');
    final (c1, _) = await again.decrypt(Device.acc, p1, msgid: '31', from: 'deniz', peer: 'deniz');
    expect(c1?.text, 'bir', reason: 'from the saved cache');
  });

  test('an older app on either side keeps the conversation on v1; v1 keeps opening', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    // Ece also has 1.5 somewhere (it calls e2ee.backup without v: 2).
    await srv.call('ece', 999, 'e2ee.backup', {});
    deniz.a.peerDevices.clear();
    expect(await deniz.e2ee.modeFor(Device.acc, 'ece'), 1);
    final p = await deniz.send('ece', 'eski usul');
    expect(p['v'], 1);
    expect(await ece.read(p, id: '41', from: 'deniz', peer: 'deniz'), 'eski usul');
    // v1 opens again and again (no ratchet), on any device with the account key.
    final ece2 = Device(srv, 'ece');
    await ece2.unlock();
    expect(await ece2.read(p, id: '41', from: 'deniz', peer: 'deniz'), 'eski usul');
    // Once the old app is updated, v2.
    srv.sessionV[999] = 2;
    deniz.a.peerDevices.clear();
    expect(await deniz.e2ee.modeFor(Device.acc, 'ece'), 2);
  });

  test('encrypted attachment details travel inside the message (v1 and v2)', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    final files = [
      {'id': 'ek1', 'k': 'a2V5', 'np': 'bnA=', 'cs': 65536, 'name': 'tatil.jpg', 'mime': 'image/jpeg', 'size': 1234, 'th': 'Qk0='},
    ];
    final p = await deniz.e2ee.encrypt(Device.acc, 'ece', E2eeContent(text: 'bak', files: files, voice: {'duration': 3000}));
    expect(jsonEncode(p), isNot(contains('tatil')), reason: 'names stay inside');
    final (c, _) = await ece.e2ee.decrypt(Device.acc, srv.relay(p!), msgid: '51', from: 'deniz', peer: 'deniz');
    expect(c!.files.single['name'], 'tatil.jpg');
    expect(c.voice!['duration'], 3000);
    await srv.call('ece', 998, 'e2ee.backup', {});
    deniz.a.peerDevices.clear();
    final p1 = await deniz.e2ee.encrypt(Device.acc, 'ece', E2eeContent(text: 'eski', files: files));
    expect(p1!['v'], 1);
    expect(jsonEncode(p1), isNot(contains('tatil')));
    final (c1, _) = await ece.e2ee.decrypt(Device.acc, srv.relay(p1), msgid: '52', from: 'deniz', peer: 'deniz');
    expect((c1!.text, c1.files.single['mime']), ('eski', 'image/jpeg'));
  });

  test('history backup: a new device unlocked with the passphrase restores; without it nothing', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    final p1 = await deniz.send('ece', 'yedeklenecek', id: '61');
    expect(await ece.read(p1, id: '61', from: 'deniz', peer: 'deniz'), 'yedeklenecek');
    final p2 = await ece.send('deniz', 'benim mesajım', id: '62');
    await ece.e2ee.flushBackup(Device.acc);
    expect(srv.history['ece'], isNotEmpty);
    expect(srv.history['ece']!.values.join(), isNot(contains('yedek')), reason: 'only ciphertext on the server');
    // A new device for Ece: the messages were not encrypted for it.
    final ece2 = Device(srv, 'ece');
    expect(await ece2.e2ee.refresh(Device.acc), E2eeStatus.locked);
    final (none, why) = await ece2.e2ee.decrypt(Device.acc, p1, msgid: '61', from: 'deniz', peer: 'deniz');
    expect((none, why), (null, E2eeFail.locked), reason: 'without the passphrase, no history');
    expect(await ece2.e2ee.unlock(Device.acc, 'kurtarma-sifresi-1'), isTrue);
    // Unlocking starts the restore by itself; asking again finds nothing new.
    await ece2.e2ee.restoreHistory(Device.acc);
    expect(ece2.a.restored, isTrue);
    expect(ece2.a.cache.keys, containsAll(['61', '62']));
    expect(await ece2.read(p1, id: '61', from: 'deniz', peer: 'deniz'), 'yedeklenecek');
    expect(await ece2.read(p2, id: '62', from: 'ece', peer: 'deniz'), 'benim mesajım');
    // Turning the backup off deletes it.
    await ece.e2ee.setHistoryBackup(Device.acc, false);
    expect(srv.history['ece'], isNull);
  });

  test('safety numbers match; a changed identity is reported and drops "verified"', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    final n1 = await deniz.e2ee.safetyNumber(Device.acc, 'ece');
    final n2 = await ece.e2ee.safetyNumber(Device.acc, 'deniz');
    expect(n1, isNotNull);
    expect(n1, n2);
    expect(n1!.length, 60);
    await deniz.e2ee.setVerified(Device.acc, 'ece', true);
    expect(deniz.e2ee.isVerified(Device.acc, 'ece'), isTrue);
    // Ece forgets her passphrase and makes a new key.
    expect(await ece.e2ee.setUp(Device.acc, 'yeni-kurtarma-sifresi', replace: true, password: 'hesap-parolasi'), isNull);
    deniz.a.fetched.clear();
    deniz.a.peerDevices.clear();
    await deniz.e2ee.peerKey(Device.acc, 'ece');
    expect(deniz.changes, ['ece:true']);
    expect(deniz.e2ee.isVerified(Device.acc, 'ece'), isFalse);
    expect(await deniz.e2ee.safetyNumber(Device.acc, 'ece'), isNot(n1));
    // Messages go on under the new keys.
    final p = await deniz.send('ece', 'yeniden');
    expect(await ece.read(p, id: '71', from: 'deniz', peer: 'deniz'), 'yeniden');
  });

  test('QR safety codes: the other screen\'s code matches, a forged or foreign one does not', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece'), kerem = Device(srv, 'kerem');
    await deniz.setUp();
    await ece.setUp();
    await kerem.setUp();
    await deniz.e2ee.safetyNumber(Device.acc, 'ece');
    await ece.e2ee.safetyNumber(Device.acc, 'deniz');
    await kerem.e2ee.safetyNumber(Device.acc, 'deniz');
    final onEcesScreen = ece.e2ee.safetyCode(Device.acc, 'deniz')!;
    expect(deniz.e2ee.checkSafetyCode(Device.acc, 'ece', onEcesScreen), isTrue);
    // My own screen's code, Kerem's code with Deniz, a code with another key, not a code.
    expect(deniz.e2ee.checkSafetyCode(Device.acc, 'ece', deniz.e2ee.safetyCode(Device.acc, 'ece')!), isFalse);
    expect(deniz.e2ee.checkSafetyCode(Device.acc, 'ece', kerem.e2ee.safetyCode(Device.acc, 'deniz')!), isFalse);
    final parts = onEcesScreen.split(':');
    parts[3] = parts[5];
    expect(deniz.e2ee.checkSafetyCode(Device.acc, 'ece', parts.join(':')), isFalse);
    expect(deniz.e2ee.checkSafetyCode(Device.acc, 'ece', 'https://magnup.com'), isNull);
  });

  test('a device bundle the server forged is not used', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    // The server slips in a device for Ece with keys it made (no valid certificate).
    srv.devices['sunucunun-cihazi-01'] = {
      ...srv.devices[ece.a.device!.id]!,
      'ik': base64.encode(List.filled(32, 9)),
    };
    deniz.a.peerDevices.clear();
    final p = await deniz.send('ece', 'kime?');
    expect((p['e'] as Map).keys, [ece.a.device!.id]);
  });

  // ---- karar 0048 §G

  test('session repair: a lost session is rebuilt and the message sent again for one device', () async {
    final now = DateTime(2026, 12, 20, 12);
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    ece.e2ee = E2ee((acc, m, p) => srv.call('ece', ece.session, m, p), storage: ece.storage, kdfMemory: 64, kdfIterations: 1, clock: () => now);
    ece.e2ee.names[Device.acc] = 'ece';
    await deniz.setUp();
    await ece.setUp();
    final p1 = await deniz.send('ece', 'ilk', id: '100');
    expect(await ece.read(p1, id: '100', from: 'deniz', peer: 'deniz'), 'ilk');
    // Ece's device loses its sessions (a broken restore): the next message does not open.
    final p2 = await deniz.send('ece', 'kayıp oturum', id: '101');
    ece.a.device!.sessions.clear();
    final (none, why) = await ece.e2ee.decrypt(Device.acc, p2, msgid: '101', from: 'deniz', peer: 'deniz');
    expect(none, isNull);
    expect(why, isNot(E2eeFail.locked));
    expect(ece.e2ee.canRepair(Device.acc, p2), isTrue);
    expect(await ece.e2ee.requestRepair(Device.acc, '101', p2), isTrue);
    expect(srv.repairs.single, {'user': 'ece', 'id': 101, 'device': ece.a.device!.id});
    // Asking again right away does not send another request (still waiting).
    expect(await ece.e2ee.requestRepair(Device.acc, '101', p2), isTrue);
    expect(srv.repairs.length, 1);

    // Deniz's sending device answers: a fresh session, one envelope for Ece's device.
    final claimsBefore = srv.claims;
    final ok = await deniz.e2ee.answerRepair(Device.acc, msgid: '101', device: ece.a.device!.id, user: 'ece', sender: deniz.a.device!.id, peer: 'ece');
    expect(ok, isTrue);
    expect(srv.claims, claimsBefore + 1, reason: 'a new one-time prekey');
    final again = srv.resent.single;
    expect(((again['e2ee'] as Map)['e'] as Map).keys, [ece.a.device!.id]);
    expect(jsonEncode(again), isNot(contains('kayıp')));
    // Only once per message and device; never for someone else's message or device.
    expect(await deniz.e2ee.answerRepair(Device.acc, msgid: '101', device: ece.a.device!.id, user: 'ece', sender: deniz.a.device!.id, peer: 'ece'), isFalse);
    expect(await deniz.e2ee.answerRepair(Device.acc, msgid: '100', device: 'sahte-cihaz-000001', user: 'ece', sender: deniz.a.device!.id, peer: 'ece'), isFalse);
    expect(await deniz.e2ee.answerRepair(Device.acc, msgid: '100', device: ece.a.device!.id, user: 'kerem', sender: deniz.a.device!.id, peer: 'ece'), isFalse);
    expect(await deniz.e2ee.answerRepair(Device.acc, msgid: '999', device: ece.a.device!.id, user: 'ece', sender: deniz.a.device!.id, peer: 'ece'), isFalse);

    // The server keeps it under `r`; Ece's device opens it from there.
    final stored = srv.relay({...p2, 'r': {ece.a.device!.id: again['e2ee']}});
    final (c, _) = await ece.e2ee.decrypt(Device.acc, stored, msgid: '101', from: 'deniz', peer: 'deniz');
    expect(c?.text, 'kayıp oturum');
    // The conversation goes on in the new session both ways.
    final p3 = await deniz.send('ece', 'devam', id: '102');
    expect(await ece.read(p3, id: '102', from: 'deniz', peer: 'deniz'), 'devam');
    final p4 = await ece.send('deniz', 'aldım', id: '103');
    expect(await deniz.read(p4, id: '103', from: 'ece', peer: 'ece'), 'aldım');
  });

  test('session repair gives up after three tries ten minutes apart', () async {
    var now = DateTime(2026, 12, 20, 12);
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    ece.e2ee = E2ee((acc, m, p) => srv.call('ece', ece.session, m, p), storage: ece.storage, kdfMemory: 64, kdfIterations: 1, clock: () => now);
    ece.e2ee.names[Device.acc] = 'ece';
    await deniz.setUp();
    await ece.setUp();
    final p = await deniz.send('ece', 'açılmayacak');
    final broken = srv.relay(p)..['c'] = base64.encode(List.filled(40, 1));
    expect((await ece.e2ee.decrypt(Device.acc, broken, msgid: '200', from: 'deniz', peer: 'deniz')).$1, isNull);
    for (var i = 0; i < E2ee.repairTries; i++) {
      expect(await ece.e2ee.requestRepair(Device.acc, '200', broken), isTrue);
      now = now.add(E2ee.repairGap + const Duration(seconds: 1));
    }
    expect(await ece.e2ee.requestRepair(Device.acc, '200', broken), isFalse);
    expect(srv.repairs.length, E2ee.repairTries);
    // A message without an envelope for this device is never asked for.
    final other = srv.relay(p)..['e'] = {'baska-cihaz-00000001': (p['e'] as Map).values.first};
    expect(ece.e2ee.canRepair(Device.acc, other), isFalse);
    expect(await ece.e2ee.requestRepair(Device.acc, '201', other), isFalse);
    // My own message (sent from this device) neither.
    final mine = await ece.send('deniz', 'benden');
    expect(ece.e2ee.canRepair(Device.acc, mine), isFalse);
  });

  test('disappearing messages leave the device, its cache and its history backup', () async {
    var now = DateTime(2026, 12, 20, 12);
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    ece.e2ee = E2ee((acc, m, p) => srv.call('ece', ece.session, m, p), storage: ece.storage, kdfMemory: 64, kdfIterations: 1, clock: () => now);
    ece.e2ee.names[Device.acc] = 'ece';
    await deniz.setUp();
    await ece.setUp();
    final soon = now.add(const Duration(minutes: 5)).millisecondsSinceEpoch;
    final p1 = await deniz.send('ece', 'kalıcı');
    final p2 = await deniz.send('ece', 'uçacak');
    expect(await ece.read(p1, id: '300', from: 'deniz', peer: 'deniz'), 'kalıcı');
    final (c2, _) = await ece.e2ee.decrypt(Device.acc, p2, msgid: '301', from: 'deniz', peer: 'deniz', expires: soon);
    expect(c2?.text, 'uçacak');
    final mine = await ece.e2ee.encrypt(Device.acc, 'deniz', E2eeContent(text: 'benimki de uçacak'));
    await ece.e2ee.remember(Device.acc, '302', 'deniz', mine!, E2eeContent(text: 'benimki de uçacak'), expires: soon);
    await ece.e2ee.flushBackup(Device.acc);
    // Two chunks: the lasting one has no expiry, the other expires with its last message.
    final exp = srv.historyExpires.values.toList()..sort((a, b) => (a ?? 0).compareTo(b ?? 0));
    expect(exp, [null, soon]);
    expect(ece.e2ee.sweepExpired(Device.acc), isEmpty);
    now = now.add(const Duration(minutes: 6));
    expect(ece.e2ee.sweepExpired(Device.acc)..sort(), ['301', '302']);
    expect(ece.a.cache.keys, ['300']);
    // A new device restoring the backup does not bring back what expired (even if the
    // server had not deleted its chunk yet).
    final ece2 = Device(srv, 'ece');
    ece2.e2ee = E2ee((acc, m, p) => srv.call('ece', ece2.session, m, p), storage: ece2.storage, kdfMemory: 64, kdfIterations: 1, clock: () => now);
    ece2.e2ee.names[Device.acc] = 'ece';
    await ece2.unlock();
    await ece2.e2ee.restoreHistory(Device.acc);
    expect(ece2.a.cache.keys, ['300']);
    // An expired message is not queued for backup at all.
    final p3 = await deniz.send('ece', 'çoktan geçti');
    await ece.e2ee.decrypt(Device.acc, p3, msgid: '303', from: 'deniz', peer: 'deniz', expires: now.millisecondsSinceEpoch - 1);
    expect(ece.a.backupQueue.where((e) => e['id'] == '303'), isEmpty);
    // Deleting forgets it too.
    ece.e2ee.forgetMessage(Device.acc, '300');
    expect(ece.a.cache.keys, isNot(contains('300')));
    expect(ece.e2ee.sweepExpired(Device.acc), ['303']);
  });

  // ---- 4.1 hardening: the first-stage key, downgrades, the cache, session repair

  test('the account key signs the first-stage key; a key the server swaps in is not used', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    expect(srv.users['ece']!['ksig'], isNotNull, reason: 'published with the key');
    // Ece also has 1.5 somewhere: the conversation is on the first stage from the start.
    await srv.call('ece', 999, 'e2ee.backup', {});
    final eceKey = srv.users['ece']!['key'] as String;
    expect(await deniz.e2ee.modeFor(Device.acc, 'ece'), 1);
    expect(deniz.e2ee.keySigned(Device.acc, 'ece'), isTrue);
    // The server hands out a key of its own, without a signature and with a forged one.
    for (final forged in [null, base64.encode(List.filled(64, 3))]) {
      srv.users['ece']!['key'] = base64.encode(List.filled(32, 7));
      srv.users['ece']!['ksig'] = forged;
      deniz.a.fetched.clear();
      final p = await deniz.send('ece', 'kime gidiyor?');
      expect((p['v'], p['r']), (1, eceKey), reason: 'still to the key her account key signed');
      expect(await ece.read(p, id: '${forged == null ? 800 : 801}', from: 'deniz', peer: 'deniz'), 'kime gidiyor?');
    }
    expect(deniz.changes, ['ece:rejected'], reason: 'told once');
    // A key that vanishes keeps the one we had instead of going out in plain text.
    srv.users['ece']!['key'] = null;
    deniz.a.fetched.clear();
    expect(await deniz.e2ee.modeFor(Device.acc, 'ece'), 1);
    expect((await deniz.send('ece', 'hâlâ şifreli'))['r'], eceKey);
  });

  test('a key pinned before 4.1 (unsigned) is kept the same way; a new account key replaces it, reported', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    srv.users['ece']!.remove('ksig'); // as an app before 4.1 left it
    await srv.call('ece', 999, 'e2ee.backup', {});
    final eceKey = srv.users['ece']!['key'] as String;
    expect(await deniz.e2ee.modeFor(Device.acc, 'ece'), 1);
    expect(deniz.e2ee.keySigned(Device.acc, 'ece'), isFalse);
    srv.users['ece']!['key'] = base64.encode(List.filled(32, 7));
    deniz.a.fetched.clear();
    expect((await deniz.send('ece', 'x'))['r'], eceKey);
    // Ece really makes a new key (a new seed, so a new signing key too): taken, reported.
    expect(await ece.e2ee.setUp(Device.acc, 'yeni-kurtarma-sifresi', replace: true, password: 'hesap-parolasi'), isNull);
    deniz.a.fetched.clear();
    deniz.a.peerDevices.clear();
    final p = await deniz.send('ece', 'yeni anahtar');
    expect(p['r'] ?? (p['e'] as Map).keys.single, isNot(eceKey));
    expect(deniz.changes, ['ece:rejected', 'ece:false']);
  });

  test('a v2 conversation does not drop silently to an unconfirmed first-stage key', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    srv.users['ece']!.remove('ksig');
    expect(await deniz.e2ee.modeFor(Device.acc, 'ece'), 2);
    // The server now says Ece runs an older app (or lists no device for her).
    await srv.call('ece', 999, 'e2ee.backup', {});
    deniz.a.peerDevices.clear();
    await expectLater(deniz.e2ee.encrypt(Device.acc, 'ece', E2eeContent(text: 'gizli')), throwsA(isA<E2eeHeld>()));
    // Told, the person sends again: first stage from then on.
    deniz.e2ee.acceptDowngrade(Device.acc, 'ece');
    expect((await deniz.send('ece', 'gizli'))['v'], 1);
    // Back on v2, and a second drop holds again.
    srv.sessionV[999] = 2;
    deniz.a.peerDevices.clear();
    expect((await deniz.send('ece', 'ileri gizlilik'))['v'], 2);
    srv.sessionV[999] = 1;
    deniz.a.peerDevices.clear();
    await expectLater(deniz.e2ee.encrypt(Device.acc, 'ece', E2eeContent(text: 'yine')), throwsA(isA<E2eeHeld>()));
    // The server cannot get the same by pretending my own devices are old either.
    srv.sessionV[999] = 2;
    deniz.a.peerDevices.clear();
    expect((await deniz.send('ece', 'v2'))['v'], 2);
    deniz.a.legacySelf = true;
    await expectLater(deniz.e2ee.encrypt(Device.acc, 'ece', E2eeContent(text: 'x')), throwsA(isA<E2eeHeld>()));
  });

  test('a drop to the first stage under a signed key goes on, with a notice', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    expect(await deniz.e2ee.modeFor(Device.acc, 'ece'), 2);
    await srv.call('ece', 999, 'e2ee.backup', {});
    deniz.a.peerDevices.clear();
    expect((await deniz.send('ece', 'eski cihaz'))['v'], 1);
    expect(deniz.changes, ['ece:v1']);
  });

  test('my own key missing on the server does not turn encryption off on this device', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    srv.users['deniz']!['key'] = null;
    expect(await deniz.e2ee.refresh(Device.acc), E2eeStatus.ready);
    expect(await deniz.e2ee.encrypt(Device.acc, 'ece', E2eeContent(text: 'şifreli')), isNotNull);
  });

  test('a first-stage message made with a key never accepted for the sender is marked', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece'), sunucu = Device(srv, 'sunucu');
    await deniz.setUp();
    await ece.setUp();
    await sunucu.setUp();
    await srv.call('ece', 999, 'e2ee.backup', {});
    final genuine = await deniz.send('ece', 'benim');
    final (c1, _) = await ece.e2ee.decrypt(Device.acc, genuine, msgid: '810', from: 'deniz', peer: 'deniz');
    expect((c1!.text, c1.unverified), ('benim', false));
    // The server seals to Ece with a key of its own and delivers it as from Deniz.
    final eceKey = srv.users['ece']!['key'] as String;
    final forged = await sunucu.e2ee.sealNearby(Device.acc, 'ece', eceKey, 'sahte');
    final (c2, _) = await ece.e2ee.decrypt(Device.acc, forged!, msgid: '811', from: 'deniz', peer: 'deniz');
    expect((c2!.text, c2.unverified), ('sahte', true));
    // As from Ece herself (another device of hers) it does not open at all.
    final (c3, f3) = await ece.e2ee.decrypt(Device.acc, forged, msgid: '812', from: 'ece', peer: 'deniz');
    expect((c3, f3), (null, E2eeFail.broken));
    // Nor as a line from someone who is not in this private chat.
    final (c4, _) = await ece.e2ee.decrypt(Device.acc, genuine, msgid: '813', from: 'kerem', peer: 'deniz');
    expect(c4, isNull);
  });

  test('an opened message counts only for its own sender and conversation', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    final p = await deniz.send('ece', 'yalnızca Ece ile', id: '820');
    expect(await ece.read(p, id: '820', from: 'deniz', peer: 'deniz'), 'yalnızca Ece ile');
    // The server delivers the same id again as from Kerem in the chat with Kerem.
    expect(await ece.read(p, id: '820', from: 'kerem', peer: 'kerem'), isNull);
    expect(await ece.read(p, id: '820', from: 'deniz', peer: 'deniz'), 'yalnızca Ece ile');
    // What I sent opens from the cache in its own chat only.
    expect(await deniz.read(p, id: '820', from: 'deniz', peer: 'ece'), 'yalnızca Ece ile');
    expect(await deniz.read(p, id: '820', from: 'deniz', peer: 'kerem'), isNull);
    // An entry kept before 4.1 (no sender, no conversation) is bound on first use.
    ece.a.cache['821'] = {'h': ece.a.cache['820']!['h'], 't': 'eski kayıt'};
    expect(await ece.read(p, id: '821', from: 'deniz', peer: 'deniz'), 'eski kayıt');
    expect(await ece.read(p, id: '821', from: 'kerem', peer: 'kerem'), isNull);
  });

  test('session repair answers only for a message this device sent, in the conversation named', () async {
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece'), kerem = Device(srv, 'kerem'), mal = Device(srv, 'mal');
    await deniz.setUp();
    await ece.setUp();
    await kerem.setUp();
    await mal.setUp();
    await deniz.send('ece', 'Ece ile', id: '830');
    final fromKerem = await kerem.send('deniz', 'Kerem\'den', id: '831');
    expect(await deniz.read(fromKerem, id: '831', from: 'kerem', peer: 'kerem'), 'Kerem\'den');
    final dd = deniz.a.device!.id, md = mal.a.device!.id;
    // The server asks Deniz's device, for its own account Mal, to seal again a message of
    // another conversation (one Deniz sent, and one Deniz received).
    expect(await deniz.e2ee.answerRepair(Device.acc, msgid: '830', device: md, user: 'mal', sender: dd, peer: 'mal'), isFalse);
    expect(await deniz.e2ee.answerRepair(Device.acc, msgid: '831', device: md, user: 'mal', sender: dd, peer: 'mal'), isFalse);
    expect(await deniz.e2ee.answerRepair(Device.acc, msgid: '831', device: kerem.a.device!.id, user: 'kerem', sender: dd, peer: 'kerem'), isFalse,
        reason: 'not sent by this device');
    expect(srv.resent, isEmpty);
    // The real request is answered.
    expect(await deniz.e2ee.answerRepair(Device.acc, msgid: '830', device: ece.a.device!.id, user: 'ece', sender: dd, peer: 'ece'), isTrue);
  });

  test('replacing the key sends the account password; without it nothing changes', () async {
    final ece = Device(srv, 'ece');
    await ece.setUp();
    final before = srv.users['ece']!['key'];
    expect(await ece.e2ee.setUp(Device.acc, 'yeni-kurtarma-sifresi', replace: true), 'password_required');
    expect(await ece.e2ee.setUp(Device.acc, 'yeni-kurtarma-sifresi', replace: true, password: 'yanlis'), 'unauthorized');
    expect(srv.users['ece']!['key'], before);
    expect(ece.a.myKey, before, reason: 'the device keeps its key when the server refuses');
    expect(await ece.e2ee.setUp(Device.acc, 'yeni-kurtarma-sifresi', replace: true, password: 'hesap-parolasi'), isNull);
    expect(srv.users['ece']!['key'], isNot(before));
  });
}
