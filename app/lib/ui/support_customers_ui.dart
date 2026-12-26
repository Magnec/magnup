// The support centre's customers (5.0, karar 0062): the one of the open conversation, the
// list of all of them, and what can be done with a record. A part of support_ui.dart.

part of 'support_ui.dart';

// ------------------------------------------------------------------ the customer

/// The customer of a conversation, the conversation's facts, and what they wrote before.
class _ContactPane extends StatefulWidget {
  const _ContactPane({required this.session, required this.conv});
  final AccountSession session;
  final SupportConv conv;

  @override
  State<_ContactPane> createState() => _ContactPaneState();
}

class _ContactPaneState extends State<_ContactPane> {
  AccountSession get session => widget.session;
  SupportConv get conv => widget.conv;

  Future<void> _fields(BuildContext context, String title, List<SupportField> fields, Map<String, dynamic> values, Future<String?> Function(Map<String, dynamic>) save) async {
    final v = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _FieldsDialog(title: title, fields: fields, values: values));
    if (v != null && context.mounted) _toast(context, await save(v));
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final c = conv;
    final sp = session.support;
    final k = sp.contacts[c.contactId];
    if (k == null) app.supportWantContact(session, c.contactId);
    final contactFields = sp.fields('contact'), convFields = sp.fields('conversation');
    final earlier = [for (final h in k?.history ?? const <SupportConv>[]) if (h.id != c.id) h];
    final can = sp.ws?.canWrite ?? false;
    final inbox = sp.inbox(c.inbox);
    Widget head(String t) => Padding(padding: const EdgeInsets.fromLTRB(18, 18, 18, 4), child: Text(t, style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, letterSpacing: 0.3, color: MagnupColors.muted)));
    // A way to reach them, copied with a tap.
    Widget reach(IconData icon, String value) => value.isEmpty
        ? const SizedBox.shrink()
        : InkWell(
            onTap: () async {
              await Clipboard.setData(ClipboardData(text: value));
              if (context.mounted) _say(context, l10n.supportCopied(value));
            },
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 9),
              child: Row(children: [
                Icon(icon, size: 18, color: MagnupColors.muted),
                const SizedBox(width: 12),
                Expanded(child: Text(value, maxLines: 2, overflow: TextOverflow.ellipsis)),
                Icon(Icons.copy_outlined, size: 15, color: MagnupColors.muted),
              ]),
            ),
          );
    Widget fact(String label, Widget value, [VoidCallback? onTap]) => InkWell(
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 8),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              SizedBox(width: 92 * MediaQuery.textScalerOf(context).scale(1), child: Text(label, style: TextStyle(fontSize: 13, color: MagnupColors.muted))),
              const SizedBox(width: 8),
              Expanded(child: DefaultTextStyle.merge(style: const TextStyle(fontSize: 13.5, fontWeight: FontWeight.w600), child: value)),
              if (onTap != null) Icon(Icons.edit_outlined, size: 15, color: MagnupColors.muted),
            ]),
          ),
        );
    Widget dot(IconData icon, Color color, String text) => Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Padding(padding: const EdgeInsets.only(top: 2), child: Icon(icon, size: 15, color: color)),
          const SizedBox(width: 6),
          Expanded(child: Text(text)),
        ]);
    final started = DateTime.fromMillisecondsSinceEpoch(c.created);
    return SingleChildScrollView(padding: const EdgeInsets.only(top: 22, bottom: 20), child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Center(child: _Initial(name: c.who, size: 64)),
      const SizedBox(height: 12),
      Padding(padding: const EdgeInsets.symmetric(horizontal: 18), child: Text(c.who, textAlign: TextAlign.center, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 17))),
      if (c.verified)
        Padding(
          padding: const EdgeInsets.fromLTRB(18, 6, 18, 0),
          child: Center(child: Tooltip(message: l10n.supportVerifiedHelp, child: _Tag(l10n.supportVerified, color: MagnupColors.online, icon: Icons.verified_outlined))),
        ),
      if (k?.blocked ?? false) Padding(padding: const EdgeInsets.fromLTRB(18, 6, 18, 0), child: Center(child: _Tag(l10n.supportBlocked, color: MagnupColors.danger, icon: Icons.block))),
      if (can) Center(child: Padding(padding: const EdgeInsets.only(top: 6), child: _CustomerActions(session: session, id: c.contactId))),
      const SizedBox(height: 10),
      reach(Icons.mail_outline, c.contactEmail),
      reach(Icons.phone_outlined, c.contactPhone),
      for (final f in contactFields)
        fact(f.label, Text(_fieldText(f, k?.attrs[f.key])), can && k != null ? () => _fields(context, l10n.supportCustomer, contactFields, k.attrs, (v) => app.supportCall(session, 'support.contact.update', {'contact': k.id, 'attrs': {...k.attrs, ...v}..removeWhere((_, x) => x == null)})) : null),
      Padding(padding: const EdgeInsets.only(top: 12), child: Divider(color: MagnupColors.border)),
      head(l10n.supportConversation),
      if (inbox != null) fact(l10n.supportReportInbox, dot(channelIcon(inbox.kind), _channelHue(inbox.kind), inbox.name)),
      fact(l10n.supportStatusLabel, dot(_statusIcon(c.status), _statusColor(c.status), supportStatusName(c.status))),
      fact(l10n.supportAssignee, Text(c.assignee == null ? l10n.supportNobody : '@${c.assignee}'), can ? () => _pickAssignee(context, session, c) : null),
      if (sp.team(c.team) case final t?) fact(l10n.supportTeam, Text(t.name)),
      fact(l10n.supportPriority, dot(c.priority == 'none' ? Icons.outlined_flag : Icons.flag, _priorityColor(c.priority), l10n.supportPriorityName(c.priority)), can ? () => _pickPriority(context, session, c) : null),
      if (c.created > 0) fact(l10n.supportStarted, Text('${MaterialLocalizations.of(context).formatShortDate(started)} ${_clock(c.created)}')),
      for (final f in convFields)
        fact(f.label, Text(_fieldText(f, c.attrs[f.key])), can ? () => _fields(context, l10n.supportConversation, convFields, c.attrs, (v) => app.supportAct(session, 'support.conv.fields', {'conversation': c.id, 'attrs': v})) : null),
      if (c.csat case final r?) fact(l10n.supportCsat, dot(Icons.sentiment_satisfied_alt_outlined, _csatColor(r), l10n.supportCsatValue(r))),
      Padding(padding: const EdgeInsets.only(top: 12), child: Divider(color: MagnupColors.border)),
      head(l10n.supportLabels),
      Padding(
        padding: const EdgeInsets.fromLTRB(18, 6, 18, 4),
        child: Wrap(spacing: 6, runSpacing: 6, crossAxisAlignment: WrapCrossAlignment.center, children: [
          for (final l in c.labels) _Tag(l),
          if (can)
            InkWell(
              borderRadius: BorderRadius.circular(6),
              onTap: () => _editLabels(context, session, c),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  Icon(c.labels.isEmpty ? Icons.add : Icons.edit_outlined, size: 14, color: MagnupColors.accent),
                  const SizedBox(width: 4),
                  Text(c.labels.isEmpty ? l10n.supportAddLabel : l10n.commonEdit, style: TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600, color: MagnupColors.accent)),
                ]),
              ),
            )
          else if (c.labels.isEmpty)
            Text(l10n.supportNoLabels, style: TextStyle(fontSize: 13, color: MagnupColors.muted)),
        ]),
      ),
      if (earlier.isNotEmpty) ...[
        Padding(padding: const EdgeInsets.only(top: 12), child: Divider(color: MagnupColors.border)),
        head(l10n.supportEarlier),
        for (final h in earlier) _HistoryRow(session: session, conv: h),
      ],
      Padding(
        padding: const EdgeInsets.fromLTRB(18, 22, 18, 0),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Icon(Icons.lock_open, size: 15, color: MagnupColors.muted),
          const SizedBox(width: 8),
          Expanded(child: Text(l10n.supportNotEncrypted, style: TextStyle(fontSize: 12, height: 1.4, color: MagnupColors.muted))),
        ]),
      ),
    ]));
  }
}


