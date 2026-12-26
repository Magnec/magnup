// Mesaj Kutusu (karar 0043, redesigned by karar 0052 §A; docs/GELEN-KUTUSU.md).
// Two tabs: Mesajlar (one row per private conversation) and Etkinlik (mentions, replies
// and thread replies grouped per channel and message, under day headers). An item is read
// when it is opened; phones swipe to mark read or hide, desktops show buttons on hover.

import 'dart:async';

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'inbox_format.dart';
import 'magnup_pages.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class InboxView extends StatefulWidget {
  const InboxView({super.key, required this.session});
  final AccountSession session;

  @override
  State<InboxView> createState() => _InboxViewState();
}

enum _Tab { chats, activity }

class _InboxViewState extends State<InboxView> {
  late _Tab _tab = widget.session.inboxChats == 0 && widget.session.inboxActivity > 0 ? _Tab.activity : _Tab.chats;
  List<InboxChat>? _chats;
  List<InboxGroup>? _groups;
  bool _chatsMore = false, _groupsMore = false, _loading = false, _error = false, _again = false;
  int? _groupsCursor;
  int _tick = -1;

  final _search = TextEditingController();
  Timer? _searchTimer;
  String _query = '';
  (List<InboxChat>, List<(String, ChatLine)>, List<InboxGroup>)? _found;
  bool _searching = false;

  String get _id => widget.session.info.id;

  @override
  void dispose() {
    _search.dispose();
    _searchTimer?.cancel();
    super.dispose();
  }

  Future<void> _load({bool older = false}) async {
    if (_loading) {
      // Something changed while a page was on its way: load again once it is here.
      if (!older) _again = true;
      return;
    }
    setState(() => _loading = true);
    final app = AppScope.of(context);
    final tab = _tab;
    if (tab == _Tab.chats) {
      final before = older && (_chats?.isNotEmpty ?? false) ? _chats!.last.last : null;
      final r = await app.loadInboxChats(_id, before: before);
      if (!mounted) return;
      setState(() {
        _error = r == null && _chats == null;
        if (r != null) {
          _chats = older ? [...?_chats, ...r.$1] : r.$1;
          _chatsMore = r.$2;
        }
      });
    } else {
      final r = await app.loadInboxActivity(_id, before: older ? _groupsCursor : null);
      if (!mounted) return;
      setState(() {
        _error = r == null && _groups == null;
        if (r != null) {
          _groups = older ? [...?_groups, ...r.$1] : r.$1;
          _groupsCursor = r.$2 ?? _groupsCursor;
          _groupsMore = r.$3;
        }
      });
    }
    if (!mounted) return;
    setState(() => _loading = false);
    // The tab changed while this one loaded, or the inbox changed: load the one on screen.
    final again = _again;
    _again = false;
    if (_tab != tab || again) _load();
  }

  void _setTab(_Tab t) {
    if (t == _tab) return;
    setState(() => _tab = t);
    _load();
  }

  void _onQuery(String q) {
    _searchTimer?.cancel();
    _searchTimer = Timer(const Duration(milliseconds: 350), () async {
      final query = q.trim();
      if (!mounted) return;
      setState(() {
        _query = query;
        if (query.length < 2) _found = null;
      });
      if (query.length < 2) return;
      setState(() => _searching = true);
      final r = await AppScope.of(context).searchInbox(_id, query);
      if (!mounted || _query != query) return;
      setState(() {
        _searching = false;
        _found = r ?? (const [], const [], const []);
      });
    });
  }

  // ---------------------------------------------------------------- actions

  void _openChat(InboxChat c) {
    final app = AppScope.of(context);
    setState(() => c.unread = 0);
    app.select(_id, c.peer);
  }

  Future<void> _openGroup(InboxGroup g) async {
    final app = AppScope.of(context);
    if (g.unread > 0) {
      setState(() => g.unread = 0);
      unawaited(app.inboxRead(_id, groups: [g.id]));
    }
    final l = g.line;
    final root = l.thread ?? (g.kind == 'thread' && g.ref != null ? '${g.ref}' : null);
    if (root != null) {
      app.select(_id, g.buffer);
      await app.openThreadOf(_id, g.buffer, root);
    } else if (l.msgid != null) {
      await app.openMessage(_id, g.buffer, l.msgid!);
    } else {
      app.select(_id, g.buffer);
    }
  }

