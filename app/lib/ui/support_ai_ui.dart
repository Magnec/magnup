// The assistant (5.0 K6, docs/OMNICHANNEL.md §8.8, PROTOCOL §41 **Assistant**): its button in the
// reply box, its settings with the bot, and the articles both answer from. A part of
// support_ui.dart: it shares its helpers.

part of 'support_ui.dart';

/// Services that speak the OpenAI-compatible protocol; any other by its address.
const _aiServices = {
  'OpenAI': 'https://api.openai.com/v1',
  'Google Gemini': 'https://generativelanguage.googleapis.com/v1beta/openai',
  'Mistral': 'https://api.mistral.ai/v1',
  'OpenRouter': 'https://openrouter.ai/api/v1',
};

// ------------------------------------------------------------------ in the reply box

class _AssistButton extends StatelessWidget {
  const _AssistButton({required this.busy, required this.hasText, required this.note, required this.onAsk});
  final bool busy, hasText, note;
  final void Function(String what, [Map<String, dynamic> params]) onAsk;

  @override
  Widget build(BuildContext context) {
    if (busy) {
      return Tooltip(
        message: l10n.supportAiBusy,
        child: const Padding(padding: EdgeInsets.all(11), child: SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2))),
      );
    }
    PopupMenuItem<(String, Map<String, dynamic>)> item(IconData i, String t, String what, [Map<String, dynamic> p = const {}, bool on = true]) => PopupMenuItem(
          value: (what, p),
          enabled: on,
          child: Row(children: [Icon(i, size: 19, color: MagnupColors.muted), const SizedBox(width: 12), Flexible(child: Text(t))]),
        );
    return Builder(
      builder: (context) => PopupMenuButton<(String, Map<String, dynamic>)>(
        tooltip: l10n.supportAiAsk,
        icon: Icon(Icons.auto_awesome_outlined, size: 20, color: MagnupColors.accent),
        style: IconButton.styleFrom(visualDensity: VisualDensity.compact),
        onSelected: (v) {
          final (what, p) = v;
          onAsk(what, p);
        },
        itemBuilder: (_) => [
          if (!note) item(Icons.auto_awesome_outlined, l10n.supportAiSuggest, 'suggest'),
          item(Icons.short_text, l10n.supportAiSummary, 'summary', {'lang': L10n.isTurkish ? 'tr' : 'en'}),
          const PopupMenuDivider(),
          item(Icons.spellcheck, l10n.supportAiFix, 'rewrite', const {'how': 'fix'}, hasText),
          item(Icons.sentiment_satisfied_alt_outlined, l10n.supportAiPolite, 'rewrite', const {'how': 'polite'}, hasText),
          item(Icons.compress, l10n.supportAiShort, 'rewrite', const {'how': 'short'}, hasText),
          if (!note) item(Icons.translate, l10n.supportAiTranslate, 'rewrite', const {'how': 'translate', 'to': 'customer'}, hasText),
        ],
      ),
    );
  }
}

class _SummaryDialog extends StatelessWidget {
  const _SummaryDialog({required this.text});
  final String text;

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Row(children: [
          _IconTile(Icons.short_text, color: MagnupColors.accent),
          const SizedBox(width: 12),
          Expanded(child: Text(l10n.supportAiSummaryTitle)),
        ]),
        scrollable: true,
        content: SizedBox(
          width: 460,
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            SelectableText(text, style: const TextStyle(fontSize: 14.5, height: 1.55)),
            const SizedBox(height: 14),
            Text(l10n.supportAiMayErr, style: TextStyle(fontSize: 12.5, height: 1.4, color: MagnupColors.muted)),
          ]),
        ),
        actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose))],
      );
}

// ------------------------------------------------------------------ settings

class _AiPane extends StatefulWidget {
  const _AiPane({required this.session, required this.wide, required this.onDirty});
  final AccountSession session;
  final bool wide;
  final ValueChanged<bool> onDirty;

  @override
  State<_AiPane> createState() => _AiPaneState();
}

class _AiPaneState extends State<_AiPane> {
  final _url = TextEditingController(), _key = TextEditingController(), _model = TextEditingController(), _limit = TextEditingController(), _handoff = TextEditingController(), _question = TextEditingController();
  SupportAi? _saved;
  String? _error;
  bool _on = false, _mask = true, _bot = false, _saving = false, _listing = false, _trying = false;

