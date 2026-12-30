// "Sunucularım" panel: server card with switcher, server menu, channels, private chats,
// voice rooms (coming soon), video chat and radio (coming soon), connection footer.

import 'package:flutter/material.dart';

import '../core/models.dart';
import 'channel_list_dialog.dart';
import 'ignore_dialog.dart';
import 'irc_oper.dart';
import 'magnup_sidebar.dart';
import 'account_ui.dart';
import 'moderation_ui.dart';
import 'scope.dart';
import 'server_brand.dart';
import 'server_settings.dart';
import 'server_dialog.dart';
import 'magnup_pages.dart';
import 'nearby_ui.dart';
import 'radio_ui.dart';
import 'theme.dart';
import 'voice_ui.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class BufferList extends StatelessWidget {
  const BufferList({super.key, this.closeDrawerOnSelect = false});

  final bool closeDrawerOnSelect;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.current;
    if (s == null) return const SizedBox.shrink();

    final channels = s.buffers.values.where((b) => b.isChannel).toList();
    final queries = s.buffers.values.where((b) => !b.isChannel && !b.isServer).toList();

    void open(String name) {
      app.select(s.info.id, name);
      if (closeDrawerOnSelect) Navigator.of(context).maybePop();
    }

    bool isSel(String name) => app.selectedBuffer.toLowerCase() == name.toLowerCase();

    return PanelCard(
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(16, 14, 8, 8),
          child: Row(children: [
            Expanded(
                child: Text(l10n.blMyServers, style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w700))),
            IconButton(
              tooltip: l10n.railAddServer,
              visualDensity: VisualDensity.compact,
              icon: Icon(Icons.add_comment_outlined, size: 20, color: MagnupColors.muted),
              onPressed: () => showServerDialog(context),
            ),
          ]),
        ),
        _ServerCard(session: s),
        Expanded(
          child: ListView(padding: const EdgeInsets.only(top: 6, bottom: 8), children: [
            _MenuItem(icon: Icons.info_outline, label: l10n.switcherServerInfo, selected: app.selectedBuffer.isEmpty, unread: s.buffers['']!.unread, onTap: () => open('')),
            // The server's pages (karar 0043); rules, news and radio only when there are any.
            if (s.isMagnup && !s.authRequired) _PageGrid(session: s, selected: app.selectedBuffer, open: open),
            if (s.isMagnup) ...magnupChannelSections(context, s, isSel, open) else ...[
            _Section(
                l10n.sideChannels,
                onAdd: s.state == ConnState.connected ? () => _joinDialog(context, s.info.id) : null,
                addTooltip: l10n.blJoinChannel,
                onList: s.state == ConnState.connected ? () => showChannelListDialog(context, s.info.id) : null,
              ),
              if (channels.isEmpty)
                Padding(
                  padding: const EdgeInsetsDirectional.fromSTEB(20, 2, 16, 8),
                  child: Text(l10n.sideNoChannels, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                ),
              for (final b in channels.where((b) => !(s.isMagnup && b.voiceRoom)))
                ChannelTile(
                  buffer: b,
                  selected: isSel(b.name),
                  onTap: () => open(b.name),
                  onClose: () => app.closeBuffer(s.info.id, b.name),
                ),
            ],
            if (queries.isNotEmpty) _Section(l10n.blDms),
            for (final b in queries)
              ChannelTile(
                buffer: b,
                selected: isSel(b.name),
                onTap: () => open(b.name),
                onClose: () => app.closeBuffer(s.info.id, b.name),
              ),
            if (app.showComingSoon && !s.isMagnup) ...[
            _Section(l10n.blVoiceRooms, onAdd: () => comingSoon(context, l10n.blVoiceRoomsSoon), addTooltip: l10n.blVoiceRoom),
            _MenuItem(
              icon: Icons.volume_up_rounded,
              iconColor: MagnupColors.online,
              label: l10n.blGeneralVoice,
              soon: true,
              onTap: () => comingSoon(context, l10n.blVoiceRoomsSoon),
            ),

            _MenuItem(
              icon: Icons.radio,
              label: l10n.blRadio,
              bold: true,
              soon: true,
              onTap: () => comingSoon(context, l10n.blRadioSoon),
            ),
            ],
          ]),
        ),
        const RadioBar(),
        const VoiceBar(),
        Divider(height: 1, color: MagnupColors.border),
        _Footer(session: s),
      ]),
    );
  }

  Future<void> _joinDialog(BuildContext context, String accountId) async {
    final app = AppScope.of(context);
    final controller = TextEditingController(text: '#');
    final name = await showDialog<String>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.blJoinChannel),
        content: TextField(
          controller: controller,
          autofocus: true,
          decoration: InputDecoration(hintText: l10n.blChannelHint),
          onSubmitted: (v) => Navigator.of(ctx).pop(v),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.of(ctx).pop(), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.of(ctx).pop(controller.text), child: Text(l10n.blEnter)),
        ],
      ),
    );
    controller.dispose();
    final channel = name?.trim() ?? '';
    if (channel.isNotEmpty && channel != '#') app.command(accountId, '/join $channel');
  }
}

