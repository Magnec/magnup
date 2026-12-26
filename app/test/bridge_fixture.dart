// Made-up accounts on other networks: for bridge_test.dart and the screen sweep.

import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/bridge_model.dart';
import 'package:magnup/core/models.dart';

import 'support_fixture.dart' show minutesAgo;

Map<String, dynamic> bridgeAccount(int id, String net, String name, [String state = 'on', Map<String, dynamic>? step, String? error]) => {'id': id, 'network': net, 'name': name, 'state': state, 'step': step, 'error': error, 'created': 1};

Map<String, dynamic> bridgeRoom(int id, int account, String name, {bool group = false, bool muted = false, bool locked = false, int unread = 0, int ago = 5, String last = '', String author = '', bool mine = false}) =>
    {'id': id, 'account': account, 'name': name, 'kind': group ? 'group' : 'dm', 'muted': muted, 'locked': locked, 'unread': unread, 'last_at': last.isEmpty ? null : minutesAgo(ago), 'last': last.isEmpty ? null : {'author': author, 'mine': mine, 'text': last}};

Map<String, dynamic> bridgeMsg(int id, int room, String text, {String author = 'Ali Kaya', bool mine = false, String? delivery, String? error, int ago = 5, bool edited = false, bool deleted = false}) =>
    {'id': id, 'room': room, 'author': mine ? '' : author, 'mine': mine, 'text': text, 'delivery': delivery, 'error': error, 'ts': minutesAgo(ago), 'edited': edited, 'deleted': deleted};

Map<String, dynamic> bridgeList({List<Map<String, dynamic>>? accounts, List<Map<String, dynamic>>? bots}) => {
      'networks': {'accounts': ['telegram', 'whatsapp', 'matrix', 'slack'], 'bots': ['slack', 'discord']},
      'accounts': accounts ??
          [
            bridgeAccount(1, 'telegram', 'Deniz Yılmaz (@denizy)'),
            bridgeAccount(2, 'whatsapp', '+90 555 111 22 33', 'signed_out', null, '@removed'),
            bridgeAccount(3, 'matrix', '@deniz:matrix.org'),
          ],
      'bots': bots ??
          [
            {'id': 5, 'network': 'discord', 'name': 'Köprü', 'state': 'on', 'error': '@webhooks', 'url': 'https://discord.com/oauth2/authorize?client_id=1', 'channels': [{'id': '10', 'name': '#genel', 'group': 'Oyun Sunucusu'}, {'id': '11', 'name': '#çok-uzun-adlı-bir-duyuru-kanalı', 'group': 'Oyun Sunucusu'}],
              'links': [{'id': 1, 'channel': '#oyun', 'external': '10', 'name': 'Oyun Sunucusu · #genel'}]},
            {'id': 6, 'network': 'slack', 'name': '', 'state': 'connecting', 'error': null, 'url': null, 'channels': [], 'links': []},
          ],
    };

final _rooms = [
  bridgeRoom(1, 1, 'Ali Kaya', unread: 2, ago: 2, last: 'Akşam geliyor musun?', author: 'Ali Kaya'),
  bridgeRoom(2, 1, 'Aile', group: true, muted: true, unread: 14, ago: 9, last: 'Fotoğrafları attım', author: 'Annem'),
  bridgeRoom(3, 3, 'Uzun adlı bir çalışma grubunun genel konuşma odası', group: true, ago: 60, last: 'Tamamdır, yarın bakarım', mine: true),
  bridgeRoom(4, 2, 'Selin Arslan', ago: 200, last: '📎 fatura.pdf', author: 'Selin Arslan'),
  bridgeRoom(5, 3, 'Şifreli oda', locked: true, last: ''),
];

final _messages = [
  bridgeMsg(1, 1, 'Selam! Hafta sonu için plan yaptık mı?', ago: 60),
  bridgeMsg(2, 1, 'Henüz değil, akşam konuşalım.', mine: true, delivery: 'sent', ago: 50),
  bridgeMsg(3, 1, '', deleted: true, ago: 40),
  bridgeMsg(4, 1, 'Ben 19.00 gibi oradayım', mine: true, delivery: 'failed', error: 'Telegram: FLOOD_WAIT (30)', ago: 12),
  bridgeMsg(5, 1, 'Ben 19.00 gibi oradayım', mine: true, delivery: 'queued', ago: 11),
  bridgeMsg(6, 1, 'Süper', ago: 4, edited: true),
  bridgeMsg(7, 1, 'Akşam geliyor musun?', ago: 2),
];

/// The Bridges page of a made-up server; `sent` collects what the app asks for.
AppState bridgesAt({int? room, List<Map<String, dynamic>>? accounts, List<Map<String, dynamic>>? bots, List<Map<String, dynamic>>? sent, Map<String, dynamic>? Function(String m, Map<String, dynamic> p)? answer}) {
  final app = AppState()..soundEnabled = false;
  final s = AccountSession(AccountInfo(id: 'a', name: 'Ev', autoconnect: false, settings: ServerSettings(host: 'a.example', nick: 'deniz'), magnup: MagnupSettings(server: 'https://chat.example.com', username: 'deniz')))
    ..nick = 'deniz'
    ..state = ConnState.connected
    ..serverInfo = {'features': ['bridges']};
  app.sessions['a'] = s;
  s.bridges
    ..setList(bridgeList(accounts: accounts, bots: bots))
    ..setRooms(accounts != null && accounts.isEmpty ? [] : _rooms)
    ..openRoom = room;
  app.debugCore = (cmd) {
    if (cmd['cmd'] == 'magnup_request') {
      final m = cmd['m'] as String;
      final p = (cmd['p'] as Map?)?.cast<String, dynamic>() ?? const <String, dynamic>{};
      sent?.add({'m': m, ...p});
      final r = answer?.call(m, p) ??
          switch (m) {
            'bridge.list' => bridgeList(accounts: accounts, bots: bots),
            'bridge.rooms' => {'rooms': _rooms},
            'bridge.messages' => {'messages': p['room'] == 1 ? _messages : [], 'more': false},
            'bridge.links' => {'links': [{'id': 1, 'network': 'discord', 'name': 'Oyun Sunucusu · #genel', 'by': 'ece', 'mine': false}]},
            _ => <String, dynamic>{},
          };
      Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, cmd['req'] as int, r));
    }
    return {'ok': true};
  };
  app.selectedAccount = 'a';
  app.selectedBuffer = '~bridges';
  if (room != null) s.bridges.messages[room] = [for (final m in room == 1 ? _messages : const <Map<String, dynamic>>[]) _msg(m)];
  return app;
}

BridgeMsg _msg(Map<String, dynamic> m) => BridgeMsg.fromJson(m);