  void _readChat(InboxChat c) {
    setState(() => c.unread = 0);
    AppScope.of(context).inboxRead(_id, chats: [c.peer]);
  }

  void _readGroup(InboxGroup g) {
    setState(() => g.unread = 0);
    AppScope.of(context).inboxRead(_id, groups: [g.id]);
  }

  /// Servers older than 3.2 cannot hide or mute: say so instead of losing the row until
  /// the next reload.
  bool _legacy() {
    if (!widget.session.inboxLegacy) return false;
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(
        behavior: SnackBarBehavior.floating,
        width: snackWidth(context, 380),
        duration: const Duration(seconds: 3),
        content: Text(l10n.inboxHideUnsupported),
      ));
    return true;
  }

  void _hideChat(InboxChat c) {
    if (_legacy()) return;
    setState(() {
      _chats?.remove(c);
      _found?.$1.remove(c);
    });
    AppScope.of(context).inboxHide(_id, chats: [c.peer]);
  }

  void _hideGroup(InboxGroup g) {
    if (_legacy()) return;
    setState(() {
      _groups?.remove(g);
      _found?.$3.remove(g);
    });
    AppScope.of(context).inboxHide(_id, groups: [g.id]);
  }

  Future<void> _mute(String buffer, bool muted) async {
    final messenger = ScaffoldMessenger.of(context);
    final err = await AppScope.of(context).setInboxMuted(_id, buffer, muted);
    if (!mounted) return;
    for (final c in _chats ?? const <InboxChat>[]) {
      if (c.peer.toLowerCase() == buffer.toLowerCase()) c.muted = muted;
    }
    setState(() {});
    messenger
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(
        behavior: SnackBarBehavior.floating,
        width: snackWidth(context, 380),
        duration: const Duration(seconds: 3),
        content: Text(err ?? (muted ? l10n.inboxMuted(buffer) : l10n.inboxUnmuted(buffer))),
      ));
  }

  void _readAll() {
    final app = AppScope.of(context);
    setState(() {
      if (_tab == _Tab.chats) {
        for (final c in _chats ?? const <InboxChat>[]) {
          c.unread = 0;
        }
      } else {
        for (final g in _groups ?? const <InboxGroup>[]) {
          g.unread = 0;
        }
      }
    });
    app.inboxRead(_id, all: _tab == _Tab.chats ? 'chats' : 'activity');
  }

  // ---------------------------------------------------------------- layout

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    if (_tick != app.inboxTick) {
      _tick = app.inboxTick;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _load();
      });
    }
    final s = widget.session;
    final phone = MediaQuery.sizeOf(context).width < 600;
    final unreadHere = _tab == _Tab.chats ? s.inboxChats : s.inboxActivity;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: EdgeInsetsDirectional.fromSTEB(phone ? 12 : 16, 12, phone ? 8 : 16, 8),
        child: Row(children: [
          Expanded(
            child: Container(
              height: 40,
              decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(20)),
              child: TextField(
                controller: _search,
                onChanged: _onQuery,
                textAlignVertical: TextAlignVertical.center,
                style: const TextStyle(fontSize: 14),
                decoration: InputDecoration(
                  isCollapsed: true,
                  border: InputBorder.none,
                  hintText: l10n.inboxSearchHint,
                  hintStyle: TextStyle(color: MagnupColors.muted, fontSize: 14),
                  prefixIcon: Icon(Icons.search, size: 20, color: MagnupColors.muted),
                  suffixIcon: _query.isEmpty && _search.text.isEmpty
                      ? null
                      : IconButton(
                          tooltip: l10n.commonClear,
                          icon: Icon(Icons.close, size: 18, color: MagnupColors.muted),
                          onPressed: () {
                            _search.clear();
                            _onQuery('');
                          },
                        ),
                ),
              ),
            ),
          ),
          const SizedBox(width: 4),
          IconButton(
            tooltip: l10n.inboxMarkAllRead,
            onPressed: unreadHere > 0 || _hasUnreadShown ? _readAll : null,
            icon: const Icon(Icons.done_all_rounded),
          ),
        ]),
      ),
      if (_query.length < 2)
        Padding(
          padding: EdgeInsets.symmetric(horizontal: phone ? 12 : 16),
          child: Row(children: [
            Flexible(child: _TabButton(label: l10n.inboxTabMessages, count: s.inboxChats, selected: _tab == _Tab.chats, onTap: () => _setTab(_Tab.chats))),
            const SizedBox(width: 8),
            Flexible(child: _TabButton(label: l10n.inboxTabActivity, count: s.inboxActivity, selected: _tab == _Tab.activity, onTap: () => _setTab(_Tab.activity))),
          ]),
        ),
      const SizedBox(height: 6),
      Expanded(child: _query.length >= 2 ? _results(phone) : (_tab == _Tab.chats ? _chatList(phone) : _activityList(phone))),
    ]);
  }

  bool get _hasUnreadShown =>
      _tab == _Tab.chats ? (_chats?.any((c) => c.unread > 0) ?? false) : (_groups?.any((g) => g.unread > 0) ?? false);

  Widget _failed() => EmptyPage(
        icon: Icons.cloud_off,
        title: l10n.inboxLoadFailed,
        text: l10n.inboxCheckConnection,
        action: FilledButton(onPressed: _load, child: Text(l10n.commonRetry)),
      );

  /// A list that asks for older rows when scrolled near its end.
  Widget _pagedList({required int count, required bool more, required IndexedWidgetBuilder item}) {
    return RefreshIndicator(
      onRefresh: _load,
      child: NotificationListener<ScrollNotification>(
        onNotification: (n) {
          if (more && !_loading && n.metrics.extentAfter < 300) _load(older: true);
          return false;
        },
        child: ListView.builder(
          padding: const EdgeInsets.fromLTRB(6, 2, 6, 16),
          itemCount: count + (more ? 1 : 0),
          itemBuilder: (ctx, i) => i == count
              ? const Padding(padding: EdgeInsets.all(16), child: Center(child: SizedBox(width: 22, height: 22, child: CircularProgressIndicator(strokeWidth: 2))))
              : item(ctx, i),
        ),
      ),
    );
  }

  Widget _chatList(bool phone) {
    final chats = _chats;
    if (chats == null) return _error ? _failed() : const Center(child: CircularProgressIndicator());
    if (chats.isEmpty) {
      return EmptyPage(
        icon: Icons.chat_bubble_outline_rounded,
        title: l10n.inboxNoDms,
        text: l10n.inboxNoDmsHelp,
      );
    }
    return _pagedList(count: chats.length, more: _chatsMore, item: (ctx, i) => _chatRow(chats[i], phone));
  }

  Widget _activityList(bool phone) {
    final groups = _groups;
    if (groups == null) return _error ? _failed() : const Center(child: CircularProgressIndicator());
    if (groups.isEmpty) {
      return EmptyPage(
        icon: Icons.notifications_none_rounded,
        title: l10n.inboxNoActivity,
        text: l10n.inboxNoActivityHelp,
      );
    }
    final rows = withDayHeaders(groups, (g) => g.time, DateTime.now());
    return _pagedList(
      count: rows.length,
      more: _groupsMore,
      item: (ctx, i) {
        final r = rows[i];
        return r is String ? _DayHeader(r, first: i == 0) : _groupRow(r as InboxGroup, phone);
      },
    );
  }

  Widget _results(bool phone) {
    final f = _found;
    if (f == null || _searching && f.$1.isEmpty && f.$2.isEmpty && f.$3.isEmpty) {
      return const Center(child: CircularProgressIndicator());
    }
    if (f.$1.isEmpty && f.$2.isEmpty && f.$3.isEmpty) {
      return EmptyPage(icon: Icons.search_off_rounded, title: l10n.commonNoResults, text: l10n.inboxNoMatch(_query));
    }
    final app = AppScope.of(context);
    return ListView(padding: const EdgeInsets.fromLTRB(6, 2, 6, 16), children: [
      if (f.$1.isNotEmpty) ...[_DayHeader(l10n.inboxPeople, first: true), for (final c in f.$1) _chatRow(c, phone)],
      if (f.$2.isNotEmpty) ...[
        _DayHeader(l10n.inboxDms, first: f.$1.isEmpty),
        for (final (buffer, line) in f.$2)
          _MessageHit(
            session: widget.session,
            buffer: buffer,
            line: line,
            onTap: () => line.msgid == null ? app.select(_id, buffer) : app.openMessage(_id, buffer, line.msgid!),
          ),
      ],
      if (f.$3.isNotEmpty) ...[_DayHeader(l10n.inboxTabActivity, first: f.$1.isEmpty && f.$2.isEmpty), for (final g in f.$3) _groupRow(g, phone)],
    ]);
  }

  // ---------------------------------------------------------------- rows

  Widget _chatRow(InboxChat c, bool phone) {
    final muted = widget.session.inboxMuted.contains(c.peer.toLowerCase()) || c.muted;
    return _Swipeable(
      key: ValueKey('chat-${c.peer}'),
      phone: phone,
      unread: c.unread > 0,
      onRead: () => _readChat(c),
      onHide: () => _hideChat(c),
      canHide: !widget.session.inboxLegacy,
      menu: [
        if (c.unread > 0) _MenuAction(Icons.done_rounded, l10n.inboxMarkRead, () => _readChat(c)),
        _MenuAction(muted ? Icons.notifications_active_outlined : Icons.notifications_off_outlined, muted ? l10n.inboxUnmute : l10n.inboxMute, () => _mute(c.peer, !muted)),
        _MenuAction(Icons.visibility_off_outlined, l10n.inboxHide, () => _hideChat(c)),
      ],
      child: _ChatTile(session: widget.session, chat: c, muted: muted, onTap: () => _openChat(c)),
    );
  }

  Widget _groupRow(InboxGroup g, bool phone) {
    final muted = widget.session.inboxMuted.contains(g.buffer.toLowerCase());
    return _Swipeable(
      key: ValueKey('group-${g.id}'),
      phone: phone,
      unread: g.unread > 0,
      onRead: () => _readGroup(g),
      onHide: () => _hideGroup(g),
      canHide: !widget.session.inboxLegacy,
      menu: [
        if (g.unread > 0) _MenuAction(Icons.done_rounded, l10n.inboxMarkRead, () => _readGroup(g)),
        _MenuAction(Icons.visibility_off_outlined, l10n.inboxHide, () => _hideGroup(g)),
        _MenuAction(
          muted ? Icons.notifications_active_outlined : Icons.notifications_off_outlined,
          muted ? l10n.inboxUnmuteBuffer(g.buffer) : l10n.inboxMuteBuffer(g.buffer),
          () => _mute(g.buffer, !muted),
        ),
      ],
      child: InboxGroupTile(session: widget.session, group: g, onTap: () => _openGroup(g)),
    );
  }
}