  /// The service chosen from the list; null: another address.
  String? _service = _aiServices.keys.first;
  Set<int> _inboxes = {};
  Map<String, dynamic>? _tried;

  List<TextEditingController> get _all => [_url, _key, _model, _limit, _handoff];

  @override
  void initState() {
    super.initState();
    for (final c in _all) {
      c.addListener(_changed);
    }
    _question.addListener(() => setState(() {}));
    AppScope.read(context).supportApiCall(widget.session, 'support.ai.get', const {}).then((x) {
      if (!mounted) return;
      final (r, err) = x;
      setState(() {
        _error = err;
        if (r != null) _read(SupportAi.fromJson(r));
      });
    });
    // The bot answers from the articles: whether there are any is said here.
    AppScope.read(context).supportArticles(widget.session, 'list');
  }

  @override
  void dispose() {
    for (final c in _all) {
      c.dispose();
    }
    _question.dispose();
    super.dispose();
  }

  void _read(SupportAi a) {
    _saved = a;
    _on = a.enabled;
    _mask = a.mask;
    _bot = a.bot;
    _inboxes = {...a.inboxes};
    _service = a.url.isEmpty ? _aiServices.keys.first : [for (final e in _aiServices.entries) if (e.value == a.url) e.key].firstOrNull;
    _url.text = a.url.isEmpty ? _aiServices.values.first : a.url;
    _key.text = '';
    _model.text = a.model;
    _limit.text = '${a.monthly}';
    _handoff.text = a.handoff;
  }

  String get _address => _service == null ? _url.text.trim() : _aiServices[_service]!;

  /// The stored key still belongs to the address in the form.
  bool get _keyStays => _saved!.hasKey && _address == _saved!.url;

  bool get _dirty {
    final s = _saved;
    if (s == null) return false;
    final fresh = s.url.isEmpty && !_on && _key.text.isEmpty && _model.text.isEmpty && _service == _aiServices.keys.first;
    return (!fresh && _address != s.url) || _key.text.isNotEmpty || _model.text.trim() != s.model || _on != s.enabled || _mask != s.mask || _limit.text.trim() != '${s.monthly}' || _bot != s.bot || !setEquals(_inboxes, s.inboxes) || _handoff.text.trim() != s.handoff;
  }

  void _changed() {
    if (!mounted || _saved == null) return;
    setState(() {});
    widget.onDirty(_dirty);
  }

  /// Why it cannot be saved yet, or null.
  String? get _problem {
    if (int.tryParse(_limit.text.trim()) == null) return l10n.supportAiLimitBad;
    if (_on && _model.text.trim().isEmpty) return l10n.supportAiNeedsModel;
    if (_on && _bot && _inboxes.isEmpty) return l10n.supportBotNeedsInbox;
    return null;
  }

  Future<void> _save() async {
    setState(() => _saving = true);
    final (r, err) = await AppScope.read(context).supportApiCall(widget.session, 'support.ai.set', {
      'url': _address,
      'model': _model.text.trim(),
      if (_key.text.trim().isNotEmpty) 'key': _key.text.trim(),
      'enabled': _on,
      'mask': _mask,
      'monthly': int.parse(_limit.text.trim()),
      'bot': {'enabled': _bot, 'inboxes': _inboxes.toList()..sort(), 'handoff': _handoff.text.trim()},
    });
    if (!mounted) return;
    setState(() {
      _saving = false;
      if (r != null) _read(SupportAi.fromJson(r));
    });
    widget.onDirty(_dirty);
    r != null ? _say(context, l10n.supportSaved) : _toast(context, err);
  }

  Future<void> _models() async {
    setState(() => _listing = true);
    final (r, err) = await AppScope.read(context).supportAsk(widget.session, 'models', {'url': _address, if (_key.text.trim().isNotEmpty) 'key': _key.text.trim()});
    if (!mounted) return;
    setState(() => _listing = false);
    if (r == null) return _toast(context, err);
    final list = [for (final m in r['models'] as List? ?? const []) '$m'];
    final picked = await showDialog<String>(context: context, builder: (_) => _ModelsDialog(models: list, current: _model.text.trim()));
    if (picked != null && mounted) _model.text = picked;
  }

