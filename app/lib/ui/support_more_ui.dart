// The support centre, sixth round (5.0, karar 0062): narrowing the list, one action on many
// conversations, notices, macros, own fields, how long things are kept, who sees a channel,
// signed customers. A part of support_ui.dart.

part of 'support_ui.dart';

/// A line across the list: the workspace is stopped, or over its plan.
class _Strip extends StatelessWidget {
  const _Strip({required this.icon, required this.text, required this.color});
  final IconData icon;
  final String text;
  final Color color;

  @override
  Widget build(BuildContext context) => Container(
        margin: const EdgeInsets.fromLTRB(12, 2, 12, 6),
        padding: const EdgeInsets.fromLTRB(12, 9, 12, 9),
        decoration: BoxDecoration(color: color.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(10)),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Icon(icon, size: 18, color: color),
          const SizedBox(width: 10),
          Expanded(child: Text(text, style: const TextStyle(fontSize: 13, height: 1.35))),
        ]),
      );
}

// ------------------------------------------------------------------ words filled in

/// The workspace's own fields as (`contact.key`, name).
List<(String, String)> _fieldWords(SupportData sp) => [for (final on in const ['contact', 'conversation']) for (final f in sp.fields(on)) ('$on.${f.key}', f.label)];

/// "Put in": the customer's name and the like, as `{{…}}` at the cursor.
class _Insert extends StatelessWidget {
  const _Insert({required this.into, required this.fields});
  final TextEditingController into;
  final List<(String, String)> fields;

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(l10n.supportInsertHelp, style: TextStyle(fontSize: 13, height: 1.4, color: MagnupColors.muted)),
        const SizedBox(height: 8),
        Wrap(spacing: 6, runSpacing: 6, children: [
          for (final (k, t) in [('contact.name', l10n.supportCustomerName), ('contact.first_name', l10n.supportInsertFirst), ('agent.name', l10n.supportInsertAgent), ('conversation.id', l10n.supportInsertNumber), ...fields])
            ActionChip(
              label: Text(t),
              onPressed: () {
                final s = into.selection.isValid ? into.selection : TextSelection.collapsed(offset: into.text.length);
                final v = '{{$k}}';
                into.value = TextEditingValue(text: into.text.replaceRange(s.start, s.end, v), selection: TextSelection.collapsed(offset: s.start + v.length));
              },
            ),
        ]),
      ]);
}

// ------------------------------------------------------------------ narrowing

class _FilterDialog extends StatefulWidget {
  const _FilterDialog({required this.session});
  final AccountSession session;

  @override
  State<_FilterDialog> createState() => _FilterDialogState();
}

