// End-to-end encrypted private channels (4.2, karar 0061 §B, docs/SIFRELEME.md
// "Kanallarda uçtan uca şifreleme", PROTOCOL §39).
//
// Each of my devices has its own sender key per channel (e2ee_protocol.dart, SenderKey)
// and gives it to every member device in our pairwise Double Ratchet sessions, through the
// server (`e2ee.skey.send`, `e2ee.skeys`), which sees only ciphertext. A device that
// joins gets the chain key as it is then: it can read what comes after, never what came
// before. When a member or one of their devices goes (the server's epoch goes up, or the
// app sees it), the next message goes under a new sender key that only those still there
// receive.

part of 'e2ee.dart';

/// My device's sender key in one channel and the devices that have it.
class ChannelOwnKey {
  ChannelOwnKey(this.key, [Set<String>? sentTo]) : sentTo = sentTo ?? {};
  final SenderKey key;
  final Set<String> sentTo;

  Map<String, dynamic> toJson() => {'key': key.toJson(), 'to': sentTo.toList()};
  static ChannelOwnKey fromJson(Map<String, dynamic> j) =>
      ChannelOwnKey(SenderKey.fromJson((j['key'] as Map).cast()), ((j['to'] as List?) ?? const []).cast<String>().toSet());
}

/// A channel this device has seen end-to-end encrypted. Encryption cannot be turned off,
/// so once seen the channel stays encrypted here, whatever the server reports later.
/// Found by the channel's encryption id and its stable server id; the name is used only
/// when the server sends no id.
class ChannelPin {
  ChannelPin({required this.e2ee, this.serverId, required this.name, required this.epoch, required this.since, this.by = ''});
  final String e2ee;
  int? serverId;

  /// Lower case; follows renames.
  String name;
  int epoch;
  final int since;
  final String by;

  /// As `Channel.e2ee` (for the window while the server no longer reports it).
  Map<String, dynamic> toChannel() => {'id': e2ee, 'epoch': epoch, 'since': since, 'by': by};

  Map<String, dynamic> toJson() => {'e': e2ee, if (serverId != null) 'sid': serverId, 'n': name, 'ep': epoch, 'since': since, 'by': by};
  static ChannelPin fromJson(Map<String, dynamic> j) => ChannelPin(
      e2ee: j['e'] as String,
      serverId: (j['sid'] as num?)?.toInt(),
      name: j['n'] as String? ?? '',
      epoch: (j['ep'] as num?)?.toInt() ?? 1,
      since: (j['since'] as num?)?.toInt() ?? 0,
      by: j['by'] as String? ?? '');
}

/// What the app makes of a channel's `e2ee` field: the encryption to use (null: none),
/// and whether the server reports less than this device saw before (no `e2ee`, another
/// encryption id, an older epoch). Such a channel stays encrypted and nothing is sent.
typedef ChannelPinCheck = ({Map<String, dynamic>? e2ee, bool downgraded});

/// Why a channel message could not be encrypted.
enum E2eeChannelProblem {
  /// Encryption is not set up or not unlocked on this device.
  notReady,

  /// The server's answer did not fit (another channel id, not a member…).
  server,

  /// The channel's members changed while sending: try again (a new key is made).
  rekey,
}

class E2eeChannelError implements Exception {
  const E2eeChannelError(this.problem);
  final E2eeChannelProblem problem;
  @override
  String toString() => 'E2eeChannelError($problem)';
}

/// A sender key is renewed at least this often, and after this many messages.
const channelKeyMaxAge = Duration(days: 7);
const channelKeyMaxMessages = 5000;

/// Sender keys kept per other device (older ones for messages that arrive late).
const _keptPerDevice = 4;

