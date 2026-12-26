// Teams and automation rules in the support centre's manage window (5.0 K5b, PROTOCOL §41
// **Automation rules**). A part of support_ui.dart: it shares its helpers.

part of 'support_ui.dart';

const _triggers = ['conv.created', 'msg.in', 'conv.waiting', 'conv.status', 'conv.assigned', 'sla.missed'];
const _condFields = ['text', 'subject', 'email', 'inbox', 'channel', 'priority', 'status', 'hours', 'label', 'assignee', 'team', 'attr'];
/// What a macro may do: what the person running it could do by hand.
const _macroTypes = ['assign', 'team', 'label_add', 'label_remove', 'priority', 'status', 'text', 'reply', 'note'];
const _actionTypes = ['assign', 'team', 'label_add', 'label_remove', 'priority', 'status', 'reply', 'note', 'email', 'webhook', 'ai'];
const _priorities = ['none', 'low', 'medium', 'high', 'urgent'];
const _statuses = ['open', 'pending', 'snoozed', 'resolved'];

List<String> _opsFor(String field) => switch (field) {
      'text' || 'subject' => const ['contains', 'not_contains', 'matches'],
      'email' => const ['contains', 'not_contains', 'ends_with'],
      'inbox' || 'channel' || 'priority' || 'status' => const ['in', 'not_in'],
      'team' => const ['in', 'not_in', 'is'],
      'label' => const ['has', 'not_has'],
      'attr' => const ['is', 'is_not', 'set', 'not_set'],
      _ => const ['is'],
    };

/// A fresh value for a field and operator, as the server expects it.
Object _blankValue(String field, String op) => switch ((field, op)) {
      ('hours', _) => 'open',
      ('assignee', _) || ('team', 'is') => 'none',
      (_, 'matches') || ('label', _) || ('attr', _) => '',
      _ => <Object>[],
    };

List<String> _words(String s) => [for (final w in s.split(',')) if (w.trim().isNotEmpty) w.trim()];

// ------------------------------------------------------------------ teams

class _TeamsPane extends StatelessWidget {
  const _TeamsPane({required this.session, required this.wide});
  final AccountSession session;
  final bool wide;

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final sp = session.support;
    Future<void> call(String m, Map<String, dynamic> p) async {
      if (context.mounted) await _do(context, session, m, p);
    }

    Future<void> members(SupportTeam t) async {
      final picked = await showDialog<List<String>>(context: context, builder: (_) => _TeamMembersDialog(team: t, members: sp.members));
      if (picked != null) await call('support.team.members', {'team': t.id, 'users': picked});
    }

    return _Pane(
      sec: _Sec.teams,
      wide: wide,
      action: FilledButton.icon(
        icon: const Icon(Icons.group_add_outlined, size: 18),
        label: Text(l10n.supportAddTeam),
        onPressed: () async {
          final n = await _nameDialog(context, l10n.supportAddTeam, l10n.supportTeamName, '');
          if (n != null && n.trim().isNotEmpty) await call('support.team.create', {'name': n.trim()});
        },
      ),
      children: [
        _Group(children: [
          if (sp.teams.isEmpty) _Nothing(icon: Icons.groups_outlined, text: l10n.supportTeamsEmpty),
          for (final t in sp.teams)
            _Line(
              leading: _IconTile(Icons.groups_outlined, color: _hueOf(t.name)),
              title: t.name,
              subtitle: t.members.isEmpty ? l10n.supportTeamEmpty : t.members.map((m) => '@$m').join(', '),
              onTap: () => members(t),
              trailing: [
                PopupMenuButton<String>(
                  tooltip: l10n.supportMore,
                  onSelected: (v) async {
                    switch (v) {
                      case 'members':
                        await members(t);
                      case 'rename':
                        final n = await _nameDialog(context, l10n.supportRenameTeam, l10n.supportTeamName, t.name);
                        if (n != null && n.trim().isNotEmpty && n.trim() != t.name) await call('support.team.update', {'team': t.id, 'name': n.trim()});
                      case 'delete':
                        if (await _confirm(context, l10n.supportDeleteTeam, l10n.supportDeleteTeamBody(t.name))) await call('support.team.delete', {'team': t.id});
                    }
                  },
                  itemBuilder: (_) => [
                    PopupMenuItem(value: 'members', child: Text(l10n.supportTeamMembers)),
                    PopupMenuItem(value: 'rename', child: Text(l10n.supportRenameTeam)),
                    const PopupMenuDivider(),
                    PopupMenuItem(value: 'delete', child: Text(l10n.supportDeleteTeam, style: TextStyle(color: MagnupColors.danger))),
                  ],
                ),
              ],
            ),
        ]),
      ],
    );
  }
}

