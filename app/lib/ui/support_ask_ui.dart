part of 'support_ui.dart';

// Asking the team (5.1): a question about a conversation goes to a chat channel; what is
// answered there comes back as private notes.

/// Channels the team can be asked in: the ones I am in and the server can read.
List<String> _askable(AccountSession s) => [
      for (final b in s.buffers.values)
        if (b.isChannel && b.joined && b.e2eeChannel == null && (b.kind == 'text' || b.kind == 'forum')) b.name,
    ]..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));

Future<void> _askTeam(BuildContext context, AccountSession s, SupportConv c) async {
  if (_askable(s).isEmpty) return _toast(context, l10n.supportAskNoChannel);
  final where = await showDialog<String>(context: context, builder: (_) => _AskDialog(session: s, conv: c));
  if (where != null && context.mounted) _toast(context, l10n.supportAskSent(where));
}

/// The question in its channel, with its answers beside it.
Future<void> _toChannel(BuildContext context, AccountSession s, SupportTeamAsk a) async {
  final app = AppScope.read(context);
  if (s.find(a.channel) == null) return _toast(context, l10n.supportAskNotIn(a.channel));
  await app.openMessage(s.info.id, a.channel, '${a.root}');
  await app.openThreadOf(s.info.id, a.channel, '${a.root}');
}

class _AskDialog extends StatefulWidget {
  const _AskDialog({required this.session, required this.conv});
  final AccountSession session;
  final SupportConv conv;

  @override
  State<_AskDialog> createState() => _AskDialogState();
}

class _AskDialogState extends State<_AskDialog> {
  late final List<String> _channels = _askable(widget.session);
  late String _channel = _channels.contains(widget.session.support.askChannel) ? widget.session.support.askChannel! : _channels.first;
  final _text = TextEditingController();
  final _chosen = <String>{};
  bool _busy = false;
  String? _err;

  /// What the customer last wrote, and the newest files they sent.
  late final List<SupportMsg> _from = [for (final m in (widget.session.support.messages[widget.conv.id] ?? const <SupportMsg>[]).reversed) if (m.kind == 'in') m];
  late final String _last = _from.where((m) => m.text.trim().isNotEmpty).firstOrNull?.text.trim() ?? '';
  late final List<SupportFile> _files = [for (final m in _from) ...m.files].take(8).toList();

  @override
  void initState() {
    super.initState();
    _text.addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  void _quote() {
    final q = _last.length > 1000 ? '${_last.substring(0, 1000)}…' : _last;
    final t = '${_text.text.trimRight()}${_text.text.trim().isEmpty ? '' : '\n\n'}“$q”';
    _text.value = TextEditingValue(text: t, selection: TextSelection.collapsed(offset: t.length));
  }

  Future<void> _send() async {
    if (_busy || _text.text.trim().isEmpty) return;
    setState(() {
      _busy = true;
      _err = null;
    });
    final err = await AppScope.read(context).supportAskTeam(widget.session, widget.conv.id, _channel, _text.text.trim(), _chosen.toList());
    if (!mounted) return;
    if (err == null) return Navigator.pop(context, _channel);
    setState(() {
      _busy = false;
      _err = err;
    });
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(l10n.supportAskTeam),
        scrollable: true,
        content: SizedBox(
          width: 460,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            DropdownButtonFormField<String>(
              initialValue: _channel,
              isExpanded: true,
              decoration: InputDecoration(labelText: l10n.supportAskChannel),
              items: [for (final c in _channels) DropdownMenuItem(value: c, child: Text(c, maxLines: 1, overflow: TextOverflow.ellipsis))],
              onChanged: _busy ? null : (v) => setState(() => _channel = v ?? _channel),
            ),
            const SizedBox(height: 14),
            CallbackShortcuts(
              bindings: {const SingleActivator(LogicalKeyboardKey.enter, control: true): _send},
              child: TextField(
                controller: _text,
                autofocus: true,
                enabled: !_busy,
                minLines: 3,
                maxLines: 8,
                maxLength: 4000,
                buildCounter: (_, {required currentLength, required isFocused, maxLength}) => null,
                decoration: InputDecoration(labelText: l10n.supportAskQuestion, hintText: l10n.supportAskHint, alignLabelWithHint: true, errorText: _err, errorMaxLines: 4),
              ),
            ),
            if (_last.isNotEmpty)
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: TextButton.icon(onPressed: _busy ? null : _quote, icon: const Icon(Icons.format_quote, size: 18), label: Text(l10n.supportAskQuote)),
              ),
            if (_files.isNotEmpty) ...[
              const SizedBox(height: 6),
              Text(l10n.supportAskFiles, style: TextStyle(fontSize: 13, color: MagnupColors.muted)),
              const SizedBox(height: 6),
              Wrap(spacing: 6, runSpacing: 6, children: [
                for (final f in _files)
                  FilterChip(
                    label: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 170), child: Text(f.name, maxLines: 1, overflow: TextOverflow.ellipsis)),
                    selected: _chosen.contains(f.id),
                    onSelected: _busy || (_chosen.length >= 4 && !_chosen.contains(f.id)) ? null : (v) => setState(() => v ? _chosen.add(f.id) : _chosen.remove(f.id)),
                  ),
              ]),
            ],
            const SizedBox(height: 14),
            Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Icon(Icons.visibility_outlined, size: 17, color: MagnupColors.muted),
              const SizedBox(width: 8),
              Expanded(child: Text(l10n.supportAskWho(_channel), style: TextStyle(fontSize: 12.5, height: 1.4, color: MagnupColors.muted))),
            ]),
          ]),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
          FilledButton(
            onPressed: _busy || _text.text.trim().isEmpty ? null : _send,
            child: _busy ? const SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2)) : Text(l10n.supportAskSend),
          ),
        ],
      );
}

/// Under a question in its channel: its answers are kept in the support centre, and the way
/// there for whoever works in it.
class SupportAskCard extends StatelessWidget {
  const SupportAskCard({super.key, required this.ask});
  final Map<String, dynamic> ask;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.current;
    final ws = ask['ws'], conv = ask['conversation'];
    if (s == null || ws is! num || conv is! num) return const SizedBox.shrink();
    final mine = s.support.workspaces.any((w) => w.id == ws.toInt());
    return Padding(
      padding: const EdgeInsets.only(top: 6),
      child: Container(
        constraints: const BoxConstraints(maxWidth: 440),
        padding: const EdgeInsets.fromLTRB(12, 8, 8, 8),
        decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border)),
        child: Wrap(crossAxisAlignment: WrapCrossAlignment.center, spacing: 8, runSpacing: 2, children: [
          Row(mainAxisSize: MainAxisSize.min, children: [
            Icon(Icons.support_agent, size: 18, color: MagnupColors.accent),
            const SizedBox(width: 8),
            Flexible(child: Text(l10n.supportAskCard, style: TextStyle(fontSize: 13, height: 1.35, color: MagnupColors.muted))),
          ]),
          if (mine) TextButton(onPressed: () => app.supportShowIn(s, ws.toInt(), conv.toInt()), child: Text(l10n.supportAskCardOpen)),
        ]),
      ),
    );
  }
}
