// Webhooks and API keys of a support workspace (5.0 K5e, docs/DESTEK-API.md, PROTOCOL §41
// **Webhooks**, **API keys**). A part of support_ui.dart: it shares its helpers.

part of 'support_ui.dart';

const _hookEvents = ['conversation.created', 'message.created', 'conversation.assigned', 'conversation.status', 'csat.answered', 'sla.missed', 'bot.handoff'];

String _eventName(String e) => l10n.supportHookEvent(e.replaceAll('.', '_'));

class _ApiPane extends StatefulWidget {
  const _ApiPane({required this.session, required this.wide});
  final AccountSession session;
  final bool wide;

  @override
  State<_ApiPane> createState() => _ApiPaneState();
}

class _ApiPaneState extends State<_ApiPane> {
  String? _error;

  @override
  void initState() {
    super.initState();
    AppScope.read(context).supportLoadApi(widget.session).then((e) {
      if (mounted) setState(() => _error = e);
    });
  }

  /// Calls the server and shows its error, if any; a secret in the answer is shown once.
  Future<bool> _call(String m, Map<String, dynamic> p) async {
    final (r, err) = await AppScope.read(context).supportApiCall(widget.session, m, p);
    if (!mounted) return false;
    if (r == null) {
      _toast(context, err);
      return false;
    }
    final secret = r['token'] ?? r['secret'];
    if (secret is String) {
      await showDialog<void>(
        context: context,
        barrierDismissible: false,
        builder: (_) => _ShownOnceDialog(title: r['token'] is String ? l10n.supportKeyMade : l10n.supportHookSecret, help: r['token'] is String ? l10n.supportKeyMadeHelp : l10n.supportHookSecretHelp, secret: secret),
      );
    }
    return true;
  }