/// The server menu's items for [s], in order; null is a divider. Value, icon, label.
/// Magnup servers: their own pages and dialogs (settings only with a staff permission).
/// IRC servers: what IRC has (channel list, operator login, ignore list); the ignore list
/// is the Rust core's, which only filters IRC connections.
List<(String, IconData, String)?> serverMenuEntries(AccountSession s) {
  final connected = s.state == ConnState.connected;
  final signedIn = connected && !s.authRequired;
  return [
    if (s.state == ConnState.disconnected)
      ('+connect', Icons.power_settings_new, l10n.blConnect)
    else
      ('+disconnect', Icons.power_off_outlined, l10n.blDisconnect),
    if (s.isMagnup) ...[
      if (signedIn) ('+list', Icons.travel_explore, l10n.chanListTitle),
      if (signedIn && canOpenServerSettings(s))
        ('+settings', Icons.tune_rounded, s.openReports > 0 ? l10n.blServerSettingsReports(s.openReports) : l10n.blServerSettings),
      if (signedIn && (s.safety['rules'] as String? ?? '').trim().isNotEmpty) ('+rules', Icons.gavel_rounded, l10n.pageRules),
      if (!s.authRequired) ('+nearby', Icons.cell_tower_rounded, l10n.blNearby),
      if (signedIn) ('+safety', Icons.health_and_safety_outlined, l10n.blSafety),
      if (signedIn) ('+account', Icons.manage_accounts_outlined, l10n.topMyAccount),
    ] else ...[
      if (connected) ('+list', Icons.travel_explore, l10n.chanListTitle),
      if (connected) s.ircOper ? ('+oper_panel', Icons.shield, l10n.memberOperPanel) : ('+oper_login', Icons.shield_outlined, l10n.topOperLogin),
      ('+ignore', Icons.visibility_off_outlined, s.info.ignore.isEmpty ? l10n.ignoreTitle : l10n.blIgnoredCount(s.info.ignore.length)),
    ],
    null,
    ('+edit', Icons.edit_outlined, l10n.srvEdit),
    ('+remove', Icons.delete_outline, l10n.blRemoveServer),
  ];
}

