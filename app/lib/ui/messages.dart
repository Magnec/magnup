// Message list: date separators, "Yeni mesajlar" line, search filter, and per-message
// hover actions (react, reply), reaction chips, reply quotes, clickable links, mentions
// and media previews.

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:scrollable_positioned_list/scrollable_positioned_list.dart';

import '../core/links.dart';
import '../core/guest.dart';
import '../core/models.dart';
import 'irc_text.dart';
import 'magnup_ui.dart' show fileSize;
import 'bot_ui.dart';
import 'message_extras.dart';
import 'previews.dart';
import 'image_viewer.dart';
import 'e2ee_media.dart';
import 'privacy_ui.dart' show disappearMark;
import 'nearby_ui.dart';
import 'scope.dart';
import 'theme.dart';
import 'theme_page.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';
import 'guest_ui.dart';
import 'table_link.dart';

const quickReactions = ['👍', '❤️', '😂', '😮', '😢', '🎉', '🔥', '👏'];

/// Accounts deleted with their messages kept (karar 0039) are renamed "silinmis-<id>".
final deletedAccount = RegExp(r'^silinmis-\d+$');

/// One entry of a message's "⋯" menu.
class MenuAction {
  const MenuAction(this.icon, this.label, this.run, {this.color});
  final IconData icon;
  final String label;
  final VoidCallback run;
  final Color? color;
}

class MessageCallbacks {
  const MessageCallbacks({
    required this.onNick,
    required this.onReact,
    required this.onReply,
    this.onSave,
    this.isSaved,
    required this.canReact,
    required this.autoPreview,
    required this.myNick,
    required this.nicks,
    this.onEdit,
    this.onDelete,
    this.canDelete,
    this.onThread,
    this.onPin,
    this.onMore,
    this.onVote,
    this.onJump,
    this.emoji = const {},
    this.bots = const {},
    this.onComponent,
    this.onDismiss,
  });

  /// Magnup bots (karar 0047): a click on a button or a choice in a select menu (returns an
  /// error to show), and closing an ephemeral message.
  final Future<String?> Function(ChatLine line, String component, List<String>? values)? onComponent;
  final void Function(ChatLine line)? onDismiss;

  /// Magnup: vote in a poll; open a message (forwards, reminders) by window and id.
  final Future<String?> Function(ChatLine line, List<int> options)? onVote;
  final void Function(String target, int id)? onJump;

  /// Magnup only: the "more" menu of a message (forward, remind me, report …) at a position.
  /// The "⋯" menu; `first` are the bar's own actions that live in that menu.
  final void Function(ChatLine line, Offset position, [List<MenuAction> first])? onMore;

  /// Lower-case names of bot accounts (shown with a BOT tag).
  final Set<String> bots;

  /// Magnup only: open a message's thread, pin or unpin it (null when not allowed).
  final void Function(ChatLine line)? onThread;
  final void Function(ChatLine line)? onPin;

  /// Magnup custom emoji: name -> picture URL.
  final Map<String, String> emoji;

  /// Magnup only: edit or delete a message.
  final void Function(ChatLine line)? onEdit;
  final void Function(ChatLine line)? onDelete;
  final bool Function(ChatLine line)? canDelete;

  final void Function(String nick, Offset position) onNick;
  final void Function(ChatLine line, String emoji) onReact;
  final void Function(ChatLine line) onReply;
  /// None for a guest: they keep nothing.
  final void Function(ChatLine line)? onSave;
  final bool Function(ChatLine line)? isSaved;
  final bool canReact;
  final bool autoPreview;
  final String myNick;

  /// Lower-case nicks in this window, for coloring names mentioned in messages.
  final Set<String> nicks;
}

class MessageList extends StatefulWidget {
  const MessageList({
    super.key,
    required this.buffer,
    required this.roles,
    required this.callbacks,
    this.query = '',
    this.onLoadOlder,
  });

  /// Magnup: asks the server for older messages when the top of the list comes near.
  final VoidCallback? onLoadOlder;

  final Buffer buffer;
  final Map<String, String> roles;
  final MessageCallbacks callbacks;
  final String query;

  @override
  State<MessageList> createState() => _MessageListState();
}

class _MessageListState extends State<MessageList> {
  final _scroll = ItemScrollController();
  final _positions = ItemPositionsListener.create();
  int _count = 0;
  String? _handledFocus;

  @override
  void initState() {
    super.initState();
    _positions.itemPositions.addListener(_onPositions);
  }

  @override
  void dispose() {
    _positions.itemPositions.removeListener(_onPositions);
    super.dispose();
  }

  /// The list is reversed, so the oldest item has the highest index. When it comes into
  /// view (or the list is too short to scroll), fetch the page before it.
  void _onPositions() {
    final w = widget;
    if (w.onLoadOlder == null || w.buffer.historyEnd || w.buffer.loadingOlder || w.query.trim().isNotEmpty) return;
    final pos = _positions.itemPositions.value;
    if (pos.isEmpty) return;
    var top = 0;
    for (final p in pos) {
      if (p.index > top) top = p.index;
    }
    if (top >= _count - 4) w.onLoadOlder!();
  }

  /// Consecutive messages from the same person within 5 minutes share one avatar.
  bool _continues(ChatLine prev, ChatLine cur) {
    const chat = {LineKind.message, LineKind.action};
    return chat.contains(prev.kind) &&
        chat.contains(cur.kind) &&
        prev.from == cur.from &&
        bridgeOf(prev)?.name == bridgeOf(cur)?.name &&
        cur.replyTo == null &&
        _sameDay(prev.time, cur.time) &&
        cur.time.difference(prev.time).inMinutes.abs() < 5;
  }

  @override
  Widget build(BuildContext context) {
    final buffer = widget.buffer;
    final all = buffer.lines;
    final q = widget.query.trim().toLowerCase();
    final indices = <int>[
      for (var i = 0; i < all.length; i++)
        if (q.isEmpty || all[i].text.toLowerCase().contains(q) || (all[i].from ?? '').toLowerCase().contains(q)) i,
    ];
    if (indices.isEmpty && (q.isNotEmpty || buffer.isServer)) {
      return Center(
        child: Text(q.isEmpty ? l10n.msgsEmpty : l10n.msgsNoResult, style: TextStyle(color: MagnupColors.muted)),
      );
    }

    // Build items oldest -> newest, then show them reversed (list pinned to the bottom).
    final items = <Widget>[];
    final paged = widget.onLoadOlder != null;
    // The start of a channel or private chat, like other chat apps show it.
    if (q.isEmpty && !buffer.isServer && (paged ? buffer.historyEnd : all.length < Buffer.maxLines)) {
      items.add(_WindowIntro(buffer: buffer));
    } else if (q.isEmpty && paged && buffer.loadingOlder) {
      items.add(const _OlderLoading());
    }
    final focus = buffer.focusMsgid;
    int? focusItem;
    ChatLine? prev;
    for (final idx in indices) {
      final line = all[idx];
      if (prev == null || !_sameDay(prev.time, line.time)) items.add(_DateSeparator(time: line.time));
      if (q.isEmpty && buffer.markerAt == idx) items.add(const _NewMarker());
      final grouped = q.isEmpty && prev != null && _continues(prev, line) && buffer.markerAt != idx;
      final focused = focus != null && line.msgid == focus;
      if (focused) focusItem = items.length;
      items.add(LineView(
        key: ObjectKey(line),
        line: line,
        grouped: grouped && !focused,
        focused: focused,
        role: widget.roles[(line.from ?? '').toLowerCase()],
        replied: line.replyTo == null ? null : buffer.byMsgid(line.replyTo!),
        callbacks: widget.callbacks,
        query: q,
      ));
      prev = line;
    }
    _count = items.length;

    // A search result or reply was opened: bring that message into view once.
    if (focus != null && focusItem != null && _handledFocus != focus) {
      _handledFocus = focus;
      final index = items.length - 1 - focusItem;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (_scroll.isAttached) _scroll.jumpTo(index: index, alignment: 0.35);
      });
    }

    return SelectionArea(
      child: ScrollablePositionedList.builder(
        reverse: true,
        itemScrollController: _scroll,
        itemPositionsListener: _positions,
        padding: const EdgeInsets.symmetric(vertical: 12),
        itemCount: items.length,
        itemBuilder: (_, i) => items[items.length - 1 - i],
      ),
    );
  }
}

