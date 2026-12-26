// Bridges on Magnup servers (5.0 K7, karar 0062, PROTOCOL §42): loading what is connected,
// reading and writing its chats, and the `bridge.*` events. The data lives in
// `AccountSession.bridges` (bridge_model.dart).

part of 'app_state.dart';

extension MagnupBridges on AppState {
  bool bridgesAvailable(AccountSession s) => s.isMagnup && (s.serverInfo?['features'] is List && (s.serverInfo!['features'] as List).contains('bridges'));

  /// After `ready`, and when the page is refreshed. The open chat is asked for again: what was
  /// said while the connection was down is not in any event.
  Future<void> bridgeLoad(AccountSession s) async {
    if (!bridgesAvailable(s)) return;
    final r = await mreq(s.info.id, 'bridge.list');
    if (!r.ok) return;
    s.bridges.setList(r.r);
    changed();
    await _bridgeRooms(s);
    s.bridges.messages.removeWhere((id, _) => id != s.bridges.openRoom);
    if (s.bridges.openRoom != null) await bridgeOpen(s, s.bridges.openRoom);
  }

  Future<void> _bridgeRooms(AccountSession s) async {
    final r = await mreq(s.info.id, 'bridge.rooms');
    if (!r.ok) return;
    s.bridges.setRooms(r.r['rooms']);
    changed();
  }

  Future<void> bridgeOpen(AccountSession s, int? room) async {
    final b = s.bridges;
    b.openRoom = room;
    changed();
    if (room == null) return;
    final r = await mreq(s.info.id, 'bridge.messages', {'room': room});
    if (r.ok) {
      b.messages[room] = [for (final m in supportMaps(r.r['messages'])) BridgeMsg.fromJson(m)];
      b.more[room] = r.r['more'] == true;
    }
    if (b.openRoom != room) return;
    changed();
    unawaited(bridgeRead(s, room));
  }

  Future<void> bridgeOlder(AccountSession s, int room) async {
    final list = s.bridges.messages[room];
    if (list == null || list.isEmpty || s.bridges.more[room] != true) return;
    final r = await mreq(s.info.id, 'bridge.messages', {'room': room, 'before': [list.first.ts, list.first.id]});
    if (!r.ok) return;
    s.bridges.messages[room] = [for (final m in supportMaps(r.r['messages'])) BridgeMsg.fromJson(m), ...list];
    s.bridges.more[room] = r.r['more'] == true;
    changed();
  }

  Future<void> bridgeRead(AccountSession s, int room) async {
    for (final n in notifications) {
      if (n.accountId == s.info.id && n.buffer == '~bridges' && n.msgid == 'r$room') n.read = true;
    }
    if ((s.bridges.room(room)?.unread ?? 0) == 0) return;
    await mreq(s.info.id, 'bridge.read', {'room': room});
  }

  /// The error to show, or null.
  Future<String?> bridgeSend(AccountSession s, int room, String text) async {
    final r = await mreq(s.info.id, 'bridge.send', {'room': room, 'text': text});
    if (!r.ok) return r.message;
    final j = supportMap(r.r['message']);
    if (j != null) s.bridges.putMessage(BridgeMsg.fromJson(j));
    changed();
    return null;
  }

  /// Any other call: (what the server answered, or the error to show).
  Future<(Map<String, dynamic>?, String?)> bridgeCall(AccountSession s, String method, [Map<String, dynamic> params = const {}]) async {
    final r = await mreq(s.info.id, method, params);
    if (!r.ok) return (null, r.message);
    if (r.r['bots'] is List) s.bridges.apply('bridge.bots', r.r);
    if (r.r['account'] is Map) s.bridges.apply('bridge.account', r.r);
    changed();
    return (r.r, null);
  }

  /// A notification was clicked (`r<room>`).
  void bridgeShow(AccountSession s, String? msgid) {
    select(s.info.id, '~bridges');
    final room = int.tryParse((msgid ?? '').replaceFirst('r', ''));
    if (room != null) unawaited(bridgeOpen(s, room));
  }

  void _bridgeEvent(AccountSession s, String ev, Map<String, dynamic> d) {
    final b = s.bridges;
    final did = b.apply(ev, d);
    if (did.reload) unawaited(_bridgeRooms(s));
    final m = did.notify, room = did.room;
    if (m != null && room != null) {
      final viewing = selectedAccount == s.info.id && selectedBuffer == '~bridges' && appActive && b.openRoom == room.id;
      if (viewing) {
        unawaited(bridgeRead(s, room.id));
      } else {
        _notify(s, '~bridges', room.group && m.author.isNotEmpty ? '${m.author} · ${room.name}' : room.name, m.text, msgid: 'r${room.id}');
      }
    }
    changed();
  }
}
