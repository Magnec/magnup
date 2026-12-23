// Yakındakiler (karar 0051 §A): messaging with nearby people of the same Magnup server
// when there is no internet, and Güvendeyim.
//
// The work is split three ways:
// - the Rust core (crates/magnup-core/src/nearby) signs and checks items, keeps the
//   bounded store, runs the sync conversation and the same-Wi-Fi transport (UDP beacons +
//   TCP) on Linux and Android;
// - Android code (NearbyTransport.kt) runs Bluetooth LE (advertising, scanning, L2CAP
//   channels) and Wi-Fi Direct; Bluetooth bytes pass through here to the core, Wi-Fi
//   Direct only tells the core whom to dial;
// - this file: keys, the server's certificate and member list kept for offline use,
//   private messages sealed with the end-to-end keys, handing carried items to the server
//   when online, Güvendeyim polls.
//
// The web app cannot take part (no Wi-Fi, Bluetooth or local network sockets in a
// browser): [NearbyService.supported] is false there.

import 'dart:async';
import 'dart:convert';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'e2ee_protocol.dart' show b64url;
import 'plat/plat.dart' as plat;
import '../l10n/l10n.dart';

/// A person of the server, as the app keeps them for offline use.
class NearbyMember {
  NearbyMember(this.id, this.name, this.display, this.key, {this.sign, this.ksig});
  final int id;
  final String name, display;

  /// Their end-to-end (first stage) public key, if they turned encryption on, with their
  /// account signing key and its signature over the key (4.1 servers): the app checks it
  /// before sealing a private message to it.
  final String? key, sign, ksig;

  String get shown => display.trim().isNotEmpty ? display.trim() : name;

  Map<String, dynamic> toJson() => {'id': id, 'name': name, 'display': display, 'key': key, if (sign != null) 'sign': sign, if (ksig != null) 'ksig': ksig};
  static NearbyMember fromJson(Map<String, dynamic> j) => NearbyMember(
      (j['id'] as num).toInt(), j['name'] as String? ?? '', j['display'] as String? ?? '', j['key'] as String?,
      sign: j['sign'] as String?, ksig: j['ksig'] as String?);
}

/// One item from the core's store.
class NearbyItem {
  NearbyItem.fromJson(Map<String, dynamic> j)
      : id = j['id'] as String? ?? '',
        srv = j['srv'] as String? ?? '',
        from = (j['from'] as num?)?.toInt() ?? 0,
        name = j['name'] as String? ?? '',
        ts = (j['ts'] as num?)?.toInt() ?? 0,
        expires = (j['expires'] as num?)?.toInt() ?? 0,
        kind = j['kind'] as String? ?? '',
        to = (j['to'] as num?)?.toInt(),
        hops = (j['hops'] as num?)?.toInt() ?? 0,
        own = j['own'] == true,
        uploaded = j['uploaded'] == true,
        body = _body(j['body']);

  final String id, srv, name, kind;
  final int from, ts, expires, hops;
  final int? to;
  final bool own, uploaded;
  final Map<String, dynamic> body;

  static Map<String, dynamic> _body(Object? b) {
    if (b is! String) return const {};
    try {
      final v = jsonDecode(b);
      return v is Map<String, dynamic> ? v : const {};
    } catch (_) {
      return const {};
    }
  }

  String get text => body['t'] as String? ?? '';
  String get safeStatus => body['s'] as String? ?? '';
  String get note => body['note'] as String? ?? '';
}

/// What the app keeps per Magnup account (in `nearby-<account>.json`).
class NearbyAccount {
  NearbyAccount(this.accountId);
  final String accountId;
  String? srv;
  String serverName = '';
  Map<String, dynamic>? cert;
  int? myId;
  String myName = '';
  List<NearbyMember> roster = [];
  int rosterAt = 0;

  /// The running Güvendeyim poll as last seen online, my answer, whether I may start one.
  Map<String, dynamic>? poll;
  Map<String, dynamic>? mine;
  bool canStart = false;

  /// When the server went out of reach (null: reachable).
  DateTime? offlineSince;

  /// Item lists for the screen, refreshed from the core.
  List<NearbyItem> room = [];
  final Map<String, String> opened = {};

  /// Items that arrived while the screen was closed.
  int unseen = 0;

  bool get ready => srv != null && cert != null;
  int get certExpires => (cert?['exp'] as num?)?.toInt() ?? 0;