class _OlderLoading extends StatelessWidget {
  const _OlderLoading();

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 18),
      child: Row(mainAxisAlignment: MainAxisAlignment.center, children: [
        SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2, color: MagnupColors.muted)),
        const SizedBox(width: 10),
        Text(l10n.msgsLoadingOlder, style: TextStyle(color: MagnupColors.muted, fontSize: 13.5)),
      ]),
    );
  }
}

bool _sameDay(DateTime a, DateTime b) => a.year == b.year && a.month == b.month && a.day == b.day;

String hhmm(DateTime t) => '${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}';

String dayLabel(DateTime t) {
  final now = DateTime.now();
  if (_sameDay(t, now)) return l10n.inboxDayToday;
  if (_sameDay(t, now.subtract(const Duration(days: 1)))) return l10n.inboxDayYesterday;
  final day = l10n.dateDayMonth(l10n.monthName('${t.month}'), '${t.day}');
  return t.year == now.year ? day : '$day ${t.year}';
}

class _WindowIntro extends StatelessWidget {
  const _WindowIntro({required this.buffer});
  final Buffer buffer;

  @override
  Widget build(BuildContext context) {
    final b = buffer;
    final topic = b.topic;
    return Padding(
      padding: const EdgeInsets.fromLTRB(20, 24, 20, 12),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        if (b.isChannel)
          Container(
            width: 64,
            height: 64,
            alignment: Alignment.center,
            decoration: BoxDecoration(color: MagnupColors.panel2, shape: BoxShape.circle, border: Border.all(color: MagnupColors.border)),
            child: Text('#', style: TextStyle(fontSize: 34, fontWeight: FontWeight.w300, color: MagnupColors.text)),
          )
        else
          NickAvatar(nick: b.name, size: 64),
        const SizedBox(height: 14),
        Text(
          b.isChannel ? l10n.msgsWelcomeChannel(b.name) : b.name,
          style: const TextStyle(fontSize: 24, fontWeight: FontWeight.w800, letterSpacing: -0.3),
        ),
        const SizedBox(height: 4),
        Text(
          b.isChannel
              ? (topic != null && topic.isNotEmpty ? l10n.msgsTopic(stripIrc(topic)) : l10n.msgsFirstVisible)
              : l10n.msgsDmStart(b.name),
          style: TextStyle(color: MagnupColors.muted, fontSize: 14.5),
        ),
        const SizedBox(height: 14),
        Divider(height: 1, color: MagnupColors.border),
      ]),
    );
  }
}

class _DateSeparator extends StatelessWidget {
  const _DateSeparator({required this.time});
  final DateTime time;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(18, 14, 18, 6),
      child: Row(children: [
        Expanded(child: Divider(color: MagnupColors.border)),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12),
          child: Text(dayLabel(time), style: TextStyle(fontSize: 12.5, color: MagnupColors.muted, fontWeight: FontWeight.w600)),
        ),
        Expanded(child: Divider(color: MagnupColors.border)),
      ]),
    );
  }
}

/// Between restored history and this session's messages.
class _SessionSeparator extends StatelessWidget {
  const _SessionSeparator();

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(18, 10, 18, 6),
      child: Row(children: [
        Expanded(child: Divider(color: MagnupColors.border)),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Icon(Icons.history, size: 14, color: MagnupColors.muted),
            const SizedBox(width: 6),
            Text(l10n.msgsPrevSession, style: TextStyle(fontSize: 12, color: MagnupColors.muted, fontWeight: FontWeight.w600)),
          ]),
        ),
        Expanded(child: Divider(color: MagnupColors.border)),
      ]),
    );
  }
}

class _NewMarker extends StatelessWidget {
  const _NewMarker();

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(18, 8, 18, 4),
      child: Row(children: [
        Expanded(child: Container(height: 1, color: MagnupColors.danger)),
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
          decoration: BoxDecoration(color: MagnupColors.danger, borderRadius: BorderRadius.circular(6)),
          child: Text(l10n.msgsNew, style: const TextStyle(fontSize: 11, fontWeight: FontWeight.w800, color: Colors.white)),
        ),
      ]),
    );
  }
}

class LineView extends StatefulWidget {
  const LineView({
    super.key,
    required this.line,
    required this.grouped,
    this.role,
    this.replied,
    required this.callbacks,
    this.query = '',
    this.focused = false,
  });

  final ChatLine line;
  final bool grouped;

  /// Opened from search or a reply quote: shown with a highlight.
  final bool focused;
  final String? role;
  final ChatLine? replied;
  final MessageCallbacks callbacks;
  final String query;

  @override
  State<LineView> createState() => _LineViewState();
}

class _LineViewState extends State<LineView> {
  /// A blocked person's message the user chose to look at (karar 0042).
  bool _revealed = false;

  bool _hover = false;

  ChatLine get line => widget.line;

