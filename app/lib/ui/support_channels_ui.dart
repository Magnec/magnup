// Channels of a support workspace: the list with each one's state, and the forms that add
// one. A part of support_ui.dart.

part of 'support_ui.dart';

/// A channel's own colour, for its icon.
Color _channelHue(String kind) => switch (kind) {
      'whatsapp' => const Color(0xFF22B35E),
      'telegram' => const Color(0xFF2F9FE0),
      'messenger' => const Color(0xFF4C7DF5),
      'instagram' => const Color(0xFFD9468C),
      'email' => const Color(0xFFE0883A),
      'widget' => const Color(0xFF7C6CF2),
      'matrix' => const Color(0xFF17A589),
      'slack' => const Color(0xFFB0467E),
      'discord' => const Color(0xFF6673E5),
      _ => MagnupColors.muted,
    };

String _kindName(String k) => switch (k) {
      'whatsapp' => 'WhatsApp',
      'telegram' => 'Telegram',
      'messenger' => 'Messenger',
      'instagram' => 'Instagram',
      'email' => l10n.supportEmail,
      'widget' => l10n.supportWidgetName,
      _ => l10n.supportApiChannel,
    };

class _ChannelsPane extends StatelessWidget {
  const _ChannelsPane({required this.session, required this.wide});
  final AccountSession session;
  final bool wide;

  Future<void> _add(BuildContext context) async {
    final k = await showDialog<String>(context: context, builder: (_) => const _ChannelChooser());
    if (k == null || !context.mounted) return;
    final r = await showDialog<Map<String, dynamic>>(
      context: context,
      builder: (_) => switch (k) {
        'telegram' => const _TelegramDialog(),
        'email' => const _EmailDialog(),
        'widget' => const _WidgetDialog(),
        'api' => const _ApiChannelDialog(),
        _ => _MetaDialog(kind: k),
      },
    );
    if (r == null || !context.mounted) return;
    final had = {for (final i in session.support.inboxes) i.id};
    if (!await _do(context, session, 'support.inbox.create', {'kind': k, ...r}) || k != 'widget' || !context.mounted) return;
    // The widget works once its code is on the site: say so now.
    final made = session.support.inboxes.where((i) => i.kind == 'widget' && !had.contains(i.id)).firstOrNull;
    if (made != null) await _showSnippet(context, made);
  }

  Future<void> _showSnippet(BuildContext context, SupportInbox i) =>
      showDialog<void>(context: context, builder: (_) => _SnippetDialog(code: i.widgetSnippet(session.info.magnup?.server ?? '')));