  NearbyMember? member(int id) {
    for (final m in roster) {
      if (m.id == id) return m;
    }
    return null;
  }

  Map<String, dynamic> toJson() => {
        'srv': srv, 'server_name': serverName, 'cert': cert, 'my_id': myId, 'my_name': myName,
        'roster': [for (final m in roster) m.toJson()], 'roster_at': rosterAt,
        'poll': poll, 'mine': mine, 'can_start': canStart,
      };

  void load(Map<String, dynamic> j) {
    srv = j['srv'] as String?;
    serverName = j['server_name'] as String? ?? '';
    cert = (j['cert'] as Map?)?.cast<String, dynamic>();
    myId = (j['my_id'] as num?)?.toInt();
    myName = j['my_name'] as String? ?? '';
    roster = [for (final m in (j['roster'] as List<dynamic>? ?? const [])) NearbyMember.fromJson((m as Map).cast<String, dynamic>())];
    rosterAt = (j['roster_at'] as num?)?.toInt() ?? 0;
    poll = (j['poll'] as Map?)?.cast<String, dynamic>();
    mine = (j['mine'] as Map?)?.cast<String, dynamic>();
    canStart = j['can_start'] == true;
  }
}

/// A nearby person on one of my servers, merged over the links that reach them.
class NearbyPeer {
  NearbyPeer(this.id, this.name);
  final int id;
  final String name;
  final Set<String> transports = {};
  int? rssi;
}

/// Device settings: off by default (karar 0051 §A); which ways to use.
class NearbySettings {
  bool enabled = false;
  bool lan = true;
  bool bluetooth = true;
  bool wifiDirect = true;

  Map<String, dynamic> toJson() => {'enabled': enabled, 'lan': lan, 'bluetooth': bluetooth, 'wifi_direct': wifiDirect};
  void load(Map<String, dynamic> j) {
    enabled = j['enabled'] == true;
    lan = j['lan'] != false;
    bluetooth = j['bluetooth'] != false;
    wifiDirect = j['wifi_direct'] != false;
  }
}

/// The body of a room message.
String nearbyRoomBody(String text) => jsonEncode({'t': text});

/// The body of a Güvendeyim answer. `loc` as the person chose: rounded to two decimals
/// (about a kilometre) unless `precise`.
String nearbySafeBody(String status, {String note = '', int? poll, ({double lat, double lon, int? acc})? loc, bool precise = false}) {
  double r(double x) => precise ? (x * 100000).roundToDouble() / 100000 : (x * 100).roundToDouble() / 100;
  return jsonEncode({
    's': status,
    if (note.trim().isNotEmpty) 'note': note.trim().characters140,
    if (poll != null) 'poll': poll,
    if (loc != null) 'loc': {'lat': r(loc.lat), 'lon': r(loc.lon), 'acc': precise ? (loc.acc ?? 50) : max(loc.acc ?? 0, 1000)},
  });
}

extension on String {
  String get characters140 => runes.length <= 140 ? this : String.fromCharCodes(runes.take(140));
}

/// The people near me on `srv`, from the core's `peers` list.
List<NearbyPeer> nearbyPeersFor(List<Map<String, dynamic>> links, String? srv, int? me) {
  final out = <int, NearbyPeer>{};
  for (final l in links) {
    for (final u in (l['users'] as List<dynamic>? ?? const [])) {
      final m = (u as Map).cast<String, dynamic>();
      if (m['srv'] != srv) continue;
      final id = (m['id'] as num).toInt();
      if (id == me) continue;
      final p = out.putIfAbsent(id, () => NearbyPeer(id, m['name'] as String? ?? ''));
      p.transports.add(l['transport'] as String? ?? 'lan');
      final rssi = (l['rssi'] as num?)?.toInt();
      if (rssi != null && (p.rssi == null || rssi > p.rssi!)) p.rssi = rssi;
    }
  }
  return out.values.toList()..sort((a, b) => a.name.toLowerCase().compareTo(b.name.toLowerCase()));
}

/// Signal strength in words, from Bluetooth RSSI (dBm).
String nearbySignal(int? rssi) {
  if (rssi == null) return '';
  if (rssi >= -60) return l10n.nearbyVeryClose;
  if (rssi >= -75) return l10n.nearbyClose;
  if (rssi >= -88) return l10n.nearbyFar;
  return l10n.nearbyVeryFar;
}

