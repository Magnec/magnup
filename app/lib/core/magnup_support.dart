// The support centre on Magnup servers (5.0, karar 0062, PROTOCOL §41): loading the
// account's workspaces and conversations, acting on them, and the `support.*` events.
// The data lives in `AccountSession.support` (support_model.dart).

part of 'app_state.dart';

extension MagnupSupport on AppState {
  bool supportAvailable(AccountSession s) => s.isMagnup && (s.serverInfo?['features'] is List && (s.serverInfo!['features'] as List).contains('support'));

  /// After `ready`: the workspaces and invitations, then the selected workspace's list.
  Future<void> supportLoad(AccountSession s) async {
    if (!supportAvailable(s)) return;
    final r = await mreq(s.info.id, 'support.ws.list');
    if (!r.ok) return;
    final sp = s.support;
    sp.workspaces = [for (final w in supportMaps(r.r['workspaces'])) SupportWs.fromJson(w)];
    sp.invites = [for (final i in supportMaps(r.r['invites'])) SupportInvite.fromJson(i)];
    if (sp.ws == null) {
      sp.clearWorkspace();
      sp.wsId = sp.workspaces.firstOrNull?.id;
    }
    changed();
    if (sp.wsId != null) await supportOpenWs(s, sp.wsId!);
  }

  Future<void> supportOpenWs(AccountSession s, int ws) async {
    final sp = s.support;
    if (sp.wsId != ws) {
      sp.clearWorkspace();
      sp.wsId = ws;
    }
    changed();
    final id = s.info.id;
    final results = await Future.wait([
      mreq(id, 'support.member.list', {'ws': ws}),
      mreq(id, 'support.canned.list', {'ws': ws}),
      mreq(id, 'support.inbox.list', {'ws': ws}),
      mreq(id, 'support.team.list', {'ws': ws}),
      mreq(id, 'support.macro.list', {'ws': ws}),
      mreq(id, 'support.member.notify', {'ws': ws}),
      mreq(id, 'support.member.views', {'ws': ws}),
    ]);
    if (sp.wsId != ws) return;
    if (results[0].ok) {
      sp.members = [for (final m in supportMaps(results[0].r['members'])) SupportMember.fromJson(m)];
    }
    if (results[2].ok) sp.inboxes = [for (final i in supportMaps(results[2].r['inboxes'])) SupportInbox.fromJson(i)];
    if (results[3].ok) sp.teams = [for (final t in supportMaps(results[3].r['teams'])) SupportTeam.fromJson(t)];
    if (results[4].ok) sp.macros = [for (final m in supportMaps(results[4].r['macros'])) SupportMacro.fromJson(m)];
    if (results[6].ok) sp.views = supportMaps(results[6].r['views']);
    if (results[5].ok) sp.notify = supportMap(results[5].r['notify']) ?? {};
    if (results[1].ok) {
      sp.canned = [for (final c in supportMaps(results[1].r['canned'])) SupportCanned.fromJson(c)];
    }
    await supportReload(s);
  }

  Map<String, dynamic> _supportQuery(AccountSession s) {
    final sp = s.support;
    return {
      'ws': sp.wsId,
      'status': sp.status,
      if (sp.filter == SupportFilter.mine) 'assignee': 'me',
      if (sp.filter == SupportFilter.unassigned) 'assignee': 'none',
      if (sp.byTeam != null) 'team': sp.byTeam,
      if (sp.byInbox != null) 'inbox': sp.byInbox,
      if (sp.byLabel != null) 'label': sp.byLabel,
      if (sp.byPriority != null) 'priority': sp.byPriority,
      if (sp.mentioned) 'mentioned': true,
      if (sp.query.isNotEmpty) 'q': sp.query,
    };
  }