void _loadChannels(E2eeAccount a, Map<String, dynamic> j) {
  a.chOwn
    ..clear()
    ..addAll(((j['chOwn'] as Map?) ?? const {}).map((k, v) => MapEntry(k as String, ChannelOwnKey.fromJson((v as Map).cast()))));
  a.chKeys.clear();
  for (final e in ((j['chKeys'] as Map?) ?? const {}).entries) {
    a.chKeys[e.key as String] = {
      for (final d in (e.value as Map).entries) d.key as String: [for (final k in (d.value as List)) SenderKey.fromJson((k as Map).cast())],
    };
  }
  a.chRekey
    ..clear()
    ..addAll(((j['chRekey'] as List?) ?? const []).cast<String>());
}

Map<String, dynamic> _saveChannels(E2eeAccount a) => {
      'chOwn': {for (final e in a.chOwn.entries) e.key: e.value.toJson()},
      'chKeys': {
        for (final e in a.chKeys.entries) e.key: {for (final d in e.value.entries) d.key: [for (final k in d.value) k.toJson()]},
      },
      'chRekey': a.chRekey.toList(),
    };

extension E2eeChannels on E2ee {
  static const _pinsBlob = 'chpins';

  /// Reads the channels this device has seen encrypted (once per account). Pins seen
  /// before it finished are kept too.
  Future<void> loadChannelPins(String accountId) {
    final a = of(accountId);
    return a.chPinsLoad ??= () async {
      final seenFirst = a.chPins.isNotEmpty;
      List<ChannelPin> stored = const [];
      try {
        final raw = await storage.blob(accountId, _pinsBlob);
        if (raw != null) stored = [for (final e in (jsonDecode(raw) as List<dynamic>)) ChannelPin.fromJson((e as Map).cast())];
      } catch (_) {}
      for (final p in stored) {
        final seen = a.chPins.where((x) => x.e2ee == p.e2ee).firstOrNull;
        if (seen == null) {
          a.chPins.add(p);
        } else {
          seen
            ..epoch = max(seen.epoch, p.epoch)
            ..serverId ??= p.serverId;
        }
      }
      a.chPinsLoaded = true;
      if (seenFirst) _saveChannelPins(accountId);
    }();
  }

  void _saveChannelPins(String accountId) {
    final a = of(accountId);
    // Written only once the stored ones are in: a partial list must not replace them.
    if (!a.chPinsLoaded) return;
    final data = jsonEncode([for (final p in a.chPins) p.toJson()]);
    a.chPinsSave = a.chPinsSave.then((_) => storage.setBlob(accountId, _pinsBlob, data)).catchError((_) {});
  }

  /// Checks the `e2ee` the server reports for a channel (`reported`, null when absent)
  /// against what this device saw before, and remembers an encrypted channel for good.
  ChannelPinCheck checkChannel(String accountId, {int? serverId, required String name, Map<String, dynamic>? reported}) {
    final a = of(accountId);
    final n = name.toLowerCase();
    final encId = reported?['id'] as String?;
    final epoch = (reported?['epoch'] as num?)?.toInt() ?? 1;
    final byId = serverId == null ? null : a.chPins.where((p) => p.serverId == serverId).firstOrNull;
    // The name only where an id is missing on either side (a rename moves the pin).
    final byName = a.chPins.where((p) => p.name == n && (serverId == null || p.serverId == null)).firstOrNull;
    final prior = byId ?? byName;
    if (encId == null || encId.isEmpty) {
      return prior == null ? (e2ee: null, downgraded: false) : (e2ee: prior.toChannel(), downgraded: true);
    }
    final byEnc = a.chPins.where((p) => p.e2ee == encId).firstOrNull;
    if (prior != null && prior.e2ee != encId) return (e2ee: prior.toChannel(), downgraded: true);
    if (byEnc != null && serverId != null && byEnc.serverId != null && byEnc.serverId != serverId) {
      // This encryption id belongs to another channel.
      return (e2ee: byEnc.toChannel(), downgraded: true);
    }
    if (byEnc == null) {
      a.chPins.add(ChannelPin(
          e2ee: encId, serverId: serverId, name: n, epoch: epoch, since: (reported?['since'] as num?)?.toInt() ?? 0, by: reported?['by'] as String? ?? ''));
      _saveChannelPins(accountId);
      return (e2ee: reported, downgraded: false);
    }
    // The epoch only goes up.
    if (epoch < byEnc.epoch) return (e2ee: byEnc.toChannel(), downgraded: true);
    if (byEnc.epoch != epoch || byEnc.name != n || (serverId != null && byEnc.serverId != serverId)) {
      byEnc
        ..epoch = epoch
        ..name = n
        ..serverId = serverId ?? byEnc.serverId;
      _saveChannelPins(accountId);
    }
    return (e2ee: reported, downgraded: false);
  }

