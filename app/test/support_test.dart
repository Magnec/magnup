// The support centre in the app (5.0, karar 0062): how events change what the account
// knows, and the page at phone, tablet and desktop sizes in Turkish and English, with
// normal and large text — nothing overflows, a reply and a note go out as what they are.

import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/core/notification_router.dart';
import 'package:magnup/core/support_model.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/support_ui.dart';
import 'package:magnup/ui/theme.dart';

Map<String, dynamic> _conv(int id, {String? assignee, String status = 'open', int updated = 1000, int unread = 0, String name = 'Ayşe Yılmaz', Map<String, dynamic>? sla}) => {
      if (sla != null) 'sla': sla,
      'id': id,
      'inbox': 1,
      'contact': {'id': id * 10, 'name': name, 'email': 'ayse@example.com', 'phone': '+905551112233'},
      'status': status,
      'priority': id == 1 ? 'urgent' : 'none',
      'assignee': assignee,
      'team': null,
      'subject': '',
      'snooze_until': null,
      'created': updated,
      'updated': updated,
      'labels': id == 1 ? ['kargo', 'iade', 'çok uzun bir etiket adı'] : <String>[],
      'last': {'kind': 'in', 'text': 'Merhaba, siparişim hâlâ gelmedi, ne zaman gelir? Çok acil lütfen yardımcı olun', 'created': updated},
      'unread': unread,
    };

Map<String, dynamic> _msg(int id, int conv, String kind, String text, {String? author, String? delivery}) =>
    {'id': id, 'conversation': conv, 'kind': kind, 'author': author, 'text': text, 'delivery': delivery, 'created': 1000 + id};

const _reportJson = {
  'range': {'from': 0, 'to': 1, 'timezone': 'Europe/Istanbul'},
  'summary': {
    'conversations': 42, 'resolved': 37, 'open_now': 9,
    'first_reply': {'count': 40, 'median': 720000, 'avg': 900000},
    'resolution': {'count': 37, 'median': 12600000, 'avg': 14400000},
    'csat': {'answered': 20, 'avg': 4.35},
    'sla': {'first': {'tracked': 30, 'met': 27}, 'resolve': {'tracked': 0, 'met': 0}},
    'csat_sent': 31, 'csat_distribution': [1, 1, 2, 6, 10], 'csat_satisfied': 16, 'csat_response_rate': 0.645,
  },
  'daily': [
    {'day': '2026-12-19', 'created': 5, 'resolved': 4},
    {'day': '2026-12-20', 'created': 0, 'resolved': 1},
    {'day': '2026-12-21', 'created': 9, 'resolved': 7},
  ],
  'heatmap': [[0, 1, 2], [3], [], [], [], [], [9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9]],
  'agents': [
    {'user': 'deniz', 'conversations': 30, 'resolved': 28, 'first_reply': {'count': 29, 'median': 600000}, 'resolution': {'count': 28, 'median': 9000000}, 'csat': {'answered': 15, 'avg': 4.6}},
    {'user': null, 'conversations': 12, 'resolved': 9, 'first_reply': {'count': 0}, 'resolution': {'count': 9, 'median': 200000000}, 'csat': {'answered': 0, 'avg': null}},
  ],
  'teams': [{'team': null, 'name': null, 'conversations': 42, 'resolved': 37, 'first_reply': {}, 'resolution': {}, 'csat': {}}],
  'inboxes': [{'inbox': 1, 'name': 'WhatsApp', 'kind': 'whatsapp', 'conversations': 42, 'resolved': 37, 'first_reply': {'count': 40, 'median': 720000}, 'resolution': {}, 'csat': {'answered': 20, 'avg': 4.35}}],
  'labels': [{'label': 'iade', 'conversations': 12}, {'label': 'kargo', 'conversations': 7}],
};