  Widget _nickTarget(String nick, Widget child) => MouseRegion(
        cursor: SystemMouseCursors.click,
        child: GestureDetector(
          onTapUp: (d) => widget.callbacks.onNick(nick, d.globalPosition),
          onSecondaryTapUp: (d) => widget.callbacks.onNick(nick, d.globalPosition),
          child: child,
        ),
      );

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    if (app.classic) return _classic(app.monoFont);
    final base = TextStyle(fontSize: 15, height: 1.45, color: MagnupColors.text);
    switch (line.kind) {
      case LineKind.message:
      case LineKind.action:
      case LineKind.notice:
        final sess = app.current;
        if (!_revealed && sess != null && sess.isMagnup && !line.isSelf && sess.isBlocked(line.from ?? '')) return _blocked();
        return _chat(base);
      case LineKind.join:
        return _pill(base, MagnupColors.online, Icons.person_add_alt_1);
      case LineKind.leave:
        return _pill(base, MagnupColors.danger, Icons.logout);
      case LineKind.event:
        return _pill(base, MagnupColors.muted, Icons.info_outline);
      case LineKind.error:
        final retry = line.extra?['retry'];
        if (retry is String) {
          // A bot that did not answer: the command can be sent again (karar 0048).
          return Row(children: [
            Flexible(child: _plain(base.copyWith(color: MagnupColors.danger, fontSize: 13.5))),
            TextButton.icon(
              onPressed: () => AppScope.of(context).send(retry),
              icon: const Icon(Icons.refresh_rounded, size: 16),
              label: Text(l10n.msgsRetry),
            ),
          ]);
        }
        return _plain(base.copyWith(color: MagnupColors.danger, fontSize: 13.5));
      case LineKind.server:
        if (line.text == sessionMarker) return const _SessionSeparator();
        return _plain(base.copyWith(color: Color.lerp(MagnupColors.text, MagnupColors.muted, 0.4), fontSize: 13.5));
    }
  }

  Widget _blocked() => Padding(
        padding: const EdgeInsets.fromLTRB(16, 3, 16, 3),
        child: Row(children: [
          const SizedBox(width: 52),
          Icon(Icons.block, size: 15, color: MagnupColors.muted),
          const SizedBox(width: 8),
          Text(l10n.msgsBlocked, style: TextStyle(color: MagnupColors.muted, fontSize: 13.5, fontStyle: FontStyle.italic)),
          const SizedBox(width: 6),
          TextButton(
            style: TextButton.styleFrom(padding: const EdgeInsets.symmetric(horizontal: 8), minimumSize: const Size(0, 30)),
            onPressed: () => setState(() => _revealed = true),
            child: Text(l10n.msgsShow, style: const TextStyle(fontSize: 13)),
          ),
        ]),
      );

  Widget _chat(TextStyle base) {
    final cb = widget.callbacks;
    final from = line.from ?? '';
    final sess = AppScope.of(context).current;
    final roleColor = sess != null && sess.isMagnup ? sess.nameColor(from) : null;
    final nickColor = line.kind == LineKind.notice ? MagnupColors.warning : (roleColor ?? MagnupColors.nick(from));
    final textStyle = line.kind == LineKind.action ? base.copyWith(fontStyle: FontStyle.italic) : base;
    final urls = urlPattern.allMatches(line.text).map((m) => cleanUrl(m.group(0)!)).toList();
    final canReact = cb.canReact && line.msgid != null && line.kind != LineKind.notice;
    final hl = line.highlight;
    final themeCode = Palette.codePattern.hasMatch(line.text);
    // The theme card shows the theme; the long code itself is hidden from the text.
    // Bots (karar 0047): an answer to a command, a card-only message, an ephemeral message,
    // "… düşünüyor".
    final interaction = line.extra?['interaction'] is Map ? (line.extra!['interaction'] as Map).cast<String, dynamic>() : null;
    final command = line.extra?['command'];
    final embeds = embedsOf(line);
    final hideText = embeds.isNotEmpty && (line.text.trim() == embedSummary(embeds) || line.extra?['card_only'] == true);
    final ephemeral = line.extra?['ephemeral_id'] != null;
    final thinking = line.extra?['thinking'] != null;
    final quiet = ephemeral || thinking;
    final shownSpans = themeCode
        ? [for (final sp in line.spans) sp.withText(sp.text.replaceAll(Palette.codePattern, '').trimRight())]
        : line.spans;

    // Said on another network in a linked channel (5.0 K7): under that person's name.
    final there = bridgeOf(line);
    final body = Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      if (!widget.grouped)
        Padding(
          padding: const EdgeInsets.only(bottom: 2),
          child: Row(children: [
            Flexible(
              child: _nickTarget(
                from,
                Text(
                  line.kind == LineKind.notice ? '-$from-' : (there?.name ?? (deletedAccount.hasMatch(from) ? l10n.msgsDeletedUser : shownName(from))),
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(fontSize: 15.5, fontWeight: FontWeight.w700, color: nickColor),
                ),
              ),
            ),
            if (there != null) ...[const SizedBox(width: 6), BridgeTag(network: there.network)]
            else if (cb.bots.contains(from.toLowerCase())) ...[const SizedBox(width: 6), const BotTag()]
            else if (isGuestName(from)) ...[const SizedBox(width: 6), const GuestTag()],
            if (widget.role != null && widget.role != 'Member') ...[
              const SizedBox(width: 6),
              RoleIcon(role: widget.role!, size: 15),
            ],
            const SizedBox(width: 10),
            Text(hhmm(line.time), style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
            if (line.pinned) ...[
              const SizedBox(width: 8),
              Icon(Icons.push_pin, size: 13, color: MagnupColors.warning),
              const SizedBox(width: 3),
              Text('sabitlendi', style: TextStyle(fontSize: 12, color: MagnupColors.warning)),
            ],
            if (cb.isSaved?.call(line) ?? false) ...[
              const SizedBox(width: 6),
              Icon(Icons.bookmark, size: 14, color: MagnupColors.accent),
            ],
          ]),
        ),
      if (interaction != null)
        _InteractionHeader(user: interaction['user'] as String? ?? '', name: interaction['name'] as String?)
      else if (command is Map && command['name'] is String && line.kind != LineKind.action)
        _InteractionHeader(user: '', name: command['name'] as String),
      if (line.replyTo != null && !line.deleted) _ReplyQuote(replied: widget.replied),
      if (!line.deleted && line.extra?['title'] is String)
        ForumTitle(title: line.extra!['title'] as String, tags: [for (final t in (line.extra!['tags'] as List<dynamic>? ?? [])) '$t']),
      if (line.deleted)
        Text(l10n.msgsDeleted, style: base.copyWith(color: MagnupColors.muted, fontStyle: FontStyle.italic, fontSize: 14))
      else if (thinking)
        Row(mainAxisSize: MainAxisSize.min, children: [
          SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2, color: MagnupColors.muted)),
          const SizedBox(width: 10),
          Flexible(child: Text(line.text, style: base.copyWith(color: MagnupColors.muted, fontStyle: FontStyle.italic, fontSize: 14))),
        ])
      else if ((line.text.isNotEmpty || line.attachments.isEmpty) && line.poll == null && !hideText && !(line.extra?['voice'] != null && line.text.isEmpty) && !(line.extra?['forward'] != null && line.text.isEmpty))
        RichLineText(
          spans: shownSpans,
          style: textStyle,
          prefix: line.kind == LineKind.action && widget.grouped ? '* ${shownName(from)} ' : null,
          prefixStyle: base.copyWith(color: nickColor, fontWeight: FontWeight.w700),
          nicks: cb.nicks,
          myNick: cb.myNick,
          query: widget.query,
          emoji: cb.emoji,
          trailing: [
            if (line.edited) TextSpan(text: '  (${l10n.msgsEdited})', style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
            if (line.expires != null) disappearMark(line.expires!),
            if (line.extra?['nearby'] is Map) nearbyMark((line.extra!['nearby'] as Map).cast<String, dynamic>()),
          ],
        ),
      if (line.attachments.isNotEmpty && line.extra?['voice'] == null) AttachmentList(attachments: line.attachments),
      if (!line.deleted) ...lineExtras(line, onVote: cb.onVote, onJump: cb.onJump, onComponent: cb.onComponent),
      if (ephemeral) _EphemeralFooter(onDismiss: cb.onDismiss == null ? null : () => cb.onDismiss!(line)),
      if (urls.isNotEmpty) MessagePreviews(urls: urls, autoLoad: cb.autoPreview),
      if (themeCode) ThemeShareCard(palette: Palette.fromCode(line.text)!),
      if (line.reactions.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 6),
          child: Wrap(spacing: 6, runSpacing: 6, children: [
            for (final e in line.reactions.entries)
              _ReactionChip(
                emoji: e.key,
                nicks: e.value,
                mine: e.value.any((n) => n.toLowerCase() == cb.myNick.toLowerCase()),
                onTap: canReact ? () => cb.onReact(line, e.key) : null,
                url: e.key.startsWith(':') && e.key.endsWith(':') ? cb.emoji[e.key.substring(1, e.key.length - 1)] : null,
              ),
          ]),
        ),
      if (line.replies > 0 && cb.onThread != null && !line.deleted) _ThreadSummary(line: line, onTap: () => cb.onThread!(line)),
    ]);

    return MouseRegion(
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        // Touch screens have no hover: a long press opens the same actions as a sheet.
        onLongPress: line.kind != LineKind.notice && !line.deleted && !quiet ? () => _touchActions(context, canReact) : null,
        child: Stack(clipBehavior: Clip.none, children: [
        AnimatedContainer(
          duration: const Duration(milliseconds: 400),
          decoration: BoxDecoration(
            color: widget.focused
                ? MagnupColors.accent.withValues(alpha: 0.14)
                : ephemeral
                    ? MagnupColors.accent.withValues(alpha: 0.05)
                : hl
                    ? MagnupColors.mention.withValues(alpha: 0.10)
                    : (_hover ? MagnupColors.text.withValues(alpha: 0.035) : null),
            border: widget.focused
                ? Border(left: BorderSide(color: MagnupColors.accent, width: 3))
                : hl
                    ? Border(left: BorderSide(color: MagnupColors.mention, width: 3))
                    : null,
          ),
          padding: EdgeInsetsDirectional.fromSTEB(hl || widget.focused ? 15 : 18, widget.grouped ? 1 : 10, 18, 1),
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            SizedBox(
              width: 44,
              child: widget.grouped
                  ? (_hover
                      ? Padding(
                          padding: const EdgeInsets.only(top: 4),
                          child: Text(hhmm(line.time), style: TextStyle(fontSize: 11, color: MagnupColors.muted)),
                        )
                      : null)
                  : _nickTarget(from, NickAvatar(nick: there?.name ?? from, size: 42, stranger: there != null)),
            ),
            const SizedBox(width: 14),
            Expanded(child: body),
          ]),
        ),
        if (_hover && line.kind != LineKind.notice && !line.deleted && !quiet)
          PositionedDirectional(
            end: 18,
            top: -12,
            child: _HoverBar(
              canReact: canReact,
              onReact: (e) => cb.onReact(line, e),
              onReply: () => cb.onReply(line),
              onSave: cb.onSave == null ? null : () => cb.onSave!(line),
              saved: cb.isSaved?.call(line) ?? false,
              onEdit: cb.onEdit != null && line.isSelf && line.msgid != null && line.kind == LineKind.message
                  ? () => cb.onEdit!(line)
                  : null,
              onThread: cb.onThread != null && line.msgid != null && line.thread == null ? () => cb.onThread!(line) : null,
              onPin: cb.onPin != null && line.msgid != null && line.thread == null ? () => cb.onPin!(line) : null,
              pinned: line.pinned,
              onDelete: cb.onDelete != null && line.msgid != null && (cb.canDelete?.call(line) ?? line.isSelf)
                  ? () => cb.onDelete!(line)
                  : null,
              onMore: cb.onMore != null && line.msgid != null ? (pos, first) => cb.onMore!(line, pos, first) : null,
            ),
          ),
      ]),
      ),
    );
  }

  Future<void> _touchActions(BuildContext context, bool canReact) async {
    final cb = widget.callbacks;
    final at = MediaQuery.sizeOf(context).center(Offset.zero);
    final saved = cb.isSaved?.call(line) ?? false;
    final actions = <(IconData, String, VoidCallback)>[
      (Icons.reply_rounded, l10n.msgsReply, () => cb.onReply(line)),
      if (cb.onThread != null && line.msgid != null && line.thread == null) (Icons.forum_outlined, l10n.threadReplyHint2, () => cb.onThread!(line)),
      if (cb.onSave != null) (saved ? Icons.bookmark_rounded : Icons.bookmark_border_rounded, saved ? l10n.msgsUnsave : l10n.commonSave, () => cb.onSave!(line)),
      if (cb.onEdit != null && line.isSelf && line.msgid != null && line.kind == LineKind.message) (Icons.edit_outlined, l10n.commonEdit, () => cb.onEdit!(line)),
      if (cb.onPin != null && line.msgid != null && line.thread == null) (Icons.push_pin_outlined, line.pinned ? l10n.pinsUnpin : l10n.msgsPin, () => cb.onPin!(line)),
      if (cb.onMore != null && line.msgid != null) (Icons.more_horiz_rounded, l10n.msgsMoreLong, () => cb.onMore!(line, at)),
      if (cb.onDelete != null && line.msgid != null && (cb.canDelete?.call(line) ?? line.isSelf)) (Icons.delete_outline_rounded, l10n.commonDelete, () => cb.onDelete!(line)),
    ];
    final pick = await showModalBottomSheet<VoidCallback>(
      context: context,
      backgroundColor: MagnupColors.panel,
      showDragHandle: true,
      builder: (ctx) => SafeArea(
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          if (canReact)
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 0, 12, 8),
              child: Row(mainAxisAlignment: MainAxisAlignment.spaceEvenly, children: [
                for (final e in quickReactions.take(6))
                  InkWell(
                    borderRadius: BorderRadius.circular(24),
                    onTap: () => Navigator.of(ctx).pop(() => cb.onReact(line, e)),
                    child: Padding(padding: const EdgeInsets.all(8), child: Text(e, style: const TextStyle(fontSize: 26))),
                  ),
              ]),
            ),
          for (final a in actions)
            ListTile(leading: Icon(a.$1), title: Text(a.$2), onTap: () => Navigator.of(ctx).pop(a.$3)),
          const SizedBox(height: 8),
        ]),
      ),
    );
    pick?.call();
  }

  static const _prefixOf = {'Founder': '~', 'Sop': '&', 'Aop': '@', 'Op': '%', 'Voice': '+', 'Owner': '~', 'Admin': '&', 'Moderator': '@', 'Manager': '%', 'Vip': '+'};

  /// mIRC style: one line per message, "[12:34] <@nick> text", no avatars or boxes.
  Widget _classic(bool mono) {
    final cb = widget.callbacks;
    final base = TextStyle(
      fontSize: 14,
      height: 1.4,
      color: MagnupColors.text,
      fontFamily: mono ? 'JetBrainsMono' : null,
    );
    final from = line.from ?? '';
    final time = TextSpan(text: '[${hhmm(line.time)}] ', style: base.copyWith(color: MagnupColors.muted));
    String? prefix;
    Color? color;
    TextStyle textStyle = base;
    switch (line.kind) {
      case LineKind.message:
        prefix = '<${_prefixOf[widget.role] ?? ''}${shownNameTagged(from)}> ';
        color = MagnupColors.nick(from);
      case LineKind.action:
        prefix = '* ${shownNameTagged(from)} ';
        color = MagnupColors.sop;
        textStyle = base.copyWith(color: MagnupColors.sop);
      case LineKind.notice:
        prefix = '-$from- ';
        color = MagnupColors.warning;
      case LineKind.join:
        prefix = '*** ';
        color = MagnupColors.online;
        textStyle = base.copyWith(color: MagnupColors.online);
      case LineKind.leave:
        prefix = '*** ';
        color = MagnupColors.danger;
        textStyle = base.copyWith(color: MagnupColors.danger);
      case LineKind.event:
        prefix = '*** ';
        color = MagnupColors.muted;
        textStyle = base.copyWith(color: MagnupColors.muted);
      case LineKind.error:
        textStyle = base.copyWith(color: MagnupColors.danger);
      case LineKind.server:
        textStyle = base.copyWith(color: MagnupColors.muted);
    }
    final isChat = line.kind == LineKind.message || line.kind == LineKind.action;
    final canReact = cb.canReact && line.msgid != null && isChat;
    final hl = line.highlight;
    final replied = widget.replied;
    return MouseRegion(
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Stack(clipBehavior: Clip.none, children: [
        Container(
          color: hl
              ? MagnupColors.mention.withValues(alpha: 0.16)
              : (_hover ? MagnupColors.text.withValues(alpha: 0.04) : null),
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 1),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            RichLineText(
              spans: line.deleted
                  ? [StyledSpan(l10n.msgsDeletedShort)]
                  : [
                      ...line.spans,
                      for (final a in line.attachments) StyledSpan(' ${a.url}'),
                      if (line.edited) StyledSpan(' (${l10n.msgsEdited})'),
                      if (line.expires != null) const StyledSpan(' ⏱'),
                    ],
              style: hl ? textStyle.copyWith(fontWeight: FontWeight.w700) : textStyle,
              nicks: cb.nicks,
              myNick: cb.myNick,
              query: widget.query,
              emoji: cb.emoji,
              leading: [
                time,
                if (prefix != null && (line.kind == LineKind.message || line.kind == LineKind.notice))
                  WidgetSpan(
                    alignment: PlaceholderAlignment.baseline,
                    baseline: TextBaseline.alphabetic,
                    child: _nickTarget(
                      from,
                      Text(prefix, style: base.copyWith(color: color, fontWeight: FontWeight.w700)),
                    ),
                  )
                else if (prefix != null)
                  TextSpan(text: prefix, style: textStyle.copyWith(fontWeight: FontWeight.w700)),
                if (line.replyTo != null)
                  TextSpan(
                    text: replied == null ? '↳ ' : '↳ ${shownNameTagged(replied.from ?? '')}: "${_short(replied.text)}" ',
                    style: base.copyWith(color: MagnupColors.muted, fontStyle: FontStyle.italic),
                  ),
              ],
              trailing: [
                for (final e in line.reactions.entries)
                  TextSpan(
                    text: '  ${e.key}${e.value.length}',
                    style: base.copyWith(color: MagnupColors.muted, fontSize: 12.5),
                  ),
              ],
            ),
            if (Palette.codePattern.hasMatch(line.text)) ThemeShareCard(palette: Palette.fromCode(line.text)!),
          ]),
        ),
        if (_hover && isChat)
          PositionedDirectional(
            end: 12,
            top: -14,
            child: _HoverBar(
              canReact: canReact,
              onReact: (e) => cb.onReact(line, e),
              onReply: () => cb.onReply(line),
              onSave: cb.onSave == null ? null : () => cb.onSave!(line),
              saved: cb.isSaved?.call(line) ?? false,
            ),
          ),
      ]),
    );
  }

  static String _short(String t) => t.length > 40 ? '${t.substring(0, 40)}…' : t;

  /// Joins, parts and other events: one quiet line, so they don't crowd the conversation.
  Widget _pill(TextStyle base, Color color, IconData icon) {
    final text = line.text;
    // The nick is bold: Turkish lines are "nick, …"; other languages start with the nick.
    final joinLeave = line.kind == LineKind.join || line.kind == LineKind.leave;
    final comma = L10n.isTurkish || !joinLeave ? text.indexOf(', ') : text.indexOf(' ');
    return Padding(
      padding: const EdgeInsets.fromLTRB(18, 3, 18, 3),
      child: Row(children: [
        SizedBox(width: 44, child: Center(child: Icon(icon, size: 16, color: color.withValues(alpha: 0.85)))),
        const SizedBox(width: 14),
        Expanded(
          child: Text.rich(
            comma > 0
                ? TextSpan(children: [
                    TextSpan(text: text.substring(0, comma), style: TextStyle(color: MagnupColors.text, fontWeight: FontWeight.w600)),
                    TextSpan(text: text.substring(comma)),
                  ])
                : TextSpan(text: text),
            style: base.copyWith(fontSize: 13.5, color: MagnupColors.muted),
          ),
        ),
        Text(hhmm(line.time), style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
      ]),
    );
  }

  Widget _plain(TextStyle style) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(18, 2, 18, 2),
      child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        SizedBox(
          width: 58,
          child: Text(hhmm(line.time), style: TextStyle(fontSize: 12, color: MagnupColors.muted, height: 1.8)),
        ),
        Expanded(child: RichLineText(spans: line.spans, style: style, nicks: const {}, myNick: '')),
      ]),
    );
  }
}

