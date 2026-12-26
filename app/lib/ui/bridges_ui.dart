// Chats of other networks (5.0 K7, karar 0062, docs/KOPRULER.md): one's own Telegram, WhatsApp,
// Matrix and Slack accounts read and answered here, and channels that mirror one of a Discord
// server or a Slack workspace. The look is the support centre's: a list, then a conversation.

part of 'support_ui.dart';

/// An error in the reader's language: ours start with `@`, the rest is the network's own.
String _bridgeError(String? e) => e == null ? '' : (e.startsWith('@') ? l10n.bridgeWhy(e.substring(1)) : e);

String _bridgeState(String s) => l10n.bridgeState(s);

Color _bridgeStateColor(String s) => switch (s) {
      'on' => MagnupColors.online,
      'error' || 'signed_out' => MagnupColors.danger,
      _ => MagnupColors.warning,
    };

class BridgesView extends StatelessWidget {
  const BridgesView({super.key, required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final b = session.bridges;
    if (!b.loaded) return const Center(child: CircularProgressIndicator());
    if (b.accounts.isEmpty) {
      return EmptyPage(
        icon: Icons.hub_outlined,
        title: l10n.bridgeEmptyTitle,
        text: b.accountNetworks.isEmpty ? l10n.bridgeEmptyLinksText : l10n.bridgeEmptyText([for (final n in b.accountNetworks) networkName(n)].join(', ')),
        action: Wrap(alignment: WrapAlignment.center, spacing: 10, runSpacing: 10, children: [
          if (b.accountNetworks.isNotEmpty) FilledButton.icon(icon: const Icon(Icons.add_link), label: Text(l10n.bridgeConnect), onPressed: () => _connectAccount(context, session)),
          if (b.botNetworks.isNotEmpty) OutlinedButton.icon(icon: const Icon(Icons.sync_alt, size: 18), label: Text(l10n.bridgeLinks), onPressed: () => _manageBridges(context, session)),
        ]),
      );
    }
    return LayoutBuilder(builder: (context, c) {
      final wide = c.maxWidth >= 760 * MediaQuery.textScalerOf(context).scale(1).clamp(1.0, 1.4);
      final open = b.openRoom == null ? null : b.room(b.openRoom!);
      final list = _RoomList(session: session);
      if (!wide) return open == null ? list : _RoomThread(key: ValueKey(open.id), session: session, room: open, onBack: () => app.bridgeOpen(session, null));
      return Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        SizedBox(width: c.maxWidth < 960 ? 300 : 348, child: list),
        VerticalDivider(width: 1, color: MagnupColors.border),
        Expanded(
          child: open == null
              ? EmptyPage(icon: Icons.forum_outlined, title: l10n.supportSelectConv, text: l10n.bridgeNotEncrypted)
              : _RoomThread(key: ValueKey(open.id), session: session, room: open),
        ),
      ]);
    });
  }
}

void _manageBridges(BuildContext context, AccountSession s) => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => _BridgesManage(session: s)));

// ------------------------------------------------------------------ the list

class _RoomList extends StatefulWidget {
  const _RoomList({required this.session});
  final AccountSession session;

  @override
  State<_RoomList> createState() => _RoomListState();
}

class _RoomListState extends State<_RoomList> {
  final _find = TextEditingController();

  @override
  void dispose() {
    _find.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = widget.session;
    final b = s.bridges;
    final q = _find.text.trim().toLowerCase();
    final rooms = [
      for (final r in b.rooms)
        if ((b.only == null || r.account == b.only) && (q.isEmpty || r.name.toLowerCase().contains(q))) r
    ];
    final broken = b.accounts.where((a) => a.state == 'error' || a.state == 'signed_out' || a.state == 'login').toList();
    return Material(
      color: MagnupColors.panel,
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 6, 2),
          child: Row(children: [
            Expanded(
              child: b.accounts.length < 2
                  ? Text(networkName(b.accounts.first.network), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 17))
                  : Align(
                      alignment: AlignmentDirectional.centerStart,
                      child: _Menu<int>(
                        tooltip: l10n.bridgeAccounts,
                        value: b.only ?? 0,
                        items: [(0, l10n.bridgeAllAccounts), for (final a in b.accounts) (a.id, '${networkName(a.network)} · ${a.name}')],
                        onSelected: (id) => setState(() => b.only = id == 0 ? null : id),
                        child: Row(mainAxisSize: MainAxisSize.min, children: [
                          Flexible(
                            child: Text(b.only == null ? l10n.bridgeAllAccounts : networkName(b.account(b.only!)?.network ?? ''),
                                maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 17)),
                          ),
                          const SizedBox(width: 4),
                          Icon(Icons.unfold_more, size: 18, color: MagnupColors.muted),
                        ]),
                      ),
                    ),
            ),
            IconButton(tooltip: l10n.bridgeManage, icon: Icon(Icons.tune, size: 20, color: MagnupColors.muted), onPressed: () => _manageBridges(context, s)),
          ]),
        ),
        if (b.rooms.length > 8)
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 2, 12, 8),
            child: TextField(
              controller: _find,
              onChanged: (_) => setState(() {}),
              decoration: InputDecoration(
                isDense: true,
                hintText: l10n.bridgeFind,
                prefixIcon: const Icon(Icons.search, size: 19),
                suffixIcon: q.isEmpty ? null : IconButton(tooltip: l10n.commonClose, icon: const Icon(Icons.close, size: 18), onPressed: () => setState(_find.clear)),
              ),
            ),
          ),
        Divider(height: 1, color: MagnupColors.border),
        for (final a in broken)
          Material(
            color: _bridgeStateColor(a.state).withValues(alpha: 0.10),
            child: InkWell(
              onTap: () => showDialog<void>(context: context, builder: (_) => _AccountDialog(session: s, account: a.id)),
              child: Padding(
                padding: const EdgeInsets.fromLTRB(16, 10, 8, 10),
                child: Row(children: [
                  Icon(a.state == 'login' ? Icons.pin_outlined : Icons.link_off, size: 18, color: _bridgeStateColor(a.state)),
                  const SizedBox(width: 10),
                  Expanded(child: Text('${networkName(a.network)}: ${_bridgeState(a.state)}', style: const TextStyle(fontSize: 13.5, height: 1.3, fontWeight: FontWeight.w600))),
                  Icon(Icons.chevron_right, size: 20, color: MagnupColors.muted),
                ]),
              ),
            ),
          ),
        Expanded(
          child: rooms.isEmpty
              ? EmptyPage(
                  icon: q.isEmpty ? Icons.forum_outlined : Icons.search_off,
                  title: q.isEmpty ? l10n.bridgeNoRooms : l10n.bridgeNotFound,
                  text: q.isEmpty ? l10n.bridgeNoRoomsText : l10n.bridgeNotFoundText,
                )
              : ListView.builder(
                  padding: const EdgeInsets.symmetric(vertical: 6),
                  itemCount: rooms.length,
                  itemBuilder: (context, i) => _RoomTile(
                    room: rooms[i],
                    network: b.account(rooms[i].account)?.network,
                    selected: b.openRoom == rooms[i].id,
                    onTap: () => app.bridgeOpen(s, rooms[i].id),
                  ),
                ),
        ),
      ]),
    );
  }
}