  /// The conversation list again, for the current filter.
  Future<void> supportReload(AccountSession s) async {
    final sp = s.support;
    final ws = sp.wsId;
    if (ws == null) return;
    sp.loading = true;
    changed();
    final r = await mreq(s.info.id, 'support.conv.list', _supportQuery(s));
    if (sp.wsId != ws) return;
    sp.loading = false;
    if (r.ok) {
      sp.error = null;
      final kept = sp.openConv == null ? null : sp.conv(sp.openConv!);
      sp.convs = [for (final c in supportMaps(r.r['conversations'])) SupportConv.fromJson(c)];
      sp.more = r.r['more'] == true;
      // The open conversation stays until left, though the list no longer has it (just taken,
      // resolved…); its own events keep it current, and here it is asked for again.
      if (kept != null && sp.openConv == kept.id && sp.conv(kept.id) == null) {
        sp.convs.insert(0, kept);
        unawaited(supportAct(s, 'support.conv.get', {'conversation': kept.id}));
      }
      if (r.r['waiting'] is List) {
        sp.waiting.clear();
        for (final w in supportMaps(r.r['waiting'])) {
          final id = w['conversation'], n = w['unread'];
          if (id is num && n is num) sp.waiting[id.toInt()] = SupportWaiting(mine: w['mine'] == true, unread: n.toInt());
        }
      }
    } else {
      sp.error = r.message;
    }
    changed();
    final pending = sp.pendingOpen;
    if (pending != null) {
      sp.pendingOpen = null;
      await _supportFetchOpen(s, pending);
    }
  }

  /// Opens a conversation that may not be in the filtered list (someone else's, resolved…).
  Future<void> _supportFetchOpen(AccountSession s, int conv) async {
    final sp = s.support;
    final ws = sp.wsId;
    if (sp.conv(conv) == null) {
      final g = await mreq(s.info.id, 'support.conv.get', {'ws': ws, 'conversation': conv});
      if (!g.ok || sp.wsId != ws) return;
      final j = supportMap(g.r['conversation']);
      if (j == null) return;
      if (sp.conv(conv) == null) sp.convs.insert(0, SupportConv.fromJson(j));
    }
    await supportOpen(s, conv);
  }

  /// A notification was clicked: the Support page, at its conversation if it names one
  /// (`c<id>`, [_supportEvent] and the push message write it so).
  void supportShow(AccountSession s, String? msgid) {
    select(s.info.id, '~support');
    final conv = int.tryParse((msgid ?? '').replaceFirst('c', ''));
    if (conv == null) return;
    if (s.support.ws == null || s.support.loading) {
      s.support.pendingOpen = conv;
    } else if (s.support.convs.isEmpty) {
      // Perhaps never loaded: the list first, or its answer would drop the one opened.
      s.support.pendingOpen = conv;
      unawaited(supportReload(s));
    } else {
      unawaited(_supportFetchOpen(s, conv));
    }
  }

  Future<void> supportMore(AccountSession s) async {
    final sp = s.support;
    final last = sp.convs.lastOrNull;
    if (last == null || !sp.more || sp.loading) return;
    sp.loading = true;
    final r = await mreq(s.info.id, 'support.conv.list', {..._supportQuery(s), 'before': [last.updated, last.id]});
    sp.loading = false;
    if (r.ok) {
      final known = {for (final c in sp.convs) c.id};
      sp.convs.addAll([
        for (final c in supportMaps(r.r['conversations']))
          if (!known.contains(SupportConv.fromJson(c).id)) SupportConv.fromJson(c)
      ]);
      sp.more = r.r['more'] == true;
    }
    changed();
  }

  void supportSetFilter(AccountSession s, {SupportFilter? filter, String? status}) {
    if (filter != null) s.support.filter = filter;
    if (status != null) s.support.status = status;
    // Another list: the open conversation is left with the old one.
    s.support.openConv = null;
    s.support.chosen = null;
    unawaited(supportReload(s));
  }

  /// Opens a conversation: its latest messages, and marks it read.
  Future<void> supportOpen(AccountSession s, int? conv) async {
    final sp = s.support;
    sp.openConv = conv;
    changed();
    if (conv == null) return;
    final r = await mreq(s.info.id, 'support.conv.messages', {'ws': sp.wsId, 'conversation': conv});
    if (sp.openConv != conv) return;
    if (r.ok) {
      sp.messages[conv] = [for (final m in supportMaps(r.r['messages'])) SupportMsg.fromJson(m)];
      sp.moreMessages[conv] = r.r['more'] == true;
    }
    changed();
    unawaited(supportMarkRead(s, conv));
  }

