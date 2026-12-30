// A guest's home page (5.4, karar 0066): a welcome, what is open to them now, what is
// coming up, who is around, and what an account opens. Only what the server's panel shows
// guests is here (`guest.home`).

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/guest.dart';
import '../core/models.dart';
import '../l10n/l10n.dart';
import 'brand.dart';
import 'events_ui.dart' show eventWhen;
import 'games_ui.dart' show TableTile, openTables;
import 'guest_ui.dart' show guestPlays, showGuestRegister;
import 'scope.dart';
import 'server_brand.dart';
import 'theme.dart';
import 'widgets.dart';

/// May someone make an account here by themselves?
bool guestMayRegister(AccountSession s) => s.serverInfo?['registration'] == 'open';

List<Map<String, dynamic>> _homeList(AccountSession s, String k) => [for (final x in (s.guestHome?[k] as List<dynamic>? ?? const [])) (x as Map).cast<String, dynamic>()];

/// Channels that open with an account: names only.
List<Map<String, dynamic>> guestLocked(AccountSession s) => _homeList(s, 'channels');

/// How long the visit still lasts, in words; null when it has no end.
String? guestTimeLeft(GuestVisit g) {
  if (g.expires == null) return null;
  final left = DateTime.fromMillisecondsSinceEpoch(g.expires!).difference(DateTime.now());
  if (left.isNegative) return null;
  if (left.inHours >= 48) return l10n.guestLeftDays(left.inDays);
  if (left.inMinutes >= 60) return l10n.guestLeftHours(left.inHours);
  return l10n.guestLeftMinutes(left.inMinutes.clamp(1, 59));
}

IconData _channelIcon(String kind) => kind == 'voice' || kind == 'stage' ? Icons.volume_up_rounded : (kind == 'forum' ? Icons.forum_outlined : Icons.tag_rounded);

/// A channel that opens with an account: says so, and offers one.
Future<void> showGuestLocked(BuildContext context, AccountSession s, String channel) async {
  final open = guestMayRegister(s);
  final go = await showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(l10n.guestLockedTitle(channel)),
      scrollable: true,
      content: Text(open ? l10n.guestLockedText : l10n.guestLockedClosed),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonClose)),
        if (open) FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.guestMakeAccount)),
      ],
    ),
  );
  if (go == true && context.mounted) await showGuestRegister(context, s);
}

/// One locked channel, in the list beside the page and on the page itself.
class GuestLockedTile extends StatelessWidget {
  const GuestLockedTile({super.key, required this.session, required this.channel});
  final AccountSession session;
  final Map<String, dynamic> channel;

  @override
  Widget build(BuildContext context) {
    final name = '${channel['name']}';
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1),
      child: Material(
        type: MaterialType.transparency,
        child: InkWell(
          borderRadius: BorderRadius.circular(8),
          onTap: () => showGuestLocked(context, session, name),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            child: Row(children: [
              Icon(_channelIcon('${channel['kind']}'), size: 18, color: MagnupColors.muted),
              const SizedBox(width: 12),
              Expanded(child: Text(name.startsWith('#') ? name.substring(1) : name, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 14, color: MagnupColors.muted))),
              const SizedBox(width: 8),
              Icon(Icons.lock_outline_rounded, size: 15, color: MagnupColors.muted, semanticLabel: l10n.guestLocked),
            ]),
          ),
        ),
      ),
    );
  }
}

class GuestHome extends StatelessWidget {
  const GuestHome({super.key, required this.session, required this.beside});
  final AccountSession session;