class _ReplyQuote extends StatelessWidget {
  const _ReplyQuote({required this.replied});
  final ChatLine? replied;

  @override
  Widget build(BuildContext context) {
    final r = replied;
    return Padding(
      padding: const EdgeInsets.only(bottom: 3),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        Icon(Icons.subdirectory_arrow_right_rounded, size: 16, color: MagnupColors.muted),
        const SizedBox(width: 4),
        if (r == null)
          Text(l10n.msgsReplyMissing, style: TextStyle(fontSize: 13, color: MagnupColors.muted, fontStyle: FontStyle.italic))
        else ...[
          Text(bridgeOf(r)?.name ?? shownNameTagged(r.from ?? ''), style: TextStyle(fontSize: 13, fontWeight: FontWeight.w700, color: MagnupColors.nick(r.from ?? ''))),
          const SizedBox(width: 6),
          Flexible(
            child: Text(r.text,
                maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13, color: MagnupColors.muted)),
          ),
        ],
      ]),
    );
  }
}

/// "3 yanıt · son yanıt 14:32" under a message that started a thread.
class _ThreadSummary extends StatefulWidget {
  const _ThreadSummary({required this.line, required this.onTap});
  final ChatLine line;
  final VoidCallback onTap;

  @override
  State<_ThreadSummary> createState() => _ThreadSummaryState();
}

