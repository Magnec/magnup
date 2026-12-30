// A made-up server that lets guests in (5.2): for guest_test.dart and the screen sweep.

import 'dart:convert';

import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';

import 'ui_sweep/harness.dart' show fakeMagnup;

const me = 'Ayşe_Yılmaz~4821';
const everything = {'write': true, 'voice': true, 'speak': true, 'video': false, 'screen': false, 'files': true, 'links': false, 'play': true, 'watch': true, 'tables': true, 'history': false};

/// What the panel's "balanced" level shows of the community (5.4), and what the server says.
const community = {...everything, 'home': true, 'shop': true, 'read': true, 'events': true, 'people': false, 'cards': false};
Map<String, dynamic> around({bool people = false}) => {
      'online': 42,
      'channels': [{'name': '#teknoloji', 'kind': 'text', 'topic': ''}, {'name': '#müzik-ve-film-önerileri', 'kind': 'forum', 'topic': ''}, {'name': '#gece-sohbeti', 'kind': 'voice', 'topic': ''}],
      'people': [if (people) for (final (i, n) in const ['kerem', 'zeynep_uzun_bir_kullanici_adi', 'derya'].indexed) {'id': 20 + i, 'username': n, 'display_name': i == 0 ? 'Kerem Uzunsoyadlıoğlu' : '', 'role': 'member', 'avatar': null, 'about': ''}],
      'events': [{'id': 1, 'title': 'Bilgi yarışması', 'starts': DateTime.now().add(const Duration(days: 1)).millisecondsSinceEpoch, 'ends': null, 'place': '#toplanti'}, {'id': 2, 'title': 'Tavla turnuvasının büyük finali ve ödül töreni', 'starts': DateTime.now().add(const Duration(days: 40)).millisecondsSinceEpoch, 'ends': null, 'place': null}],
    };

typedef Answer = Map<String, dynamic>? Function(String m, Map<String, dynamic> p);

/// Answers requests; `{'err': {...}}` is a refusal. `sent` collects what the app asks for.
void serve(AppState app, AccountSession s, {List<Map<String, dynamic>>? sent, Answer? answer}) {
  app.debugCore = (cmd) {
    if (cmd['cmd'] == 'magnup_request') {
      final m = cmd['m'] as String;
      final p = (cmd['p'] as Map?)?.cast<String, dynamic>() ?? const <String, dynamic>{};
      sent?.add({'m': m, ...p});
      final r = answer?.call(m, p) ?? const <String, dynamic>{};
      Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, cmd['req'] as int, r, err: (r['err'] as Map?)?.cast<String, dynamic>()));
    } else {
      sent?.add(cmd);
    }
    return {'ok': true};
  };
}

AccountSession _server(AppState app, {List<String> features = const ['guests', 'guest_button'], String registration = 'open'}) {
  final s = AccountSession(AccountInfo(id: 'g', name: 'Bahçe Topluluğu', autoconnect: false, settings: ServerSettings(host: 'chat.bahce.example', nick: ''), magnup: MagnupSettings(server: 'https://chat.bahce.example')))
    ..state = ConnState.connected
    ..authRequired = true
    ..network = 'Bahçe Topluluğu'
    ..serverInfo = {'name': 'Bahçe Topluluğu', 'version': '5.2.0', 'registration': registration, 'features': features};
  app.sessions['g'] = s;
  app.selectedAccount = 'g';
  app.selectedBuffer = '';
  return s;
}

/// The login screen, opened with a guest link ([key]) or without one.
AppState atTheDoor({String? key = 'anahtar', bool approve = false, String? rules, String? ended, bool waiting = false, bool table = false, List<Map<String, dynamic>>? sent, Answer? answer}) {
  final app = AppState()..soundEnabled = false;
  final s = _server(app);
  app.pendingGuest = key;
  s.guestEnded = ended;
  if (waiting) s.guestWait = 'jeton';
  serve(app, s, sent: sent, answer: (m, p) {
    final r = answer?.call(m, p);
    if (r != null) return r;
    if (m != 'auth.guest.info') return null;
    if (p['key'] == null) return {'via': 'open', 'rules': rules, 'can': everything, 'puzzle': {'salt': 'tuz', 'bits': 4}};
    return {
      'via': 'link', 'name': '', 'by': 'Kerem Uzunsoyadlıoğlu', 'approve': approve, 'rules': rules, 'can': everything, 'expires': 1798761600000, //
      'place': table ? {'kind': 'table', 'name': 'Okey'} : {'kind': 'channel', 'name': '#toplanti-ve-planlama'},
    };
  });
  return app;
}

Map<String, dynamic> table(int id, List<String?> seats, {String status = 'waiting', bool guests = true}) => {
      'id': id, 'kind': 'okey', 'name': 'Okey', 'status': status, 'seats': seats, 'min': 2, 'max': 4, 'place': '', 'host': seats.first, //
      'elo': [for (final _ in seats) null], 'spectators': 0, 'created': DateTime.now().millisecondsSinceEpoch, 'guests': guests, 'v': 1,
    };