/// One of a customer's earlier conversations: opens it.
class _HistoryRow extends StatelessWidget {
  const _HistoryRow({required this.session, required this.conv, this.onOpen});
  final AccountSession session;
  final SupportConv conv;
  final VoidCallback? onOpen;

  @override
  Widget build(BuildContext context) {
    final c = conv;
    return InkWell(
      onTap: () {
        onOpen?.call();
        AppScope.read(context).supportGoTo(session, c.id);
      },
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 8),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Padding(padding: const EdgeInsets.only(top: 2), child: Tooltip(message: supportStatusName(c.status), child: Icon(_statusIcon(c.status), size: 16, color: _statusColor(c.status)))),
          const SizedBox(width: 10),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(c.subject.isNotEmpty ? c.subject : (c.lastText.isEmpty ? '#${c.id}' : c.lastText.replaceAll('\n', ' ')), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 13.5, fontWeight: FontWeight.w600)),
              const SizedBox(height: 2),
              Text(['#${c.id}', if (session.support.inbox(c.inbox) case final i?) i.name, MaterialLocalizations.of(context).formatShortDate(DateTime.fromMillisecondsSinceEpoch(c.created))].join(' · '),
                  maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
            ]),
          ),
          if (c.csat case final r?) Text('$r/5', style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, color: _csatColor(r))),
        ]),
      ),
    );
  }
}

