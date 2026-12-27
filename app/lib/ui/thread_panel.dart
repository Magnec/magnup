// Magnup threads (a side conversation under one message) and the pinned messages list.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/app_state.dart';
import '../core/guest.dart';
import '../core/models.dart';
import 'irc_text.dart';
import 'messages.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class ThreadPanel extends StatefulWidget {
  const ThreadPanel({super.key});

  @override
  State<ThreadPanel> createState() => _ThreadPanelState();
}

class _ThreadPanelState extends State<ThreadPanel> {
  final _controller = TextEditingController();
  final _focus = FocusNode();
  int _focusTick = -1;
  bool _sending = false;
  String? _error;

  @override
  void dispose() {
    _controller.dispose();
    _focus.dispose();
    super.dispose();
  }

  Future<void> _send() async {
    final text = _controller.text.trim();
    if (text.isEmpty || _sending) return;
    setState(() {
      _sending = true;
      _error = null;
    });
    final r = await AppScope.of(context).sendThreadReply(text);
    if (!mounted) return;
    setState(() {
      _sending = false;
      if (r.ok) {
        _controller.clear();
      } else {
        _error = r.message;
      }
    });
    _focus.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final t = app.openThread;
    if (t == null) return const SizedBox.shrink();
    final s = app.sessions[t.accountId];
    if (_focusTick != app.threadFocusTick) {
      _focusTick = app.threadFocusTick;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _focus.requestFocus();
      });
    }
    final where = t.buffer.startsWith('#') ? t.buffer : '@${t.buffer}';
    final b = s?.find(t.buffer);
    final callbacks = MessageCallbacks(
      onNick: (_, __) {},
      onReact: (line, emoji) => app.react(t.accountId, t.buffer, line.msgid!, emoji),
      onReply: (_) => _focus.requestFocus(),
      onSave: s?.guest != null ? null : (line) => app.toggleSaved(t.accountId, t.buffer, line),
      isSaved: (line) => app.isSaved(t.accountId, t.buffer, line),
      canReact: s?.guest?.allows('write') ?? true,
      autoPreview: app.previewsAuto,
      myNick: s?.nick ?? '',
      nicks: {for (final m in b?.members ?? const <Member>[]) m.nick.toLowerCase()},
      onDelete: (line) => app.deleteMessage(t.accountId, t.buffer, line),
      canDelete: (line) => b != null && app.canDeleteLine(t.accountId, b, line),
      emoji: s?.emoji ?? const {},
      bots: s?.bots ?? const {},
    );

    final items = <Widget>[
      if (t.root != null)
        LineView(key: ObjectKey(t.root), line: t.root!, grouped: false, callbacks: callbacks),
      Padding(
        padding: const EdgeInsets.fromLTRB(18, 10, 18, 6),
        child: Row(children: [
          Text(
            t.loading ? l10n.threadLoading : (t.lines.isEmpty ? l10n.threadNoReplies : l10n.threadReplyCount(t.lines.length)),
            style: TextStyle(fontSize: 12.5, color: MagnupColors.muted, fontWeight: FontWeight.w600),
          ),
          const SizedBox(width: 10),
          Expanded(child: Divider(color: MagnupColors.border)),
        ]),
      ),
    ];
    ChatLine? prev;
    for (final l in t.lines) {
      final grouped = prev != null &&
          prev.from == l.from &&
          l.time.difference(prev.time).inMinutes.abs() < 5 &&
          prev.time.day == l.time.day;
      items.add(LineView(key: ObjectKey(l), line: l, grouped: grouped, callbacks: callbacks));
      prev = l;
    }

    return PanelCard(
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(18, 12, 8, 10),
          child: Row(children: [
            Icon(Icons.forum_outlined, size: 20, color: MagnupColors.muted),
            const SizedBox(width: 10),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(l10n.threadTitle, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700)),
                Text(where, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
              ]),
            ),
            IconButton(
              tooltip: l10n.commonClose,
              icon: const Icon(Icons.close, size: 19),
              color: MagnupColors.muted,
              onPressed: app.closeThread,
            ),
          ]),
        ),
        Divider(height: 1, color: MagnupColors.border),
        if (t.loading) LinearProgressIndicator(minHeight: 2, color: MagnupColors.accent, backgroundColor: Colors.transparent),
        Expanded(
          child: SelectionArea(
            child: ListView.builder(
              reverse: true,
              padding: const EdgeInsets.symmetric(vertical: 10),
              itemCount: items.length,
              itemBuilder: (_, i) => items[items.length - 1 - i],
            ),
          ),
        ),
        if (_error != null)
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 0, 16, 6),
            child: Text(_error!, style: TextStyle(color: MagnupColors.danger, fontSize: 13)),
          ),
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 4, 12, 12),
          child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
            Expanded(
              child: CallbackShortcuts(
                bindings: {
                  const SingleActivator(LogicalKeyboardKey.enter): _send,
                  const SingleActivator(LogicalKeyboardKey.escape): app.closeThread,
                },
                child: TextField(
                  controller: _controller,
                  focusNode: _focus,
                  minLines: 1,
                  maxLines: 6,
                  keyboardType: TextInputType.multiline,
                  decoration: InputDecoration(hintText: l10n.threadReplyHint, isDense: true),
                ),
              ),
            ),
            const SizedBox(width: 8),
            SizedBox(
              height: 44,
              width: 48,
              child: FilledButton(
                onPressed: _sending ? null : _send,
                style: FilledButton.styleFrom(padding: EdgeInsets.zero, shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10))),
                child: const Icon(Icons.send_rounded, size: 20),
              ),
            ),
          ]),
        ),
      ]),
    );
  }
}