class _TeamMembersDialog extends StatefulWidget {
  const _TeamMembersDialog({required this.team, required this.members});
  final SupportTeam team;
  final List<SupportMember> members;

  @override
  State<_TeamMembersDialog> createState() => _TeamMembersDialogState();
}

class _TeamMembersDialogState extends State<_TeamMembersDialog> {
  late final Set<String> _on = {...widget.team.members};

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(widget.team.name),
        scrollable: true,
        content: SizedBox(width: 400, child: Column(mainAxisSize: MainAxisSize.min, children: [
          for (final m in widget.members.where((m) => m.role != 'viewer'))
            CheckboxListTile(
              contentPadding: EdgeInsets.zero,
              secondary: _Initial(name: m.shown, size: 34),
              value: _on.contains(m.user),
              title: Text(m.shown),
              subtitle: Text('@${m.user}'),
              onChanged: (v) => setState(() => v == true ? _on.add(m.user) : _on.remove(m.user)),
            ),
        ])),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(context, _on.toList()..sort()), child: Text(l10n.commonSave)),
        ],
      );
}

Future<String?> _nameDialog(BuildContext context, String title, String label, String initial) => _askText(context, title, label, text: initial);

Future<bool> _confirm(BuildContext context, String title, String body, {String? action}) async =>
    await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(title),
        content: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 400), child: Text(body, style: const TextStyle(height: 1.45))),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger, foregroundColor: Colors.white), onPressed: () => Navigator.pop(ctx, true), child: Text(action ?? l10n.commonRemove)),
        ],
      ),
    ) ==
    true;

// ------------------------------------------------------------------ rules: the list

/// A wide window on a desktop, the whole screen on a phone.
Widget _bigDialog(BuildContext context, {required String title, required Widget body, required List<Widget> actions}) {
  if (MediaQuery.sizeOf(context).width < 640) {
    return Dialog.fullscreen(
      child: Scaffold(
        appBar: AppBar(title: Text(title), automaticallyImplyLeading: false, leading: IconButton(tooltip: l10n.commonClose, icon: const Icon(Icons.close), onPressed: () => Navigator.pop(context))),
        body: SafeArea(child: Padding(padding: const EdgeInsets.fromLTRB(16, 12, 16, 0), child: body)),
        bottomNavigationBar: SafeArea(child: Padding(padding: const EdgeInsets.fromLTRB(16, 8, 16, 12), child: Wrap(alignment: WrapAlignment.end, spacing: 8, runSpacing: 8, children: actions))),
      ),
    );
  }
  return AlertDialog(title: Text(title), content: SizedBox(width: 640, height: MediaQuery.sizeOf(context).height * 0.72, child: body), actions: actions);
}

class _RulesPane extends StatefulWidget {
  const _RulesPane({required this.session, required this.wide});
  final AccountSession session;
  final bool wide;

  @override
  State<_RulesPane> createState() => _RulesPaneState();
}