// ------------------------------------------------------------------ pieces

class _TabButton extends StatelessWidget {
  const _TabButton({required this.label, required this.count, required this.selected, required this.onTap});
  final String label;
  final int count;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final fg = selected ? MagnupColors.onAccent : MagnupColors.text;
    return Semantics(
      button: true,
      selected: selected,
      child: Material(
      color: selected ? MagnupColors.accent : MagnupColors.panel2,
      borderRadius: BorderRadius.circular(18),
      child: InkWell(
        borderRadius: BorderRadius.circular(18),
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 7),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Flexible(child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: fg, fontWeight: FontWeight.w700, fontSize: 13.5))),
            if (count > 0) ...[
              const SizedBox(width: 6),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                decoration: BoxDecoration(
                  color: selected ? MagnupColors.onAccent.withValues(alpha: 0.2) : MagnupColors.accent,
                  borderRadius: BorderRadius.circular(10),
                ),
                child: Text(count > 99 ? '99+' : '$count', style: TextStyle(color: selected ? fg : MagnupColors.onAccent, fontSize: 11.5, fontWeight: FontWeight.w800)),
              ),
            ],
          ]),
        ),
      ),
      ),
    );
  }
}

class _DayHeader extends StatelessWidget {
  const _DayHeader(this.label, {this.first = false});
  final String label;
  final bool first;