  Future<void> _edit(BuildContext context, SupportInbox i) async {
    if (i.kind == 'widget') {
      final r = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _WidgetDialog(edit: i));
      if (r != null && context.mounted) await _do(context, session, 'support.inbox.update', {'inbox': i.id, ...r});
      return;
    }
    final name = (await _askText(context, l10n.supportRenameChannel, l10n.supportChannelName, text: i.name))?.trim() ?? '';
    if (name.isNotEmpty && name != i.name && context.mounted) await _do(context, session, 'support.inbox.update', {'inbox': i.id, 'name': name});
  }

  /// What a channel says about itself: (text, colour of its dot).
  (String, Color) _state(SupportInbox i) {
    if (!i.enabled) return (l10n.supportChannelOff, MagnupColors.muted);
    if (i.kind == 'widget') return i.origins.isEmpty ? (l10n.supportWidgetNoSites, MagnupColors.warning) : (i.origins.join(', '), MagnupColors.online);
    if (i.kind == 'api') return (l10n.supportApiChannelState(i.id), MagnupColors.online);
    if (i.statusOk == null) return (l10n.supportChannelWaiting, MagnupColors.warning);
    if (!i.statusOk!) return (l10n.supportChannelError(i.statusError), MagnupColors.danger);
    final name = i.botUsername.isNotEmpty ? (i.kind == 'telegram' || i.kind == 'instagram' ? '@${i.botUsername}' : i.botUsername) : (i.address.isNotEmpty ? i.address : i.name);
    return (l10n.supportChannelOk(name), MagnupColors.online);
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final sp = session.support;
    final ws = sp.ws!;
    return _Pane(
      sec: _Sec.channels,
      wide: wide,
      action: FilledButton.icon(icon: const Icon(Icons.add, size: 18), label: Text(l10n.supportAddChannel), onPressed: () => _add(context)),
      children: [
        _Group(children: [
          if (sp.inboxes.isEmpty) _Nothing(icon: Icons.hub_outlined, text: l10n.supportChannelsEmpty),
          for (final i in sp.inboxes) _row(context, ws, i),
        ]),
      ],
    );
  }

  Widget _row(BuildContext context, SupportWs ws, SupportInbox i) {
    final (text, dot) = _state(i);
    final bad = dot == MagnupColors.danger;
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 10, 4, 10),
      child: Row(children: [
        _IconTile(channelIcon(i.kind), color: i.enabled ? _channelHue(i.kind) : null),
        const SizedBox(width: 14),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(i.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 14.5)),
            const SizedBox(height: 2),
            Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Padding(padding: const EdgeInsets.only(top: 5), child: Container(width: 8, height: 8, decoration: BoxDecoration(color: dot, shape: BoxShape.circle))),
              const SizedBox(width: 7),
              Expanded(child: Text(text, maxLines: bad ? 4 : 2, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13, height: 1.3, color: bad ? MagnupColors.danger : MagnupColors.muted))),
            ]),
          ]),
        ),
        const SizedBox(width: 6),
        Switch(value: i.enabled, onChanged: (v) => _do(context, session, 'support.inbox.update', {'inbox': i.id, 'enabled': v})),
        PopupMenuButton<String>(
          tooltip: l10n.supportMore,
          onSelected: (v) async {
            switch (v) {
              case 'edit':
                await _edit(context, i);
              case 'webhook':
                await Clipboard.setData(ClipboardData(text: i.metaWebhook(session.info.magnup?.server ?? '')));
                if (context.mounted) _say(context, l10n.supportWebhookCopied);
              case 'snippet':
                await _showSnippet(context, i);
              case 'access':
                final r = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _AccessDialog(session: session, inbox: i));
                if (r != null && context.mounted) await _do(context, session, 'support.inbox.access', {'inbox': i.id, ...r});
              case 'identity':
                await showDialog<void>(context: context, builder: (_) => _IdentityDialog(session: session, inbox: i));
              case 'delete':
                final typed = await showDialog<String>(context: context, builder: (_) => _DeleteChannelDialog(name: i.name));
                if (typed != null && context.mounted) await _do(context, session, 'support.inbox.delete', {'inbox': i.id, 'confirm': typed});
            }
          },
          itemBuilder: (_) => [
            PopupMenuItem(value: 'edit', child: Text(i.kind == 'widget' ? l10n.commonEdit : l10n.supportRenameChannel)),
            if (i.hookKey.isNotEmpty) PopupMenuItem(value: 'webhook', child: Text(l10n.supportCopyWebhook)),
            if (i.kind == 'widget' && i.widgetKey.isNotEmpty) PopupMenuItem(value: 'snippet', child: Text(l10n.supportWidgetCode)),
            if (i.kind == 'widget') PopupMenuItem(value: 'identity', child: Text(l10n.supportIdentity)),
            PopupMenuItem(value: 'access', child: Text(l10n.supportAccess)),
            if (ws.role == 'owner') PopupMenuItem(value: 'delete', child: Text(l10n.supportDeleteChannel, style: TextStyle(color: MagnupColors.danger))),
          ],
        ),
      ]),
    );
  }
}

