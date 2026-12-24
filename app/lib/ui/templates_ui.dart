// Mesaj kalıpları (karar 0048 §D): my own templates and the server's, picked from the
// composer's + menu (the text goes into the box, editable) or sent with `/snippet name`.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

/// Opens the picker; returns the chosen template's text, or null.
Future<String?> showTemplatePicker(BuildContext context, String accountId) {
  final phone = MediaQuery.sizeOf(context).width < 600;
  if (phone) {
    return showModalBottomSheet<String>(
      context: context,
      isScrollControlled: true,
      backgroundColor: MagnupColors.panel,
      builder: (_) => FractionallySizedBox(heightFactor: 0.85, child: _TemplatePicker(accountId: accountId)),
    );
  }
  return showDialog<String>(
    context: context,
    builder: (_) => Dialog(child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 560, maxHeight: 640), child: _TemplatePicker(accountId: accountId))),
  );
}

class _TemplatePicker extends StatefulWidget {
  const _TemplatePicker({required this.accountId});
  final String accountId;

  @override
  State<_TemplatePicker> createState() => _TemplatePickerState();
}

class _TemplatePickerState extends State<_TemplatePicker> {
  final _q = TextEditingController();
  List<Map<String, dynamic>>? _personal, _server;
  bool _canManage = false;
  String? _error;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_personal == null && _error == null) _load();
  }

  @override
  void dispose() {
    _q.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final r = await AppScope.of(context).mreq(widget.accountId, 'template.list');
    if (!mounted) return;
    setState(() {
      if (!r.ok) {
        _error = r.message;
        return;
      }
      _error = null;
      _personal = (r.r['personal'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
      _server = (r.r['server'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
      _canManage = r.r['can_manage'] == true;
    });
  }

  static String _fold(String s) => s
      .toLowerCase()
      .replaceAll('ı', 'i')
      .replaceAll('İ', 'i')
      .replaceAll('ş', 's')
      .replaceAll('ğ', 'g')
      .replaceAll('ü', 'u')
      .replaceAll('ö', 'o')
      .replaceAll('ç', 'c');

  List<Map<String, dynamic>> _filter(List<Map<String, dynamic>> l) {
    final q = _fold(_q.text.trim());
    if (q.isEmpty) return l;
    return [for (final t in l) if (_fold('${t['name']} ${t['text']}').contains(q)) t];
  }

  Future<void> _edit({Map<String, dynamic>? t, String scope = 'personal'}) async {
    final app = AppScope.of(context);
    final name = TextEditingController(text: t?['name'] as String? ?? '');
    final text = TextEditingController(text: t?['text'] as String? ?? '');
    String? err;
    await showDialog<void>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, set) => AlertDialog(
          title: Text(t == null ? (scope == 'server' ? l10n.tplAddServer : l10n.tplAdd) : l10n.tplEdit),
          scrollable: true,
          content: SizedBox(
            width: 460,
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              TextField(controller: name, autofocus: t == null, maxLength: 32, decoration: InputDecoration(labelText: l10n.commonName, hintText: l10n.tplNameHint, helperText: l10n.tplNameHelp)),
              const SizedBox(height: 8),
              TextField(controller: text, maxLength: 2000, minLines: 3, maxLines: 8, decoration: InputDecoration(labelText: l10n.cmdTypeText)),
              if (err != null) Align(alignment: AlignmentDirectional.centerStart, child: Text(err!, style: TextStyle(color: MagnupColors.danger))),
            ]),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
            AsyncFilledButton(
              onPressed: () async {
                final p = {'name': name.text.trim(), 'text': text.text.trim()};
                final r = t == null ? await app.mreq(widget.accountId, 'template.create', {'scope': scope, ...p}) : await app.mreq(widget.accountId, 'template.update', {'id': t['id'], ...p});
                if (!r.ok) return set(() => err = r.err['msg'] as String? ?? r.message);
                if (ctx.mounted) Navigator.pop(ctx);
              },
              child: Text(t == null ? l10n.commonAdd : l10n.commonSave),
            ),
          ],
        ),
      ),
    );
    name.dispose();
    text.dispose();
    _load();
  }

  Future<void> _delete(Map<String, dynamic> t) async {
    final app = AppScope.of(context);
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.tplDelete),
        scrollable: true,
        content: Text(l10n.tplDeleteQ(t['name'])),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger), onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonDelete)),
        ],
      ),
    );
    if (ok == true) {
      await app.mreq(widget.accountId, 'template.delete', {'id': t['id']});
      _load();
    }
  }

  Widget _tile(Map<String, dynamic> t, bool mine) {
    final canEdit = mine || _canManage;
    return ListTile(
      contentPadding: const EdgeInsets.symmetric(horizontal: 20, vertical: 2),
      title: Text(l10n.tplSlash(t['name']), style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 14)),
      subtitle: Text(t['text'] as String? ?? '', maxLines: 2, overflow: TextOverflow.ellipsis),
      onTap: () => Navigator.pop(context, t['text'] as String?),
      trailing: canEdit
          ? PopupMenuButton<String>(
              tooltip: l10n.tplActions,
              color: MagnupColors.panel2,
              icon: Icon(Icons.more_horiz, color: MagnupColors.muted),
              onSelected: (v) => v == 'edit' ? _edit(t: t) : _delete(t),
              itemBuilder: (_) => [
                PopupMenuItem(value: 'edit', child: Text(l10n.commonEdit)),
                PopupMenuItem(value: 'delete', child: Text(l10n.commonDelete, style: TextStyle(color: MagnupColors.danger))),
              ],
            )
          : null,
    );
  }

  Widget _head(String text, {Widget? action}) => Padding(
        padding: const EdgeInsetsDirectional.fromSTEB(20, 16, 12, 4),
        child: Row(children: [
          Expanded(child: Text(text.toUpperCase(), style: TextStyle(fontSize: 12, fontWeight: FontWeight.w800, color: MagnupColors.muted, letterSpacing: 0.7))),
          if (action != null) action,
        ]),
      );

  @override
  Widget build(BuildContext context) {
    final personal = _personal == null ? null : _filter(_personal!);
    final server = _server == null ? null : _filter(_server!);
    return Material(
      color: MagnupColors.panel,
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(20, 18, 8, 4),
          child: Row(children: [
            const Icon(Icons.text_snippet_outlined),
            const SizedBox(width: 10),
            Expanded(child: Text(l10n.tplTitle, style: const TextStyle(fontSize: 19, fontWeight: FontWeight.w800))),
            IconButton(tooltip: l10n.commonClose, icon: const Icon(Icons.close), onPressed: () => Navigator.pop(context)),
          ]),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 4, 20, 4),
          child: TextField(controller: _q, onChanged: (_) => setState(() {}), decoration: InputDecoration(hintText: l10n.tplSearch, prefixIcon: const Icon(Icons.search), isDense: true)),
        ),
        Expanded(
          child: _error != null
              ? Center(child: Padding(padding: const EdgeInsets.all(24), child: Text(_error!, textAlign: TextAlign.center)))
              : personal == null
                  ? const Center(child: CircularProgressIndicator())
                  : ListView(children: [
                      _head(l10n.tplMine, action: TextButton.icon(onPressed: () => _edit(), icon: const Icon(Icons.add, size: 18), label: Text(l10n.tplNew))),
                      if (personal.isEmpty)
                        Padding(
                          padding: const EdgeInsets.fromLTRB(20, 4, 20, 8),
                          child: Text(_q.text.isEmpty ? l10n.tplMineEmpty : l10n.tplNoMatch,
                              style: TextStyle(color: MagnupColors.muted, fontSize: 13.5)),
                        ),
                      for (final t in personal) _tile(t, true),
                      if (server!.isNotEmpty || _canManage)
                        _head(l10n.tplServer, action: _canManage ? TextButton.icon(onPressed: () => _edit(scope: 'server'), icon: const Icon(Icons.add, size: 18), label: Text(l10n.commonAdd)) : null),
                      if (server.isEmpty && _canManage)
                        Padding(
                          padding: const EdgeInsets.fromLTRB(20, 4, 20, 8),
                          child: Text(l10n.tplServerHelp,
                              style: TextStyle(color: MagnupColors.muted, fontSize: 13.5)),
                        ),
                      for (final t in server) _tile(t, false),
                      const SizedBox(height: 16),
                    ]),
        ),
      ]),
    );
  }
}