/// Status line of an item that came from others: "2 telefon taşıdı".
String nearbyHopsText(int hops) => hops <= 0 ? l10n.nearbyFromYou : (hops == 1 ? l10n.nearbyDirect : l10n.nearbyHops(hops));

/// The server answers we keep: everything but a passing error is final for an item.
bool nearbyUploadDone(String status) => status != 'error';

typedef NearbyCall = Map<String, dynamic> Function(Map<String, dynamic> cmd);
typedef NearbyRequest = Future<(bool ok, Map<String, dynamic> r, String code)> Function(String accountId, String method, Map<String, dynamic> p);

class NearbyService extends ChangeNotifier {
  NearbyService({required this.call, required this.request, required this.connected, required this.seal, required this.open, required this.deviceKey, required this.secret, required this.setSecret});

  /// The Rust core (`{cmd: "nearby", op, p}`).
  final NearbyCall call;
  final NearbyRequest request;

  /// Whether the account is connected and logged in.
  final bool Function(String accountId) connected;
  final Future<Map<String, dynamic>?> Function(String accountId, NearbyMember peer, String text) seal;

  /// Opens a private item between `from` and `peer` (names).
  final Future<String?> Function(String accountId, Map<String, dynamic> payload, String from, String peer) open;
  final ({List<int> seed, List<int> pub, String device})? Function(String accountId) deviceKey;
  final Future<String?> Function(String accountId, String kind) secret;
  final Future<void> Function(String accountId, String kind, String? value) setSecret;

  static const _android = MethodChannel('magnup/nearby');
  static const _androidEvents = EventChannel('magnup/nearby/events');

  bool get supported => !plat.isWeb;
  final NearbySettings settings = NearbySettings();
  final Map<String, NearbyAccount> accounts = {};
  List<Map<String, dynamic>> links = [];
  Map<String, dynamic> stats = {};

  /// Set while running: the core's LAN part and/or the Android transports.
  bool running = false;
  String? problem;

  /// Android: what the transports said (missing permissions, Bluetooth off…).
  Map<String, dynamic> androidState = {};
  bool screenOpen = false;
  bool appActive = true;
  StreamSubscription<dynamic>? _androidSub;
  Timer? _timer;
  final Set<String> _uploading = {};
  int _ticks = 0;

  NearbyAccount of(String accountId) => accounts.putIfAbsent(accountId, () {
        final a = NearbyAccount(accountId);
        _loadAccount(a);
        return a;
      });

  Future<String> _path(String name) async => '${await plat.appDataDir()}${plat.pathSep}$name';

  void _loadAccount(NearbyAccount a) {
    if (!supported) return;
    unawaited(() async {
      try {
        final t = plat.readText(await _path('nearby-${a.accountId}.json'));
        if (t != null) a.load((jsonDecode(t) as Map).cast<String, dynamic>());
        if (a.ready) await _register(a);
        notifyListeners();
      } catch (_) {}
    }());
  }

  Future<void> _saveAccount(NearbyAccount a) async {
    if (!supported) return;
    try {
      plat.writeText(await _path('nearby-${a.accountId}.json'), jsonEncode(a.toJson()));
    } catch (_) {}
  }

  Future<void> init() async {
    if (!supported) return;
    try {
      final t = plat.readText(await _path('nearby.json'));
      if (t != null) settings.load((jsonDecode(t) as Map).cast<String, dynamic>());
    } catch (_) {}
    _timer = Timer.periodic(const Duration(seconds: 5), (_) => _tick());
    if (settings.enabled) unawaited(start());
  }

  Future<void> saveSettings() async {
    if (!supported) return;
    try {
      plat.writeText(await _path('nearby.json'), jsonEncode(settings.toJson()));
    } catch (_) {}
  }

  @override
  void dispose() {
    _timer?.cancel();
    _androidSub?.cancel();
    super.dispose();
  }

  Map<String, dynamic> _op(String op, [Map<String, dynamic> p = const {}]) {
    try {
      return call({'cmd': 'nearby', 'op': op, 'p': p});
    } catch (e) {
      return {'ok': false, 'error': '$e'};
    }
  }

  // ---------------------------------------------------------------- keys and certificates