  Future<void> supportOlder(AccountSession s, int conv) async {
    final sp = s.support;
    final list = sp.messages[conv];
    if (list == null || list.isEmpty || sp.moreMessages[conv] != true) return;
    final r = await mreq(s.info.id, 'support.conv.messages', {'ws': sp.wsId, 'conversation': conv, 'before': list.first.id});
    if (!r.ok) return;
    final older = [for (final m in supportMaps(r.r['messages'])) SupportMsg.fromJson(m)];
    sp.messages[conv] = [...older, ...list];
    sp.moreMessages[conv] = r.r['more'] == true;
    changed();
  }

  Future<void> supportMarkRead(AccountSession s, int conv) async {
    for (final n in notifications) {
      if (n.accountId == s.info.id && n.buffer == '~support' && n.msgid == 'c$conv') n.read = true;
    }
    if ((s.support.conv(conv)?.unread ?? 0) == 0 && !s.support.waiting.containsKey(conv)) return;
    s.support.markRead(conv);
    changed();
    await mreq(s.info.id, 'support.conv.read', {'ws': s.support.wsId, 'conversation': conv});
  }

  /// One action on a conversation; the server's answer (and its event) updates the list.
  /// Returns an error to show, or null.
  Future<String?> supportAct(AccountSession s, String method, Map<String, dynamic> params) async {
    final r = await mreq(s.info.id, method, {'ws': s.support.wsId, ...params});
    if (!r.ok) return r.message;
    final j = supportMap(r.r['conversation']);
    if (j != null) {
      s.support.apply('support.conv.updated', {'ws': s.support.wsId, 'conversation': j}, s.nick ?? '');
      changed();
    }
    return null;
  }

  /// Sends a reply or a note. [seen]: the last line on screen; `conflict` in the answer means a
  /// colleague has answered since: (what to show, whether it is that).
  Future<(String?, bool)> supportSend(AccountSession s, int conv, String text, {required bool note, List<String> files = const [], int? seen}) async {
    final r = await mreq(s.info.id, 'support.msg.send', {
      'ws': s.support.wsId,
      'conversation': conv,
      'kind': note ? 'note' : 'reply',
      'text': text,
      if (files.isNotEmpty) 'files': files,
      if (seen != null) 'seen': seen,
    });
    if (!r.ok) return (r.message, r.err['code'] == 'conflict' && seen != null);
    final j = supportMap(r.r['message']);
    if (j != null) {
      s.support.apply('support.msg.new', {'ws': s.support.wsId, 'message': j}, s.nick ?? '', viewing: true);
      changed();
    }
    return (null, false);
  }

  /// Asks the team in a chat channel; what is answered there comes back as notes. The error to
  /// show, or null.
  Future<String?> supportAskTeam(AccountSession s, int conv, String channel, String text, List<String> files) async {
    final r = await mreq(s.info.id, 'support.conv.ask', {'ws': s.support.wsId, 'conversation': conv, 'channel': channel, 'text': text, if (files.isNotEmpty) 'files': files});
    if (!r.ok) return r.message;
    s.support.askChannel = channel;
    final j = supportMap(r.r['message']);
    if (j != null) s.support.apply('support.msg.new', {'ws': s.support.wsId, 'message': j}, s.nick ?? '', viewing: true);
    changed();
    return null;
  }

  /// From a question in a channel to the customer's conversation, whichever workspace it is in.
  Future<void> supportShowIn(AccountSession s, int ws, int conv) async {
    openThread = null; // the question's thread: the answers are notes there
    select(s.info.id, '~support');
    if (s.support.wsId != ws) {
      s.support.pendingOpen = conv;
      await supportOpenWs(s, ws);
    } else {
      supportShow(s, 'c$conv');
    }
  }

  /// Uploads a file for this workspace's customers: (its id, or the error to show).
  Future<(String?, String?)> supportUpload(AccountSession s, String path) async {
    final r = await _mupload(s.info.id, path, 'support:${s.support.wsId}');
    if (!r.ok) return (null, r.message);
    final id = supportMap(r.r['file'])?['id'];
    return id is String ? (id, null) : (null, l10n.uploadFailedErr('?'));
  }