  Future<void> _hook(SupportWebhook? w) async {
    final r = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _HookDialog(edit: w));
    if (r != null && mounted) await _call(w == null ? 'support.webhook.create' : 'support.webhook.update', {if (w != null) 'webhook': w.id, ...r});
  }

  Future<void> _key() async {
    final r = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => const _KeyDialog());
    if (r != null && mounted) await _call('support.key.create', r);
  }

  /// How a webhook is doing: (text, the colour of its dot).
  (String, Color) _hookState(SupportWebhook w) {
    if (w.disabled != null) return (l10n.supportHookOffBy(w.disabled!), MagnupColors.danger);
    if (!w.enabled) return (l10n.supportChannelOff, MagnupColors.muted);
    if (w.lastAt == null) return (l10n.supportHookNever, MagnupColors.muted);
    final when = _when(w.lastAt!);
    if (w.lastError == null) return (l10n.supportHookOk(when), MagnupColors.online);
    return (l10n.supportHookFailed(_why(w.lastError!, w.lastStatus), when), MagnupColors.danger);
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final sp = widget.session.support;
    final hooks = sp.webhooks, keys = sp.apiKeys;
    final server = widget.session.info.magnup?.server ?? '';
    final base = '${server.endsWith('/') ? server.substring(0, server.length - 1) : server}/api/support/v1';
    return _Pane(
      sec: _Sec.api,
      wide: widget.wide,
      children: [
        if (hooks == null || keys == null)
          Padding(padding: const EdgeInsets.all(40), child: Center(child: _error != null ? Text(_error!, style: TextStyle(color: MagnupColors.danger)) : const CircularProgressIndicator()))
        else ...[
          _Group(
            title: l10n.supportHooks,
            hint: l10n.supportHooksHelp,
            trailing: IconButton(tooltip: l10n.supportAddHook, icon: Icon(Icons.add, color: MagnupColors.accent), onPressed: () => _hook(null)),
            padding: const EdgeInsets.only(top: 12),
            children: [
              if (hooks.isEmpty) _Nothing(icon: Icons.webhook, text: l10n.supportHooksEmpty),
              for (final w in hooks) _hookRow(w),
            ],
          ),
          _Group(
            title: l10n.supportKeys,
            hint: l10n.supportKeysHelp,
            trailing: IconButton(tooltip: l10n.supportAddKey, icon: Icon(Icons.add, color: MagnupColors.accent), onPressed: _key),
            padding: const EdgeInsets.only(top: 12),
            children: [
              if (keys.isEmpty) _Nothing(icon: Icons.key_outlined, text: l10n.supportKeysEmpty),
              for (final k in keys) _keyRow(k),
            ],
          ),
          _Group(children: [
            _Line(
              leading: const _IconTile(Icons.link),
              title: l10n.supportApiAddress,
              subtitle: base,
              trailing: [
                IconButton(
                  tooltip: l10n.commonCopy,
                  icon: Icon(Icons.copy, size: 19, color: MagnupColors.muted),
                  onPressed: () async {
                    await Clipboard.setData(ClipboardData(text: base));
                    if (context.mounted) _say(context, l10n.supportCopiedNow);
                  },
                ),
              ],
            ),
          ]),
        ],
      ],
    );
  }

  Widget _hookRow(SupportWebhook w) {
    final (text, dot) = _hookState(w);
    return _Line(
      leading: _IconTile(Icons.webhook, color: w.enabled ? MagnupColors.link : null),
      // The scheme is always https: the room is for what tells them apart.
      title: w.url.replaceFirst('https://', ''),
      subtitleWidget: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(w.events.map(_eventName).join(', '), maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13, height: 1.3, color: MagnupColors.muted)),
        const SizedBox(height: 2),
        Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Padding(padding: const EdgeInsets.only(top: 5), child: Container(width: 8, height: 8, decoration: BoxDecoration(color: dot, shape: BoxShape.circle))),
          const SizedBox(width: 7),
          Expanded(
            child: Text([text, if (w.waiting > 0) l10n.supportHookWaiting(w.waiting)].join(' · '),
                maxLines: 3, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13, height: 1.3, color: dot == MagnupColors.danger ? MagnupColors.danger : MagnupColors.muted)),
          ),
        ]),
      ]),
      onTap: () => _hook(w),
      trailing: [
        Switch(value: w.enabled, onChanged: (v) => _call('support.webhook.update', {'webhook': w.id, 'enabled': v})),
        PopupMenuButton<String>(
          tooltip: l10n.supportMore,
          onSelected: (v) async {
            switch (v) {
              case 'edit':
                await _hook(w);
              case 'test':
                if (await _call('support.webhook.test', {'webhook': w.id}) && mounted) _say(context, l10n.supportHookTested);
              case 'log':
                await showDialog<void>(context: context, builder: (_) => _DeliveriesDialog(session: widget.session, hook: w));
              case 'secret':
                if (await _confirm(context, l10n.supportHookNewSecret, l10n.supportHookNewSecretBody, action: l10n.supportHookNewSecret)) await _call('support.webhook.update', {'webhook': w.id, 'new_secret': true});
              case 'delete':
                if (await _confirm(context, l10n.supportDeleteHook, l10n.supportDeleteHookBody)) await _call('support.webhook.delete', {'webhook': w.id});
            }
          },
          itemBuilder: (_) => [
            PopupMenuItem(value: 'edit', child: Text(l10n.commonEdit)),
            if (w.enabled) PopupMenuItem(value: 'test', child: Text(l10n.supportHookTest)),
            PopupMenuItem(value: 'log', child: Text(l10n.supportHookLog)),
            PopupMenuItem(value: 'secret', child: Text(l10n.supportHookNewSecret)),
            const PopupMenuDivider(),
            PopupMenuItem(value: 'delete', child: Text(l10n.supportDeleteHook, style: TextStyle(color: MagnupColors.danger))),
          ],
        ),
      ],
    );
  }

  Widget _keyRow(SupportApiKey k) {
    final over = k.expires != null && k.expires! < DateTime.now().millisecondsSinceEpoch;
    return _Line(
      leading: _IconTile(Icons.key_outlined, color: over ? null : (k.write ? MagnupColors.warning : MagnupColors.online)),
      title: '${k.name} · …${k.hint}',
      subtitle: [
        k.write ? l10n.supportKeyWrite : l10n.supportKeyRead,
        '@${k.user}',
        k.lastUsed == null ? l10n.supportKeyUnused : l10n.supportKeyUsed(_when(k.lastUsed!)),
        if (k.expires != null) over ? l10n.supportKeyExpired : l10n.supportKeyUntil(_when(k.expires!)),
      ].join(' · '),
      trailing: [
        IconButton(
          tooltip: l10n.supportDeleteKey,
          icon: Icon(Icons.delete_outline, size: 20, color: MagnupColors.muted),
          onPressed: () async {
            if (await _confirm(context, l10n.supportDeleteKey, l10n.supportDeleteKeyBody(k.name))) await _call('support.key.delete', {'key': k.id});
          },
        ),
      ],
    );
  }
}

/// Why a delivery failed, in the reader's language.
String _why(String error, int? status) => error == 'status' ? l10n.supportHookStatus(status ?? 0) : l10n.supportHookWhy(error);

