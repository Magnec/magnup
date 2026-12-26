// A small shop's support centre, made up: for the screenshots (support_screens_test.dart) and
// the screen sweep (ui_sweep_test.dart).

import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/core/support_model.dart';

int minutesAgo(int n) => DateTime(2026, 12, 25, 14, 30).subtract(Duration(minutes: n)).millisecondsSinceEpoch;

Map<String, dynamic> _conv(int id, String name, String last, {String? assignee, int ago = 5, int unread = 0, String priority = 'none', List<String> labels = const [], String lastKind = 'in', String status = 'open', int inbox = 1, int? dueIn, Map<String, dynamic> more = const {}}) => {
      if (dueIn != null) 'sla': {'first_due': DateTime.now().millisecondsSinceEpoch + dueIn * 60000, 'breached': dueIn < 0 ? 1 : 0},
      'id': id, 'inbox': inbox, 'contact': {'id': id * 10, 'name': name, 'email': '${name.split(' ').first.toLowerCase()}@example.com', 'phone': '+90 555 111 22 ${30 + id}'},
      'status': status, 'priority': priority, 'assignee': assignee, 'team': null, 'subject': '', 'snooze_until': null,
      'created': minutesAgo(ago + 60), 'updated': minutesAgo(ago), 'last_incoming': minutesAgo(ago), 'labels': labels, 'unread': unread,
      'last': {'kind': lastKind, 'text': last, 'created': minutesAgo(ago)}, ...more,
    };