  /// The list of places stands beside the page: they are not repeated on it.
  final bool beside;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = session;
    final here = s.buffers.values.where((b) => b.isChannel && b.joined).toList()..sort((a, b) => a.name.compareTo(b.name));
    final channels = here.where((b) => !b.voiceRoom).toList();
    final rooms = here.where((b) => b.voiceRoom).toList();
    final tables = guestPlays(s) ? openTables(s) : const <Map<String, dynamic>>[];
    final events = _homeList(s, 'events'), people = _homeList(s, 'people'), locked = guestLocked(s);
    final online = (s.guestHome?['online'] as num?)?.toInt() ?? 0;
    return LayoutBuilder(builder: (context, c) {
      final scale = MediaQuery.textScalerOf(context).scale(1);
      final wide = c.maxWidth >= 820 * scale;
      final now = [
        for (final b in rooms) _RoomRow(session: s, room: b),
        for (final t in tables.take(4)) TableTile(accountId: s.info.id, t: t, dense: true),
      ];
      final coming = [for (final e in events) _EventRow(event: e)];
      final left = [
        if (!beside && channels.isNotEmpty) _Section(title: l10n.guestOpenToYou, children: [for (final b in channels) _ChannelRow(session: s, channel: b)]),
        if (now.isNotEmpty) _Section(title: l10n.guestOpenNow, children: now),
        if (!beside && locked.isNotEmpty)
          // The tiles bring their own edge.
          _Section(title: l10n.guestLocked, children: [Transform.translate(offset: Offset(Directionality.of(context) == TextDirection.ltr ? -20 : 20, 0), child: Column(children: [for (final x in locked) GuestLockedTile(session: s, channel: x)]))]),
      ];
      final right = [
        if (coming.isNotEmpty) _Section(title: l10n.guestEvents, children: coming),
        if (people.isNotEmpty) _Section(title: l10n.guestWhoOnline, children: [_People(session: s, people: people, more: online - people.length)]),
      ];
      return ListView(
        padding: EdgeInsets.fromLTRB(c.maxWidth < 600 ? 14 : 22, c.maxWidth < 600 ? 14 : 22, c.maxWidth < 600 ? 14 : 22, 28),
        children: [
          _Welcome(session: s, channels: channels, online: online, onPlay: guestPlays(s) ? () => app.select(s.info.id, '~games') : null),
          if (wide && left.isNotEmpty && right.isNotEmpty)
            Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Expanded(flex: 3, child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: left)),
              const SizedBox(width: 28),
              Expanded(flex: 2, child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: right)),
            ])
          else ...[...left.take(beside ? 1 : 2), ...right, ...left.skip(beside ? 1 : 2)],
          if (guestMayRegister(s)) _Account(session: s),
        ],
      );
    });
  }
}

class _Welcome extends StatelessWidget {
  const _Welcome({required this.session, required this.channels, required this.online, this.onPlay});
  final AccountSession session;
  final List<Buffer> channels;
  final int online;
  final VoidCallback? onPlay;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = session;
    final about = (s.brandDescription ?? '').trim();
    // Where they may write comes first.
    final first = channels.where((b) => !guestReads(b)).firstOrNull ?? channels.firstOrNull;
    return LayoutBuilder(builder: (context, c) {
      final roomy = c.maxWidth >= 560 * MediaQuery.textScalerOf(context).scale(1);
      final words = Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
        Semantics(header: true, child: Text(l10n.guestHello(shownName(s.nick ?? '')), style: TextStyle(fontSize: roomy ? 28 : 23, height: 1.2, fontWeight: FontWeight.w800, letterSpacing: -0.4))),
        const SizedBox(height: 10),
        Text(
          [about.isEmpty ? l10n.guestHomeText : about, if (online > 0) l10n.guestOnline(online)].join(' '),
          style: TextStyle(fontSize: 15, height: 1.5, color: MagnupColors.muted),
        ),
        const SizedBox(height: 18),
        Wrap(spacing: 10, runSpacing: 10, children: [
          if (first != null)
            FilledButton(
              key: const Key('guestFirst'),
              onPressed: () => app.select(s.info.id, first.name),
              child: Text(guestReads(first) ? l10n.guestReadIn(first.name) : l10n.guestWriteIn(first.name), overflow: TextOverflow.ellipsis),
            ),
          if (onPlay != null) OutlinedButton(onPressed: onPlay, child: Text(l10n.guestPlayNow)),
        ]),
      ]);
      return Container(
        decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(16), border: Border.all(color: MagnupColors.border)),
        clipBehavior: Clip.antiAlias,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          if (s.brandBanner != null) ServerBanner(session: s, height: roomy ? 150 : 96, radius: 0, shade: false),
          Padding(
            padding: EdgeInsets.all(roomy ? 26 : 18),
            child: roomy && s.brandBanner == null
                ? Row(children: [
                    Expanded(child: words),
                    const SizedBox(width: 20),
                    ExcludeSemantics(child: s.brandIcon == null ? const MagnupMascot(size: 124) : ServerLogo(session: s, size: 112, radius: 26)),
                  ])
                : words,
          ),
        ]),
      );
    });
  }
}

class _Section extends StatelessWidget {
  const _Section({required this.title, required this.children});
  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(top: 26),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Semantics(header: true, child: Text(title, style: const TextStyle(fontSize: 16.5, fontWeight: FontWeight.w700))),
          const SizedBox(height: 10),
          ...children,
        ]),
      );
}

