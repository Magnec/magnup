// Top bar: logo, section tabs, notifications, profile.

import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'account_ui.dart';
import 'brand.dart';
import 'notifications_ui.dart';
import 'irc_oper.dart';
import 'scope.dart';
import 'settings_page.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class TopBar extends StatelessWidget {
  const TopBar({super.key, this.compact = false, this.onMenu});

  /// Narrow screens: no tabs, a menu button instead.
  final bool compact;
  final VoidCallback? onMenu;

  /// Tabs of a Magnup server: its pages and the chat (karar 0043). Key '' is the chat.
  static List<(IconData, String, String)> get _tabs => <(IconData, String, String)>[
    (Icons.home_outlined, l10n.tabHome, '~home'),
    (Icons.chat_bubble_outline, l10n.tabChat, ''),
    (Icons.event_outlined, l10n.pageEvents, '~events'),
    (Icons.sports_esports_outlined, l10n.pageGames, '~games'),
    (Icons.podcasts, l10n.pageRadio, '~radio'),
  ];

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.current;

    return Container(
      height: 64,
      padding: const EdgeInsets.symmetric(horizontal: 16),
      decoration: BoxDecoration(
        color: MagnupColors.bg,
        border: Border(bottom: BorderSide(color: MagnupColors.border)),
      ),
      child: Row(children: [
        if (onMenu != null)
          IconButton(tooltip: l10n.topMenu, icon: const Icon(Icons.menu), onPressed: onMenu),
        const MagnupLogo(height: 34),
        const SizedBox(width: 20),
        if (!compact && s != null && s.isMagnup && !s.authRequired)
          Expanded(
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(children: [
                for (final (icon, label, key) in _tabs)
                  if (key != '~radio' || s.stations.isNotEmpty)
                    _Tab(
                      icon: icon,
                      label: label,
                      active: key.isEmpty ? !app.selectedBuffer.startsWith('~') : app.selectedBuffer == key,
                      onTap: () {
                        if (key.isNotEmpty) return app.select(s.info.id, key);
                        // Back to the chat: the last channel opened on this server.
                        final last = app.recent.where((r) => r.$1 == s.info.id && s.find(r.$2) != null).firstOrNull;
                        app.select(s.info.id, last?.$2 ?? '');
                      },
                    ),
              ]),
            ),
          )
        else
          const Spacer(),
        if (app.nowPlayingInfo != null && !compact) ...[
          const NowPlayingPill(),
          const SizedBox(width: 18),
        ],
        const NotificationBell(),
        if (!compact && s != null && s.isMagnup && !s.authRequired)
          IconButton(
            tooltip: l10n.topInbox,
            icon: Badge(
              isLabelVisible: s.inboxUnread > 0,
              label: Text('${s.inboxUnread}'),
              child: Icon(Icons.inbox_outlined, color: app.selectedBuffer == '~inbox' ? MagnupColors.accent : MagnupColors.text),
            ),
            onPressed: () => app.select(s.info.id, '~inbox'),
          ),
        if (s != null) Container(width: 1, height: 28, margin: const EdgeInsets.symmetric(horizontal: 14), color: MagnupColors.border),
        if (s != null) ProfileMenu(compact: compact),
      ]),
    );
  }
}