class _RulesPaneState extends State<_RulesPane> {
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final app = AppScope.read(context);
    // The webhooks too: a rule may call one.
    final (err, _) = await (app.supportLoadRules(widget.session), app.supportLoadApi(widget.session)).wait;
    if (mounted) setState(() => _error = err);
  }

  Future<void> _call(String m, Map<String, dynamic> p) async {
    final app = AppScope.read(context);
    final err = await app.supportCall(widget.session, m, p);
    if (!mounted) return;
    _toast(context, err);
    if (err == null) await _load();
  }

  Future<void> _edit(SupportRule? rule) async {
    final r = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _RuleEditor(session: widget.session, rule: rule));
    if (r == null) return;
    await _call(rule == null ? 'support.rule.create' : 'support.rule.update', {if (rule != null) 'rule': rule.id, ...r});
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final rules = widget.session.support.rules;
    return _Pane(
      sec: _Sec.rules,
      wide: widget.wide,
      hint: l10n.supportRulesHint,
      action: FilledButton.icon(icon: const Icon(Icons.add, size: 18), label: Text(l10n.supportAddRule), onPressed: rules == null ? null : () => _edit(null)),
      children: [
        if (rules == null)
          Padding(padding: const EdgeInsets.all(40), child: Center(child: _error != null ? Text(_error!, style: TextStyle(color: MagnupColors.danger)) : const CircularProgressIndicator()))
        else if (rules.isEmpty)
          _Group(children: [_Nothing(icon: Icons.auto_mode, text: l10n.supportRulesEmpty)])
        else
          for (final (i, r) in rules.indexed) _ruleTile(r, i, rules),
      ],
    );
  }

  Widget _ruleTile(SupportRule r, int i, List<SupportRule> all) {
    final actions = r.actions.map((a) => l10n.supportActionName('${a['type']}')).toSet().join(', ');
    return Card(
      margin: const EdgeInsets.only(bottom: 10),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: () => _edit(r),
        child: Padding(
        padding: const EdgeInsets.fromLTRB(14, 6, 4, 14),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Row(children: [
            // The order they run in.
            Container(
              width: 26,
              height: 26,
              alignment: Alignment.center,
              decoration: BoxDecoration(color: (r.enabled ? MagnupColors.accent : MagnupColors.muted).withValues(alpha: 0.14), borderRadius: BorderRadius.circular(8)),
              child: Text('${i + 1}', style: TextStyle(fontSize: 12.5, fontWeight: FontWeight.w700, color: r.enabled ? MagnupColors.accent : MagnupColors.muted)),
            ),
            const SizedBox(width: 12),
            Expanded(child: Text(r.name, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(fontWeight: FontWeight.w700, fontSize: 15, color: r.enabled ? null : MagnupColors.muted))),
            const SizedBox(width: 8),
          Switch(value: r.enabled, onChanged: (v) => _call('support.rule.update', {'rule': r.id, 'enabled': v})),
          PopupMenuButton<String>(
            tooltip: l10n.supportMore,
            onSelected: (v) async {
              final ids = all.map((x) => x.id).toList();
              switch (v) {
                case 'edit':
                  await _edit(r);
                case 'runs':
                  await showDialog<void>(context: context, builder: (_) => _RunsDialog(session: widget.session, rule: r));
                case 'up' || 'down':
                  final j = v == 'up' ? i - 1 : i + 1;
                  ids[i] = ids[j];
                  ids[j] = r.id;
                  await _call('support.rule.order', {'rules': ids});
                case 'delete':
                  if (await _confirm(context, l10n.supportDeleteRule, l10n.supportDeleteRuleBody(r.name))) await _call('support.rule.delete', {'rule': r.id});
              }
            },
            itemBuilder: (_) => [
              PopupMenuItem(value: 'edit', child: Text(l10n.supportEditRule)),
              PopupMenuItem(value: 'runs', child: Text(l10n.supportRuleRuns)),
              if (i > 0) PopupMenuItem(value: 'up', child: Text(l10n.supportMoveUp)),
              if (i < all.length - 1) PopupMenuItem(value: 'down', child: Text(l10n.supportMoveDown)),
              const PopupMenuDivider(),
              PopupMenuItem(value: 'delete', child: Text(l10n.supportDeleteRule, style: TextStyle(color: MagnupColors.danger))),
            ],
          ),
          ]),
          Padding(
            padding: const EdgeInsets.only(left: 38, right: 12),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(
                [l10n.supportTriggerName(r.trigger.replaceAll('.', '_')), if (r.conditions.isNotEmpty) l10n.supportRuleConditions(r.conditions.length)].join(' · '),
                style: TextStyle(fontSize: 13, color: MagnupColors.muted),
              ),
              Text('→ $actions', style: const TextStyle(fontSize: 13, height: 1.45)),
              if (r.runs > 0)
                Padding(
                  padding: const EdgeInsets.only(top: 3),
                  child: Text(l10n.supportRuleRan(r.runs, r.lastRun == null ? '' : _when(r.lastRun!)), style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
                ),
            ]),
          ),
        ]),
        ),
      ),
    );
  }
}

class _RunsDialog extends StatefulWidget {
  const _RunsDialog({required this.session, required this.rule});
  final AccountSession session;
  final SupportRule rule;

  @override
  State<_RunsDialog> createState() => _RunsDialogState();
}

class _RunsDialogState extends State<_RunsDialog> {
  List<SupportRuleRun>? _runs;
  bool _failed = false;

  @override
  void initState() {
    super.initState();
    AppScope.read(context).supportRuleRuns(widget.session, widget.rule.id).then((r) {
      if (mounted) setState(() => r == null ? _failed = true : _runs = r);
    });
  }

