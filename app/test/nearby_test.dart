// Yakındakiler in the app (karar 0051 §A): bodies of items, merging nearby people from
// the core's links, the state kept per account, the upload loop against a fake core and
// server, and private messages sealed offline with the end-to-end keys.

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/nearby.dart';

import 'e2ee_devices_test.dart' show Device, FakeServer;

void main() {
  test('room and Güvendeyim bodies; the location is coarse unless asked', () {
    expect(jsonDecode(nearbyRoomBody('Su lazım')), {'t': 'Su lazım'});
    final coarse = jsonDecode(nearbySafeBody('help', note: '  Yaralıyım ', poll: 4, loc: (lat: 41.008237, lon: 28.978358, acc: 30))) as Map;
    expect(coarse['s'], 'help');
    expect(coarse['note'], 'Yaralıyım');
    expect(coarse['poll'], 4);
    expect(coarse['loc'], {'lat': 41.01, 'lon': 28.98, 'acc': 1000});
    final precise = jsonDecode(nearbySafeBody('ok', loc: (lat: 41.008237, lon: 28.978358, acc: 12), precise: true)) as Map;
    expect(precise['loc'], {'lat': 41.00824, 'lon': 28.97836, 'acc': 12});
    expect(precise.containsKey('note'), isFalse);
    final long = jsonDecode(nearbySafeBody('ok', note: 'ş' * 200)) as Map;
    expect((long['note'] as String).runes.length, 140);
  });

  test('nearby people: one entry per person, best signal, all transports, only my server', () {
    final links = [
      {'transport': 'bluetooth', 'rssi': -80, 'users': [{'srv': 'S', 'id': 2, 'name': 'Ece'}, {'srv': 'X', 'id': 9, 'name': 'Yabancı'}]},
      {'transport': 'lan', 'rssi': null, 'users': [{'srv': 'S', 'id': 2, 'name': 'Ece'}, {'srv': 'S', 'id': 1, 'name': 'Deniz'}]},
      {'transport': 'wifi_direct', 'rssi': -55, 'users': [{'srv': 'S', 'id': 3, 'name': 'cem'}]},
    ];
    final p = nearbyPeersFor(links, 'S', 1);
    expect(p.map((x) => x.name), ['cem', 'Ece']);
    expect(p[1].transports, {'bluetooth', 'lan'});
    expect(p[1].rssi, -80);
    expect(nearbySignal(p[0].rssi), 'çok yakın');
    expect(nearbySignal(-90), 'çok uzakta');
    expect(nearbySignal(null), '');
    expect(nearbyHopsText(3), '3 telefon üzerinden geldi');
  });

  test('items from the core and the account state round trip', () {
    final it = NearbyItem.fromJson({
      'id': 'a', 'srv': 'S', 'from': 2, 'name': 'Ece', 'ts': 5, 'expires': 9, 'kind': 'safe', 'body': '{"s":"ok","note":"iyiyim"}', 'hops': 2, 'own': false, 'uploaded': true,
    });
    expect((it.safeStatus, it.note, it.hops, it.uploaded), ('ok', 'iyiyim', 2, true));
    expect(NearbyItem.fromJson({'body': 'bozuk'}).body, isEmpty);
    final a = NearbyAccount('acc')
      ..srv = 'S'
      ..cert = {'exp': 99, 'uid': 1}
      ..myId = 1
      ..roster = [NearbyMember(2, 'ece', 'Ece Y.', 'KEY')]
      ..poll = {'id': 3, 'active': true};
    final b = NearbyAccount('acc')..load(jsonDecode(jsonEncode(a.toJson())) as Map<String, dynamic>);
    expect((b.srv, b.myId, b.certExpires, b.ready), ('S', 1, 99, true));
    expect(b.member(2)!.shown, 'Ece Y.');
    expect(b.member(2)!.key, 'KEY');
    expect(b.poll!['id'], 3);
    expect(nearbyUploadDone('signature'), isTrue);
    expect(nearbyUploadDone('error'), isFalse);
  });

  test('carried items go up when online, in batches, and are marked', () async {
    final pending = <Map<String, dynamic>>[for (var i = 0; i < 150; i++) {'id': 'i$i'}];
    final marked = <String>[];
    var online = true;
    final uploads = <int>[];
    final svc = NearbyService(
      call: (cmd) {
        final p = (cmd['p'] as Map?)?.cast<String, dynamic>() ?? const {};
        switch (cmd['op']) {
          case 'pending':
            final left = pending.where((x) => !marked.contains(x['id'])).take((p['limit'] as int?) ?? 100).toList();
            return {'ok': true, 'items': left};
          case 'uploaded':
            marked.addAll((p['ids'] as List).cast<String>());
            return {'ok': true};
        }
        return {'ok': true};
      },
      request: (acc, m, p) async {
        expect(m, 'nearby.upload');
        final items = (p['items'] as List);
        uploads.add(items.length);
        // The server refuses one for good, the rest go in.
        return (true, {'results': [for (final x in items) {'id': (x as Map)['id'], 'status': x['id'] == 'i3' ? 'signature' : 'ok'}]}, '');
      },
      connected: (_) => online,
      seal: (a, k, t) async => null,
      open: (a, p, f, q) async => null,
      deviceKey: (_) => null,
      secret: (a, k) async => null,
      setSecret: (a, k, v) async {},
    );
    svc.of('acc').srv = 'S';
    await svc.upload('acc');
    expect(uploads, [100, 50]);
    expect(marked.length, 150);
    online = false;
    pending.add({'id': 'later'});
    await svc.upload('acc');
    expect(uploads.length, 2, reason: 'nothing goes while offline');
    expect(svc.sendRoom('acc', '   '), isNull);
    expect(svc.sendRoom('acc', 'x' * 1001), contains('1000'));
  });

  test('items the server keeps failing on do not block newer ones', () async {
    // The core puts failed items aside (`failed`); `pending` then gives the next ones.
    final pending = <String>[for (var i = 0; i < 250; i++) 'i$i'];
    final marked = <String>[], aside = <String>[];
    final uploads = <List<String>>[];
    final svc = NearbyService(
      call: (cmd) {
        final p = (cmd['p'] as Map?)?.cast<String, dynamic>() ?? const {};
        switch (cmd['op']) {
          case 'pending':
            final left = pending.where((x) => !marked.contains(x) && !aside.contains(x)).take((p['limit'] as int?) ?? 100);
            return {'ok': true, 'items': [for (final id in left) {'id': id}]};
          case 'uploaded':
            marked.addAll((p['ids'] as List).cast<String>());
          case 'failed':
            aside.addAll((p['ids'] as List).cast<String>());
        }
        return {'ok': true};
      },
      request: (acc, m, p) async {
        final items = [for (final x in p['items'] as List) (x as Map)['id'] as String];
        uploads.add(items);
        // The first 100 keep failing on the server; one answer is missing altogether.
        return (true, {'results': [for (final id in items) if (id != 'i150') {'id': id, 'status': int.parse(id.substring(1)) < 100 ? 'error' : 'ok'}]}, '');
      },
      connected: (_) => true,
      seal: (a, k, t) async => null,
      open: (a, p, f, q) async => null,
      deviceKey: (_) => null,
      secret: (a, k) async => null,
      setSecret: (a, k, v) async {},
    );
    svc.of('acc').srv = 'S';
    await svc.upload('acc');
    expect(uploads.length, 3);
    expect(marked.length, 149);
    expect(aside.length, 101);
    expect(aside, contains('i150'));
  });

  test('a private message sealed offline opens on the other phone and matches the server format', () async {
    final srv = FakeServer();
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    final eceKey = ece.e2ee.nearbyMyKey(Device.acc)!;
    final p = await deniz.e2ee.sealNearby(Device.acc, 'ece', eceKey, 'Kapının önündeyim');
    expect(p!['v'], 1);
    expect(p['k'], deniz.e2ee.nearbyMyKey(Device.acc));
    expect(p['r'], eceKey);
    expect(await ece.e2ee.openNearby(Device.acc, p, from: 'deniz', peer: 'deniz'), 'Kapının önündeyim');
    // The sender reads her own copy too; someone else cannot.
    expect(await deniz.e2ee.openNearby(Device.acc, p, from: 'deniz', peer: 'ece'), 'Kapının önündeyim');
    final kerem = Device(srv, 'kerem');
    await kerem.setUp();
    expect(await kerem.e2ee.openNearby(Device.acc, p, from: 'deniz', peer: 'deniz'), isNull);
    // Once uploaded, it is an ordinary first-stage message for the private chat.
    final (c, _) = await ece.e2ee.decrypt(Device.acc, p, msgid: '77', from: 'deniz', peer: 'deniz');
    expect(c?.text, 'Kapının önündeyim');
    // The device key Yakındakiler reuses: the end-to-end signing key of this device.
    final k = deniz.e2ee.nearbyDeviceKey(Device.acc)!;
    expect(k.device, deniz.a.device!.id);
    expect(k.pub, deniz.a.device!.sk.pub);
  });

  test('a member-list key is checked like an online one before a private message is sealed', () async {
    final srv = FakeServer();
    final deniz = Device(srv, 'deniz'), ece = Device(srv, 'ece');
    await deniz.setUp();
    await ece.setUp();
    final eceKey = ece.e2ee.nearbyMyKey(Device.acc)!;
    final eceSign = srv.users['ece']!['sign'] as String, eceKsig = srv.users['ece']!['ksig'] as String;
    final serverKey = base64.encode(List.filled(32, 7));
    // With its signature (4.1 servers) the list's key is taken; a key the signature does not
    // cover is not, and once a key is pinned another one never replaces it.
    expect((await deniz.e2ee.sealNearby(Device.acc, 'ece', eceKey, 'a', sign: eceSign, ksig: eceKsig))!['r'], eceKey);
    expect((await deniz.e2ee.sealNearby(Device.acc, 'ece', serverKey, 'b', sign: eceSign, ksig: eceKsig))!['r'], eceKey);
    expect((await deniz.e2ee.sealNearby(Device.acc, 'ece', serverKey, 'c', sign: eceSign))!['r'], eceKey);
    expect((await deniz.e2ee.sealNearby(Device.acc, 'ece', serverKey, 'd'))!['r'], eceKey);
    // The same pin as online: a key learnt from the server's e2ee.keys is the one used.
    final kerem = Device(srv, 'kerem');
    await kerem.setUp();
    await kerem.e2ee.peerKey(Device.acc, 'ece');
    expect((await kerem.e2ee.sealNearby(Device.acc, 'ece', serverKey, 'e'))!['r'], eceKey);
    // The member list keeps what the server sent for the next offline session.
    final m = NearbyMember.fromJson(NearbyMember(1, 'ece', '', eceKey, sign: eceSign, ksig: eceKsig).toJson());
    expect((m.sign, m.ksig), (eceSign, eceKsig));
  });
}
