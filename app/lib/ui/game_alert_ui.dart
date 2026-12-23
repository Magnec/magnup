// Oyun uyarıları (karar 0046): the banner that comes down on any page when someone sits
// at your table, the game starts or it is your turn, and the small "Masan bekliyor"
// pill that stays while you wait at a table. Both sit above the Navigator (next to the
// toasts), so they open the table through [appNavigatorKey]. The pill steps aside while a
// dialog, sheet, menu or another page is open ([appRoutes]).

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';


import '../core/links.dart';
import '../core/app_state.dart';
import '../core/updater.dart';
import '../core/models.dart';
import 'game_screen.dart' show gameIcon, gameName, openGame;
import 'scope.dart';
import 'server_brand.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

/// The app's Navigator, for opening a table from above it.
final appNavigatorKey = GlobalKey<NavigatorState>();

void _goToTable(AppState app, String accountId, int id) {
  app.dismissGameAlert();
  final ctx = appNavigatorKey.currentContext;
  if (ctx == null) return;
  // Go back to the main page first if another table or a dialog is open.
  Navigator.of(ctx).popUntil((r) => r.isFirst);
  openGame(ctx, accountId, id);
}

/// Knows whether anything is open above the main page: a dialog, a bottom sheet, a menu or
/// a pushed page. Given to the app's Navigator.
class AppRoutes extends NavigatorObserver {
  final ValueNotifier<bool> covered = ValueNotifier(false);
  final List<Route<dynamic>> _routes = [];

  void _update() {
    final v = _routes.length > 1;
    if (v == covered.value) return;
    // Routes change while the Navigator builds, too: tell listeners after that.
    if (SchedulerBinding.instance.schedulerPhase == SchedulerPhase.persistentCallbacks) {
      SchedulerBinding.instance.addPostFrameCallback((_) => covered.value = _routes.length > 1);
    } else {
      covered.value = v;
    }
  }

  @override
  void didPush(Route<dynamic> route, Route<dynamic>? previousRoute) {
    _routes.add(route);
    _update();
  }

  @override
  void didPop(Route<dynamic> route, Route<dynamic>? previousRoute) {
    _routes.remove(route);
    _update();
  }

  @override
  void didRemove(Route<dynamic> route, Route<dynamic>? previousRoute) {
    _routes.remove(route);
    _update();
  }

  @override
  void didReplace({Route<dynamic>? newRoute, Route<dynamic>? oldRoute}) {
    final i = oldRoute == null ? -1 : _routes.indexOf(oldRoute);
    if (i >= 0 && newRoute != null) {
      _routes[i] = newRoute;
    } else if (newRoute != null) {
      _routes.add(newRoute);
    }
    _update();
  }
}

final appRoutes = AppRoutes();

/// Whether the "Masan bekliyor" pill is on screen (pages under it leave room on phones).
bool waitingPillShown(AppState app) => app.gameAlert == null && app.openTable == null && const GameAlertLayer()._waitingTable(app) != null;