class _FilterDialogState extends State<_FilterDialog> {
  SupportData get _sp => widget.session.support;
  late int? _team = _sp.byTeam, _inbox = _sp.byInbox;
  late String? _label = _sp.byLabel, _priority = _sp.byPriority;
  late bool _mentioned = _sp.mentioned;
  List<(String, int)> _labels = [];

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) async {
      if (!mounted) return;
      final (r, _) = await AppScope.read(context).supportApiCall(widget.session, 'support.labels', {});
      if (mounted && r != null) setState(() => _labels = [for (final l in supportMaps(r['labels'])) ('${l['label']}', l['count'] is int ? l['count'] as int : 0)]);
    });
  }

  Widget _pick<T>(String label, T? value, List<(T, String)> items, ValueChanged<T?> onChanged) => DropdownButtonFormField<T?>(
        key: ValueKey((label, value, items.length)),
        initialValue: items.any((x) => x.$1 == value) ? value : null,
        isExpanded: true,
        decoration: InputDecoration(labelText: label),
        items: [DropdownMenuItem<T?>(child: Text(l10n.supportEvery)), for (final (v, t) in items) DropdownMenuItem<T?>(value: v, child: Text(t, overflow: TextOverflow.ellipsis))],
        onChanged: (v) => setState(() => onChanged(v)),
      );

  void _apply() => _sp
    ..byTeam = _team
    ..byInbox = _inbox
    ..byLabel = _label
    ..byPriority = _priority
    ..mentioned = _mentioned;

  Future<void> _views(BuildContext context, List<Map<String, dynamic>> views) async {
    final err = await AppScope.read(context).supportSaveViews(widget.session, views);
    if (!mounted || !context.mounted) return;
    setState(() {});
    _toast(context, err);
  }

  /// What is chosen here, with the list's own "Mine / Unassigned / All" and state, under a name.
  Future<void> _keep(BuildContext context) async {
    final name = (await _nameDialog(context, l10n.supportSaveView, l10n.supportViewName, ''))?.trim() ?? '';
    if (name.isEmpty || !context.mounted) return;
    _apply();
    await _views(context, [..._sp.views, _sp.view(name)]);
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(l10n.supportNarrow),
        scrollable: true,
        content: SizedBox(
          width: 400,
          child: _Fields([
            _pick<int>(l10n.supportChannel, _inbox, [for (final i in _sp.inboxes) (i.id, i.name)], (v) => _inbox = v),
            if (_sp.teams.isNotEmpty) _pick<int>(l10n.supportTeam, _team, [for (final t in _sp.teams) (t.id, t.name)], (v) => _team = v),
            _pick<String>(l10n.supportPriority, _priority, [for (final p in const ['urgent', 'high', 'medium', 'low']) (p, l10n.supportPriorityName(p))], (v) => _priority = v),
            _pick<String>(l10n.supportLabel, _label, [for (final (l, n) in _labels) (l, '$l ($n)'), if (_label != null && !_labels.any((x) => x.$1 == _label)) (_label!, _label!)], (v) => _label = v),
            SwitchListTile(contentPadding: EdgeInsets.zero, value: _mentioned, onChanged: (v) => setState(() => _mentioned = v), title: Text(l10n.supportMentionsMe), subtitle: Text(l10n.supportMentionsMeHelp)),
            if (_sp.views.length < 20)
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: TextButton.icon(icon: const Icon(Icons.bookmark_add_outlined, size: 18), label: Text(l10n.supportSaveView), onPressed: () => _keep(context)),
              ),
            for (final v in _sp.views)
              Row(children: [
                Icon(Icons.bookmark_outline, size: 18, color: MagnupColors.muted),
                const SizedBox(width: 10),
                Expanded(child: Text('${v['name']}', maxLines: 1, overflow: TextOverflow.ellipsis)),
                IconButton(
                  tooltip: l10n.commonRemove,
                  icon: Icon(Icons.delete_outline, size: 19, color: MagnupColors.muted),
                  onPressed: () => _views(context, [for (final x in _sp.views) if (x['name'] != v['name']) x]),
                ),
              ]),
          ]),
        ),
        actions: [
          TextButton(
            onPressed: () => setState(() {
              _team = _inbox = null;
              _label = _priority = null;
              _mentioned = false;
            }),
            child: Text(l10n.supportNarrowClear),
          ),
          FilledButton(
            onPressed: () {
              _apply();
              Navigator.pop(context, true);
            },
            child: Text(l10n.supportNarrowApply),
          ),
        ],
      );
}

// ------------------------------------------------------------------ many at once

class _BulkBar extends StatelessWidget {
  const _BulkBar({required this.session});
  final AccountSession session;

  Future<void> _run(BuildContext context, String what, Map<String, dynamic> p) async {
    final n = session.support.chosen?.length ?? 0;
    final err = await AppScope.read(context).supportBulk(session, what, p);
    if (!context.mounted) return;
    err == null ? _say(context, l10n.supportBulkDone(n)) : _toast(context, err);
  }

  Future<void> _assign(BuildContext context) async {
    final people = session.support.members.where((m) => supportRank(m.role) >= supportRank('agent'));
    final who = await _choose<String>(context, l10n.supportAssign, null, [
      ('', l10n.supportNobody, _IconTile(Icons.person_off_outlined, color: MagnupColors.muted)),
      for (final m in people) (m.user, '${m.shown} (@${m.user})', _Initial(name: m.shown, size: 34)),
    ]);
    if (who != null && context.mounted) await _run(context, 'assign', {'user': who.isEmpty ? null : who});
  }

