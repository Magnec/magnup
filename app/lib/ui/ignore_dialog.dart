// "Yoksayılanlar": manage the ignore list of a server.

import 'package:flutter/material.dart';

import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

Future<void> showIgnoreDialog(BuildContext context, String accountId) {
  return showDialog<void>(context: context, builder: (_) => _IgnoreDialog(accountId: accountId));
}

class _IgnoreDialog extends StatefulWidget {
  const _IgnoreDialog({required this.accountId});
  final String accountId;

  @override
  State<_IgnoreDialog> createState() => _IgnoreDialogState();
}

class _IgnoreDialogState extends State<_IgnoreDialog> {
  final _controller = TextEditingController();

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  void _add() {
    final mask = _controller.text.trim();
    if (mask.isEmpty || mask.contains(' ')) return;
    AppScope.of(context).addIgnore(widget.accountId, mask);
    _controller.clear();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    final list = s?.info.ignore ?? const <String>[];
    return AlertDialog(
      backgroundColor: MagnupColors.panel,
      title: Text('${l10n.ignoreTitle}${s == null ? '' : ' · ${s.info.name}'}'),
      scrollable: true,
      content: SizedBox(
        width: 420,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text(
            l10n.ignoreHelp,
            style: TextStyle(color: MagnupColors.muted, fontSize: 13, height: 1.4),
          ),
          const SizedBox(height: 14),
          Row(children: [
            Expanded(
              child: TextField(
                controller: _controller,
                onSubmitted: (_) => _add(),
                decoration: InputDecoration(hintText: l10n.ignoreHint, isDense: true),
              ),
            ),
            const SizedBox(width: 8),
            FilledButton(onPressed: _add, child: Text(l10n.commonAdd)),
          ]),
          const SizedBox(height: 12),
          if (list.isEmpty)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 16),
              child: Text(l10n.commonListEmpty, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)),
            )
          else
            ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 300),
              child: ListView(shrinkWrap: true, children: [
                for (final m in list)
                  ListTile(
                    dense: true,
                    leading: Icon(Icons.block, size: 18, color: MagnupColors.danger),
                    title: Text(m),
                    trailing: IconButton(
                      tooltip: l10n.commonRemove,
                      icon: const Icon(Icons.close, size: 18),
                      onPressed: () => app.removeIgnore(widget.accountId, m),
                    ),
                  ),
              ]),
            ),
        ]),
      ),
      actions: [TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(l10n.commonClose))],
    );
  }
}
