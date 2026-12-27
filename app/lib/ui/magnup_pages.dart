// Pages of a Magnup server besides its channels (karar 0043): Ana Sayfa, Mesaj Kutusu, Destek (5.0),
// Etkinlikler, Duyurular, Kurallar, Radyo, Oyunlar. A page is selected like a window,
// under a name that starts with "~".

import 'package:flutter/material.dart';

import '../core/guest.dart';
import '../core/models.dart';
import 'events_ui.dart';
import 'games_ui.dart';
import 'home_overview.dart';
import 'inbox_ui.dart';
import 'radio_ui.dart';
import 'notifications_ui.dart';
import 'scope.dart';
import 'support_ui.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class MagnupPageInfo {
  const MagnupPageInfo(this.key, this.icon, this.title);
  final String key;
  final IconData icon;
  final String title;
}

List<MagnupPageInfo> get magnupPages => <MagnupPageInfo>[
  MagnupPageInfo('~home', Icons.home_outlined, l10n.pageHome),
  MagnupPageInfo('~inbox', Icons.inbox_outlined, l10n.pageInbox),
  MagnupPageInfo('~support', Icons.support_agent, l10n.pageSupport),
  MagnupPageInfo('~bridges', Icons.hub_outlined, l10n.pageBridges),
  MagnupPageInfo('~events', Icons.event_outlined, l10n.pageEvents),
  MagnupPageInfo('~news', Icons.campaign_outlined, l10n.pageNews),
  MagnupPageInfo('~rules', Icons.gavel_outlined, l10n.pageRules),
  MagnupPageInfo('~radio', Icons.podcasts, l10n.pageRadio),
  MagnupPageInfo('~games', Icons.sports_esports_outlined, l10n.pageGames),
];

MagnupPageInfo? magnupPage(String key) {
  for (final p in magnupPages) {
    if (p.key == key) return p;
  }
  return null;
}

/// Read-only (announcement) channels I am in.
List<Buffer> newsChannels(AccountSession s) =>
    [for (final b in s.buffers.values) if (b.isChannel && b.joined && !b.voiceRoom && b.writeMode != 'everyone') b]..sort((a, b) => a.name.compareTo(b.name));

class MagnupPageView extends StatelessWidget {
  const MagnupPageView({super.key, required this.session, required this.page});
  final AccountSession session;
  final String page;

  @override
  Widget build(BuildContext context) {
    final info = magnupPage(page) ?? magnupPages.first;
    final phone = MediaQuery.sizeOf(context).width < 600;
    final app = AppScope.of(context);
    return PanelCard(
      child: MinHeightScroll(
      minHeight: screenMinHeight(context) - 100,
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Container(
          constraints: BoxConstraints(minHeight: phone ? 56 : 68),
          padding: EdgeInsets.symmetric(horizontal: phone ? 2 : 16, vertical: 4),
          child: Row(children: [
            if (phone)
              Builder(
                builder: (ctx) => IconButton(
                  tooltip: l10n.pagesChannelsServers,
                  icon: Badge(
                    isLabelVisible: app.sessions.values.any((x) => x.buffers.values.any((bb) => bb.highlighted)) || otherServersActive(app),
                    smallSize: 8,
                    child: const Icon(Icons.menu_rounded),
                  ),
                  onPressed: () => Scaffold.of(ctx).openDrawer(),
                ),
              ),
            Icon(info.icon, size: phone ? 21 : 26, color: MagnupColors.muted),
            SizedBox(width: phone ? 8 : 12),
            Expanded(
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(info.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: phone ? 17 : 19, fontWeight: FontWeight.w800)),
                if (!phone) Text(session.network ?? session.info.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
              ]),
            ),
            if (phone) const NotificationBell(compact: true),
          ]),
        ),
        Divider(height: 1, color: MagnupColors.border),
        Expanded(child: _body(context, info.key)),
      ]),
      ),
    );
  }

  Widget _body(BuildContext context, String key) => switch (key) {
        '~home' => HomeOverview(session: session),
        '~inbox' => InboxView(session: session),
        '~support' => SupportView(session: session),
        '~bridges' => BridgesView(session: session),
        '~events' => EventsView(session: session),
        '~news' => _News(session: session),
        '~rules' => _Rules(session: session),
        '~radio' => RadioView(session: session),
        '~games' => GamesView(session: session),
        _ => const SizedBox.shrink(),
      };
}

/// A friendly empty page: icon, a line, and what to do.
class EmptyPage extends StatelessWidget {
  const EmptyPage({super.key, required this.icon, required this.title, required this.text, this.action});
  final IconData icon;
  final String title, text;
  final Widget? action;