/// Which channel to add, with a line on each.
class _ChannelChooser extends StatelessWidget {
  const _ChannelChooser();

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(l10n.supportChooseChannel),
        contentPadding: const EdgeInsets.fromLTRB(12, 12, 12, 4),
        content: SizedBox(
          width: 460,
          child: SingleChildScrollView(
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              for (final k in const ['whatsapp', 'instagram', 'messenger', 'telegram', 'email', 'widget', 'api'])
                ListTile(
                  contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 2),
                  leading: _IconTile(channelIcon(k), color: _channelHue(k)),
                  title: Text(_kindName(k), style: const TextStyle(fontWeight: FontWeight.w600)),
                  subtitle: Text(l10n.supportChannelAbout(k)),
                  trailing: Icon(Icons.chevron_right, color: MagnupColors.muted),
                  onTap: () => Navigator.pop(context, k),
                ),
            ]),
          ),
        ),
        actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel))],
      );
}

/// Deleting a channel deletes its conversations: its name must be typed.
class _DeleteChannelDialog extends StatefulWidget {
  const _DeleteChannelDialog({required this.name});
  final String name;

  @override
  State<_DeleteChannelDialog> createState() => _DeleteChannelDialogState();
}

class _DeleteChannelDialogState extends State<_DeleteChannelDialog> {
  final _c = TextEditingController();

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(l10n.supportDeleteChannel),
        scrollable: true,
        content: SizedBox(
          width: 420,
          child: _Fields([
            Text(l10n.supportDeleteChannelConfirm(widget.name), style: const TextStyle(height: 1.45)),
            TextField(controller: _c, autofocus: true, autocorrect: false, decoration: InputDecoration(labelText: l10n.supportChannelName, hintText: widget.name)),
          ]),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
          ListenableBuilder(
            listenable: _c,
            builder: (_, __) => FilledButton(
              style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger, foregroundColor: Colors.white),
              onPressed: _c.text.trim() == widget.name.trim() ? () => Navigator.pop(context, _c.text.trim()) : null,
              child: Text(l10n.supportDeleteChannel),
            ),
          ),
        ],
      );
}

/// A password-like value: hidden, never suggested or remembered by the keyboard, shown on
/// request (a pasted token is easy to get wrong).
class _SecretField extends StatefulWidget {
  const _SecretField({super.key, required this.controller, required this.label, this.help});
  final TextEditingController controller;
  final String label;
  final String? help;

  @override
  State<_SecretField> createState() => _SecretFieldState();
}

class _SecretFieldState extends State<_SecretField> {
  bool _hidden = true;

  @override
  Widget build(BuildContext context) => TextField(
        controller: widget.controller,
        obscureText: _hidden,
        autocorrect: false,
        enableSuggestions: false,
        decoration: InputDecoration(
          labelText: widget.label,
          helperText: widget.help,
          suffixIcon: IconButton(
            tooltip: _hidden ? l10n.supportShowSecret : l10n.supportHideSecret,
            icon: Icon(_hidden ? Icons.visibility_outlined : Icons.visibility_off_outlined, size: 19, color: MagnupColors.muted),
            onPressed: () => setState(() => _hidden = !_hidden),
          ),
        ),
      );
}

class _MetaDialog extends StatefulWidget {
  const _MetaDialog({required this.kind});
  final String kind;

  @override
  State<_MetaDialog> createState() => _MetaDialogState();
}

class _MetaDialogState extends State<_MetaDialog> {
  late final _name = TextEditingController(text: _kindName(widget.kind));
  final _id = TextEditingController();
  final _token = TextEditingController();
  final _secret = TextEditingController();
  final _waba = TextEditingController();

  @override
  void dispose() {
    for (final c in [_name, _id, _token, _secret, _waba]) {
      c.dispose();
    }
    super.dispose();
  }