  @override
  Widget build(BuildContext context) => Padding(
        padding: EdgeInsets.fromLTRB(12, first ? 6 : 16, 12, 6),
        child: Text(upperCase(label), style: TextStyle(color: MagnupColors.muted, fontSize: 11.5, fontWeight: FontWeight.w800, letterSpacing: 0.8)),
      );
}

class _MenuAction {
  const _MenuAction(this.icon, this.label, this.run);
  final IconData icon;
  final String label;
  final VoidCallback run;
}

/// A row with its actions: on phones swipe right to mark read, left to hide, long-press
/// for the menu; on desktops the buttons show on hover.
class _Swipeable extends StatefulWidget {
  const _Swipeable({super.key, required this.phone, required this.unread, required this.onRead, required this.onHide, required this.menu, required this.child, this.canHide = true});

  /// False on servers older than 3.2: a swipe to hide springs back (and [onHide] says why).
  final bool canHide;
  final bool phone, unread;
  final VoidCallback onRead, onHide;
  final List<_MenuAction> menu;
  final Widget child;

  @override
  State<_Swipeable> createState() => _SwipeableState();
}

class _SwipeableState extends State<_Swipeable> {
  bool _hover = false;

  Future<void> _showMenu(Offset at) async {
    final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
    final picked = await showMenu<_MenuAction>(
      context: context,
      position: RelativeRect.fromRect(at & const Size(1, 1), Offset.zero & overlay.size),
      items: [
        for (final a in widget.menu)
          PopupMenuItem(value: a, child: Row(children: [Icon(a.icon, size: 18), const SizedBox(width: 10), Flexible(child: Text(a.label))])),
      ],
    );
    picked?.run();
  }