/// What a custom field says to a reader.
String _fieldText(SupportField f, Object? v) {
  if (v == null || v == '') return '—';
  if (f.type == 'check') return v == true ? l10n.commonYes : l10n.commonNo;
  if (f.type == 'date' && v is String) {
    final d = DateTime.tryParse(v);
    if (d != null) return '${d.day.toString().padLeft(2, '0')}.${d.month.toString().padLeft(2, '0')}.${d.year}';
  }
  return '$v';
}

/// The values of the workspace's own fields.
class _FieldsDialog extends StatefulWidget {
  const _FieldsDialog({required this.title, required this.fields, required this.values});
  final String title;
  final List<SupportField> fields;
  final Map<String, dynamic> values;

  @override
  State<_FieldsDialog> createState() => _FieldsDialogState();
}

class _FieldsDialogState extends State<_FieldsDialog> {
  late final Map<String, Object?> _v = {for (final f in widget.fields) f.key: widget.values[f.key]};
  late final Map<String, TextEditingController> _c = {
    for (final f in widget.fields)
      if (f.type == 'text' || f.type == 'number') f.key: TextEditingController(text: widget.values[f.key] == null ? '' : '${widget.values[f.key]}'),
  };
  String? _problem;

  @override
  void dispose() {
    for (final c in _c.values) {
      c.dispose();
    }
    super.dispose();
  }

  void _save() {
    for (final f in widget.fields) {
      final c = _c[f.key];
      if (c == null) continue;
      final t = c.text.trim();
      if (f.type == 'number' && t.isNotEmpty) {
        final n = num.tryParse(t.replaceAll(',', '.'));
        if (n == null) return setState(() => _problem = l10n.supportFieldNumber(f.label));
        _v[f.key] = n;
      } else {
        _v[f.key] = t.isEmpty ? null : t;
      }
    }
    Navigator.pop(context, Map<String, dynamic>.from(_v));
  }

