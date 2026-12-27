// Right side: a tabbed card with the member list
// grouped by role and the channel's recent activity.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/guest.dart';
import '../core/models.dart';
import 'member_menu.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';
import 'guest_ui.dart';

/// Tabbed card: "Kullanıcılar (N)" and "Oda Hareketleri".
class MemberList extends StatefulWidget {
  const MemberList({super.key});

  @override
  State<MemberList> createState() => _MemberListState();
}

class _MemberListState extends State<MemberList> {
  String _filter = '';
  int _tab = 0;
  // Filters (karar 0043): only people online, and only one role (Magnup role id, or an
  // IRC group such as "Op").
  bool _onlineOnly = false;
  int? _roleId;
  String? _group;
  bool get _filtering => _onlineOnly || _roleId != null || _group != null;
  final Set<String> _collapsed = {};

  static const _order = ['Founder', 'Sop', 'Aop', 'Op', 'Voice', 'Member'];
  static const _plainGroups = {'Member', 'Online', 'Offline'};

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.current;
    final b = app.currentBuffer;
    if (s == null || b == null || !b.isChannel) return const SizedBox.shrink();

    return PanelCard(
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          _TabButton(label: l10n.membersTabUsers, count: b.members.length, active: _tab == 0, onTap: () => setState(() => _tab = 0)),
          _TabButton(label: l10n.membersTabActivity, active: _tab == 1, onTap: () => setState(() => _tab = 1)),
        ]),
        Divider(height: 1, color: MagnupColors.border),
        Expanded(child: _tab == 0 ? _members(app, s, b) : _activity(b)),
      ]),
    );
  }

  Future<void> _filterMenu(BuildContext ctx, AccountSession s, Buffer b) async {
    final box = ctx.findRenderObject() as RenderBox;
    final overlay = Overlay.of(ctx).context.findRenderObject() as RenderBox;
    final pos = box.localToGlobal(Offset(0, box.size.height));
    final roles = s.isMagnup ? (s.roles.where((r) => !r.everyone).toList()..sort((a, b) => b.position.compareTo(a.position))) : const <MRole>[];
    final groups = s.isMagnup ? const <String>[] : [for (final g in _order) if (b.members.any((m) => m.role == g)) g];
    Widget check(bool on, String text, {Color? color}) => Row(children: [
          Icon(on ? Icons.check_box : Icons.check_box_outline_blank, size: 18, color: on ? MagnupColors.accent : MagnupColors.muted),
          const SizedBox(width: 10),
          if (color != null) ...[CircleAvatar(radius: 5, backgroundColor: color), const SizedBox(width: 8)],
          Flexible(child: Text(text, overflow: TextOverflow.ellipsis)),
        ]);
    final v = await showMenu<String>(
      context: ctx,
      color: MagnupColors.panel2,
      position: RelativeRect.fromRect(pos & const Size(1, 1), Offset.zero & overlay.size),
      items: [
        PopupMenuItem(value: 'online', child: check(_onlineOnly, l10n.membersOnlineOnly)),
        if (roles.isNotEmpty || groups.isNotEmpty) const PopupMenuDivider(),
        for (final r in roles) PopupMenuItem(value: 'r${r.id}', child: check(_roleId == r.id, r.name, color: r.colorValue)),
        for (final g in groups) PopupMenuItem(value: 'g$g', child: check(_group == g, MagnupColors.roleLabel(g), color: MagnupColors.role(g))),
        if (_filtering) ...[
          const PopupMenuDivider(),
          PopupMenuItem(value: 'clear', child: Text(l10n.membersClearFilter)),
        ],
      ],
    );
    if (v == null || !mounted) return;
    setState(() {
      if (v == 'online') {
        _onlineOnly = !_onlineOnly;
      } else if (v == 'clear') {
        _onlineOnly = false;
        _roleId = null;
        _group = null;
      } else if (v.startsWith('r')) {
        final id = int.parse(v.substring(1));
        _roleId = _roleId == id ? null : id;
      } else if (v.startsWith('g')) {
        final g = v.substring(1);
        _group = _group == g ? null : g;
      }
    });
  }

  Widget _members(AppState app, AccountSession s, Buffer b) {
    final f = _filter.toLowerCase();
    final groups = <String, List<Member>>{};
    bool keep(Member m) =>
        (f.isEmpty || m.nick.toLowerCase().contains(f)) &&
        (!_onlineOnly || !m.offline) &&
        (_roleId == null || s.rolesOf(m.nick).contains(_roleId)) &&
        (_group == null || m.role == _group);
    for (final m in b.members.where(keep)) {
      // Magnup: online people by role, then everyone offline (karar 0038, 0039).
      final key = !s.isMagnup ? m.role : (m.offline ? 'Offline' : (m.role == 'Member' ? 'Online' : m.role));
      groups.putIfAbsent(key, () => []).add(m);
    }
    final order = s.isMagnup
        ? ['Owner', for (final r in s.roles.where((r) => r.hoist && !r.everyone)) 'r${r.id}', 'Manager', 'Vip', 'Online', 'Offline']
        : _order;
    String label(String g) => g.startsWith('r') ? (s.role(int.tryParse(g.substring(1)) ?? -1)?.name ?? '') : MagnupColors.roleLabel(g);
    Color color(String g) =>
        g.startsWith('r') ? (s.role(int.tryParse(g.substring(1)) ?? -1)?.colorValue ?? MagnupColors.text) : MagnupColors.role(g);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(12, 12, 12, 4),
        child: Row(children: [
          Expanded(
            child: TextField(
              onChanged: (v) => setState(() => _filter = v),
              decoration: InputDecoration(
                isDense: true,
                hintText: l10n.membersSearchHint,
                prefixIcon: const Icon(Icons.search, size: 19),
              ),
            ),
          ),
          const SizedBox(width: 8),
          Builder(
            builder: (ctx) => IconButton(
              tooltip: l10n.membersFilter,
              onPressed: () => _filterMenu(ctx, s, b),
              icon: Icon(_filtering ? Icons.filter_alt : Icons.filter_alt_outlined, size: 20, color: _filtering ? MagnupColors.accent : null),
              style: IconButton.styleFrom(
                side: BorderSide(color: _filtering ? MagnupColors.accent : MagnupColors.border),
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
              ),
            ),
          ),
        ]),
      ),
      Expanded(
        child: ListView(padding: const EdgeInsets.only(bottom: 12), children: [
          for (final role in order)
            if (groups[role] != null) ...[
              InkWell(
                onTap: () => setState(() => _collapsed.contains(role) ? _collapsed.remove(role) : _collapsed.add(role)),
                child: Padding(
                  padding: const EdgeInsetsDirectional.fromSTEB(10, 12, 16, 6),
                  child: Row(children: [
                    Icon(_collapsed.contains(role) ? Icons.chevron_right : Icons.expand_more,
                        size: 16, color: MagnupColors.muted),
                    const SizedBox(width: 2),
                    if (!_plainGroups.contains(role)) ...[
                      role.startsWith('r')
                          ? MagnupRoleBadge(role: s.role(int.tryParse(role.substring(1)) ?? -1), size: 17)
                          : RoleIcon(role: role, size: 17),
                      const SizedBox(width: 8),
                    ],
                    Flexible(
                      child: Text(
                        '${label(role)} — ${groups[role]!.length}',
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w600,
                          color: _plainGroups.contains(role) ? MagnupColors.muted : color(role),
                        ),
                      ),
                    ),
                  ]),
                ),
              ),
              if (!_collapsed.contains(role))
                for (final m in groups[role]!)
                  _MemberTile(
                    member: m,
                    isMe: m.nick.toLowerCase() == (s.nick ?? '').toLowerCase(),
                    onMenu: (pos) =>
                        showMemberMenu(context, position: pos, accountId: s.info.id, nick: m.nick, channel: b.name),
                  ),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 14),
                child: Divider(height: 8, color: MagnupColors.border),
              ),
            ],
        ]),
      ),
    ]);
  }

  /// Recent joins, leaves and mode changes in this channel, newest first.
  Widget _activity(Buffer b) {
    final events = b.lines
        .where((l) => l.kind == LineKind.join || l.kind == LineKind.leave || l.kind == LineKind.event)
        .toList()
        .reversed
        .take(200)
        .toList();
    if (events.isEmpty) {
      return Center(child: Text(l10n.membersNoActivity, style: TextStyle(color: MagnupColors.muted)));
    }
    return ListView.builder(
      padding: const EdgeInsets.symmetric(vertical: 8),
      itemCount: events.length,
      itemBuilder: (_, i) {
        final e = events[i];
        final color = switch (e.kind) {
          LineKind.join => MagnupColors.online,
          LineKind.leave => MagnupColors.danger,
          _ => MagnupColors.muted,
        };
        final t = e.time;
        return Padding(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 5),
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Container(
              margin: const EdgeInsets.only(top: 6),
              width: 7,
              height: 7,
              decoration: BoxDecoration(color: color, shape: BoxShape.circle),
            ),
            const SizedBox(width: 10),
            Expanded(child: Text(e.spans.map((s) => s.text).join(), style: const TextStyle(fontSize: 13))),
            Text('${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}',
                style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
          ]),
        );
      },
    );
  }
}