  /// I am writing: said to the others at most every few seconds.
  void supportTyping(AccountSession s, int conv, {required bool note}) {
    final now = DateTime.now().millisecondsSinceEpoch;
    final last = _supportTyped;
    if (last != null && last.$1 == conv && last.$2 == note && now - last.$3 < 3000) return;
    _supportTyped = (conv, note, now);
    unawaited(mreq(s.info.id, 'support.conv.typing', {'ws': s.support.wsId, 'conversation': conv, if (note) 'note': true}));
  }

  /// A customer's record with their earlier conversations: kept in `contacts`; the error, or null.
  Future<String?> supportContact(AccountSession s, int contact) async {
    final ws = s.support.wsId;
    final r = await mreq(s.info.id, 'support.contact.get', {'ws': ws, 'contact': contact});
    if (!r.ok) return r.message;
    final j = supportMap(r.r['contact']);
    if (s.support.wsId == ws && j != null) s.support.contacts[contact] = SupportContact.fromJson(j);
    changed();
    return null;
  }

  /// Reads a customer's record once, for a view that shows it as soon as it is there.
  void supportWantContact(AccountSession s, int contact) {
    final sp = s.support;
    if (contact == 0 || sp.contacts.containsKey(contact) || sp.contactAsked.containsKey(contact)) return;
    sp.contactAsked[contact] = null;
    unawaited(supportContact(s, contact).then((err) {
      if (err == null) {
        sp.contactAsked.remove(contact);
      } else {
        sp.contactAsked[contact] = err;
        changed();
      }
    }));
  }

  /// A page of customers, the most recently active first: (them, whether there are more, error).
  Future<(List<SupportContact>, bool, String?)> supportContacts(AccountSession s, String q, [SupportContact? after]) async {
    final r = await mreq(s.info.id, 'support.contact.list', {'ws': s.support.wsId, if (q.isNotEmpty) 'q': q, if (after != null) 'before': [after.updated, after.id]});
    if (!r.ok) return (const <SupportContact>[], false, r.message);
    return ([for (final c in supportMaps(r.r['contacts'])) SupportContact.fromJson(c)], r.r['more'] == true, null);
  }

  /// Starts choosing several, changes the choice, or ends it (null).
  void supportChoose(AccountSession s, Set<int>? ids) {
    s.support.chosen = ids;
    changed();
  }

  /// Shows the list as a saved view has it.
  void supportView(AccountSession s, Map<String, dynamic> v) {
    s.support.take(v);
    supportSetFilter(s);
  }

  /// Keeps my views: the error to show, or null.
  Future<String?> supportSaveViews(AccountSession s, List<Map<String, dynamic>> views) async {
    final r = await mreq(s.info.id, 'support.member.views', {'ws': s.support.wsId, 'views': views});
    if (!r.ok) return r.message;
    s.support.views = supportMaps(r.r['views']);
    changed();
    return null;
  }

  /// The same change on the chosen conversations: the error to show, or null.
  Future<String?> supportBulk(AccountSession s, String what, Map<String, dynamic> params) async {
    final ids = [...?s.support.chosen];
    var failed = 0;
    for (var i = 0; i < ids.length; i += 100) {
      final r = await mreq(s.info.id, 'support.conv.bulk', {'ws': s.support.wsId, 'conversations': ids.sublist(i, i + 100 > ids.length ? ids.length : i + 100), 'do': what, ...params}, const Duration(seconds: 60));
      if (!r.ok) return r.message;
      failed += supportMaps(r.r['failed']).length;
    }
    s.support.chosen = null;
    await supportReload(s);
    return failed == 0 ? null : l10n.supportBulkFailed(failed);
  }

  /// Opens a conversation from elsewhere (a customer's history).
  Future<void> supportGoTo(AccountSession s, int conv) => _supportFetchOpen(s, conv);