  Widget _field(SupportField f) => switch (f.type) {
        'check' => SwitchListTile(contentPadding: EdgeInsets.zero, title: Text(f.label), value: _v[f.key] == true, onChanged: (x) => setState(() => _v[f.key] = x)),
        'list' => DropdownButtonFormField<String>(
            initialValue: f.options.contains(_v[f.key]) ? _v[f.key] as String : '',
            isExpanded: true,
            decoration: InputDecoration(labelText: f.label),
            items: [const DropdownMenuItem(value: '', child: Text('—')), for (final o in f.options) DropdownMenuItem(value: o, child: Text(o, overflow: TextOverflow.ellipsis))],
            onChanged: (x) => _v[f.key] = x == null || x.isEmpty ? null : x,
          ),
        'date' => InkWell(
            onTap: () async {
              final now = DateTime.now();
              final at = DateTime.tryParse('${_v[f.key] ?? ''}');
              final d = await showDatePicker(context: context, initialDate: at ?? now, firstDate: DateTime(1900), lastDate: DateTime(now.year + 50));
              if (d != null && mounted) setState(() => _v[f.key] = '${d.year.toString().padLeft(4, '0')}-${d.month.toString().padLeft(2, '0')}-${d.day.toString().padLeft(2, '0')}');
            },
            child: InputDecorator(
              decoration: InputDecoration(
                labelText: f.label,
                suffixIcon: _v[f.key] == null ? const Icon(Icons.event_outlined) : IconButton(tooltip: l10n.commonRemove, icon: const Icon(Icons.close), onPressed: () => setState(() => _v[f.key] = null)),
              ),
              child: Text(_fieldText(f, _v[f.key])),
            ),
          ),
        _ => TextField(
            controller: _c[f.key],
            maxLength: 500,
            keyboardType: f.type == 'number' ? const TextInputType.numberWithOptions(decimal: true, signed: true) : null,
            decoration: InputDecoration(labelText: f.label, counterText: ''),
          ),
      };

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(widget.title),
        scrollable: true,
        content: SizedBox(
          width: 420,
          child: _Fields([
            for (final f in widget.fields) _field(f),
            if (_problem != null) Text(_problem!, style: TextStyle(color: MagnupColors.danger)),
          ]),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: _save, child: Text(l10n.commonSave)),
        ],
      );
}

/// Edit a customer; and, for admins, block, join, export, delete.
class _CustomerActions extends StatelessWidget {
  const _CustomerActions({required this.session, required this.id, this.onGone});
  final AccountSession session;
  final int id;

  /// The record is no longer there (deleted, or joined into another).
  final VoidCallback? onGone;

  Future<SupportContact?> _read(BuildContext context) async {
    final app = AppScope.read(context);
    if (session.support.contacts[id] == null) {
      final err = await app.supportContact(session, id);
      if (context.mounted) _toast(context, err);
    }
    return session.support.contacts[id];
  }

  Future<void> _edit(BuildContext context) async {
    final k = await _read(context);
    if (k == null || !context.mounted) return;
    final r = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _CustomerDialog(contact: k));
    if (r != null && context.mounted) await _do(context, session, 'support.contact.update', {'contact': id, ...r});
  }

  Future<void> _join(BuildContext context) async {
    final k = await _read(context);
    if (k == null || !context.mounted) return;
    final other = await showDialog<SupportContact>(context: context, builder: (_) => _PickCustomer(session: session, not: id));
    if (other == null || !context.mounted) return;
    if (!await _confirm(context, l10n.supportJoin, l10n.supportJoinText(other.who, k.who), action: l10n.supportJoinDo) || !context.mounted) return;
    if (await _do(context, session, 'support.contact.merge', {'into': id, 'from': other.id}) && context.mounted) _say(context, l10n.supportJoined);
  }

  Future<void> _export(BuildContext context) async {
    _say(context, l10n.supportExporting);
    final (r, err) = await AppScope.read(context).supportApiCall(session, 'support.contact.export', {'contact': id});
    if (!context.mounted) return;
    if (r?['url'] case final String u) {
      openWebUrl(u);
    } else {
      _toast(context, err);
    }
  }

  Future<void> _delete(BuildContext context) async {
    final k = await _read(context);
    if (k == null || !context.mounted) return;
    if (!await _confirm(context, l10n.supportForget, l10n.supportForgetText(k.who), action: l10n.supportForgetDo) || !context.mounted) return;
    if (await _do(context, session, 'support.contact.delete', {'contact': id})) onGone?.call();
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final admin = session.support.ws?.isAdmin ?? false;
    final blocked = session.support.contacts[id]?.blocked ?? false;
    return Row(mainAxisSize: MainAxisSize.min, children: [
      Flexible(child: TextButton.icon(icon: const Icon(Icons.edit_outlined, size: 16), label: Text(l10n.commonEdit, maxLines: 1, overflow: TextOverflow.ellipsis), onPressed: () => _edit(context))),
      if (admin)
        PopupMenuButton<Future<void> Function(BuildContext)>(
          tooltip: l10n.supportCustomerMenu,
          icon: Icon(Icons.more_horiz, size: 20, color: MagnupColors.muted),
          onSelected: (f) => f(context),
          itemBuilder: (_) => [
            _item(Icons.merge_type, l10n.supportJoin, _join),
            _item(Icons.download_outlined, l10n.supportExportCustomer, _export),
            _item(blocked ? Icons.lock_open : Icons.block, blocked ? l10n.supportUnblock : l10n.supportBlock, (c) => _do(c, session, 'support.contact.update', {'contact': id, 'blocked': !blocked})),
            const PopupMenuDivider(),
            _item(Icons.delete_outline, l10n.supportForget, _delete, MagnupColors.danger),
          ],
        ),
    ]);
  }

  static PopupMenuItem<Future<void> Function(BuildContext)> _item(IconData i, String t, Future<void> Function(BuildContext) f, [Color? color]) =>
      PopupMenuItem(value: f, child: Row(children: [Icon(i, size: 19, color: color ?? MagnupColors.muted), const SizedBox(width: 12), Flexible(child: Text(t, style: TextStyle(color: color)))]));
}