class GameAlertLayer extends StatelessWidget {
  const GameAlertLayer({super.key});

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final a = app.gameAlert;
    final mq = MediaQuery.of(context);
    final width = (mq.size.width - 24).clamp(0.0, 520.0);
    final waiting = a == null && app.openTable == null ? _waitingTable(app) : null;
    // Below the top bar; the pill on wide screens sits in the top bar's empty middle
    // part, next to the bell.
    final wide = mq.size.width >= 1100;
    return Positioned.fill(
      child: Stack(children: [
        PositionedDirectional(
          top: mq.padding.top + 70,
          start: 0,
          end: 0,
          child: Center(
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              // A live announcement from the server's admins (karar 0047) stays until closed.
              if (app.announcement != null && !wide) ...[
                SizedBox(width: (mq.size.width - 24).clamp(0.0, 640.0), child: _Announcement(app: app)),
                const SizedBox(height: 8),
              ],
              AnimatedSwitcher(
                duration: mq.disableAnimations ? Duration.zero : const Duration(milliseconds: 260),
                switchInCurve: Curves.easeOutCubic,
                switchOutCurve: Curves.easeIn,
                transitionBuilder: (child, anim) => FadeTransition(
                  opacity: anim,
                  child: SlideTransition(position: Tween(begin: const Offset(0, -0.4), end: Offset.zero).animate(anim), child: child),
                ),
                child: a != null ? SizedBox(key: ValueKey('alert${a.id}${a.kind}${a.by}'), width: width, child: _AlertBanner(a: a, app: app)) : const SizedBox.shrink(key: ValueKey('none')),
              ),
            ]),
          ),
        ),
        // On wide screens the announcement sits under the channel header, not over it.
        if (app.announcement != null && wide)
          PositionedDirectional(
            top: mq.padding.top + 152,
            start: 0,
            end: 0,
            child: Center(child: SizedBox(width: (mq.size.width - 24).clamp(0.0, 640.0), child: _Announcement(app: app))),
          ),
        // A new version of the desktop app (karar 0048), bottom left.
        if (app.update != null)
          PositionedDirectional(
            start: 16,
            bottom: mq.padding.bottom + 16,
            child: SizedBox(width: (mq.size.width - 32).clamp(0.0, 380.0), child: UpdateCard(app: app)),
          ),
        if (waiting != null)
          Positioned(
            top: mq.padding.top + (wide ? 17 : 64),
            right: wide ? 236 : 0,
            left: wide ? null : 0,
            // Under dialogs, sheets, menus and other pages, not over them (karar 0052 §B2).
            child: ValueListenableBuilder<bool>(
              valueListenable: appRoutes.covered,
              builder: (context, covered, pill) => IgnorePointer(
                ignoring: covered,
                child: AnimatedOpacity(
                  key: const ValueKey('waiting-pill'),
                  opacity: covered ? 0 : 1,
                  duration: mq.disableAnimations ? Duration.zero : const Duration(milliseconds: 150),
                  child: pill,
                ),
              ),
              child: Center(child: _WaitingPill(key: ValueKey('pill${waiting.$2['id']}'), app: app, accountId: waiting.$1, table: waiting.$2)),
            ),
          ),
      ]),
    );
  }

  /// A table where I sit and that waits for players (the newest one).
  (String, Map<String, dynamic>)? _waitingTable(AppState app) {
    (String, Map<String, dynamic>)? best;
    for (final s in app.sessions.values) {
      final nick = s.nick;
      if (nick == null) continue;
      for (final t in s.tables.values) {
        if (t['status'] != 'waiting') continue;
        final seats = t['seats'] as List<dynamic>? ?? const [];
        if (!seats.any((x) => x is String && x.toLowerCase() == nick.toLowerCase())) continue;
        final created = (t['created'] as num?)?.toInt() ?? 0;
        if (best == null || created > ((best.$2['created'] as num?)?.toInt() ?? 0)) best = (s.info.id, t);
      }
    }
    return best;
  }
}

class _Announcement extends StatelessWidget {
  const _Announcement({required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    final (accountId, text, by) = app.announcement!;
    final s = app.sessions[accountId];
    final color = (s != null ? s.brandColor : null) ?? MagnupColors.accent;
    final server = s?.title ?? '';
    return Material(
      color: MagnupColors.panel2,
      elevation: 12,
      shadowColor: Colors.black,
      borderRadius: BorderRadius.circular(16),
      clipBehavior: Clip.antiAlias,
      child: Container(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(16),
          border: Border.all(color: color.withValues(alpha: 0.75)),
          gradient: LinearGradient(colors: [color.withValues(alpha: 0.2), MagnupColors.panel2], stops: const [0, 0.6]),
        ),
        padding: const EdgeInsetsDirectional.fromSTEB(14, 12, 6, 12),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          if (s != null) ServerLogo(session: s, size: 40, radius: 11) else Icon(Icons.campaign_rounded, color: color, size: 32),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Row(children: [
                Icon(Icons.campaign_rounded, size: 16, color: color),
                const SizedBox(width: 6),
                Flexible(
                  child: Text('Duyuru${server.isNotEmpty ? ' · $server' : ''}',
                      maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: color, fontWeight: FontWeight.w800, fontSize: 13)),
                ),
              ]),
              const SizedBox(height: 4),
              ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 160),
                child: SingleChildScrollView(child: SelectableText(text, style: TextStyle(color: MagnupColors.text, fontSize: 14.5, height: 1.4))),
              ),
              if (by.isNotEmpty) ...[
                const SizedBox(height: 4),
                Text(by, style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
              ],
            ]),
          ),
          IconButton(tooltip: l10n.commonClose, onPressed: app.dismissAnnouncement, icon: Icon(Icons.close_rounded, size: 18, color: MagnupColors.muted)),
        ]),
      ),
    );
  }
}