  Future<String?> supportSendTemplate(AccountSession s, int conv, SupportTemplate t, List<String> params) async {
    final r = await mreq(s.info.id, 'support.msg.send', {
      'ws': s.support.wsId,
      'conversation': conv,
      'kind': 'template',
      'template': {'name': t.name, 'language': t.language, 'params': [for (final p in params) p.trim()]},
    });
    if (!r.ok) return r.message;
    final j = supportMap(r.r['message']);
    if (j != null) {
      s.support.apply('support.msg.new', {'ws': s.support.wsId, 'message': j}, s.nick ?? '', viewing: true);
      changed();
    }
    return null;
  }

  Future<String?> supportAnswerInvite(AccountSession s, int ws, bool accept) async {
    final r = await mreq(s.info.id, accept ? 'support.invite.accept' : 'support.invite.decline', {'ws': ws});
    s.support.invites = s.support.invites.where((i) => i.ws != ws).toList();
    changed();
    if (!r.ok) return r.message;
    if (accept) await supportLoad(s);
    return null;
  }

  Future<String?> supportCreateWs(AccountSession s, String name) async {
    final r = await mreq(s.info.id, 'support.ws.create', {'name': name});
    if (!r.ok) return r.message;
    final w = supportMap(r.r['workspace'])?['id'];
    final id = w is num ? w.toInt() : null;
    await supportLoad(s);
    if (id != null) await supportOpenWs(s, id);
    return null;
  }

  /// Saves workspace settings (hours, SLA, time zone); the server's answer replaces them.
  Future<String?> supportSaveSettings(AccountSession s, Map<String, dynamic> settings) async {
    final r = await mreq(s.info.id, 'support.ws.update', {'ws': s.support.wsId, 'settings': settings});
    if (!r.ok) return r.message;
    final w = supportMap(r.r['workspace']);
    if (w != null) s.support.apply('support.ws.updated', {'workspace': w}, s.nick ?? '');
    unawaited(supportReload(s));
    changed();
    return null;
  }

  /// The workspace's automation rules (admins); the error to show, or null.
  Future<String?> supportLoadRules(AccountSession s) async {
    final ws = s.support.wsId;
    final r = await mreq(s.info.id, 'support.rule.list', {'ws': ws});
    if (!r.ok) return r.message;
    if (s.support.wsId == ws) s.support.rules = [for (final m in supportMaps(r.r['rules'])) SupportRule.fromJson(m)];
    changed();
    return null;
  }

  /// The workspace's webhooks and API keys (admins).
  Future<String?> supportLoadApi(AccountSession s) async {
    final ws = s.support.wsId;
    final r = await Future.wait([mreq(s.info.id, 'support.webhook.list', {'ws': ws}), mreq(s.info.id, 'support.key.list', {'ws': ws})]);
    for (final x in r) {
      if (!x.ok) return x.message;
    }
    if (s.support.wsId == ws) {
      s.support.webhooks = [for (final m in supportMaps(r[0].r['webhooks'])) SupportWebhook.fromJson(m)];
      s.support.apiKeys = [for (final m in supportMaps(r[1].r['keys'])) SupportApiKey.fromJson(m)];
      changed();
    }
    return null;
  }

  /// A webhook or key call: (what the server answered, or the error to show).
  Future<(Map<String, dynamic>?, String?)> supportApiCall(AccountSession s, String method, Map<String, dynamic> params) async {
    final ws = s.support.wsId;
    final r = await mreq(s.info.id, method, {'ws': ws, ...params});
    if (!r.ok) return (null, r.message);
    if (s.support.wsId == ws && r.r['keys'] is List) {
      s.support.apiKeys = [for (final m in supportMaps(r.r['keys'])) SupportApiKey.fromJson(m)];
      changed();
    }
    return (r.r, null);
  }

  /// Asks the assistant (`support.ai.…`): (its answer, or the error to show). A model takes
  /// its time.
  Future<(Map<String, dynamic>?, String?)> supportAsk(AccountSession s, String what, Map<String, dynamic> params) async {
    final r = await mreq(s.info.id, 'support.ai.$what', {'ws': s.support.wsId, ...params}, const Duration(seconds: 75));
    return r.ok ? (r.r, null) : (null, r.message);
  }