/// The highlighted card at the top: server name, online count, this server's menu.
class _ServerCard extends StatelessWidget {
  const _ServerCard({required this.session});

  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = session;
    final users = <String>{};
    for (final b in s.buffers.values) {
      for (final m in b.members) {
        if (!m.offline) users.add(m.nick.toLowerCase());
      }
    }
    final (statusText, statusColor) = switch (s.state) {
      ConnState.connected when s.authRequired => (l10n.blWaitingLogin, MagnupColors.warning),
      ConnState.connected => (l10n.blOnlineCount(users.length), MagnupColors.online),
      ConnState.connecting => (l10n.blConnecting, MagnupColors.warning),
      ConnState.reconnecting => (l10n.blRetryIn(s.reconnectIn ?? ''), MagnupColors.warning),
      ConnState.disconnected => (l10n.commonNotConnectedShort, MagnupColors.muted),
    };

    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 12),
      child: PopupMenuButton<String>(
        tooltip: l10n.blServerMenu,
        position: PopupMenuPosition.under,
        color: MagnupColors.panel2,
        onSelected: (v) async {
          switch (v) {
            case '+connect':
              await app.connect(s.info.id);
            case '+disconnect':
              app.disconnect(s.info.id);
            case '+edit':
              await showServerDialog(context, existing: s.info);
            case '+settings':
              await showMagnupServerSettings(context, s.info.id);
            case '+rules':
              await showRulesDialog(context, s.info.id);
            case '+account':
              await showAccountDialog(context, s.info.id);
            case '+ignore':
              await showIgnoreDialog(context, s.info.id);
            case '+list':
              await showChannelListDialog(context, s.info.id);
            case '+nearby':
              await showNearbyScreen(context, s.info.id);
            case '+safety':
              await showSafetySheet(context, s.info.id);
            case '+oper_login':
              await showOperLogin(context, s.info.id);
            case '+oper_panel':
              await showOperPanel(context, s.info.id);
            case '+remove':
              if (await _confirmRemove(context, s.title)) await app.removeAccount(s.info.id);
          }
        },
        // Only this server's own menu (karar 0054): switching servers is done from the rail,
        // and each kind of server lists only what works on it.
        itemBuilder: (_) => [
          for (final e in serverMenuEntries(s))
            if (e == null) const PopupMenuDivider() else _menuItem(e.$1, e.$2, e.$3, danger: e.$1 == '+remove'),
        ],
        child: s.brandBanner != null ? _bannerCard(s, statusText, statusColor) : _plainCard(s, statusText, statusColor),
      ),
    );
  }

  /// With a banner (karar 0046): the picture on top, logo and name over its lower edge.
  Widget _bannerCard(AccountSession s, String statusText, Color statusColor) => ServerBanner(
        session: s,
        height: 118,
        child: Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(10, 10, 6, 10),
          child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
            ServerLogo(session: s, size: 40, radius: 11, border: Colors.black.withValues(alpha: 0.35)),
            const SizedBox(width: 10),
            Expanded(
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(s.title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontSize: 15.5, fontWeight: FontWeight.w800, color: Colors.white, shadows: [Shadow(blurRadius: 6, color: Colors.black54)])),
                const SizedBox(height: 3),
                Row(children: [
                  Container(width: 7, height: 7, decoration: BoxDecoration(color: statusColor, shape: BoxShape.circle)),
                  const SizedBox(width: 6),
                  Flexible(child: Text(statusText, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12.5, color: Colors.white70))),
                ]),
              ]),
            ),
            const Icon(Icons.expand_more, size: 20, color: Colors.white70),
          ]),
        ),
      );

  Widget _plainCard(AccountSession s, String statusText, Color statusColor) => Container(
        // Grows with large text instead of cutting the name and status off.
        constraints: const BoxConstraints(minHeight: 64),
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
        decoration: BoxDecoration(
          color: MagnupColors.panel2,
          borderRadius: BorderRadius.circular(12),
          border: Border.all(color: MagnupColors.border),
        ),
        child: Row(children: [
          ServerLogo(session: s, size: 40, radius: 11),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(s.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w800)),
                const SizedBox(height: 3),
                Row(children: [
                  Container(width: 7, height: 7, decoration: BoxDecoration(color: statusColor, shape: BoxShape.circle)),
                  const SizedBox(width: 6),
                  Flexible(child: Text(statusText, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted))),
                ]),
              ],
            ),
          ),
          Icon(Icons.expand_more, size: 20, color: MagnupColors.muted),
        ]),
      );

  PopupMenuItem<String> _menuItem(String value, IconData icon, String label, {bool danger = false}) {
    final color = danger ? MagnupColors.danger : MagnupColors.text;
    return PopupMenuItem(
      value: value,
      child: Row(children: [
        Icon(icon, size: 18, color: danger ? MagnupColors.danger : MagnupColors.muted),
        const SizedBox(width: 12),
        Flexible(child: Text(label, style: TextStyle(color: color))),
      ]),
    );
  }

  Future<bool> _confirmRemove(BuildContext context, String name) async {
    final r = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.blRemoveServer),
        scrollable: true,
        content: Text(l10n.blRemoveBody(name)),
        actions: [
          TextButton(onPressed: () => Navigator.of(ctx).pop(false), child: Text(l10n.commonCancel)),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger),
            onPressed: () => Navigator.of(ctx).pop(true),
            child: Text(l10n.commonRemove),
          ),
        ],
      ),
    );
    return r ?? false;
  }
}