final _compact = FilledButton.styleFrom(padding: const EdgeInsets.symmetric(horizontal: 14), visualDensity: VisualDensity.compact);

class _AlertBanner extends StatelessWidget {
  const _AlertBanner({required this.a, required this.app});
  final GameAlert a;
  final AppState app;

  @override
  Widget build(BuildContext context) {
    final accent = MagnupColors.accent;
    final kind = a.table['kind'] as String? ?? '';
    final urgent = a.kind == 'turn' || a.kind == 'started' || a.kind == 'ready' || a.kind == 'tourney';
    return Material(
      color: MagnupColors.panel2,
      elevation: 12,
      shadowColor: Colors.black,
      borderRadius: BorderRadius.circular(16),
      clipBehavior: Clip.antiAlias,
      child: Container(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(16),
          border: Border.all(color: accent.withValues(alpha: 0.7)),
          gradient: LinearGradient(colors: [accent.withValues(alpha: 0.16), MagnupColors.panel2], begin: AlignmentDirectional.centerStart, end: AlignmentDirectional.centerEnd, stops: const [0, 0.55]),
        ),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          Padding(
            padding: const EdgeInsetsDirectional.fromSTEB(12, 10, 6, 10),
            child: Row(children: [
              Container(
                width: 42,
                height: 42,
                decoration: BoxDecoration(color: accent.withValues(alpha: 0.18), borderRadius: BorderRadius.circular(12)),
                child: Icon(a.kind == 'turn' ? Icons.touch_app_rounded : (a.kind == 'tourney' ? Icons.emoji_events_rounded : gameIcon(kind)), color: accent, size: 24),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                  Text(a.title, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.text, fontWeight: FontWeight.w800, fontSize: 15)),
                  const SizedBox(height: 2),
                  Text(a.body, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                ]),
              ),
              const SizedBox(width: 8),
              urgent
                  ? FilledButton(style: _compact, onPressed: () => _goToTable(app, a.accountId, a.id), child: Text(l10n.gaGoTable))
                  : FilledButton.tonal(style: _compact, onPressed: () => _goToTable(app, a.accountId, a.id), child: Text(l10n.gaGoTable)),
              IconButton(
                tooltip: l10n.commonClose,
                onPressed: app.dismissGameAlert,
                icon: Icon(Icons.close_rounded, size: 18, color: MagnupColors.muted),
              ),
            ]),
          ),
          // How long the banner stays (12 s).
          TweenAnimationBuilder<double>(
            tween: Tween(begin: 1, end: 0),
            duration: MediaQuery.of(context).disableAnimations ? Duration.zero : const Duration(seconds: 12),
            builder: (_, v, __) => Align(
              alignment: AlignmentDirectional.centerStart,
              child: FractionallySizedBox(widthFactor: v, child: Container(height: 3, color: accent.withValues(alpha: 0.8))),
            ),
          ),
        ]),
      ),
    );
  }
}

class _WaitingPill extends StatefulWidget {
  const _WaitingPill({super.key, required this.app, required this.accountId, required this.table});
  final AppState app;
  final String accountId;
  final Map<String, dynamic> table;

  @override
  State<_WaitingPill> createState() => _WaitingPillState();
}