  Future<void> _try() async {
    setState(() {
      _trying = true;
      _tried = null;
    });
    final (r, err) = await AppScope.read(context).supportAsk(widget.session, 'try', {'question': _question.text.trim()});
    if (!mounted) return;
    setState(() {
      _trying = false;
      _tried = r;
    });
    if (r == null) _toast(context, err);
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final s = _saved;
    final sp = widget.session.support;
    if (s == null) {
      return _Pane(sec: _Sec.ai, wide: widget.wide, children: [
        Padding(padding: const EdgeInsets.all(40), child: Center(child: _error != null ? Text(_error!, style: TextStyle(color: MagnupColors.danger)) : const CircularProgressIndicator())),
      ]);
    }
    if (!s.allowed) return _Pane(sec: _Sec.ai, wide: widget.wide, children: [_Group(children: [_Nothing(icon: Icons.auto_awesome_outlined, text: l10n.supportAiNotAllowed)])]);
    Widget toggle(bool v, ValueChanged<bool>? on, String title, String help) => SwitchListTile(
          contentPadding: const EdgeInsets.fromLTRB(16, 6, 12, 6),
          value: v,
          onChanged: on == null
              ? null
              : (x) {
                  on(x);
                  _changed();
                },
          title: Text(title, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 14.5)),
          subtitle: Padding(padding: const EdgeInsets.only(top: 4), child: Text(help, style: const TextStyle(height: 1.4))),
        );
    final problem = _problem;
    final articles = sp.articles?.where((a) => a.enabled).length;
    return _Pane(
      sec: _Sec.ai,
      wide: widget.wide,
      footer: _dirty
          ? _SaveBar(
              problem: problem,
              onUndo: () {
                _read(s);
                _changed();
              },
              onSave: _saving || problem != null ? null : _save)
          : null,
      children: [
        _Group(children: [toggle(_on, (v) => _on = v, l10n.supportAiOn, l10n.supportAiOnHelp)]),
        _Group(title: l10n.supportAiService, hint: l10n.supportAiServiceHelp, padding: const EdgeInsets.fromLTRB(16, 16, 16, 16), divided: false, children: [
          DropdownButtonFormField<String>(
            // The value also changes when it is undone.
            key: ValueKey('service-$_service'),
            initialValue: _service ?? '',
            isExpanded: true,
            decoration: InputDecoration(labelText: l10n.supportAiProvider),
            items: [for (final k in _aiServices.keys) DropdownMenuItem(value: k, child: Text(k)), DropdownMenuItem(value: '', child: Text(l10n.supportAiOther, overflow: TextOverflow.ellipsis))],
            onChanged: (v) {
              _service = v == '' ? null : v;
              if (_service == null) _url.text = s.url;
              _changed();
            },
          ),
          if (_service == null) ...[
            const SizedBox(height: 14),
            TextField(controller: _url, keyboardType: TextInputType.url, autocorrect: false, maxLength: 300, decoration: InputDecoration(labelText: l10n.supportAiAddress, hintText: 'https://example.com/v1', counterText: '', helperText: l10n.supportAiAddressHelp, helperMaxLines: 3)),
          ],
          const SizedBox(height: 14),
          _SecretField(controller: _key, label: _keyStays ? l10n.supportAiKeyStored : l10n.supportAiKey),
          const SizedBox(height: 14),
          Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Expanded(child: TextField(controller: _model, autocorrect: false, maxLength: 200, decoration: InputDecoration(labelText: l10n.supportAiModel, counterText: ''))),
            const SizedBox(width: 8),
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: _listing
                  ? const Padding(padding: EdgeInsets.all(11), child: SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2)))
                  : IconButton(tooltip: l10n.supportAiListModels, icon: Icon(Icons.manage_search, color: MagnupColors.accent), onPressed: _models),
            ),
          ]),
          if (s.lastError != null && !_dirty) ...[
            const SizedBox(height: 14),
            Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Icon(Icons.error_outline, size: 18, color: MagnupColors.danger),
              const SizedBox(width: 8),
              Expanded(child: Text(l10n.supportAiLastError(l10n.supportAiWhy(s.lastError!)), style: TextStyle(fontSize: 13.5, height: 1.35, color: MagnupColors.danger))),
            ]),
          ],
        ]),
        _Group(children: [
          toggle(_mask, (v) => _mask = v, l10n.supportAiMask, l10n.supportAiMaskHelp),
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 16, 16, 16),
            child: TextField(
              controller: _limit,
              keyboardType: TextInputType.number,
              inputFormatters: [FilteringTextInputFormatter.digitsOnly],
              decoration: InputDecoration(labelText: l10n.supportAiLimit, helperText: l10n.supportAiUsed(s.calls), helperMaxLines: 3),
            ),
          ),
        ]),
        _Group(children: [
          toggle(_bot, _on ? (v) => _bot = v : null, l10n.supportBot, l10n.supportBotHelp),
          if (_bot && _on) ...[
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 14, 16, 14),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(l10n.supportBotWhere, style: TextStyle(fontSize: 13, color: MagnupColors.muted)),
                const SizedBox(height: 8),
                if (sp.inboxes.isEmpty) Text(l10n.supportBotNoInbox) else
                  Wrap(spacing: 8, runSpacing: 8, children: [
                    for (final i in sp.inboxes)
                      FilterChip(
                        label: Text(i.name),
                        selected: _inboxes.contains(i.id),
                        onSelected: (v) {
                          v ? _inboxes.add(i.id) : _inboxes.remove(i.id);
                          _changed();
                        },
                      ),
                  ]),
                const SizedBox(height: 18),
                TextField(
                  controller: _handoff,
                  minLines: 2,
                  maxLines: 4,
                  maxLength: 500,
                  decoration: InputDecoration(labelText: l10n.supportBotHandoff, alignLabelWithHint: true, helperText: l10n.supportBotHandoffHelp, helperMaxLines: 3),
                ),
              ]),
            ),
            if (articles == 0)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
                child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Icon(Icons.menu_book_outlined, size: 19, color: MagnupColors.warning),
                  const SizedBox(width: 10),
                  Expanded(child: Text(l10n.supportBotNoArticles, style: const TextStyle(fontSize: 13.5, height: 1.4))),
                ]),
              ),
          ],
        ]),
        if (s.enabled && !_dirty)
          _Group(title: l10n.supportBotTry, hint: l10n.supportBotTryHelp, padding: const EdgeInsets.fromLTRB(16, 16, 16, 16), divided: false, children: [
            TextField(controller: _question, minLines: 1, maxLines: 4, maxLength: 1000, decoration: InputDecoration(labelText: l10n.supportBotQuestion, counterText: '')),
            const SizedBox(height: 12),
            Align(
              alignment: AlignmentDirectional.centerEnd,
              child: FilledButton.tonal(
                onPressed: _trying || _question.text.trim().isEmpty ? null : _try,
                child: _trying ? const SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2)) : Text(l10n.supportBotAsk),
              ),
            ),
            if (_tried != null) ...[const SizedBox(height: 12), _TriedCard(result: _tried!)],
          ]),
      ],
    );
  }
}

