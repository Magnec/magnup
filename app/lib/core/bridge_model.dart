// Bridges to other networks (5.0 K7, karar 0062, docs/KOPRULER.md, PROTOCOL §42): what one
// account knows of its connected accounts, their chats and its linked channels, and how
// `bridge.*` events change it. Pure data: `magnup_bridges.dart` fills it, `bridges_ui.dart`
// shows it.

import 'support_model.dart' show supportMap, supportMaps;

int _i(Object? v) => v is num ? v.toInt() : 0;
int? _oi(Object? v) => v is num ? v.toInt() : null;
String _s(Object? v) => v is String ? v : '';
String? _os(Object? v) => v is String && v.isNotEmpty ? v : null;

/// What the network asks for while an account is being connected.
class BridgeStep {
  BridgeStep.fromJson(Map<String, dynamic> j)
      : kind = _s(j['kind']),
        hint = _os(j['hint']),
        qr = _os(j['qr']),
        wrong = j['wrong'] == true;

  /// code, password or qr.
  final String kind;
  final String? hint, qr;

  /// The last answer was not right.
  final bool wrong;
}

class BridgeAccount {
  BridgeAccount.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        network = _s(j['network']),
        name = _s(j['name']),
        state = _s(j['state']),
        error = _os(j['error']),
        step = supportMap(j['step']) == null ? null : BridgeStep.fromJson(supportMap(j['step'])!);
  final int id;
  final String network, name;

  /// connecting, login (a [step] waits), on, error, signed_out.
  final String state;
  final String? error;
  final BridgeStep? step;
  bool get on => state == 'on';
}

class BridgeRoom {
  BridgeRoom.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        account = _i(j['account']),
        name = _s(j['name']),
        group = j['kind'] == 'group',
        muted = j['muted'] == true,
        locked = j['locked'] == true,
        unread = _i(j['unread']),
        lastAt = _oi(j['last_at']),
        lastText = _s(supportMap(j['last'])?['text']),
        lastMine = supportMap(j['last'])?['mine'] == true,
        lastAuthor = _s(supportMap(j['last'])?['author']);
  final int id, account, unread;
  final String name, lastText, lastAuthor;
  final bool group, muted, lastMine;

  /// Encrypted on its own network: seen, not bridged.
  final bool locked;
  final int? lastAt;
}

class BridgeMsg {
  BridgeMsg.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        room = _i(j['room']),
        author = _s(j['author']),
        mine = j['mine'] == true,
        text = _s(j['text']),
        delivery = _os(j['delivery']),
        error = _os(j['error']),
        ts = _i(j['ts']),
        edited = j['edited'] == true,
        deleted = j['deleted'] == true;
  final int id, room, ts;
  final String author, text;
  final bool mine, edited, deleted;

  /// queued, sending, sent or failed (mine only).
  final String? delivery, error;
}

class BridgeLink {
  BridgeLink.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        channel = _s(j['channel']),
        name = _s(j['name']);
  final int id;
  final String channel, name;
}

class BridgeBot {
  BridgeBot.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        network = _s(j['network']),
        name = _s(j['name']),
        state = _s(j['state']),
        error = _os(j['error']),
        url = _os(j['url'])?.startsWith('https://') == true ? _os(j['url']) : null,
        links = [for (final l in supportMaps(j['links'])) BridgeLink.fromJson(l)],
        channels = [
          for (final c in supportMaps(j['channels']))
            (_s(c['id']), _os(c['group']) == null ? _s(c['name']) : '${c['group']} · ${_s(c['name'])}')
        ];
  final int id;
  final String network, name, state;
  final String? error;

  /// Where the bot is put into a server (Discord).
  final String? url;
  final List<BridgeLink> links;

  /// The channels it sees there: (id, name).
  final List<(String, String)> channels;
}

class BridgeData {
  /// What the server allows.
  List<String> accountNetworks = [], botNetworks = [];
  List<BridgeAccount> accounts = [];
  List<BridgeBot> bots = [];
  List<BridgeRoom> rooms = [];
  bool loaded = false;