  @override
  Widget build(BuildContext context) => Center(
        // Scrolls when it does not fit (a phone on its side, large text).
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(28),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Container(
              width: 64,
              height: 64,
              decoration: BoxDecoration(color: MagnupColors.accent.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(18)),
              child: Icon(icon, size: 30, color: MagnupColors.accent),
            ),
            const SizedBox(height: 16),
            Text(title, textAlign: TextAlign.center, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w700)),
            const SizedBox(height: 6),
            ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 420),
              child: Text(text, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted, height: 1.4)),
            ),
            if (action != null) ...[const SizedBox(height: 16), action!],
          ]),
        ),
      );
}

class _Rules extends StatelessWidget {
  const _Rules({required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final rules = (session.safety['rules'] as String? ?? '').trim();
    if (rules.isEmpty) {
      return EmptyPage(
        icon: Icons.gavel_outlined,
        title: l10n.rulesNone,
        text: session.can(P.manageServer) ? l10n.rulesNoneAdmin : l10n.rulesNoneMember,
      );
    }
    final accepted = session.safety['rules_accepted'];
    return ListView(padding: const EdgeInsets.all(24), children: [
      Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 720),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(l10n.rulesTitle(session.network ?? l10n.welcomeServerFallback), style: const TextStyle(fontSize: 22, fontWeight: FontWeight.w800)),
            const SizedBox(height: 6),
            if (accepted is num)
              Text(l10n.rulesAccepted(_date(accepted.toInt())), style: TextStyle(color: MagnupColors.online, fontSize: 13)),
            const SizedBox(height: 18),
            for (final (i, line) in rules.split('\n').where((l) => l.trim().isNotEmpty).indexed)
              Padding(
                padding: const EdgeInsets.only(bottom: 12),
                child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Container(
                    width: 28,
                    height: 28,
                    alignment: Alignment.center,
                    decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(8), border: Border.all(color: MagnupColors.border)),
                    child: Text('${i + 1}', style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.accent)),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: SelectableText(line.trim().replaceFirst(RegExp(r'^(\d+[.)]|[-*•])\s*'), ''), style: const TextStyle(fontSize: 15, height: 1.45)),
                  ),
                ]),
              ),
          ]),
        ),
      ),
    ]);
  }

  static String _date(int ms) {
    final d = DateTime.fromMillisecondsSinceEpoch(ms);
    return '${d.day.toString().padLeft(2, '0')}.${d.month.toString().padLeft(2, '0')}.${d.year}';
  }
}

class _News extends StatelessWidget {
  const _News({required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final list = newsChannels(session);
    if (list.isEmpty) {
      return EmptyPage(
        icon: Icons.campaign_outlined,
        title: l10n.newsNone,
        text: session.can(P.manageChannel)
            ? l10n.newsNoneAdmin
            : l10n.newsNoneMember,
      );
    }
    return ListView(padding: const EdgeInsets.all(16), children: [
      for (final b in list) ...[
        Material(
          color: MagnupColors.panel2,
          borderRadius: BorderRadius.circular(14),
          child: InkWell(
            borderRadius: BorderRadius.circular(14),
            onTap: () => app.select(session.info.id, b.name),
            child: Padding(
              padding: const EdgeInsets.all(14),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Row(children: [
                  Icon(Icons.campaign_outlined, size: 20, color: MagnupColors.accent),
                  const SizedBox(width: 8),
                  Expanded(child: Text(b.name, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15.5))),
                  if (b.unread > 0)
                    Container(
                      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
                      decoration: BoxDecoration(color: MagnupColors.accent, borderRadius: BorderRadius.circular(10)),
                      child: Text(l10n.newsUnread(b.unread), style: TextStyle(color: MagnupColors.onAccent, fontSize: 12, fontWeight: FontWeight.w700)),
                    ),
                  Icon(Icons.chevron_right, color: MagnupColors.muted),
                ]),
                const SizedBox(height: 8),
                ..._latest(b),
              ]),
            ),
          ),
        ),
        const SizedBox(height: 12),
      ],
    ]);
  }

  List<Widget> _latest(Buffer b) {
    final lines = b.lines.where((l) => (l.kind == LineKind.message || l.kind == LineKind.action) && l.text.trim().isNotEmpty).toList();
    if (lines.isEmpty) return [Text(l10n.newsEmpty, style: TextStyle(color: MagnupColors.muted, fontSize: 13.5))];
    return [
      for (final l in lines.reversed.take(3))
        Padding(
          padding: const EdgeInsets.only(top: 6),
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text('${shownNameTagged(l.from ?? '')}: ', style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13.5)),
            Expanded(child: Text(l.text, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.text, fontSize: 13.5))),
          ]),
        ),
    ];
  }
}