/// Your status and account: online, away, do not disturb, account settings, log out.
/// In the top bar on wide screens and at the bottom of the drawer on phones.
class ProfileMenu extends StatelessWidget {
  const ProfileMenu({super.key, this.compact = false, this.showName = false});
  final bool compact;
  /// Phones: the name and status next to the avatar (in the drawer).
  final bool showName;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.current!;
    final connected = s.state == ConnState.connected;
    final nick = s.nick ?? s.info.settings.nick;
    return PopupMenuButton<String>(
      tooltip: l10n.chvStatus,
      color: MagnupColors.panel2,
      position: PopupMenuPosition.under,
      onSelected: (v) async {
        switch (v) {
          case 'online':
            app.setAway(false);
          case 'away':
            app.setAway(true);
          case 'dnd':
            app.setDnd(!app.dnd);
          case 'away_msg':
            final msg = await _askAwayMessage(context, app.awayMessage);
            if (msg != null) app.setAway(true, msg);
          case 'np':
            if (app.selectedBuffer.isNotEmpty) app.shareNowPlaying(s.info.id, app.selectedBuffer);
          case 'account':
            await showAccountDialog(context, s.info.id);
          case 'tour':
            app.openTour(s.info.id);
          case 'oper_panel':
            await showOperPanel(context, s.info.id);
          case 'oper_login':
            await showOperLogin(context, s.info.id);
          case 'settings':
            if (context.mounted) await Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const SettingsPage()));
          case 'logout':
            final ok = await showDialog<bool>(
              context: context,
              builder: (ctx) => AlertDialog(
                title: Text(l10n.logoutConfirm),
                scrollable: true,
                content: Text(l10n.logoutBody(s.title)),
                actions: [
                  TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
                  FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.logout)),
                ],
              ),
            );
            if (ok == true) await app.magnupLogout(s.info.id);
        }
      },
      itemBuilder: (_) => [
        if (showName || compact)
          PopupMenuItem(
            enabled: false,
            child: Text(nick, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
          ),
        PopupMenuItem(
          value: 'online',
          child: Row(children: [
            Icon(Icons.circle, size: 12, color: MagnupColors.online),
            const SizedBox(width: 10),
            Flexible(child: Text(l10n.roleOnline)),
            if (!app.away) ...[const Spacer(), const Icon(Icons.check, size: 16)],
          ]),
        ),
        PopupMenuItem(
          value: 'away',
          child: Row(children: [
            Icon(Icons.nightlight_round, size: 14, color: MagnupColors.warning),
            const SizedBox(width: 10),
            Flexible(child: Text(l10n.statusAway)),
            if (app.away) ...[const Spacer(), const Icon(Icons.check, size: 16)],
          ]),
        ),
        PopupMenuItem(
          value: 'dnd',
          child: Row(children: [
            Icon(Icons.do_not_disturb_on, size: 14, color: MagnupColors.danger),
            const SizedBox(width: 10),
            Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text(l10n.statusDnd),
              Text(l10n.statusDndHelp, style: const TextStyle(fontSize: 11.5)),
            ]),
            if (app.dnd) ...[const Spacer(), const Icon(Icons.check, size: 16)],
          ]),
        ),
        const PopupMenuDivider(),
        PopupMenuItem(
          value: 'away_msg',
          child: Row(children: [
            const Icon(Icons.edit_note, size: 18),
            const SizedBox(width: 8),
            Flexible(child: Text(l10n.statusSetAway)),
          ]),
        ),
        if (app.nowPlaying != null) ...[
          const PopupMenuDivider(),
          PopupMenuItem(
            value: 'np',
            enabled: app.selectedBuffer.isNotEmpty,
            child: Row(children: [
              Icon(Icons.music_note_rounded, size: 18, color: MagnupColors.online),
              const SizedBox(width: 8),
              Flexible(child: Text(l10n.topShareNp(app.nowPlaying), overflow: TextOverflow.ellipsis)),
            ]),
          ),
        ],
        const PopupMenuDivider(),
        if (s.isMagnup && !s.authRequired)
          PopupMenuItem(value: 'account', child: Row(children: [const Icon(Icons.manage_accounts_outlined, size: 18), const SizedBox(width: 10), Flexible(child: Text(l10n.topMyAccount))])),
        // IRC operators (karar 0047 sonrası): login, then the panel.
        if (!s.isMagnup && connected)
          s.ircOper
              ? PopupMenuItem(
                  value: 'oper_panel',
                  child: Row(children: [Icon(Icons.shield, size: 18, color: MagnupColors.accent), const SizedBox(width: 10), Flexible(child: Text(l10n.memberOperPanel))]),
                )
              : PopupMenuItem(value: 'oper_login', child: Row(children: [const Icon(Icons.shield_outlined, size: 18), const SizedBox(width: 10), Flexible(child: Text(l10n.topOperLogin))])),
        PopupMenuItem(value: 'settings', child: Row(children: [const Icon(Icons.settings_outlined, size: 18), const SizedBox(width: 10), Flexible(child: Text(l10n.settingsTitle))])),
        if (s.isMagnup && !s.authRequired)
          PopupMenuItem(value: 'tour', child: Row(children: [const Icon(Icons.help_outline, size: 18), const SizedBox(width: 10), Flexible(child: Text(l10n.topHowTo))])),
        if (s.isMagnup && !s.authRequired)
          PopupMenuItem(
            value: 'logout',
            child: Row(children: [
              Icon(Icons.logout_rounded, size: 18, color: MagnupColors.danger),
              const SizedBox(width: 10),
              Flexible(child: Text(l10n.logout, style: TextStyle(color: MagnupColors.danger))),
            ]),
          ),
      ],
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        child: Row(mainAxisSize: showName ? MainAxisSize.max : MainAxisSize.min, children: [
          Tooltip(
            message: !connected
                ? l10n.commonNotConnectedShort
                : (app.dnd ? l10n.statusDnd : (app.away ? l10n.statusAwayMsg(app.awayMessage) : l10n.roleOnline)),
            child: NickAvatar(nick: nick, size: 36, online: connected, away: app.away && connected, dnd: app.dnd && connected),
          ),
          if (showName) ...[
            const SizedBox(width: 10),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                Text(nick, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 14.5)),
                Text(!connected ? l10n.commonNotConnectedShort : (app.dnd ? l10n.statusDnd : (app.away ? l10n.statusAway : l10n.roleOnline)),
                    style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
              ]),
            ),
            Icon(Icons.unfold_more_rounded, size: 20, color: MagnupColors.muted),
          ] else if (!compact) ...[
            const SizedBox(width: 10),
            Text(nick, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
            const SizedBox(width: 6),
            Icon(Icons.expand_more, size: 20, color: MagnupColors.muted),
          ],
        ]),
      ),
    );
  }
}