  Future<void> _priority(BuildContext context) async {
    final p = await _choose<String>(context, l10n.supportPriority, null, [
      for (final x in const ['urgent', 'high', 'medium', 'low', 'none']) (x, l10n.supportPriorityName(x), Icon(x == 'none' ? Icons.outlined_flag : Icons.flag, size: 20, color: _priorityColor(x))),
    ]);
    if (p != null && context.mounted) await _run(context, 'priority', {'priority': p});
  }

  Future<void> _label(BuildContext context) async {
    final t = await _nameDialog(context, l10n.supportAddLabel, l10n.supportLabel, '');
    if (t != null && t.trim().isNotEmpty && context.mounted) await _run(context, 'labels', {'add': [t.trim()]});
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.read(context);
    final sp = session.support;
    final chosen = sp.chosen ?? const <int>{};
    final all = sp.convs.isNotEmpty && sp.convs.every((c) => chosen.contains(c.id));
    Widget act(IconData i, String t, Future<void> Function() f) => IconButton(tooltip: t, icon: Icon(i, size: 21), onPressed: chosen.isEmpty ? null : f);
    return Container(
      color: MagnupColors.accent.withValues(alpha: 0.10),
      padding: const EdgeInsets.fromLTRB(4, 6, 4, 4),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          IconButton(tooltip: l10n.commonClose, icon: const Icon(Icons.close, size: 20), onPressed: () => app.supportChoose(session, null)),
          Expanded(child: Text(l10n.supportChosen(chosen.length), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w700))),
          Flexible(
            child: TextButton(
              onPressed: () => app.supportChoose(session, all ? {} : {for (final c in sp.convs) c.id}),
              child: Text(all ? l10n.supportChooseNone : l10n.supportChooseAll, maxLines: 1, overflow: TextOverflow.ellipsis),
            ),
          ),
        ]),
        Wrap(alignment: WrapAlignment.spaceEvenly, children: [
          act(Icons.check_circle_outline, l10n.supportResolve, () => _run(context, 'status', {'status': 'resolved'})),
          act(Icons.replay, l10n.supportReopen, () => _run(context, 'status', {'status': 'open'})),
          act(Icons.person_add_alt, l10n.supportAssign, () => _assign(context)),
          act(Icons.flag_outlined, l10n.supportPriority, () => _priority(context)),
          act(Icons.label_outline, l10n.supportAddLabel, () => _label(context)),
          act(Icons.mark_email_read_outlined, l10n.supportMarkRead, () => _run(context, 'read', {})),
        ]),
      ]),
    );
  }
}

// ------------------------------------------------------------------ what I am told

class _NoticesDialog extends StatelessWidget {
  const _NoticesDialog({required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final sp = session.support;
    Widget row(String k, String title, String help) => SwitchListTile(
          contentPadding: EdgeInsets.zero,
          value: sp.wants(k),
          onChanged: (v) async {
            final app = AppScope.read(context);
            sp.notify = {...sp.notify, k: v};
            app.changed();
            final (r, err) = await app.supportApiCall(session, 'support.member.notify', {k: v});
            if (r == null) {
              sp.notify = {...sp.notify, k: !v};
              app.changed();
              if (context.mounted) _toast(context, err);
            }
          },
          title: Text(title),
          subtitle: Text(help),
        );
    return AlertDialog(
      title: Text(l10n.supportNotices),
      scrollable: true,
      content: SizedBox(
        width: 420,
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          row('new', l10n.supportNoticeNew, l10n.supportNoticeNewHelp),
          row('reply', l10n.supportNoticeReply, l10n.supportNoticeReplyHelp),
          row('mention', l10n.supportNoticeMention, l10n.supportNoticeMentionHelp),
          row('sla', l10n.supportNoticeSla, l10n.supportNoticeSlaHelp),
        ]),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose))],
    );
  }
}

// ------------------------------------------------------------------ macros

class _MacrosPane extends StatelessWidget {
  const _MacrosPane({required this.session, required this.wide});
  final AccountSession session;
  final bool wide;