(AppState, AccountSession) supportFixture() {
  final app = AppState()..soundEnabled = false;
  final s = AccountSession(AccountInfo(id: 'a', name: 'Dükkan', autoconnect: false, settings: ServerSettings(host: 'a.example', nick: 'deniz'), magnup: MagnupSettings(server: 'https://chat.dukkan.com', username: 'deniz')))
    ..nick = 'deniz'
    ..state = ConnState.connected
    ..serverInfo = {'features': ['support']};
  app.sessions['a'] = s;
  s.buffer('#depo');
  s.buffer('#genel');
  final sp = s.support
    ..articles = [for (final a in _articles()) SupportArticle.fromJson(a)]
    ..workspaces = [SupportWs(7, 'Dükkan Destek', 'owner', {
      'timezone': 'Europe/Istanbul',
      'hours': {
        'days': {for (final d in ['mon', 'tue', 'wed', 'thu', 'fri']) d: [['09:00', '18:00']], 'sat': [['10:00', '14:00']], 'sun': []},
        'holidays': ['2027-01-01', '2027-04-23'],
        'auto_reply': 'Şu an mesai dışındayız; hafta içi 09.00–18.00 arasında dönüş yapacağız.',
      },
      'sla': {'enabled': true, 'business_hours': true, 'default': {'first': 60, 'next': 120, 'resolve': 1440}, 'urgent': {'first': 15}},
      'csat': {'enabled': true, 'message': ''},
      'keep_days': 730,
      'fields': [
        {'key': 'uyelik', 'label': 'Üyelik no', 'for': 'contact', 'type': 'text'},
        {'key': 'sehir', 'label': 'Şehir', 'for': 'contact', 'type': 'list', 'options': ['İstanbul', 'Ankara', 'İzmir']},
        {'key': 'siparis', 'label': 'Sipariş no', 'for': 'conversation', 'type': 'number'},
        {'key': 'teslim', 'label': 'Teslim tarihi', 'for': 'conversation', 'type': 'date'},
      ],
    }, true)]
    ..wsId = 7
    ..filter = SupportFilter.all
    ..members = [SupportMember('deniz', 'Deniz Yılmaz', 'owner', 'online'), SupportMember('ece', 'Ece Kaya', 'agent', 'online')]
    ..canned = [SupportCanned(1, 'kargo', 'Siparişiniz kargoya verildi, takip numarası SMS ile gelecek.'), SupportCanned(2, 'iade', 'İade talebinizi aldık.')]
    ..inboxes = [
      SupportInbox.fromJson({'id': 1, 'kind': 'whatsapp', 'name': 'WhatsApp', 'enabled': true, 'has_secrets': true, 'config': {'phone_number_id': '1', 'hook_key': 'HkHkHkHkHkHkHkHkHkHkHkHk', 'verify_token': 'x'}, 'status': {'ok': true, 'info': {'bot_username': '+90 850 555 00 00'}},
        'templates': [{'name': 'siparis_durumu', 'language': 'tr', 'body': 'Merhaba {{1}}, {{2}} numaralı siparişiniz yola çıktı.', 'params': 2}]}),
      SupportInbox.fromJson({'id': 2, 'kind': 'telegram', 'name': 'Telegram', 'enabled': true, 'has_secrets': true, 'config': {}, 'status': {'ok': true, 'info': {'bot_username': 'dukkan_bot'}}}),
      SupportInbox.fromJson({'id': 3, 'kind': 'widget', 'name': 'Web sitesi', 'enabled': true, 'has_secrets': false, 'config': {'key': 'AbCdEfGhIjKlMnOpQrStUvWx', 'origins': ['https://dukkan.com'], 'calls': true}, 'status': {}}),
      SupportInbox.fromJson({'id': 4, 'kind': 'email', 'name': 'destek@dukkan.com', 'enabled': true, 'has_secrets': true, 'config': {'address': 'destek@dukkan.com'}, 'status': {'ok': false, 'error': 'IMAP login: authentication failed'}}),
    ]
    ..convs = [
      SupportConv.fromJson(_conv(1, 'Ayşe Demir', 'Merhaba, 1042 numaralı siparişim hâlâ gelmedi, ne zaman gelir?', assignee: 'deniz', ago: 2, unread: 2, priority: 'urgent', labels: ['kargo', 'öncelikli'], dueIn: 25, more: {'attrs': {'siparis': 1042, 'teslim': '2026-12-28'}})),
      SupportConv.fromJson({..._conv(2, 'Mehmet Öz', 'Teşekkürler, sorun çözüldü', ago: 14, lastKind: 'out', inbox: 2), 'csat': 5}),
      SupportConv.fromJson(_conv(3, 'Selin Arslan', 'İade için ne yapmam gerekiyor?', ago: 38, unread: 1, assignee: 'ece', labels: ['iade'], inbox: 3)),
      SupportConv.fromJson(_conv(4, 'Can Yıldız', 'Faturamı e-posta ile alabilir miyim?', ago: 95, inbox: 4, dueIn: -12)),
      SupportConv.fromJson(_conv(5, 'Zeynep Kılıç', 'Beden değişimi yapabiliyor musunuz?', ago: 240, priority: 'high', inbox: 3)),
      SupportConv.fromJson({..._conv(6, 'Elif Kaya', 'Teşekkürler!', ago: 300, inbox: 3), 'bot': 'on'}),
    ]
    ..teams = [SupportTeam(3, 'İade', ['deniz', 'ece']), SupportTeam(4, 'Fatura', ['ece'])]
    ..rules = [
      SupportRule.fromJson({'id': 1, 'name': 'İadeler iade ekibine', 'enabled': true, 'trigger': 'conv.created', 'match': 'all', 'stop': true, 'runs': 128, 'last_run': minutesAgo(3),
        'conditions': [{'field': 'text', 'op': 'contains', 'value': ['iade', 'geri gönder']}, {'field': 'channel', 'op': 'in', 'value': ['whatsapp']}],
        'actions': [{'type': 'team', 'team': 3}, {'type': 'label_add', 'labels': ['iade']}, {'type': 'assign', 'auto': true, 'max': 8}, {'type': 'reply', 'canned': 2}]}),
      SupportRule.fromJson({'id': 2, 'name': 'Acil sözcükler', 'enabled': true, 'trigger': 'msg.in', 'match': 'any', 'stop': false, 'runs': 9, 'last_run': minutesAgo(40),
        'conditions': [{'field': 'text', 'op': 'matches', 'value': r'\b(acil|hemen)\b'}], 'actions': [{'type': 'priority', 'priority': 'urgent'}]}),
      SupportRule.fromJson({'id': 3, 'name': 'Mesai dışı not', 'enabled': false, 'trigger': 'msg.in', 'match': 'all', 'stop': false, 'runs': 0,
        'conditions': [{'field': 'hours', 'op': 'is', 'value': 'closed'}], 'actions': [{'type': 'note', 'text': 'Sabah ilk iş bakılacak.'}]}),
    ]
    ..openConv = 1
    ..views = [{'name': 'Acil iadeler', 'filter': 'all', 'status': 'open', 'label': 'iade', 'priority': 'urgent', 'mentioned': false}, {'name': 'Web sitesi', 'filter': 'all', 'status': 'open', 'inbox': 3, 'mentioned': false}]
    ..macros = [
      SupportMacro.fromJson({'id': 1, 'name': 'Kargoya verildi, kapat', 'actions': [{'type': 'reply', 'canned': 1}, {'type': 'label_add', 'labels': ['kargo']}, {'type': 'status', 'status': 'resolved'}]}),
      SupportMacro.fromJson({'id': 2, 'name': 'İadeyi üstlen', 'actions': [{'type': 'assign', 'me': true}, {'type': 'team', 'team': 3}, {'type': 'text', 'text': 'İade talebinizi aldım.'}]}),
    ]
    ..typing[1] = SupportTyping(null, false, 0);
  sp.contacts[10] = SupportContact.fromJson({
    'id': 10, 'name': 'Ayşe Demir', 'email': 'ayşe@example.com', 'phone': '+90 555 111 22 31', 'lang': 'tr', 'attrs': {'uyelik': 'A-1042', 'sehir': 'İzmir'}, 'blocked': false, 'verified': true, 'updated': minutesAgo(2),
    'identities': [{'inbox': 1}, {'inbox': 3}],
    'history': [_conv(1, 'Ayşe Demir', 'Merhaba, 1042 numaralı siparişim hâlâ gelmedi, ne zaman gelir?'), {..._conv(61, 'Ayşe Demir', 'Fatura adresimi değiştirebilir miyim?', ago: 40000, status: 'resolved', inbox: 3), 'csat': 5}, _conv(48, 'Ayşe Demir', 'Teşekkürler, beden oldu', ago: 90000, status: 'resolved')],
  });
  sp.messages[1] = [
    SupportMsg.fromJson({'id': 1, 'conversation': 1, 'kind': 'in', 'text': 'Merhaba, 1042 numaralı siparişimi 5 gün önce verdim.', 'created': minutesAgo(20)}),
    SupportMsg.fromJson({'id': 6, 'conversation': 1, 'kind': 'out', 'auto': true, 'text': 'Şu an mesai dışındayız; hafta içi 09.00–18.00 arasında dönüş yapacağız.', 'delivery': 'delivered', 'created': minutesAgo(19)}),
    SupportMsg.fromJson({'id': 2, 'conversation': 1, 'kind': 'system', 'author': 'ece', 'text': '{"event":"assigned","user":"deniz","by":"ece"}', 'created': minutesAgo(18)}),
    SupportMsg.fromJson({'id': 7, 'conversation': 1, 'kind': 'out', 'auto': true, 'bot': true, 'text': 'Siparişler 1–3 iş günü içinde ulaşır.', 'delivery': 'delivered', 'created': minutesAgo(19)}),
    SupportMsg.fromJson({'id': 8, 'conversation': 1, 'kind': 'system', 'text': '{"event":"bot_handoff","why":"unsure","by":null}', 'created': minutesAgo(18)}),
    SupportMsg.fromJson({'id': 3, 'conversation': 1, 'kind': 'note', 'author': 'deniz', 'text': 'Depoya sordum, bugün kargoya verilecekmiş.', 'created': minutesAgo(10)}),
    SupportMsg.fromJson({'id': 9, 'conversation': 1, 'kind': 'note', 'author': 'deniz', 'text': '1042 numaralı paket çıktı mı?', 'created': minutesAgo(10), 'ask': {'channel': '#depo', 'chat': 90, 'root': 90, 'answer': false, 'gone': false, 'files_left': 0}}),
    SupportMsg.fromJson({'id': 10, 'conversation': 1, 'kind': 'note', 'author': 'ali', 'text': 'Paketlendi, 16.00 kargosuna yetişiyor.', 'created': minutesAgo(9), 'ask': {'channel': '#depo', 'chat': 91, 'root': 90, 'answer': true, 'gone': false, 'files_left': 0}}),
    SupportMsg.fromJson({'id': 4, 'conversation': 1, 'kind': 'out', 'author': 'deniz', 'text': 'Merhaba Ayşe Hanım, siparişiniz bugün kargoya verilecek. Takip numarası SMS ile gelecek.', 'delivery': 'read', 'created': minutesAgo(8), 'files': [{'id': 'f1', 'name': 'kargo-fisi-1042.pdf', 'mime': 'application/pdf', 'size': 184320, 'url': '/support/files/f1/kargo-fisi-1042.pdf?e=1&s=x'}]}),
    SupportMsg.fromJson({'id': 5, 'conversation': 1, 'kind': 'in', 'text': 'Merhaba, 1042 numaralı siparişim hâlâ gelmedi, ne zaman gelir?', 'created': minutesAgo(2)}),
  ];
  return (app, s);
}