  String get _idKey => switch (widget.kind) { 'whatsapp' => 'phone_number_id', 'messenger' => 'page_id', _ => 'ig_id' };
  /// What Meta's own pages call it.
  String get _idMeta => switch (widget.kind) { 'whatsapp' => 'Phone number ID', 'messenger' => 'Page ID', _ => 'Instagram account ID' };
  String get _idLabel => switch (widget.kind) { 'whatsapp' => l10n.supportMetaPhoneId, 'messenger' => l10n.supportMetaPageId, _ => l10n.supportMetaIgId };

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: _kindName(widget.kind),
        icon: channelIcon(widget.kind),
        iconColor: _channelHue(widget.kind),
        help: l10n.supportMetaHelp,
        watch: [_name, _id, _token, _secret],
        ready: () => [_name, _id, _token, _secret].every((c) => c.text.trim().isNotEmpty),
        onSave: () => Navigator.pop(context, {
          'name': _name.text.trim(),
          'config': {_idKey: _id.text.trim(), if (widget.kind == 'whatsapp' && _waba.text.trim().isNotEmpty) 'waba_id': _waba.text.trim()},
          'secrets': {widget.kind == 'messenger' ? 'page_token' : 'access_token': _token.text.trim(), 'app_secret': _secret.text.trim()},
        }),
        children: [
          TextField(controller: _name, maxLength: 80, decoration: InputDecoration(labelText: l10n.supportChannelName, counterText: '')),
          TextField(controller: _id, keyboardType: TextInputType.number, decoration: InputDecoration(labelText: _idLabel, helperText: l10n.supportMetaCalled(_idMeta))),
          if (widget.kind == 'whatsapp')
            TextField(
              controller: _waba,
              keyboardType: TextInputType.number,
              decoration: InputDecoration(labelText: l10n.supportMetaWabaId, helperText: l10n.supportMetaWabaHelp, helperMaxLines: 3),
            ),
          _SecretField(controller: _token, label: l10n.supportMetaToken, help: l10n.supportMetaCalled('Access token')),
          _SecretField(controller: _secret, label: l10n.supportMetaAppSecret, help: l10n.supportMetaCalled('App secret')),
        ],
      );
}

class _EmailDialog extends StatefulWidget {
  const _EmailDialog();

  @override
  State<_EmailDialog> createState() => _EmailDialogState();
}

class _EmailDialogState extends State<_EmailDialog> {
  final _c = {
    for (final k in ['name', 'address', 'imap_host', 'imap_port', 'imap_user', 'imap_pass', 'smtp_host', 'smtp_port', 'smtp_user', 'smtp_pass']) k: TextEditingController()
  };

  @override
  void initState() {
    super.initState();
    _c['imap_port']!.text = '993';
    _c['smtp_port']!.text = '465';
  }

  @override
  void dispose() {
    for (final c in _c.values) {
      c.dispose();
    }
    super.dispose();
  }

  Widget _f(String k, String label, {bool number = false, String? hint}) => TextField(
        controller: _c[k],
        autocorrect: false,
        keyboardType: number ? TextInputType.number : null,
        inputFormatters: [if (number) FilteringTextInputFormatter.digitsOnly],
        decoration: InputDecoration(labelText: label, hintText: hint),
      );

  /// The server's address with its port next to it.
  Widget _server(String p) => Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Expanded(flex: 3, child: _f('${p}_host', l10n.supportMailServer, hint: '$p.example.com')),
        const SizedBox(width: 12),
        Expanded(flex: 2, child: _f('${p}_port', l10n.supportMailPort, number: true)),
      ]);

  Widget _head(String t, String sub) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(t, style: const TextStyle(fontWeight: FontWeight.w700)),
        const SizedBox(height: 2),
        Text(sub, style: TextStyle(fontSize: 12.5, height: 1.35, color: MagnupColors.muted)),
      ]);

  String _t(String k) => _c[k]!.text.trim();

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: l10n.supportAddEmail,
        icon: channelIcon('email'),
        iconColor: _channelHue('email'),
        help: l10n.supportEmailHelp,
        watch: _c.values.toList(),
        ready: () =>
            ['name', 'address', 'imap_host', 'imap_user', 'smtp_host'].every((k) => _t(k).isNotEmpty) &&
            _c['imap_pass']!.text.isNotEmpty &&
            int.tryParse(_t('imap_port')) != null &&
            int.tryParse(_t('smtp_port')) != null,
        onSave: () => Navigator.pop(context, {
          'name': _t('name'),
          'config': {'address': _t('address')},
          // SMTP left empty: the same user and password as IMAP (most providers).
          'secrets': {
            'imap_host': _t('imap_host'), 'imap_port': int.parse(_t('imap_port')), 'imap_user': _t('imap_user'), 'imap_pass': _c['imap_pass']!.text,
            'smtp_host': _t('smtp_host'), 'smtp_port': int.parse(_t('smtp_port')),
            'smtp_user': _t('smtp_user').isEmpty ? _t('imap_user') : _t('smtp_user'),
            'smtp_pass': _c['smtp_pass']!.text.isEmpty ? _c['imap_pass']!.text : _c['smtp_pass']!.text,
          },
        }),
        children: [
          _f('name', l10n.supportChannelName),
          _f('address', l10n.supportEmail, hint: 'destek@example.com'),
          _head('IMAP', l10n.supportImapHelp),
          _server('imap'),
          _f('imap_user', l10n.supportInviteUser),
          _SecretField(controller: _c['imap_pass']!, label: l10n.supportMailPassword),
          _head('SMTP', l10n.supportSmtpSame),
          _server('smtp'),
          _f('smtp_user', l10n.supportInviteUser),
          _SecretField(controller: _c['smtp_pass']!, label: l10n.supportMailPassword),
        ],
      );
}