  Future<void> _edit(BuildContext context, SupportMacro? m) async {
    final r = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _RuleEditor(session: session, macro: m, forMacro: true));
    if (r != null && context.mounted) await _do(context, session, 'support.macro.save', {if (m != null) 'macro': m.id, ...r});
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final list = session.support.macros;
    return _Pane(
      sec: _Sec.macros,
      wide: wide,
      action: FilledButton.icon(icon: const Icon(Icons.add, size: 18), label: Text(l10n.supportAddMacro), onPressed: () => _edit(context, null)),
      children: [
        _Group(children: [
          if (list.isEmpty) _Nothing(icon: Icons.playlist_play, text: l10n.supportMacrosEmpty),
          for (final m in list)
            _Line(
              title: m.name,
              subtitle: [for (final a in m.actions) l10n.supportActionName('${a['type']}')].join(' → '),
              onTap: () => _edit(context, m),
              trailing: [
                IconButton(
                  tooltip: l10n.commonRemove,
                  icon: Icon(Icons.delete_outline, size: 19, color: MagnupColors.muted),
                  onPressed: () async {
                    if (await _confirm(context, l10n.supportDeleteMacro, l10n.supportDeleteMacroText(m.name)) && context.mounted) await _do(context, session, 'support.macro.delete', {'macro': m.id});
                  },
                ),
              ],
            ),
        ]),
      ],
    );
  }
}

// ------------------------------------------------------------------ own fields

/// A field's key, made from its name once ("Member no" → member_no).
String supportFieldKey(String label, Iterable<String> taken) {
  const from = '\u00e7\u011f\u0131\u00f6\u015f\u00fc\u00e2\u00ee\u00fb\u00e9\u00e8\u00e1\u00e0\u00f1\u00e4\u00df', to = 'cgiosuaiueeaanas';
  final b = StringBuffer();
  for (final ch in label.toLowerCase().replaceAll('i\u0307', 'i').split('')) {
    final i = from.indexOf(ch);
    b.write(i >= 0 ? to[i] : (RegExp('[a-z0-9]').hasMatch(ch) ? ch : '_'));
  }
  var k = b.toString().replaceAll(RegExp('_+'), '_').replaceAll(RegExp(r'^_|_$'), '');
  if (k.isEmpty) k = 'field';
  if (k.length > 34) k = k.substring(0, 34);
  var out = k;
  for (var n = 2; taken.contains(out); n++) {
    out = '${k}_$n';
  }
  return out;
}

/// A field type in words ("number" and "date" are words of the message format itself).
String _fieldKind(String t) => l10n.supportFieldType(switch (t) { 'number' => 'amount', 'date' => 'day', _ => t });

class _FieldsPane extends StatelessWidget {
  const _FieldsPane({required this.session, required this.wide});
  final AccountSession session;
  final bool wide;

  List<SupportField> get _all => [for (final f in supportMaps(session.support.ws?.settings['fields'])) SupportField.fromJson(f)];

  Future<void> _save(BuildContext context, List<SupportField> list) async {
    final err = await AppScope.read(context).supportSaveSettings(session, {'fields': [for (final f in list) f.toJson()]});
    if (context.mounted) err == null ? _say(context, l10n.supportSaved) : _toast(context, err);
  }