  @override
  Widget build(BuildContext context) {
    final runs = _runs;
    return AlertDialog(
      title: Text(l10n.supportRuleRunsOf(widget.rule.name)),
      scrollable: true,
      content: SizedBox(
        width: 480,
        child: runs == null
            ? Center(child: _failed ? Text(l10n.supportRuleRunsFailed) : const CircularProgressIndicator())
            : runs.isEmpty
                ? Text(l10n.supportRuleRunsEmpty)
                : Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                    for (final r in runs)
                      Padding(
                        padding: const EdgeInsets.only(bottom: 10),
                        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                          Text('${_when(r.at)} · ${r.conversation == null ? l10n.supportRuleConvGone : l10n.supportRuleConv(r.conversation!)}',
                              style: const TextStyle(fontWeight: FontWeight.w600)),
                          if (r.limited)
                            Text(l10n.supportRuleLimited, style: TextStyle(color: MagnupColors.warning, fontSize: 13))
                          else
                            for (final (type, skipped) in r.actions)
                              Row(children: [
                                Icon(skipped == null ? Icons.check : Icons.remove, size: 15, color: skipped == null ? MagnupColors.accent : MagnupColors.muted),
                                const SizedBox(width: 6),
                                Flexible(
                                  child: Text(
                                    skipped == null ? l10n.supportActionName(type) : '${l10n.supportActionName(type)}: ${l10n.supportSkipReason(skipped)}',
                                    style: TextStyle(fontSize: 13, color: skipped == null ? null : MagnupColors.muted),
                                  ),
                                ),
                              ]),
                        ]),
                      ),
                  ]),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose))],
    );
  }
}

// ------------------------------------------------------------------ rules: the editor

class _RuleEditor extends StatefulWidget {
  const _RuleEditor({required this.session, this.rule, this.macro, this.forMacro = false});
  final AccountSession session;
  final SupportRule? rule;

  /// A macro instead: a name and what it does, nothing on when.
  final SupportMacro? macro;
  final bool forMacro;

  @override
  State<_RuleEditor> createState() => _RuleEditorState();
}

class _RuleEditorState extends State<_RuleEditor> {
  late final _name = TextEditingController(text: widget.rule?.name ?? widget.macro?.name ?? '');
  late String _trigger = widget.rule?.trigger ?? 'conv.created';
  late bool _any = widget.rule?.any ?? false;
  late final _after = TextEditingController(text: '${widget.rule?.after ?? 15}');
  late bool _stop = widget.rule?.stop ?? false;
  // Edited in place; text fields keep their own controllers, keyed by the map.
  late final List<Map<String, dynamic>> _conds = [for (final c in widget.rule?.conditions ?? const <Map<String, dynamic>>[]) {...c}];
  late final List<Map<String, dynamic>> _acts = [for (final a in widget.rule?.actions ?? widget.macro?.actions ?? const <Map<String, dynamic>>[]) {...a}];
  final Map<Map<String, dynamic>, TextEditingController> _text = {};
  String? _problem;

  SupportData get _sp => widget.session.support;

  @override
  void dispose() {
    _name.dispose();
    _after.dispose();
    for (final c in _text.values) {
      c.dispose();
    }
    super.dispose();
  }

  TextEditingController _ctl(Map<String, dynamic> m, String Function() initial) => _text.putIfAbsent(m, () => TextEditingController(text: initial()));

