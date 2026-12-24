// "Kanal listesi": the server's channels from /list, searchable, joinable.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

Future<void> showChannelListDialog(BuildContext context, String accountId) {
  return showDialog<void>(context: context, builder: (_) => _ChannelListDialog(accountId: accountId));
}

class _ChannelListDialog extends StatefulWidget {
  const _ChannelListDialog({required this.accountId});
  final String accountId;

  @override
  State<_ChannelListDialog> createState() => _ChannelListDialogState();
}

class _ChannelListDialogState extends State<_ChannelListDialog> {
  String _query = '';
  bool _requested = false;
  AppState? _app;

  @override
  void dispose() {
    _app?.channelListDialogOpen = false;
    super.dispose();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_requested) return;
    _requested = true;
    final app = AppScope.of(context);
    _app = app;
    app.channelListDialogOpen = true;
    final s = app.sessions[widget.accountId];
    // Ask the server unless a fresh list is already on the way or present.
    if (s != null && s.channelList == null && !s.listLoading && s.state == ConnState.connected) {
      WidgetsBinding.instance.addPostFrameCallback((_) => app.requestChannelList(widget.accountId));
    }
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    final q = _query.toLowerCase();
    final all = s?.channelList ?? const <ChannelListEntry>[];
    final shown = q.isEmpty
        ? all
        : all.where((c) => c.name.toLowerCase().contains(q) || c.topic.toLowerCase().contains(q)).toList();
    final joined = {for (final b in s?.buffers.values ?? const <Buffer>[]) if (b.isChannel && b.joined) b.name.toLowerCase()};

    return Dialog(
      backgroundColor: MagnupColors.panel,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 680, maxHeight: 720),
        child: MinHeightScroll(minHeight: 420, child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsetsDirectional.fromSTEB(24, 20, 12, 4),
            child: Row(children: [
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(l10n.chanListTitle, style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w700)),
                  const SizedBox(height: 2),
                  Text(
                    s == null
                        ? ''
                        : (s.listLoading
                            ? l10n.chanListLoading(s.info.name)
                            : '${s.info.name} · ${l10n.chanListCount(all.length)}'
                                '${s.channelListTotal > all.length ? ' (${l10n.chanListBusiest(all.length, s.channelListTotal)})' : ''}'),
                    style: TextStyle(color: MagnupColors.muted, fontSize: 13),
                  ),
                ]),
              ),
              IconButton(
                tooltip: l10n.commonRefresh,
                onPressed: s == null || s.listLoading || s.state != ConnState.connected
                    ? null
                    : () => app.requestChannelList(widget.accountId),
                icon: const Icon(Icons.refresh),
              ),
              IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.of(context).pop(), icon: const Icon(Icons.close)),
            ]),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(24, 8, 24, 8),
            child: TextField(
              autofocus: true,
              onChanged: (v) => setState(() => _query = v),
              decoration: InputDecoration(hintText: l10n.chanListSearchHint, prefixIcon: const Icon(Icons.search)),
            ),
          ),
          Expanded(
            child: s != null && s.listLoading && all.isEmpty
                ? const Center(child: CircularProgressIndicator())
                : shown.isEmpty
                    ? Center(
                        child: Text(all.isEmpty ? l10n.commonListEmpty : l10n.chanListNoMatch,
                            style: TextStyle(color: MagnupColors.muted)))
                    : ListView.separated(
                        padding: const EdgeInsets.fromLTRB(12, 0, 12, 16),
                        itemCount: shown.length,
                        separatorBuilder: (_, __) => Divider(height: 1, color: MagnupColors.border),
                        itemBuilder: (_, i) {
                          final c = shown[i];
                          final isJoined = joined.contains(c.name.toLowerCase());
                          return ListTile(
                            leading: Text('#', style: TextStyle(fontSize: 22, color: MagnupColors.muted)),
                            title: Text(c.name.startsWith('#') ? c.name.substring(1) : c.name,
                                style: const TextStyle(fontWeight: FontWeight.w600)),
                            subtitle: c.topic.isEmpty
                                ? null
                                : Text(c.topic, maxLines: 2, overflow: TextOverflow.ellipsis,
                                    style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                            trailing: Row(mainAxisSize: MainAxisSize.min, children: [
                              Icon(Icons.group_outlined, size: 16, color: MagnupColors.muted),
                              const SizedBox(width: 4),
                              SizedBox(
                                width: 44,
                                child: Text('${c.users}', style: TextStyle(color: MagnupColors.muted)),
                              ),
                              if (isJoined && (s?.find(c.name)?.hidden ?? false))
                                // Hidden from the list (4.2): bring it back.
                                Padding(
                                  padding: const EdgeInsetsDirectional.only(end: 6),
                                  child: TextButton(
                                    onPressed: () => app.setChannelHidden(widget.accountId, c.name, false),
                                    child: Text(l10n.sideUnhideChannel),
                                  ),
                                ),
                              isJoined
                                  ? OutlinedButton(
                                      onPressed: () {
                                        app.select(widget.accountId, c.name);
                                        Navigator.of(context).pop();
                                      },
                                      child: Text(l10n.commonOpen),
                                    )
                                  : FilledButton(
                                      onPressed: () {
                                        app.command(widget.accountId, '/join ${c.name}');
                                        Navigator.of(context).pop();
                                      },
                                      child: Text(l10n.blEnter),
                                    ),
                            ]),
                          );
                        },
                      ),
          ),
        ])),
      ),
    );
  }
}