  /// This device's nearby key for the account: its end-to-end signing key when it has one
  /// (karar 0051 §A: reuse), otherwise a key of its own kept in the keyring.
  Future<({List<int> seed, String pub, String? device})> _key(String accountId) async {
    final d = deviceKey(accountId);
    if (d != null) return (seed: d.seed, pub: b64url(d.pub), device: d.device);
    var s = await secret(accountId, 'nearby');
    if (s == null) {
      final r = Random.secure();
      s = base64.encode(List<int>.generate(32, (_) => r.nextInt(256)));
      await setSecret(accountId, 'nearby', s);
    }
    final seed = base64.decode(s);
    final pub = await _publicOf(seed);
    return (seed: seed, pub: pub, device: null);
  }


  /// The Ed25519 public key of a seed, through the core (no second crypto library).
  Future<String> _publicOf(List<int> seed) async {
    final r = _op('public_key', {'seed': b64url(seed)});
    return r['key'] as String? ?? '';
  }

  /// After `ready` on a Magnup server: certificate, member list, the running poll, and
  /// everything carried for this server goes up.
  Future<void> onReady(String accountId, {required String myName, required String serverName}) async {
    final a = of(accountId);
    a.offlineSince = null;
    a.myName = myName;
    a.serverName = serverName;
    if (!supported) {
      // The web app: Güvendeyim polls only (no Yakındakiler in a browser).
      try {
        await refreshPoll(accountId);
      } catch (_) {}
      return;
    }
    try {
      final k = await _key(accountId);
      final now = DateTime.now().millisecondsSinceEpoch;
      final stale = a.cert == null || a.certExpires < now + 25 * 86400000 || a.cert!['key'] != k.pub || a.cert!['name'] != myName;
      if (stale && k.pub.isNotEmpty) {
        final (ok, r, _) = await request(accountId, 'nearby.cert', {'key': k.pub, if (k.device != null) 'e2ee': k.device});
        final (ok2, r2, _) = ok ? (ok, r, '') : await request(accountId, 'nearby.cert', {'key': k.pub});
        if (ok2) {
          a.cert = (r2['cert'] as Map).cast<String, dynamic>();
          a.srv = r2['srv'] as String?;
          a.myId = (a.cert!['uid'] as num).toInt();
        }
      }
      if (now - a.rosterAt > 6 * 3600000 || a.roster.isEmpty) {
        final (ok, r, _) = await request(accountId, 'nearby.roster', {});
        if (ok) {
          a.roster = [for (final m in (r['members'] as List<dynamic>? ?? const [])) NearbyMember.fromJson((m as Map).cast<String, dynamic>())];
          a.rosterAt = now;
        }
      }
      await refreshPoll(accountId);
      await _saveAccount(a);
      await _register(a, seed: k.seed);
      await upload(accountId);
    } catch (e) {
      debugPrint('nearby: $e');
    }
    notifyListeners();
  }

  Future<void> _register(NearbyAccount a, {List<int>? seed}) async {
    if (a.cert == null) return;
    final s = seed ?? (await _key(a.accountId)).seed;
    final r = _op('identity', {'cert': a.cert, 'seed': b64url(s), 'server_name': a.serverName});
    if (r['ok'] == true) {
      refresh(a.accountId);
    } else {
      // The key changed (encryption turned on or off on this device): renew online.
      a.cert = null;
    }
  }

  /// Hands carried items of this server to it (100 at a time). Items the server fails on
  /// (`error`) are put aside by the core (tried again after 1 min, doubling up to 6 h, given
  /// up after 8 tries) so they never hold back newer ones.
  Future<void> upload(String accountId) async {
    final a = of(accountId);
    if (a.srv == null || !connected(accountId) || !_uploading.add(accountId)) return;
    try {
      for (var round = 0; round < 20; round++) {
        final p = _op('pending', {'srv': a.srv, 'limit': 100});
        final items = (p['items'] as List<dynamic>? ?? const []);
        if (items.isEmpty) break;
        final (ok, r, code) = await request(accountId, 'nearby.upload', {'items': items});
        if (!ok) break;
        final done = <String>[], failed = <String>[];
        final answered = <String>{};
        for (final x in (r['results'] as List<dynamic>? ?? const [])) {
          final id = (x as Map)['id'] as String? ?? '';
          answered.add(id);
          (nearbyUploadDone(x['status'] as String? ?? 'error') ? done : failed).add(id);
        }
        // An item the server did not answer for counts as failed too (no endless loop).
        for (final x in items) {
          final id = (x as Map)['id'] as String? ?? '';
          if (!answered.contains(id)) failed.add(id);
        }
        if (done.isNotEmpty) _op('uploaded', {'ids': done});
        if (failed.isNotEmpty) _op('failed', {'ids': failed});
        if (done.isEmpty && failed.isEmpty) break;
      }
    } finally {
      _uploading.remove(accountId);
    }
    refreshStats();
  }