Map<String, dynamic> supportReportFixture() {
  // Thirty days of a small shop, deterministic.
  final days = [
    for (var i = 0; i < 30; i++)
      {'day': DateTime.utc(2026, 11, 26 + i).toIso8601String().substring(0, 10), 'created': [12, 15, 9, 4, 3, 14, 18, 16, 13, 11, 5, 2, 17, 21, 19, 15, 12, 6, 4, 16, 20, 18, 14, 13, 5, 3, 19, 22, 17, 9][i], 'resolved': [10, 14, 10, 5, 2, 12, 17, 15, 14, 10, 6, 3, 15, 20, 18, 16, 11, 7, 4, 14, 19, 18, 13, 12, 6, 3, 17, 20, 16, 8][i]}
  ];
  final heat = [
    for (var d = 0; d < 7; d++) [for (var h = 0; h < 24; h++) h < 8 || h > 22 ? (h == 23 ? 2 : 0) : ((d < 5 ? 10 : 4) * (h >= 10 && h <= 12 ? 3 : (h >= 14 && h <= 17 ? 2 : 1)) + (d * 3 + h) % 5)]
  ];
  return {
    'range': {'timezone': 'Europe/Istanbul'},
    'summary': {
      'conversations': 382, 'resolved': 365, 'open_now': 14,
      'first_reply': {'count': 371, 'median': 444000, 'avg': 1260000},
      'resolution': {'count': 365, 'median': 9900000, 'avg': 21600000},
      'csat': {'answered': 168, 'avg': 4.52},
      'sla': {'first': {'tracked': 371, 'met': 347}, 'resolve': {'tracked': 365, 'met': 351}},
      'csat_sent': 241, 'csat_distribution': [5, 4, 9, 34, 116],
    },
    'daily': days,
    'heatmap': heat,
    'agents': [
      {'user': 'deniz', 'conversations': 201, 'resolved': 198, 'first_reply': {'count': 199, 'median': 312000}, 'resolution': {'count': 198, 'median': 7800000}, 'csat': {'answered': 96, 'avg': 4.71}},
      {'user': 'ece', 'conversations': 164, 'resolved': 160, 'first_reply': {'count': 160, 'median': 588000}, 'resolution': {'count': 160, 'median': 12300000}, 'csat': {'answered': 72, 'avg': 4.27}},
      {'user': null, 'conversations': 17, 'resolved': 7, 'first_reply': {'count': 12, 'median': 2400000}, 'resolution': {'count': 7, 'median': 86400000}, 'csat': {'answered': 0, 'avg': null}},
    ],
    'teams': [
      {'team': 3, 'name': 'İade', 'conversations': 96, 'resolved': 91, 'first_reply': {'count': 95, 'median': 402000}, 'resolution': {'count': 91, 'median': 15000000}, 'csat': {'answered': 41, 'avg': 4.1}},
      {'team': null, 'name': null, 'conversations': 286, 'resolved': 274, 'first_reply': {'count': 276, 'median': 450000}, 'resolution': {'count': 274, 'median': 9000000}, 'csat': {'answered': 127, 'avg': 4.65}},
    ],
    'inboxes': [
      {'inbox': 1, 'name': 'WhatsApp', 'kind': 'whatsapp', 'conversations': 214, 'resolved': 208, 'first_reply': {'count': 210, 'median': 360000}, 'resolution': {'count': 208, 'median': 8400000}, 'csat': {'answered': 104, 'avg': 4.6}},
      {'inbox': 3, 'name': 'Web sitesi', 'kind': 'widget', 'conversations': 98, 'resolved': 95, 'first_reply': {'count': 96, 'median': 240000}, 'resolution': {'count': 95, 'median': 5400000}, 'csat': {'answered': 51, 'avg': 4.49}},
      {'inbox': 4, 'name': 'destek@dukkan.com', 'kind': 'email', 'conversations': 70, 'resolved': 62, 'first_reply': {'count': 65, 'median': 3600000}, 'resolution': {'count': 62, 'median': 64800000}, 'csat': {'answered': 13, 'avg': 4.0}},
    ],
    'labels': [{'label': 'kargo', 'conversations': 121}, {'label': 'iade', 'conversations': 96}, {'label': 'fatura', 'conversations': 44}, {'label': 'beden', 'conversations': 31}],
  };
}