/// What the bot would have done with a question.
class _TriedCard extends StatelessWidget {
  const _TriedCard({required this.result});
  final Map<String, dynamic> result;

  @override
  Widget build(BuildContext context) {
    final answer = result['answer'];
    final said = answer is String;
    final hue = said ? MagnupColors.online : MagnupColors.warning;
    final from = [for (final a in supportMaps(result['articles'])) '${a['title']}'].join(', ');
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(color: hue.withValues(alpha: 0.08), borderRadius: BorderRadius.circular(12), border: Border.all(color: hue.withValues(alpha: 0.35))),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Icon(said ? Icons.smart_toy_outlined : Icons.support_agent, size: 18, color: hue),
          const SizedBox(width: 8),
          Expanded(child: Text(said ? l10n.supportBotSaid : l10n.supportBotWouldHand, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 13.5))),
        ]),
        const SizedBox(height: 8),
        if (said) SelectableText(answer, style: const TextStyle(height: 1.45)) else Text(l10n.supportHandoffWhy('${result['handoff']}'), style: const TextStyle(height: 1.45)),
        if (from.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 8), child: Text(l10n.supportBotFrom(from), style: TextStyle(fontSize: 12.5, height: 1.35, color: MagnupColors.muted))),
      ]),
    );
  }
}

/// The service's models, narrowed by typing.
class _ModelsDialog extends StatefulWidget {
  const _ModelsDialog({required this.models, required this.current});
  final List<String> models;
  final String current;