  /// The rule as the server takes it, or null with [_problem] set.
  Map<String, dynamic>? _result() {
    final name = _name.text.trim();
    if (name.isEmpty) return _fail(widget.forMacro ? l10n.supportMacroNeedsName : l10n.supportRuleNeedsName);
    if (_acts.isEmpty) return _fail(l10n.supportRuleNeedsAction);
    final conds = <Map<String, dynamic>>[];
    for (final c in _conds) {
      final f = '${c['field']}', op = '${c['op']}';
      Object? v = c['value'];
      if (f == 'attr' && (op == 'set' || op == 'not_set')) {
        conds.add({'field': f, 'op': op, 'on': c['on'], 'key': c['key'], 'value': true});
        continue;
      }
      if (_text[c] case final t?) v = op == 'matches' || f == 'label' || f == 'attr' ? t.text.trim() : _words(t.text);
      if ((v is String && v.isEmpty) || (v is List && v.isEmpty)) return _fail(l10n.supportRuleIncomplete(l10n.supportCondField(f)));
      conds.add({'field': f, 'op': op, if (f == 'attr') 'on': c['on'], if (f == 'attr') 'key': c['key'], 'value': v});
    }
    final acts = <Map<String, dynamic>>[];
    for (final a in _acts) {
      final t = '${a['type']}';
      final out = <String, dynamic>{...a};
      if (_text[a] case final c?) {
        if (t == 'note' || t == 'email' || t == 'text') out['text'] = c.text.trim();
        if (t == 'label_add' || t == 'label_remove') out['labels'] = _words(c.text);
        if (t == 'assign' && out['auto'] == true) out['max'] = int.tryParse(c.text.trim());
      }
      final empty = switch (t) {
        'note' || 'text' => '${out['text'] ?? ''}'.isEmpty,
        'label_add' || 'label_remove' => (out['labels'] as List? ?? const []).isEmpty,
        'reply' => out['canned'] == null,
        'email' => out['user'] == null,
        'webhook' => out['webhook'] == null,
        'ai' => (out['options'] as List? ?? const []).where((o) => '${(o as Map)['label'] ?? ''}'.trim().isNotEmpty).length < 2,
        'team' => !out.containsKey('team'),
        'assign' => !out.containsKey('user') && out['auto'] != true && out['me'] != true,
        _ => false,
      };
      if (empty) return _fail(l10n.supportRuleIncomplete(l10n.supportActionName(t)));
      if (t == 'ai') out['options'] = [for (final o in out['options'] as List) if ('${(o as Map)['label'] ?? ''}'.trim().isNotEmpty) o];
      acts.add(out);
    }
    if (widget.forMacro) return {'name': name, 'actions': acts};
    final after = int.tryParse(_after.text.trim());
    if (_trigger == 'conv.waiting' && (after == null || after < 1 || after > 10080)) return _fail(l10n.supportRuleAfterBad);
    return {'name': name, if (_trigger == 'conv.waiting') 'after': after, 'trigger': _trigger, 'match': _any ? 'any' : 'all', 'conditions': conds, 'actions': acts, 'stop': _stop};
  }

  Null _fail(String why) {
    setState(() => _problem = why);
    return null;
  }