  /// The workspace's articles: the list again after [method] (list, save or delete).
  Future<String?> supportArticles(AccountSession s, String method, [Map<String, dynamic> params = const {}]) async {
    final ws = s.support.wsId;
    final r = await mreq(s.info.id, 'support.article.$method', {'ws': ws, ...params});
    if (!r.ok) return r.message;
    if (s.support.wsId == ws) s.support.articles = [for (final m in supportMaps(r.r['articles'])) SupportArticle.fromJson(m)];
    changed();
    return null;
  }

  /// A rule's last runs, newest first (null on failure).
  Future<List<SupportRuleRun>?> supportRuleRuns(AccountSession s, int rule) async {
    final r = await mreq(s.info.id, 'support.rule.runs', {'ws': s.support.wsId, 'rule': rule});
    return r.ok ? [for (final m in supportMaps(r.r['runs'])) SupportRuleRun.fromJson(m)] : null;
  }

  /// A report of the open workspace (admins): the report, or the error to show.
  Future<(SupportReport?, String?)> supportReport(AccountSession s, Map<String, dynamic> params) async {
    final r = await mreq(s.info.id, 'support.report', {'ws': s.support.wsId, ...params});
    if (!r.ok) return (null, r.message);
    return (SupportReport.fromJson(r.r), null);
  }

  /// The report's conversations as CSV, saved where downloads go: (where, error).
  Future<(String?, String?)> supportExport(AccountSession s, Map<String, dynamic> params, String fileName) async {
    final r = await mreq(s.info.id, 'support.report.export', {'ws': s.support.wsId, ...params}, const Duration(seconds: 60));
    if (!r.ok) return (null, r.message);
    final csv = r.r['csv'] is String ? r.r['csv'] as String : '';
    // A byte-order mark, so spreadsheet programs read Turkish letters right.
    final where = await plat.saveDownload([0xEF, 0xBB, 0xBF, ...utf8.encode(csv)], fileName, 'text/csv');
    return where == null ? (null, l10n.supportExportFailed) : (where, null);
  }

  /// Any other workspace call (invitations, roles, canned replies…): the error to show, or null.
  Future<String?> supportCall(AccountSession s, String method, Map<String, dynamic> params) async {
    final r = await mreq(s.info.id, method, {'ws': s.support.wsId, ...params});
    return r.ok ? null : r.message;
  }

  void _supportEvent(AccountSession s, String ev, Map<String, dynamic> d) {
    final sp = s.support;
    final viewing = selectedAccount == s.info.id && selectedBuffer == '~support' && appActive;
    final before = sp.wsId;
    final alert = sp.apply(ev, d, s.nick ?? '', viewing: viewing);
    if (ev == 'support.typing') {
      // Nobody says when they stop: it fades.
      final id = d['conversation'];
      Timer(const Duration(milliseconds: 5200), () {
        final t = sp.typing[id];
        if (t != null && DateTime.now().millisecondsSinceEpoch - t.at >= 5000) {
          sp.typing.remove(id);
          changed();
        }
      });
    }
    // Chosen or lost a workspace: load the one now selected.
    if (sp.wsId != before && sp.wsId != null) unawaited(supportOpenWs(s, sp.wsId!));
    // Their name is in the list too.
    if (ev == 'support.contact.updated' && sp.convs.any((c) => c.contactId == supportMap(d['contact'])?['id'])) unawaited(supportReload(s));
    if (ev == 'support.msg.new' && viewing) {
      final cv = supportMap(d['message'])?['conversation'];
      final conv = cv is num ? cv.toInt() : null;
      if (conv != null && conv == sp.openConv) unawaited(supportMarkRead(s, conv));
    }
    if (alert != null) {
      _notify(s, '~support', alert.channel != null ? l10n.supportAnsweredInTitle(alert.title, alert.channel!) : alert.mention ? l10n.supportMentionedTitle(alert.title) : alert.invite ? l10n.supportInvitedTitle(alert.title) : (alert.title.isEmpty ? l10n.supportCustomer : alert.title),
          alert.invite ? l10n.supportInvitedBody(alert.body) : (alert.sla ? l10n.supportSlaMissedBody : (alert.handoff ? l10n.supportHandoffBody : (alert.ask ? l10n.supportAskBody : alert.body))),
          msgid: alert.conv == null ? null : 'c${alert.conv}');
    }
    changed();
  }
}