class _Section extends StatelessWidget {
  const _Section(this.title, {this.onAdd, this.addTooltip, this.onList});

  final String title;
  final VoidCallback? onAdd;
  final String? addTooltip;
  final VoidCallback? onList;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsetsDirectional.fromSTEB(14, 12, 6, 2),
      child: Row(children: [
        Icon(Icons.expand_more, size: 16, color: MagnupColors.muted),
        const SizedBox(width: 4),
        Expanded(
          child: Text(title,
              style: TextStyle(
                  fontSize: 12.5, fontWeight: FontWeight.w600, color: MagnupColors.muted, letterSpacing: 0.4)),
        ),
        if (onList != null)
          IconButton(
            tooltip: l10n.chanListTitle,
            iconSize: 18,
            visualDensity: VisualDensity.compact,
            icon: Icon(Icons.travel_explore, color: MagnupColors.muted),
            onPressed: onList,
          ),
        if (onAdd != null || addTooltip != null)
          IconButton(
            tooltip: addTooltip,
            iconSize: 18,
            visualDensity: VisualDensity.compact,
            icon: Icon(Icons.add, color: MagnupColors.muted),
            onPressed: onAdd,
          ),
      ]),
    );
  }
}

/// The server's pages as small tiles, four to a row.
class _PageGrid extends StatelessWidget {
  const _PageGrid({required this.session, required this.selected, required this.open});
  final AccountSession session;
  final String selected;
  final void Function(String) open;

  @override
  Widget build(BuildContext context) {
    final pages = [for (final p in magnupPages) if (_showPage(session, p.key)) p];
    return Padding(
      padding: const EdgeInsets.fromLTRB(10, 4, 10, 6),
      child: LayoutBuilder(builder: (context, c) {
        final w = (c.maxWidth - 3 * 6) / 4;
        return Wrap(spacing: 6, runSpacing: 6, children: [
          for (final p in pages)
            SizedBox(
              width: w,
              child: Material(
                color: selected == p.key ? MagnupColors.accent.withValues(alpha: 0.16) : MagnupColors.panel2,
                borderRadius: BorderRadius.circular(10),
                child: InkWell(
                  borderRadius: BorderRadius.circular(10),
                  onTap: () => open(p.key),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(vertical: 8, horizontal: 2),
                    child: Column(mainAxisSize: MainAxisSize.min, children: [
                      Badge(
                        isLabelVisible: _pageBadge(session, p.key) > 0,
                        label: Text('${_pageBadge(session, p.key)}'),
                        child: Icon(p.icon, size: 20, color: selected == p.key ? MagnupColors.accent : MagnupColors.text),
                      ),
                      const SizedBox(height: 4),
                      Text(
                        switch (p.key) {'~inbox' => l10n.pageShortInbox, '~events' => l10n.pageShortEvents, '~home' => l10n.pageShortHome, _ => p.title},
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 11, color: selected == p.key ? MagnupColors.accent : MagnupColors.muted, fontWeight: FontWeight.w600),
                      ),
                    ]),
                  ),
                ),
              ),
            ),
        ]);
      }),
    );
  }
}

bool _showPage(AccountSession s, String key) => switch (key) {
      '~rules' => (s.safety['rules'] as String? ?? '').trim().isNotEmpty,
      '~news' => newsChannels(s).isNotEmpty,
      '~radio' => s.stations.isNotEmpty,
      // The support centre (5.0): where the server has it and there is something for me.
      '~support' => (s.serverInfo?['features'] as List? ?? const []).contains('support') &&
          (s.support.workspaces.isNotEmpty || s.support.invites.isNotEmpty || s.isAdmin),
      '~bridges' => (s.serverInfo?['features'] as List? ?? const []).contains('bridges'),
      _ => true,
    };

int _pageBadge(AccountSession s, String key) => switch (key) {
      '~inbox' => s.inboxUnread,
      '~support' => s.support.unreadFor(s.nick ?? '') + s.support.invites.length,
      '~bridges' => s.bridges.unread,
      '~news' => newsChannels(s).fold(0, (n, b) => n + b.unread),
      '~events' => upcomingSoon(s),
      _ => 0,
    };

