// Ana Sayfa (karar 0043): what is happening on the server right now — who is talking in
// which room, upcoming events, latest announcements, who is online, open game tables.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'events_ui.dart';
import 'games_ui.dart';
import 'magnup_pages.dart';
import 'scope.dart';
import 'server_brand.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class HomeOverview extends StatelessWidget {
  const HomeOverview({super.key, required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = session;
    final me = (s.nick ?? '').toLowerCase();
    final rooms = [for (final b in s.buffers.values) if (b.isChannel && b.voiceRoom) b]..sort((a, b) => a.name.compareTo(b.name));
    final busy = [for (final b in rooms) if (s.voice[b.name.toLowerCase()]?.isNotEmpty ?? false) b];
    final now = DateTime.now().millisecondsSinceEpoch;
    final upcoming = [for (final e in s.events) if (((e['ends'] as num?) ?? ((e['starts'] as num?) ?? 0) + 7200000) > now && e['cancelled'] != true) e].take(3).toList();
    final online = [for (final e in s.presence.entries) if (e.value != 'offline' && e.key.toLowerCase() != me && !s.bots.contains(e.key.toLowerCase())) e.key]..sort();
    final news = newsChannels(s);
    final hour = DateTime.now().hour;
    final hello = hour < 6 ? l10n.greetNight : hour < 12 ? l10n.greetMorning : hour < 18 ? l10n.greetDay : l10n.greetEvening;

    final cards = <Widget>[
      _Card(
        icon: Icons.graphic_eq,
        title: l10n.homeInVoice,
        action: null,
        child: busy.isEmpty
            ? Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(l10n.homeNobodyInVoice, style: TextStyle(color: MagnupColors.muted)),
                if (rooms.isNotEmpty) ...[
                  const SizedBox(height: 8),
                  Wrap(spacing: 6, runSpacing: 6, children: [
                    for (final b in rooms.take(6))
                      ActionChip(avatar: const Icon(Icons.volume_up_rounded, size: 16), label: Text(b.name.substring(1)), onPressed: () => app.select(s.info.id, b.name)),
                  ]),
                ],
              ])
            : Column(children: [
                for (final b in busy)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 10),
                    child: Row(children: [
                      Icon(Icons.volume_up_rounded, size: 20, color: MagnupColors.online),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                          Text(b.name.substring(1), style: const TextStyle(fontWeight: FontWeight.w700)),
                          const SizedBox(height: 4),
                          Wrap(spacing: -6, children: [
                            for (final p in s.voice[b.name.toLowerCase()]!.take(8))
                              Tooltip(
                                message: p['user'] as String? ?? '',
                                child: Container(
                                  decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: MagnupColors.panel2, width: 2)),
                                  child: NickAvatar(nick: p['user'] as String? ?? '?', size: 28),
                                ),
                              ),
                            if (s.voice[b.name.toLowerCase()]!.length > 8)
                              Padding(padding: const EdgeInsetsDirectional.only(start: 10, top: 6), child: Text('+${s.voice[b.name.toLowerCase()]!.length - 8}', style: TextStyle(color: MagnupColors.muted))),
                          ]),
                        ]),
                      ),
                      FilledButton.tonal(onPressed: () => app.select(s.info.id, b.name), child: Text(l10n.commonJoin)),
                    ]),
                  ),
              ]),
      ),
      _Card(
        icon: Icons.event_outlined,
        title: l10n.homeUpcoming,
        action: TextButton(onPressed: () => app.select(s.info.id, '~events'), child: Text(l10n.commonSeeAll)),
        child: upcoming.isEmpty
            ? Text(s.can(P.events) ? l10n.homeNoEventsCreate : l10n.homeNoEvents, style: TextStyle(color: MagnupColors.muted))
            : Column(children: [for (final e in upcoming) EventCard(session: s, event: e, app: app, compact: true, live: ((e['starts'] as num?) ?? 0) <= now)]),
      ),
      if (news.isNotEmpty)
        _Card(
          icon: Icons.campaign_outlined,
          title: l10n.homeNews,
          action: TextButton(onPressed: () => app.select(s.info.id, '~news'), child: Text(l10n.commonSeeAll)),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            for (final (b, l) in _latestNews(news).take(3))
              InkWell(
                onTap: () => l.msgid != null ? app.openMessage(s.info.id, b.name, l.msgid!) : app.select(s.info.id, b.name),
                child: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 6),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text('${b.name} · ${l.from ?? ''}', style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                    Text(l.text, maxLines: 2, overflow: TextOverflow.ellipsis),
                  ]),
                ),
              ),
          ]),
        ),
      _Card(
        icon: Icons.people_outline,
        title: l10n.homeOnlineCount(online.length),
        action: null,
        child: online.isEmpty
            ? Text(l10n.homeNobodyOnline, style: TextStyle(color: MagnupColors.muted))
            : Wrap(spacing: 10, runSpacing: 10, children: [
                for (final n in online.take(24))
                  Tooltip(
                    message: l10n.homePrivateMsgTo(n),
                    child: InkWell(
                      borderRadius: BorderRadius.circular(24),
                      onTap: () => app.select(s.info.id, s.buffer(n).name),
                      child: NickAvatar(nick: n, size: 36, online: true, away: s.presence[n] == 'away', dnd: s.presence[n] == 'dnd'),
                    ),
                  ),
              ]),
      ),
      _Card(
        icon: Icons.sports_esports_outlined,
        title: l10n.homeGameTables,
        action: TextButton(onPressed: () => app.select(s.info.id, '~games'), child: Text(l10n.pageGames)),
        child: OpenTablesSummary(session: s),
      ),
    ];

    return LayoutBuilder(builder: (context, c) {
      final cols = c.maxWidth >= 900 ? 2 : 1;
      final branded = s.brandBanner != null || s.brandIcon != null || s.brandDescription != null;
      return ListView(padding: const EdgeInsets.fromLTRB(16, 16, 16, 24), children: [
        // The server's identity (karar 0046): banner, logo, name and description.
        if (branded) ...[
          ServerBanner(
            session: s,
            height: c.maxWidth < 600 ? 150 : 190,
            radius: 16,
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
                ServerLogo(session: s, size: c.maxWidth < 600 ? 52 : 68, radius: 16, border: Colors.black.withValues(alpha: 0.35)),
                const SizedBox(width: 14),
                Expanded(
                  child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(s.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: c.maxWidth < 600 ? 20 : 26, fontWeight: FontWeight.w900, color: Colors.white, shadows: const [Shadow(blurRadius: 8, color: Colors.black54)])),
                    if (s.brandDescription != null)
                      Text(s.brandDescription!, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(color: Colors.white70, fontSize: 13.5)),
                  ]),
                ),
              ]),
            ),
          ),
          const SizedBox(height: 18),
        ],
        Text('$hello, ${s.nick ?? ''}', style: const TextStyle(fontSize: 22, fontWeight: FontWeight.w800)),
        const SizedBox(height: 2),
        Text(l10n.homeWhatsUp(s.network ?? s.info.name), style: TextStyle(color: MagnupColors.muted)),
        if (s.inboxUnread > 0) ...[
          const SizedBox(height: 12),
          Material(
            color: MagnupColors.accent.withValues(alpha: 0.12),
            borderRadius: BorderRadius.circular(12),
            child: ListTile(
              leading: Icon(Icons.inbox_outlined, color: MagnupColors.accent),
              title: Text(l10n.homeInboxNew(s.inboxUnread)),
              trailing: const Icon(Icons.chevron_right),
              onTap: () => app.select(s.info.id, '~inbox'),
            ),
          ),
        ],
        const SizedBox(height: 16),
        if (cols == 1)
          ...cards
        else
          Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Expanded(child: Column(children: [for (var i = 0; i < cards.length; i += 2) cards[i]])),
            const SizedBox(width: 12),
            Expanded(child: Column(children: [for (var i = 1; i < cards.length; i += 2) cards[i]])),
          ]),
      ]);
    });
  }

  static List<(Buffer, ChatLine)> _latestNews(List<Buffer> news) {
    final out = <(Buffer, ChatLine)>[];
    for (final b in news) {
      for (final l in b.lines) {
        if ((l.kind == LineKind.message || l.kind == LineKind.action) && l.text.trim().isNotEmpty) out.add((b, l));
      }
    }
    out.sort((a, b) => b.$2.time.compareTo(a.$2.time));
    return out;
  }
}

class _Card extends StatelessWidget {
  const _Card({required this.icon, required this.title, required this.child, this.action});
  final IconData icon;
  final String title;
  final Widget child;
  final Widget? action;

  @override
  Widget build(BuildContext context) => Container(
        margin: const EdgeInsets.only(bottom: 12),
        padding: const EdgeInsetsDirectional.fromSTEB(16, 10, 10, 14),
        decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(16), border: Border.all(color: MagnupColors.border)),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          SizedBox(
            height: 40,
            child: Row(children: [
              Icon(icon, size: 20, color: MagnupColors.accent),
              const SizedBox(width: 8),
              Expanded(child: Text(title, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 15))),
              if (action != null) action!,
            ]),
          ),
          const SizedBox(height: 4),
          Padding(padding: const EdgeInsetsDirectional.only(end: 6), child: child),
        ]),
      );
}