  @override
  State<_ModelsDialog> createState() => _ModelsDialogState();
}

class _ModelsDialogState extends State<_ModelsDialog> {
  String _q = '';

  @override
  Widget build(BuildContext context) {
    final list = [for (final m in widget.models) if (m.toLowerCase().contains(_q)) m];
    return AlertDialog(
      title: Text(l10n.supportAiModel),
      contentPadding: const EdgeInsets.fromLTRB(12, 12, 12, 0),
      content: SizedBox(
        width: 420,
        height: min(420, MediaQuery.sizeOf(context).height * 0.5),
        child: Column(children: [
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 8),
            child: TextField(decoration: InputDecoration(isDense: true, prefixIcon: const Icon(Icons.search, size: 20), hintText: l10n.supportAiFindModel), onChanged: (v) => setState(() => _q = v.trim().toLowerCase())),
          ),
          const SizedBox(height: 8),
          Expanded(
            child: list.isEmpty
                ? Center(child: Text(l10n.supportAiNoModels, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)))
                : ListView.builder(
                    itemCount: list.length,
                    itemBuilder: (_, i) => ListTile(
                      dense: true,
                      title: Text(list[i], style: const TextStyle(fontSize: 14)),
                      trailing: list[i] == widget.current ? Icon(Icons.check, size: 19, color: MagnupColors.accent) : null,
                      onTap: () => Navigator.pop(context, list[i]),
                    ),
                  ),
          ),
        ]),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel))],
    );
  }
}

// ------------------------------------------------------------------ articles

class _ArticlesPane extends StatefulWidget {
  const _ArticlesPane({required this.session, required this.wide});
  final AccountSession session;
  final bool wide;

  @override
  State<_ArticlesPane> createState() => _ArticlesPaneState();
}

class _ArticlesPaneState extends State<_ArticlesPane> {
  String? _error;

  @override
  void initState() {
    super.initState();
    AppScope.read(context).supportArticles(widget.session, 'list').then((e) {
      if (mounted) setState(() => _error = e);
    });
  }

  Future<void> _call(String m, Map<String, dynamic> p) async {
    final err = await AppScope.read(context).supportArticles(widget.session, m, p);
    if (mounted) _toast(context, err);
  }

  Future<void> _edit(SupportArticle? a) async {
    final r = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _ArticleDialog(edit: a));
    if (r != null && mounted) await _call('save', {if (a != null) 'article': a.id, 'enabled': a?.enabled ?? true, ...r});
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final list = widget.session.support.articles;
    return _Pane(
      sec: _Sec.articles,
      wide: widget.wide,
      hint: l10n.supportArticlesHelp,
      action: FilledButton.icon(icon: const Icon(Icons.add, size: 18), label: Text(l10n.supportAddArticle), onPressed: list == null ? null : () => _edit(null)),
      children: [
        if (list == null)
          Padding(padding: const EdgeInsets.all(40), child: Center(child: _error != null ? Text(_error!, style: TextStyle(color: MagnupColors.danger)) : const CircularProgressIndicator()))
        else
          _Group(children: [
            if (list.isEmpty) _Nothing(icon: Icons.menu_book_outlined, text: l10n.supportArticlesEmpty),
            for (final a in list)
              _Line(
                leading: _IconTile(Icons.article_outlined, color: a.enabled ? MagnupColors.link : null),
                title: a.title,
                subtitle: a.text.replaceAll(RegExp(r'\s+'), ' '),
                onTap: () => _edit(a),
                trailing: [
                  Switch(value: a.enabled, onChanged: (v) => _call('save', {'article': a.id, 'title': a.title, 'text': a.text, 'enabled': v})),
                  IconButton(
                    tooltip: l10n.supportDeleteArticle,
                    icon: Icon(Icons.delete_outline, size: 19, color: MagnupColors.muted),
                    onPressed: () async {
                      if (await _confirm(context, l10n.supportDeleteArticle, l10n.supportDeleteArticleBody(a.title))) await _call('delete', {'article': a.id});
                    },
                  ),
                ],
              ),
          ]),
      ],
    );
  }
}

class _ArticleDialog extends StatefulWidget {
  const _ArticleDialog({this.edit});
  final SupportArticle? edit;

  @override
  State<_ArticleDialog> createState() => _ArticleDialogState();
}

