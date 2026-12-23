// 4.2 on Magnup servers (docs/OZELLIKLER-4-2.md): the connection log in the server
// window, hidden channels, saved messages kept on the server, the media tab.

part of 'app_state.dart';

extension MagnupV42 on AppState {
  // ------------------------------------------------------------------ connection log

  void _logLine(AccountSession s, String text, {bool error = false}) =>
      _addLine(s, s.buffers['']!, ChatLine.plain(error ? LineKind.error : LineKind.server, text));

  /// `client.connected` from the core: the address, and how the connection is encrypted.
  void _logConnected(AccountSession s, Map<String, dynamic> d) {
    final host = d['host'] as String? ?? s.info.magnup?.host ?? '';
    _logLine(s, l10n.connConnectedTo(d['address'] as String? ?? host));
    final tls = d['tls'];
    if (tls is Map) {
      final parts = [tls['version'], tls['group'], tls['cipher']].whereType<String>().where((x) => x.isNotEmpty).join('/');
      _logLine(s, l10n.connTls(host, parts));
    } else if (d['web'] == true) {
      _logLine(s, d['secure'] == true ? l10n.connTlsWeb : l10n.connPlain);
    } else {
      _logLine(s, l10n.connPlain);
    }
    final user = s.info.magnup?.username ?? '';
    if (user.isNotEmpty) _logLine(s, l10n.connSigningInAs(user));
  }

  /// `hello`: the server's name, software and age.
  void _logHello(AccountSession s, Map<String, dynamic>? server) {
    if (server == null) return;
    final name = (server['name'] as String? ?? '').trim();
    _logLine(s, l10n.connServerVersion(name.isEmpty ? (s.info.magnup?.host ?? '') : name, server['version'] as String? ?? '?'));
    final created = (server['created'] as num?)?.toInt();
    if (created != null && created > 0) {
      final t = DateTime.fromMillisecondsSinceEpoch(created);
      String two(int n) => n.toString().padLeft(2, '0');
      // ISO dates read the same in every language.
      _logLine(s, l10n.connServerCreated('${t.year}-${two(t.month)}-${two(t.day)} ${two(t.hour)}:${two(t.minute)}'));
    }
  }

  /// `ready`: who we are, the counts and the welcome text (IRC's message of the day).
  void _logReady(AccountSession s, Map<String, dynamic> d) {
    s.reconnectAttempt = 0;
    s.lastError = null;
    _logLine(s, l10n.connSignedIn(s.nick ?? ''));
    final st = d['stats'];
    if (st is Map) {
      s.serverStats = st.cast<String, dynamic>();
      final users = (st['users'] as num?)?.toInt() ?? 0;
      final online = (st['online'] as num?)?.toInt() ?? 0;
      _logLine(s, l10n.connStatsUsers(users, online));
      final ch = (st['channels'] as num?)?.toInt() ?? 0;
      final pub = (st['public_channels'] as num?)?.toInt() ?? ch;
      _logLine(s, l10n.connStatsChannels(ch, pub));
    } else {
      final channels = (d['channels'] as List?)?.length ?? 0;
      _logLine(s, l10n.connStatsJoined(channels));
    }
    final server = (d['server'] as Map?)?.cast<String, dynamic>() ?? s.serverInfo ?? const {};
    final name = (server['name'] as String? ?? s.title).trim();
    final motd = ((server['welcome'] as String?) ?? (server['description'] as String?) ?? '').trim();
    if (motd.isEmpty) {
      _logLine(s, l10n.connNoMotd);
    } else {
      _logLine(s, l10n.connMotdStart(name));
      for (final line in motd.split('\n')) {
        _logLine(s, '- $line');
      }
      _logLine(s, l10n.connMotdEnd);
    }
    if ((s.safety['rules'] as String? ?? '').trim().isNotEmpty) _logLine(s, l10n.connRulesHint);
  }

  /// `client.error`: why the connection failed or closed, in words.
  void _logError(AccountSession s, Map<String, dynamic> d) {
    final text = connErrorText(d['kind'] as String? ?? '', d['message'] as String? ?? '', s.info.magnup?.host ?? s.info.settings.host);
    s.lastError = text;
    _logLine(s, text, error: true);
  }