class _TabButton extends StatelessWidget {
  const _TabButton({required this.label, required this.active, required this.onTap, this.count});

  final String label;
  final int? count;
  final bool active;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Expanded(
      child: InkWell(
        onTap: onTap,
        child: Container(
          height: 50,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: active ? MagnupColors.panel2 : null,
            border: Border(bottom: BorderSide(color: active ? MagnupColors.accent : Colors.transparent, width: 2.5)),
          ),
          child: Text.rich(
            TextSpan(children: [
              TextSpan(text: label),
              if (count != null) TextSpan(text: ' ($count)', style: TextStyle(color: MagnupColors.accent)),
            ]),
            style: TextStyle(
              fontSize: 14,
              fontWeight: active ? FontWeight.w700 : FontWeight.w500,
              color: MagnupColors.text,
            ),
          ),
        ),
      ),
    );
  }
}

class _MemberTile extends StatelessWidget {
  const _MemberTile({required this.member, required this.isMe, required this.onMenu});

  final Member member;
  final bool isMe;

  /// Opens the nick menu at a screen position (click, right-click or long-press).
  final void Function(Offset) onMenu;

  @override
  Widget build(BuildContext context) {
    Offset last = Offset.zero;
    final app = AppScope.of(context);
    // The server doesn't send our own AWAY back (away-notify), so use our own state.
    final away = member.away || (isMe && app.current?.away == true);
    if (app.classic) {
      // mIRC style: "@Kaptan", no avatar, tight rows.
      const prefixOf = {'Founder': '~', 'Sop': '&', 'Aop': '@', 'Op': '%', 'Voice': '+', 'Owner': '~', 'Admin': '&', 'Moderator': '@', 'Manager': '%', 'Vip': '+'};
      final prefix = prefixOf[member.role] ?? '';
      return InkWell(
        mouseCursor: SystemMouseCursors.click,
        onTapDown: (d) => last = d.globalPosition,
        onTap: () => onMenu(last),
        onSecondaryTapUp: (d) => onMenu(d.globalPosition),
        child: Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(16, 2, 12, 2),
          child: Text.rich(
            TextSpan(children: [
              TextSpan(text: prefix, style: TextStyle(color: MagnupColors.role(member.role), fontWeight: FontWeight.w700)),
              TextSpan(text: shownNameTagged(member.nick), style: TextStyle(color: away ? MagnupColors.muted : MagnupColors.text)),
            ]),
            style: TextStyle(fontSize: 14, fontFamily: app.monoFont ? 'JetBrainsMono' : null),
          ),
        ),
      );
    }
    return InkWell(
      mouseCursor: SystemMouseCursors.click,
      onTapDown: (d) => last = d.globalPosition,
      onTap: () => onMenu(last),
      onSecondaryTapUp: (d) => onMenu(d.globalPosition),
      onLongPress: () => onMenu(last),
      child: Padding(
        padding: const EdgeInsetsDirectional.fromSTEB(32, 5, 16, 5),
        child: Row(children: [
          Opacity(
            opacity: member.offline ? 0.4 : (away ? 0.55 : 1),
            child: NickAvatar(nick: member.nick, size: 30, online: member.offline ? null : true, away: away),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Text(
              shownName(member.nick) + (isMe ? ' (${l10n.commonYouSuffix})' : ''),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                fontSize: 14.5,
                color: away || member.offline ? MagnupColors.muted : (app.current?.nameColor(member.nick) ?? MagnupColors.text),
              ),
            ),
          ),
          if (app.current?.bots.contains(member.nick.toLowerCase()) ?? false) ...[const BotTag(), const SizedBox(width: 6)],
          if (member.prefixes.contains('+') && (app.current?.isMagnup ?? false)) ...[const Tooltip(message: 'VIP', child: RoleIcon(role: 'Vip', size: 16)), const SizedBox(width: 6)],
          if (isGuestName(member.nick)) const GuestTag(),
          if (away && !member.offline) Tooltip(message: l10n.statusAway, child: Icon(Icons.nightlight_round, size: 14, color: MagnupColors.warning)),
        ]),
      ),
    );
  }
}