/// A secret the server shows only now.
class _ShownOnceDialog extends StatefulWidget {
  const _ShownOnceDialog({required this.title, required this.help, required this.secret});
  final String title, help, secret;

  @override
  State<_ShownOnceDialog> createState() => _ShownOnceDialogState();
}

class _ShownOnceDialogState extends State<_ShownOnceDialog> {
  bool _copied = false;

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Row(children: [
          _IconTile(Icons.key_outlined, color: MagnupColors.warning),
          const SizedBox(width: 12),
          Expanded(child: Text(widget.title)),
        ]),
        scrollable: true,
        content: SizedBox(
          width: 460,
          child: _Fields([
            Text(widget.help, style: TextStyle(fontSize: 13.5, height: 1.45, color: MagnupColors.muted)),
            Container(
              width: double.infinity,
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(color: MagnupColors.bg, borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border)),
              child: SelectableText(widget.secret, style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 13, height: 1.5)),
            ),
          ]),
        ),
        actionsPadding: const EdgeInsets.fromLTRB(24, 4, 24, 20),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose)),
          FilledButton.icon(
            icon: Icon(_copied ? Icons.check : Icons.copy, size: 18),
            label: Text(_copied ? l10n.supportCopiedNow : l10n.commonCopy),
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: widget.secret));
              if (mounted) setState(() => _copied = true);
            },
          ),
        ],
      );
}

class _HookDialog extends StatefulWidget {
  const _HookDialog({this.edit});
  final SupportWebhook? edit;

  @override
  State<_HookDialog> createState() => _HookDialogState();
}

class _HookDialogState extends State<_HookDialog> {
  late final _url = TextEditingController(text: widget.edit?.url);
  late final _on = ValueNotifier<Set<String>>({...?widget.edit?.events, if (widget.edit == null) ...const ['conversation.created', 'message.created']});

  @override
  void dispose() {
    _url.dispose();
    _on.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: widget.edit == null ? l10n.supportAddHook : l10n.supportEditHook,
        icon: Icons.webhook,
        iconColor: MagnupColors.link,
        help: l10n.supportHookHelp,
        watch: [_url, _on],
        ready: () => _url.text.trim().length > 8 && _on.value.isNotEmpty,
        onSave: () => Navigator.pop(context, {'url': _url.text.trim(), 'events': [for (final e in _hookEvents) if (_on.value.contains(e)) e]}),
        children: [
          TextField(controller: _url, keyboardType: TextInputType.url, autocorrect: false, maxLength: 500, decoration: InputDecoration(labelText: l10n.supportHookUrl, hintText: 'https://example.com/magnup', counterText: '')),
          ValueListenableBuilder(
            valueListenable: _on,
            builder: (_, on, __) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              Text(l10n.supportHookWhat, style: TextStyle(fontSize: 13, color: MagnupColors.muted)),
              for (final e in _hookEvents)
                CheckboxListTile(
                  contentPadding: EdgeInsets.zero,
                  visualDensity: VisualDensity.compact,
                  controlAffinity: ListTileControlAffinity.leading,
                  title: Text(_eventName(e)),
                  value: on.contains(e),
                  onChanged: (v) => _on.value = v == true ? {...on, e} : ({...on}..remove(e)),
                ),
            ]),
          ),
        ],
      );
}

class _KeyDialog extends StatefulWidget {
  const _KeyDialog();

  @override
  State<_KeyDialog> createState() => _KeyDialogState();
}

class _KeyDialogState extends State<_KeyDialog> {
  final _name = TextEditingController();
  bool _write = false;
  int _days = 365;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: l10n.supportAddKey,
        icon: Icons.key_outlined,
        iconColor: MagnupColors.warning,
        help: l10n.supportKeyHelp,
        saveLabel: l10n.supportKeyMake,
        watch: [_name],
        ready: () => _name.text.trim().isNotEmpty,
        onSave: () => Navigator.pop(context, {'name': _name.text.trim(), 'access': _write ? 'write' : 'read', if (_days > 0) 'days': _days}),
        children: [
          TextField(controller: _name, maxLength: 80, decoration: InputDecoration(labelText: l10n.supportKeyName, hintText: 'CRM', counterText: '')),
          RadioGroup<bool>(
            groupValue: _write,
            onChanged: (v) => setState(() => _write = v ?? false),
            child: Column(children: [
              RadioListTile<bool>(contentPadding: EdgeInsets.zero, value: false, title: Text(l10n.supportKeyRead), subtitle: Text(l10n.supportKeyReadHelp)),
              RadioListTile<bool>(contentPadding: EdgeInsets.zero, value: true, title: Text(l10n.supportKeyWrite), subtitle: Text(l10n.supportKeyWriteHelp)),
            ]),
          ),
          DropdownButtonFormField<int>(
            initialValue: _days,
            isExpanded: true,
            decoration: InputDecoration(labelText: l10n.supportKeyLife),
            items: [for (final d in const [30, 90, 365, 0]) DropdownMenuItem(value: d, child: Text(d == 0 ? l10n.supportKeyForever : l10n.supportKeyDays(d)))],
            onChanged: (v) => setState(() => _days = v ?? _days),
          ),
        ],
      );
}