class _Tab extends StatelessWidget {
  const _Tab({required this.icon, required this.label, required this.active, this.onTap});

  final IconData icon;
  final String label;
  final bool active;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 3),
      child: Material(
        color: active ? MagnupColors.accent : Colors.transparent,
        borderRadius: BorderRadius.circular(10),
        child: InkWell(
          borderRadius: BorderRadius.circular(10),
          onTap: onTap ?? () {},
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 9),
            child: Row(children: [
              Icon(icon, size: 19, color: active ? MagnupColors.onAccent : MagnupColors.text),
              const SizedBox(width: 7),
              Text(label,
                  style: TextStyle(
                      fontSize: 14, color: active ? MagnupColors.onAccent : MagnupColors.text, fontWeight: FontWeight.w500)),
            ]),
          ),
        ),
      ),
    );
  }
}

Future<String?> _askAwayMessage(BuildContext context, String current) {
  final c = TextEditingController(text: current.isEmpty ? l10n.statusAway : current);
  return showDialog<String>(
    context: context,
    builder: (ctx) => AlertDialog(
      backgroundColor: MagnupColors.panel,
      title: Text(l10n.whoisAway),
      content: TextField(
        controller: c,
        autofocus: true,
        decoration: InputDecoration(hintText: l10n.statusAwayHint),
        onSubmitted: (v) => Navigator.of(ctx).pop(v.trim()),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(ctx).pop(), child: Text(l10n.commonCancel)),
        FilledButton(onPressed: () => Navigator.of(ctx).pop(c.text.trim()), child: Text(l10n.statusGoAway)),
      ],
    ),
  );
}