  /// A channel was renamed (`channel.renamed`): its pin follows the name.
  void channelPinRenamed(String accountId, String from, String to) {
    final a = of(accountId);
    final f = from.toLowerCase();
    if (a.chPins.any((p) => p.name == to.toLowerCase())) return;
    final p = a.chPins.where((x) => x.name == f).firstOrNull;
    if (p == null) return;
    p.name = to.toLowerCase();
    _saveChannelPins(accountId);
  }

  /// Whether this device can read and write in encrypted channels.
  bool channelReady(String accountId) {
    final a = of(accountId);
    return a.status == E2eeStatus.ready && a.device != null && a.account != null;
  }

  /// A member of the channel (or one of their devices) went: the next message goes under
  /// a new sender key.
  void channelMembersChanged(String accountId, String channelId) {
    if (of(accountId).chRekey.add(channelId)) _saveSoon(accountId);
  }

  /// My devices that have my current sender key in the channel (for the details view).
  int channelKeyHolders(String accountId, String channelId) => of(accountId).chOwn[channelId]?.sentTo.length ?? 0;

  /// The members' verified devices from `e2ee.channel` (one snapshot). Members whose
  /// account key does not vouch for a device do not get it; my own devices must carry my
  /// own account key.
  Future<(int, Map<String, DeviceBundle>, List<String>)> _channelTargets(String accountId, String name, String channelId) async {
    final a = of(accountId);
    final (ok, r) = await _request(accountId, 'e2ee.channel', {'name': name});
    if (!ok || r['id'] != channelId) throw const E2eeChannelError(E2eeChannelProblem.server);
    final epoch = (r['epoch'] as num).toInt();
    final me = _me(accountId);
    final targets = <String, DeviceBundle>{};
    final without = <String>[];
    for (final e in ((r['members'] as Map?) ?? const {}).entries) {
      final u = (e.key as String).toLowerCase();
      final j = (e.value as Map?)?.cast<String, dynamic>();
      final signB64 = j?['sign'] as String?;
      if (j == null || signB64 == null) {
        without.add(u);
        continue;
      }
      if (u == me && (a.account == null || signB64 != b64(a.account!.pub))) continue;
      if (u != me) _seeSign(accountId, u, signB64);
      final sign = unb64(signB64);
      final devs = <String, DeviceBundle>{};
      for (final d in (j['devices'] as List<dynamic>? ?? const [])) {
        try {
          final b = DeviceBundle.fromJson((d as Map).cast());
          if (await b.verify(sign)) devs[b.id] = b;
        } catch (_) {}
      }
      // The same view serves opening their envelopes later.
      a.peerDevices[u] = PeerDevices(sign, j['legacy'] == true, devs);
      if (devs.isEmpty) without.add(u);
      for (final b in devs.values) {
        if (b.id != a.device?.id) targets[b.id] = b;
      }
    }
    return (epoch, targets, without);
  }