  Future<void> _edit(BuildContext context, String on, SupportField? f) async {
    final all = _all;
    final r = await showDialog<SupportField>(context: context, builder: (_) => _FieldDialog(on: on, field: f, taken: [for (final x in all) if (x.on == on) x.key]));
    if (r == null || !context.mounted) return;
    await _save(context, f == null ? [...all, r] : [for (final x in all) x.on == f.on && x.key == f.key ? r : x]);
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final all = _all;
    Widget group(String on, String title, String hint, String empty) => _Group(
          title: title,
          hint: hint,
          padding: const EdgeInsets.only(top: 10),
          trailing: IconButton(tooltip: l10n.supportAddField, icon: Icon(Icons.add, color: MagnupColors.accent), onPressed: () => _edit(context, on, null)),
          children: [
            if (!all.any((f) => f.on == on)) _Nothing(icon: Icons.text_fields, text: empty),
            for (final f in all)
              if (f.on == on)
                _Line(
                  title: f.label,
                  subtitle: [_fieldKind(f.type), if (f.options.isNotEmpty) f.options.join(', ')].join(' · '),
                  onTap: () => _edit(context, on, f),
                  trailing: [
                    IconButton(
                      tooltip: l10n.commonRemove,
                      icon: Icon(Icons.delete_outline, size: 19, color: MagnupColors.muted),
                      onPressed: () async {
                        if (await _confirm(context, l10n.supportDeleteField, l10n.supportDeleteFieldText(f.label)) && context.mounted) await _save(context, [for (final x in all) if (x.on != f.on || x.key != f.key) x]);
                      },
                    ),
                  ],
                ),
          ],
        );
    return _Pane(sec: _Sec.fields, wide: wide, children: [
      group('contact', l10n.supportFieldsContact, l10n.supportFieldsContactHint, l10n.supportFieldsContactEmpty),
      group('conversation', l10n.supportFieldsConv, l10n.supportFieldsConvHint, l10n.supportFieldsConvEmpty),
    ]);
  }
}

class _FieldDialog extends StatefulWidget {
  const _FieldDialog({required this.on, required this.taken, this.field});
  final String on;
  final List<String> taken;
  final SupportField? field;

  @override
  State<_FieldDialog> createState() => _FieldDialogState();
}

class _FieldDialogState extends State<_FieldDialog> {
  late final _label = TextEditingController(text: widget.field?.label);
  late final _options = TextEditingController(text: widget.field?.options.join('\n'));
  late String _type = widget.field?.type ?? 'text';

  List<String> get _opts => {for (final o in _options.text.split('\n')) if (o.trim().isNotEmpty) o.trim()}.take(50).toList();

  @override
  void dispose() {
    _label.dispose();
    _options.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: widget.field == null ? l10n.supportAddField : l10n.supportEditField,
        icon: Icons.text_fields,
        watch: [_label, _options],
        ready: () => _label.text.trim().isNotEmpty && (_type != 'list' || _opts.isNotEmpty),
        onSave: () => Navigator.pop(context, SupportField(widget.field?.key ?? supportFieldKey(_label.text.trim(), widget.taken), _label.text.trim(), widget.on, _type, _opts)),
        children: [
          TextField(controller: _label, autofocus: true, maxLength: 40, decoration: InputDecoration(labelText: l10n.supportFieldName, counterText: '')),
          DropdownButtonFormField<String>(
            initialValue: _type,
            isExpanded: true,
            decoration: InputDecoration(labelText: l10n.supportFieldKind, helperText: widget.field == null ? null : l10n.supportFieldKindFixed),
            items: [for (final t in const ['text', 'number', 'date', 'list', 'check']) DropdownMenuItem(value: t, child: Text(_fieldKind(t)))],
            // What is already written in it would no longer fit.
            onChanged: widget.field != null ? null : (v) => setState(() => _type = v ?? _type),
          ),
          if (_type == 'list')
            TextField(controller: _options, minLines: 3, maxLines: 8, decoration: InputDecoration(labelText: l10n.supportFieldOptions, helperText: l10n.supportFieldOptionsHelp, alignLabelWithHint: true)),
        ],
      );
}

// ------------------------------------------------------------------ how long it is kept

class _PrivacyPane extends StatefulWidget {
  const _PrivacyPane({required this.session, required this.wide, required this.onDirty});
  final AccountSession session;
  final bool wide;
  final ValueChanged<bool> onDirty;

  @override
  State<_PrivacyPane> createState() => _PrivacyPaneState();
}

class _PrivacyPaneState extends State<_PrivacyPane> {
  static const _usual = [0, 90, 180, 365, 730, 1825];
  late int _saved = _read();
  late int _days = _saved;
  bool _saving = false;

  int _read() {
    final d = widget.session.support.ws?.settings['keep_days'];
    return d is int ? d : 0;
  }

  String _name(int d) => d == 0 ? l10n.supportKeepForever : (d >= 365 && d % 365 == 0 ? l10n.supportKeepYears(d ~/ 365) : l10n.supportKeepDays(d));