class _ThreadSummaryState extends State<_ThreadSummary> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final l = widget.line;
    final last = l.lastReply;
    return Padding(
      padding: const EdgeInsets.only(top: 6),
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 120),
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(
              color: _hover ? MagnupColors.panel2 : Colors.transparent,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: _hover ? MagnupColors.border : Colors.transparent),
            ),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              Icon(Icons.forum_outlined, size: 16, color: MagnupColors.link),
              const SizedBox(width: 7),
              Text(l10n.threadReplyCount(l.replies), style: TextStyle(fontSize: 13.5, fontWeight: FontWeight.w700, color: MagnupColors.link)),
              if (last != null) ...[
                const SizedBox(width: 8),
                Text(l10n.msgsLastReply(dayLabel(last) == l10n.inboxDayToday ? hhmm(last) : '${dayLabel(last)} ${hhmm(last)}'),
                    style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
              ],
              if (_hover) ...[
                const SizedBox(width: 8),
                Text(l10n.msgsOpenThread, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
              ],
            ]),
          ),
        ),
      ),
    );
  }
}

class _ReactionChip extends StatelessWidget {
  const _ReactionChip({required this.emoji, required this.nicks, required this.mine, this.onTap, this.url});
  final String emoji;

  /// Picture for a custom `:name:` reaction.
  final String? url;
  final List<String> nicks;
  final bool mine;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: url == null ? nicks.map(shownNameTagged).join(', ') : '$emoji · ${nicks.map(shownNameTagged).join(', ')}',
      child: Material(
        color: mine ? MagnupColors.accent.withValues(alpha: 0.22) : MagnupColors.panel2,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(8),
          side: BorderSide(color: mine ? MagnupColors.accent : MagnupColors.border),
        ),
        child: InkWell(
          borderRadius: BorderRadius.circular(8),
          mouseCursor: onTap == null ? SystemMouseCursors.basic : SystemMouseCursors.click,
          onTap: mine ? null : onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
            child: url == null
                ? Text('$emoji ${nicks.length}', style: const TextStyle(fontSize: 14))
                : Row(mainAxisSize: MainAxisSize.min, children: [
                    CustomEmoji(url: url!, size: 18),
                    const SizedBox(width: 5),
                    Text('${nicks.length}', style: const TextStyle(fontSize: 14)),
                  ]),
          ),
        ),
      ),
    );
  }
}