class _RoomTile extends StatelessWidget {
  const _RoomTile({required this.room, required this.network, required this.selected, required this.onTap});
  final BridgeRoom room;
  final String? network;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final r = room;
    final unread = r.unread > 0;
    final loud = unread && !r.muted;
    final last = r.locked
        ? l10n.bridgeLocked
        : r.lastText.isEmpty
            ? l10n.bridgeNothingYet
            : '${r.lastMine ? '${l10n.bridgeYou}: ' : (r.group && r.lastAuthor.isNotEmpty ? '${r.lastAuthor}: ' : '')}${r.lastText.replaceAll('\n', ' ')}';
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
      child: Material(
        color: selected ? MagnupColors.accent.withValues(alpha: MagnupColors.palette.dark ? 0.16 : 0.10) : Colors.transparent,
        borderRadius: BorderRadius.circular(12),
        child: InkWell(
          borderRadius: BorderRadius.circular(12),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.all(10),
            child: Row(children: [
              _Initial(name: r.name, size: 40, channel: network, square: r.group),
              const SizedBox(width: 12),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Row(children: [
                    Expanded(child: Text(r.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 14.5, fontWeight: loud ? FontWeight.w800 : FontWeight.w600))),
                    if (r.muted) Padding(padding: const EdgeInsetsDirectional.only(start: 6), child: Icon(Icons.notifications_off_outlined, size: 14, color: MagnupColors.muted)),
                    if (r.lastAt != null) ...[
                      const SizedBox(width: 8),
                      Text(_when(r.lastAt!), style: TextStyle(fontSize: 12, color: loud ? MagnupColors.accent : MagnupColors.muted, fontWeight: loud ? FontWeight.w700 : null)),
                    ],
                  ]),
                  const SizedBox(height: 3),
                  Row(children: [
                    if (r.locked) Padding(padding: const EdgeInsetsDirectional.only(end: 4), child: Icon(Icons.lock_outline, size: 14, color: MagnupColors.muted)),
                    Expanded(child: Text(last, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13.5, height: 1.3, color: loud ? MagnupColors.text : MagnupColors.muted))),
                    if (unread)
                      Padding(
                        padding: const EdgeInsetsDirectional.only(start: 8),
                        child: Badge(
                          label: Text(r.unread > 99 ? '99+' : '${r.unread}', style: const TextStyle(fontWeight: FontWeight.w700)),
                          backgroundColor: r.muted ? MagnupColors.muted.withValues(alpha: 0.5) : MagnupColors.accent,
                          textColor: r.muted ? MagnupColors.text : MagnupColors.onAccent,
                        ),
                      ),
                  ]),
                ]),
              ),
            ]),
          ),
        ),
      ),
    );
  }
}

// ------------------------------------------------------------------ one chat

class _RoomThread extends StatefulWidget {
  const _RoomThread({super.key, required this.session, required this.room, this.onBack});
  final AccountSession session;
  final BridgeRoom room;
  final VoidCallback? onBack;

  @override
  State<_RoomThread> createState() => _RoomThreadState();
}

class _RoomThreadState extends State<_RoomThread> {
  late final _text = TextEditingController(text: widget.session.bridges.drafts[widget.room.id]);
  final _focus = FocusNode();
  bool _sending = false;