  Widget _bg(Color color, IconData icon, String label, AlignmentGeometry align) => Container(
        margin: const EdgeInsets.symmetric(vertical: 1),
        decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(12)),
        padding: const EdgeInsets.symmetric(horizontal: 22),
        alignment: align,
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          Icon(icon, color: Colors.white),
          const SizedBox(height: 2),
          Text(label, style: const TextStyle(color: Colors.white, fontSize: 11.5, fontWeight: FontWeight.w700)),
        ]),
      );

  @override
  Widget build(BuildContext context) {
    final body = GestureDetector(
      onLongPressStart: (d) => _showMenu(d.globalPosition),
      onSecondaryTapDown: (d) => _showMenu(d.globalPosition),
      child: widget.child,
    );
    if (widget.phone) {
      return Dismissible(
        key: widget.key!,
        background: _bg(MagnupColors.accent, Icons.done_rounded, l10n.inboxSwipeRead, AlignmentDirectional.centerStart),
        secondaryBackground: _bg(MagnupColors.danger, Icons.visibility_off_outlined, l10n.inboxHide, AlignmentDirectional.centerEnd),
        direction: widget.unread ? DismissDirection.horizontal : DismissDirection.endToStart,
        dismissThresholds: const {DismissDirection.startToEnd: 0.3, DismissDirection.endToStart: 0.4},
        confirmDismiss: (dir) async {
          if (dir == DismissDirection.startToEnd) {
            widget.onRead();
            return false; // stays in the list, now read
          }
          if (!widget.canHide) {
            widget.onHide();
            return false;
          }
          return true;
        },
        onDismissed: (_) => widget.onHide(),
        child: body,
      );
    }
    return MouseRegion(
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Stack(children: [
        body,
        if (_hover)
          PositionedDirectional(
            end: 10,
            top: 0,
            bottom: 0,
            child: Center(
              child: Material(
                color: MagnupColors.panel,
                elevation: 2,
                borderRadius: BorderRadius.circular(10),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  if (widget.unread) _HoverButton(icon: Icons.done_rounded, tip: l10n.inboxMarkRead, onTap: widget.onRead),
                  _HoverButton(icon: Icons.visibility_off_outlined, tip: l10n.inboxHide, onTap: widget.onHide),
                  Builder(
                    builder: (ctx) => _HoverButton(
                      icon: Icons.more_horiz_rounded,
                      tip: l10n.inboxMore,
                      onTap: () {
                        final box = ctx.findRenderObject() as RenderBox;
                        _showMenu(box.localToGlobal(box.size.bottomLeft(Offset.zero)));
                      },
                    ),
                  ),
                ]),
              ),
            ),
          ),
      ]),
    );
  }
}

class _HoverButton extends StatelessWidget {
  const _HoverButton({required this.icon, required this.tip, required this.onTap});
  final IconData icon;
  final String tip;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => IconButton(
        tooltip: tip,
        visualDensity: VisualDensity.compact,
        iconSize: 18,
        onPressed: onTap,
        icon: Icon(icon, color: MagnupColors.text),
      );
}