class _HoverBar extends StatelessWidget {
  const _HoverBar({
    required this.canReact,
    required this.onReact,
    required this.onReply,
    this.onSave,
    required this.saved,
    this.onEdit,
    this.onDelete,
    this.onThread,
    this.onPin,
    this.pinned = false,
    this.onMore,
  });
  final void Function(Offset, List<MenuAction>)? onMore;
  final VoidCallback? onThread;
  final VoidCallback? onPin;
  final bool pinned;
  final bool canReact;
  final void Function(String) onReact;
  final VoidCallback onReply;
  final VoidCallback? onSave;
  final bool saved;
  final VoidCallback? onEdit;
  final VoidCallback? onDelete;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: MagnupColors.panel2,
      elevation: 4,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8), side: BorderSide(color: MagnupColors.border)),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 2),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          if (canReact)
            Builder(
              builder: (ctx) => _BarButton(
                tooltip: l10n.msgsAddReaction,
                onTap: () async {
                  final box = ctx.findRenderObject() as RenderBox;
                  final picked = await showEmojiPicker(context, box.localToGlobal(Offset.zero));
                  if (picked != null) onReact(picked);
                },
                child: Icon(Icons.add_reaction_outlined, size: 18, color: MagnupColors.text),
              ),
            ),
          _BarButton(
            tooltip: l10n.msgsReply,
            onTap: onReply,
            child: Icon(Icons.reply_rounded, size: 19, color: MagnupColors.text),
          ),
          if (onThread != null)
            _BarButton(
              tooltip: l10n.threadReplyHint2,
              onTap: onThread!,
              child: Icon(Icons.forum_outlined, size: 18, color: MagnupColors.text),
            ),
          if (onEdit != null)
            _BarButton(
              tooltip: l10n.commonEdit,
              onTap: onEdit!,
              child: Icon(Icons.edit_outlined, size: 18, color: MagnupColors.text),
            ),
          Builder(
            builder: (ctx) => _BarButton(
              tooltip: l10n.msgsMore,
              onTap: () {
                final box = ctx.findRenderObject() as RenderBox;
                final pos = box.localToGlobal(Offset(0, box.size.height));
                final first = [
                  if (onPin != null) MenuAction(pinned ? Icons.push_pin : Icons.push_pin_outlined, pinned ? l10n.pinsUnpin : l10n.msgsPin, onPin!),
                  if (onSave != null) MenuAction(saved ? Icons.bookmark : Icons.bookmark_border, saved ? l10n.savedRemove : l10n.commonSave, onSave!),
                  if (onDelete != null) MenuAction(Icons.delete_outline, l10n.commonDelete, onDelete!, color: MagnupColors.danger),
                ];
                if (onMore != null) {
                  onMore!(pos, first);
                } else {
                  showActionMenu(context, pos, first);
                }
              },
              child: Icon(Icons.more_horiz, size: 19, color: MagnupColors.text),
            ),
          ),
        ]),
      ),
    );
  }
}

/// A plain menu of message actions (windows without the server's extra actions).
Future<void> showActionMenu(BuildContext context, Offset pos, List<MenuAction> actions) async {
  final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
  final i = await showMenu<int>(
    context: context,
    color: MagnupColors.panel2,
    position: RelativeRect.fromRect(pos & const Size(1, 1), Offset.zero & overlay.size),
    items: [for (var k = 0; k < actions.length; k++) actionMenuItem(k, actions[k])],
  );
  if (i != null) actions[i].run();
}

PopupMenuItem<T> actionMenuItem<T>(T value, MenuAction a) => PopupMenuItem<T>(
      value: value,
      height: 40,
      child: Row(children: [Icon(a.icon, size: 18, color: a.color ?? MagnupColors.text), const SizedBox(width: 12), Flexible(child: Text(a.label, style: TextStyle(color: a.color)))]),
    );

class _BarButton extends StatelessWidget {
  const _BarButton({required this.tooltip, required this.onTap, required this.child});
  final String tooltip;
  final VoidCallback onTap;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: InkWell(
        borderRadius: BorderRadius.circular(6),
        onTap: onTap,
        child: SizedBox(width: 32, height: 30, child: Center(child: child)),
      ),
    );
  }
}

/// Emoji grouped for the full picker.
List<(String, List<String>)> get emojiGroups => <(String, List<String>)>[
  (l10n.emojiFaces, ['😀', '😃', '😄', '😁', '😆', '😅', '🤣', '😂', '🙂', '😉', '😊', '😇', '🥰', '😍', '🤩', '😘', '😋', '😛', '😜', '🤪', '🤗', '🤭', '🤫', '🤔', '🤐', '😐', '😑', '😶', '😏', '😒', '🙄', '😬', '😌', '😔', '😪', '😴', '😷', '🤒', '🤯', '🥳', '😎', '🤓', '😕', '😟', '😮', '😲', '😳', '🥺', '😢', '😭', '😱', '😖', '😞', '😩', '😤', '😡', '🤬', '💀', '🤡', '👻']),
  (l10n.emojiGestures, ['👍', '👎', '👌', '✌️', '🤞', '🤟', '🤘', '👈', '👉', '👆', '👇', '👋', '🤚', '✋', '👏', '🙌', '🤝', '🙏', '💪', '✍️', '👀', '🫡', '🤷', '🤦', '🙋']),
  (l10n.emojiHearts, ['❤️', '🧡', '💛', '💚', '💙', '💜', '🖤', '🤍', '💔', '❣️', '💕', '💯', '✨', '🔥', '⭐', '⚡', '💥', '✅', '❌', '❓', '❗', '⚠️', '🚫', '➕']),
  (l10n.emojiActivity, ['🎉', '🎊', '🎁', '🏆', '🥇', '⚽', '🏀', '🎮', '🎧', '🎵', '🎤', '📷', '💻', '📱', '💡', '📌', '📎', '🔒', '🔑', '💰', '⏰', '🚀', '✈️', '🏠']),
  (l10n.emojiNature, ['☀️', '🌙', '🌈', '☔', '❄️', '🌸', '🌹', '🌻', '🍀', '🐶', '🐱', '🦊', '🐻', '🐼', '🦁', '🐸', '☕', '🍵', '🍺', '🍕', '🍔', '🍟', '🍰', '🍫']),
];

/// Most recently picked first, then the usual quick reactions (8 in all).
final List<String> _recentEmoji = [];

List<String> _frequent() {
  final out = <String>[..._recentEmoji];
  for (final e in quickReactions) {
    if (!out.contains(e)) out.add(e);
  }
  return out.take(8).toList();
}

/// A small popover above `at`: the frequent emoji, and everything else one tap away.
/// `full` opens straight on the whole list (the composer's emoji button).
Future<String?> showEmojiPicker(BuildContext context, Offset at, {bool full = false}) async {
  final custom = AppScope.of(context).current?.emoji ?? const <String, String>{};
  final picked = await showGeneralDialog<String>(
    context: context,
    barrierDismissible: true,
    barrierLabel: l10n.commonClose,
    barrierColor: Colors.transparent,
    transitionDuration: const Duration(milliseconds: 110),
    pageBuilder: (ctx, _, __) => _EmojiPopover(at: at, custom: custom, startFull: full),
    transitionBuilder: (ctx, anim, _, child) => FadeTransition(
      opacity: anim,
      child: ScaleTransition(scale: Tween(begin: 0.96, end: 1.0).animate(anim), alignment: Alignment.bottomLeft, child: child),
    ),
  );
  if (picked != null) {
    _recentEmoji
      ..remove(picked)
      ..insert(0, picked);
    if (_recentEmoji.length > 8) _recentEmoji.removeLast();
  }
  return picked;
}

class _EmojiPopover extends StatefulWidget {
  const _EmojiPopover({required this.at, required this.custom, required this.startFull});
  final Offset at;
  final Map<String, String> custom;
  final bool startFull;

  @override
  State<_EmojiPopover> createState() => _EmojiPopoverState();
}

class _EmojiPopoverState extends State<_EmojiPopover> {
  late bool _full = widget.startFull;

  Widget _emoji(String e, {double size = 24}) => InkWell(
        borderRadius: BorderRadius.circular(8),
        onTap: () => Navigator.of(context).pop(e),
        child: SizedBox(width: 40, height: 40, child: Center(child: Text(e, style: TextStyle(fontSize: size)))),
      );

  Widget _head(String t) => Padding(
        padding: const EdgeInsets.fromLTRB(6, 10, 6, 4),
        child: Text(upperCase(t), style: TextStyle(fontSize: 11, fontWeight: FontWeight.w700, color: MagnupColors.muted, letterSpacing: 0.6)),
      );