  @override
  void initState() {
    super.initState();
    _text.addListener(() {
      final d = widget.session.bridges.drafts;
      _text.text.isEmpty ? d.remove(widget.room.id) : d[widget.room.id] = _text.text;
      setState(() {});
    });
    _focus.addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  Future<void> _send() async {
    final t = _text.text.trim();
    if (t.isEmpty || _sending) return;
    setState(() => _sending = true);
    final err = await AppScope.read(context).bridgeSend(widget.session, widget.room.id, t);
    if (!mounted) return;
    setState(() => _sending = false);
    if (err != null) return _toast(context, err);
    _text.clear();
    _focus.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = widget.session;
    final b = s.bridges;
    final r = widget.room;
    final a = b.account(r.account);
    final msgs = b.messages[r.id];
    final older = b.more[r.id] ?? false;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Container(
        color: MagnupColors.panel,
        padding: EdgeInsets.fromLTRB(widget.onBack != null ? 4 : 14, 8, 8, 8),
        child: Row(children: [
          if (widget.onBack != null) IconButton(tooltip: MaterialLocalizations.of(context).backButtonTooltip, icon: const Icon(Icons.arrow_back), onPressed: widget.onBack),
          _Initial(name: r.name, size: 38, channel: a?.network, square: r.group),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text(r.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 16)),
              const SizedBox(height: 2),
              Text('${networkName(a?.network ?? '')} · ${a?.name ?? ''}', maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
            ]),
          ),
          IconButton(
            tooltip: r.muted ? l10n.bridgeUnmute : l10n.bridgeMute,
            icon: Icon(r.muted ? Icons.notifications_off_outlined : Icons.notifications_active_outlined, color: r.muted ? MagnupColors.muted : null),
            onPressed: () async {
              final (_, err) = await app.bridgeCall(s, 'bridge.room.mute', {'room': r.id, 'muted': !r.muted});
              if (context.mounted) _toast(context, err);
            },
          ),
        ]),
      ),
      Divider(height: 1, color: MagnupColors.border),
      // Always in sight: what is said here is read by another network and by this server.
      Container(
        color: MagnupColors.warning.withValues(alpha: 0.09),
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
        child: Row(children: [
          Icon(r.locked ? Icons.lock_outline : Icons.lock_open_outlined, size: 14, color: MagnupColors.warning),
          const SizedBox(width: 8),
          Expanded(child: Text(r.locked ? l10n.bridgeLockedLine(networkName(a?.network ?? '')) : l10n.bridgeOpenLine(networkName(a?.network ?? '')), style: const TextStyle(fontSize: 12.5, height: 1.3))),
        ]),
      ),
      Expanded(
        child: msgs == null
            ? const Center(child: CircularProgressIndicator())
            : msgs.isEmpty
                ? EmptyPage(icon: r.locked ? Icons.lock_outline : Icons.forum_outlined, title: r.locked ? l10n.bridgeLocked : l10n.bridgeNothingYet, text: r.locked ? l10n.bridgeLockedText : l10n.bridgeNothingYetText)
                : ListView.builder(
                    reverse: true,
                    padding: EdgeInsets.symmetric(horizontal: widget.onBack == null ? 24 : 12, vertical: 14),
                    itemCount: msgs.length + (older ? 1 : 0),
                    itemBuilder: (context, i) {
                      if (i == msgs.length) return Center(child: TextButton(onPressed: () => app.bridgeOlder(s, r.id), child: Text(l10n.supportOlder)));
                      final m = msgs[msgs.length - 1 - i];
                      final before = msgs.length - 2 - i >= 0 ? msgs[msgs.length - 2 - i] : null;
                      final sameDay = before != null && _sameDay(before.ts, m.ts);
                      final goesOn = sameDay && before.mine == m.mine && before.author == m.author && m.ts - before.ts < 5 * 60000;
                      final bubble = _RoomBubble(msg: m, goesOn: goesOn, group: r.group);
                      if (sameDay) return bubble;
                      return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [_DayLine(ms: m.ts), bubble]);
                    },
                  ),
      ),
      if (!r.locked) a == null || !a.on ? _offline(context, a) : _composer(context),
    ]);
  }

  /// In place of the box: why nothing can be written now, and what to do about it.
  Widget _offline(BuildContext context, BridgeAccount? a) => Container(
        color: MagnupColors.panel,
        padding: const EdgeInsets.fromLTRB(16, 10, 10, 10),
        child: Row(children: [
          Icon(Icons.link_off, size: 18, color: MagnupColors.muted),
          const SizedBox(width: 10),
          Expanded(child: Text(l10n.bridgeOffline(networkName(a?.network ?? '')), style: const TextStyle(fontSize: 13.5, height: 1.3))),
          if (a != null)
            TextButton(onPressed: () => showDialog<void>(context: context, builder: (_) => _AccountDialog(session: widget.session, account: a.id)), child: Text(l10n.bridgeFix)),
        ]),
      );

  Widget _composer(BuildContext context) {
    final wide = widget.onBack == null;
    final empty = _text.text.trim().isEmpty;
    const none = OutlineInputBorder(borderSide: BorderSide.none);
    return Padding(
      padding: EdgeInsets.fromLTRB(wide ? 20 : 10, 4, wide ? 20 : 10, wide ? 18 : 10),
      child: AnimatedContainer(
        duration: const Duration(milliseconds: 120),
        decoration: BoxDecoration(
          color: MagnupColors.panel,
          borderRadius: BorderRadius.circular(14),
          border: Border.all(color: _focus.hasFocus ? MagnupColors.accent.withValues(alpha: 0.7) : MagnupColors.border, width: 1.2),
        ),
        child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
          Expanded(
            child: CallbackShortcuts(
              // As in a chat here: Enter sends, Shift+Enter is a new line.
              bindings: {if (wide) const SingleActivator(LogicalKeyboardKey.enter): _send},
              child: TextField(
                controller: _text,
                focusNode: _focus,
                minLines: 1,
                maxLines: wide ? 8 : 5,
                maxLength: 20000,
                buildCounter: (_, {required currentLength, required isFocused, maxLength}) => null,
                decoration: InputDecoration(
                  hintText: l10n.bridgeWrite(widget.room.name),
                  hintMaxLines: 1,
                  filled: false,
                  border: none,
                  enabledBorder: none,
                  focusedBorder: none,
                  contentPadding: const EdgeInsets.fromLTRB(14, 13, 10, 13),
                ),
              ),
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(0, 5, 6, 5),
            child: IconButton.filled(
              tooltip: l10n.supportSend,
              style: IconButton.styleFrom(
                backgroundColor: MagnupColors.accent,
                foregroundColor: MagnupColors.onAccent,
                disabledBackgroundColor: MagnupColors.panel2,
                disabledForegroundColor: MagnupColors.muted,
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
              ),
              onPressed: empty || _sending ? null : _send,
              icon: _sending ? const SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2)) : const Icon(Icons.send, size: 19),
            ),
          ),
        ]),
      ),
    );
  }
}

class _RoomBubble extends StatelessWidget {
  const _RoomBubble({required this.msg, required this.goesOn, required this.group});
  final BridgeMsg msg;
  final bool goesOn, group;