void main() {
  group('events', () {
    SupportData data() => SupportData()
      ..workspaces = [SupportWs(7, 'Dükkan', 'agent')]
      ..wsId = 7;

    test('a customer message raises unread and alerts only for mine or nobody\'s', () {
      final d = data()..filter = SupportFilter.all;
      d.apply('support.conv.updated', {'ws': 7, 'conversation': _conv(1)}, 'deniz');
      d.apply('support.conv.updated', {'ws': 7, 'conversation': _conv(2, assignee: 'ece')}, 'deniz');
      final a = d.apply('support.msg.new', {'ws': 7, 'message': _msg(1, 1, 'in', 'selam')}, 'deniz');
      expect(a?.body, 'selam');
      expect(d.conv(1)!.unread, 1);
      // Someone else's conversation: counted there, no notification for me.
      expect(d.apply('support.msg.new', {'ws': 7, 'message': _msg(2, 2, 'in', 'x')}, 'deniz'), isNull);
      expect(d.unreadFor('deniz'), 1);
      // Reading it as it comes: no unread, no notification.
      d.openConv = 1;
      expect(d.apply('support.msg.new', {'ws': 7, 'message': _msg(3, 1, 'in', 'y')}, 'deniz', viewing: true), isNull);
      expect(d.conv(1)!.unread, 1);
      // A note or a reply is never a notification.
      expect(d.apply('support.msg.new', {'ws': 7, 'message': _msg(4, 1, 'note', 'n', author: 'ece')}, 'deniz'), isNull);
      d.apply('support.conv.read', {'ws': 7, 'conversation': 1}, 'deniz');
      expect(d.conv(1)!.unread, 0);
    });

    test('who waits for nobody is counted whatever the list shows', () {
      final d = data(); // "Mine"
      final msg = {'ws': 7, 'message': _msg(1, 5, 'in', 'selam'), 'from': 'Ayşe', 'assignee': null};
      final a = d.apply('support.msg.new', msg, 'deniz');
      expect((a?.title, a?.conv), ('Ayşe', 5));
      d.apply('support.conv.updated', {'ws': 7, 'conversation': _conv(5)}, 'deniz');
      expect(d.convs, isEmpty);
      expect((d.waitingCount(mine: false), d.waitingCount(mine: true), d.unreadFor('deniz')), (1, 0, 1));
      // A colleague's conversation that is not in my list: neither counted nor announced.
      expect(d.apply('support.msg.new', {'ws': 7, 'message': _msg(2, 6, 'in', 'x'), 'from': 'Can', 'assignee': 'ece'}, 'deniz'), isNull);
      expect(d.unreadFor('deniz'), 1);
      // I take it: mine, still unread, and in my list with its count.
      d.apply('support.conv.updated', {'ws': 7, 'conversation': _conv(5, assignee: 'deniz')}, 'deniz');
      expect((d.waitingCount(mine: false), d.waitingCount(mine: true), d.conv(5)!.unread), (0, 1, 1));
      // A colleague takes it, or it is resolved: no longer waiting for me.
      d.apply('support.conv.updated', {'ws': 7, 'conversation': _conv(5, assignee: 'ece')}, 'deniz');
      expect(d.unreadFor('deniz'), 0);
      d.apply('support.msg.new', msg, 'deniz');
      d.apply('support.conv.read', {'ws': 7, 'conversation': 5}, 'deniz');
      expect(d.unreadFor('deniz'), 0);
    });

    test('a visitor asking to be called is announced in any workspace, until it is over', () {
      final d = data();
      final a = d.apply('support.call.asked', {'ws': 9, 'conversation': 5, 'name': 'Ayşe', 'video': true}, 'deniz');
      expect((a?.title, a?.ask, a?.conv, d.asks.single.video), ('Ayşe', true, 5, true));
      expect(d.apply('support.call.asked', {'ws': 9, 'conversation': 5, 'over': true}, 'deniz'), isNull);
      expect(d.asks, isEmpty);
    });

    test('the bot answering is quiet; its hand-over calls', () {
      final d = data();
      expect(d.apply('support.msg.new', {'ws': 7, 'message': _msg(1, 5, 'in', 'selam'), 'from': 'Ayşe', 'assignee': null, 'bot': true}, 'deniz'), isNull);
      expect(d.unreadFor('deniz'), 0);
      final a = d.apply('support.bot.handoff', {'ws': 7, 'conversation': _conv(5), 'why': 'unsure'}, 'deniz');
      expect((a?.handoff, a?.conv), (true, 5));
      expect((d.waitingCount(mine: false), d.unreadFor('deniz')), (1, 1));
      // Given to a colleague: theirs to hear of.
      expect(d.apply('support.bot.handoff', {'ws': 7, 'conversation': _conv(6, assignee: 'ece'), 'why': 'asked'}, 'deniz'), isNull);
    });

    test('the list follows its filter; the open conversation stays until left', () {
      final d = data();
      d.apply('support.conv.updated', {'ws': 7, 'conversation': _conv(1, assignee: 'deniz')}, 'deniz');
      d.apply('support.conv.updated', {'ws': 7, 'conversation': _conv(2)}, 'deniz');
      expect(d.convs.map((c) => c.id), [1]);
      d.openConv = 1;
      d.apply('support.conv.updated', {'ws': 7, 'conversation': _conv(1, assignee: 'deniz', status: 'resolved')}, 'deniz');
      expect(d.convs.single.status, 'resolved');
      d.openConv = null;
      d.apply('support.conv.updated', {'ws': 7, 'conversation': _conv(1, assignee: 'deniz', status: 'resolved')}, 'deniz');
      expect(d.convs, isEmpty);
    });

    test('SLA deadlines and the out-of-hours reply are read; a missed deadline alerts mine or nobody\'s', () {
      final d = data()..filter = SupportFilter.all;
      final c = SupportConv.fromJson(_conv(1, sla: {'first_due': 5000, 'next_due': null, 'resolve_due': 9000, 'breached': 1}));
      expect(c.dueNext, 5000);
      expect(c.breached, 1);
      expect(SupportConv.fromJson(_conv(1, sla: {'first_due': null, 'next_due': null, 'resolve_due': 9000})).dueNext, 9000);
      expect(SupportConv.fromJson(_conv(1)).dueNext, isNull);
      expect(SupportConv.fromJson(_conv(1, sla: {'first_due': 'x'})).dueNext, isNull);
      expect(SupportMsg.fromJson({..._msg(1, 1, 'out', 'mesai dışı'), 'auto': true}).auto, isTrue);
      expect(SupportMsg.fromJson(_msg(1, 1, 'out', 'x')).auto, isFalse);
      final a = d.apply('support.sla.missed', {'ws': 7, 'conversation': _conv(1, sla: {'breached': 1}), 'kinds': ['first']}, 'deniz');
      expect(a?.sla, isTrue);
      expect(d.conv(1)!.breached, 1);
      expect(d.apply('support.sla.missed', {'ws': 7, 'conversation': _conv(2, assignee: 'ece'), 'kinds': ['first']}, 'deniz'), isNull);
      expect(d.apply('support.sla.missed', {'ws': 8, 'conversation': _conv(3), 'kinds': ['first']}, 'deniz'), isNull);
      expect(d.apply('support.sla.missed', {'ws': 7, 'conversation': 'bozuk'}, 'deniz'), isNull);
    });

    test('a report is read defensively; durations read as words', () {
      final r = SupportReport.fromJson(_reportJson);
      expect(r.summary.conversations, 42);
      expect(r.slaFirst, (30, 27));
      expect(r.csatDistribution, [1, 1, 2, 6, 10]);
      expect(r.heatmap[1], [3, ...List.filled(23, 0)]);
      expect(r.heatmap[6][24 - 1], 9, reason: 'a 25th hour is ignored');
      expect(r.agents[1].key, '');
      expect(r.teams.single.key, '');
      final bad = SupportReport.fromJson({'summary': 'x', 'daily': 3, 'heatmap': 'y'});
      expect(bad.summary.conversations, 0);
      expect(bad.heatmap.length, 7);
      expect(bad.daily, isEmpty);
      expect(supportDuration(null), '–');
      expect(supportDuration(45000), '45 sn');
      expect(supportDuration(720000), '12 dk');
      expect(supportDuration(12600000), '3,5 sa');
      expect(supportDuration(200000000), '2,3 gün');
    });

    test('a satisfaction rating is read', () {
      expect(SupportConv.fromJson({..._conv(1), 'csat': 4}).csat, 4);
      expect(SupportConv.fromJson({..._conv(1), 'csat': 'x'}).csat, isNull);
      expect(SupportConv.fromJson(_conv(1)).csat, isNull);
    });

    test('teams and rules follow their events; a rule\'s system line names the rule', () {
      final d = data();
      d.apply('support.teams', {'ws': 7, 'teams': [{'id': 3, 'name': 'İade', 'members': ['deniz', 5]}, 'bozuk']}, 'deniz');
      expect(d.teams.single.members, ['deniz']);
      expect(d.team(3)?.name, 'İade');
      d.apply('support.rules', {'ws': 7, 'rules': [{'id': 1, 'name': 'R', 'trigger': 'msg.in', 'match': 'any', 'conditions': [], 'actions': [{'type': 'note', 'text': 'x'}]}]}, 'deniz');
      expect(d.rules!.single.any, isTrue);
      d.apply('support.rules', {'ws': 8, 'rules': []}, 'deniz');
      expect(d.rules, hasLength(1), reason: 'another workspace');
      final run = SupportRuleRun.fromJson({'conversation': 4, 'at': 1, 'result': {'trigger': 'msg.in', 'actions': [{'type': 'assign', 'skipped': 'nobody_available'}, {'type': 'note', 'skipped': null}]}});
      expect(run.actions, [('assign', 'nobody_available'), ('note', null)]);
      d.clearWorkspace();
      expect(d.rules, isNull);
      expect(d.teams, isEmpty);
    });

    test('another workspace\'s events change nothing', () {
      final d = data()..filter = SupportFilter.all;
      d.apply('support.conv.updated', {'ws': 8, 'conversation': _conv(1)}, 'deniz');
      expect(d.apply('support.msg.new', {'ws': 8, 'message': _msg(1, 1, 'in', 'x')}, 'deniz'), isNull);
      expect(d.convs, isEmpty);
    });

    test('invitations, removal and a deleted customer', () {
      final d = data()..filter = SupportFilter.all;
      final a = d.apply('support.invited', {'ws': {'id': 9, 'name': 'Mağaza'}, 'role': 'viewer', 'by': 'ece'}, 'deniz');
      expect(a!.invite, isTrue);
      expect(d.invites.single.name, 'Mağaza');
      d.apply('support.invite.cancelled', {'ws': 9}, 'deniz');
      expect(d.invites, isEmpty);
      d.apply('support.conv.updated', {'ws': 7, 'conversation': _conv(1)}, 'deniz');
      d.messages[1] = [];
      d.openConv = 1;
      d.apply('support.contact.removed', {'ws': 7, 'contact': 10, 'conversations': [1]}, 'deniz');
      expect(d.convs, isEmpty);
      expect(d.openConv, isNull);
      expect(d.messages.containsKey(1), isFalse);
      d.apply('support.ws.removed', {'ws': 7}, 'deniz');
      expect(d.ws, isNull);
    });

    test('a reply\'s delivery changes in place', () {
      final d = data();
      d.messages[1] = [SupportMsg.fromJson(_msg(5, 1, 'out', 'x', delivery: 'sending'))];
      d.apply('support.msg.updated', {'ws': 7, 'message': {..._msg(5, 1, 'out', 'x', delivery: 'failed'), 'error': 'bot was blocked'}}, 'deniz');
      expect(d.messages[1]!.single.delivery, 'failed');
      expect(d.messages[1]!.single.error, 'bot was blocked');
      // Another workspace's update changes nothing.
      d.apply('support.msg.updated', {'ws': 8, 'message': _msg(5, 1, 'out', 'x', delivery: 'read')}, 'deniz');
      expect(d.messages[1]!.single.delivery, 'failed');
    });

    test('the widget snippet for a server', () {
      final i = SupportInbox.fromJson({'id': 4, 'kind': 'widget', 'name': 'Site', 'config': {'key': 'AbCdEfGhIjKlMnOpQrStUvWx', 'origins': ['https://a.example']}});
      expect(i.widgetSnippet('https://chat.example.com/'), '<script src="https://chat.example.com/support/widget.js" data-key="AbCdEfGhIjKlMnOpQrStUvWx" async></script>');
      expect(i.origins, ['https://a.example']);
    });

    test('Meta webhook details for a server', () {
      final i = SupportInbox.fromJson({'id': 5, 'kind': 'whatsapp', 'name': 'WA', 'config': {'hook_key': 'HK', 'verify_token': 'VT'}});
      expect(i.metaWebhook('https://chat.example.com'), 'Callback URL: https://chat.example.com/support/hooks/meta/HK\nVerify token: VT');
    });

    test('WhatsApp\'s 24-hour window and templates', () {
      final d = data()
        ..inboxes = [
          SupportInbox.fromJson({'id': 1, 'kind': 'whatsapp', 'name': 'WA', 'templates': [{'name': 'siparis', 'language': 'tr', 'body': 'Merhaba {{1}}, {{2}} yolda.', 'params': 2}]}),
          SupportInbox.fromJson({'id': 2, 'kind': 'telegram', 'name': 'TG'}),
        ];
      final now = DateTime(2026, 12, 25, 12).millisecondsSinceEpoch;
      SupportConv conv(int inbox, int? last) => SupportConv.fromJson({..._conv(9), 'inbox': inbox, 'last_incoming': last});
      expect(d.windowClosed(conv(1, now - 3600 * 1000), now: now), isFalse);
      expect(d.windowClosed(conv(1, now - 25 * 3600 * 1000), now: now), isTrue);
      expect(d.windowClosed(conv(2, now - 25 * 3600 * 1000), now: now), isFalse, reason: 'only WhatsApp');
      final t = d.inbox(1)!.templates.single;
      expect(t.render(['Ayşe', '']), 'Merhaba Ayşe, {{2}} yolda.');
      expect(t.render(['Ayşe', '1042']), 'Merhaba Ayşe, 1042 yolda.');
    });

    test('canned replies by shortcut, system lines', () {
      final d = data()..canned = [SupportCanned(1, 'kargo', 'Yolda'), SupportCanned(2, 'iade', 'İade')];
      expect(d.cannedFor('/ka').map((c) => c.short), ['kargo']);
      expect(d.cannedFor('/'), hasLength(2));
      expect(d.cannedFor('ka'), isEmpty);
      expect(d.cannedFor('/ka rgo'), isEmpty);
      expect(supportSystem('{"event":"status","status":"resolved","by":"ece"}')?['status'], 'resolved');
      expect(supportSystem('düz metin'), isNull);
    });

    test('files, the customer writing, what they have read', () {
      final d = data()..filter = SupportFilter.all;
      d.convs = [SupportConv.fromJson(_conv(1))];
      d.messages[1] = [SupportMsg.fromJson(_msg(1, 1, 'out', 'a', author: 'ece', delivery: 'sent')), SupportMsg.fromJson(_msg(2, 1, 'out', 'b', author: 'ece', delivery: 'sent')), SupportMsg.fromJson(_msg(3, 1, 'out', 'c', author: 'ece', delivery: 'failed'))];
      d.apply('support.typing', {'ws': 7, 'conversation': 1, 'user': null, 'note': false}, 'deniz', viewing: true);
      expect(d.typing[1]!.user, isNull);
      d.apply('support.conv.seen', {'ws': 7, 'conversation': 1, 'message': 1}, 'deniz', viewing: true);
      expect([for (final m in d.messages[1]!) m.delivery], ['read', 'sent', 'failed']);
      d.apply('support.conv.seen', {'ws': 7, 'conversation': 1, 'message': 9}, 'deniz', viewing: true);
      expect([for (final m in d.messages[1]!) m.delivery], ['read', 'read', 'failed'], reason: 'what never left cannot have been read');
      // The message is there: they are no longer writing.
      final alert = d.apply('support.msg.new', {'ws': 7, 'message': {..._msg(4, 1, 'in', ''), 'files': [{'id': 'f', 'name': 'fatura.pdf', 'mime': 'application/pdf', 'size': 9, 'url': '/support/files/f/fatura.pdf?e=1&s=2'}]}, 'from': 'Ayşe'}, 'deniz', viewing: false);
      expect(d.typing, isEmpty);
      expect(alert!.body, contains('fatura.pdf'));
      final f = d.messages[1]!.last.files.single;
      expect(f.address('https://chat.example/'), 'https://chat.example/support/files/f/fatura.pdf?e=1&s=2');
      expect(SupportFile.fromJson({'url': 'https://x.example/a'}).address('https://chat.example'), 'https://x.example/a');
    });

    test('a narrowed list takes only what fits; a search takes nothing by itself', () {
      final d = data()..filter = SupportFilter.all;
      SupportConv c(int id, {List<String> labels = const [], int inbox = 1}) => SupportConv.fromJson({..._conv(id), 'labels': labels, 'inbox': inbox});
      d.byLabel = 'Kargo';
      expect(d.matches(c(5, labels: ['kargo']), 'deniz'), isTrue);
      expect(d.matches(c(5, labels: ['iade']), 'deniz'), isFalse);
      d
        ..byLabel = null
        ..byInbox = 2;
      expect(d.matches(c(5), 'deniz'), isFalse);
      expect(d.matches(c(5, inbox: 2), 'deniz'), isTrue);
      d
        ..byInbox = null
        ..query = 'kargo';
      expect(d.matches(c(5), 'deniz'), isFalse);
      d.convs = [c(5)];
      expect(d.matches(c(5), 'deniz'), isTrue, reason: 'the server had listed it');
      expect(d.narrowed, 0);
    });

    test('a channel taken from me takes its conversations; what I turned off stays quiet', () {
      final d = data()..filter = SupportFilter.all;
      d.convs = [SupportConv.fromJson(_conv(1)), SupportConv.fromJson({..._conv(2), 'inbox': 2})];
      d.openConv = 2;
      d.chosen = {1, 2};
      d.messages[2] = [];
      d.apply('support.inboxes', {'ws': 7, 'inboxes': [{'id': 1, 'kind': 'widget', 'name': 'Site', 'enabled': true, 'config': <String, dynamic>{}, 'status': <String, dynamic>{}}]}, 'deniz', viewing: true);
      expect([for (final c in d.convs) c.id], [1]);
      expect(d.openConv, isNull);
      expect(d.chosen, {1});
      expect(d.messages.containsKey(2), isFalse);

      expect(d.apply('support.mentioned', {'ws': 7, 'conversation': 1, 'by': 'ece', 'text': '@deniz bakar mısın'}, 'deniz', viewing: false)!.mention, isTrue);
      d.apply('support.member.notify', {'ws': 7, 'notify': {'new': false}}, 'deniz', viewing: false);
      expect(d.apply('support.msg.new', {'ws': 7, 'message': _msg(9, 1, 'in', 'selam'), 'from': 'Ayşe'}, 'deniz', viewing: false), isNull);
      expect(d.conv(1)!.unread, greaterThan(0), reason: 'still counted');
    });

    test('a saved view puts the list back as it was; what is gone narrows nothing', () {
      final d = data()
        ..filter = SupportFilter.unassigned
        ..status = 'pending'
        ..byLabel = 'iade'
        ..byTeam = 3
        ..teams = [SupportTeam(3, 'İade', const [])];
      final v = d.view('Bekleyenler');
      expect(d.shows(v), isTrue);
      d
        ..filter = SupportFilter.mine
        ..status = 'open'
        ..byLabel = null
        ..byTeam = null;
      expect(d.shows(v), isFalse);
      d.take(v);
      expect((d.filter, d.status, d.byLabel, d.byTeam), (SupportFilter.unassigned, 'pending', 'iade', 3));
      d
        ..teams = []
        ..take(v);
      expect(d.byTeam, isNull);
    });

    test('words are filled in as the server does', () {
      final d = SupportData()
        ..workspaces = [SupportWs(7, 'Dükkan', 'agent', {'fields': [{'key': 'uyelik', 'label': 'Üyelik', 'for': 'contact', 'type': 'text'}]})]
        ..wsId = 7;
      final c = SupportConv.fromJson(_conv(5));
      d.contacts[c.contactId] = SupportContact.fromJson({'id': c.contactId, 'attrs': {'uyelik': 'Altın'}});
      expect(d.fill('Merhaba {{contact.first_name}}, {{ contact.uyelik }} / {{contact.nerede}} / {{conversation.id}} {{agent.name}}', c, 'Deniz'), 'Merhaba Ayşe, Altın / {{contact.nerede}} / 5 Deniz');
      final nameless = SupportConv.fromJson({..._conv(6), 'contact': {'id': 60, 'name': 'Site · ab12cd', 'email': '', 'phone': ''}});
      expect(d.fill('Merhaba {{contact.name|değerli müşterimiz}} {{contact.phone}}!', nameless, ''), 'Merhaba değerli müşterimiz !');
    });

    test('an answer from a channel calls unless its conversation is open', () {
      final sp = SupportData()
        ..workspaces = [SupportWs(7, 'D', 'agent', const {}, false)]
        ..wsId = 7;
      final d = {'ws': 7, 'conversation': 4, 'message': 9, 'by': 'ali', 'channel': '#depo', 'text': 'Var'};
      final n = sp.apply('support.answered', d, 'deniz');
      expect((n?.title, n?.body, n?.channel, n?.conv), ('ali', 'Var', '#depo', 4));
      sp.openConv = 4;
      expect(sp.apply('support.answered', d, 'deniz', viewing: true), isNull);
    });
    test('a field gets a key once, from its name', () {
      expect(supportFieldKey('Üyelik No', const []), 'uyelik_no');
      expect(supportFieldKey('Üyelik no', const ['uyelik_no', 'uyelik_no_2']), 'uyelik_no_3');
      expect(supportFieldKey('İl / ilçe', const []), 'il_ilce');
      expect(supportFieldKey('名前', const []), 'field');
      expect(supportFieldKey('a' * 60, const []).length, lessThanOrEqualTo(40));
    });
  });

  group('the page', () {
    late List<Map<String, dynamic>> sent;

    (AppState, AccountSession) app() {
      final app = AppState()..soundEnabled = false;
      final s = AccountSession(AccountInfo(
        id: 'a',
        name: 'Bahçe',
        autoconnect: false,
        settings: ServerSettings(host: 'a.example', nick: 'deniz'),
        magnup: MagnupSettings(server: 'https://a.example', username: 'deniz'),
      ))
        ..nick = 'deniz'
        ..state = ConnState.connected
        ..serverInfo = {'features': ['support']};
      app.sessions['a'] = s;
      sent = [];
      app.debugCore = (cmd) {
        if (cmd['cmd'] == 'magnup_request') {
          final m = cmd['m'] as String;
          final p = (cmd['p'] as Map).cast<String, dynamic>();
          sent.add({'m': m, ...p});
          final r = switch (m) {
            'support.ws.list' => {
                'workspaces': [
                  {'id': 7, 'name': 'Dükkan Destek Ekibi', 'role': 'admin', 'created': 1, 'settings': {}, 'ai': true}
                ],
                'invites': [
                  {'ws': {'id': 9, 'name': 'Mağaza'}, 'role': 'agent', 'by': 'ece', 'created': 1}
                ],
              },
            'support.member.list' => {
                'members': [
                  {'user': 'deniz', 'display_name': 'Deniz', 'role': 'admin', 'availability': 'online', 'added': 1},
                  {'user': 'ece', 'display_name': '', 'role': 'agent', 'availability': 'online', 'added': 1},
                ]
              },
            'support.canned.list' => {
                'canned': [
                  {'id': 1, 'short': 'kargo', 'text': 'Kargonuz yolda.'}
                ]
              },
            'support.inbox.list' => {
                'inboxes': [
                  {'id': 1, 'kind': 'telegram', 'name': 'Telegram', 'enabled': true, 'has_secrets': true, 'config': {}, 'status': {'ok': true, 'info': {'bot_username': 'dukkan_bot'}}},
                  {'id': 2, 'kind': 'telegram', 'name': 'Eski bot', 'enabled': true, 'has_secrets': true, 'config': {}, 'status': {'ok': false, 'error': 'Unauthorized'}},
                  {'id': 3, 'kind': 'api', 'name': 'API', 'enabled': false, 'has_secrets': false, 'config': {}, 'status': {}},
                  {'id': 5, 'kind': 'whatsapp', 'name': 'WhatsApp', 'enabled': true, 'has_secrets': true, 'config': {'phone_number_id': '111', 'hook_key': 'HkHkHkHkHkHkHkHkHkHkHkHk', 'verify_token': 'VtVtVtVtVtVtVtVtVtVtVtVt'}, 'status': {'ok': true, 'info': {'bot_username': '+90 555'}}},
                  {'id': 4, 'kind': 'widget', 'name': 'Site', 'enabled': true, 'has_secrets': false, 'config': {'key': 'AbCdEfGhIjKlMnOpQrStUvWx', 'origins': ['https://dukkan.example.com']}, 'status': {}},
                ]
              },
            'support.conv.list' => {
                'conversations': [_conv(1, assignee: 'deniz', unread: 2, updated: 2000, sla: {'first_due': 1, 'breached': 1}), _conv(2, assignee: 'deniz', name: '')],
                'more': true,
              },
            'support.conv.messages' => {
                'messages': [
                  _msg(1, 1, 'in', 'Merhaba, siparişim nerede?'),
                  _msg(2, 1, 'system', '{"event":"assigned","user":"deniz","team":null,"by":"ece"}', author: 'ece'),
                  _msg(3, 1, 'out', 'Bakıyorum hemen.', author: 'deniz', delivery: 'queued'),
                  _msg(4, 1, 'note', 'Depoya sordum, yarın çıkıyor.', author: 'deniz'),
                  _msg(5, 1, 'out', 'Teslim edilemedi.', author: 'deniz', delivery: 'failed'),
                ],
                'more': true,
              },
            'support.team.list' => {
                'teams': [
                  {'id': 3, 'name': 'İade', 'members': ['deniz']}
                ]
              },
            'support.rule.list' => {
                'rules': [
                  {'id': 1, 'name': 'İadeler', 'enabled': true, 'trigger': 'conv.created', 'match': 'all', 'stop': true, 'runs': 4, 'last_run': 1000,
                    'conditions': [{'field': 'text', 'op': 'contains', 'value': ['iade']}, {'field': 'inbox', 'op': 'in', 'value': [1]}],
                    'actions': [{'type': 'team', 'team': 3}, {'type': 'assign', 'auto': true, 'max': 5}, {'type': 'reply', 'canned': 1}]},
                  {'id': 2, 'name': 'Gece notu', 'enabled': false, 'trigger': 'msg.in', 'match': 'all', 'stop': false, 'runs': 0,
                    'conditions': [{'field': 'hours', 'op': 'is', 'value': 'closed'}], 'actions': [{'type': 'note', 'text': 'Mesai dışı'}]},
                ]
              },
            'support.ai.get' || 'support.ai.set' => {
                'url': 'https://api.openai.com/v1', 'model': 'm1', 'has_key': true, 'enabled': true, 'mask': true, 'monthly': 2000, 'allowed': true,
                'bot': p['bot'] ?? {'enabled': false, 'inboxes': <int>[], 'handoff': ''}, 'usage': {'calls': 12},
              },
            'support.ai.models' => {'models': ['m1', 'm2-hizli']},
            'support.ai.try' => {'answer': 'İki günde gelir.', 'articles': [{'id': 1, 'title': 'Kargo'}]},
            'support.ai.suggest' => {'text': 'Önerilen yanıt'},
            'support.ai.summary' => {'text': '- Kargosunu soruyor'},
            'support.ai.rewrite' => {'text': 'Çevrilmiş metin'},
            'support.article.list' || 'support.article.save' => {
                'articles': [{'id': 1, 'title': 'Kargo', 'text': 'İki günde gelir.', 'enabled': true, 'updated': 1}]
              },
            'support.webhook.list' => {
                'webhooks': [
                  {'id': 1, 'url': 'https://crm.example.com/k', 'events': ['message.created'], 'enabled': true, 'last_at': 1000, 'last_status': 500, 'last_error': 'status', 'waiting': 2}
                ]
              },
            'support.webhook.create' => {'webhook': <String, dynamic>{}, 'secret': 'whsec_gizli'},
            'support.webhook.deliveries' => {
                'deliveries': [
                  {'id': 9, 'event': 'message.created', 'created': 1000, 'status': 'waiting', 'attempts': 1, 'http_status': 500, 'error': 'status', 'next_at': 2000},
                  {'id': 8, 'event': 'ping', 'created': 900, 'status': 'sent', 'attempts': 1, 'http_status': 200},
                ]
              },
            'support.key.list' => {
                'keys': [
                  {'id': 4, 'name': 'CRM', 'access': 'write', 'hint': 'x7Qa', 'user': 'deniz'}
                ]
              },
            'support.key.create' => {'keys': <Object>[], 'token': 'mgk_gizli'},
            'support.rule.runs' => {
                'runs': [
                  {'conversation': 1, 'at': 1000, 'result': {'trigger': 'conv.created', 'actions': [{'type': 'team', 'skipped': null}, {'type': 'assign', 'skipped': 'nobody_available'}]}},
                  {'conversation': null, 'at': 900, 'result': {'trigger': 'conv.created', 'limited': true}},
                ]
              },
            'support.report' => _reportJson,
            'support.contact.get' => {
                'contact': {'id': p['contact'], 'name': 'Ayşe Demir', 'email': 'ayse@example.com', 'phone': '', 'lang': 'tr', 'attrs': {'uyelik': 'A-12'}, 'blocked': false, 'updated': 3000,
                  'identities': [{'inbox': 1}], 'history': [_conv(1), _conv(44, status: 'resolved')]}
              },
            'support.contact.list' => {
                'contacts': [
                  {'id': 10, 'name': 'Ayşe Demir', 'email': 'ayse@example.com', 'phone': '', 'attrs': {}, 'blocked': false, 'updated': 3000},
                  {'id': 11, 'name': 'Ayşe D.', 'email': '', 'phone': '+90 555', 'attrs': {}, 'blocked': false, 'updated': 2000},
                ],
                'more': false,
              },
            'support.macro.list' => {'macros': [{'id': 1, 'name': 'Kargo kapanışı', 'actions': [{'type': 'reply', 'canned': 1}, {'type': 'status', 'status': 'resolved'}]}]},
            'support.member.notify' => {'notify': {'new': true, 'reply': true, 'mention': true, 'sla': true, ...p}..remove('ws')},
            'support.member.views' => {'views': p['views'] ?? <Object>[]},
            'support.labels' => {'labels': [{'label': 'kargo', 'count': 4}]},
            'support.conv.bulk' => {'done': (p['conversations'] as List).length, 'failed': <Object>[]},
            'support.identity.new' => {'secret': 'gizli_bir_kez'},
            'support.ws.update' => {
                'workspace': {'id': 7, 'name': 'Dükkan Destek Ekibi', 'role': 'admin', 'created': 1, 'settings': p['settings']}
              },
            'support.conv.get' => {'conversation': _conv(p['conversation'] as int, assignee: 'ece', status: 'resolved')},
            'support.msg.send' => {
                'message': {
                  ..._msg(10 + sent.length, 1, p['kind'] == 'note' ? 'note' : 'out', p['text'] as String? ?? 'şablon', author: 'deniz', delivery: p['kind'] == 'note' ? null : 'queued'),
                  if (p['kind'] == 'template') 'template': (p['template'] as Map)['name'],
                }
              },
            _ => <String, dynamic>{},
          };
          Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, cmd['req'] as int, r));
        }
        return {'ok': true};
      };
      return (app, s);
    }

    Future<void> pump(WidgetTester tester, AppState app, AccountSession s, Size size, double scale) async {
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(AppScope(
        state: app,
        child: MaterialApp(
          theme: magnupTheme(),
          builder: (context, child) => MediaQuery(data: MediaQuery.of(context).copyWith(textScaler: TextScaler.linear(scale)), child: child!),
          home: Scaffold(body: SupportView(session: s)),
        ),
      ));
      await tester.pump(const Duration(milliseconds: 100));
    }

    tearDown(() => L10n.set(const Locale('tr')));

    for (final lang in ['tr', 'en']) {
      for (final size in const [Size(320, 568), Size(412, 915), Size(1024, 768), Size(1440, 900)]) {
        for (final scale in const [1.0, 1.3]) {
          testWidgets('$lang ${size.width.toInt()}x${size.height.toInt()} ×$scale: list and conversation fit', (tester) async {
            L10n.set(Locale(lang));
            final (a, s) = app();
            await tester.runAsync(() => a.supportLoad(s));
            await pump(tester, a, s, size, scale);
            expect(tester.takeException(), isNull);
            expect(find.text(s.support.convs.first.who), findsWidgets);
            expect(find.byIcon(Icons.timer_off_outlined), findsWidgets);
            await tester.runAsync(() => a.supportOpen(s, 1));
            await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
            await tester.pump(const Duration(milliseconds: 100));
            expect(tester.takeException(), isNull);
            expect(find.text('Depoya sordum, yarın çıkıyor.'), findsOneWidget);
            // Opening it read it.
            expect(sent.any((x) => x['m'] == 'support.conv.read' && x['conversation'] == 1), isTrue);
            expect(s.support.conv(1)!.unread, 0);
            await tester.pumpWidget(const SizedBox());
            await tester.pump(const Duration(seconds: 1));
          });
        }
      }
    }

    testWidgets('a tapped notification opens its conversation once loaded, even one outside the list', (tester) async {
      final (a, s) = app();
      await tester.runAsync(() => a.followNotification(const NotifClick(NotifTarget(account: 'a', buffer: '~support', msgid: 'c99'))));
      expect(a.selectedBuffer, '~support');
      expect(s.support.pendingOpen, 99);
      await tester.runAsync(() => a.supportLoad(s));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 30)));
      expect(sent.any((x) => x['m'] == 'support.conv.get' && x['conversation'] == 99), isTrue);
      expect(s.support.openConv, 99);
      expect(s.support.pendingOpen, isNull);
      expect(sent.any((x) => x['m'] == 'support.conv.messages' && x['conversation'] == 99), isTrue);
      // Once loaded, a tap opens at once.
      await tester.runAsync(() => a.followNotification(const NotifClick(NotifTarget(account: 'a', buffer: '~support', msgid: 'c1'))));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 30)));
      expect(s.support.openConv, 1);
    });

    testWidgets('the open conversation outlives a reload that no longer lists it; another list closes it', (tester) async {
      final (a, s) = app();
      await tester.runAsync(() => a.supportLoad(s));
      s.support.convs.insert(0, SupportConv.fromJson(_conv(50)));
      s.support.openConv = 50;
      await tester.runAsync(() => a.supportReload(s));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      expect(s.support.conv(50)?.status, 'resolved', reason: 'asked for again');
      await tester.runAsync(() async => a.supportSetFilter(s, filter: SupportFilter.all));
      expect(s.support.openConv, isNull);
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      expect(s.support.conv(50), isNull);
    });

    for (final size in const [Size(320, 568), Size(1440, 900)]) {
      testWidgets('assistant ${size.width.toInt()}: a suggestion with a way back, a summary, a translation; drafts stay with their conversation', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await tester.runAsync(() => a.supportOpen(s, 1));
        await pump(tester, a, s, size, 1.3);
        Future<void> pick(String item) async {
          await tester.tap(find.byTooltip('Yardımcı'));
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
          await tester.tap(find.text(item));
          await tester.pump();
          await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
        }

        final box = find.byType(TextField).last;
        String text() => tester.widget<TextField>(box).controller!.text;
        await pick('Yanıt öner');
        expect(text(), 'Önerilen yanıt');
        await tester.enterText(box, 'kendi yazdığım');
        await pick('Yazımı düzelt');
        expect(text(), 'Çevrilmiş metin');
        await tester.tap(find.text('Geri al'));
        await tester.pumpAndSettle();
        expect(text(), 'kendi yazdığım', reason: 'nothing written is lost');
        await pick('Konuşmayı özetle');
        expect(find.text('- Kargosunu soruyor'), findsOneWidget);
        await tester.tap(find.text('Kapat'));
        await tester.pumpAndSettle();
        expect(text(), 'kendi yazdığım');
        // On a small phone it is further up.
        for (var i = 0; i < 12 && find.byTooltip('Çevir').evaluate().isEmpty; i++) {
          await tester.drag(find.byType(ListView).last, const Offset(0, 120));
          await tester.pumpAndSettle();
        }
        await tester.ensureVisible(find.byTooltip('Çevir').first);
        await tester.pumpAndSettle();
        await tester.tap(find.byTooltip('Çevir').first);
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pumpAndSettle();
        expect(find.text('Çevrilmiş metin'), findsOneWidget);
        // Another conversation: its own, empty box; back: what was being written.
        await tester.runAsync(() => a.supportOpen(s, 2));
        await tester.pumpAndSettle();
        expect(text(), '', reason: 'never the wrong customer');
        await tester.runAsync(() => a.supportOpen(s, 1));
        await tester.pumpAndSettle();
        expect(text(), 'kendi yazdığım');
        await tester.pumpWidget(const SizedBox());
      });
    }

    /// The manage page, at one of its sections (the menu is a page of its own on a phone).
    Future<void> openSection(WidgetTester tester, String title) async {
      await tester.tap(find.byTooltip(l10n.supportManage));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.ensureVisible(find.text(title).first);
      await tester.pumpAndSettle();
      await tester.tap(find.text(title).first);
      await tester.pump();
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
    }

    Future<void> openAdd(WidgetTester tester, String item) async {
      await tester.ensureVisible(find.text('Kanal ekle'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Kanal ekle'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.ensureVisible(find.text(item).last);
      await tester.pumpAndSettle();
      await tester.tap(find.text(item).last);
      await tester.pumpAndSettle();
    }

    for (final size in const [Size(320, 568), Size(1440, 900)]) {
      testWidgets('managing ${size.width.toInt()}: channels with their state, a Telegram bot added', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        await openSection(tester, 'Kanallar');
        expect(find.text('Bağlı: @dukkan_bot'), findsOneWidget);
        expect(find.text('Sorun: Unauthorized'), findsOneWidget);
        expect(find.text('Kapalı'), findsOneWidget);
        await openAdd(tester, 'Telegram');
        expect(tester.takeException(), isNull);
        // Nothing to save yet: the button says so.
        expect(tester.widget<FilledButton>(find.widgetWithText(FilledButton, 'Kaydet')).onPressed, isNull);
        await tester.enterText(find.byType(TextField).last, '123456789:AAEhBP0av28gGizcwRkPZbBy7S2x1yV6FqA');
        expect(tester.widget<TextField>(find.byType(TextField).last).obscureText, isTrue);
        await tester.pump();
        await tester.tap(find.text('Kaydet'));
        await tester.pump(const Duration(milliseconds: 10));
        await tester.pump();
        final create = sent.lastWhere((x) => x['m'] == 'support.inbox.create');
        expect(find.text('https://dukkan.example.com'), findsWidgets);
        // Copying lives in each channel's menu.
        expect(find.byTooltip('Diğer işlemler'), findsWidgets);
        expect(create['kind'], 'telegram');
        expect(create['name'], 'Telegram');
        expect((create['secrets'] as Map)['token'], '123456789:AAEhBP0av28gGizcwRkPZbBy7S2x1yV6FqA');
        // A site widget: its allowed sites go as a list.
        await openAdd(tester, 'Site sohbet balonu');
        expect(tester.takeException(), isNull);
        final fields = find.descendant(of: find.byType(AlertDialog).last, matching: find.byType(TextField));
        await tester.enterText(fields.at(0), 'Web sitesi');
        await tester.enterText(fields.at(1), 'https://dukkan.example.com\nhttps://www.dukkan.example.com');
        await tester.pump();
        await tester.ensureVisible(find.text('Kaydet').last);
        await tester.pumpAndSettle();
        await tester.tap(find.text('Kaydet').last);
        await tester.pump(const Duration(milliseconds: 10));
        await tester.pump();
        final w = sent.lastWhere((x) => x['m'] == 'support.inbox.create');
        // An e-mail address: SMTP left empty takes IMAP's user and password.
        await openAdd(tester, 'E-posta');
        expect(tester.takeException(), isNull);
        final ef = find.descendant(of: find.byType(AlertDialog).last, matching: find.byType(TextField));
        final values = ['Posta', 'destek@dukkan.example.com', 'imap.example.com', '993', 'destek@dukkan.example.com', 'uygulama parolasi', 'smtp.example.com', '465'];
        for (var k = 0; k < values.length; k++) {
          await tester.enterText(ef.at(k), values[k]);
        }
        await tester.pump();
        await tester.ensureVisible(find.text('Kaydet').last);
        await tester.tap(find.text('Kaydet').last);
        await tester.pump(const Duration(milliseconds: 10));
        await tester.pump();
        final e = sent.lastWhere((x) => x['m'] == 'support.inbox.create');
        expect(e['kind'], 'email');
        final sec = e['secrets'] as Map;
        expect(sec['imap_port'], 993);
        expect(sec['smtp_user'], 'destek@dukkan.example.com');
        expect(sec['smtp_pass'], 'uygulama parolasi');
        expect(w['kind'], 'widget');
        // WhatsApp through Meta: the number's id in config, token and app secret as secrets.
        await openAdd(tester, 'WhatsApp');
        expect(tester.takeException(), isNull);
        final mf = find.descendant(of: find.byType(AlertDialog).last, matching: find.byType(TextField));
        await tester.enterText(mf.at(1), '106540352242922');
        await tester.enterText(mf.at(2), '102290129340398');
        await tester.enterText(mf.at(3), 'EAAtoken');
        await tester.enterText(mf.at(4), 'abc123');
        await tester.pump();
        await tester.ensureVisible(find.text('Kaydet').last);
        await tester.tap(find.text('Kaydet').last);
        await tester.pump(const Duration(milliseconds: 10));
        await tester.pump();
        final mreq = sent.lastWhere((x) => x['m'] == 'support.inbox.create');
        expect(mreq['kind'], 'whatsapp');
        expect(mreq['config'], {'phone_number_id': '106540352242922', 'waba_id': '102290129340398'});
        expect(mreq['secrets'], {'access_token': 'EAAtoken', 'app_secret': 'abc123'});
        expect((w['config'] as Map)['origins'], ['https://dukkan.example.com', 'https://www.dukkan.example.com']);
        await tester.pumpWidget(const SizedBox());
      });
    }

    for (final size in const [Size(320, 568), Size(1440, 900)]) {
      testWidgets('somebody waits ${size.width.toInt()}: said on "Mine", one tap shows them', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        s.support.waiting[70] = SupportWaiting(mine: false, unread: 1);
        await pump(tester, a, s, size, 1.3);
        expect(tester.takeException(), isNull);
        await tester.tap(find.text('1 yeni konuşma birinin üstlenmesini bekliyor'));
        await tester.pump();
        expect(sent.last, containsPair('assignee', 'none'));
        expect(s.support.filter, SupportFilter.unassigned);
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        // A workspace without a channel: sent to its first one.
        s.support
          ..inboxes = []
          ..convs = []
          ..loading = false;
        a.changed();
        await tester.pump();
        await tester.ensureVisible(find.text('Kanal ekle'));
        await tester.pump();
        await tester.tap(find.text('Kanal ekle'));
        await tester.pumpAndSettle();
        expect(find.text('Henüz kanal yok. İlkini ekleyin, müşterilerinizin mesajları buraya gelsin.'), findsOneWidget);
        expect(tester.takeException(), isNull);
        await tester.pumpWidget(const SizedBox());
      });

      testWidgets('API ${size.width.toInt()}: a webhook and a key made, their secrets shown once', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        Future<void> settle() async {
          await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
        }

        Future<void> tap(Finder f) async {
          await tester.ensureVisible(f);
          await tester.pumpAndSettle();
          await tester.tap(f);
          await tester.pump();
          await settle();
        }

        await openSection(tester, "API ve webhook'lar");
        await settle();
        expect(find.textContaining('HTTP 500 yanıtı'), findsOneWidget);
        await tap(find.byTooltip('Webhook ekle'));
        expect(tester.widget<FilledButton>(find.widgetWithText(FilledButton, 'Kaydet')).onPressed, isNull);
        await tester.enterText(find.byType(TextField).last, 'https://yeni.example.com/k');
        await tester.pump();
        await tap(find.text('Müşteri puan verdi'));
        await tap(find.text('Kaydet').last);
        final w = sent.lastWhere((x) => x['m'] == 'support.webhook.create');
        expect(w['url'], 'https://yeni.example.com/k');
        expect(w['events'], ['conversation.created', 'message.created', 'csat.answered']);
        expect(find.text('whsec_gizli'), findsOneWidget);
        await tap(find.text('Kapat').last);
        expect(find.text('whsec_gizli'), findsNothing);
        await tap(find.byTooltip('API anahtarı oluştur'));
        await tester.enterText(find.byType(TextField).last, 'Mağaza');
        await tester.pump();
        await tap(find.text('Oluştur'));
        final k = sent.lastWhere((x) => x['m'] == 'support.key.create');
        expect((k['name'], k['access'], k['days']), ('Mağaza', 'read', 365), reason: 'the least by default');
        expect(find.text('mgk_gizli'), findsOneWidget);
        await tap(find.text('Kapat').last);
        await tap(find.byTooltip('Diğer işlemler').first);
        await tap(find.text('Gönderimler'));
        await tap(find.byTooltip('Yeniden gönder'));
        expect(sent.lastWhere((x) => x['m'] == 'support.webhook.resend')['delivery'], 9);
        await tester.pump(const Duration(seconds: 1));
        await settle();
        await tester.pumpWidget(const SizedBox());
      });

      testWidgets('assistant settings ${size.width.toInt()}: a model chosen, the bot on for a channel, tried', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        Future<void> tap(Finder f) async {
          await tester.ensureVisible(f);
          await tester.pumpAndSettle();
          await tester.tap(f);
          await tester.pump();
          await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
        }

        await openSection(tester, 'Yardımcı ve bot');
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pumpAndSettle();
        expect(find.text('Kaydet'), findsNothing, reason: 'nothing changed yet');
        await tap(find.byTooltip('Modelleri listele'));
        await tap(find.text('m2-hizli'));
        await tap(find.text('Müşteriye otomatik yanıt'));
        expect(find.text('Bot için en az bir kanal seçin'), findsOneWidget);
        await tap(find.widgetWithText(FilterChip, 'Site'));
        await tap(find.text('Kaydet'));
        final set = sent.lastWhere((x) => x['m'] == 'support.ai.set');
        expect((set['model'], set['enabled'], set.containsKey('key')), ('m2-hizli', true, false), reason: 'the stored key is not touched');
        expect(set['bot'], {'enabled': true, 'inboxes': [4], 'handoff': ''});
        await tester.pumpWidget(const SizedBox());
      });

      testWidgets('site widget ${size.width.toInt()}: changed in place, its code shown', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        await openSection(tester, 'Kanallar');
        Future<void> menu(String item) async {
          await tester.ensureVisible(find.byTooltip('Diğer işlemler').last);
          await tester.pumpAndSettle();
          await tester.tap(find.byTooltip('Diğer işlemler').last);
          await tester.pumpAndSettle();
          await tester.tap(find.text(item).last);
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
        }

        await menu('Siteniz için kod');
        expect(find.textContaining('data-key="AbCdEfGhIjKlMnOpQrStUvWx"'), findsOneWidget);
        await tester.tap(find.text('Kapat'));
        await tester.pumpAndSettle();
        await menu('Düzenle');
        await tester.ensureVisible(find.bySemanticsLabel('#15803D'));
        await tester.pumpAndSettle();
        await tester.tap(find.bySemanticsLabel('#15803D'));
        await tester.ensureVisible(find.text('Sol alt köşe'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Sol alt köşe'));
        await tester.pumpAndSettle();
        await tester.ensureVisible(find.text('Kaydet').last);
        await tester.tap(find.text('Kaydet').last);
        await tester.pump(const Duration(milliseconds: 10));
        await tester.pump();
        final u = sent.lastWhere((x) => x['m'] == 'support.inbox.update');
        expect((u['inbox'], u['name']), (4, 'Site'));
        expect(u['config'], {'origins': ['https://dukkan.example.com'], 'greeting': '', 'color': '#15803D', 'position': 'left', 'branding': true, 'calls': false, 'form': 'off', 'articles': false, 'reply_time': true, 'logo': ''});
        await tester.pumpWidget(const SizedBox());
      });
    }

    for (final size in const [Size(320, 568), Size(1440, 900)]) {
      testWidgets('WhatsApp after 24 hours ${size.width.toInt()}: the banner, a template filled and sent', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        s.support.inboxes = [
          SupportInbox.fromJson({'id': 1, 'kind': 'whatsapp', 'name': 'WA', 'templates': [{'name': 'siparis_durumu', 'language': 'tr', 'body': 'Merhaba {{1}}, {{2}} numaralı siparişiniz yolda.', 'params': 2}]}),
        ];
        await tester.runAsync(() => a.supportOpen(s, 1));
        await pump(tester, a, s, size, 1.3);
        expect(tester.takeException(), isNull);
        expect(find.text('Şablon seç'), findsOneWidget);
        await tester.tap(find.text('Şablon seç'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('siparis_durumu · tr'));
        await tester.pumpAndSettle();
        final f = find.descendant(of: find.byType(AlertDialog), matching: find.byType(TextField));
        await tester.enterText(f.at(0), 'Ayşe');
        await tester.enterText(f.at(1), '1042');
        await tester.pumpAndSettle();
        expect(find.text('Merhaba Ayşe, 1042 numaralı siparişiniz yolda.'), findsOneWidget);
        expect(tester.takeException(), isNull);
        await tester.ensureVisible(find.widgetWithText(FilledButton, 'Gönder'));
        await tester.tap(find.widgetWithText(FilledButton, 'Gönder'));
        await tester.pump(const Duration(milliseconds: 10));
        await tester.pump();
        final req = sent.lastWhere((x) => x['m'] == 'support.msg.send');
        expect(req['kind'], 'template');
        expect(req['template'], {'name': 'siparis_durumu', 'language': 'tr', 'params': ['Ayşe', '1042']});
        await tester.pumpWidget(const SizedBox());
      });
    }

    for (final size in const [Size(320, 568), Size(1440, 900)]) {
      testWidgets('hours and SLA ${size.width.toInt()}: the window fits and saves what was chosen', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        await openSection(tester, 'Mesai saatleri ve SLA');
        Future<void> tapAt(Finder f) async {
          await tester.ensureVisible(f);
          await tester.pumpAndSettle();
          await tester.tap(f);
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
        }

        // Never set: always open, and nothing to save.
        expect(find.text('Kapalı: her zaman açık sayılırsınız.'), findsOneWidget);
        expect(find.text('Kaydet'), findsNothing);
        await tapAt(find.byType(Switch).first);
        // First time: Monday to Friday, 09:00–18:00.
        expect(find.text('09:00'), findsNWidgets(5));
        expect(find.text('Kaydedilmemiş değişiklikler var'), findsOneWidget);
        await tester.enterText(find.byType(TextField).first, 'Mesai dışındayız.');
        await tapAt(find.byType(Switch).last);
        await tester.enterText(find.widgetWithText(TextField, 'Acil olanlarda ilk yanıt (isteğe bağlı)'), '15');
        // A holiday from the calendar.
        FocusManager.instance.primaryFocus?.unfocus();
        await tester.pumpAndSettle();
        await tapAt(find.text('Gün ekle'));
        final ok = find.widgetWithText(TextButton, 'OK');
        // Next month: late in this one the 28th is over and cannot be chosen.
        await tapAt(find.byIcon(Icons.chevron_right).last);
        await tapAt(find.text('28').last);
        await tapAt(ok);
        expect(find.byType(InputChip), findsOneWidget);
        await tapAt(find.text('Kaydet'));
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pumpAndSettle();
        // Saved: the bar goes.
        expect(find.text('Kaydet'), findsNothing);
        final u = sent.lastWhere((x) => x['m'] == 'support.ws.update');
        expect(u['ws'], 7);
        final st = u['settings'] as Map;
        expect(st['timezone'], 'Europe/Istanbul');
        final hours = st['hours'] as Map;
        expect((hours['days'] as Map)['mon'], [['09:00', '18:00']]);
        expect((hours['days'] as Map)['sun'], isEmpty);
        expect((hours['holidays'] as List).single, matches(r'^\d{4}-\d\d-28$'));
        expect(hours['auto_reply'], 'Mesai dışındayız.');
        final sl = st['sla'] as Map;
        expect(sl['enabled'], isTrue);
        expect(sl['default'], {'first': 60, 'next': 120, 'resolve': 1440});
        expect(sl['urgent'], {'first': 15});
        expect(sl.containsKey('high'), isFalse);
        // The server's answer is what the page opens with next time.
        expect((s.support.workspaces.first.settings['hours'] as Map)['auto_reply'], 'Mesai dışındayız.');
        await tester.pumpWidget(const SizedBox());
      });
    }

    for (final size in const [Size(320, 568), Size(1440, 900)]) {
      testWidgets('rules ${size.width.toInt()}: the list, a new rule built and sent, last runs', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        await openSection(tester, 'Otomasyon kuralları');
        expect(find.text('İadeler'), findsOneWidget);
        expect(find.textContaining('Yeni konuşma açılınca'), findsWidgets);
        // Last runs: what ran, what was skipped and why.
        await tester.tap(find.descendant(of: find.widgetWithText(Card, 'İadeler'), matching: find.byTooltip('Diğer işlemler')));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Son çalışmalar'));
        await tester.pump();
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.textContaining('uygun temsilci yoktu'), findsOneWidget);
        expect(find.textContaining('saatte en çok 3 kez'), findsOneWidget);
        await tester.tap(find.text('Kapat').last);
        await tester.pumpAndSettle();
        await tester.ensureVisible(find.text('Yeni kural'));
        await tester.pumpAndSettle();
        // A new rule: when the customer writes, if the message contains "fatura", add a label and a note.
        await tester.tap(find.text('Yeni kural'));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        await tester.tap(find.text('Kaydet').last);
        await tester.pump();
        expect(find.text('Kurala bir ad verin.'), findsOneWidget);
        await tester.enterText(find.widgetWithText(TextField, 'Kural adı'), 'Faturalar');
        await tester.tap(find.text('Yeni konuşma açılınca').last);
        await tester.pumpAndSettle();
        await tester.tap(find.text('Müşteri her yazdığında').last);
        await tester.pumpAndSettle();
        await tester.tap(find.text('Koşul ekle'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Mesaj').last);
        await tester.pumpAndSettle();
        await tester.enterText(find.widgetWithText(TextField, 'Sözcükler'), 'fatura, makbuz ,');
        final add = find.text('Eylem ekle');
        await tester.ensureVisible(add);
        await tester.pumpAndSettle();
        await tester.tap(add);
        await tester.pumpAndSettle();
        await tester.tap(find.text('Etiket ekle').last);
        await tester.pumpAndSettle();
        await tester.enterText(find.widgetWithText(TextField, 'Etiketler'), 'fatura');
        await tester.ensureVisible(add);
        await tester.pumpAndSettle();
        await tester.tap(add);
        await tester.pumpAndSettle();
        await tester.tap(find.text('Ata').last);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        await tester.tap(find.text('Kaydet').last);
        await tester.pump(const Duration(milliseconds: 10));
        await tester.pump();
        final c = sent.lastWhere((x) => x['m'] == 'support.rule.create');
        expect(c['ws'], 7);
        expect(c['name'], 'Faturalar');
        expect(c['trigger'], 'msg.in');
        expect(c['match'], 'all');
        expect(c['conditions'], [
          {'field': 'text', 'op': 'contains', 'value': ['fatura', 'makbuz']}
        ]);
        expect(c['actions'], [
          {'type': 'label_add', 'labels': ['fatura']},
          {'type': 'assign', 'auto': true, 'max': null},
        ]);
        expect(c['stop'], isFalse);
        await tester.pumpWidget(const SizedBox());
      });
    }

    testWidgets('editing a rule sends back what was not touched', (tester) async {
      final (a, s) = app();
      await tester.runAsync(() => a.supportLoad(s));
      await pump(tester, a, s, const Size(1440, 900), 1);
      await openSection(tester, 'Otomasyon kuralları');
      await tester.tap(find.text('İadeler'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.tap(find.text('Kaydet').last);
      await tester.pump(const Duration(milliseconds: 10));
      await tester.pump();
      final u = sent.lastWhere((x) => x['m'] == 'support.rule.update');
      expect(u['rule'], 1);
      expect(u['stop'], isTrue);
      expect(u['conditions'], [
        {'field': 'text', 'op': 'contains', 'value': ['iade']},
        {'field': 'inbox', 'op': 'in', 'value': [1]},
      ]);
      expect(u['actions'], [
        {'type': 'team', 'team': 3},
        {'type': 'assign', 'auto': true, 'max': 5},
        {'type': 'reply', 'canned': 1},
      ]);
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('satisfaction survey: the window saves the switch and the question; ratings show', (tester) async {
      final (a, s) = app();
      await tester.runAsync(() => a.supportLoad(s));
      await pump(tester, a, s, const Size(320, 568), 1.3);
      await openSection(tester, 'Memnuniyet anketi');
      await tester.ensureVisible(find.byType(Switch));
      await tester.pumpAndSettle();
      await tester.tap(find.byType(Switch));
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byType(TextField));
      await tester.enterText(find.byType(TextField), '  Bizi puanlar mısınız?  ');
      await tester.pumpAndSettle();
      // The preview shows the question as typed.
      expect(find.text('Bizi puanlar mısınız?'), findsOneWidget);
      // Leaving with unsaved changes asks first.
      await tester.tap(find.byType(BackButton));
      await tester.pumpAndSettle();
      expect(find.text('Kaydetmeden çık'), findsOneWidget);
      await tester.tap(find.text('Vazgeç'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.tap(find.text('Kaydet').last);
      await tester.pump(const Duration(milliseconds: 10));
      await tester.pump();
      final u = sent.lastWhere((x) => x['m'] == 'support.ws.update');
      expect(u['settings'], {
        'csat': {'enabled': true, 'message': 'Bizi puanlar mısınız?'}
      });
      await tester.pumpWidget(const SizedBox());
    });

    for (final size in const [Size(320, 568), Size(1440, 900)]) {
      testWidgets('reports ${size.width.toInt()}: figures, chart and table, filters', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        await openSection(tester, 'Raporlar');
        final req = sent.lastWhere((x) => x['m'] == 'support.report');
        expect((req['to'] as int) - (req['from'] as int), inInclusiveRange(30 * 86400000 - 3600000, 30 * 86400000 + 3600000));
        expect(find.text('42'), findsWidgets);
        expect(find.text('12 dk'), findsWidgets);
        expect(find.text('%90'), findsOneWidget);
        expect(find.text('4,3 / 5'), findsOneWidget);
        // The daily numbers as a table too.
        final toggle = find.byTooltip('Tablo olarak göster');
        await tester.ensureVisible(toggle);
        await tester.pumpAndSettle();
        await tester.tap(toggle);
        await tester.pumpAndSettle();
        expect(find.text('2026-12-21'), findsOneWidget);
        expect(tester.takeException(), isNull);
        // Filters ask again, with the filter.
        await tester.ensureVisible(find.text('7 gün'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('7 gün'));
        await tester.pump();
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pumpAndSettle();
        final r7 = sent.lastWhere((x) => x['m'] == 'support.report');
        expect((r7['to'] as int) - (r7['from'] as int), inInclusiveRange(7 * 86400000 - 3600000, 7 * 86400000 + 3600000));
        expect(tester.takeException(), isNull);
        await tester.pumpWidget(const SizedBox());
      });
    }

    testWidgets('canned replies are edited in place; deleting asks first', (tester) async {
      final (a, s) = app();
      await tester.runAsync(() => a.supportLoad(s));
      await pump(tester, a, s, const Size(320, 568), 1.3);
      await openSection(tester, 'Hazır yanıtlar');
      await tester.tap(find.text('/kargo'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.enterText(find.widgetWithText(TextField, 'Kargonuz yolda.'), 'Kargonuz yarın yola çıkıyor.');
      await tester.pump();
      await tester.ensureVisible(find.text('Kaydet'));
      await tester.tap(find.text('Kaydet'));
      await tester.pumpAndSettle();
      final u = sent.lastWhere((x) => x['m'] == 'support.canned.update');
      expect(u['short'], 'kargo');
      expect(u['text'], 'Kargonuz yarın yola çıkıyor.');
      expect(u['canned'], isA<int>());
      await tester.tap(find.byIcon(Icons.delete_outline).first);
      await tester.pumpAndSettle();
      expect(sent.any((x) => x['m'] == 'support.canned.delete'), isFalse);
      await tester.tap(find.text('Kaldır'));
      await tester.pump(const Duration(milliseconds: 10));
      await tester.pumpAndSettle();
      expect(sent.any((x) => x['m'] == 'support.canned.delete'), isTrue);
      await tester.pumpWidget(const SizedBox());
    });

    for (final size in const [Size(320, 568), Size(1024, 768)]) {
      testWidgets('customer details ${size.width.toInt()}: opened from the header, priority changed there', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await tester.runAsync(() => a.supportOpen(s, 1));
        await pump(tester, a, s, size, 1.3);
        await tester.tap(find.byTooltip('Diğer işlemler'));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        await tester.tap(find.text('Müşteri bilgileri'));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        final pr = find.text('Öncelik');
        await tester.ensureVisible(pr);
        await tester.pumpAndSettle();
        await tester.tap(pr);
        await tester.pumpAndSettle();
        await tester.tap(find.text('Acil').last);
        await tester.pump(const Duration(milliseconds: 10));
        await tester.pumpAndSettle();
        final p = sent.lastWhere((x) => x['m'] == 'support.conv.priority');
        expect(p['priority'], 'urgent');
        expect(p['conversation'], 1);
        expect(tester.takeException(), isNull);
        await tester.pumpWidget(const SizedBox());
      });
    }

    for (final sec in const ['Üyeler', 'Ekipler', 'Kanallar', 'Hazır yanıtlar', 'Makrolar', 'Özel alanlar', 'Saklama ve KVKK', 'Otomasyon kuralları', 'Mesai saatleri ve SLA', 'Memnuniyet anketi', 'Raporlar']) {
      for (final size in const [Size(320, 568), Size(900, 600)]) {
        testWidgets('manage: $sec fits ${size.width.toInt()} with 1.5× text', (tester) async {
          final (a, s) = app();
          await tester.runAsync(() => a.supportLoad(s));
          await pump(tester, a, s, size, 1.5);
          await openSection(tester, sec);
          await tester.pumpWidget(const SizedBox());
        });
      }
    }

    testWidgets('a question in its channel says where answers go; only the workspace\'s people get the way there', (tester) async {
      final (a, s) = app();
      await tester.runAsync(() => a.supportLoad(s));
      a.select('a', '#depo');
      a.openThread = ThreadState(accountId: 'a', buffer: '#depo', rootId: '9');
      Future<void> card(int ws) async {
        await tester.pumpWidget(AppScope(state: a, child: MaterialApp(locale: const Locale('tr'), localizationsDelegates: AppLocalizations.localizationsDelegates, supportedLocales: AppLocalizations.supportedLocales, home: Scaffold(body: SupportAskCard(ask: {'ws': ws, 'conversation': 2})))));
        await tester.pump();
      }

      await card(99);
      expect(find.textContaining('iç not olarak kaydedilir'), findsOneWidget);
      expect(find.text('Konuşmayı aç'), findsNothing);
      await card(7);
      await tester.tap(find.text('Konuşmayı aç'));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      expect((a.selectedBuffer, s.support.openConv, a.openThread), ('~support', 2, null));
      await tester.pumpWidget(const SizedBox());
      await tester.pump(const Duration(seconds: 40));
    });

    for (final size in const [Size(320, 568), Size(1440, 900)]) {
      testWidgets('asking the team ${size.width.toInt()}: only readable channels, what is written goes, answers show where they came from', (tester) async {
        final (a, s) = app();
        for (final (n, k, enc) in [('#depo', 'text', false), ('#gizli', 'text', true), ('#ses', 'voice', false)]) {
          final b = s.buffer(n)..kind = k;
          if (enc) b.e2eeChannel = {'id': 'x'};
        }
        final base = a.debugCore!;
        var refuse = true;
        a.debugCore = (cmd) {
          if (cmd['m'] != 'support.conv.ask') return base(cmd);
          final p = (cmd['p'] as Map).cast<String, dynamic>();
          sent.add({'m': 'support.conv.ask', ...p});
          final no = refuse;
          refuse = false;
          Future<void>.delayed(Duration.zero, () => a.debugMagnupReply(s, cmd['req'] as int, no ? const {} : {'chat': 90, 'message': {..._msg(20, 1, 'note', p['text'] as String, author: 'deniz'), 'ask': {'channel': '#depo', 'chat': 90, 'root': 90, 'answer': false, 'gone': false, 'files_left': 0}}}, err: no ? {'code': 'forbidden', 'msg': 'Burada yazamazsınız', 'key': 'error.cannot_write_here'} : null));
          return {'ok': true};
        };
        await tester.runAsync(() => a.supportLoad(s));
        await tester.runAsync(() => a.supportOpen(s, 1));
        await pump(tester, a, s, size, 1.3);
        if (size.width > 600) {
          await tester.tap(find.byTooltip('Ekibe sor'));
        } else {
          await tester.tap(find.byTooltip(l10n.supportMore));
          await tester.pumpAndSettle();
          await tester.tap(find.text('Ekibe sor'));
        }
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.text('#gizli'), findsNothing);
        expect(find.text('#ses'), findsNothing);
        expect(find.textContaining('#depo kanalındaki herkes görür'), findsOneWidget);
        final ask = find.descendant(of: find.byType(AlertDialog), matching: find.byType(TextField));
        await tester.ensureVisible(find.text('Müşterinin son mesajını ekle'));
        await tester.enterText(ask, 'Nerede bu?');
        await tester.pump();
        await tester.ensureVisible(find.text('Müşterinin son mesajını ekle'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Müşterinin son mesajını ekle'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Sor'));
        Future<void> settled() async {
          await tester.pump();
          await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
        }

        await settled();
        expect(find.text('Burada yazamazsınız'), findsOneWidget, reason: 'the question stays to be sent elsewhere');
        await tester.tap(find.text('Sor'));
        await settled();
        final q = sent.lastWhere((x) => x['m'] == 'support.conv.ask');
        expect((q['channel'], q['text'], q['conversation'], q.containsKey('files')), ('#depo', 'Nerede bu?\n\n“Merhaba, siparişim nerede?”', 1, false));
        expect(s.support.askChannel, '#depo');
        a.debugMagnupEvent(s, 'support.msg.new', {'ws': 7, 'message': {..._msg(21, 1, 'note', 'Rafta', author: 'ali'), 'ask': {'channel': '#depo', 'chat': 91, 'root': 90, 'answer': true, 'gone': false, 'files_left': 2}}});
        await settled();
        expect(find.textContaining('#depo yanıtı · @ali'), findsOneWidget);
        expect(find.text('2 dosya alınamadı; kanalda duruyor'), findsOneWidget);
        a.debugMagnupEvent(s, 'support.msg.updated', {'ws': 7, 'message': {..._msg(21, 1, 'note', '', author: 'ali'), 'ask': {'channel': '#depo', 'chat': 91, 'root': 90, 'answer': true, 'gone': true, 'files_left': 0}}});
        await settled();
        expect(find.text('Kanalda silindi'), findsOneWidget);
        await tester.pumpWidget(const SizedBox());
        await tester.pump(const Duration(seconds: 40));
      });
    }

    testWidgets('a reply and a note go out as what they are; / offers canned replies', (tester) async {
      final (a, s) = app();
      await tester.runAsync(() => a.supportLoad(s));
      await tester.runAsync(() => a.supportOpen(s, 1));
      await pump(tester, a, s, const Size(1440, 900), 1);
      await tester.enterText(find.byType(TextField), '/kar');
      await tester.pump();
      await tester.tap(find.text('/kargo'));
      await tester.pump();
      expect(find.widgetWithText(TextField, 'Kargonuz yolda.'), findsOneWidget);
      await tester.tap(find.byTooltip('Gönder'));
      await tester.pump(const Duration(milliseconds: 10));
      await tester.pump();
      final reply = sent.lastWhere((x) => x['m'] == 'support.msg.send');
      expect(reply['kind'], 'reply');
      expect(reply['text'], 'Kargonuz yolda.');
      await tester.tap(find.descendant(of: find.byType(SegmentedButton<bool>), matching: find.byIcon(Icons.lock_outline)));
      await tester.pump();
      await tester.enterText(find.byType(TextField), 'iç bilgi');
      await tester.pump();
      // No canned suggestions in a note.
      await tester.tap(find.byTooltip('Gönder'));
      await tester.pump(const Duration(milliseconds: 10));
      await tester.pump();
      final note = sent.lastWhere((x) => x['m'] == 'support.msg.send');
      expect(note['kind'], 'note');
      expect(note['ws'], 7);
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
    });

    Future<void> rest(WidgetTester tester) async {
      await tester.pump();
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
    }

    Future<void> done(WidgetTester tester) async {
      await tester.pumpWidget(const SizedBox());
      await tester.pump(const Duration(seconds: 40));
    }

    for (final size in const [Size(320, 568), Size(1440, 900)]) {
      final w = size.width.toInt();
      testWidgets('finding $w: words and filters go to the server, several are resolved at once', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        Map<String, dynamic> list() => sent.lastWhere((x) => x['m'] == 'support.conv.list');
        await tester.tap(find.byTooltip('Ara'));
        await rest(tester);
        await tester.enterText(find.byType(TextField).first, 'kargom nerede');
        await tester.pump(const Duration(milliseconds: 400));
        await rest(tester);
        expect(list()['q'], 'kargom nerede');
        await tester.tap(find.byTooltip('Aramayı kapat'));
        await rest(tester);
        expect(list().containsKey('q'), isFalse);

        await tester.tap(find.byTooltip('Süz'));
        await rest(tester);
        await tester.ensureVisible(find.text('Etiket'));
        await tester.tap(find.ancestor(of: find.text('Etiket'), matching: find.byWidgetPredicate((w) => w is DropdownButtonFormField<String?>)));
        await rest(tester);
        await tester.tap(find.text('kargo (4)').last);
        await rest(tester);
        await tester.ensureVisible(find.text('Beni anan notlar'));
        await tester.tap(find.text('Beni anan notlar'));
        await tester.tap(find.text('Uygula'));
        await rest(tester);
        expect(list()['label'], 'kargo');
        expect(list()['mentioned'], true);
        expect(find.descendant(of: find.byType(Badge), matching: find.text('2')), findsWidgets);

        await tester.longPress(find.text('Ayşe Yılmaz').first);
        await rest(tester);
        expect(find.text('1 seçili'), findsOneWidget);
        await tester.tap(find.text('Hepsini seç'));
        await rest(tester);
        await tester.tap(find.byTooltip('Çöz').first);
        await rest(tester);
        final bulk = sent.lastWhere((x) => x['m'] == 'support.conv.bulk');
        expect(bulk['do'], 'status');
        expect(bulk['status'], 'resolved');
        expect((bulk['conversations'] as List).toSet(), {1, 2});
        expect(s.support.chosen, isNull);
        await done(tester);
      });

      testWidgets('customers $w: the record, its earlier conversations, joined with another', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        await tester.tap(find.byTooltip('Liste işlemleri'));
        await rest(tester);
        await tester.tap(find.text('Müşteriler'));
        await rest(tester);
        await tester.tap(find.text('Ayşe Demir').first);
        await rest(tester);
        expect(find.textContaining('#44'), findsOneWidget);
        await tester.tap(find.byTooltip('Müşteri işlemleri'));
        await rest(tester);
        await tester.tap(find.text('Başka kayıtla birleştir'));
        await rest(tester);
        await tester.tap(find.text('Ayşe D.').last);
        await rest(tester);
        expect(sent.any((x) => x['m'] == 'support.contact.merge'), isFalse, reason: 'asks first');
        await tester.tap(find.text('Birleştir'));
        await rest(tester);
        final j = sent.lastWhere((x) => x['m'] == 'support.contact.merge');
        expect([j['into'], j['from']], [10, 11]);
        // An earlier conversation opens on the page behind.
        await tester.pump(const Duration(seconds: 6)); // the notice at the bottom goes
        await rest(tester);
        await tester.ensureVisible(find.textContaining('#44'));
        await rest(tester);
        await tester.tap(find.textContaining('#44'));
        await rest(tester);
        expect(s.support.openConv, 44);
        expect(find.text('Müşteriler'), findsNothing);
        await done(tester);
      });

      testWidgets('daily tools $w: a colleague named in a note, a macro run, an answer given meanwhile', (tester) async {
        final (a, s) = app();
        final base = a.debugCore!;
        var taken = true;
        a.debugCore = (cmd) {
          final p = cmd['p'];
          if (cmd['m'] == 'support.msg.send' && (p as Map)['seen'] != null && taken) {
            taken = false;
            sent.add({'m': 'conflict', ...p.cast<String, dynamic>()});
            Future<void>.delayed(Duration.zero, () => a.debugMagnupReply(s, cmd['req'] as int, const {}, err: {'code': 'conflict', 'msg': '@ece bu arada yanıt verdi', 'key': 'error.support_answered'}));
            return {'ok': true};
          }
          return base(cmd);
        };
        await tester.runAsync(() => a.supportLoad(s));
        await tester.runAsync(() => a.supportOpen(s, 1));
        await pump(tester, a, s, size, 1.3);
        final box = find.byType(TextField).last;
        await tester.enterText(box, 'Merhaba');
        await tester.pump();
        await tester.tap(find.byTooltip('Gönder'));
        await rest(tester);
        expect(sent.last['m'], 'conflict');
        expect(find.textContaining('@ece bu arada yanıt verdi'), findsOneWidget);
        expect(tester.widget<TextField>(box).controller!.text, 'Merhaba', reason: 'nothing written is lost');
        await tester.tap(find.text('Yine de gönder'));
        await rest(tester);
        final again = sent.lastWhere((x) => x['m'] == 'support.msg.send');
        expect(again.containsKey('seen'), isFalse);
        expect(again['text'], 'Merhaba');
        expect(sent.any((x) => x['m'] == 'support.conv.typing'), isTrue);

        await tester.tap(find.byTooltip('Makrolar'));
        await rest(tester);
        await tester.tap(find.text('Kargo kapanışı'));
        await rest(tester);
        expect(sent.lastWhere((x) => x['m'] == 'support.macro.run')['conversation'], 1);

        await tester.tap(find.descendant(of: find.byType(SegmentedButton<bool>), matching: find.byIcon(Icons.lock_outline)));
        await rest(tester);
        await tester.enterText(box, 'bakar mısın @ec');
        await rest(tester);
        await tester.tap(find.text('@ece').last);
        await rest(tester);
        expect(tester.widget<TextField>(box).controller!.text, 'bakar mısın @ece ');
        await done(tester);
      });

      testWidgets('owner\'s choices $w: who sees a channel, a signed site, a field, how long things stay', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        await openSection(tester, 'Kanallar');
        final more = find.byTooltip('Diğer işlemler').at(1);
        await tester.ensureVisible(more);
        await tester.tap(more);
        await rest(tester);
        await tester.tap(find.text('Kimler görebilir'));
        await rest(tester);
        await tester.tap(find.text('Yalnız seçtiklerim'));
        await rest(tester);
        await tester.ensureVisible(find.text('İade').last);
        await tester.tap(find.text('İade').last);
        await rest(tester);
        await tester.tap(find.text('Kaydet'));
        await rest(tester);
        final acc = sent.lastWhere((x) => x['m'] == 'support.inbox.access');
        expect([acc['restricted'], acc['teams'], acc['users']], [true, [3], <String>[]]);
        final site = find.byTooltip('Diğer işlemler').at(4);
        await tester.ensureVisible(site);
        await rest(tester);
        await tester.tap(site);
        await rest(tester);
        await tester.tap(find.text('İmzalı müşteri kimliği'));
        await rest(tester);
        await tester.tap(find.text('Anahtar oluştur'));
        await rest(tester);
        expect(find.text('gizli_bir_kez'), findsOneWidget);
        await tester.tap(find.text('Kapat').last);
        await rest(tester);
        await done(tester);
      });

      testWidgets('keeping $w: shorter asks first, then is saved', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        await openSection(tester, 'Saklama ve KVKK');
        await tester.ensureVisible(find.text('1 yıl'));
        await tester.tap(find.text('1 yıl'));
        await rest(tester);
        await tester.tap(find.text('Kaydet'));
        await rest(tester);
        expect(sent.any((x) => x['m'] == 'support.ws.update'), isFalse, reason: 'asks first');
        await tester.tap(find.text('Kaydet ve sil'));
        await rest(tester);
        expect((sent.lastWhere((x) => x['m'] == 'support.ws.update')['settings'] as Map)['keep_days'], 365);
        await done(tester);
      });
    }

    testWidgets('the keyboard moves, replies and resolves; letters typed into a box stay letters', (tester) async {
      final (a, s) = app();
      await tester.runAsync(() => a.supportLoad(s));
      await pump(tester, a, s, const Size(1440, 900), 1);
      Future<void> key(LogicalKeyboardKey k, [String? c]) async {
        await tester.sendKeyEvent(k, character: c);
        await rest(tester);
      }

      await key(LogicalKeyboardKey.keyJ, 'j');
      expect(s.support.openConv, 1);
      await key(LogicalKeyboardKey.keyJ, 'j');
      expect(s.support.openConv, 2);
      await key(LogicalKeyboardKey.keyK, 'k');
      expect(s.support.openConv, 1);
      await key(LogicalKeyboardKey.keyE, 'e');
      expect(sent.lastWhere((x) => x['m'] == 'support.conv.status')['status'], 'resolved');
      await key(LogicalKeyboardKey.keyR, 'r');
      final before = sent.length;
      await key(LogicalKeyboardKey.keyJ, 'j');
      expect(s.support.openConv, 1, reason: 'the box has the keyboard');
      expect(sent.length, before);
      await key(LogicalKeyboardKey.escape);
      await key(LogicalKeyboardKey.escape);
      expect(s.support.openConv, isNull);
      await key(LogicalKeyboardKey.slash, '/');
      expect(find.byTooltip('Aramayı kapat'), findsOneWidget);
      await done(tester);
    });

    for (final size in const [Size(320, 568), Size(1440, 900)]) {
      testWidgets('mine ${size.width.toInt()}: my state, a saved view, a rule for who waits', (tester) async {
        final (a, s) = app();
        await tester.runAsync(() => a.supportLoad(s));
        await pump(tester, a, s, size, 1.3);
        await tester.tap(find.byTooltip('Liste işlemleri'));
        await rest(tester);
        await tester.tap(find.text('Uzakta'));
        await rest(tester);
        expect(sent.lastWhere((x) => x['m'] == 'support.member.availability')['availability'], 'away');
        await tester.tap(find.byTooltip('Süz'));
        await rest(tester);
        await tester.ensureVisible(find.text('Beni anan notlar'));
        await tester.tap(find.text('Beni anan notlar'));
        await tester.ensureVisible(find.text('Görünüm olarak kaydet'));
        await rest(tester);
        await tester.tap(find.text('Görünüm olarak kaydet'));
        await rest(tester);
        await tester.enterText(find.byType(TextField).last, 'Anıldıklarım');
        await tester.pump();
        await tester.tap(find.widgetWithText(FilledButton, 'Kaydet').last);
        await rest(tester);
        final v = (sent.lastWhere((x) => x['m'] == 'support.member.views' && x['views'] != null)['views'] as List).single as Map;
        expect([v['name'], v['filter'], v['mentioned']], ['Anıldıklarım', 'mine', true]);
        await tester.tap(find.text('Uygula'));
        await rest(tester);
        expect(find.widgetWithText(ChoiceChip, 'Anıldıklarım'), findsOneWidget);
        await tester.tap(find.widgetWithText(ChoiceChip, 'Anıldıklarım'));
        await rest(tester);
        expect(s.support.mentioned, isFalse, reason: 'a second tap leaves the view');

        await openSection(tester, 'Otomasyon kuralları');
        await tester.tap(find.text('Yeni kural').first);
        await rest(tester);
        await tester.enterText(find.byType(TextField).first, 'Bekleyenler');
        await tester.tap(find.byType(DropdownButtonFormField<String>).first);
        await rest(tester);
        await tester.tap(find.text('Müşteri yanıt beklerken').last);
        await rest(tester);
        await tester.enterText(find.byType(TextField).at(1), '45');
        await tester.ensureVisible(find.text('Eylem ekle').last);
        await rest(tester);
        await tester.tap(find.text('Eylem ekle').last);
        await rest(tester);
        await tester.tap(find.text('Öncelik ver').last);
        await rest(tester);
        await tester.tap(find.text('Kaydet').last);
        await rest(tester);
        final r = sent.lastWhere((x) => x['m'] == 'support.rule.create');
        expect([r['trigger'], r['after']], ['conv.waiting', 45]);
        await done(tester);
      });
    }

    testWidgets('a logo is made small enough to keep', (tester) async {
      await tester.runAsync(() async {
        final rec = ui.PictureRecorder();
        Canvas(rec).drawRect(const Rect.fromLTWH(0, 0, 900, 500), Paint()..color = const Color(0xFF1D4ED8));
        final img = await rec.endRecording().toImage(900, 500);
        final out = await supportLogo((await img.toByteData(format: ui.ImageByteFormat.png))!.buffer.asUint8List());
        expect(out, startsWith('data:image/png;base64,iVBOR'));
        expect(out!.length, lessThan(40000));
        expect(await supportLogo(Uint8List.fromList([1, 2, 3])), isNull);
      });
    });
  });
}