  // ------------------------------------------------------------------ hidden channels

  /// `channel.hide` (4.2): the channel stays, out of the list; every device follows.
  Future<String?> setChannelHidden(String accountId, String channel, bool hidden) async {
    final s = sessions[accountId];
    final b = s?.find(channel);
    if (s == null || b == null) return null;
    b.hidden = hidden;
    changed();
    final r = await mreq(accountId, 'channel.hide', {'name': channel, 'hidden': hidden});
    if (!r.ok) {
      b.hidden = !hidden;
      changed();
      return r.message;
    }
    return null;
  }

  bool canHideChannels(AccountSession s) => _has(s, 'channel_hide');

  bool _has(AccountSession s, String feature) => s.isMagnup && ((s.serverInfo?['features'] as List?)?.contains(feature) ?? false);

  // ------------------------------------------------------------------ saved messages

  /// Saved messages of this account go to its server (4.2): the setting is on and the
  /// server offers it.
  bool savedOnServer(AccountSession s) => savedSync && _has(s, 'saved');

  SavedMessage? _savedFromItem(AccountSession s, Map<String, dynamic> item) {
    final id = (item['message_id'] as num?)?.toInt();
    if (id == null) return null;
    final created = DateTime.fromMillisecondsSinceEpoch((item['created'] as num?)?.toInt() ?? 0);
    final m = item['message'];
    if (m is Map<String, dynamic>) {
      final line = _magnupLine(s, m);
      return SavedMessage(
        accountId: s.info.id,
        network: s.info.name,
        buffer: _bufferOf(m['target'] as String? ?? ''),
        from: line.from ?? '',
        text: line.text,
        time: line.time,
        msgid: '$id',
        savedAt: created,
      );
    }
    // Deleted, or no longer readable: keep what this device knew, marked.
    final known = saved.where((x) => x.accountId == s.info.id && x.serverId == id).firstOrNull;
    return (known ??
            SavedMessage(accountId: s.info.id, network: s.info.name, buffer: '', from: '', text: '', time: created, msgid: '$id', savedAt: created))
        .copyWith(gone: true, deviceOnly: false);
  }

  Future<void> _savedPush(AccountSession s, SavedMessage m) async {
    final r = await mreq(s.info.id, 'saved.add', {'id': m.serverId, 'created': m.savedAt.millisecondsSinceEpoch});
    if (!r.ok) {
      // Kept here at least (full on the server, or the message is gone there).
      final i = saved.indexOf(m);
      if (i >= 0) saved[i] = m.copyWith(deviceOnly: true);
      _savePrefs();
      changed();
    }
  }

  /// After `ready`: the server's list becomes this account's list. The first time, what
  /// this device saved earlier is sent up first (4.1 kept them only on the device).
  Future<void> _savedSync(AccountSession s) async {
    if (!savedOnServer(s)) return;
    final id = s.info.id;
    if (!savedMigrated.contains(id)) {
      final mine = saved.where((m) => m.accountId == id && m.serverId != null && !m.gone).toList();
      for (final m in mine) {
        final r = await mreq(id, 'saved.add', {'id': m.serverId, 'created': m.savedAt.millisecondsSinceEpoch});
        // An encrypted message is refused by nobody, but must not go: those were marked
        // device-only when saved; older entries are checked here.
        final i = saved.indexOf(m);
        if (i >= 0) saved[i] = m.copyWith(deviceOnly: !r.ok);
        if (r.code == 'offline') return;
      }
      savedMigrated.add(id);
    }
    final items = <SavedMessage>[];
    int? before;
    for (var page = 0; page < 20; page++) {
      final r = await mreq(id, 'saved.list', {'limit': 100, if (before != null) 'before': before});
      if (!r.ok) return;
      final list = (r.r['saved'] as List<dynamic>? ?? const []).cast<Map<String, dynamic>>();
      for (final it in list) {
        final m = _savedFromItem(s, it);
        if (m != null) items.add(m);
      }
      if (r.r['more'] != true || list.isEmpty) break;
      before = (list.last['created'] as num?)?.toInt();
    }
    applySavedList(id, items);
    s.savedSynced = true;
    _savePrefs();
    changed();
  }