  @override
  Widget build(BuildContext context) {
    final m = msg;
    final dark = MagnupColors.palette.dark;
    const big = Radius.circular(16), small = Radius.circular(5);
    final failed = m.delivery == 'failed';
    return Align(
      alignment: m.mine ? AlignmentDirectional.centerEnd : AlignmentDirectional.centerStart,
      child: LayoutBuilder(
        builder: (context, box) => ConstrainedBox(
          constraints: BoxConstraints(maxWidth: min(560, box.maxWidth * 0.84)),
          child: Container(
            margin: EdgeInsets.only(top: goesOn ? 2 : 8, bottom: 1),
            padding: const EdgeInsets.fromLTRB(13, 9, 13, 8),
            decoration: BoxDecoration(
              color: m.mine ? Color.alphaBlend(MagnupColors.accent.withValues(alpha: dark ? 0.17 : 0.11), MagnupColors.panel) : MagnupColors.panel,
              borderRadius: BorderRadiusDirectional.only(topStart: big, topEnd: big, bottomStart: m.mine ? big : small, bottomEnd: m.mine ? small : big),
              border: Border.all(color: failed ? MagnupColors.danger.withValues(alpha: 0.5) : (m.mine ? MagnupColors.accent.withValues(alpha: 0.18) : MagnupColors.border)),
            ),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              if (group && !m.mine && !goesOn && m.author.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(bottom: 3),
                  child: Text(m.author, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12.5, fontWeight: FontWeight.w700, color: _hueOf(m.author))),
                ),
              if (m.deleted)
                Text(l10n.msgsDeleted, style: TextStyle(fontSize: 14, fontStyle: FontStyle.italic, color: MagnupColors.muted))
              else
                SelectableText(m.text, style: const TextStyle(fontSize: 14.5, height: 1.4)),
              const SizedBox(height: 4),
              Row(mainAxisSize: MainAxisSize.min, children: [
                Text([_clock(m.ts), if (m.edited && !m.deleted) l10n.msgsEdited].join(' · '), style: TextStyle(fontSize: 11, color: MagnupColors.muted)),
                if (m.mine && m.delivery != null) ...[
                  const SizedBox(width: 4),
                  Icon(failed ? Icons.error_outline : (m.delivery == 'sent' ? Icons.done : Icons.schedule),
                      size: 14, color: failed ? MagnupColors.danger : MagnupColors.muted, semanticLabel: failed ? l10n.supportDeliveryFailed : (m.delivery == 'sent' ? l10n.supportDeliverySent : l10n.supportDeliveryQueued)),
                ],
              ]),
              if (failed)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text('${l10n.supportDeliveryFailed}${m.error == null ? '' : ': ${_bridgeError(m.error)}'}', style: TextStyle(fontSize: 12, height: 1.3, color: MagnupColors.danger)),
                ),
            ]),
          ),
        ),
      ),
    );
  }
}

// ------------------------------------------------------------------ connecting an account

String _networkHint(String n) => l10n.bridgeNetworkHint(n);

/// Which network, then its form, then what it asks for.
Future<void> _connectAccount(BuildContext context, AccountSession s) async {
  final nets = s.bridges.accountNetworks;
  final net = nets.length == 1
      ? nets.first
      : await showDialog<String>(
          context: context,
          builder: (ctx) => AlertDialog(
            title: Text(l10n.bridgeConnect),
            contentPadding: const EdgeInsets.fromLTRB(12, 12, 12, 16),
            content: SizedBox(
              width: 420,
              child: SingleChildScrollView(
                child: Column(mainAxisSize: MainAxisSize.min, children: [
                  for (final n in nets)
                    ListTile(
                      contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
                      leading: _IconTile(channelIcon(n), color: _channelHue(n)),
                      title: Text(networkName(n), style: const TextStyle(fontWeight: FontWeight.w700)),
                      subtitle: Text(_networkHint(n), style: TextStyle(fontSize: 13, height: 1.3, color: MagnupColors.muted)),
                      onTap: () => Navigator.pop(ctx, n),
                    ),
                ]),
              ),
            ),
          ),
        );
  if (net == null || !context.mounted) return;
  final id = await showDialog<int>(context: context, builder: (_) => _ConnectDialog(session: s, network: net));
  if (id == null || !context.mounted) return;
  await showDialog<void>(context: context, builder: (_) => _AccountDialog(session: s, account: id, fresh: true));
}

class _ConnectDialog extends StatefulWidget {
  const _ConnectDialog({required this.session, required this.network});
  final AccountSession session;
  final String network;

  @override
  State<_ConnectDialog> createState() => _ConnectDialogState();
}

class _ConnectDialogState extends State<_ConnectDialog> {
  final _a = TextEditingController(), _b = TextEditingController(), _c = TextEditingController();
  final _accept = ValueNotifier(false);
  bool _busy = false;

  @override
  void dispose() {
    for (final c in [_a, _b, _c]) {
      c.dispose();
    }
    _accept.dispose();
    super.dispose();
  }

  Map<String, dynamic> get _params => switch (widget.network) {
        'telegram' => {'phone': _a.text.trim()},
        'whatsapp' => {'accept': _accept.value},
        'matrix' => {'homeserver': _a.text.trim(), 'user': _b.text.trim(), 'password': _c.text},
        _ => {'token': _a.text.trim(), 'app_token': _b.text.trim()},
      };

  bool get _ready => !_busy && switch (widget.network) {
        'telegram' => _a.text.trim().length >= 8,
        'whatsapp' => _accept.value,
        'matrix' => _a.text.trim().isNotEmpty && _b.text.trim().isNotEmpty && _c.text.isNotEmpty,
        _ => _a.text.trim().isNotEmpty && _b.text.trim().isNotEmpty,
      };

  Future<void> _go() async {
    setState(() => _busy = true);
    final (r, err) = await AppScope.read(context).bridgeCall(widget.session, 'bridge.account.add', {'network': widget.network, ..._params});
    if (!mounted) return;
    setState(() => _busy = false);
    final id = supportMap(r?['account'])?['id'];
    if (id is num) {
      Navigator.pop(context, id.toInt());
    } else {
      _toast(context, err);
    }
  }

