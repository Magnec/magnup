// End-to-end encrypted channels (4.2, karar 0061 §B, docs/SIFRELEME.md "Kanallarda uçtan
// uca şifreleme"): the sender-key construction on its own, then the whole flow with
// several people and devices against an in-memory stand-in for the server.

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/e2ee.dart';
import 'package:magnup/core/e2ee_protocol.dart';

import 'e2ee_devices_test.dart' show Device, FakeServer;

/// [FakeServer] with the channel methods: one channel's members, epoch and the sender keys
/// waiting for each device.
class ChannelServer extends FakeServer {
  final Map<String, Map<String, dynamic>> channels = {};
  final List<Map<String, dynamic>> pending = [];
  var _next = 0;

  void channel(String name, List<String> members) => channels[name] = {'id': 'kanal-sifre-kimligi-01', 'epoch': 1, 'members': {...members}};

  Set<String> members(String name) => channels[name]!['members'] as Set<String>;

  /// Someone leaves: the epoch goes up, keys waiting for them go (as the server's trigger).
  void leave(String name, String user) {
    members(name).remove(user);
    channels[name]!['epoch'] = (channels[name]!['epoch'] as int) + 1;
    pending.removeWhere((k) => k['to'] == user);
  }

  void join(String name, String user) => members(name).add(user);

  String? _deviceOf(int session) => devices.entries.where((e) => e.value['session'] == session).firstOrNull?.key;

  @override
  Future<(bool, Map<String, dynamic>)> call(String user, int session, String m, Map<String, dynamic> p) async {
    switch (m) {
      case 'e2ee.channel':
        final ch = channels[p['name']];
        if (ch == null || !members(p['name'] as String).contains(user)) return (false, {'code': 'not_member', 'msg': 'not_member'});
        final (_, all) = await super.call(user, session, 'e2ee.devices', {'users': (ch['members'] as Set<String>).toList()});
        return (true, {'id': ch['id'], 'epoch': ch['epoch'], 'members': all['users']});
      case 'e2ee.skey.send':
        final ch = channels[p['channel']]!;
        if (p['epoch'] != ch['epoch']) return (false, {'code': 'conflict', 'msg': 'epoch'});
        for (final e in (p['keys'] as Map).entries) {
          final to = devices[e.key]?['user'] as String?;
          if (to == null || !members(p['channel'] as String).contains(to)) return (false, {'code': 'bad_request', 'msg': 'device'});
          pending.add({
            'id': ++_next, 'channel': p['channel'], 'ch': ch['id'], 'from': user, 'device': p['device'], 'key': p['key'],
            'epoch': p['epoch'], 'data': e.value, 'to': to, 'dev': e.key,
          });
        }
        return (true, {'sent': (p['keys'] as Map).length});
      case 'e2ee.skeys':
        final mine = _deviceOf(session);
        return (true, {'keys': [for (final k in pending) if (k['dev'] == mine) k], 'more': false});
      case 'e2ee.skeys.ack':
        final mine = _deviceOf(session);
        final ids = (p['ids'] as List).cast<int>();
        pending.removeWhere((k) => k['dev'] == mine && ids.contains(k['id']));
        return (true, <String, dynamic>{});
    }
    return super.call(user, session, m, p);
  }
}

extension on Device {
  Future<Map<String, dynamic>> say(String text, {String? id}) async {
    final srv = server as ChannelServer;
    final ch = srv.channels['#oda']!;
    final p = await e2ee.encryptChannel(Device.acc, name: '#oda', channelId: ch['id'] as String, content: E2eeContent(text: text));
    if (id != null) await e2ee.remember(Device.acc, id, '#${ch['id']}', p, E2eeContent(text: text));
    return server.relay(p);
  }

  /// `window`: the encryption id of the window it is shown in (by default the channel's).
  Future<(String?, E2eeFail?)> hear(Map<String, dynamic> p, {required String id, required String from, String? window = 'kanal-sifre-kimligi-01'}) async {
    final (c, f) = await e2ee.decryptChannel(Device.acc, p, window: window, msgid: id, from: from);
    return (c?.text, f);
  }
}