/// Events starting within a day that I have not answered or said yes to.
int upcomingSoon(AccountSession s) {
  final now = DateTime.now().millisecondsSinceEpoch;
  return s.events.where((e) {
    final st = (e['starts'] as num?)?.toInt() ?? 0;
    return st > now && st - now < 86400000 && e['me'] != 'no';
  }).length;
}

class _MenuItem extends StatelessWidget {
  const _MenuItem({
    required this.icon,
    required this.label,
    required this.onTap,
    this.selected = false,
    this.soon = false,
    this.bold = false,
    this.unread = 0,
    this.iconColor,
  });

  final IconData icon;
  final String label;
  final VoidCallback onTap;
  final bool selected, soon, bold;
  final int unread;
  final Color? iconColor;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1),
      child: Material(
        color: selected ? MagnupColors.accent.withValues(alpha: 0.16) : Colors.transparent,
        borderRadius: BorderRadius.circular(8),
        child: InkWell(
          borderRadius: BorderRadius.circular(8),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            child: Row(children: [
              Icon(icon, size: 19, color: selected ? MagnupColors.text : (iconColor ?? MagnupColors.text)),
              const SizedBox(width: 12),
              Expanded(
                child: Text(label,
                    style: TextStyle(
                      fontSize: 14,
                      fontWeight: bold || unread > 0 ? FontWeight.w700 : FontWeight.w400,
                      color: soon ? MagnupColors.text.withValues(alpha: 0.75) : (selected ? MagnupColors.text : MagnupColors.text),
                    )),
              ),
              if (soon) const SoonBadge(),
              if (unread > 0 && !selected) _Badge(count: unread, alert: false),
            ]),
          ),
        ),
      ),
    );
  }
}

class ChannelTile extends StatelessWidget {
  const ChannelTile({required this.buffer, required this.selected, required this.onTap, this.onClose, this.onMenu});

  final Buffer buffer;
  final bool selected;
  final VoidCallback onTap;

  /// The cross on the open one; none where a window cannot be closed (guests).
  final VoidCallback? onClose;

  /// The channel's menu, for screen readers (a long press; the mouse uses right click).
  final VoidCallback? onMenu;