/// The surface of a row: rounded, tinted when unread, highlighted on hover.
class _RowSurface extends StatelessWidget {
  const _RowSurface({required this.unread, required this.onTap, required this.child});
  final bool unread;
  final VoidCallback onTap;
  final Widget child;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 1),
        child: Material(
          color: unread ? MagnupColors.accent.withValues(alpha: 0.07) : Colors.transparent,
          borderRadius: BorderRadius.circular(12),
          child: InkWell(
            borderRadius: BorderRadius.circular(12),
            hoverColor: MagnupColors.panel2,
            onTap: onTap,
            child: Padding(padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 10), child: child),
          ),
        ),
      );
}

String _nameOf(AccountSession s, String user) => s.displayNames[user.toLowerCase()] ?? user;

/// One line of a message for a preview: the text, or what it holds.
String inboxPreview(ChatLine l) {
  if (l.deleted) return l10n.inboxMsgDeleted;
  final text = l.text.replaceAll(RegExp(r'\s+'), ' ').trim();
  if (text.isNotEmpty) return text;
  if (l.extra?['voice'] != null) return l10n.inboxVoiceMsg;
  if (l.extra?['poll'] != null || l.poll != null) return l10n.inboxPoll;
  if (l.attachments.isNotEmpty) return l.attachments.first.isImage ? l10n.inboxPhoto : '📎 ${l.attachments.first.name}';
  return l10n.inboxAttachment;
}

class _ChatTile extends StatelessWidget {
  const _ChatTile({required this.session, required this.chat, required this.muted, required this.onTap});
  final AccountSession session;
  final InboxChat chat;
  final bool muted;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final l = chat.line;
    final unread = chat.unread > 0 && !muted;
    final status = session.presence[chat.peer.toLowerCase()];
    return _RowSurface(
      unread: unread,
      onTap: onTap,
      child: Row(children: [
        NickAvatar(nick: chat.peer, size: 48, online: status == null ? null : true, away: status == 'away', dnd: status == 'dnd'),
        const SizedBox(width: 12),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Row(children: [
              Expanded(
                child: Text(
                  _nameOf(session, chat.peer),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(fontSize: 15, fontWeight: unread ? FontWeight.w800 : FontWeight.w600),
                ),
              ),
              if (muted) ...[Icon(Icons.notifications_off_outlined, size: 15, color: MagnupColors.muted), const SizedBox(width: 6)],
              Text(
                inboxAgo(l.time, DateTime.now()),
                style: TextStyle(fontSize: 12, color: chat.unread > 0 ? MagnupColors.accent : MagnupColors.muted, fontWeight: chat.unread > 0 ? FontWeight.w700 : null),
              ),
            ]),
            const SizedBox(height: 3),
            Row(children: [
              Expanded(
                child: Text(
                  '${l.isSelf ? '${l10n.inboxYouPrefix}: ' : ''}${inboxPreview(l)}',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(fontSize: 13.5, color: unread ? MagnupColors.text : MagnupColors.muted, fontWeight: unread ? FontWeight.w600 : null),
                ),
              ),
              if (chat.unread > 0) ...[
                const SizedBox(width: 8),
                _CountPill(count: chat.unread, dim: muted),
              ],
            ]),
          ]),
        ),
      ]),
    );
  }
}

class _CountPill extends StatelessWidget {
  const _CountPill({required this.count, this.dim = false});
  final int count;
  final bool dim;

  @override
  Widget build(BuildContext context) => Container(
        constraints: const BoxConstraints(minWidth: 20),
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
        decoration: BoxDecoration(color: dim ? MagnupColors.muted : MagnupColors.accent, borderRadius: BorderRadius.circular(10)),
        child: Text(
          count > 99 ? '99+' : '$count',
          textAlign: TextAlign.center,
          style: TextStyle(color: dim ? MagnupColors.panel : MagnupColors.onAccent, fontSize: 11.5, fontWeight: FontWeight.w800),
        ),
      );
}