Future<(SenderKey, SenderKey)> _pair({String channel = 'kanal', String user = 'deniz', String device = 'deniz-telefon-0001', int epoch = 1}) async {
  final mine = await SenderKey.generate(channel: channel, user: user, device: device, epoch: epoch);
  final theirs = SenderKey.fromDistribution(jsonDecode(jsonEncode(mine.distribution())) as Map<String, dynamic>);
  return (mine, theirs);
}

Future<List<int>> _open(SenderKey k, Map<String, dynamic> m) => k.decrypt(m['i'] as int, unb64(m['c'] as String), unb64(m['s'] as String));

void main() {
  group('sender keys', () {
    test('encrypt and decrypt, every message under a new key', () async {
      final (mine, theirs) = await _pair();
      final m0 = await mine.encrypt(utf8.encode('merhaba'));
      final m1 = await mine.encrypt(utf8.encode('merhaba'));
      expect(m0['i'], 0);
      expect(m1['i'], 1);
      expect(m0['c'], isNot(m1['c']), reason: 'the same text under two message keys');
      expect(utf8.decode(await _open(theirs, m0)), 'merhaba');
      expect(utf8.decode(await _open(theirs, m1)), 'merhaba');
      expect(theirs.n, 2);
      expect(mine.ck, theirs.ck, reason: 'both chains moved to the same place');
    });

    test('the signature: tampered text, and a member who knows the chain key cannot write as the sender', () async {
      final (mine, theirs) = await _pair();
      final m = await mine.encrypt(utf8.encode('asıl'));
      final c = unb64(m['c'] as String)..[0] ^= 1;
      await expectLater(theirs.decrypt(0, c, unb64(m['s'] as String)), throwsA(isA<SenderKeyError>()));
      expect(theirs.n, 0, reason: 'a refused message changes nothing');
      // Another member has the same chain key but not the signing key.
      final forger = SenderKey(
          id: mine.id, channel: mine.channel, user: mine.user, device: mine.device, epoch: mine.epoch, ck: List.of(theirs.ck), n: theirs.n, signPub: mine.signPub, signSeed: randomBytes(32));
      final fake = await forger.encrypt(utf8.encode('sahte'));
      await expectLater(_open(theirs, fake), throwsA(isA<SenderKeyError>()));
      expect(utf8.decode(await _open(theirs, m)), 'asıl');
    });

    test('bound to channel, sender, device, key and epoch', () async {
      final (mine, theirs) = await _pair();
      final m = await mine.encrypt(utf8.encode('x'));
      // Copies of the receiving state that differ in one bound field only.
      for (final change in [
        {'ch': 'baska-kanal'},
        {'u': 'kerem'},
        {'d': 'deniz-masaustu-01'},
        {'ep': 2},
        {'id': 'baskaanahtar1'},
      ]) {
        final other = SenderKey.fromJson({...theirs.toJson(), ...change});
        await expectLater(_open(other, m), throwsA(anything), reason: '$change');
      }
      expect(utf8.decode(await _open(theirs, m)), 'x');
    });

    test('out of order, a replay and messages from before the copy started', () async {
      final mine = await SenderKey.generate(channel: 'kanal', user: 'deniz', device: 'deniz-telefon-0001', epoch: 1);
      final early = [for (var i = 0; i < 3; i++) await mine.encrypt(utf8.encode('önce $i'))];
      // A member who joins now gets the chain as it is: message 3 onwards.
      final joiner = SenderKey.fromDistribution(jsonDecode(jsonEncode(mine.distribution())) as Map<String, dynamic>);
      expect(joiner.start, 3);
      final later = [for (var i = 0; i < 5; i++) await mine.encrypt(utf8.encode('sonra $i'))];
      for (final m in early) {
        await expectLater(_open(joiner, m), throwsA(predicate((e) => e is SenderKeyError && e.tooOld)));
      }
      for (final i in [3, 1, 4, 0, 2]) {
        expect(utf8.decode(await _open(joiner, later[i])), 'sonra $i');
      }
      // Each message key works once: a replay is refused and changes nothing.
      final before = joiner.toJson();
      await expectLater(_open(joiner, later[3]), throwsA(predicate((e) => e is SenderKeyError && e.tooOld)));
      expect(jsonEncode(joiner.toJson()), jsonEncode(before));
      expect(joiner.skipped, isEmpty, reason: 'skipped keys are used up');
    });

    test('a jump too far ahead is refused', () async {
      final (mine, theirs) = await _pair();
      mine.n = senderMaxSkip + 1;
      final m = await mine.encrypt(utf8.encode('uzak'));
      await expectLater(_open(theirs, m), throwsA(isA<SenderKeyError>()));
    });

    test('forward secrecy: the chain cannot be wound back, a new key shares nothing with the old', () async {
      final (mine, theirs) = await _pair();
      final m0 = await mine.encrypt(utf8.encode('eski'));
      expect(utf8.decode(await _open(theirs, m0)), 'eski');
      // Someone who takes the receiving state now cannot open message 0 again.
      final stolen = SenderKey.fromJson(theirs.toJson());
      await expectLater(_open(stolen, m0), throwsA(isA<SenderKeyError>()));
      // After a rotation (a member left) the old state, even with every later chain key,
      // opens nothing under the new key.
      final next = await SenderKey.generate(channel: 'kanal', user: 'deniz', device: 'deniz-telefon-0001', epoch: 2);
      final m = await next.encrypt(utf8.encode('yeni'));
      expect(m['k'], isNot(mine.id));
      final old = SenderKey.fromJson(theirs.toJson());
      final asIfSame = SenderKey(id: next.id, channel: old.channel, user: old.user, device: old.device, epoch: 2, ck: old.ck, n: 0, signPub: next.signPub);
      await expectLater(_open(asIfSame, m), throwsA(anything));
    });

    test('kept on disk and read back', () async {
      final (mine, theirs) = await _pair();
      final ms = [for (var i = 0; i < 3; i++) await mine.encrypt(utf8.encode('$i'))];
      await _open(theirs, ms[2]);
      final back = SenderKey.fromJson(jsonDecode(jsonEncode(theirs.toJson())) as Map<String, dynamic>);
      expect(utf8.decode(await _open(back, ms[0])), '0');
      expect(utf8.decode(await _open(back, ms[1])), '1');
      final mineBack = SenderKey.fromJson(jsonDecode(jsonEncode(mine.toJson())) as Map<String, dynamic>);
      expect(utf8.decode(await _open(back, await mineBack.encrypt(utf8.encode('3')))), '3');
    });

    test('a distribution message must be one', () {
      expect(() => SenderKey.fromDistribution({'t': 'dm', 'v': 1}), throwsFormatException);
      final bad = {'t': 'skey', 'v': 1, 'ch': 'k', 'u': 'a', 'd': 'd', 'k': 'kkkkkkkk', 'ep': 1, 'i': 0, 'ck': b64([1, 2]), 'sp': b64(List.filled(32, 1))};
      expect(() => SenderKey.fromDistribution(bad), throwsFormatException);
    });
  });

  group('channel flow', () {
    late ChannelServer srv;
    setUp(() => srv = ChannelServer());

    test('members read, someone who left reads nothing after, a newcomer reads only what follows', () async {
      final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece'), kerem = Device(srv, 'kerem'), fatma = Device(srv, 'fatma');
      for (final d in [deniz, ece, kerem, fatma]) {
        await d.setUp();
      }
      srv.channel('#oda', ['deniz', 'ece', 'kerem']);
      final p1 = await deniz.say('herkese merhaba', id: '1');
      expect(p1['v'], 3);
      expect(p1.containsKey('t'), isFalse);
      expect((await ece.hear(p1, id: '1', from: 'deniz')).$1, 'herkese merhaba');
      expect((await kerem.hear(p1, id: '1', from: 'deniz')).$1, 'herkese merhaba');
      // The sender's own copy comes from what it kept.
      expect((await deniz.hear(p1, id: '1', from: 'deniz')).$1, 'herkese merhaba');
      // Ece answers under her own sender key.
      final p2 = await ece.say('selam', id: '2');
      expect(p2['k'], isNot(p1['k']));
      expect((await deniz.hear(p2, id: '2', from: 'ece')).$1, 'selam');
      expect((await kerem.hear(p2, id: '2', from: 'ece')).$1, 'selam');
      // The server cannot pass Deniz's message off as Kerem's.
      expect((await ece.hear(p1, id: '1b', from: 'kerem')).$1, isNull);
      // Nor show it in another channel or in a private chat, even once it was opened
      // (and kept) under the same message id.
      expect(await ece.hear(p1, id: '1', from: 'deniz', window: 'baska-kanal-kimligi-1'), (null, E2eeFail.broken));
      expect(await ece.hear(p1, id: '1', from: 'deniz', window: null), (null, E2eeFail.broken));

      // Kerem leaves: the epoch goes up and Deniz's next message is under a new key.
      srv.leave('#oda', 'kerem');
      final p3 = await deniz.say('Kerem gitti', id: '3');
      expect(p3['k'], isNot(p1['k']));
      expect(p3['ep'], 2);
      expect((await ece.hear(p3, id: '3', from: 'deniz')).$1, 'Kerem gitti');
      final (gone, why) = await kerem.hear(p3, id: '3', from: 'deniz');
      expect(gone, isNull);
      expect(why, E2eeFail.waitingKey);
      expect(srv.pending.where((k) => k['to'] == 'kerem'), isEmpty);

      // Fatma joins: Deniz's key is not new, she gets it as it is now.
      srv.join('#oda', 'fatma');
      final p4 = await deniz.say('hoş geldin Fatma', id: '4');
      expect(p4['k'], p3['k'], reason: 'joining needs no new key');
      expect((await fatma.hear(p4, id: '4', from: 'deniz')).$1, 'hoş geldin Fatma');
      final (old, why2) = await fatma.hear(p3, id: '3', from: 'deniz');
      expect(old, isNull);
      expect(why2, E2eeFail.beforeJoined);
      // Ece's key from before Fatma joined reaches her when Ece next writes.
      final p5 = await ece.say('merhaba Fatma', id: '5');
      expect((await fatma.hear(p5, id: '5', from: 'ece')).$1, 'merhaba Fatma');
    });

    test('my other device reads what I write; a new device of a member gets the key at the next message', () async {
      final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
      await deniz.setUp();
      await ece.setUp();
      final deniz2 = Device(srv, 'deniz');
      await deniz2.unlock();
      srv.channel('#oda', ['deniz', 'ece']);
      final p1 = await deniz.say('iki cihaz', id: '1');
      expect((await deniz2.hear(p1, id: '1', from: 'deniz')).$1, 'iki cihaz');
      final ece2 = Device(srv, 'ece');
      await ece2.unlock();
      expect((await ece2.hear(p1, id: '1', from: 'deniz')).$2, isNot(isNull), reason: 'not for a device added later');
      final p2 = await deniz.say('yeni cihaz da okur', id: '2');
      expect(p2['k'], p1['k']);
      expect((await ece2.hear(p2, id: '2', from: 'deniz')).$1, 'yeni cihaz da okur');
      // A device removed: the next message under a new key the removed device never gets.
      final gone = ece2.a.device!.id;
      srv.devices.remove(gone);
      srv.channels['#oda']!['epoch'] = 2;
      final p3 = await deniz.say('cihaz gitti', id: '3');
      expect(p3['k'], isNot(p2['k']));
      expect(srv.pending.where((k) => k['dev'] == gone), isEmpty);
      expect((await ece.hear(p3, id: '3', from: 'deniz')).$1, 'cihaz gitti');
    });

    test('told that members changed, the app makes a new key', () async {
      final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
      await deniz.setUp();
      await ece.setUp();
      srv.channel('#oda', ['deniz', 'ece']);
      final p1 = await deniz.say('bir', id: '1');
      deniz.e2ee.channelMembersChanged(Device.acc, srv.channels['#oda']!['id'] as String);
      final p2 = await deniz.say('iki', id: '2');
      expect(p2['k'], isNot(p1['k']));
      expect((await ece.hear(p2, id: '2', from: 'deniz')).$1, 'iki');
      // The new key goes on as usual.
      final again = await deniz.say('üç', id: '3');
      expect((await ece.hear(again, id: '3', from: 'deniz')).$1, 'üç');
    });
  });
}