  /// Replaces an account's server-kept saved messages with [items]; device-only ones stay.
  @visibleForTesting
  void applySavedList(String accountId, List<SavedMessage> items) {
    saved.removeWhere((m) => m.accountId == accountId && !m.deviceOnly);
    saved.addAll(items);
    saved.sort((a, b) => b.savedAt.compareTo(a.savedAt));
  }

  void _savedEvent(AccountSession s, String ev, Map<String, dynamic> d) {
    if (!savedSync) return;
    switch (ev) {
      case 'saved.added':
        final it = d['item'];
        if (it is! Map<String, dynamic>) return;
        final m = _savedFromItem(s, it);
        if (m == null) return;
        saved.removeWhere((x) => x.accountId == s.info.id && x.serverId == m.serverId);
        saved.insert(0, m);
        saved.sort((a, b) => b.savedAt.compareTo(a.savedAt));
      case 'saved.removed':
        final id = (d['message_id'] as num?)?.toInt();
        saved.removeWhere((x) => x.accountId == s.info.id && x.serverId == id && !x.deviceOnly);
      case 'saved.cleared':
        saved.removeWhere((x) => x.accountId == s.info.id && !x.deviceOnly);
    }
    _savePrefs();
  }

  /// The setting "keep saved messages on the server". Off: nothing more goes there, the
  /// list stays on this device, and with [clearServer] the servers forget theirs. On
  /// again: this device's list is sent up and merged.
  Future<void> setSavedSync(bool on, {bool clearServer = false}) async {
    savedSync = on;
    if (!on) {
      for (var i = 0; i < saved.length; i++) {
        if (!saved[i].deviceOnly) saved[i] = saved[i].copyWith(deviceOnly: true);
      }
      if (clearServer) {
        for (final s in sessions.values) {
          if (_has(s, 'saved') && s.state == ConnState.connected) unawaited(mreq(s.info.id, 'saved.clear'));
        }
      }
    } else {
      savedMigrated.clear();
      for (var i = 0; i < saved.length; i++) {
        final s = sessions[saved[i].accountId];
        if (saved[i].deviceOnly && s != null && s.isMagnup && saved[i].serverId != null) saved[i] = saved[i].copyWith(deviceOnly: false);
      }
      for (final s in sessions.values) {
        if (s.state == ConnState.connected && !s.authRequired) unawaited(_savedSync(s));
      }
    }
    _savePrefs();
    changed();
  }

  // ------------------------------------------------------------------ media tab

  /// One page of the "Media and files" tab: `media`, `files` or `links` (4.2). Null when
  /// the server is older than 4.2.
  Future<MagnupReply?> mediaPage(String accountId, String buffer, String kind, {int? before}) async {
    final s = sessions[accountId];
    if (s == null || !_has(s, 'media')) return null;
    return mreq(accountId, 'media.list', {'target': _target(buffer), 'kind': kind, if (before != null) 'before': before});
  }

  bool hasMediaTab(AccountSession s) => _has(s, 'media');
}

/// The words for a failed connection: the `kind` of the core's `client.error` (docs/OZELLIKLER-4-2.md).
String connErrorText(String kind, String detail, String host) {
  final base = switch (kind) {
    'dns' => l10n.connErrDns(host),
    'timeout' => l10n.connErrTimeout,
    'refused' => l10n.connErrRefused,
    'network' => l10n.connErrNetwork,
    'certificate' => l10n.connErrCertificate,
    'tls' => l10n.connErrTls,
    'protocol' => l10n.connErrProtocol,
    'version' => l10n.connErrVersion,
    'auth' => l10n.connErrAuth,
    'closed' => l10n.connErrClosed,
    _ => null,
  };
  if (base == null) return l10n.connProblem(detail);
  final d = detail.trim();
  return d.isEmpty || d == host ? base : '$base ($d)';
}