/// The widget's colours: white text reads on each of them (4.5:1 or more).
const _widgetColors = ['#5B5BD6', '#1D4ED8', '#0F766E', '#15803D', '#B45309', '#C2410C', '#BE123C', '#1F2937'];

/// The code a business pastes into its site, with a button that copies it.
class _SnippetDialog extends StatelessWidget {
  const _SnippetDialog({required this.code});
  final String code;

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Row(children: [
          _IconTile(Icons.code, color: _channelHue('widget')),
          const SizedBox(width: 12),
          Expanded(child: Text(l10n.supportWidgetCode)),
        ]),
        scrollable: true,
        content: SizedBox(
          width: 460,
          child: _Fields([
            Text(l10n.supportWidgetCodeHelp, style: TextStyle(fontSize: 13.5, height: 1.45, color: MagnupColors.muted)),
            Container(
              width: double.infinity,
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(color: MagnupColors.bg, borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border)),
              child: SelectableText(code, style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 13, height: 1.5)),
            ),
          ]),
        ),
        actionsPadding: const EdgeInsets.fromLTRB(24, 4, 24, 20),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose)),
          FilledButton.icon(
            icon: const Icon(Icons.copy, size: 18),
            label: Text(l10n.commonCopy),
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: code));
              if (!context.mounted) return;
              _say(context, l10n.supportSnippetCopied);
              Navigator.pop(context);
            },
          ),
        ],
      );
}

/// A picture as a 96-pixel square PNG (`data:` address), its middle; null when it is none.
Future<String?> supportLogo(Uint8List bytes) async {
  try {
    final full = (await (await ui.instantiateImageCodec(bytes)).getNextFrame()).image;
    // Smaller until it fits the settings it is kept in.
    for (final side in const [96.0, 72.0, 48.0]) {
      final rec = ui.PictureRecorder();
      final s = min(full.width, full.height).toDouble();
      Canvas(rec).drawImageRect(full, Rect.fromCenter(center: Offset(full.width / 2, full.height / 2), width: s, height: s), Rect.fromLTWH(0, 0, side, side), Paint()..filterQuality = FilterQuality.medium);
      final img = await rec.endRecording().toImage(side.toInt(), side.toInt());
      final png = await img.toByteData(format: ui.ImageByteFormat.png);
      img.dispose();
      final out = 'data:image/png;base64,${base64Encode(png!.buffer.asUint8List())}';
      if (out.length <= 40000) return out;
    }
    return null;
  } catch (_) {
    return null;
  }
}

class _WidgetDialog extends StatefulWidget {
  const _WidgetDialog({this.edit});

  /// The widget being changed; null: a new one.
  final SupportInbox? edit;

  @override
  State<_WidgetDialog> createState() => _WidgetDialogState();
}

