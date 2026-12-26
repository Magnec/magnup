// Toplu mesaj silme (karar 0050 §L): the whole channel, the last messages or hours, one
// person's messages (here or in every channel), or a date range. Who may: the "Toplu mesaj
// silme" permission (role settings); administrators always. Before deleting the dialog asks
// the server how many messages the choice covers; deleting a whole channel also asks for the
// channel's name.

import 'package:flutter/material.dart';
import 'package:intl/intl.dart' show NumberFormat;

import '../core/app_state.dart';
import '../core/models.dart';
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

bool canPurge(AccountSession s, Buffer b) => s.isMagnup && b.isChannel && b.joined && s.can(P.purge, b);

Future<void> showPurgeDialog(BuildContext context, AccountSession s, Buffer b) async {
  final deleted = await showDialog<int>(context: context, builder: (_) => _PurgeDialog(session: s, buffer: b));
  if (deleted != null && context.mounted) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(deleted == 0 ? l10n.purgeNone : l10n.purgeDeleted(deleted))));
  }
}

/// 1240 → "1.240" (Turkish), "1,240" (English).
String _n(int n) => NumberFormat.decimalPattern(L10n.tag).format(n);

enum _Mode { all, last, user, range }

class _PurgeDialog extends StatefulWidget {
  const _PurgeDialog({required this.session, required this.buffer});
  final AccountSession session;
  final Buffer buffer;

  @override
  State<_PurgeDialog> createState() => _PurgeDialogState();
}

class _PurgeDialogState extends State<_PurgeDialog> {
  _Mode _mode = _Mode.last;
  bool _byHours = false;
  final _count = TextEditingController(text: '100');
  final _hours = TextEditingController(text: '24');
  final _user = TextEditingController();
  final _confirm = TextEditingController();
  bool _everywhere = false;
  bool _pinned = false;
  DateTime? _from, _to;

  int? _preview;
  List<Map<String, dynamic>> _previewChannels = const [];
  String? _error;
  bool _checking = false, _deleting = false;
  int _ask = 0; // drops answers to older questions