/// A list of the window's pinned messages, opened from the header.
Future<void> showPinnedMessages(BuildContext context, String accountId, String buffer, Offset anchor) {
  return showDialog<void>(
    context: context,
    barrierColor: Colors.black26,
    builder: (ctx) => _PinnedDialog(accountId: accountId, buffer: buffer, anchor: anchor),
  );
}

class _PinnedDialog extends StatefulWidget {
  const _PinnedDialog({required this.accountId, required this.buffer, required this.anchor});
  final String accountId;
  final String buffer;
  final Offset anchor;

  @override
  State<_PinnedDialog> createState() => _PinnedDialogState();
}

class _PinnedDialogState extends State<_PinnedDialog> {
  List<ChatLine>? _pins;
  bool _failed = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_pins == null && !_failed) _load();
  }

  Future<void> _load() async {
    final r = await AppScope.of(context).pinnedMessages(widget.accountId, widget.buffer);
    if (!mounted) return;
    setState(() {
      _pins = r;
      _failed = r == null;
    });
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    final b = s?.find(widget.buffer);
    final canPin = s != null && b != null && app.canPin(s, b);
    final size = MediaQuery.of(context).size;
    final width = 420.0;
    final left = (widget.anchor.dx - width).clamp(12.0, size.width - width - 12);
    return Stack(children: [
      PositionedDirectional(
        start: left,
        top: widget.anchor.dy + 6,
        width: width,
        child: Material(
          color: MagnupColors.panel,
          elevation: 12,
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14), side: BorderSide(color: MagnupColors.border)),
          child: ConstrainedBox(
            constraints: BoxConstraints(maxHeight: size.height * 0.7),
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(18, 14, 18, 12),
                child: Row(children: [
                  Icon(Icons.push_pin, size: 18, color: MagnupColors.warning),
                  const SizedBox(width: 10),
                  Expanded(child: Text(l10n.pinsTitle, style: const TextStyle(fontSize: 15.5, fontWeight: FontWeight.w700))),
                  if (_pins != null) Text('${_pins!.length}', style: TextStyle(color: MagnupColors.muted)),
                ]),
              ),
              Divider(height: 1, color: MagnupColors.border),
              if (_pins == null && !_failed)
                const Padding(padding: EdgeInsets.all(28), child: Center(child: CircularProgressIndicator(strokeWidth: 2)))
              else if (_failed)
                Padding(
                  padding: const EdgeInsets.all(24),
                  child: Text(l10n.commonListFailed, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)),
                )
              else if (_pins!.isEmpty)
                Padding(
                  padding: const EdgeInsets.fromLTRB(28, 26, 28, 28),
                  child: Column(children: [
                    Icon(Icons.push_pin_outlined, size: 34, color: MagnupColors.muted.withValues(alpha: 0.7)),
                    const SizedBox(height: 12),
                    Text(l10n.pinsEmpty, style: const TextStyle(fontWeight: FontWeight.w700)),
                    const SizedBox(height: 6),
                    Text(
                      b != null && b.isChannel
                          ? l10n.pinsHelpOps
                          : l10n.pinsHelp,
                      textAlign: TextAlign.center,
                      style: TextStyle(color: MagnupColors.muted, fontSize: 13.5),
                    ),
                  ]),
                )
              else
                Flexible(
                  child: ListView.separated(
                    shrinkWrap: true,
                    padding: const EdgeInsets.symmetric(vertical: 6),
                    itemCount: _pins!.length,
                    separatorBuilder: (_, __) => Divider(height: 1, indent: 16, endIndent: 16, color: MagnupColors.border),
                    itemBuilder: (context, i) {
                      final l = _pins![i];
                      return InkWell(
                        onTap: () {
                          Navigator.of(context).pop();
                          app.openMessage(widget.accountId, widget.buffer, l.msgid!);
                        },
                        child: Padding(
                          padding: const EdgeInsetsDirectional.fromSTEB(16, 12, 8, 12),
                          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                            NickAvatar(nick: l.from ?? '', size: 32),
                            const SizedBox(width: 11),
                            Expanded(
                              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                                Row(children: [
                                  Text(shownNameTagged(l.from ?? ''), style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.nick(l.from ?? ''))),
                                  const SizedBox(width: 8),
                                  Text('${dayLabel(l.time)} ${hhmm(l.time)}', style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
                                ]),
                                const SizedBox(height: 3),
                                Text(
                                  stripIrc(l.text).isEmpty && l.attachments.isNotEmpty ? '📎 ${l.attachments.first.name}' : stripIrc(l.text),
                                  maxLines: 4,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(fontSize: 14, height: 1.4),
                                ),
                              ]),
                            ),
                            if (canPin)
                              IconButton(
                                tooltip: l10n.pinsUnpin,
                                icon: const Icon(Icons.close, size: 17),
                                color: MagnupColors.muted,
                                onPressed: () async {
                                  await app.setPinned(widget.accountId, l.msgid!, false);
                                  setState(() => _pins!.remove(l));
                                },
                              ),
                          ]),
                        ),
                      );
                    },
                  ),
                ),
            ]),
          ),
        ),
      ),
    ]);
  }
}