class _WaitingPillState extends State<_WaitingPill> with SingleTickerProviderStateMixin {
  late final AnimationController _pulse = AnimationController(vsync: this, duration: const Duration(milliseconds: 1400), value: 1);

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // No pulsing with "reduce motion".
    if (MediaQuery.of(context).disableAnimations) {
      _pulse.stop();
      _pulse.value = 1;
    } else if (!_pulse.isAnimating) {
      _pulse.repeat(reverse: true);
    }
  }

  @override
  void dispose() {
    _pulse.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = widget.table;
    final seats = t['seats'] as List<dynamic>? ?? const [];
    final filled = seats.where((x) => x != null).length;
    final accent = MagnupColors.accent;
    return Tooltip(
      message: l10n.gaGoTable,
      child: Material(
      color: MagnupColors.panel2,
      elevation: 6,
      shadowColor: Colors.black,
      shape: StadiumBorder(side: BorderSide(color: accent.withValues(alpha: 0.55))),
      child: InkWell(
        customBorder: const StadiumBorder(),
        onTap: () => _goToTable(widget.app, widget.accountId, (t['id'] as num).toInt()),
        child: Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(12, 8, 14, 8),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            FadeTransition(
              opacity: Tween(begin: 0.35, end: 1.0).animate(_pulse),
              child: Container(width: 8, height: 8, decoration: BoxDecoration(color: accent, shape: BoxShape.circle)),
            ),
            const SizedBox(width: 8),
            Icon(gameIcon(t['kind'] as String? ?? ''), size: 15, color: MagnupColors.muted),
            const SizedBox(width: 6),
            Text(t['tourney'] != null ? l10n.gaTourney : l10n.gaTableWaiting(filled, seats.length), style: TextStyle(color: MagnupColors.text, fontSize: 12.5, fontWeight: FontWeight.w700)),
            const SizedBox(width: 6),
            Text(gameName(t), style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
          ]),
        ),
      ),
      ),
    );
  }
}


/// The card that offers a new version of the Linux app, and shows its download and
/// installation (karar 0048).
class UpdateCard extends StatelessWidget {
  const UpdateCard({super.key, required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    final u = app.update!;
    final step = app.updateStep;
    final busy = step == UpdateStep.downloading || step == UpdateStep.verifying || step == UpdateStep.installing;
    final accent = MagnupColors.accent;
    final status = switch (step) {
      UpdateStep.downloading => l10n.updDownloading((app.updateProgress * 100).round()),
      UpdateStep.verifying => l10n.updVerifying,
      UpdateStep.installing => l10n.updInstalling,
      UpdateStep.failed || UpdateStep.manual => app.updateMessage,
      UpdateStep.idle => l10n.updReady(u.size > 0 ? '${(u.size / 1048576).toStringAsFixed(0)} MB · ' : '', app.version),
    };
    return Material(
      color: MagnupColors.panel2,
      elevation: 12,
      shadowColor: Colors.black,
      borderRadius: BorderRadius.circular(16),
      clipBehavior: Clip.antiAlias,
      child: Container(
        decoration: BoxDecoration(borderRadius: BorderRadius.circular(16), border: Border.all(color: accent.withValues(alpha: 0.6))),
        padding: const EdgeInsetsDirectional.fromSTEB(14, 12, 8, 12),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
          Row(children: [
            Icon(Icons.system_update_alt_rounded, color: accent, size: 22),
            const SizedBox(width: 10),
            Expanded(child: Text(l10n.updOut(u.version), style: TextStyle(color: MagnupColors.text, fontWeight: FontWeight.w800, fontSize: 15))),
            if (!busy) IconButton(tooltip: l10n.commonLater, onPressed: app.skipUpdate, icon: Icon(Icons.close_rounded, size: 18, color: MagnupColors.muted)),
          ]),
          const SizedBox(height: 4),
          SelectableText(status, style: TextStyle(color: step == UpdateStep.failed ? MagnupColors.danger : MagnupColors.muted, fontSize: 13, height: 1.35)),
          if (step == UpdateStep.downloading) ...[
            const SizedBox(height: 8),
            ClipRRect(borderRadius: BorderRadius.circular(3), child: LinearProgressIndicator(value: app.updateProgress, minHeight: 5, color: accent)),
          ],
          const SizedBox(height: 10),
          Row(children: [
            TextButton(onPressed: () => openWebUrl(u.notes), child: Text(l10n.updWhatsNew)),
            const Spacer(),
            if (!busy && step != UpdateStep.manual)
              TextButton(onPressed: app.skipUpdate, child: Text(l10n.commonLater)),
            const SizedBox(width: 4),
            FilledButton.icon(
              onPressed: busy ? null : app.installUpdate,
              icon: busy ? const SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2)) : const Icon(Icons.download_rounded, size: 18),
              label: Text(step == UpdateStep.failed || step == UpdateStep.manual ? l10n.commonRetry : l10n.updUpdate),
            ),
          ]),
        ]),
      ),
    );
  }
}