class _CustomerDialog extends StatefulWidget {
  const _CustomerDialog({this.contact});
  final SupportContact? contact;

  @override
  State<_CustomerDialog> createState() => _CustomerDialogState();
}

class _CustomerDialogState extends State<_CustomerDialog> {
  late final _name = TextEditingController(text: widget.contact?.name);
  late final _email = TextEditingController(text: widget.contact?.email);
  late final _phone = TextEditingController(text: widget.contact?.phone);

  @override
  void dispose() {
    _name.dispose();
    _email.dispose();
    _phone.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: widget.contact == null ? l10n.supportNewCustomer : l10n.supportEditCustomer,
        icon: Icons.person_outline,
        watch: [_name, _email, _phone],
        ready: () => [_name, _email, _phone].any((c) => c.text.trim().isNotEmpty),
        onSave: () => Navigator.pop(context, <String, dynamic>{'name': _name.text.trim(), 'email': _email.text.trim(), 'phone': _phone.text.trim()}),
        children: [
          TextField(controller: _name, autofocus: true, maxLength: 80, decoration: InputDecoration(labelText: l10n.supportCustomerName, counterText: '')),
          TextField(controller: _email, maxLength: 254, keyboardType: TextInputType.emailAddress, autocorrect: false, decoration: InputDecoration(labelText: l10n.supportEmail, counterText: '')),
          TextField(controller: _phone, maxLength: 32, keyboardType: TextInputType.phone, decoration: InputDecoration(labelText: l10n.supportCustomerPhone, counterText: '')),
        ],
      );
}

/// The customers, looked up by name, e-mail or phone.
class _CustomerList extends StatefulWidget {
  const _CustomerList({super.key, required this.session, required this.onPick, this.not, this.picked});
  final AccountSession session;
  final ValueChanged<SupportContact> onPick;

  /// Left out of the list; shown as picked.
  final int? not, picked;

  @override
  State<_CustomerList> createState() => _CustomerListState();
}