  @override
  Widget build(BuildContext context) {
    final b = buffer;
    final app = AppScope.of(context);
    final accountId = app.selectedAccount ?? '';
    final muted = app.notifyLevel(accountId, b) == 'none';
    final hasDraft = !selected && app.draftOf(accountId, b.name).isNotEmpty;
    final dim = (b.isChannel && !b.joined) || muted;
    final bold = b.unread > 0 && !muted;
    // Screen readers hear the name, the unread count and the state in one go (4.2).
    final spoken = [
      b.name,
      if (b.unread > 0) l10n.a11yUnread(b.unread),
      if (b.highlighted && b.unread > 0) l10n.a11yMention,
      if (muted) l10n.blMuted,
      if (b.hidden) l10n.a11yHidden,
    ].join(', ');
    return Semantics(
      button: true,
      selected: selected,
      label: spoken,
      onTap: onTap,
      onLongPress: onMenu,
      child: ExcludeSemantics(child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1),
      child: Material(
        color: selected ? MagnupColors.accent.withValues(alpha: 0.16) : Colors.transparent,
        borderRadius: BorderRadius.circular(8),
        child: InkWell(
          borderRadius: BorderRadius.circular(8),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            child: Row(children: [
              if (b.isChannel && b.kind == 'ptt')
                Tooltip(
                  message: app.ptt.info(accountId, b.name).speaker == null ? l10n.blPttChannel : l10n.blPttSpeaking(app.ptt.info(accountId, b.name).speaker),
                  child: Icon(Icons.cell_tower_rounded,
                      size: 18,
                      color: app.ptt.info(accountId, b.name).speaker != null ? MagnupColors.danger : (selected ? MagnupColors.accent : MagnupColors.muted)),
                )
              else if (b.isChannel && (b.private && app.sessions[accountId]?.guest == null || b.kind == 'forum'))
                Icon(b.kind == 'forum' ? Icons.forum_outlined : Icons.lock_outline, size: 18, color: selected ? MagnupColors.accent : MagnupColors.muted)
              else if (b.isChannel)
                Text('#',
                    style: TextStyle(
                        fontSize: 19, height: 1, color: selected ? MagnupColors.accent : MagnupColors.muted))
              else
                NickAvatar(nick: b.name, size: 20),
              const SizedBox(width: 12),
              Expanded(
                child: Text(
                  b.isChannel ? b.name.substring(1) : b.name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 14,
                    color: dim ? MagnupColors.muted : (selected ? MagnupColors.text : MagnupColors.text),
                    fontWeight: selected || bold ? FontWeight.w700 : FontWeight.w400,
                    fontStyle: dim ? FontStyle.italic : FontStyle.normal,
                  ),
                ),
              ),
              if (hasDraft)
                Padding(
                  padding: const EdgeInsetsDirectional.only(end: 6),
                  child: Tooltip(message: l10n.blDraft, child: Icon(Icons.edit_outlined, size: 14, color: MagnupColors.muted)),
                ),
              if (muted)
                Padding(
                  padding: const EdgeInsetsDirectional.only(end: 6),
                  child: Tooltip(message: l10n.blMuted, child: Icon(Icons.notifications_off_outlined, size: 14, color: MagnupColors.muted)),
                ),
              if (b.unread > 0 && !selected)
                _Badge(count: b.unread, alert: b.highlighted && !muted, muted: muted)
              else if (b.isChannel && b.joined && app.sessions[accountId]?.guest == null)
                Text('${b.members.length}',
                    style: TextStyle(fontSize: 13, color: selected ? MagnupColors.text : MagnupColors.muted)),
              if (selected && onClose != null)
                Tooltip(
                  message: l10n.chvCloseWindow,
                  child: Semantics(
                    button: true,
                    label: l10n.chvCloseWindow,
                    child: InkWell(
                      onTap: onClose,
                      child: Padding(
                        padding: const EdgeInsetsDirectional.only(start: 8),
                        child: Icon(Icons.close, size: 16, color: MagnupColors.muted),
                      ),
                    ),
                  ),
                ),
            ]),
          ),
        ),
      ),
    )));
  }
}

class _Badge extends StatelessWidget {
  const _Badge({required this.count, required this.alert, this.muted = false});

  final int count;
  final bool alert;
  final bool muted;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 1),
      decoration: BoxDecoration(
        color: alert ? MagnupColors.danger : (muted ? MagnupColors.border : MagnupColors.text.withValues(alpha: 0.16)),
        borderRadius: BorderRadius.circular(10),
      ),
      child: Text(
        count > 99 ? '99+' : '$count',
        style: TextStyle(fontSize: 11, fontWeight: FontWeight.w700, color: alert ? Colors.white : MagnupColors.text),
      ),
    );
  }
}

class _Footer extends StatelessWidget {
  const _Footer({required this.session});

  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final s = session;
    final ping = s.latencyMs;
    final connected = s.state == ConnState.connected;
    final pingColor = ping == null
        ? MagnupColors.muted
        : (ping < 150 ? MagnupColors.online : (ping < 400 ? MagnupColors.warning : MagnupColors.danger));
    final bars = ping == null ? 0 : (ping < 150 ? 4 : (ping < 400 ? 3 : 2));
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      child: Row(children: [
        Container(
          width: 8,
          height: 8,
          decoration:
              BoxDecoration(color: connected ? MagnupColors.online : MagnupColors.muted, shape: BoxShape.circle),
        ),
        const SizedBox(width: 8),
        Expanded(
          child: Text(s.isMagnup ? l10n.blConnMagnup : (s.info.settings.turkishEncoding ? l10n.blConnIrc1254 : l10n.blConnIrc),
              maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12.5)),
        ),
        if (ping != null) ...[
          Text('$ping ms', style: TextStyle(fontSize: 12.5, color: pingColor)),
          const SizedBox(width: 8),
        ],
        Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
          for (var i = 0; i < 4; i++)
            Container(
              width: 3,
              height: 5.0 + i * 3,
              margin: const EdgeInsetsDirectional.only(start: 2),
              decoration: BoxDecoration(
                color: i < bars ? pingColor : MagnupColors.border,
                borderRadius: BorderRadius.circular(1),
              ),
            ),
        ]),
      ]),
    );
  }
}