  @override
  Widget build(BuildContext context) {
    // Not lazy: a rule is short, and every field must exist to be validated and scrolled to.
    final body = SingleChildScrollView(padding: const EdgeInsets.only(top: 10), child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      TextField(controller: _name, maxLength: 80, decoration: InputDecoration(labelText: widget.forMacro ? l10n.supportMacroName : l10n.supportRuleName, counterText: '')),
      if (!widget.forMacro) ...[
      const SizedBox(height: 12),
      DropdownButtonFormField<String>(
        initialValue: _trigger,
        isExpanded: true,
        decoration: InputDecoration(labelText: l10n.supportRuleWhen),
        items: [for (final t in _triggers) DropdownMenuItem(value: t, child: Text(l10n.supportTriggerName(t.replaceAll('.', '_')), overflow: TextOverflow.ellipsis))],
        onChanged: (v) => setState(() => _trigger = v ?? _trigger),
      ),
      if (_trigger == 'conv.waiting') ...[
        const SizedBox(height: 12),
        TextField(controller: _after, keyboardType: TextInputType.number, decoration: InputDecoration(labelText: l10n.supportRuleAfter, helperText: l10n.supportRuleAfterHelp, helperMaxLines: 3)),
      ],
      const SizedBox(height: 16),
      Wrap(alignment: WrapAlignment.spaceBetween, crossAxisAlignment: WrapCrossAlignment.center, spacing: 8, runSpacing: 4, children: [
        Text(l10n.supportRuleIf, style: const TextStyle(fontWeight: FontWeight.w700)),
        if (_conds.length > 1)
          SegmentedButton<bool>(
            showSelectedIcon: false,
            segments: [ButtonSegment(value: false, label: Text(l10n.supportMatchAll)), ButtonSegment(value: true, label: Text(l10n.supportMatchAny))],
            selected: {_any},
            onSelectionChanged: (v) => setState(() => _any = v.first),
          ),
      ]),
      if (_conds.isEmpty) Padding(padding: const EdgeInsets.symmetric(vertical: 6), child: Text(l10n.supportRuleAlways, style: TextStyle(color: MagnupColors.muted, fontSize: 13))),
      for (final c in _conds) _condRow(c),
      Align(
        alignment: AlignmentDirectional.centerStart,
        child: PopupMenuButton<String>(
          tooltip: l10n.supportAddCondition,
          onSelected: (f) => setState(() {
            final op = _opsFor(f).first;
            _conds.add({'field': f, 'op': op, 'value': _blankValue(f, op), if (f == 'attr') ..._ownFields.first.$1});
          }),
          itemBuilder: (_) => [for (final f in _condFields) if ((f != 'team' || _sp.teams.isNotEmpty) && (f != 'attr' || _ownFields.isNotEmpty)) PopupMenuItem(value: f, child: Text(l10n.supportCondField(f)))],
          child: _addLabel(l10n.supportAddCondition),
        ),
      ),
      ],
      const SizedBox(height: 12),
      Text(widget.forMacro ? l10n.supportMacroDoes : l10n.supportRuleThen, style: const TextStyle(fontWeight: FontWeight.w700)),
      for (final a in _acts) _actRow(a),
      Align(
        alignment: AlignmentDirectional.centerStart,
        child: PopupMenuButton<String>(
          tooltip: l10n.supportAddAction,
          onSelected: (t) => setState(() => _acts.add(switch (t) {
                'assign' => widget.forMacro ? {'type': t, 'me': true} : {'type': t, 'auto': true, 'max': null},
                'priority' => {'type': t, 'priority': 'high'},
                'status' => {'type': t, 'status': 'resolved'},
                'team' => {'type': t, if (_sp.teams.isNotEmpty) 'team': _sp.teams.first.id},
                'reply' => {'type': t, 'canned': _sp.canned.firstOrNull?.id},
                'email' => {'type': t, 'user': widget.session.nick, 'text': ''},
                'webhook' => {'type': t, 'webhook': _sp.webhooks?.firstOrNull?.id},
                'ai' => {'type': t, 'options': [<String, dynamic>{'label': ''}, <String, dynamic>{'label': ''}]},
                _ => {'type': t},
              })),
          itemBuilder: (_) => [
            for (final t in widget.forMacro ? _macroTypes : _actionTypes)
              if ((t != 'team' || _sp.teams.isNotEmpty) && (t != 'reply' || _sp.canned.isNotEmpty) && (t != 'webhook' || (_sp.webhooks ?? const []).isNotEmpty) && (t != 'ai' || _sp.ws!.ai)) PopupMenuItem(value: t, child: Text(l10n.supportActionName(t))),
          ],
          child: _addLabel(l10n.supportAddAction),
        ),
      ),
      const SizedBox(height: 8),
      if (!widget.forMacro) SwitchListTile(contentPadding: EdgeInsets.zero, value: _stop, onChanged: (v) => setState(() => _stop = v), title: Text(l10n.supportRuleStop), subtitle: Text(l10n.supportRuleStopHelp)),
      const SizedBox(height: 12),
    ]));
    return _bigDialog(context, title: widget.forMacro ? (widget.macro == null ? l10n.supportAddMacro : l10n.supportEditMacro) : (widget.rule == null ? l10n.supportAddRule : l10n.supportEditRule), body: body, actions: [
      // Next to the button that raised it, where a phone shows it too.
      if (_problem != null) Padding(padding: const EdgeInsets.symmetric(vertical: 10), child: Text(_problem!, style: TextStyle(color: MagnupColors.danger))),
      TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
      FilledButton(
        onPressed: () {
          final r = _result();
          if (r != null) Navigator.pop(context, r);
        },
        child: Text(l10n.commonSave),
      ),
    ]);
  }

  Widget _addLabel(String text) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Icon(Icons.add, size: 18, color: MagnupColors.accent),
          const SizedBox(width: 6),
          Flexible(child: Text(text, style: TextStyle(color: MagnupColors.accent, fontWeight: FontWeight.w600))),
        ]),
      );

  /// One condition or action: a card with its fields and a remove button.
  Widget _box({required List<Widget> children, required VoidCallback onRemove}) => Container(
        margin: const EdgeInsets.only(top: 8),
        padding: const EdgeInsets.fromLTRB(12, 14, 4, 10),
        decoration: BoxDecoration(border: Border.all(color: MagnupColors.muted.withValues(alpha: 0.3)), borderRadius: BorderRadius.circular(10)),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Expanded(child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: children)),
          IconButton(tooltip: l10n.commonRemove, icon: const Icon(Icons.close, size: 18), onPressed: onRemove),
        ]),
      );

  Widget _drop<T>(String label, T value, List<(T, String)> items, ValueChanged<T> onChanged) => DropdownButtonFormField<T>(
        initialValue: items.any((x) => x.$1 == value) ? value : null,
        isExpanded: true,
        decoration: InputDecoration(labelText: label, isDense: true),
        items: [for (final (v, t) in items) DropdownMenuItem(value: v, child: Text(t, overflow: TextOverflow.ellipsis))],
        onChanged: (v) {
          if (v != null) setState(() => onChanged(v));
        },
      );

  /// Chips to pick several values (inboxes, kinds, priorities…).
  Widget _chips<T>(Map<String, dynamic> c, List<(T, String)> items) {
    final on = (c['value'] is List ? c['value'] as List : const []).toSet();
    return Padding(
      padding: EdgeInsets.zero,
      child: Wrap(spacing: 6, runSpacing: 6, children: [
        for (final (v, t) in items)
          FilterChip(
            label: Text(t),
            selected: on.contains(v),
            onSelected: (sel) => setState(() => c['value'] = sel ? [...on, v] : [for (final x in on) if (x != v) x]),
          ),
      ]),
    );
  }

  /// Two fields side by side, or one under the other where they would not fit.
  Widget _pair(Widget a, Widget? b) => LayoutBuilder(
        builder: (context, box) {
          if (b == null) return a;
          if (box.maxWidth < 440) return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [a, const SizedBox(height: 12), b]);
          return Row(children: [Expanded(child: a), const SizedBox(width: 8), Expanded(child: b)]);
        },
      );

  /// The workspace's own fields: (what a condition says of it, its name).
  List<(Map<String, dynamic>, String)> get _ownFields => [
        for (final on in const ['contact', 'conversation']) for (final f in _sp.fields(on)) ({'on': on, 'key': f.key}, f.label),
      ];

  Widget _condRow(Map<String, dynamic> c) {
    final f = '${c['field']}';
    final op = '${c['op']}';
    final ops = _opsFor(f);
    final kinds = {for (final i in _sp.inboxes) i.kind}.toList()..sort();
    final Widget value = switch (f) {
      'inbox' => _chips(c, [for (final i in _sp.inboxes) (i.id, i.name)]),
      'channel' => _chips(c, [for (final k in kinds) (k, _kindName(k))]),
      'priority' => _chips(c, [for (final p in _priorities) (p, l10n.supportPriorityName(p))]),
      'status' => _chips(c, [for (final s in _statuses) (s, supportStatusName(s))]),
      'team' when op != 'is' => _chips(c, [for (final t in _sp.teams) (t.id, t.name)]),
      'team' || 'assignee' => _drop(l10n.supportCondValue, '${c['value']}', [('none', l10n.supportNobody), ('any', l10n.supportSomebody)], (v) => c['value'] = v),
      'hours' => _drop(l10n.supportCondValue, '${c['value']}', [('open', l10n.supportInHours), ('closed', l10n.supportOutOfHours)], (v) => c['value'] = v),
      _ => TextField(
          controller: _ctl(c, () => c['value'] is List ? (c['value'] as List).join(', ') : '${c['value'] ?? ''}'),
          maxLength: op == 'matches' ? 200 : null,
          decoration: InputDecoration(
            isDense: true,
            labelText: op == 'matches' ? l10n.supportPattern : (f == 'label' ? l10n.supportLabel : (f == 'attr' ? l10n.supportCondValue : l10n.supportWordsLabel)),
            helperText: op == 'matches' ? l10n.supportPatternHelp : (f == 'label' || f == 'attr' ? null : l10n.supportWordsHelp),
            helperMaxLines: 2,
          ),
        ),
    };
    return _box(
      onRemove: () => setState(() {
        _conds.remove(c);
        _text.remove(c)?.dispose();
      }),
      children: [
        _pair(
          _drop(l10n.supportCondFieldLabel, f, [for (final x in _condFields) if ((x != 'team' || _sp.teams.isNotEmpty) && (x != 'attr' || _ownFields.isNotEmpty)) (x, l10n.supportCondField(x))], (v) {
            final nop = _opsFor(v).first;
            c
              ..['field'] = v
              ..['op'] = nop
              ..['value'] = _blankValue(v, nop)
              ..remove('on')
              ..remove('key')
              ..addAll(v == 'attr' ? _ownFields.first.$1 : const {});
            _text.remove(c)?.dispose();
          }),
          ops.length < 2
              ? null
              : _drop(l10n.supportCondOpLabel, op, [for (final o in ops) (o, l10n.supportCondOp(o))], (v) {
                  final wasText = op == 'matches' || v == 'matches';
                  c['op'] = v;
                  if (f == 'team' || wasText) {
                    c['value'] = _blankValue(f, v);
                    _text.remove(c)?.dispose();
                  }
                }),
        ),
        if (f == 'attr') ...[
          const SizedBox(height: 12),
          _drop<String>(l10n.supportFieldName, '${c['on']}.${c['key']}', [for (final (k, t) in _ownFields) ('${k['on']}.${k['key']}', t)], (v) => c.addAll(_ownFields.firstWhere((x) => '${x.$1['on']}.${x.$1['key']}' == v).$1)),
        ],
        if (op != 'set' && op != 'not_set') ...[const SizedBox(height: 12), value],
      ],
    );
  }

  Widget _actRow(Map<String, dynamic> a) {
    final t = '${a['type']}';
    final agents = _sp.members.where((m) => m.role != 'viewer').toList();
    final Widget value = switch (t) {
      'assign' => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          _drop<String>(l10n.supportAssignTo, a['auto'] == true ? '~auto' : a['me'] == true ? '~me' : (a['user'] == null ? '~none' : '${a['user']}'), [
            if (widget.forMacro) ('~me', l10n.supportAssignRunner) else ('~auto', l10n.supportAssignAuto),
            ('~none', l10n.supportNobody),
            for (final m in agents) (m.user, '${m.shown} (@${m.user})'),
          ], (v) {
            a.removeWhere((k, _) => k != 'type');
            if (v == '~auto') {
              a.addAll({'auto': true, 'max': null});
            } else if (v == '~me') {
              a['me'] = true;
            } else {
              a['user'] = v == '~none' ? null : v;
              _text.remove(a)?.dispose();
            }
          }),
          if (a['auto'] == true) const SizedBox(height: 12),
          if (a['auto'] == true)
            TextField(
              controller: _ctl(a, () => a['max'] == null ? '' : '${a['max']}'),
              keyboardType: TextInputType.number,
              decoration: InputDecoration(isDense: true, labelText: l10n.supportAssignMax, helperText: l10n.supportAssignAutoHelp, helperMaxLines: 3),
            ),
        ]),
      'team' => _drop<int>(l10n.supportTeam, a['team'] is int ? a['team'] as int : -1, [for (final tm in _sp.teams) (tm.id, tm.name), (-1, l10n.supportNoTeam)], (v) => a['team'] = v < 0 ? null : v),
      'priority' => _drop(l10n.supportPriority, '${a['priority']}', [for (final p in _priorities) (p, l10n.supportPriorityName(p))], (v) => a['priority'] = v),
      'status' => _drop(l10n.supportStatusLabel, '${a['status']}', [for (final s in const ['open', 'pending', 'resolved']) (s, supportStatusName(s))], (v) => a['status'] = v),
      'reply' => _drop<int>(l10n.supportCanned, a['canned'] is int ? a['canned'] as int : -1, [for (final q in _sp.canned) (q.id, '/${q.short}')], (v) => a['canned'] = v),
      'note' || 'text' => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          TextField(
            controller: _ctl(a, () => '${a['text'] ?? ''}'),
            minLines: 2,
            maxLines: 5,
            maxLength: 2000,
            decoration: InputDecoration(isDense: true, labelText: t == 'text' ? l10n.supportReply : l10n.supportNote),
          ),
          _Insert(into: _ctl(a, () => ''), fields: _fieldWords(_sp)),
        ]),
      'webhook' => _drop<int>(l10n.supportWebhook, a['webhook'] is int ? a['webhook'] as int : -1, [for (final w in _sp.webhooks ?? const <SupportWebhook>[]) (w.id, w.url)], (v) => a['webhook'] = v),
      'ai' => _SortOptions(options: a['options'] as List, teams: _sp.teams),
      'email' => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          _drop<String>(l10n.supportEmailTo, '${a['user']}', [for (final m in _sp.members) (m.user, '${m.shown} (@${m.user})')], (v) => a['user'] = v),
          const SizedBox(height: 12),
          TextField(
            controller: _ctl(a, () => '${a['text'] ?? ''}'),
            minLines: 2,
            maxLines: 5,
            maxLength: 2000,
            decoration: InputDecoration(isDense: true, labelText: l10n.supportEmailText, helperText: l10n.supportEmailTextHelp, helperMaxLines: 3),
          ),
        ]),
      _ => TextField(
          controller: _ctl(a, () => (a['labels'] is List ? a['labels'] as List : const []).join(', ')),
          decoration: InputDecoration(isDense: true, labelText: l10n.supportLabels, helperText: l10n.supportWordsHelp),
        ),
    };
    return _box(
      onRemove: () => setState(() {
        _acts.remove(a);
        _text.remove(a)?.dispose();
      }),
      children: [
        Padding(padding: const EdgeInsets.only(bottom: 14), child: Text(l10n.supportActionName(t), style: const TextStyle(fontWeight: FontWeight.w600))),
        value,
        if (t == 'reply' && !widget.forMacro) Padding(padding: const EdgeInsets.only(top: 4), child: Text(l10n.supportRuleReplyHelp, style: TextStyle(color: MagnupColors.muted, fontSize: 12))),
      ],
    );
  }
}