class _WidgetDialogState extends State<_WidgetDialog> {
  late final _name = TextEditingController(text: widget.edit?.name);
  late final _sites = TextEditingController(text: widget.edit?.origins.join('\n'));
  late final _greeting = TextEditingController(text: widget.edit?.greeting);
  late String _color = (widget.edit?.color ?? '').isEmpty ? _widgetColors.first : widget.edit!.color.toUpperCase();
  late bool _left = widget.edit?.left ?? false;
  late bool _branding = widget.edit?.branding ?? true;
  late bool _calls = widget.edit?.calls ?? false;
  late String _form = widget.edit?.form ?? 'off';
  late bool _articles = widget.edit?.articles ?? false;
  late bool _replyTime = widget.edit?.replyTime ?? true;
  late String _logo = widget.edit?.logo ?? '';

  /// A picture, made small: it travels with the widget itself.
  Future<void> _pickLogo() async {
    final f = await openFile(acceptedTypeGroups: const [XTypeGroup(label: 'images', extensions: ['png', 'jpg', 'jpeg', 'webp'], mimeTypes: ['image/png', 'image/jpeg', 'image/webp'])]);
    if (f == null) return;
    final small = await supportLogo(await f.readAsBytes());
    if (!mounted) return;
    if (small == null) return _toast(context, l10n.supportLogoBad);
    setState(() => _logo = small);
  }

  @override
  void dispose() {
    _name.dispose();
    _sites.dispose();
    _greeting.dispose();
    super.dispose();
  }

  Widget _swatch(String c) {
    final on = c == _color;
    return Semantics(
      button: true,
      selected: on,
      label: c,
      child: InkResponse(
        onTap: () => setState(() => _color = c),
        radius: 24,
        child: Container(
          width: 36,
          height: 36,
          decoration: BoxDecoration(
            color: Color(0xFF000000 | (int.tryParse(c.substring(1), radix: 16) ?? 0)),
            shape: BoxShape.circle,
            border: Border.all(color: on ? MagnupColors.text : MagnupColors.border, width: on ? 2.5 : 1),
          ),
          child: on ? const Icon(Icons.check, size: 18, color: Colors.white) : null,
        ),
      ),
    );
  }