  @override
  Widget build(BuildContext context) {
    final screen = MediaQuery.sizeOf(context);
    final width = _full ? 344.0 : 8 * 40.0 + 44 + 12;
    final height = _full ? 360.0 : 52.0;
    // Above the button when there is room, otherwise below; always on screen.
    final left = widget.at.dx.clamp(8.0, (screen.width - width - 8).clamp(8.0, double.infinity));
    final top = (widget.at.dy - height - 6 >= 8 ? widget.at.dy - height - 6 : widget.at.dy + 40).clamp(8.0, (screen.height - height - 8).clamp(8.0, double.infinity));
    return Stack(children: [
      PositionedDirectional(
        start: left,
        top: top,
        width: width,
        height: height,
        child: Material(
          color: MagnupColors.panel2,
          elevation: 8,
          shadowColor: Colors.black54,
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14), side: BorderSide(color: MagnupColors.border)),
          clipBehavior: Clip.antiAlias,
          child: _full ? _fullList() : _compact(),
        ),
      ),
    ]);
  }

  Widget _compact() => Padding(
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 6),
        child: Row(children: [
          for (final e in _frequent()) _emoji(e),
          Tooltip(
            message: l10n.emojiAll,
            child: InkWell(
              borderRadius: BorderRadius.circular(8),
              onTap: () => setState(() => _full = true),
              child: SizedBox(width: 40, height: 40, child: Icon(Icons.add_reaction_outlined, size: 21, color: MagnupColors.muted)),
            ),
          ),
        ]),
      );

  Widget _fullList() => ListView(padding: const EdgeInsets.fromLTRB(6, 0, 6, 8), children: [
        _head(l10n.emojiFrequent),
        Wrap(children: [for (final e in _frequent()) _emoji(e)]),
        if (widget.custom.isNotEmpty) ...[
          _head(l10n.whoisServer),
          Wrap(children: [
            for (final e in widget.custom.entries)
              Tooltip(
                message: ':${e.key}:',
                child: InkWell(
                  borderRadius: BorderRadius.circular(8),
                  onTap: () => Navigator.of(context).pop(':${e.key}:'),
                  child: SizedBox(width: 40, height: 40, child: Center(child: CustomEmoji(url: e.value, size: 26))),
                ),
              ),
          ]),
        ],
        for (final g in emojiGroups) ...[
          _head(g.$1),
          Wrap(children: [for (final e in g.$2) _emoji(e)]),
        ],
      ]);
}

/// A server's own emoji picture.
class CustomEmoji extends StatelessWidget {
  const CustomEmoji({super.key, required this.url, this.size = 20});
  final String url;
  final double size;

  @override
  Widget build(BuildContext context) {
    return Image.network(
      url,
      width: size,
      height: size,
      fit: BoxFit.contain,
      filterQuality: FilterQuality.medium,
      errorBuilder: (_, __, ___) => SizedBox(width: size, height: size),
    );
  }
}

final customEmojiPattern = RegExp(r':([a-z0-9_]{2,32}):');

/// mIRC-formatted text with clickable links, colored nicks and a "@me" tag for our nick.
class RichLineText extends StatefulWidget {
  const RichLineText({
    super.key,
    required this.spans,
    required this.style,
    required this.nicks,
    required this.myNick,
    this.prefix,
    this.prefixStyle,
    this.query = '',
    this.leading = const [],
    this.trailing = const [],
    this.emoji = const {},
  });

  /// Magnup custom emoji (`:name:` -> picture URL).
  final Map<String, String> emoji;

  /// Extra spans before / after the message text (classic layout: time, nick, reactions).
  final List<InlineSpan> leading;
  final List<InlineSpan> trailing;

  final List<StyledSpan> spans;
  final TextStyle style;
  final Set<String> nicks;
  final String myNick;
  final String? prefix;
  final TextStyle? prefixStyle;
  final String query;

  @override
  State<RichLineText> createState() => _RichLineTextState();
}

class _RichLineTextState extends State<RichLineText> {
  final List<TapGestureRecognizer> _recognizers = [];

  /// Spoilers (same text and background color) stay hidden until clicked.
  bool _revealed = false;

  void _clear() {
    for (final r in _recognizers) {
      r.dispose();
    }
    _recognizers.clear();
  }

  @override
  void dispose() {
    _clear();
    super.dispose();
  }

  static final _word = RegExp(r'[\p{L}\p{N}_\-\[\]\\`^{}|]+', unicode: true);

  /// A message that is nothing but custom emoji shows them big.
  bool get _jumbo {
    if (widget.emoji.isEmpty) return false;
    final t = widget.spans.map((x) => x.text).join().trim();
    if (t.isEmpty) return false;
    final rest = t.replaceAllMapped(customEmojiPattern, (m) => widget.emoji.containsKey(m.group(1)) ? '' : m.group(0)!).trim();
    return rest.isEmpty && customEmojiPattern.allMatches(t).length <= 6;
  }

  List<InlineSpan> _words(String text, TextStyle style) {
    if (widget.emoji.isEmpty || !text.contains(':')) return _nickWords(text, style);
    final out = <InlineSpan>[];
    var last = 0;
    final size = _jumbo ? 40.0 : (style.fontSize ?? 15) * 1.45;
    for (final m in customEmojiPattern.allMatches(text)) {
      final url = widget.emoji[m.group(1)];
      if (url == null) continue;
      if (m.start > last) out.addAll(_nickWords(text.substring(last, m.start), style));
      out.add(WidgetSpan(
        alignment: PlaceholderAlignment.middle,
        child: Tooltip(message: m.group(0)!, child: Padding(padding: const EdgeInsets.symmetric(horizontal: 1), child: CustomEmoji(url: url, size: size))),
      ));
      last = m.end;
    }
    if (last < text.length) out.addAll(_nickWords(text.substring(last), style));
    return out;
  }

  List<InlineSpan> _nickWords(String text, TextStyle style) {
    // Colors nicks of people in this window; our own nick becomes an "@nick" tag.
    final out = <InlineSpan>[];
    var last = 0;
    for (final m in _word.allMatches(text)) {
      final w = m.group(0)!;
      final lw = w.toLowerCase();
      final isMe = widget.myNick.isNotEmpty && lw == widget.myNick.toLowerCase();
      if (!isMe && !widget.nicks.contains(lw)) continue;
      // "@nick" already written: the tag takes the "@" instead of adding a second one.
      final at = isMe && m.start > last && text[m.start - 1] == '@';
      if (m.start > last) out.add(TextSpan(text: text.substring(last, at ? m.start - 1 : m.start), style: style));
      if (isMe) {
        out.add(TextSpan(
          text: '@$w',
          style: style.copyWith(
            color: MagnupColors.mention,
            fontWeight: FontWeight.w700,
            backgroundColor: MagnupColors.mention.withValues(alpha: 0.18),
          ),
        ));
      } else {
        out.add(TextSpan(text: w, style: style.copyWith(color: MagnupColors.nick(w), fontWeight: FontWeight.w600)));
      }
      last = m.end;
    }
    if (last < text.length) out.add(TextSpan(text: text.substring(last), style: style));
    return out;
  }

  List<InlineSpan> _highlightQuery(List<InlineSpan> spans) {
    final q = widget.query;
    if (q.isEmpty) return spans;
    return [
      for (final s in spans)
        if (s is TextSpan && s.text != null && s.recognizer == null && s.text!.toLowerCase().contains(q))
          ..._splitQuery(s)
        else
          s,
    ];
  }

  List<InlineSpan> _splitQuery(TextSpan s) {
    final q = widget.query;
    final text = s.text!;
    final lower = text.toLowerCase();
    final out = <InlineSpan>[];
    var i = 0;
    while (true) {
      final j = lower.indexOf(q, i);
      if (j < 0) break;
      if (j > i) out.add(TextSpan(text: text.substring(i, j), style: s.style));
      out.add(TextSpan(
        text: text.substring(j, j + q.length),
        style: (s.style ?? const TextStyle()).copyWith(backgroundColor: MagnupColors.warning.withValues(alpha: 0.45)),
      ));
      i = j + q.length;
    }
    if (i < text.length) out.add(TextSpan(text: text.substring(i), style: s.style));
    return out;
  }