/// A line of a section: what, a word about it, and what one can do.
class _Row extends StatelessWidget {
  const _Row({required this.icon, required this.title, required this.sub, this.end, this.onTap});
  final Widget icon;
  final String title, sub;
  final Widget? end;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: Material(
          color: MagnupColors.panel2,
          borderRadius: BorderRadius.circular(14),
          child: InkWell(
            borderRadius: BorderRadius.circular(14),
            onTap: onTap,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              decoration: BoxDecoration(borderRadius: BorderRadius.circular(14), border: Border.all(color: MagnupColors.border)),
              child: Row(children: [
                icon,
                const SizedBox(width: 12),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(title, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w700)),
                    const SizedBox(height: 2),
                    Text(sub, style: TextStyle(color: MagnupColors.muted, fontSize: 13, height: 1.35)),
                  ]),
                ),
                if (end != null) ...[const SizedBox(width: 10), end!],
              ]),
            ),
          ),
        ),
      );
}

class _ChannelRow extends StatelessWidget {
  const _ChannelRow({required this.session, required this.channel});
  final AccountSession session;
  final Buffer channel;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final b = channel;
    return _Row(
      icon: Icon(_channelIcon(b.kind), size: 20, color: MagnupColors.muted),
      title: b.name.substring(1),
      sub: guestReads(b) ? l10n.guestReadOnly : l10n.guestMayWrite,
      end: b.unread == 0
          ? null
          : Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
              decoration: BoxDecoration(color: MagnupColors.accent, borderRadius: BorderRadius.circular(10)),
              child: Text('${b.unread}', semanticsLabel: l10n.a11yUnread(b.unread), style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, color: MagnupColors.onAccent)),
            ),
      onTap: () => app.select(session.info.id, b.name),
    );
  }
}

class _RoomRow extends StatelessWidget {
  const _RoomRow({required this.session, required this.room});
  final AccountSession session;
  final Buffer room;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final id = session.info.id;
    final parts = app.voice.participants(id, room.name);
    final inside = app.voice.inRoom(id, room.name);
    void open() => app.select(id, room.name);
    return _Row(
      icon: Icon(Icons.volume_up_rounded, size: 20, color: parts.isEmpty ? MagnupColors.muted : MagnupColors.online),
      title: room.name.substring(1),
      sub: parts.isEmpty ? l10n.guestRoomEmpty : l10n.guestRoomPeople(parts.length),
      end: inside || !session.guest!.allows('voice')
          ? null
          : OutlinedButton(
              onPressed: () {
                open();
                app.voice.join(id, room.name);
              },
              child: Text(l10n.guestRoomGo),
            ),
      onTap: open,
    );
  }
}

class _EventRow extends StatelessWidget {
  const _EventRow({required this.event});
  final Map<String, dynamic> event;

  @override
  Widget build(BuildContext context) {
    final place = '${event['place'] ?? ''}'.trim();
    final when = eventWhen((event['starts'] as num).toInt());
    return _Row(
      icon: Icon(Icons.event_outlined, size: 20, color: MagnupColors.accent),
      title: '${event['title']}',
      sub: place.isEmpty ? when : '$when, $place',
    );
  }
}

class _People extends StatelessWidget {
  const _People({required this.session, required this.people, required this.more});
  final AccountSession session;
  final List<Map<String, dynamic>> people;
  final int more;
  static const _most = 18;

  @override
  Widget build(BuildContext context) {
    final rest = more.clamp(0, 1 << 30) + (people.length - _most).clamp(0, 1 << 30);
    return Wrap(spacing: 14, runSpacing: 10, crossAxisAlignment: WrapCrossAlignment.center, children: [
      for (final u in people.take(_most))
        Row(mainAxisSize: MainAxisSize.min, children: [
          NickAvatar(nick: '${u['username']}', accountId: session.info.id, size: 28, online: true),
          const SizedBox(width: 8),
          Flexible(child: Text('${u['display_name'] ?? ''}'.trim().isEmpty ? '${u['username']}' : '${u['display_name']}', maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 13.5))),
        ]),
      if (rest > 0) Text(l10n.guestMorePeople(rest), style: TextStyle(color: MagnupColors.muted, fontSize: 13.5)),
    ]);
  }
}

class _Account extends StatelessWidget {
  const _Account({required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) => Container(
        margin: const EdgeInsets.only(top: 28),
        padding: const EdgeInsets.all(20),
        decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(16), border: Border.all(color: MagnupColors.border)),
        child: Wrap(alignment: WrapAlignment.spaceBetween, crossAxisAlignment: WrapCrossAlignment.center, spacing: 24, runSpacing: 14, children: [
          ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 560),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Semantics(header: true, child: Text(l10n.guestAccountWhy, style: const TextStyle(fontSize: 16.5, fontWeight: FontWeight.w700))),
              const SizedBox(height: 6),
              Text(l10n.guestAccountWhyText, style: TextStyle(color: MagnupColors.muted, height: 1.5)),
            ]),
          ),
          FilledButton(onPressed: () => showGuestRegister(context, session), child: Text(l10n.guestMakeAccount)),
        ]),
      );
}
