// Commands and bots on Magnup servers (karar 0047): the `/` menu's catalogue
// (command.list), running commands (command.run), bot interactions, ephemeral messages and
// clicks on bot buttons. IRC windows keep their own commands (input.rs).

part of 'app_state.dart';

/// One option (parameter) of a command, as `command.list` describes it.
class CommandOption {
  CommandOption(Map<String, dynamic> j)
      : name = j['name'] as String? ?? '',
        type = j['type'] as String? ?? 'string',
        description = j['description'] as String? ?? '',
        required = j['required'] == true,
        hint = j['hint'] as String? ?? '',
        choices = [
          for (final c in (j['choices'] as List<dynamic>? ?? []))
            ((c as Map)['name'] as String? ?? '', '${c['value']}'),
        ];
  final String name, type, description, hint;
  final bool required;

  /// (shown name, value)
  final List<(String, String)> choices;
}

/// A command in the `/` menu: built-in (the server runs it), a bot's, or one this app runs
/// itself (the IRC habits, /theme, /np). Names are English in every language; only the
/// descriptions are translated (docs/COK-DIL.md §3).
class CommandInfo {
  CommandInfo(Map<String, dynamic> j)
      : name = j['name'] as String? ?? '',
        display = j['display'] as String? ?? j['name'] as String? ?? '',
        description = j['description'] as String? ?? '',
        group = j['group'] as String? ?? l10n.cmdGroupGeneral,
        groupKey = j['group_key'] as String? ?? j['group'] as String? ?? '',
        kind = j['kind'] as String? ?? 'builtin',
        bot = j['bot'] as String?,
        botDisplay = j['bot_display'] as String?,
        online = j['online'] != false,
        usage = j['usage'] as String? ?? '/${j['name']}',
        irc = j['irc'] as String?,
        options = [for (final o in (j['options'] as List<dynamic>? ?? [])) CommandOption(o as Map<String, dynamic>)];
  final String name, display, description, group, kind, usage;

  /// The group's machine name when the server sends one (`group_key`), else its shown
  /// name (3.x servers: "Yönetim").
  final String groupKey;
  final String? bot, botDisplay;

  /// For app commands: what is actually run (`part` for /leave).
  final String? irc;
  final bool online;
  final List<CommandOption> options;

  bool get isBot => kind == 'bot';

  bool get isModeration => const {'Yönetim', 'moderation', 'Moderation', 'admin'}.contains(groupKey); // i18n-ignore: 3.x group name
}

/// Commands this app handles itself, listed in the menu next to the server's (a getter:
/// the descriptions follow the language).
List<CommandInfo> get clientCommands => [
  for (final c in [
    ('join', 'join', l10n.cmdJoinDesc, [('channel', 'string', l10n.cmdJoinChannel, true, '#chat')]),
    ('leave', 'part', l10n.cmdLeaveDesc, [('channel', 'string', l10n.cmdLeaveChannel, false, '')]),
    ('msg', 'msg', l10n.cmdMsgDesc, [('user', 'user', l10n.cmdMsgUser, true, ''), ('text', 'string', l10n.cmdMsgText, true, '')]),
    ('away', 'away', l10n.cmdAwayDesc, [('reason', 'string', l10n.cmdAwayReason, false, l10n.cmdAwayReasonHint)]),
    ('back', 'back', l10n.cmdBackDesc, <(String, String, String, bool, String)>[]),
    ('list', 'list', l10n.cmdListDesc, <(String, String, String, bool, String)>[]),
    ('whois', 'whois', l10n.cmdWhoisDesc, [('user', 'user', l10n.cmdWhoisUser, true, '')]),
    ('theme', 'theme', l10n.cmdThemeDesc, [('name', 'string', l10n.cmdThemeName, false, 'classic')]),
    ('np', 'np', l10n.cmdNpDesc, <(String, String, String, bool, String)>[]),
    ('vip', 'voice', l10n.cmdVipDesc, [('user', 'user', l10n.cmdVipUser, true, '')]),
    ('devip', 'devoice', l10n.cmdDevipDesc, [('user', 'user', l10n.cmdVipUser, true, '')]),
  ])
    CommandInfo({
      'name': c.$1,
      'irc': c.$2,
      'description': c.$3,
      'group': l10n.cmdGroupApp,
      'group_key': 'app',
      'kind': 'client',
      'usage': '/${c.$1}${[for (final o in c.$4) o.$4 ? ' ${o.$1}' : ' [${o.$1}]'].join()}',
      'options': [for (final o in c.$4) {'name': o.$1, 'type': o.$2, 'description': o.$3, 'required': o.$4, 'hint': o.$5}],
    }),
];