  void _set(int d) {
    setState(() => _days = d);
    widget.onDirty(_days != _saved);
  }

  Future<void> _save() async {
    if (_days != 0 && (_saved == 0 || _days < _saved) && !await _confirm(context, l10n.supportKeepTitle, l10n.supportKeepConfirm(_name(_days)), action: l10n.supportKeepDo)) return;
    if (!mounted) return;
    setState(() => _saving = true);
    final err = await AppScope.read(context).supportSaveSettings(widget.session, {'keep_days': _days});
    if (!mounted) return;
    setState(() {
      _saving = false;
      if (err == null) _saved = _days;
    });
    widget.onDirty(_days != _saved);
    err == null ? _say(context, l10n.supportSaved) : _toast(context, err);
  }

  @override
  Widget build(BuildContext context) => _Pane(
        sec: _Sec.privacy,
        wide: widget.wide,
        footer: _days == _saved ? null : _SaveBar(onUndo: () => _set(_saved), onSave: _saving ? null : _save),
        children: [
          _Group(title: l10n.supportKeepTitle, hint: l10n.supportKeepHint, padding: const EdgeInsets.symmetric(vertical: 8), divided: false, children: [
            RadioGroup<int>(
              groupValue: _days,
              onChanged: (v) => _set(v ?? _days),
              child: Column(children: [for (final d in {..._usual, _saved}.toList()..sort()) RadioListTile<int>(value: d, title: Text(_name(d)))]),
            ),
          ]),
          _Group(title: l10n.supportPrivacyRequests, padding: const EdgeInsets.fromLTRB(16, 8, 16, 16), children: [
            Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(l10n.supportPrivacyRequestsText, style: TextStyle(fontSize: 13.5, height: 1.45, color: MagnupColors.muted)),
              const SizedBox(height: 12),
              OutlinedButton.icon(
                icon: const Icon(Icons.people_alt_outlined, size: 18),
                label: Text(l10n.supportCustomers),
                onPressed: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => _CustomersPage(session: widget.session))),
              ),
            ]),
          ]),
        ],
      );
}

// ------------------------------------------------------------------ a channel: who sees it

class _AccessDialog extends StatefulWidget {
  const _AccessDialog({required this.session, required this.inbox});
  final AccountSession session;
  final SupportInbox inbox;

  @override
  State<_AccessDialog> createState() => _AccessDialogState();
}

class _AccessDialogState extends State<_AccessDialog> {
  late bool _some = widget.inbox.restricted;
  late final Set<String> _users = {...widget.inbox.accessUsers};
  late final Set<int> _teams = {...widget.inbox.accessTeams};

  @override
  Widget build(BuildContext context) {
    final sp = widget.session.support;
    final people = [for (final m in sp.members) if (supportRank(m.role) < supportRank('admin')) m];
    return AlertDialog(
      title: Text(l10n.supportAccessOf(widget.inbox.name)),
      scrollable: true,
      content: SizedBox(
        width: 440,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          RadioGroup<bool>(
            groupValue: _some,
            onChanged: (v) => setState(() => _some = v ?? _some),
            child: Column(children: [
              RadioListTile<bool>(contentPadding: EdgeInsets.zero, value: false, title: Text(l10n.supportAccessAll)),
              RadioListTile<bool>(contentPadding: EdgeInsets.zero, value: true, title: Text(l10n.supportAccessSome), subtitle: Text(l10n.supportAccessSomeHelp)),
            ]),
          ),
          if (_some) ...[
            const SizedBox(height: 6),
            if (people.isEmpty && sp.teams.isEmpty) _Nothing(icon: Icons.groups_outlined, text: l10n.supportAccessNobody),
            for (final t in sp.teams)
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                value: _teams.contains(t.id),
                secondary: _IconTile(Icons.groups_outlined, color: MagnupColors.accent),
                title: Text(t.name),
                onChanged: (v) => setState(() => v == true ? _teams.add(t.id) : _teams.remove(t.id)),
              ),
            for (final m in people)
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                value: _users.contains(m.user),
                secondary: _Initial(name: m.shown, size: 34),
                title: Text(m.shown),
                subtitle: Text('@${m.user}'),
                onChanged: (v) => setState(() => v == true ? _users.add(m.user) : _users.remove(m.user)),
              ),
          ],
        ]),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
        FilledButton(onPressed: () => Navigator.pop(context, <String, dynamic>{'restricted': _some, if (_some) 'users': [..._users], if (_some) 'teams': [..._teams]}), child: Text(l10n.commonSave)),
      ],
    );
  }
}