  @override
  Widget build(BuildContext context) {
    final n = widget.network;
    TextField field(TextEditingController c, String label, String hint, {TextInputType? type}) =>
        TextField(controller: c, autocorrect: false, keyboardType: type, decoration: InputDecoration(labelText: label, hintText: hint));
    return _FormDialog(
      title: networkName(n),
      icon: channelIcon(n),
      iconColor: _channelHue(n),
      help: l10n.bridgeConnectHelp(n),
      saveLabel: l10n.bridgeContinue,
      watch: [_a, _b, _c, _accept],
      ready: () => _ready,
      onSave: _go,
      children: switch (n) {
        'telegram' => [field(_a, l10n.bridgePhone, '+90 555 111 22 33', type: TextInputType.phone)],
        'whatsapp' => [
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(color: MagnupColors.warning.withValues(alpha: 0.10), borderRadius: BorderRadius.circular(12), border: Border.all(color: MagnupColors.warning.withValues(alpha: 0.4))),
              child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Icon(Icons.warning_amber_rounded, size: 20, color: MagnupColors.warning),
                const SizedBox(width: 10),
                Expanded(child: Text(l10n.bridgeRisk, style: const TextStyle(fontSize: 13.5, height: 1.4))),
              ]),
            ),
            ValueListenableBuilder(
              valueListenable: _accept,
              builder: (_, v, __) => CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                controlAffinity: ListTileControlAffinity.leading,
                value: v,
                onChanged: (x) => _accept.value = x ?? false,
                title: Text(l10n.bridgeRiskAccept, style: const TextStyle(fontSize: 14)),
              ),
            ),
          ],
        'matrix' => [
            field(_a, l10n.bridgeHomeserver, 'matrix.org', type: TextInputType.url),
            field(_b, l10n.bridgeUser, '@ad:matrix.org'),
            _SecretField(controller: _c, label: l10n.bridgePassword),
          ],
        _ => [
            _ManifestButton(text: _slackPerson),
            _SecretField(controller: _a, label: l10n.bridgeUserToken, help: 'xoxp-…'),
            _SecretField(controller: _b, label: l10n.bridgeAppToken, help: 'xapp-…'),
          ],
      },
    );
  }
}

/// What a Slack app is made from: exactly the permissions the bridge uses.
class _ManifestButton extends StatelessWidget {
  const _ManifestButton({required this.text});
  final String text;

  @override
  Widget build(BuildContext context) => Wrap(spacing: 8, runSpacing: 8, children: [
        OutlinedButton.icon(
          icon: const Icon(Icons.open_in_new, size: 17),
          label: Text(l10n.bridgeSlackApps),
          onPressed: () => launchUrl(Uri.parse('https://api.slack.com/apps?new_app=1'), mode: LaunchMode.externalApplication),
        ),
        OutlinedButton.icon(
          icon: const Icon(Icons.copy, size: 17),
          label: Text(l10n.bridgeCopyManifest),
          onPressed: () async {
            await Clipboard.setData(ClipboardData(text: text));
            if (context.mounted) _say(context, l10n.supportCopiedNow);
          },
        ),
      ]);
}

String _manifest(Map<String, dynamic> scopes, Map<String, dynamic> events, {bool bot = false}) => const JsonEncoder.withIndent('  ').convert({
      'display_information': {'name': 'Magnup'},
      if (bot) 'features': {'bot_user': {'display_name': 'Magnup', 'always_online': true}},
      'oauth_config': {'scopes': scopes},
      'settings': {'event_subscriptions': events, 'socket_mode_enabled': true, 'org_deploy_enabled': false, 'token_rotation_enabled': false},
    });

final _slackPerson = _manifest({
  'user': ['channels:history', 'channels:read', 'channels:write', 'groups:history', 'groups:read', 'groups:write', 'im:history', 'im:read', 'im:write', 'mpim:history', 'mpim:read', 'mpim:write', 'users:read', 'chat:write'],
}, {
  'user_events': ['message.channels', 'message.groups', 'message.im', 'message.mpim'],
});

final _slackBot = _manifest({
  'bot': ['channels:history', 'channels:read', 'groups:history', 'groups:read', 'users:read', 'chat:write', 'chat:write.customize'],
}, {
  'bot_events': ['message.channels', 'message.groups'],
}, bot: true);

/// One account, live: what the network asks for, whether it is connected, leaving.
class _AccountDialog extends StatefulWidget {
  const _AccountDialog({required this.session, required this.account, this.fresh = false});
  final AccountSession session;
  final int account;

  /// Just being connected: closing before it is done removes it.
  final bool fresh;

  @override
  State<_AccountDialog> createState() => _AccountDialogState();
}

class _AccountDialogState extends State<_AccountDialog> {
  final _answer = TextEditingController();

  @override
  void dispose() {
    _answer.dispose();
    super.dispose();
  }

  Future<bool> _call(String m, [Map<String, dynamic> p = const {}]) async {
    final (_, err) = await AppScope.read(context).bridgeCall(widget.session, m, {'account': widget.account, ...p});
    if (mounted) _toast(context, err);
    return err == null;
  }

  Future<void> _submit() async {
    final a = _answer.text.trim();
    if (a.isEmpty) return;
    if (await _call('bridge.account.answer', {'answer': _answer.text}) && mounted) _answer.clear();
  }