/// A channel run by the business's own system: only a name; the rest happens over the API.
class _ApiChannelDialog extends StatefulWidget {
  const _ApiChannelDialog();

  @override
  State<_ApiChannelDialog> createState() => _ApiChannelDialogState();
}

class _ApiChannelDialogState extends State<_ApiChannelDialog> {
  final _name = TextEditingController();

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: l10n.supportApiChannel,
        icon: channelIcon('api'),
        iconColor: _channelHue('api'),
        help: l10n.supportApiChannelHelp,
        watch: [_name],
        ready: () => _name.text.trim().isNotEmpty,
        onSave: () => Navigator.pop(context, {'name': _name.text.trim()}),
        children: [TextField(controller: _name, autofocus: true, maxLength: 80, decoration: InputDecoration(labelText: l10n.supportChannelName, counterText: ''))],
      );
}

/// A webhook's last deliveries, and "send again" for what failed.
class _DeliveriesDialog extends StatefulWidget {
  const _DeliveriesDialog({required this.session, required this.hook});
  final AccountSession session;
  final SupportWebhook hook;

  @override
  State<_DeliveriesDialog> createState() => _DeliveriesDialogState();
}

class _DeliveriesDialogState extends State<_DeliveriesDialog> {
  List<SupportDelivery>? _list;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final (r, err) = await AppScope.read(context).supportApiCall(widget.session, 'support.webhook.deliveries', {'webhook': widget.hook.id});
    if (!mounted) return;
    setState(() {
      _error = err;
      if (r != null) _list = [for (final m in supportMaps(r['deliveries'])) SupportDelivery.fromJson(m)];
    });
  }

  Future<void> _again(SupportDelivery d) async {
    final (_, err) = await AppScope.read(context).supportApiCall(widget.session, 'support.webhook.resend', {'webhook': widget.hook.id, 'delivery': d.id});
    if (!mounted) return;
    _toast(context, err);
    await Future<void>.delayed(const Duration(milliseconds: 800));
    if (mounted) await _load();
  }

  @override
  Widget build(BuildContext context) {
    final list = _list;
    return AlertDialog(
      title: Text(l10n.supportHookLog),
      scrollable: true,
      contentPadding: const EdgeInsets.fromLTRB(8, 12, 8, 0),
      content: SizedBox(
        width: 520,
        child: list == null
            ? Padding(padding: const EdgeInsets.all(24), child: Center(child: _error != null ? Text(_error!, style: TextStyle(color: MagnupColors.danger)) : const CircularProgressIndicator()))
            : list.isEmpty
                ? _Nothing(icon: Icons.outbox_outlined, text: l10n.supportHookLogEmpty)
                : Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                    for (final d in list)
                      _Line(
                        leading: Icon(
                          d.status == 'sent' ? Icons.check_circle_outline : (d.status == 'failed' ? Icons.error_outline : Icons.schedule),
                          size: 20,
                          color: d.status == 'sent' ? MagnupColors.online : (d.status == 'failed' ? MagnupColors.danger : MagnupColors.warning),
                        ),
                        title: _eventName(d.event),
                        subtitle: [
                          _when(d.created),
                          if (d.status == 'sent') 'HTTP ${d.httpStatus}' else if (d.error != null) _why(d.error!, d.httpStatus),
                          if (d.status == 'waiting' && d.attempts > 0 && d.nextAt != null) l10n.supportHookNext(_when(d.nextAt!)),
                        ].join(' · '),
                        trailing: [
                          if (widget.hook.enabled && d.attempts > 0 && d.status != 'sent')
                            IconButton(tooltip: l10n.supportHookAgain, icon: Icon(Icons.refresh, size: 20, color: MagnupColors.accent), onPressed: () => _again(d)),
                        ],
                      ),
                  ]),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose))],
    );
  }
}