List<Map<String, dynamic>> _articles() => [
      {'id': 1, 'title': 'Kargo ne zaman gelir?', 'text': 'Siparişler aynı gün hazırlanır, 1–3 iş günü içinde ulaşır.\nTakip numarası SMS ile gelir.', 'enabled': true, 'updated': minutesAgo(900)},
      {'id': 2, 'title': 'İade ve değişim koşulları', 'text': '14 gün içinde, kullanılmamış ve etiketi üzerinde ürünler ücretsiz iade edilir.', 'enabled': true, 'updated': minutesAgo(5000)},
      {'id': 3, 'title': 'Yılbaşı kampanyası', 'text': '31 Aralık gününe kadar kargo ücretsiz.', 'enabled': false, 'updated': minutesAgo(20000)},
    ];

Map<String, dynamic> _ai() => {
      'url': 'https://api.openai.com/v1', 'model': 'ornek-model', 'has_key': true, 'enabled': true, 'mask': true, 'monthly': 2000, 'allowed': true,
      'bot': {'enabled': true, 'inboxes': [1, 3], 'handoff': ''}, 'usage': {'calls': 412}, 'last_error': null,
    };

List<Map<String, dynamic>> _hooks() => [
  {'id': 1, 'url': 'https://crm.dukkan.com/kancalar/magnup-destek', 'events': ['conversation.created', 'message.created', 'conversation.status'], 'enabled': true, 'last_at': minutesAgo(3), 'last_status': 200},
  {'id': 2, 'url': 'https://otomasyon.example.com/hook/8f3a', 'events': ['csat.answered'], 'enabled': true, 'last_at': minutesAgo(25), 'last_status': 500, 'last_error': 'status', 'waiting': 4},
  {'id': 3, 'url': 'https://eski.dukkan.com/x', 'events': ['message.created'], 'enabled': false, 'disabled': 'failing', 'last_at': minutesAgo(4000), 'last_error': 'connect'},
];