/// "Ne dinliyorum": pause/play button, animated equalizer and the song name.
class NowPlayingPill extends StatelessWidget {
  const NowPlayingPill({super.key});

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final np = app.nowPlayingInfo!;
    final s = app.current;
    final canShare = s != null && app.selectedBuffer.isNotEmpty;
    return Container(
      height: 42,
      padding: const EdgeInsetsDirectional.fromSTEB(5, 5, 16, 5),
      decoration: BoxDecoration(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(21),
        border: Border.all(color: MagnupColors.border),
      ),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        Material(
          color: MagnupColors.text.withValues(alpha: 0.08),
          shape: const CircleBorder(),
          child: InkWell(
            customBorder: const CircleBorder(),
            onTap: app.togglePlayback,
            child: Tooltip(
              message: np.playing ? l10n.npPause : l10n.npResume,
              child: SizedBox(
                width: 32,
                height: 32,
                child: Icon(np.playing ? Icons.pause_rounded : Icons.play_arrow_rounded, size: 20, color: MagnupColors.text),
              ),
            ),
          ),
        ),
        const SizedBox(width: 12),
        Equalizer(playing: np.playing, color: MagnupColors.online),
        const SizedBox(width: 12),
        MouseRegion(
          cursor: canShare ? SystemMouseCursors.click : SystemMouseCursors.basic,
          child: GestureDetector(
            onTap: canShare
                ? () {
                    app.shareNowPlaying(s.info.id, app.selectedBuffer);
                    ScaffoldMessenger.of(context).showSnackBar(
                      SnackBar(content: Text(l10n.npShared(app.selectedBuffer))),
                    );
                  }
                : null,
            child: Tooltip(
              message: '${np.text}\n${canShare ? l10n.npTipShare : l10n.npTipOpen}',
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 220),
                child: Text(
                  np.title,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 14,
                    fontWeight: FontWeight.w700,
                    color: np.playing ? MagnupColors.text : MagnupColors.muted,
                  ),
                ),
              ),
            ),
          ),
        ),
      ]),
    );
  }
}

/// Bouncing bars while music plays; low and still when paused.
class Equalizer extends StatefulWidget {
  const Equalizer({super.key, required this.playing, required this.color, this.bars = 9, this.height = 20});
  final bool playing;
  final Color color;
  final int bars;
  final double height;

  @override
  State<Equalizer> createState() => _EqualizerState();
}

class _EqualizerState extends State<Equalizer> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1400));

  @override
  void initState() {
    super.initState();
    if (widget.playing) _c.repeat();
  }

  @override
  void didUpdateWidget(Equalizer old) {
    super.didUpdateWidget(old);
    if (widget.playing && !_c.isAnimating) _c.repeat();
    if (!widget.playing && _c.isAnimating) _c.stop();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _c,
      builder: (_, __) => CustomPaint(
        size: Size(widget.bars * 4.0 - 1, widget.height),
        painter: _EqualizerPainter(
          t: _c.value,
          playing: widget.playing,
          color: widget.playing ? widget.color : MagnupColors.muted,
          bars: widget.bars,
        ),
      ),
    );
  }
}

class _EqualizerPainter extends CustomPainter {
  _EqualizerPainter({required this.t, required this.playing, required this.color, required this.bars});
  final double t;
  final bool playing;
  final Color color;
  final int bars;

  // Each bar mixes two waves with its own speed and phase, so the motion looks like music, not a loop.
  static const _speed = [2.0, 3.0, 1.0, 4.0, 2.0, 3.0, 1.0, 2.0, 4.0];
  static const _phase = [0.0, 1.7, 3.1, 0.9, 2.4, 4.2, 5.0, 1.2, 3.6];
  static const _still = [0.35, 0.6, 0.45, 0.8, 0.5, 0.65, 0.4, 0.55, 0.7];

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..strokeCap = StrokeCap.round
      ..strokeWidth = 2.2;
    for (var i = 0; i < bars; i++) {
      final k = i % _speed.length;
      double v;
      if (playing) {
        final a = t * 2 * math.pi * _speed[k] + _phase[k];
        v = 0.55 + 0.3 * math.sin(a) + 0.15 * math.sin(a * 2.3 + 1.1);
      } else {
        v = _still[k] * 0.5;
      }
      final h = (size.height - 3) * v.clamp(0.15, 1.0);
      final x = i * 4.0 + 1.1;
      final cy = size.height / 2;
      canvas.drawLine(Offset(x, cy - h / 2), Offset(x, cy + h / 2), paint);
    }
  }

  @override
  bool shouldRepaint(_EqualizerPainter old) => old.t != t || old.playing != playing || old.color != color;
}