  @override
  void initState() {
    super.initState();
    // After the first frame: the check reads the app from the context.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _check();
    });
  }

  @override
  void dispose() {
    for (final c in [_count, _hours, _user, _confirm]) {
      c.dispose();
    }
    super.dispose();
  }

  /// The filter as the server wants it, or null with _error set.
  Map<String, dynamic>? _filter() {
    switch (_mode) {
      case _Mode.all:
        return {'mode': 'all', 'include_pinned': _pinned};
      case _Mode.last:
        if (_byHours) {
          final h = int.tryParse(_hours.text.trim());
          if (h == null || h < 1) return _bad(l10n.purgeHoursMin);
          return {'mode': 'last', 'hours': h, 'include_pinned': _pinned};
        }
        final n = int.tryParse(_count.text.trim());
        if (n == null || n < 1 || n > 1000000) return _bad(l10n.purgeCountRange);
        return {'mode': 'last', 'count': n, 'include_pinned': _pinned};
      case _Mode.user:
        final u = _user.text.trim();
        if (u.isEmpty) return _bad(l10n.purgeWhose);
        return {'mode': 'user', 'user': u, 'all_channels': _everywhere, 'include_pinned': _pinned};
      case _Mode.range:
        if (_from == null || _to == null) return _bad(l10n.purgePickDates);
        final to = DateTime(_to!.year, _to!.month, _to!.day).add(const Duration(days: 1));
        if (!_from!.isBefore(to)) return _bad(l10n.purgeStartBeforeEnd);
        return {'mode': 'range', 'from': _from!.millisecondsSinceEpoch, 'to': to.millisecondsSinceEpoch, 'include_pinned': _pinned};
    }
  }

  Map<String, dynamic>? _bad(String msg) {
    _error = msg;
    return null;
  }

  Future<void> _check() async {
    final ask = ++_ask;
    setState(() {
      _error = null;
      _preview = null;
    });
    final f = _filter();
    if (f == null) {
      setState(() {});
      return;
    }
    setState(() => _checking = true);
    final (n, chans, err) = await AppScope.of(context).purgePreview(widget.session.info.id, widget.buffer.name, f);
    if (!mounted || ask != _ask) return;
    setState(() {
      _checking = false;
      _preview = n;
      _previewChannels = chans;
      _error = err;
    });
  }

  bool get _confirmed => _mode != _Mode.all || _confirm.text.trim().toLowerCase() == widget.buffer.name.toLowerCase();

  Future<void> _delete() async {
    final f = _filter();
    if (f == null) return setState(() {});
    if (_mode == _Mode.all) f['confirm'] = widget.buffer.name;
    setState(() {
      _deleting = true;
      _error = null;
    });
    final (n, err) = await AppScope.of(context).purge(widget.session.info.id, widget.buffer.name, f);
    if (!mounted) return;
    if (err != null) {
      setState(() {
        _deleting = false;
        _error = err;
      });
      return;
    }
    Navigator.of(context).pop(n);
  }

  Future<void> _pickDate(bool from) async {
    final now = DateTime.now();
    final d = await showDatePicker(
      context: context,
      firstDate: DateTime(2020),
      lastDate: now,
      initialDate: (from ? _from : _to) ?? now,
      helpText: from ? l10n.purgeStartDay : l10n.purgeEndDay,
    );
    if (d == null) return;
    setState(() => from ? _from = d : _to = d);
    _check();
  }

  String _day(DateTime? d) => d == null ? l10n.botPick : '${d.day.toString().padLeft(2, '0')}.${d.month.toString().padLeft(2, '0')}.${d.year}';

  @override
  Widget build(BuildContext context) {
    final b = widget.buffer;
    final members = b.members.map((m) => m.nick).toList()..sort((a, c) => a.toLowerCase().compareTo(c.toLowerCase()));
    Widget option(_Mode m, String title, String sub) => RadioListTile<_Mode>(
          value: m,
          groupValue: _mode,
          dense: true,
          contentPadding: EdgeInsets.zero,
          title: Text(title),
          subtitle: Text(sub, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
          onChanged: _deleting
              ? null
              : (v) {
                  setState(() => _mode = v!);
                  _check();
                },
        );
    final count = _preview;
    return AlertDialog(
      title: Row(children: [
        Icon(Icons.delete_sweep_outlined, color: MagnupColors.danger),
        const SizedBox(width: 10),
        Expanded(child: Text(l10n.purgeTitle(b.name), overflow: TextOverflow.ellipsis)),
      ]),
      content: SizedBox(
        width: 480,
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            option(_Mode.last, l10n.purgeLast, l10n.purgeLastSub),
            if (_mode == _Mode.last)
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(40, 0, 0, 8),
                child: Wrap(spacing: 12, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
                  SegmentedButton<bool>(
                    segments: [ButtonSegment(value: false, label: Text(l10n.purgeUnitMessages)), ButtonSegment(value: true, label: Text(l10n.purgeUnitHours))],
                    selected: {_byHours},
                    onSelectionChanged: (v) {
                      setState(() => _byHours = v.first);
                      _check();
                    },
                  ),
                  SizedBox(
                    width: 130,
                    child: TextField(
                      controller: _byHours ? _hours : _count,
                      keyboardType: TextInputType.number,
                      decoration: InputDecoration(isDense: true, suffixText: ' ${(_byHours ? l10n.purgeUnitHours : l10n.purgeUnitMessages).toLowerCase()}'),
                      onChanged: (_) => _check(),
                    ),
                  ),
                ]),
              ),
            option(_Mode.user, l10n.purgeUser, l10n.purgeUserSub),
            if (_mode == _Mode.user)
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(40, 0, 0, 8),
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Autocomplete<String>(
                    optionsBuilder: (v) => v.text.isEmpty ? const Iterable<String>.empty() : members.where((n) => n.toLowerCase().startsWith(v.text.toLowerCase())).take(8),
                    onSelected: (v) {
                      _user.text = v;
                      _check();
                    },
                    fieldViewBuilder: (context, controller, focus, submit) => TextField(
                      controller: controller,
                      focusNode: focus,
                      decoration: InputDecoration(isDense: true, hintText: l10n.purgeUsername, prefixIcon: const Icon(Icons.person_outline, size: 18)),
                      onChanged: (v) {
                        _user.text = v;
                        _check();
                      },
                    ),
                  ),
                  CheckboxListTile(
                    value: _everywhere,
                    dense: true,
                    contentPadding: EdgeInsets.zero,
                    controlAffinity: ListTileControlAffinity.leading,
                    title: Text(l10n.purgeAllChannels),
                    onChanged: (v) {
                      setState(() => _everywhere = v ?? false);
                      _check();
                    },
                  ),
                ]),
              ),
            option(_Mode.range, l10n.purgeRange, l10n.purgeRangeSub),
            if (_mode == _Mode.range)
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(40, 0, 0, 8),
                child: Wrap(spacing: 8, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
                  OutlinedButton.icon(onPressed: () => _pickDate(true), icon: const Icon(Icons.event, size: 16), label: Text(_day(_from))),
                  const Text('–'),
                  OutlinedButton.icon(onPressed: () => _pickDate(false), icon: const Icon(Icons.event, size: 16), label: Text(_day(_to))),
                ]),
              ),
            option(_Mode.all, l10n.purgeAll, l10n.purgeAllSub),
            if (_mode == _Mode.all)
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(40, 0, 0, 8),
                child: TextField(
                  controller: _confirm,
                  decoration: InputDecoration(isDense: true, labelText: l10n.purgeTypeName(b.name)),
                  onChanged: (_) => setState(() {}),
                ),
              ),
            const Divider(height: 20),
            CheckboxListTile(
              value: _pinned,
              dense: true,
              contentPadding: EdgeInsets.zero,
              controlAffinity: ListTileControlAffinity.leading,
              title: Text(l10n.purgePinned),
              subtitle: Text(l10n.purgePinnedOff, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
              onChanged: (v) {
                setState(() => _pinned = v ?? false);
                _check();
              },
            ),
            const SizedBox(height: 8),
            Container(
              width: double.infinity,
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(color: MagnupColors.danger.withValues(alpha: 0.08), borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.danger.withValues(alpha: 0.35))),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(
                  _checking
                      ? l10n.purgeCounting
                      : count == null
                          ? '—'
                          : count == 0
                              ? l10n.purgeNoMatch
                              : l10n.purgeWillDelete(count),
                  style: const TextStyle(fontWeight: FontWeight.w600),
                ),
                if (_everywhere && _previewChannels.length > 1)
                  Padding(
                    padding: const EdgeInsets.only(top: 4),
                    child: Text(_previewChannels.map((c) => '${c['name']} (${_n((c['count'] as num).toInt())})').join(', '), style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                  ),
                const SizedBox(height: 4),
                Text(l10n.purgeFilesToo, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
              ]),
            ),
            if (_error != null) Padding(padding: const EdgeInsets.only(top: 10), child: Text(_error!, style: TextStyle(color: MagnupColors.danger))),
          ]),
        ),
      ),
      actions: [
        TextButton(onPressed: _deleting ? null : () => Navigator.of(context).pop(), child: Text(l10n.commonCancel)),
        FilledButton.icon(
          style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger),
          onPressed: _deleting || _checking || (count ?? 0) == 0 || !_confirmed ? null : _delete,
          icon: _deleting ? const SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2, color: Colors.white)) : const Icon(Icons.delete_forever_outlined, size: 18),
          label: Text(_deleting ? l10n.purgeDeleting : count != null && count > 0 ? l10n.purgeDeleteN(count) : l10n.commonDelete),
        ),
      ],
    );
  }
}