  // ---------------------------------------------------------------- running

  Future<void> setEnabled(bool on) async {
    settings.enabled = on;
    await saveSettings();
    on ? await start() : await stop();
  }

  Future<void> start() async {
    if (!supported) return;
    problem = null;
    if (settings.lan || settings.wifiDirect) {
      final r = _op('start', {'interval_ms': _interval});
      if (r['ok'] != true) problem = l10n.nearbyLanFailed(r['error'] ?? '');
    }
    if (plat.isAndroid) {
      _androidSub ??= _androidEvents.receiveBroadcastStream().listen((e) => _onAndroid((e as Map).cast<String, dynamic>()), onError: (_) {});
      try {
        final r = await _android.invokeMethod<Map<dynamic, dynamic>>('start', {
          'bluetooth': settings.bluetooth,
          'wifiDirect': settings.wifiDirect,
          'lan': settings.lan,
          'active': screenOpen && appActive,
        });
        androidState = (r ?? const {}).cast<String, dynamic>();
      } catch (e) {
        androidState = {'error': '$e'};
      }
    }
    running = true;
    refreshStats();
    notifyListeners();
  }

  Future<void> stop() async {
    _op('stop');
    if (plat.isAndroid) {
      try {
        await _android.invokeMethod('stop');
      } catch (_) {}
    }
    running = false;
    links = [];
    notifyListeners();
  }

  /// Asks Android for the permissions Bluetooth and Wi-Fi Direct need.
  Future<void> askPermissions() async {
    if (!plat.isAndroid) return;
    try {
      final r = await _android.invokeMethod<Map<dynamic, dynamic>>('permissions');
      androidState = {...androidState, ...?r?.cast<String, dynamic>()};
    } catch (_) {}
    if (running) await start();
    notifyListeners();
  }

  int get _interval => screenOpen && appActive ? 5000 : 30000;

  /// Screen open / app in front: faster discovery; otherwise save battery.
  void setActive({bool? screen, bool? app}) {
    screenOpen = screen ?? screenOpen;
    appActive = app ?? appActive;
    if (!running) return;
    _op('duty', {'interval_ms': _interval});
    if (plat.isAndroid) unawaited(_android.invokeMethod('duty', {'active': screenOpen && appActive}).catchError((_) => null));
  }

  void _tick() {
    _ticks++;
    var changed = false;
    for (final a in accounts.values) {
      final on = connected(a.accountId);
      if (!on && a.offlineSince == null) {
        a.offlineSince = DateTime.now();
        changed = true;
      } else if (on && a.offlineSince != null) {
        a.offlineSince = null;
        changed = true;
        unawaited(upload(a.accountId));
      } else if (on && _ticks % 12 == 0 && ((stats['retrying'] as num?) ?? 0) > 0) {
        // Items put aside after a server error: due ones go again (once a minute).
        unawaited(upload(a.accountId));
      }
    }
    if (running) refreshStats();
    if (changed) notifyListeners();
  }

  /// Whether to offer Yakındakiler: the server has been out of reach for 30 seconds.
  bool suggest(String accountId) {
    final a = accounts[accountId];
    return supported && a != null && a.ready && a.offlineSince != null && DateTime.now().difference(a.offlineSince!).inSeconds >= 30;
  }

  // ---------------------------------------------------------------- events

  /// An event from the core with `source: "Nearby"`.
  void onCoreEvent(Map<String, dynamic> e) {
    switch (e['type']) {
      case 'item':
        final it = NearbyItem.fromJson((e['item'] as Map).cast<String, dynamic>());
        for (final a in accounts.values) {
          if (a.srv != it.srv) continue;
          if (!screenOpen) a.unseen++;
          refresh(a.accountId);
          if (connected(a.accountId)) unawaited(upload(a.accountId));
        }
      case 'peers':
        links = [for (final l in (e['peers'] as List<dynamic>? ?? const [])) (l as Map).cast<String, dynamic>()];
      case 'out':
        if (plat.isAndroid) unawaited(_android.invokeMethod('write', {'link': e['link'], 'data': e['data']}).catchError((_) => null));
      case 'closed':
        if (plat.isAndroid) unawaited(_android.invokeMethod('close', {'link': e['link']}).catchError((_) => null));
    }
    notifyListeners();
  }