/// Turkish-insensitive form, as the server matches names (`yazitura` = `yazıtura`).
String foldCommand(String s) {
  const map = {'ı': 'i', 'İ': 'i', 'I': 'i', 'ş': 's', 'Ş': 's', 'ğ': 'g', 'Ğ': 'g', 'ü': 'u', 'Ü': 'u', 'ö': 'o', 'Ö': 'o', 'ç': 'c', 'Ç': 'c'};
  final b = StringBuffer();
  for (final ch in s.split('')) {
    b.write(map[ch] ?? ch.toLowerCase());
  }
  return b.toString();
}

// Per account: the menu per window, a bot picked for a name two bots share, and
// interactions waiting for an answer (id -> window).
final Map<String, Map<String, List<CommandInfo>>> _commandCache = {};
final Map<String, (String, String)> _pickedBot = {};
// Keyed by account and interaction id ('account|id'): interaction ids are per server, so
// one server's events must not reach another server's pending commands.
final Map<String, String> _waitingInteraction = {};

/// The typed line of each command that waits for a bot (for the retry button).
final Map<String, String> _interactionLine = {};

String _ik(String accountId, int id) => '$accountId|$id';

extension MagnupCommands on AppState {
  /// The commands I can use in this window (server's + this app's); fetched once and kept
  /// until `commands.changed`.
  Future<List<CommandInfo>> commandsFor(String accountId, String buffer) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup || buffer.isEmpty) return const [];
    final cache = _commandCache.putIfAbsent(accountId, () => {});
    final key = buffer.toLowerCase();
    final hit = cache[key];
    if (hit != null) return hit;
    final r = await mreq(accountId, 'command.list', {'channel': _target(buffer)});
    // Only who manages this channel gives the VIP mark.
    final b = s.find(buffer);
    final manages = b != null && b.isChannel && s.can(P.manageChannel, b);
    final own = [for (final c in clientCommands) if (manages || !const {'vip', 'devip'}.contains(c.name)) c];
    if (!r.ok) return own;
    final list = [for (final c in (r.r['commands'] as List<dynamic>? ?? [])) CommandInfo(c as Map<String, dynamic>), ...own];
    cache[key] = list;
    return list;
  }

  /// The menu chose `/name` of this bot (two bots use the same name).
  void pickCommandBot(String accountId, String buffer, String name, String bot) {
    _pickedBot['$accountId|${buffer.toLowerCase()}|${foldCommand(name)}'] = (name, bot);
  }

  bool _magnupCommandEvent(AccountSession s, String ev, Map<String, dynamic> d) {
    switch (ev) {
      case 'commands.changed':
        _commandCache.remove(s.info.id);
        return true;
      case 'roles.changed':
      case 'perms.changed':
        _commandCache.remove(s.info.id);
        return false;
      case 'message.ephemeral':
        final m = d['message'] as Map<String, dynamic>? ?? const {};
        _showEphemeral(s, m);
        return true;
      case 'interaction.state':
        _interactionState(s, d);
        return true;
    }
    return false;
  }

  /// An ephemeral message: only on this device's screen, never stored. A newer one with
  /// the same number replaces it (a bot's `interaction.update`).
  void _showEphemeral(AccountSession s, Map<String, dynamic> m) {
    final eid = (m['ephemeral'] as num?)?.toInt() ?? 0;
    final b = s.buffer(_bufferOf(m['target'] as String? ?? ''));
    final line = _magnupLine(s, {...m, 'id': null});
    final iid = ((m['extra'] as Map?)?['interaction'] as Map?)?['id'];
    line.extra = {...?line.extra, 'ephemeral_id': eid};
    _dropThinking(b, iid is num ? iid.toInt() : null);
    final i = b.lines.indexWhere((x) => x.extra?['ephemeral_id'] == eid);
    if (i >= 0) {
      b.lines[i] = line;
    } else {
      b.add(line);
    }
    changed();
  }

  void dismissEphemeral(String accountId, String buffer, ChatLine line) {
    final b = sessions[accountId]?.find(buffer);
    if (b == null) return;
    b.lines.remove(line);
    changed();
  }

  void _dropThinking(Buffer b, int? iid) {
    if (iid == null) return;
    b.lines.removeWhere((x) => x.extra?['thinking'] == iid);
  }

  void _interactionState(AccountSession s, Map<String, dynamic> d) {
    final id = (d['id'] as num?)?.toInt();
    if (id == null) return;
    final k = _ik(s.info.id, id);
    final b = s.buffer(_bufferOf(d['target'] as String? ?? _waitingInteraction[k] ?? ''));
    final bot = d['bot'] as String? ?? 'Bot';
    switch (d['state']) {
      case 'deferred':
        // Commands show "… düşünüyor"; a click that is being worked on needs no line.
        if (d['name'] == null) return;
        _dropThinking(b, id);
        final line = ChatLine(time: DateTime.now(), kind: LineKind.message, from: bot, spans: [StyledSpan(l10n.cmdBotThinking(bot), italic: true)]);
        line.extra = {'thinking': id, 'interaction': {'user': s.nick ?? '', 'name': d['name']}};
        b.add(line);
      case 'done':
        _waitingInteraction.remove(k);
        _interactionLine.remove(k);
        _dropThinking(b, id);
      case 'failed':
        _waitingInteraction.remove(k);
        _dropThinking(b, id);
        final what = d['name'] != null ? ' (/${d['name']})' : '';
        final err = ChatLine.plain(LineKind.error, '${d['error'] ?? l10n.cmdBotNoReply}: $bot$what');
        // The command can be sent again from the line itself.
        final again = _interactionLine.remove(k);
        if (again != null) err.extra = {'retry': again};
        _addLine(s, b, err);
    }
    changed();
  }

  /// A typed `/name …` that is one of the server's commands runs on the server. Returns
  /// false when the line is not such a command (then the IRC-style parser takes it).
  Future<bool> _magnupRunCommand(AccountSession s, String buffer, String line) async {
    if (buffer.isEmpty || !line.startsWith('/') || line.startsWith('//')) return false;
    final body = line.substring(1);
    final sp = body.indexOf(' ');
    final name = sp < 0 ? body : body.substring(0, sp);
    final rest = sp < 0 ? '' : body.substring(sp + 1).trim();
    if (name.isEmpty) return false;
    final list = await commandsFor(s.info.id, buffer);
    final folded = foldCommand(name);
    final matches = list.where((c) => c.kind != 'client' && foldCommand(c.name) == folded).toList();
    if (matches.isEmpty) return false;
    final key = '${s.info.id}|${buffer.toLowerCase()}|$folded';
    final picked = _pickedBot.remove(key);
    final bot = picked?.$2 ?? (matches.length > 1 ? matches.firstWhere((c) => c.isBot, orElse: () => matches.first).bot : null);
    final r = await mreq(s.info.id, 'command.run', {'channel': _target(buffer), 'name': name, 'text': rest, if (bot != null && matches.length > 1) 'bot': bot});
    final b = s.buffer(buffer);
    if (!r.ok) {
      final msg = (r.err['msg'] as String?) ?? '';
      _addLine(s, b, ChatLine.plain(LineKind.error, msg.isEmpty || r.code == 'offline' ? r.message : msg));
      changed();
      return true;
    }
    final m = r.r['message'];
    if (m is Map<String, dynamic> && b.byMsgid('${m['id']}') == null) {
      _addLine(s, b, _magnupLine(s, m));
      _magnupRead[AppState.bufferKey(s.info.id, b.name)] = (m['id'] as num).toInt();
    }
    final it = r.r['interaction'];
    if (it is Map && it['id'] is num) {
      _waitingInteraction[_ik(s.info.id, (it['id'] as num).toInt())] = buffer;
      _interactionLine[_ik(s.info.id, (it['id'] as num).toInt())] = line;
    }
    // `/game`: the table just opened comes up on screen for the one who opened it.
    final table = r.r['table'];
    if (table is Map && table['id'] is num) {
      s.tables[(table['id'] as num).toInt()] = tableNames(table.cast<String, dynamic>());
      openTableHook?.call(s.info.id, (table['id'] as num).toInt());
    }
    changed();
    return true;
  }

  /// A button or a select menu under a bot message. Returns an error to show, or null.
  Future<String?> clickComponent(String accountId, String buffer, ChatLine line, String component, [List<String>? values]) async {
    final s = sessions[accountId];
    if (s == null) return l10n.commonNotConnected;
    final eid = line.extra?['ephemeral_id'];
    final r = await mreq(accountId, 'interaction.click', {
      if (eid is int) 'ephemeral': eid else 'message': int.tryParse(line.msgid ?? '') ?? 0,
      'component': component,
      if (values != null) 'values': values,
    });
    if (!r.ok) {
      final msg = (r.err['msg'] as String?) ?? '';
      return msg.isEmpty || r.code == 'offline' ? r.message : msg;
    }
    final it = r.r['interaction'];
    if (it is Map && it['id'] is num) _waitingInteraction[_ik(accountId, (it['id'] as num).toInt())] = buffer;
    return null;
  }
}