  Future<void> _leave(BridgeAccount a) async {
    if (!await _confirm(context, l10n.bridgeLeave, l10n.bridgeLeaveBody(networkName(a.network)), action: l10n.bridgeLeave) || !mounted) return;
    if (await _call('bridge.account.remove') && mounted) Navigator.pop(context);
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final a = widget.session.bridges.account(widget.account);
    if (a == null) return AlertDialog(title: Text(l10n.bridgeAccounts), content: Text(l10n.bridgeGone), actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose))]);
    final step = a.state == 'login' ? a.step : null;
    Widget note(IconData icon, Color color, String title, [String? text]) => Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Icon(icon, size: 24, color: color),
          const SizedBox(width: 14),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(title, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
              if (text != null && text.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 4), child: Text(text, style: TextStyle(fontSize: 13.5, height: 1.4, color: MagnupColors.muted))),
            ]),
          ),
        ]);
    final body = switch (step?.kind) {
      'qr' => Column(children: [
          Text(l10n.bridgeQrHelp, style: const TextStyle(height: 1.5)),
          const SizedBox(height: 16),
          Container(
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(color: Colors.white, borderRadius: BorderRadius.circular(12)),
            // Painted directly: QrImageView measures itself in a way a dialog cannot ask for.
            child: Semantics(
              label: l10n.bridgeQrLabel,
              image: true,
              child: CustomPaint(size: const Size.square(232), painter: QrPainter(data: step!.qr ?? '', version: QrVersions.auto, errorCorrectionLevel: QrErrorCorrectLevel.L, gapless: true)),
            ),
          ),
        ]),
      'code' || 'password' => _Fields([
          Text(step!.kind == 'code' ? l10n.bridgeCodeHelp : l10n.bridgePasswordHelp, style: const TextStyle(height: 1.5)),
          if (step.kind == 'code')
            TextField(
              key: const ValueKey('code'),
              controller: _answer,
              autofocus: true,
              keyboardType: TextInputType.number,
              autocorrect: false,
              textAlign: TextAlign.center,
              style: const TextStyle(fontSize: 24, letterSpacing: 6, fontWeight: FontWeight.w700),
              decoration: InputDecoration(labelText: l10n.bridgeCode, errorText: step.wrong ? l10n.bridgeWrongCode : null),
              onChanged: (_) => setState(() {}),
              onSubmitted: (_) => _submit(),
            )
          else ...[
            _SecretField(key: const ValueKey('password'), controller: _answer, label: l10n.bridgePassword, help: step.hint == null ? null : l10n.bridgeHint(step.hint!)),
            if (step.wrong) Text(l10n.bridgeWrongPassword, style: TextStyle(color: MagnupColors.danger, fontSize: 13)),
          ],
          Text(l10n.bridgeNotKept, style: TextStyle(fontSize: 12.5, height: 1.4, color: MagnupColors.muted)),
        ]),
      _ => switch (a.state) {
          'on' => note(Icons.check_circle, MagnupColors.online, l10n.bridgeState('on'), widget.fresh ? l10n.bridgeOnText : a.name),
          'error' => note(Icons.error_outline, MagnupColors.danger, l10n.bridgeState('error'), _bridgeError(a.error)),
          'signed_out' => note(Icons.link_off, MagnupColors.danger, l10n.bridgeState('signed_out'), '${_bridgeError(a.error)}\n${l10n.bridgeAgainText}'.trim()),
          _ => Row(children: [
              const SizedBox(width: 24, height: 24, child: CircularProgressIndicator(strokeWidth: 2.5)),
              const SizedBox(width: 14),
              Expanded(child: Text(l10n.bridgeState('connecting'), style: const TextStyle(fontWeight: FontWeight.w600))),
            ]),
        },
    };
    final unfinished = widget.fresh && !a.on;
    return AlertDialog(
      title: Row(children: [
        _IconTile(channelIcon(a.network), color: _channelHue(a.network)),
        const SizedBox(width: 12),
        Expanded(child: Text(networkName(a.network))),
      ]),
      scrollable: true,
      content: SizedBox(width: 400, child: body),
      actionsPadding: const EdgeInsets.fromLTRB(24, 4, 24, 20),
      actionsOverflowButtonSpacing: 8,
      actions: [
        if (unfinished)
          TextButton(
            onPressed: () async {
              if (await _call('bridge.account.remove') && context.mounted) Navigator.pop(context);
            },
            child: Text(l10n.commonCancel),
          )
        else
          TextButton(style: TextButton.styleFrom(foregroundColor: MagnupColors.danger), onPressed: () => _leave(a), child: Text(l10n.bridgeLeave)),
        if (step != null && step.kind != 'qr')
          ListenableBuilder(listenable: _answer, builder: (_, __) => FilledButton(onPressed: _answer.text.trim().isEmpty ? null : _submit, child: Text(l10n.bridgeContinue)))
        else if (a.state == 'error')
          FilledButton(onPressed: () => _call('bridge.account.retry'), child: Text(l10n.commonRetry))
        else if (!unfinished)
          FilledButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose)),
      ],
    );
  }
}

// ------------------------------------------------------------------ accounts and links