// ------------------------------------------------------------------ signed customers

/// Turns the site's signing on, and shows the secret, once.
class _IdentityDialog extends StatefulWidget {
  const _IdentityDialog({required this.session, required this.inbox});
  final AccountSession session;
  final SupportInbox inbox;

  @override
  State<_IdentityDialog> createState() => _IdentityDialogState();
}

class _IdentityDialogState extends State<_IdentityDialog> {
  String? _secret;
  late bool _on = widget.inbox.identity;
  bool _busy = false;

  static const _sample = '''<?php
\$secret = getenv("MAGNUP_SECRET");
\$id = "42"; \$email = "alice@example.com"; \$name = "Alice";
\$exp = time() + 3600;
\$hash = hash_hmac("sha256", "\$id\\n\$email\\n\$name\\n\$exp", \$secret);
?>
<script>
window.magnupIdentity = <?= json_encode(compact("id", "email", "name", "exp", "hash"), JSON_HEX_TAG) ?>;
</script>''';

  Future<void> _new({bool off = false}) async {
    if (_on && !await _confirm(context, off ? l10n.supportIdentityOff : l10n.supportIdentityRenew, off ? l10n.supportIdentityOffText : l10n.supportIdentityRenewText, action: off ? l10n.supportIdentityOff : l10n.supportIdentityRenew)) return;
    if (!mounted) return;
    setState(() => _busy = true);
    final (r, err) = await AppScope.read(context).supportApiCall(widget.session, 'support.identity.new', {'inbox': widget.inbox.id, if (off) 'off': true});
    if (!mounted) return;
    setState(() {
      _busy = false;
      if (r != null) {
        _on = !off;
        _secret = r['secret'] is String ? r['secret'] as String : null;
      }
    });
    _toast(context, err);
  }

  Widget _code(String text) => Container(
        padding: const EdgeInsets.fromLTRB(14, 10, 4, 10),
        decoration: BoxDecoration(color: MagnupColors.bg, borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border)),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Expanded(child: SelectableText(text, style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 12.5, height: 1.5))),
          IconButton(
            tooltip: l10n.commonCopy,
            icon: const Icon(Icons.copy, size: 17),
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: text));
              if (mounted) _say(context, l10n.supportSnippetCopied);
            },
          ),
        ]),
      );

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(l10n.supportIdentity),
        scrollable: true,
        content: SizedBox(
          width: 520,
          child: _Fields([
            Text(l10n.supportIdentityHelp, style: TextStyle(fontSize: 13.5, height: 1.45, color: MagnupColors.muted)),
            if (_secret case final s?) ...[
              Text(l10n.supportIdentityOnce, style: const TextStyle(fontWeight: FontWeight.w700)),
              _code(s),
            ] else
              Align(alignment: AlignmentDirectional.centerStart, child: _Tag(_on ? l10n.supportIdentityIsOn : l10n.supportIdentityIsOff, color: _on ? MagnupColors.online : MagnupColors.muted, icon: _on ? Icons.verified_outlined : Icons.do_not_disturb_on_outlined)),
            if (_on) ...[Text(l10n.supportIdentitySample, style: TextStyle(fontSize: 13.5, height: 1.45, color: MagnupColors.muted)), _code(_sample)],
          ]),
        ),
        actions: [
          if (_on && _secret == null) TextButton(onPressed: _busy ? null : () => _new(off: true), child: Text(l10n.supportIdentityOff, style: TextStyle(color: MagnupColors.danger))),
          if (_secret == null) FilledButton(onPressed: _busy ? null : _new, child: Text(_on ? l10n.supportIdentityRenew : l10n.supportIdentityStart)),
          TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose)),
        ],
      );
}