class _CustomerListState extends State<_CustomerList> {
  final _q = TextEditingController();
  Timer? _wait;
  List<SupportContact> _all = [];
  bool _more = false, _loading = true;
  String? _error;
  int _turn = 0;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _load());
  }

  @override
  void dispose() {
    _wait?.cancel();
    _q.dispose();
    super.dispose();
  }

  Future<void> _load([SupportContact? after]) async {
    if (!mounted) return;
    final turn = ++_turn;
    setState(() => _loading = true);
    final (list, more, err) = await AppScope.read(context).supportContacts(widget.session, _q.text.trim(), after);
    if (!mounted || turn != _turn) return;
    setState(() {
      _all = after == null ? list : [..._all, ...list];
      _more = more;
      _error = err;
      _loading = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    final list = [for (final k in _all) if (k.id != widget.not) k];
    return MinHeightScroll(minHeight: 180 * MediaQuery.textScalerOf(context).scale(1), child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(14, 12, 14, 8),
        child: TextField(
          controller: _q,
          textInputAction: TextInputAction.search,
          decoration: InputDecoration(isDense: true, hintText: l10n.supportFindCustomer, prefixIcon: const Icon(Icons.search, size: 20)),
          onChanged: (_) {
            _wait?.cancel();
            _wait = Timer(const Duration(milliseconds: 350), _load);
          },
        ),
      ),
      if (_error != null) Padding(padding: const EdgeInsets.all(14), child: Text(_error!, style: TextStyle(color: MagnupColors.danger))),
      Expanded(
        child: list.isEmpty
            ? (_loading ? const Center(child: CircularProgressIndicator()) : EmptyPage(icon: Icons.people_alt_outlined, title: _q.text.trim().isEmpty ? l10n.supportNoCustomers : l10n.supportNothingFound, text: _q.text.trim().isEmpty ? l10n.supportNoCustomersText : ''))
            : ListView.builder(
                itemCount: list.length + (_more ? 1 : 0),
                itemBuilder: (context, i) {
                  if (i == list.length) return TextButton(onPressed: _loading ? null : () => _load(_all.last), child: Text(l10n.supportLoadMore));
                  final k = list[i];
                  return ListTile(
                    selected: k.id == widget.picked,
                    leading: _Initial(name: k.who, size: 38),
                    title: Row(children: [
                      Flexible(child: Text(k.who, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600))),
                      if (k.verified) Padding(padding: const EdgeInsets.only(left: 6), child: Icon(Icons.verified_outlined, size: 15, color: MagnupColors.online)),
                      if (k.blocked) Padding(padding: const EdgeInsets.only(left: 6), child: Icon(Icons.block, size: 15, color: MagnupColors.danger)),
                    ]),
                    subtitle: Text([if (k.email.isNotEmpty && k.email != k.who) k.email, if (k.phone.isNotEmpty && k.phone != k.who) k.phone, _when(k.updated)].join(' · '), maxLines: 1, overflow: TextOverflow.ellipsis),
                    onTap: () => widget.onPick(k),
                  );
                },
              ),
      ),
    ]));
  }
}

class _PickCustomer extends StatelessWidget {
  const _PickCustomer({required this.session, required this.not});
  final AccountSession session;
  final int not;

  @override
  Widget build(BuildContext context) => _bigDialog(
        context,
        title: l10n.supportJoinPick,
        body: _CustomerList(session: session, not: not, onPick: (k) => Navigator.pop(context, k)),
        actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel))],
      );
}

/// All the customers: the list, and the record of the one picked (beside it, or over it).
class _CustomersPage extends StatefulWidget {
  const _CustomersPage({required this.session});
  final AccountSession session;

  @override
  State<_CustomersPage> createState() => _CustomersPageState();
}

class _CustomersPageState extends State<_CustomersPage> {
  int? _at;
  int _turn = 0;

  void _pick(SupportContact k) {
    // A record that could not be read is tried again.
    widget.session.support.contactAsked.remove(k.id);
    setState(() => _at = k.id);
  }

  Future<void> _new() async {
    final r = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => const _CustomerDialog());
    if (r != null && mounted && await _do(context, widget.session, 'support.contact.create', r) && mounted) setState(() => _turn++);
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final s = widget.session;
    return LayoutBuilder(builder: (context, box) {
      final wide = box.maxWidth >= 760;
      final list = _CustomerList(key: ValueKey(_turn), session: s, picked: wide ? _at : null, onPick: _pick);
      final card = _at == null ? null : _CustomerCard(key: ValueKey(_at), session: s, id: _at!, onGone: () => setState(() => (_at = null, _turn++)), onOpen: () => Navigator.of(context).pop());
      return PopScope(
        canPop: wide || _at == null,
        onPopInvokedWithResult: (did, _) {
          if (!did) setState(() => _at = null);
        },
        child: Scaffold(
          appBar: AppBar(
            title: Text(l10n.supportCustomers),
            backgroundColor: MagnupColors.panel,
            shape: Border(bottom: BorderSide(color: MagnupColors.border)),
            actions: [if (s.support.ws?.canWrite ?? false) IconButton(tooltip: l10n.supportNewCustomer, icon: const Icon(Icons.person_add_alt), onPressed: _new)],
          ),
          body: SafeArea(
            top: false,
            child: !wide
                // The list stays as it was behind the open record.
                ? Stack(children: [list, if (card != null) Positioned.fill(child: Material(color: MagnupColors.bg, child: card))])
                : Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                    SizedBox(width: 360, child: Material(color: MagnupColors.panel, child: list)),
                    VerticalDivider(width: 1, color: MagnupColors.border),
                    Expanded(child: card ?? EmptyPage(icon: Icons.person_search_outlined, title: l10n.supportPickCustomer, text: l10n.supportPickCustomerText)),
                  ]),
          ),
        ),
      );
    });
  }
}