  void _onAndroid(Map<String, dynamic> e) {
    switch (e['type']) {
      case 'open':
        _op('link.open', {'link': e['link'], 'transport': e['transport'] ?? 'bluetooth', 'rssi': e['rssi']});
      case 'data':
        _op('link.data', {'link': e['link'], 'data': e['data']});
      case 'close':
        _op('link.close', {'link': e['link']});
      case 'rssi':
        _op('link.rssi', {'link': e['link'], 'rssi': e['rssi']});
      case 'p2p':
        // Wi-Fi Direct group formed: dial the group owner; the core does the rest.
        final addr = e['address'] as String?;
        if (addr != null && e['owner'] != true) _op('connect', {'addr': '$addr:${e['port'] ?? 47475}', 'transport': 'wifi_direct'});
      case 'state':
        androidState = {...androidState, ...e};
    }
    notifyListeners();
  }

  // ---------------------------------------------------------------- items

  void refresh(String accountId) {
    final a = of(accountId);
    if (a.srv == null) return;
    final r = _op('items', {'srv': a.srv, 'limit': 300});
    a.room = [for (final i in (r['items'] as List<dynamic>? ?? const [])) NearbyItem.fromJson((i as Map).cast<String, dynamic>())];
    for (final it in a.room) {
      if (it.kind == 'dm' && !a.opened.containsKey(it.id)) {
        final p = (it.body['e2ee'] as Map?)?.cast<String, dynamic>();
        if (p == null) continue;
        a.opened[it.id] = '';
        final from = it.own ? a.myName : (a.member(it.from)?.name ?? it.name);
        final peer = it.own ? (a.member(it.to ?? 0)?.name ?? '') : from;
        unawaited(open(accountId, p, from, peer).then((t) {
          a.opened[it.id] = t ?? '\u0000';
          notifyListeners();
        }));
      }
    }
  }

  void refreshStats() {
    final r = _op('stats');
    if (r['ok'] == true) stats = (r['stats'] as Map? ?? const {}).cast<String, dynamic>();
  }

  /// The room and Güvendeyim lines.
  List<NearbyItem> roomOf(String accountId) => [for (final i in of(accountId).room) if (i.kind != 'dm') i];

  /// The private chat with one person.
  List<NearbyItem> chatWith(String accountId, int peer) {
    final a = of(accountId);
    return [for (final i in a.room) if (i.kind == 'dm' && ((i.from == a.myId && i.to == peer) || (i.from == peer && i.to == a.myId))) i];
  }

  /// People I have private messages with, newest first.
  List<int> chats(String accountId) {
    final a = of(accountId);
    final seen = <int>[];
    for (final i in a.room.reversed) {
      if (i.kind != 'dm') continue;
      final other = i.from == a.myId ? i.to : i.from;
      if (other != null && !seen.contains(other)) seen.add(other);
    }
    return seen;
  }

  String? _send(String accountId, String kind, String body, {int? to}) {
    final a = of(accountId);
    if (!a.ready) return l10n.nearbyNeedOnline;
    final r = _op('send', {'srv': a.srv, 'kind': kind, 'body': body, if (to != null) 'to': to});
    if (r['ok'] != true) {
      final err = r['error'] as String? ?? '';
      return err == 'cert_expired' ? l10n.nearbyCertExpired : l10n.commonSendFailedErr(err);
    }
    refresh(accountId);
    refreshStats();
    if (connected(accountId)) unawaited(upload(accountId));
    notifyListeners();
    return null;
  }

  String? sendRoom(String accountId, String text) {
    final t = text.trim();
    if (t.isEmpty) return null;
    if (t.runes.length > 1000) return l10n.nearbyTooLong;
    return _send(accountId, 'room', nearbyRoomBody(t));
  }

  /// Whether a private message to this person can be sealed (both turned encryption on).
  bool canWriteTo(String accountId, int peer, String? myKey) => myKey != null && of(accountId).member(peer)?.key != null;

  Future<String?> sendPrivate(String accountId, int peer, String text) async {
    final t = text.trim();
    if (t.isEmpty) return null;
    final m = of(accountId).member(peer);
    if (m?.key == null) return l10n.nearbyPeerNoE2ee;
    final payload = await seal(accountId, m!, t);
    if (payload == null) return l10n.nearbyNeedE2ee;
    return _send(accountId, 'dm', jsonEncode({'e2ee': payload}), to: peer);
  }

