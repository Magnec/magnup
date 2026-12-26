// In-app notifications: toasts in the top-right corner and the bell list (top bar, phone
// headers).

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'scope.dart';
import 'server_rail.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

String _ago(DateTime t) {
  final d = DateTime.now().difference(t);
  if (d.inSeconds < 60) return l10n.agoNow;
  if (d.inMinutes < 60) return l10n.agoMinutes(d.inMinutes);
  if (d.inHours < 24) return l10n.agoHours(d.inHours);
  return l10n.agoDays(d.inDays);
}

/// Stack of toasts drawn above the whole app.
class ToastLayer extends StatelessWidget {
  const ToastLayer({super.key});

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    if (app.toasts.isEmpty) return const SizedBox.shrink();
    // Phones: under the status bar and the window's header, as wide as the screen allows.
    final mq = MediaQuery.of(context);
    final phone = mq.size.width < 600;
    return PositionedDirectional(
      top: phone ? mq.padding.top + 60 : 76,
      end: phone ? 8 : 16,
      width: (mq.size.width - (phone ? 16 : 32)).clamp(0.0, 360.0),
      child: Material(
        type: MaterialType.transparency,
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          for (final n in app.toasts)
            Padding(
              padding: const EdgeInsets.only(bottom: 10),
              child: _NotificationCard(n: n, app: app, toast: true),
            ),
        ]),
      ),
    );
  }
}

class _NotificationCard extends StatelessWidget {
  const _NotificationCard({required this.n, required this.app, this.toast = false});
  final AppNotification n;
  final AppState app;
  final bool toast;

  @override
  Widget build(BuildContext context) {
    final serverName = app.sessions[n.accountId]?.info.name ?? '';
    final who = n.title.split(' · ').first;
    return Material(
      color: toast ? MagnupColors.panel2 : Colors.transparent,
      elevation: toast ? 8 : 0,
      shadowColor: Colors.black,
      borderRadius: BorderRadius.circular(12),
      child: InkWell(
        borderRadius: BorderRadius.circular(12),
        onTap: () {
          if (!toast) Navigator.of(context).maybePop();
          app.openNotification(n);
        },
        child: Container(
          padding: const EdgeInsetsDirectional.fromSTEB(12, 10, 6, 10),
          decoration: toast
              ? BoxDecoration(
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(color: MagnupColors.accent.withValues(alpha: 0.6)),
                )
              : null,
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            NickAvatar(nick: who, size: 36),
            const SizedBox(width: 10),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Row(children: [
                  Expanded(
                    child: Text(n.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontWeight: n.read ? FontWeight.w500 : FontWeight.w700)),
                  ),
                  Text(_ago(n.time), style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
                ]),
                const SizedBox(height: 2),
                Text(n.body, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 13.5)),
                if (serverName.isNotEmpty)
                  Text(serverName, style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
              ]),
            ),
            if (toast)
              IconButton(
                visualDensity: VisualDensity.compact,
                tooltip: l10n.commonClose,
                onPressed: () => app.dismissToast(n),
                icon: const Icon(Icons.close, size: 16),
              ),
          ]),
        ),
      ),
    );
  }
}

/// Servers other than the one on screen that have unread mentions or private messages
/// (phones show a dot on the menu button for them).
bool otherServersActive(AppState app) => app.sessions.values.any((s) => s.info.id != app.selectedAccount && serverActivity(app, s).mention);

/// The window to open for a server's activity: a mention or private message first, then
/// anything unread, then the inbox (Magnup), then the window last open there.
String activityBuffer(AppState app, AccountSession s) {
  bool counts(Buffer b) => app.notifyLevel(s.info.id, b) != 'none';
  final bufs = s.buffers.values.where((b) => !b.isServer && counts(b)).toList();
  final hot = bufs.where((b) => b.highlighted).toList()..sort((a, b) => (a.isChannel ? 1 : 0).compareTo(b.isChannel ? 1 : 0));
  if (hot.isNotEmpty) return hot.first.name;
  final unread = bufs.where((b) => b.unread > 0).firstOrNull;
  if (unread != null) return unread.name;
  if (s.isMagnup && !s.authRequired && s.inboxUnread > 0) return '~inbox';
  final last = app.lastBufferOf(s.info.id);
  return s.buffers.keys.contains(last) || last.startsWith('~') ? last : '';
}

/// Bell button with unread badge (notifications of every server); opens the list of recent
/// notifications: a bottom sheet on phones, a panel kept inside the window elsewhere.
class NotificationBell extends StatelessWidget {
  const NotificationBell({super.key, this.compact = false});

  /// Phone headers: a smaller button.
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final unread = app.unreadNotifications;
    final others = otherServersActive(app);
    return IconButton(
      tooltip: l10n.obStepNotifications,
      // Full size even when compact: a finger-sized target on phones.
      onPressed: () => openNotifications(context),
      icon: Badge(
        // A count for unread notifications; a dot when only another server has news.
        isLabelVisible: unread > 0 || others,
        smallSize: 8,
        label: unread > 0 ? Text(unread > 99 ? '99+' : '$unread') : null,
        backgroundColor: MagnupColors.danger,
        child: Icon(unread > 0 ? Icons.notifications_rounded : Icons.notifications_none, color: MagnupColors.text, size: compact ? 22 : null),
      ),
    );
  }
}