class _CustomerCard extends StatelessWidget {
  const _CustomerCard({super.key, required this.session, required this.id, required this.onGone, required this.onOpen});
  final AccountSession session;
  final int id;
  final VoidCallback onGone, onOpen;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final sp = session.support;
    final k = sp.contacts[id];
    if (k == null) {
      app.supportWantContact(session, id);
      final err = sp.contactAsked[id];
      return err == null ? const Center(child: CircularProgressIndicator()) : EmptyPage(icon: Icons.person_off_outlined, title: err, text: '');
    }
    final fields = sp.fields('contact');
    final can = sp.ws?.canWrite ?? false;
    Widget line(IconData i, String t) => _Line(leading: Icon(i, size: 19, color: MagnupColors.muted), title: t);
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(16, 24, 16, 32),
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 620),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Center(child: _Initial(name: k.who, size: 72)),
            const SizedBox(height: 12),
            Text(k.who, textAlign: TextAlign.center, style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w800)),
            if (k.verified || k.blocked)
              Padding(
                padding: const EdgeInsets.only(top: 6),
                child: Wrap(alignment: WrapAlignment.center, spacing: 6, children: [
                  if (k.verified) Tooltip(message: l10n.supportVerifiedHelp, child: _Tag(l10n.supportVerified, color: MagnupColors.online, icon: Icons.verified_outlined)),
                  if (k.blocked) _Tag(l10n.supportBlocked, color: MagnupColors.danger, icon: Icons.block),
                ]),
              ),
            if (can) Center(child: Padding(padding: const EdgeInsets.only(top: 8), child: _CustomerActions(session: session, id: id, onGone: onGone))),
            const SizedBox(height: 16),
            _Group(children: [
              if (k.email.isNotEmpty) line(Icons.mail_outline, k.email),
              if (k.phone.isNotEmpty) line(Icons.phone_outlined, k.phone),
              for (final i in k.inboxes.toSet())
                if (sp.inbox(i) case final x?) line(channelIcon(x.kind), x.name),
              if (k.email.isEmpty && k.phone.isEmpty && k.inboxes.isEmpty) _Nothing(icon: Icons.person_outline, text: l10n.supportNoContactWays),
            ]),
            if (fields.isNotEmpty)
              _Group(
                title: l10n.supportFields,
                trailing: can
                    ? IconButton(
                        tooltip: l10n.commonEdit,
                        icon: const Icon(Icons.edit_outlined, size: 18),
                        onPressed: () async {
                          final v = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _FieldsDialog(title: k.who, fields: fields, values: k.attrs));
                          if (v != null && context.mounted) await _do(context, session, 'support.contact.update', {'contact': id, 'attrs': {...k.attrs, ...v}..removeWhere((_, x) => x == null)});
                        },
                      )
                    : null,
                children: [for (final f in fields) _Line(title: _fieldText(f, k.attrs[f.key]), subtitle: f.label)],
              ),
            _Group(title: l10n.supportConversations, padding: const EdgeInsets.symmetric(vertical: 8), divided: false, children: [
              if (k.history.isEmpty) _Nothing(icon: Icons.forum_outlined, text: l10n.supportNoConversations),
              for (final h in k.history) _HistoryRow(session: session, conv: h, onOpen: onOpen),
            ]),
          ]),
        ),
      ),
    );
  }
}