Map<String, dynamic> channel(String name, {int perms = 0x7fffffff, String kind = 'text'}) => {
      'channel': {'name': name, 'kind': kind, 'topic': 'Haftalık toplantı', 'private': true},
      'members': [{'user': me, 'role': 'member'}],
      'perms': perms, 'unread': 0, 'last_read': 0, 'mentions': 0,
    };

/// As it comes over the wire (the maps are plain JSON ones).
Map<String, dynamic> json(Map<String, dynamic> m) => jsonDecode(jsonEncode(m)) as Map<String, dynamic>;

Map<String, dynamic> ready({String via = 'link', int? tableId, List<Map<String, dynamic>>? channels, Map<String, bool> can = everything}) => json({
      'user': {'username': me, 'display_name': 'Ayşe Yılmaz', 'role': 'member', 'guest': true},
      'server': {'name': 'Bahçe Topluluğu', 'version': '5.2.0', 'registration': 'open', 'features': ['guests', 'guest_button']},
      'channels': channels ?? [channel('#toplanti'), channel('#ses-odası', kind: 'voice')],
      'dms': [], 'presence': [], 'users': [], 'roles': [], 'categories': [], 'perms': 0x7fffffff, 'perm_list': [], 'blocks': [], 'events': [], 'stations': [], 'emoji': [], 'voice': [],
      'safety': {}, 'privacy': {'calls': 'nobody'}, 'voice_active': null,
      'guest': {'via': via, 'by': tableId == null && via == 'open' ? null : 'Kerem', 'table': tableId, 'can': can, 'expires': 1798761600000, 'since': 0},
    });

/// Inside, as a guest.
AppState inside({String via = 'link', int? tableId, List<Map<String, dynamic>>? channels, Map<String, bool> can = everything, String open = '#toplanti', List<Map<String, dynamic>> tables = const [], List<Map<String, dynamic>>? sent, Answer? answer}) {
  final app = AppState()..soundEnabled = false;
  final s = _server(app);
  serve(app, s, sent: sent, answer: (m, p) => answer?.call(m, p) ?? (m == 'game.list' ? json({'tables': tables}) : null));
  app.debugMagnupEvent(s, 'ready', ready(via: via, tableId: tableId, channels: channels, can: can));
  for (final t in tables) {
    app.debugMagnupEvent(s, 'game.table', json({'table': t}));
  }
  app.selectedBuffer = open;
  final b = s.find('#toplanti');
  if (b != null) {
    final now = DateTime.now();
    for (final (i, (who, text)) in const [('kerem', 'Hoş geldin Ayşe, birazdan başlıyoruz.'), (me, 'Teşekkürler, sesim geliyor mu?'), ('kerem', 'Geliyor 👍')].indexed) {
      b.lines.add(ChatLine(time: now.subtract(Duration(minutes: 9 - i * 6 ~/ 2)), kind: LineKind.message, from: who, isSelf: who == me, spans: [StyledSpan(text)], msgid: '${i + 1}'));
    }
  }
  return app;
}

final options = {'may': true, 'links': true, 'invites': true, 'hours': 168, 'uses': 50, 'approve': false, 'mail': true, 'can': everything};
final link = {'id': 3, 'kind': 'link', 'channel': '#genel', 'table': null, 'name': '', 'live': true, 'uses': 2, 'max_uses': 20, 'expires': 1798761600000};

/// A member's app: one guest in #genel, one at its door.
AppState hosting({List<Map<String, dynamic>>? sent, Answer? answer}) {
  final app = fakeMagnup();
  final s = app.sessions['m']!;
  s.serverInfo!['features'] = ['guests'];
  s.mayCallGuests = true;
  s.guestsWaiting = [{'id': 7, 'user': 'Can_Öz~100200', 'name': 'Can Öz', 'places': ['#genel'], 'via': 'link'}];
  s.guestsInside = [{'id': 8, 'user': me, 'name': 'Ayşe Yılmaz', 'places': ['#genel'], 'via': 'link'}];
  final b = s.find('#genel')!;
  b.members = [...b.members, const Member(nick: me, role: 'Member', prefixes: '')];
  b.lines.add(ChatLine(time: DateTime.now(), kind: LineKind.message, from: me, spans: const [StyledSpan('Merhaba, ben geldim.')], msgid: '900'));
  serve(app, s, sent: sent, answer: (m, p) => answer?.call(m, p) ?? switch (m) {
        'guest.options' => options,
        'guest.links' => {'links': [link]},
        'guest.link.create' => {'link': link, 'url': 'https://chat.bahce.example/guest#Zk3vQ9sLx7Pq2WnB8tYcRd', if (p['email'] != null) 'mailed': true},
        _ => null,
      });
  return app;
}