  /// Encrypts a message for an encrypted channel: `{v: 3, ch, d, k, ep, i, c, s}` for
  /// `msg.send`. Makes a new sender key when needed and hands it to the member devices
  /// that do not have it yet. Throws [E2eeChannelError].
  Future<Map<String, dynamic>> encryptChannel(String accountId, {required String name, required String channelId, required E2eeContent content}) async {
    if (!channelReady(accountId)) throw const E2eeChannelError(E2eeChannelProblem.notReady);
    final a = of(accountId);
    return _locked(a, () async {
      final d = a.device!;
      final me = _me(accountId);
      final (epoch, targets, _) = await _channelTargets(accountId, name, channelId);
      var own = a.chOwn[channelId];
      final stale = own == null ||
          own.key.epoch != epoch ||
          own.key.device != d.id ||
          a.chRekey.contains(channelId) ||
          own.key.n >= channelKeyMaxMessages ||
          _now - own.key.created > channelKeyMaxAge.inMilliseconds ||
          own.sentTo.any((dev) => !targets.containsKey(dev));
      if (stale) {
        own = ChannelOwnKey(await SenderKey.generate(channel: channelId, user: me, device: d.id, epoch: epoch));
        a.chOwn[channelId] = own;
        a.chRekey.remove(channelId);
      }
      final key = own.key;
      final missing = [for (final b in targets.values) if (!own.sentTo.contains(b.id)) b];
      if (missing.isNotEmpty) {
        final env = await _sealFor(accountId, d, missing, utf8.encode(jsonEncode(key.distribution())));
        // The ratchet moved: on disk before anything leaves.
        await _save(accountId);
        final ids = env.keys.toList();
        for (var i = 0; i < ids.length; i += 100) {
          final part = ids.sublist(i, min(i + 100, ids.length));
          final (ok, r) = await _request(accountId, 'e2ee.skey.send', {
            'channel': name,
            'device': d.id,
            'key': key.id,
            'epoch': epoch,
            'keys': {for (final id in part) id: b64(utf8.encode(jsonEncode(env[id])))},
          });
          if (!ok) {
            if (r['code'] == 'conflict') {
              a.chRekey.add(channelId);
              await _save(accountId);
              throw const E2eeChannelError(E2eeChannelProblem.rekey);
            }
            throw const E2eeChannelError(E2eeChannelProblem.server);
          }
          own.sentTo.addAll(part);
        }
      }
      final payload = await key.encrypt(utf8.encode(jsonEncode(content.toJson())));
      // The chain moved: on disk before the message leaves.
      await _save(accountId);
      return {'v': 3, 'ch': channelId, 'd': d.id, ...payload};
    });
  }

  /// Fetches the sender keys waiting for this device, opens them and keeps them. Returns
  /// how many were kept. Runs once at a time.
  Future<int> syncChannelKeys(String accountId) {
    final a = of(accountId);
    if (!channelReady(accountId)) return Future.value(0);
    return a.chSync ??= _syncChannelKeys(accountId).whenComplete(() => a.chSync = null);
  }

  Future<int> _syncChannelKeys(String accountId) async {
    final a = of(accountId);
    var kept = 0;
    for (var round = 0; round < 10; round++) {
      final (ok, r) = await _request(accountId, 'e2ee.skeys', {});
      if (!ok) break;
      final rows = [for (final k in (r['keys'] as List<dynamic>? ?? const [])) (k as Map).cast<String, dynamic>()];
      if (rows.isEmpty) break;
      final done = <int>[];
      await _locked(a, () async {
        final d = a.device;
        if (d == null) return;
        for (final row in rows) {
          done.add((row['id'] as num).toInt());
          if (await _takeSenderKey(accountId, d, row)) kept++;
        }
        await _save(accountId);
      });
      await _request(accountId, 'e2ee.skeys.ack', {'ids': done});
      if (r['more'] != true) break;
    }
    if (kept > 0) onChannelKeys?.call(accountId);
    return kept;
  }