/// Opens the notification list for the bell at [context].
Future<void> openNotifications(BuildContext context) async {
  final app = AppScope.of(context);
  final screen = MediaQuery.sizeOf(context);
  // Phones and narrow windows: a sheet from the bottom, wherever the bell is.
  if (screen.width < 600) {
    await showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      backgroundColor: MagnupColors.panel,
      constraints: BoxConstraints(maxHeight: screen.height * 0.85),
      shape: const RoundedRectangleBorder(borderRadius: BorderRadius.vertical(top: Radius.circular(18))),
      builder: (ctx) => NotificationPanel(app: app, sheet: true),
    );
    return;
  }
  // Wider: a panel at the bell, kept inside the window; above the bell when there is
  // more room there.
  final box = context.findRenderObject() as RenderBox;
  final rect = box.localToGlobal(Offset.zero) & box.size;
  const margin = 8.0;
  final width = (screen.width - 2 * margin).clamp(0.0, 400.0);
  final left = (rect.right - width).clamp(margin, screen.width - width - margin);
  final below = screen.height - rect.bottom - margin - 6;
  final above = rect.top - margin - 6;
  final down = below >= 320 || below >= above;
  final maxHeight = (down ? below : above).clamp(120.0, 520.0);
  await showDialog<void>(
    context: context,
    barrierColor: Colors.transparent,
    builder: (ctx) => Stack(children: [
      Positioned(
        left: left,
        width: width,
        top: down ? rect.bottom + 6 : null,
        bottom: down ? null : screen.height - rect.top + 6,
        child: Material(
          color: MagnupColors.panel,
          elevation: 12,
          borderRadius: BorderRadius.circular(14),
          clipBehavior: Clip.antiAlias,
          child: ConstrainedBox(
            constraints: BoxConstraints(maxHeight: maxHeight),
            child: NotificationPanel(app: app),
          ),
        ),
      ),
    ]),
  );
}

/// The list of notifications with "mark all read", "clear" and, above it, the other
/// servers that have something unread (tap: open that server where the news is).
class NotificationPanel extends StatelessWidget {
  const NotificationPanel({super.key, required this.app, this.sheet = false});
  final AppState app;
  final bool sheet;

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
        animation: app,
        builder: (ctx, _) {
          final others = [
            for (final s in app.orderedSessions)
              if (s.info.id != app.selectedAccount && (serverActivity(app, s).unread > 0 || serverActivity(app, s).mention)) s,
          ];
          return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            if (sheet)
              Center(
                child: Container(
                  margin: const EdgeInsets.only(top: 8),
                  width: 36,
                  height: 4,
                  decoration: BoxDecoration(color: MagnupColors.border, borderRadius: BorderRadius.circular(2)),
                ),
              ),
            Padding(
              padding: const EdgeInsetsDirectional.fromSTEB(16, 12, 8, 4),
              child: Row(children: [
                Expanded(child: Text(l10n.obStepNotifications, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700))),
                Expanded(child: Align(alignment: AlignmentDirectional.centerEnd, child: TextButton(onPressed: app.markAllNotificationsRead, child: Text(l10n.notifAllRead, maxLines: 1, overflow: TextOverflow.ellipsis)))),
                IconButton(
                  tooltip: l10n.commonClear,
                  onPressed: app.clearNotifications,
                  icon: const Icon(Icons.delete_sweep_outlined, size: 20),
                ),
              ]),
            ),
            if (others.isNotEmpty) ...[
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(16, 2, 16, 6),
                child: Text(l10n.notifOtherServers, style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, color: MagnupColors.muted)),
              ),
              SizedBox(
                height: 40,
                child: ListView(scrollDirection: Axis.horizontal, padding: const EdgeInsets.symmetric(horizontal: 12), children: [
                  for (final s in others) _OtherServerChip(app: app, session: s),
                ]),
              ),
              const SizedBox(height: 6),
            ],
            Divider(height: 1, color: MagnupColors.border),
            if (app.notifications.isEmpty)
              Flexible(
                child: SingleChildScrollView(
                  padding: const EdgeInsets.all(32),
                  child: Text(l10n.notifNone, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)),
                ),
              )
            else
              Flexible(
                child: ListView(shrinkWrap: true, padding: const EdgeInsets.all(6), children: [
                  for (final n in app.notifications) _NotificationCard(n: n, app: app),
                ]),
              ),
          ]);
        },
      );
}

class _OtherServerChip extends StatelessWidget {
  const _OtherServerChip({required this.app, required this.session});
  final AppState app;
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final c = serverActivity(app, session);
    return Padding(
      padding: const EdgeInsetsDirectional.only(end: 8),
      child: Tooltip(
        message: l10n.notifServerActivity(session.title),
        child: ActionChip(
          backgroundColor: MagnupColors.panel2,
          side: BorderSide(color: c.mention ? MagnupColors.danger : MagnupColors.border),
          avatar: ServerAvatar(session: session, size: 22),
          label: Text('${session.title}${c.unread > 0 ? ' · ${c.unread > 99 ? '99+' : c.unread}' : ''}'),
          onPressed: () {
            Navigator.of(context).maybePop();
            app.select(session.info.id, activityBuffer(app, session));
          },
        ),
      ),
    );
  }
}