  List<String> get _list => [for (final l in _sites.text.split(RegExp(r'[\s,]+'))) if (l.trim().isNotEmpty) l.trim()];

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: widget.edit == null ? l10n.supportAddWidget : l10n.supportEditWidget,
        icon: channelIcon('widget'),
        iconColor: _channelHue('widget'),
        help: l10n.supportWidgetHelp,
        watch: [_name, _sites],
        ready: () => _name.text.trim().isNotEmpty && _list.isNotEmpty,
        onSave: () => Navigator.pop(context, {
          'name': _name.text.trim(),
          'config': {'origins': _list, 'greeting': _greeting.text.trim(), 'color': _color, 'position': _left ? 'left' : 'right', 'branding': _branding, 'calls': _calls, 'form': _form, 'articles': _articles, 'reply_time': _replyTime, 'logo': _logo},
        }),
        children: [
          TextField(controller: _name, maxLength: 80, decoration: InputDecoration(labelText: l10n.supportChannelName, counterText: '')),
          TextField(
            controller: _sites,
            minLines: 2,
            maxLines: 5,
            keyboardType: TextInputType.multiline,
            autocorrect: false,
            decoration: InputDecoration(labelText: l10n.supportWidgetSites, hintText: 'https://example.com', alignLabelWithHint: true),
          ),
          TextField(controller: _greeting, maxLength: 200, decoration: InputDecoration(labelText: l10n.supportWidgetGreeting)),
          Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(l10n.supportWidgetColor, style: TextStyle(fontSize: 13, color: MagnupColors.muted)),
            const SizedBox(height: 8),
            Wrap(spacing: 8, runSpacing: 8, children: [
              // A colour set elsewhere stays among the choices.
              for (final c in [..._widgetColors, if (!_widgetColors.contains(_color)) _color]) _swatch(c),
            ]),
          ]),
          SizedBox(
            width: double.infinity,
            child: SegmentedButton<bool>(
              showSelectedIcon: false,
              segments: [ButtonSegment(value: true, label: Text(l10n.supportWidgetLeft)), ButtonSegment(value: false, label: Text(l10n.supportWidgetRight))],
              selected: {_left},
              onSelectionChanged: (v) => setState(() => _left = v.first),
            ),
          ),
          Row(children: [
            if (_logo.isNotEmpty) ...[
              ClipRRect(borderRadius: BorderRadius.circular(10), child: Image.memory(base64Decode(_logo.substring(_logo.indexOf(',') + 1)), width: 44, height: 44, fit: BoxFit.cover, errorBuilder: (_, __, ___) => const SizedBox(width: 44, height: 44))),
              const SizedBox(width: 12),
            ],
            Flexible(child: OutlinedButton.icon(icon: const Icon(Icons.image_outlined, size: 18), label: Text(_logo.isEmpty ? l10n.supportLogoAdd : l10n.supportLogoChange), onPressed: _pickLogo)),
            if (_logo.isNotEmpty) IconButton(tooltip: l10n.commonRemove, icon: Icon(Icons.delete_outline, size: 19, color: MagnupColors.muted), onPressed: () => setState(() => _logo = '')),
          ]),
          DropdownButtonFormField<String>(
            initialValue: _form,
            isExpanded: true,
            decoration: InputDecoration(labelText: l10n.supportFormLabel, helperText: l10n.supportFormHelp, helperMaxLines: 3),
            items: [for (final f in const ['off', 'optional', 'required']) DropdownMenuItem(value: f, child: Text(l10n.supportFormKind(f), overflow: TextOverflow.ellipsis))],
            onChanged: (v) => setState(() => _form = v ?? _form),
          ),
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            title: Text(l10n.supportWidgetArticles),
            subtitle: Text(l10n.supportWidgetArticlesHelp, style: TextStyle(fontSize: 13, height: 1.35, color: MagnupColors.muted)),
            value: _articles,
            onChanged: (v) => setState(() => _articles = v),
          ),
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            title: Text(l10n.supportWidgetReplyTime),
            subtitle: Text(l10n.supportWidgetReplyTimeHelp, style: TextStyle(fontSize: 13, height: 1.35, color: MagnupColors.muted)),
            value: _replyTime,
            onChanged: (v) => setState(() => _replyTime = v),
          ),
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            title: Text(l10n.supportWidgetCalls),
            subtitle: Text(l10n.supportWidgetCallsHint, style: TextStyle(fontSize: 13, height: 1.35, color: MagnupColors.muted)),
            value: _calls,
            onChanged: (v) => setState(() => _calls = v),
          ),
          SwitchListTile(contentPadding: EdgeInsets.zero, title: Text(l10n.supportWidgetBranding), value: _branding, onChanged: (v) => setState(() => _branding = v)),
        ],
      );
}

class _TelegramDialog extends StatefulWidget {
  const _TelegramDialog();

  @override
  State<_TelegramDialog> createState() => _TelegramDialogState();
}

class _TelegramDialogState extends State<_TelegramDialog> {
  final _name = TextEditingController(text: 'Telegram');
  final _token = TextEditingController();

  @override
  void dispose() {
    _name.dispose();
    _token.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: l10n.supportAddTelegram,
        icon: channelIcon('telegram'),
        iconColor: _channelHue('telegram'),
        help: l10n.supportTelegramHelp,
        watch: [_name, _token],
        ready: () => _name.text.trim().isNotEmpty && _token.text.trim().isNotEmpty,
        onSave: () => Navigator.pop(context, {
          'name': _name.text.trim(),
          'secrets': {'token': _token.text.trim()},
        }),
        children: [
          TextField(controller: _name, maxLength: 80, decoration: InputDecoration(labelText: l10n.supportChannelName, counterText: '')),
          _SecretField(controller: _token, label: l10n.supportTelegramToken),
        ],
      );
}