  /// One waiting sender key: it must open in the session with the sending device, and say
  /// the same channel, sender, device, key and epoch as the server's row.
  Future<bool> _takeSenderKey(String accountId, DeviceState d, Map<String, dynamic> row) async {
    final a = of(accountId);
    try {
      final from = (row['from'] as String).toLowerCase();
      final device = row['device'] as String;
      final env = (jsonDecode(utf8.decode(unb64(row['data'] as String))) as Map).cast<String, dynamic>();
      final (plain, keep, _) = await _openEnvelope(accountId, d, from, device, env);
      if (plain == null || keep == null) return false;
      final k = SenderKey.fromDistribution((jsonDecode(utf8.decode(plain)) as Map).cast<String, dynamic>());
      if (k.channel != row['ch'] || k.user != from || k.device != device || k.id != row['key'] || k.epoch != (row['epoch'] as num).toInt()) return false;
      keep();
      final list = (a.chKeys[k.channel] ??= {})['$from|$device'] ??= [];
      if (list.any((x) => x.id == k.id)) return true;
      list.insert(0, k);
      while (list.length > _keptPerDevice) {
        list.removeLast();
      }
      return true;
    } catch (_) {
      return false;
    }
  }

  /// Opens a channel message (`extra.e2ee_ch`). `from` sent it; `window` is the encryption
  /// id of the channel whose window shows it (null: not an encrypted channel). A message
  /// opens only in the channel it was encrypted for, so the server cannot show it in
  /// another channel or in a private chat.
  Future<(E2eeContent?, E2eeFail?)> decryptChannel(String accountId, Map<String, dynamic> p,
      {required String? window, String? msgid, String from = '', int? ts, int? expires}) async {
    final a = of(accountId);
    final fromL = from.toLowerCase();
    final ch = p['ch'] as String? ?? '';
    if (ch.isEmpty || ch != window) return (null, E2eeFail.broken);
    final peer = '#$ch';
    final tag = E2ee._tag(p);
    final hit = msgid == null ? null : a.cache[msgid];
    if (hit != null && hit['h'] == tag && _fits(accountId, hit, fromL, peer)) return (E2eeContent.fromJson(hit), null);
    if (!channelReady(accountId)) return (null, E2eeFail.locked);
    final device = p['d'] as String? ?? '';
    // Sent from this very device: only what it kept when sending opens it.
    if (fromL == _me(accountId) && device == a.device?.id) return (null, E2eeFail.notForThisDevice);
    SenderKey? find() => a.chKeys[ch]?['$fromL|$device']?.where((k) => k.id == p['k']).firstOrNull;
    if (find() == null) await syncChannelKeys(accountId);
    return _locked(a, () async {
      final key = find();
      if (key == null) return (null, E2eeFail.waitingKey);
      if (key.epoch != (p['ep'] as num?)?.toInt()) return (null, E2eeFail.broken);
      final List<int> body;
      try {
        body = await key.decrypt((p['i'] as num).toInt(), unb64(p['c'] as String), unb64(p['s'] as String));
      } on SenderKeyError catch (e) {
        return (null, e.tooOld ? E2eeFail.beforeJoined : E2eeFail.broken);
      } catch (_) {
        return (null, E2eeFail.broken);
      }
      final E2eeContent content;
      try {
        content = E2eeContent.fromJson(jsonDecode(utf8.decode(body)) as Map<String, dynamic>);
      } catch (_) {
        return (null, E2eeFail.broken);
      }
      if (msgid != null) {
        a.cache[msgid] = {'h': tag, 'f': fromL, 'p': peer, 'd': device, if (expires != null) 'x': expires, ...content.toJson()};
        _queueBackup(accountId, msgid, peer, fromL, ts, p, content, expires: expires, tag: tag);
      }
      _saveSoon(accountId);
      return (content, null);
    });
  }

  /// Who in the channel cannot read it: members without encryption or without a device
  /// their account key vouches for (for the details view). Null when it cannot be told.
  Future<List<String>?> channelUnreadable(String accountId, String name, String channelId) async {
    try {
      final (_, _, without) = await _channelTargets(accountId, name, channelId);
      return without;
    } catch (_) {
      return null;
    }
  }
}