  @override
  Widget build(BuildContext context) {
    _clear();
    final children = <InlineSpan>[...widget.leading];
    if (widget.prefix != null) children.add(TextSpan(text: widget.prefix, style: widget.prefixStyle));
    final irc = ircSpans(widget.spans, widget.style);
    for (var si = 0; si < irc.length; si++) {
      final ts = irc[si] as TextSpan;
      final src = widget.spans[si];
      if (src.fg != null && src.fg == src.bg) {
        final r = TapGestureRecognizer()..onTap = () => setState(() => _revealed = !_revealed);
        _recognizers.add(r);
        children.add(TextSpan(
          text: ts.text,
          recognizer: r,
          mouseCursor: SystemMouseCursors.click,
          style: widget.style.copyWith(
            color: _revealed ? MagnupColors.text : Colors.transparent,
            backgroundColor: MagnupColors.muted.withValues(alpha: _revealed ? 0.18 : 0.55),
          ),
        ));
        continue;
      }
      final text = ts.text ?? '';
      final style = ts.style ?? widget.style;
      var last = 0;
      for (final m in urlPattern.allMatches(text)) {
        final raw = m.group(0)!;
        final url = cleanUrl(raw);
        // Length of the URL as written (cleanUrl may have added "https://" in front of "www.").
        final shownLen = raw.toLowerCase().startsWith('www.') ? url.length - 8 : url.length;
        final end = m.start + shownLen;
        if (m.start > last) children.addAll(_words(text.substring(last, m.start), style));
        final r = TapGestureRecognizer()..onTap = () => openMessageLink(context, url);
        _recognizers.add(r);
        children.add(TextSpan(
          text: text.substring(m.start, end),
          style: style.copyWith(color: MagnupColors.link, decoration: TextDecoration.underline, decorationColor: MagnupColors.link),
          recognizer: r,
          mouseCursor: SystemMouseCursors.click,
        ));
        last = end;
      }
      if (last < text.length) children.addAll(_words(text.substring(last), style));
    }
    return Text.rich(TextSpan(children: [..._highlightQuery(children), ...widget.trailing]));
  }
}


/// Files on a Magnup message: pictures inline, other files as a card.
class AttachmentList extends StatelessWidget {
  const AttachmentList({super.key, required this.attachments});
  final List<Attachment> attachments;

  void _open(String url) => openWebUrl(url);

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(top: 6),
      child: Wrap(spacing: 8, runSpacing: 8, children: [
        for (final a in attachments)
          if (a.isImage)
            _image(context, a)
          else
            _file(context, a),
      ]),
    );
  }

  Widget _image(BuildContext context, Attachment a) {
    const maxW = 380.0, maxH = 300.0;
    var w = (a.width ?? 320).toDouble(), h = (a.height ?? 220).toDouble();
    final scale = [1.0, maxW / w, maxH / h].reduce((x, y) => x < y ? x : y);
    w *= scale;
    h *= scale;
    return Tooltip(
      message: a.name,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        child: GestureDetector(
          onTap: () {
            final images = attachments.where((x) => x.isImage).toList();
            showImageViewer(context, images, images.indexOf(a));
          },
          child: ClipRRect(
            borderRadius: BorderRadius.circular(10),
            child: Container(
              width: w,
              height: h,
              color: MagnupColors.panel2,
              child: a.enc != null
                  ? EncImage(attachment: a)
                  : Image.network(
                a.url,
                fit: BoxFit.cover,
                errorBuilder: (_, __, ___) => Center(child: Icon(Icons.broken_image_outlined, color: MagnupColors.muted)),
                loadingBuilder: (_, child, p) => p == null
                    ? child
                    : Center(child: SizedBox(width: 22, height: 22, child: CircularProgressIndicator(strokeWidth: 2, color: MagnupColors.accent))),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _file(BuildContext context, Attachment a) {
    final icon = switch (a.mime) {
      String m when m.startsWith('video/') => Icons.movie_outlined,
      String m when m.startsWith('audio/') => Icons.audiotrack_outlined,
      'application/pdf' => Icons.picture_as_pdf_outlined,
      'application/zip' => Icons.folder_zip_outlined,
      _ => Icons.insert_drive_file_outlined,
    };
    return InkWell(
      borderRadius: BorderRadius.circular(10),
      onTap: a.enc == null
          ? () => _open(a.url)
          : () async {
              // Encrypted: decrypted here and saved; the server only has ciphertext.
              final messenger = ScaffoldMessenger.of(context);
              messenger.showSnackBar(SnackBar(content: Text(l10n.fileOpening(a.name)), duration: const Duration(seconds: 2)));
              final msg = await saveEncrypted(a);
              messenger.showSnackBar(SnackBar(content: Text(msg)));
            },
      child: Container(
        width: 300,
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
        decoration: BoxDecoration(
          color: MagnupColors.panel2,
          borderRadius: BorderRadius.circular(10),
          border: Border.all(color: MagnupColors.border),
        ),
        child: Row(children: [
          Icon(icon, color: MagnupColors.accent, size: 28),
          const SizedBox(width: 10),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(a.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontWeight: FontWeight.w600, color: MagnupColors.text)),
              Text(fileSize(a.size), style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
            ]),
          ),
          if (a.enc != null)
            Padding(
              padding: const EdgeInsetsDirectional.only(end: 6),
              child: Tooltip(message: l10n.fileE2ee, child: Icon(Icons.lock_rounded, color: MagnupColors.online, size: 16)),
            ),
          Icon(Icons.download_rounded, color: MagnupColors.muted, size: 20),
        ]),
      ),
    );
  }
}

/// Above a bot's answer: "deniz /hava kullandı"; above a built-in command's result: "/dice".
class _InteractionHeader extends StatelessWidget {
  const _InteractionHeader({required this.user, required this.name});
  final String user;
  final String? name;

  @override
  Widget build(BuildContext context) {
    final muted = TextStyle(fontSize: 12.5, color: MagnupColors.muted);
    return Padding(
      padding: const EdgeInsets.only(bottom: 3),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        Icon(user.isEmpty ? Icons.terminal_rounded : Icons.subdirectory_arrow_right_rounded, size: 14, color: MagnupColors.muted),
        const SizedBox(width: 5),
        if (user.isEmpty && name != null) Text('/$name', style: muted.copyWith(color: MagnupColors.link, fontWeight: FontWeight.w600)),
        // "Ece used /dice", "for Ece": the language decides the order.
        if (user.isNotEmpty)
          for (final part in (name != null ? l10n.cmdUsedBy('\u0001', '\u0002') : l10n.cmdFor('\u0001')).split(RegExp('(?=[\u0001\u0002])|(?<=[\u0001\u0002])')))
            if (part == '\u0001')
              Text(user, style: muted.copyWith(fontWeight: FontWeight.w700, color: MagnupColors.text.withValues(alpha: 0.8)))
            else if (part == '\u0002')
              Text('/$name', style: muted.copyWith(color: MagnupColors.link, fontWeight: FontWeight.w600))
            else if (part.isNotEmpty)
              Text(part, style: muted),
      ]),
    );
  }
}

/// Under a message only I can see (karar 0047).
class _EphemeralFooter extends StatelessWidget {
  const _EphemeralFooter({this.onDismiss});
  final VoidCallback? onDismiss;

  @override
  Widget build(BuildContext context) {
    final muted = TextStyle(fontSize: 12.5, color: MagnupColors.muted);
    return Padding(
      padding: const EdgeInsets.only(top: 6, bottom: 2),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        Icon(Icons.visibility_outlined, size: 15, color: MagnupColors.muted),
        const SizedBox(width: 6),
        Text(l10n.msgsOnlyYou, style: muted),
        Text('  ·  ', style: muted),
        MouseRegion(
          cursor: SystemMouseCursors.click,
          child: GestureDetector(onTap: onDismiss, child: Text(l10n.commonClose, style: muted.copyWith(color: MagnupColors.link, fontWeight: FontWeight.w600))),
        ),
      ]),
    );
  }
}