List<Map<String, dynamic>> _keys() => [
  {'id': 1, 'name': 'CRM', 'access': 'write', 'hint': 'x7Qa', 'user': 'deniz', 'expires': minutesAgo(-400000), 'last_used': minutesAgo(2)},
  {'id': 2, 'name': 'Haftalık rapor', 'access': 'read', 'hint': 'k0Pz', 'user': 'ece'},
  {'id': 3, 'name': 'Eski mağaza', 'access': 'read', 'hint': '9mWd', 'user': 'deniz', 'expires': minutesAgo(9000), 'last_used': minutesAgo(9100)},
];

/// The same shop on its Support page, answering what the manage page asks the server.
AppState supportAt({int? conv}) {
  final (app, s) = supportFixture();
  s.support.openConv = conv;
  final rules = [
    for (final r in s.support.rules!)
      {'id': r.id, 'name': r.name, 'enabled': r.enabled, 'trigger': r.trigger, 'match': r.any ? 'any' : 'all', 'conditions': r.conditions, 'actions': r.actions, 'stop': r.stop, 'runs': r.runs, 'last_run': r.lastRun}
  ];
  app.debugCore = (cmd) {
    if (cmd['cmd'] == 'magnup_request') {
      final r = switch (cmd['m']) {
        'support.report' => supportReportFixture(),
        'support.rule.list' => {'rules': rules},
        'support.webhook.list' => {'webhooks': _hooks()},
        'support.key.list' => {'keys': _keys()},
        'support.ai.get' => _ai(),
        'support.article.list' => {'articles': _articles()},
        _ => <String, dynamic>{},
      };
      Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, cmd['req'] as int, r));
    }
    return {'ok': true};
  };
  app.selectedAccount = 'a';
  app.selectedBuffer = '~support';
  return app;
}