  /// Güvendeyim: online straight to the server's poll, otherwise through Yakındakiler.
  Future<String?> answerSafety(String accountId, String status, {String note = '', ({double lat, double lon, int? acc})? loc, bool precise = false}) async {
    final a = of(accountId);
    final pollId = (a.poll?['id'] as num?)?.toInt();
    if (connected(accountId) && pollId != null && a.poll?['active'] == true) {
      double r(double x) => precise ? x : (x * 100).roundToDouble() / 100;
      final (ok, res, code) = await request(accountId, 'safety.answer', {
        'id': pollId,
        'status': status,
        if (note.trim().isNotEmpty) 'note': note.trim(),
        if (loc != null) 'loc': {'lat': r(loc.lat), 'lon': r(loc.lon), 'acc': precise ? (loc.acc ?? 50) : max(loc.acc ?? 0, 1000)},
      });
      if (ok) {
        a.mine = (res['answer'] as Map?)?.cast<String, dynamic>();
        await _saveAccount(a);
        notifyListeners();
        return null;
      }
      if (code != 'offline') return l10n.nearbyReplyFailed;
    }
    final err = _send(accountId, 'safe', nearbySafeBody(status, note: note, poll: pollId, loc: loc, precise: precise));
    if (err == null) {
      a.mine = {'status': status, 'note': note, 'via': 'nearby', 'ts': DateTime.now().millisecondsSinceEpoch};
      await _saveAccount(a);
    }
    return err;
  }

  /// Android: where the phone is, if the person allows it. Null elsewhere or when unknown.
  Future<({double lat, double lon, int? acc})?> location({bool precise = false}) async {
    if (!plat.isAndroid) return null;
    try {
      final r = await _android.invokeMethod<Map<dynamic, dynamic>>('location', {'precise': precise});
      if (r == null || r['lat'] == null) return null;
      return (lat: (r['lat'] as num).toDouble(), lon: (r['lon'] as num).toDouble(), acc: (r['acc'] as num?)?.toInt());
    } catch (_) {
      return null;
    }
  }

  // ---------------------------------------------------------------- Güvendeyim online

  Future<void> refreshPoll(String accountId) async {
    final a = of(accountId);
    final (ok, r, _) = await request(accountId, 'safety.active', {});
    if (!ok) return;
    a.poll = (r['poll'] as Map?)?.cast<String, dynamic>();
    a.mine = (r['mine'] as Map?)?.cast<String, dynamic>();
    a.canStart = r['can_start'] == true;
    await _saveAccount(a);
    notifyListeners();
  }

  /// `safety.poll` and `safety.answer` events.
  void onSafetyEvent(String accountId, String ev, Map<String, dynamic> d) {
    final a = of(accountId);
    if (ev == 'safety.poll') {
      final p = (d['poll'] as Map?)?.cast<String, dynamic>();
      if (p == null) return;
      if (p['active'] == true) {
        if ((a.poll?['id']) != p['id']) a.mine = null;
        a.poll = p;
      } else if (a.poll?['id'] == p['id']) {
        a.poll = p;
      }
    } else if (ev == 'safety.answer' && a.poll != null && d['poll'] == a.poll!['id']) {
      a.poll = {...a.poll!, 'counts': d['counts']};
      final ans = (d['answer'] as Map?)?.cast<String, dynamic>();
      if (ans != null && (ans['user'] as String? ?? '').toLowerCase() == a.myName.toLowerCase()) a.mine = {...?a.mine, ...ans};
    }
    unawaited(_saveAccount(a));
    notifyListeners();
  }

  /// The account is removed from the app: its identity, key and saved state go.
  Future<void> forget(String accountId) async {
    final a = accounts.remove(accountId);
    if (a?.srv != null) _op('forget', {'srv': a!.srv});
    await setSecret(accountId, 'nearby', null);
    if (supported) {
      try {
        plat.deleteFile(await _path('nearby-$accountId.json'));
      } catch (_) {}
    }
    notifyListeners();
  }

  /// Deletes what this device carries for others (with `all`, my own too).
  void clear({bool all = false}) {
    _op('clear', {'all': all});
    for (final a in accounts.values) {
      refresh(a.accountId);
    }
    refreshStats();
    notifyListeners();
  }
}