class _ArticleDialogState extends State<_ArticleDialog> {
  late final _title = TextEditingController(text: widget.edit?.title);
  late final _text = TextEditingController(text: widget.edit?.text);

  @override
  void dispose() {
    _title.dispose();
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: widget.edit == null ? l10n.supportAddArticle : l10n.supportEditArticle,
        icon: Icons.article_outlined,
        iconColor: MagnupColors.link,
        help: l10n.supportArticleHelp,
        watch: [_title, _text],
        ready: () => _title.text.trim().isNotEmpty && _text.text.trim().isNotEmpty,
        onSave: () => Navigator.pop(context, {'title': _title.text.trim(), 'text': _text.text.trim()}),
        children: [
          TextField(controller: _title, maxLength: 150, decoration: InputDecoration(labelText: l10n.supportArticleTitle, counterText: '')),
          TextField(controller: _text, minLines: 6, maxLines: 14, maxLength: 8000, keyboardType: TextInputType.multiline, decoration: InputDecoration(labelText: l10n.supportArticleText, alignLabelWithHint: true)),
        ],
      );
}

// ------------------------------------------------------------------ sorting, in a rule

/// The categories a rule lets the assistant choose from: a label, what it is about, a team.
/// Edits [options] in place, like the rule editor does with its actions.
class _SortOptions extends StatefulWidget {
  const _SortOptions({required this.options, required this.teams});
  final List<dynamic> options;
  final List<SupportTeam> teams;

  @override
  State<_SortOptions> createState() => _SortOptionsState();
}

class _SortOptionsState extends State<_SortOptions> {
  final Map<Object, (TextEditingController, TextEditingController)> _ctl = Map.identity();

  (TextEditingController, TextEditingController) _of(Map<dynamic, dynamic> o) => _ctl.putIfAbsent(o, () => (TextEditingController(text: '${o['label'] ?? ''}'), TextEditingController(text: '${o['about'] ?? ''}')));

  @override
  void dispose() {
    for (final (a, b) in _ctl.values) {
      a.dispose();
      b.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(l10n.supportSortHelp, style: TextStyle(fontSize: 13, height: 1.4, color: MagnupColors.muted)),
        for (final (i, o) in widget.options.cast<Map<dynamic, dynamic>>().indexed)
          Padding(
            key: ObjectKey(o),
            padding: const EdgeInsets.only(top: 14),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                  TextField(controller: _of(o).$1, maxLength: 40, decoration: InputDecoration(isDense: true, labelText: l10n.supportSortLabel(i + 1), counterText: ''), onChanged: (v) => o['label'] = v.trim()),
                  const SizedBox(height: 8),
                  TextField(controller: _of(o).$2, maxLength: 200, decoration: InputDecoration(isDense: true, labelText: l10n.supportSortAbout, counterText: ''), onChanged: (v) => o['about'] = v.trim()),
                  if (widget.teams.isNotEmpty) ...[
                    const SizedBox(height: 8),
                    DropdownButtonFormField<int>(
                      initialValue: widget.teams.any((t) => t.id == o['team']) ? o['team'] as int : -1,
                      isExpanded: true,
                      decoration: InputDecoration(isDense: true, labelText: l10n.supportSortTeam),
                      items: [DropdownMenuItem(value: -1, child: Text(l10n.supportSortNoTeam, overflow: TextOverflow.ellipsis)), for (final t in widget.teams) DropdownMenuItem(value: t.id, child: Text(t.name, overflow: TextOverflow.ellipsis))],
                      onChanged: (v) => o['team'] = v == null || v < 0 ? null : v,
                    ),
                  ],
                ]),
              ),
              IconButton(
                tooltip: l10n.commonRemove,
                icon: const Icon(Icons.close, size: 18),
                onPressed: widget.options.length <= 2
                    ? null
                    : () => setState(() {
                          widget.options.remove(o);
                          if (_ctl.remove(o) case (final a, final b)?) {
                            a.dispose();
                            b.dispose();
                          }
                        }),
              ),
            ]),
          ),
        if (widget.options.length < 12)
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: TextButton.icon(icon: const Icon(Icons.add, size: 18), label: Text(l10n.supportSortAdd), onPressed: () => setState(() => widget.options.add(<String, dynamic>{'label': ''}))),
          ),
      ]);
}
