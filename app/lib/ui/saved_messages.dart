// "Kaydedilenler": bookmarked messages (karar 0030). Since 4.2 those of Magnup accounts
// are kept on their servers too, so every device shows them; encrypted private messages
// and IRC messages stay on the device (docs/OZELLIKLER-4-2.md).

import 'package:flutter/material.dart';

import '../core/app_state.dart';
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
      insetPadding: MediaQuery.sizeOf(context).width < 600 ? const EdgeInsets.all(8) : const EdgeInsets.all(32),
      child: SizedBox(
        width: 640,
        height: 620,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsetsDirectional.fromSTEB(22, 20, 12, 4),
            child: Row(children: [
              Icon(Icons.bookmark, color: MagnupColors.accent),
              const SizedBox(width: 10),
              Expanded(child: Text(l10n.savedTitle, style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w700))),
              IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.of(context).pop(), icon: const Icon(Icons.close)),
            ]),
          ),
          // Everything under the title scrolls together, so a short screen or large text
          // still reaches the list.
          Expanded(
            child: CustomScrollView(slivers: [
          SliverToBoxAdapter(child: Padding(
            padding: const EdgeInsets.fromLTRB(22, 0, 22, 4),
            child: Text(
              l10n.savedHelp,
              style: TextStyle(color: MagnupColors.muted, fontSize: 13),
            ),
          )),
          SliverToBoxAdapter(child: SwitchListTile(
            contentPadding: const EdgeInsetsDirectional.fromSTEB(22, 0, 16, 0),
            dense: true,
            value: app.savedSync,
            title: Text(l10n.savedSyncTitle),
            subtitle: Text(app.savedSync ? l10n.savedSyncOn : l10n.savedSyncOff, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
            onChanged: (on) async {
              if (on) {
                await app.setSavedSync(true);
                return;
              }
              final clear = await showDialog<bool>(
                context: context,
                builder: (ctx) => AlertDialog(
                  title: Text(l10n.savedSyncOffTitle),
                  scrollable: true,
                  content: Text(l10n.savedSyncOffBody),
                  actions: [
                    TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
                    TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.savedSyncKeep)),
                    FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.savedSyncClear)),
                  ],
                ),
              );
              if (clear != null) await app.setSavedSync(false, clearServer: clear);
            },
          )),
          if (app.saved.isNotEmpty)
            SliverToBoxAdapter(child: Padding(
              padding: const EdgeInsets.fromLTRB(22, 0, 22, 10),
              child: TextField(
                decoration: InputDecoration(prefixIcon: const Icon(Icons.search), hintText: l10n.savedSearchHint, isDense: true),
                onChanged: (v) => setState(() => _q = v),
              ),
            )),
          SliverToBoxAdapter(child: Divider(height: 1, color: MagnupColors.border)),
          if (list.isEmpty)
            SliverFillRemaining(hasScrollBody: false, child: _Empty(searching: app.saved.isNotEmpty))
          else
            SliverPadding(
              padding: const EdgeInsets.symmetric(vertical: 8),
              sliver: SliverList.separated(
                itemCount: list.length,
                separatorBuilder: (_, __) => Divider(height: 1, indent: 22, endIndent: 22, color: MagnupColors.border),
                itemBuilder: (_, i) => _SavedTile(message: list[i]),
              ),
            ),
            ]),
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
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
        Icon(searching ? Icons.search_off : Icons.bookmark_border, size: 48, color: MagnupColors.muted),
        const SizedBox(height: 12),
        Text(searching ? l10n.commonNoResults : l10n.savedEmpty,
            style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 16)),
        const SizedBox(height: 4),
        if (!searching)
          Text(l10n.savedEmptyHint, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)),
      ]),
      ),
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
    final exists = app.sessions.containsKey(m.accountId) && m.buffer.isNotEmpty;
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
              if (m.gone)
                Text(m.text.isEmpty ? l10n.savedGone : '${m.text}\n${l10n.savedGone}',
                    style: TextStyle(fontSize: 14.5, height: 1.4, fontStyle: FontStyle.italic, color: MagnupColors.muted))
              else
                Text(m.text, style: const TextStyle(fontSize: 14.5, height: 1.4)),
              if (m.deviceOnly && (app.sessions[m.accountId]?.isMagnup ?? false))
                Padding(
                  padding: const EdgeInsets.only(top: 2),
                  child: Row(children: [
                    Icon(Icons.smartphone_rounded, size: 13, color: MagnupColors.muted),
                    const SizedBox(width: 4),
                    Text(l10n.savedDeviceOnly, style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
                  ]),
                ),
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
