// "Kaydedilenler": bookmarked messages, stored on this computer (karar 0030).

import 'package:flutter/material.dart';

import '../core/models.dart';
import 'messages.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

Future<void> showSavedMessages(BuildContext context) {
  return showDialog<void>(context: context, builder: (_) => const _SavedDialog());
}

class _SavedDialog extends StatefulWidget {
  const _SavedDialog();

  @override
  State<_SavedDialog> createState() => _SavedDialogState();
}

class _SavedDialogState extends State<_SavedDialog> {
  String _q = '';

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final q = _q.toLowerCase();
    final list = app.saved
        .where((m) => q.isEmpty || m.text.toLowerCase().contains(q) || m.from.toLowerCase().contains(q) || m.buffer.toLowerCase().contains(q))
        .toList();
    return Dialog(
      insetPadding: const EdgeInsets.all(32),
      child: SizedBox(
        width: 640,
        height: 620,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsetsDirectional.fromSTEB(22, 20, 12, 4),
            child: Row(children: [
              Icon(Icons.bookmark, color: MagnupColors.accent),
              const SizedBox(width: 10),
              Text(l10n.savedTitle, style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w700)),
              const Spacer(),
              IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.of(context).pop(), icon: const Icon(Icons.close)),
            ]),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(22, 0, 22, 12),
            child: Text(
              l10n.savedHelp,
              style: TextStyle(color: MagnupColors.muted, fontSize: 13),
            ),
          ),
          if (app.saved.isNotEmpty)
            Padding(
              padding: const EdgeInsets.fromLTRB(22, 0, 22, 10),
              child: TextField(
                decoration: InputDecoration(prefixIcon: const Icon(Icons.search), hintText: l10n.savedSearchHint, isDense: true),
                onChanged: (v) => setState(() => _q = v),
              ),
            ),
          Divider(height: 1, color: MagnupColors.border),
          Expanded(
            child: list.isEmpty
                ? _Empty(searching: app.saved.isNotEmpty)
                : ListView.separated(
                    padding: const EdgeInsets.symmetric(vertical: 8),
                    itemCount: list.length,
                    separatorBuilder: (_, __) => Divider(height: 1, indent: 22, endIndent: 22, color: MagnupColors.border),
                    itemBuilder: (_, i) => _SavedTile(message: list[i]),
                  ),
          ),
        ]),
      ),
    );
  }
}

class _Empty extends StatelessWidget {
  const _Empty({required this.searching});
  final bool searching;

  @override
  Widget build(BuildContext context) {
    return Center(
      child: Column(mainAxisSize: MainAxisSize.min, children: [
        Icon(searching ? Icons.search_off : Icons.bookmark_border, size: 48, color: MagnupColors.muted),
        const SizedBox(height: 12),
        Text(searching ? l10n.commonNoResults : l10n.savedEmpty,
            style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 16)),
        const SizedBox(height: 4),
        if (!searching)
          Text(l10n.savedEmptyHint, style: TextStyle(color: MagnupColors.muted)),
      ]),
    );
  }
}

class _SavedTile extends StatelessWidget {
  const _SavedTile({required this.message});
  final SavedMessage message;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final m = message;
    final exists = app.sessions.containsKey(m.accountId);
    return InkWell(
      onTap: exists
          ? () {
              app.sessions[m.accountId]!.buffer(m.buffer);
              app.select(m.accountId, m.buffer);
              Navigator.of(context).pop();
            }
          : null,
      child: Padding(
        padding: const EdgeInsetsDirectional.fromSTEB(22, 12, 12, 12),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          NickAvatar(nick: m.from, size: 36),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Row(children: [
                Text(m.from, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.nick(m.from))),
                const SizedBox(width: 8),
                Flexible(
                  child: Text(
                    '${m.buffer} · ${m.network} · ${dayLabel(m.time)} ${hhmm(m.time)}',
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(fontSize: 12.5, color: MagnupColors.muted),
                  ),
                ),
              ]),
              const SizedBox(height: 3),
              Text(m.text, style: const TextStyle(fontSize: 14.5, height: 1.4)),
            ]),
          ),
          IconButton(
            tooltip: l10n.savedRemove,
            icon: Icon(Icons.bookmark_remove_outlined, color: MagnupColors.muted),
            onPressed: () => app.removeSaved(m),
          ),
        ]),
      ),
    );
  }
}
