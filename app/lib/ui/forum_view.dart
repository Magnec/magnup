// A forum channel (karar 0039): posts as cards with title, tags, author and activity;
// each post's conversation opens in the thread panel.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/guest.dart';
import '../core/models.dart';
import 'composer_actions.dart';
import 'message_extras.dart';
import 'messages.dart' show dayLabel, hhmm;
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class ForumView extends StatefulWidget {
  const ForumView({super.key, required this.session, required this.buffer});
  final AccountSession session;
  final Buffer buffer;

  @override
  State<ForumView> createState() => _ForumViewState();
}

class _ForumViewState extends State<ForumView> {
  String? _tag;
  bool _newest = false;
  String _q = '';

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = widget.session;
    final b = widget.buffer;
    var posts = b.lines.where((l) => l.msgid != null && l.extra?['title'] is String && !l.deleted).toList();
    if (_tag != null) posts = posts.where((l) => (l.extra!['tags'] as List<dynamic>? ?? []).contains(_tag)).toList();
    if (_q.isNotEmpty) {
      posts = posts.where((l) => '${l.extra!['title']} ${l.text}'.toLowerCase().contains(_q)).toList();
    }
    DateTime activity(ChatLine l) => _newest ? l.time : (l.lastReply ?? l.time);
    posts.sort((a, c) => activity(c).compareTo(activity(a)));
    final canPost = s.can(P.send, b);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: EdgeInsets.fromLTRB(MediaQuery.sizeOf(context).width < 600 ? 12 : 20, 14, MediaQuery.sizeOf(context).width < 600 ? 12 : 20, 8),
        child: Row(children: [
          Expanded(
            child: TextField(
              decoration: InputDecoration(isDense: true, prefixIcon: const Icon(Icons.search, size: 19), hintText: l10n.forumSearchHint),
              onChanged: (v) => setState(() => _q = v.toLowerCase()),
            ),
          ),
          const SizedBox(width: 10),
          PopupMenuButton<bool>(
            tooltip: l10n.forumSort,
            color: MagnupColors.panel2,
            onSelected: (v) => setState(() => _newest = v),
            itemBuilder: (_) => [
              PopupMenuItem(value: false, child: Text(l10n.forumSortActivity)),
              PopupMenuItem(value: true, child: Text(l10n.forumSortNewest)),
            ],
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 8),
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                Icon(Icons.sort, size: 19, color: MagnupColors.muted),
                // Phones: the icon alone (its tooltip names it).
                if (MediaQuery.sizeOf(context).width >= 600) ...[const SizedBox(width: 6), Text(_newest ? l10n.forumNew : l10n.forumActivity)],
              ]),
            ),
          ),
          const SizedBox(width: 8),
          if (MediaQuery.sizeOf(context).width < 600)
            IconButton.filled(
              tooltip: l10n.forumNewPost,
              onPressed: canPost ? () => showForumPostDialog(context, s, b, b.tags) : null,
              icon: const Icon(Icons.post_add_outlined),
            )
          else
            Flexible(
              child: FilledButton.icon(
                onPressed: canPost ? () => showForumPostDialog(context, s, b, b.tags) : null,
                icon: const Icon(Icons.post_add_outlined, size: 18),
                label: Text(l10n.forumNewPost, overflow: TextOverflow.ellipsis),
              ),
            ),
        ]),
      ),
      if (b.tags.isNotEmpty)
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 0, 20, 8),
          child: Wrap(spacing: 6, runSpacing: 6, children: [
            TagChip(l10n.commonAll, selected: _tag == null, onTap: () => setState(() => _tag = null)),
            for (final t in b.tags) TagChip(t, selected: _tag == t, onTap: () => setState(() => _tag = _tag == t ? null : t)),
          ]),
        ),
      Expanded(
        child: posts.isEmpty
            ? Center(
                child: Column(mainAxisSize: MainAxisSize.min, children: [
                  Icon(Icons.forum_outlined, size: 48, color: MagnupColors.muted),
                  const SizedBox(height: 10),
                  Text(_tag == null && _q.isEmpty ? l10n.forumEmpty : l10n.forumEmptyFilter, style: TextStyle(color: MagnupColors.muted)),
                ]),
              )
            : ListView.separated(
                padding: const EdgeInsets.fromLTRB(20, 4, 20, 20),
                itemCount: posts.length + (b.historyEnd ? 0 : 1),
                separatorBuilder: (_, __) => const SizedBox(height: 10),
                itemBuilder: (ctx, i) {
                  if (i >= posts.length) {
                    return Center(
                      child: TextButton(onPressed: () => app.loadOlder(s.info.id, b.name), child: Text(l10n.forumOlder)),
                    );
                  }
                  final p = posts[i];
                  final tags = [for (final t in (p.extra!['tags'] as List<dynamic>? ?? [])) '$t'];
                  return Material(
                    color: MagnupColors.panel2,
                    borderRadius: BorderRadius.circular(14),
                    child: InkWell(
                      borderRadius: BorderRadius.circular(14),
                      onTap: () => app.openThreadOf(s.info.id, b.name, p.msgid!),
                      child: Container(
                        padding: const EdgeInsets.all(16),
                        decoration: BoxDecoration(borderRadius: BorderRadius.circular(14), border: Border.all(color: MagnupColors.border)),
                        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                          Text('${p.extra!['title']}', style: const TextStyle(fontSize: 16.5, fontWeight: FontWeight.w800)),
                          if (tags.isNotEmpty) ...[
                            const SizedBox(height: 6),
                            Wrap(spacing: 6, runSpacing: 4, children: [for (final t in tags) TagChip(t)]),
                          ],
                          const SizedBox(height: 8),
                          Text(p.text, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted)),
                          const SizedBox(height: 10),
                          Row(children: [
                            NickAvatar(nick: p.from ?? '', size: 22),
                            const SizedBox(width: 8),
                            Text(shownNameTagged(p.from ?? ''), style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13)),
                            const SizedBox(width: 8),
                            Text('${dayLabel(p.time)} ${hhmm(p.time)}', style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                            const Spacer(),
                            Icon(Icons.chat_bubble_outline, size: 15, color: MagnupColors.muted),
                            const SizedBox(width: 4),
                            Text('${p.replies}', style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                            if (p.lastReply != null) ...[
                              const SizedBox(width: 10),
                              Text('son: ${dayLabel(p.lastReply!)} ${hhmm(p.lastReply!)}', style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
                            ],
                          ]),
                        ]),
                      ),
                    ),
                  );
                },
              ),
      ),
    ]);
  }
}