class _BridgesManage extends StatelessWidget {
  const _BridgesManage({required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final b = session.bridges;
    final wide = MediaQuery.sizeOf(context).width >= 700;
    Widget state(String s, String? error) => Row(children: [
          Container(width: 8, height: 8, decoration: BoxDecoration(color: _bridgeStateColor(error != null && s == 'on' ? 'connecting' : s), shape: BoxShape.circle)),
          const SizedBox(width: 7),
          Expanded(child: Text(error == null ? _bridgeState(s) : _bridgeError(error), maxLines: 3, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13, height: 1.3, color: MagnupColors.muted))),
        ]);
    Future<void> call(String m, Map<String, dynamic> p) async {
      final (_, err) = await app.bridgeCall(session, m, p);
      if (context.mounted) _toast(context, err);
    }

    return Scaffold(
      appBar: AppBar(title: Text(l10n.bridgeManage)),
      body: SafeArea(
        child: SingleChildScrollView(
          padding: EdgeInsets.fromLTRB(wide ? 32 : 16, 16, wide ? 32 : 16, 40),
          child: Align(
            alignment: Alignment.topCenter,
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 760),
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                if (b.accountNetworks.isNotEmpty || b.accounts.isNotEmpty)
                  _Group(
                    title: l10n.bridgeAccounts,
                    hint: l10n.bridgeAccountsHint,
                    trailing: b.accountNetworks.isEmpty ? null : FilledButton.icon(icon: const Icon(Icons.add, size: 18), label: Text(l10n.commonAdd), onPressed: () => _connectAccount(context, session)),
                    padding: const EdgeInsets.only(top: 10),
                    children: [
                      if (b.accounts.isEmpty) _Nothing(icon: Icons.person_add_alt, text: l10n.bridgeEmptyText([for (final n in b.accountNetworks) networkName(n)].join(', '))),
                      for (final a in b.accounts)
                        _Line(
                          leading: _IconTile(channelIcon(a.network), color: _channelHue(a.network)),
                          title: '${networkName(a.network)} · ${a.name}',
                          subtitleWidget: state(a.state, a.error),
                          trailing: [Icon(Icons.chevron_right, color: MagnupColors.muted), const SizedBox(width: 6)],
                          onTap: () => showDialog<void>(context: context, builder: (_) => _AccountDialog(session: session, account: a.id)),
                        ),
                    ],
                  ),
                if (b.botNetworks.isNotEmpty || b.bots.isNotEmpty)
                  _Group(
                    title: l10n.bridgeLinks,
                    hint: l10n.bridgeLinksHint,
                    trailing: b.botNetworks.isEmpty ? null : FilledButton.icon(icon: const Icon(Icons.add, size: 18), label: Text(l10n.bridgeAddBot), onPressed: () => showDialog<void>(context: context, builder: (_) => _BotDialog(session: session))),
                    padding: const EdgeInsets.only(top: 10),
                    children: [
                      if (b.bots.isEmpty) _Nothing(icon: Icons.sync_alt, text: l10n.bridgeLinksEmpty),
                      for (final x in b.bots)
                        Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                          _Line(
                            leading: _IconTile(channelIcon(x.network), color: _channelHue(x.network)),
                            title: x.name.isEmpty ? networkName(x.network) : '${networkName(x.network)} · ${x.name}',
                            subtitleWidget: state(x.state, x.error),
                            trailing: [
                              PopupMenuButton<String>(
                                tooltip: l10n.supportMore,
                                icon: const Icon(Icons.more_vert),
                                onSelected: (v) async {
                                  switch (v) {
                                    case 'invite':
                                      await launchUrl(Uri.parse(x.url!), mode: LaunchMode.externalApplication);
                                    case 'remove':
                                      if (await _confirm(context, l10n.bridgeRemoveBot, l10n.bridgeRemoveBotBody)) await call('bridge.bot.remove', {'bot': x.id});
                                  }
                                },
                                itemBuilder: (_) => [
                                  if (x.url != null) PopupMenuItem(value: 'invite', child: Text(l10n.bridgeInviteBot)),
                                  PopupMenuItem(value: 'remove', child: Text(l10n.bridgeRemoveBot)),
                                ],
                              ),
                            ],
                          ),
                          for (final l in x.links)
                            Padding(
                              padding: const EdgeInsetsDirectional.fromSTEB(68, 0, 6, 4),
                              child: Row(children: [
                                Expanded(
                                  child: Text.rich(
                                    TextSpan(children: [
                                      TextSpan(text: l.channel, style: const TextStyle(fontWeight: FontWeight.w700)),
                                      WidgetSpan(alignment: PlaceholderAlignment.middle, child: Padding(padding: const EdgeInsets.symmetric(horizontal: 6), child: Icon(Icons.sync_alt, size: 15, color: MagnupColors.muted))),
                                      TextSpan(text: l.name),
                                    ]),
                                    style: const TextStyle(fontSize: 13.5, height: 1.35),
                                  ),
                                ),
                                IconButton(
                                  tooltip: l10n.bridgeUnlink,
                                  icon: Icon(Icons.close, size: 18, color: MagnupColors.muted),
                                  onPressed: () async {
                                    if (await _confirm(context, l10n.bridgeUnlink, l10n.bridgeUnlinkBody(l.channel), action: l10n.bridgeUnlink)) await call('bridge.link.remove', {'link': l.id});
                                  },
                                ),
                              ]),
                            ),
                          if (x.state == 'on')
                            Padding(
                              padding: const EdgeInsetsDirectional.fromSTEB(60, 0, 12, 10),
                              child: x.channels.isEmpty
                                  ? Padding(
                                      padding: const EdgeInsetsDirectional.only(start: 8),
                                      child: Text(l10n.bridgeBotNowhere(x.network), style: TextStyle(fontSize: 13, height: 1.4, color: MagnupColors.muted)),
                                    )
                                  : Align(
                                      alignment: AlignmentDirectional.centerStart,
                                      child: TextButton.icon(
                                        icon: const Icon(Icons.add_link, size: 18),
                                        label: Text(l10n.bridgeLinkChannel),
                                        onPressed: () => showDialog<void>(context: context, builder: (_) => _LinkDialog(session: session, bot: x)),
                                      ),
                                    ),
                            ),
                        ]),
                    ],
                  ),
                Text(l10n.bridgeNotEncrypted, style: TextStyle(fontSize: 13, height: 1.45, color: MagnupColors.muted)),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

class _BotDialog extends StatefulWidget {
  const _BotDialog({required this.session});
  final AccountSession session;

  @override
  State<_BotDialog> createState() => _BotDialogState();
}

class _BotDialogState extends State<_BotDialog> {
  final _token = TextEditingController(), _app = TextEditingController();
  late String _net = widget.session.bridges.botNetworks.first;
  bool _busy = false;

  @override
  void dispose() {
    _token.dispose();
    _app.dispose();
    super.dispose();
  }

  Future<void> _go() async {
    setState(() => _busy = true);
    final (r, err) = await AppScope.read(context).bridgeCall(widget.session, 'bridge.bot.add', {'network': _net, 'token': _token.text.trim(), if (_net == 'slack') 'app_token': _app.text.trim()});
    if (!mounted) return;
    setState(() => _busy = false);
    r != null ? Navigator.pop(context) : _toast(context, err);
  }

  @override
  Widget build(BuildContext context) {
    final nets = widget.session.bridges.botNetworks;
    return _FormDialog(
      title: l10n.bridgeAddBot,
      icon: channelIcon(_net),
      iconColor: _channelHue(_net),
      saveLabel: l10n.commonAdd,
      watch: [_token, _app],
      ready: () => !_busy && _token.text.trim().isNotEmpty && (_net != 'slack' || _app.text.trim().isNotEmpty),
      onSave: _go,
      children: [
        if (nets.length > 1)
          SegmentedButton<String>(
            showSelectedIcon: false,
            segments: [for (final n in nets) ButtonSegment(value: n, label: Text(networkName(n)))],
            selected: {_net},
            onSelectionChanged: (v) => setState(() {
              _net = v.first;
              _token.clear();
              _app.clear();
            }),
          ),
        Text(l10n.bridgeBotHelp(_net), style: TextStyle(fontSize: 13.5, height: 1.5, color: MagnupColors.muted)),
        if (_net == 'slack')
          _ManifestButton(text: _slackBot)
        else
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: OutlinedButton.icon(
              icon: const Icon(Icons.open_in_new, size: 17),
              label: Text(l10n.bridgeDiscordApps),
              onPressed: () => launchUrl(Uri.parse('https://discord.com/developers/applications'), mode: LaunchMode.externalApplication),
            ),
          ),
        _SecretField(controller: _token, label: l10n.bridgeBotToken, help: _net == 'slack' ? 'xoxb-…' : null),
        if (_net == 'slack') _SecretField(controller: _app, label: l10n.bridgeAppToken, help: 'xapp-…'),
      ],
    );
  }
}

class _LinkDialog extends StatefulWidget {
  const _LinkDialog({required this.session, required this.bot});
  final AccountSession session;
  final BridgeBot bot;

  @override
  State<_LinkDialog> createState() => _LinkDialogState();
}

class _LinkDialogState extends State<_LinkDialog> {
  final _here = ValueNotifier<String?>(null), _there = ValueNotifier<String?>(null);

  @override
  void dispose() {
    _here.dispose();
    _there.dispose();
    super.dispose();
  }

  Future<void> _go() async {
    final (r, err) = await AppScope.read(context).bridgeCall(widget.session, 'bridge.link.add', {'bot': widget.bot.id, 'channel': _here.value, 'external': _there.value});
    if (!mounted) return;
    r != null ? Navigator.pop(context) : _toast(context, err);
  }

  @override
  Widget build(BuildContext context) {
    final s = widget.session;
    // Text channels I manage, that are not encrypted: the only ones the server takes.
    final mine = [
      for (final b in s.buffers.values)
        if (b.isChannel && b.joined && b.kind == 'text' && b.e2eeChannel == null && s.can(P.manageChannel, b)) b.name
    ]..sort();
    final net = networkName(widget.bot.network);
    Widget pick(ValueNotifier<String?> v, String label, List<(String, String)> items) => ValueListenableBuilder(
          valueListenable: v,
          builder: (_, x, __) => DropdownButtonFormField<String>(
            isExpanded: true,
            initialValue: x,
            decoration: InputDecoration(labelText: label),
            items: [for (final (id, name) in items) DropdownMenuItem(value: id, child: Text(name, overflow: TextOverflow.ellipsis))],
            onChanged: (n) => v.value = n,
          ),
        );
    return _FormDialog(
      title: l10n.bridgeLinkChannel,
      icon: Icons.sync_alt,
      help: l10n.bridgeLinkHelp(net),
      saveLabel: l10n.bridgeLinkGo,
      watch: [_here, _there],
      ready: () => _here.value != null && _there.value != null,
      onSave: _go,
      children: [
        if (mine.isEmpty)
          Text(l10n.bridgeNoChannels, style: TextStyle(color: MagnupColors.warning, height: 1.4))
        else
          pick(_here, l10n.bridgeHere, [for (final c in mine) (c, c)]),
        pick(_there, l10n.bridgeThere(net), widget.bot.channels),
      ],
    );
  }
}

/// In a channel's settings: what it is linked with, whoever linked it.
class ChannelBridges extends StatefulWidget {
  const ChannelBridges({super.key, required this.session, required this.channel});
  final AccountSession session;
  final String channel;

  @override
  State<ChannelBridges> createState() => _ChannelBridgesState();
}

class _ChannelBridgesState extends State<ChannelBridges> {
  List<Map<String, dynamic>> _links = const [];

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _load());
  }