  int? openRoom;
  final Map<int, List<BridgeMsg>> messages = {};
  final Map<int, bool> more = {};

  /// What was being written, by room.
  final Map<int, String> drafts = {};

  /// Only this account's rooms in the list (null: all).
  int? only;

  BridgeRoom? room(int id) => rooms.where((r) => r.id == id).firstOrNull;
  BridgeAccount? account(int id) => accounts.where((a) => a.id == id).firstOrNull;

  /// Unread messages of rooms that are not muted.
  int get unread => rooms.fold(0, (n, r) => n + (r.muted ? 0 : r.unread));

  void setList(Map<String, dynamic> j) {
    final n = supportMap(j['networks']) ?? const <String, dynamic>{};
    List<String> names(Object? v) => [for (final x in v is List ? v : const []) if (x is String) x];
    accountNetworks = names(n['accounts']);
    botNetworks = names(n['bots']);
    accounts = [for (final a in supportMaps(j['accounts'])) BridgeAccount.fromJson(a)];
    bots = [for (final b in supportMaps(j['bots'])) BridgeBot.fromJson(b)];
    if (only != null && account(only!) == null) only = null;
    loaded = true;
  }

  void setRooms(Object? v) {
    rooms = [for (final r in supportMaps(v)) BridgeRoom.fromJson(r)];
    if (openRoom != null && room(openRoom!) == null) openRoom = null;
  }

  void _putRoom(BridgeRoom r) {
    rooms.removeWhere((x) => x.id == r.id);
    rooms.add(r);
    // As the server sorts them: the latest first, silent ones last.
    rooms.sort((a, b) => a.lastAt == b.lastAt ? a.id.compareTo(b.id) : (b.lastAt ?? -1).compareTo(a.lastAt ?? -1));
  }

  void putMessage(BridgeMsg m) {
    final list = messages[m.room];
    if (list == null) return;
    final i = list.indexWhere((x) => x.id == m.id);
    if (i >= 0) {
      list[i] = m;
      return;
    }
    // Usually the newest; one that was late goes where it belongs.
    var at = list.length;
    while (at > 0 && (list[at - 1].ts > m.ts || list[at - 1].ts == m.ts && list[at - 1].id > m.id)) {
      at--;
    }
    list.insert(at, m);
  }

  /// Takes in an event. `reload`: the rooms are to be asked for again; `notify`: a message
  /// that is to be told of.
  ({bool reload, BridgeMsg? notify, BridgeRoom? room}) apply(String ev, Map<String, dynamic> d) {
    const nothing = (reload: false, notify: null, room: null);
    switch (ev) {
      case 'bridge.account':
        final j = supportMap(d['account']);
        if (j == null) break;
        final a = BridgeAccount.fromJson(j);
        final i = accounts.indexWhere((x) => x.id == a.id);
        i < 0 ? accounts.add(a) : accounts[i] = a;
      case 'bridge.account.removed':
        final id = _i(d['account']);
        accounts.removeWhere((a) => a.id == id);
        for (final r in rooms.where((r) => r.account == id).toList()) {
          rooms.remove(r);
          messages.remove(r.id);
          drafts.remove(r.id);
          if (openRoom == r.id) openRoom = null;
        }
        if (only == id) only = null;
      case 'bridge.bots':
        bots = [for (final b in supportMaps(d['bots'])) BridgeBot.fromJson(b)];
      case 'bridge.rooms':
        return (reload: true, notify: null, room: null);
      case 'bridge.room':
        final j = supportMap(d['room']);
        if (j != null) _putRoom(BridgeRoom.fromJson(j));
      case 'bridge.msg.gone':
        messages[_i(d['room'])]?.removeWhere((m) => m.id == _i(d['id']));
      case 'bridge.msg':
        final j = supportMap(d['message']), rj = supportMap(d['room']);
        if (j == null || rj == null) break;
        final m = BridgeMsg.fromJson(j);
        final r = BridgeRoom.fromJson(rj);
        _putRoom(r);
        putMessage(m);
        if (d['notify'] == true) return (reload: false, notify: m, room: r);
    }
    return nothing;
  }
}