/// One activity group: overlapping avatars with the kind's badge, a title such as
/// "Ece ve 3 kişi seni #genel'de andı", the newest message and the time.
class InboxGroupTile extends StatelessWidget {
  const InboxGroupTile({super.key, required this.session, required this.group, required this.onTap});
  final AccountSession session;
  final InboxGroup group;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final g = group;
    final unread = g.unread > 0;
    final title = inboxGroupTitle(
      kind: g.kind,
      people: [for (final p in g.people) _nameOf(session, p)],
      peopleCount: g.peopleCount,
      count: g.count,
      channel: g.buffer,
    );
    final icon = switch (g.kind) { 'reply' => Icons.reply_rounded, 'thread' => Icons.forum_rounded, _ => Icons.alternate_email_rounded };
    final quote = g.about;
    final preview = inboxPreview(g.line);
    return _RowSurface(
      unread: unread,
      onTap: onTap,
      child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        SizedBox(
          width: 48,
          height: 48,
          child: Stack(clipBehavior: Clip.none, children: [
            if (g.people.length > 1) ...[
              PositionedDirectional(start: 0, top: 0, child: NickAvatar(nick: g.people[1], size: 34)),
              PositionedDirectional(
                end: 0,
                bottom: 0,
                child: Container(
                  decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: MagnupColors.panel, width: 2)),
                  child: NickAvatar(nick: g.people.first, size: 34),
                ),
              ),
            ] else
              NickAvatar(nick: g.people.isEmpty ? '?' : g.people.first, size: 48),
            PositionedDirectional(
              end: -3,
              bottom: -3,
              child: Container(
                width: 20,
                height: 20,
                decoration: BoxDecoration(color: MagnupColors.accent, shape: BoxShape.circle, border: Border.all(color: MagnupColors.panel, width: 2)),
                child: Icon(icon, size: 11, color: MagnupColors.onAccent),
              ),
            ),
          ]),
        ),
        const SizedBox(width: 12),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Expanded(
                child: Text.rich(
                  TextSpan(children: [
                    for (final (text, bold) in title)
                      TextSpan(text: text, style: TextStyle(fontWeight: bold ? FontWeight.w800 : (unread ? FontWeight.w500 : FontWeight.w400))),
                  ]),
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(fontSize: 14.5, height: 1.3, color: MagnupColors.text),
                ),
              ),
              const SizedBox(width: 8),
              Padding(
                padding: const EdgeInsets.only(top: 2),
                child: Text(inboxAgo(g.time, DateTime.now()), style: TextStyle(fontSize: 12, color: unread ? MagnupColors.accent : MagnupColors.muted)),
              ),
              if (unread) ...[
                const SizedBox(width: 6),
                Padding(
                  padding: const EdgeInsets.only(top: 6),
                  child: Container(width: 8, height: 8, decoration: BoxDecoration(color: MagnupColors.accent, shape: BoxShape.circle)),
                ),
              ],
            ]),
            const SizedBox(height: 4),
            if (g.kind != 'mention' && quote != null && quote.trim().isNotEmpty)
              Container(
                margin: const EdgeInsets.only(bottom: 4),
                padding: const EdgeInsetsDirectional.only(start: 8),
                decoration: BoxDecoration(border: Border(left: BorderSide(color: MagnupColors.border, width: 3))),
                child: Text(quote.replaceAll(RegExp(r'\s+'), ' '), maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
              ),
            Text.rich(
              TextSpan(children: [
                if (g.peopleCount > 1 || g.count > 1) TextSpan(text: '${bridgeOf(g.line)?.name ?? _nameOf(session, g.line.from ?? '')}: ', style: const TextStyle(fontWeight: FontWeight.w600)),
                TextSpan(text: preview),
              ]),
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 13.5, height: 1.35, color: unread ? MagnupColors.text : MagnupColors.muted),
            ),
            if (g.kind != 'mention') ...[
              const SizedBox(height: 3),
              Text(g.buffer, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
            ],
          ]),
        ),
      ]),
    );
  }
}

/// A private message found by the search.
class _MessageHit extends StatelessWidget {
  const _MessageHit({required this.session, required this.buffer, required this.line, required this.onTap});
  final AccountSession session;
  final String buffer;
  final ChatLine line;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => _RowSurface(
        unread: false,
        onTap: onTap,
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          NickAvatar(nick: bridgeOf(line)?.name ?? line.from ?? buffer, size: 40, stranger: bridgeOf(line) != null),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Row(children: [
                Expanded(
                  child: Text(
                    line.isSelf ? l10n.inboxYouTo(_nameOf(session, buffer)) : bridgeOf(line)?.name ?? _nameOf(session, line.from ?? buffer),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontWeight: FontWeight.w700),
                  ),
                ),
                Text(inboxAgo(line.time, DateTime.now()), style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
              ]),
              const SizedBox(height: 3),
              Text(inboxPreview(line), maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 13.5)),
            ]),
          ),
        ]),
      );
}