  Future<void> _load() async {
    if (!mounted) return;
    final (r, _) = await AppScope.read(context).bridgeCall(widget.session, 'bridge.links', {'channel': widget.channel});
    if (mounted && r != null) setState(() => _links = supportMaps(r['links']));
  }

  @override
  Widget build(BuildContext context) {
    if (_links.isEmpty) return const SizedBox.shrink();
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      const SizedBox(height: 10),
      Text(l10n.bridgeLinks, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
      for (final l in _links)
        ListTile(
          contentPadding: EdgeInsets.zero,
          leading: _IconTile(channelIcon('${l['network']}'), color: _channelHue('${l['network']}')),
          title: Text('${networkName('${l['network']}')} · ${l['name']}'),
          subtitle: Text(l10n.bridgeLinkedBy('${l['by']}'), style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
          trailing: TextButton(
            onPressed: () async {
              if (!await _confirm(context, l10n.bridgeUnlink, l10n.bridgeUnlinkBody(widget.channel), action: l10n.bridgeUnlink) || !context.mounted) return;
              final (_, err) = await AppScope.read(context).bridgeCall(widget.session, 'bridge.link.remove', {'link': l['id']});
              if (!context.mounted) return;
              _toast(context, err);
              await _load();
            },
            child: Text(l10n.bridgeUnlink),
          ),
        ),
      Divider(color: MagnupColors.border),
    ]);
  }
}
