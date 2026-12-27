// People and channels on Magnup servers (karar 0038): the menu on a name, the profile
// card and the channel settings. IRC networks keep their own versions (member_menu.dart,
// channel_settings_dialog.dart, whois_dialog.dart).

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/guest.dart';
import '../core/models.dart';
import 'games_ui.dart';
import 'messages.dart' show dayLabel;
import 'moderation_ui.dart';
import 'privacy_ui.dart' show canSetDisappear, privacyFacts, showDisappearPicker;
import 'scope.dart';
import 'support_ui.dart' show ChannelBridges;
import 'theme.dart';
import 'write_picker.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';
import 'guest_ui.dart';

String _roleTr(String role) => switch (role) {
      'owner' => l10n.roleOwner,
      'admin' => l10n.roleAdmin,
      'moderator' => l10n.roleModerator,
      _ => l10n.roleMember,
    };

Member? _member(AccountSession s, String? channel, String nick) {
  if (channel == null) return null;
  for (final m in s.find(channel)?.members ?? const <Member>[]) {
    if (m.nick.toLowerCase() == nick.toLowerCase()) return m;
  }
  return null;
}

void _report(BuildContext context, MagnupReply r, String done) {
  if (!context.mounted) return;
  ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.ok ? done : r.message)));
}

// ---------------------------------------------------------------- menu on a name

Future<void> showMagnupMemberMenu(
  BuildContext context, {
  required Offset position,
  required String accountId,
  required String nick,
  String? channel,
}) async {
  final app = AppScope.of(context);
  final s = app.sessions[accountId];
  if (s == null) return;
  final isMe = nick.toLowerCase() == (s.nick ?? '').toLowerCase();
  final bot = s.bots.contains(nick.toLowerCase());
  final them = _member(s, channel, nick);
  final inChannel = channel != null && them != null && (s.find(channel)?.joined ?? false);
  final b = channel == null ? null : s.find(channel);
  // What I may do to them here (karar 0039): the permission and a higher rank.
  final above = inChannel && s.outranks(b, nick);
  final canMute = above && s.can(P.mute, b);
  final canKick = above && s.can(P.kick, b);
  final canBan = above && s.can(P.ban, b);
  final moderate = canMute || canKick || canBan;
  final theirManager = them?.prefixes.contains('%') ?? false;
  final canGrant = above && s.can(P.manageChannel, b) && !theirManager;
  final canRevoke = above && s.can(P.manageChannel, b) && theirManager;
  // The VIP mark opens nothing, so rank does not matter, and managers may wear it too.
  final canVip = inChannel && s.can(P.manageChannel, b) && (s.serverInfo?['features'] as List<dynamic>? ?? const []).contains('vip');
  final theirVip = them?.prefixes.contains('+') ?? false;
  // Roles: anything below my highest role, on people below me (or myself).
  final myRank = s.rankOf(s.nick ?? '');
  final assignable = s.can(P.manageRoles) && !bot && (isMe || s.rankOf(nick) < myRank || s.isOwnerName(s.nick ?? ''))
      ? s.roles.where((r) => !r.everyone && (r.position < myRank)).toList()
      : <MRole>[];
  final online = s.presence.containsKey(nick.toLowerCase());

  // A guest has nothing of a member: they can only be shown the door (5.2). And a guest
  // looking at others gets no menu: there is nothing they may do.
  if (s.guest != null) return;
  if (isGuestName(nick)) {
    return showGuestMenu(context, s, nick, position, onKick: canKick
        ? () async {
            final reason = await _askReason(context, false, shownName(nick), channel);
            if (reason == null) return;
            final r = await app.mreq(accountId, 'channel.kick', {'name': channel, 'user': nick, 'reason': reason});
            if (context.mounted) _report(context, r, l10n.pplKicked(shownName(nick)));
          }
        : null);
  }

  // Finger-sized rows on phones, compact ones under a mouse.
  final rowHeight = MediaQuery.sizeOf(context).shortestSide < 600 ? kMinInteractiveDimension : 40.0;
  PopupMenuItem<String> item(String value, IconData icon, String label, {Color? color}) => PopupMenuItem(
        value: value,
        height: rowHeight,
        child: Row(children: [
          Icon(icon, size: 18, color: color ?? MagnupColors.text),
          const SizedBox(width: 12),
          Flexible(child: Text(label, style: TextStyle(color: color))),
        ]),
      );

  final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
  final choice = await showMenu<String>(
    context: context,
    color: MagnupColors.panel2,
    position: RelativeRect.fromRect(position & const Size(1, 1), Offset.zero & overlay.size),
    items: [
      PopupMenuItem(
        enabled: false,
        height: 40,
        child: Row(children: [
          NickAvatar(nick: nick, size: 24),
          const SizedBox(width: 10),
          Flexible(child: Text(s.displayNames[nick.toLowerCase()] ?? nick, overflow: TextOverflow.ellipsis, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text))),
          if (bot) ...[const SizedBox(width: 6), const BotTag()],
        ]),
      ),
      item('profile', Icons.account_circle_outlined, l10n.profileTitle),
      if (!isMe) item('dm', Icons.chat_bubble_outline, l10n.pplSendMsg),
      if (!isMe && !bot && online && !s.isBlocked(nick)) ...[
        item('call', Icons.call_outlined, l10n.chvVoiceCall),
        item('video', Icons.videocam_outlined, l10n.chvVideoCall),
      ],
      if (!isMe && !bot && !s.isBlocked(nick)) item('game', Icons.sports_esports_outlined, l10n.gInvite),
      if (canGrant || canRevoke || canVip || moderate || assignable.isNotEmpty) const PopupMenuDivider(),
      if (assignable.isNotEmpty) item('roles', Icons.badge_outlined, l10n.pplRoles),
      if (canGrant) item('manager', Icons.star_outline_rounded, l10n.pplMakeManager),
      if (canRevoke) item('unmanager', Icons.star_rounded, l10n.pplRemoveManager),
      if (canVip) item('vip', theirVip ? Icons.remove_circle_outline_rounded : Icons.add_circle_outline_rounded, theirVip ? l10n.pplRemoveVip : l10n.pplMakeVip),
      if (canMute) ...[
        item('mute', Icons.volume_off_outlined, l10n.pplMute),
        item('unmute', Icons.volume_up_outlined, l10n.pplUnmute),
      ],
      if (canKick) item('kick', Icons.logout, l10n.pplKick, color: MagnupColors.warning),
      if (canBan) item('ban', Icons.block, l10n.pplBan, color: MagnupColors.danger),
      if (!isMe) ...[
        const PopupMenuDivider(),
        if (!bot) s.isBlocked(nick) ? item('unblock', Icons.block, l10n.blocksUnblock) : item('block', Icons.block, l10n.pplBlock, color: MagnupColors.danger),
        item('report', Icons.flag_outlined, l10n.msgReport, color: MagnupColors.danger),
      ],
    ],
  );
  if (choice == null || !context.mounted) return;
  switch (choice) {
    case 'profile':
      await showMagnupProfile(context, accountId, nick);
    case 'dm':
      app.command(accountId, '/query $nick');
    case 'game':
      await inviteToGame(context, accountId, nick);
    case 'call' || 'video':
      final err = await app.startCall(accountId, nick, video: choice == 'video');
      if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
    case 'roles':
      await showRolePicker(context, accountId, nick, assignable);
    case 'manager' || 'unmanager':
      final r = await app.mreq(accountId, 'channel.role', {'name': channel, 'user': nick, 'role': choice == 'manager' ? 'manager' : 'member'});
      if (context.mounted) _report(context, r, choice == 'manager' ? l10n.pplIsManager(nick) : l10n.pplNotManager(nick));
    case 'vip':
      final r = await app.mreq(accountId, 'channel.vip', {'name': channel, 'user': nick, 'on': !theirVip});
      if (context.mounted) _report(context, r, theirVip ? l10n.pplNotVip(nick) : l10n.pplIsVip(nick));
    case 'mute':
      final minutes = await _askMute(context, nick);
      if (minutes == null) return;
      final r = await app.mreq(accountId, 'channel.mute', {'name': channel, 'user': nick, 'minutes': minutes});
      if (context.mounted) _report(context, r, '$nick susturuldu');
    case 'unmute':
      final r = await app.mreq(accountId, 'channel.mute', {'name': channel, 'user': nick, 'minutes': 0});
      if (context.mounted) _report(context, r, l10n.pplCanWrite(nick));
    case 'kick' || 'ban':
      final reason = await _askReason(context, choice == 'ban', nick, channel!);
      if (reason == null) return;
      final r = await app.mreq(accountId, choice == 'ban' ? 'channel.ban' : 'channel.kick', {'name': channel, 'user': nick, 'reason': reason});
      if (context.mounted) _report(context, r, choice == 'ban' ? l10n.pplBanned(nick) : l10n.pplKicked(nick));
    case 'block':
      if (await confirmBlock(context, nick) != true || !context.mounted) return;
      final err = await app.setBlocked(accountId, nick, true);
      if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.pplBlocked(nick))));
    case 'unblock':
      final err = await app.setBlocked(accountId, nick, false);
      if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.pplUnblocked(nick))));
    case 'report':
      await showReportDialog(context, accountId, user: nick);
  }
}

/// Ticks for the roles I may give or take; each change goes to the server at once.
Future<void> showRolePicker(BuildContext context, String accountId, String nick, List<MRole> roles) {
  return showDialog<void>(
    context: context,
    builder: (ctx) {
      final app = AppScope.of(ctx);
      return ListenableBuilder(
        listenable: app,
        builder: (ctx, _) {
          final s = app.sessions[accountId];
          final mine = s?.rolesOf(nick) ?? const <int>[];
          return AlertDialog(
            title: Text(l10n.pplRolesTitle(nick)),
            scrollable: true,
            content: SizedBox(
              width: 360,
              child: roles.isEmpty
                  ? Text(l10n.pplNoRoles, style: TextStyle(color: MagnupColors.muted))
                  : ListView(shrinkWrap: true, children: [
                      for (final r in roles)
                        CheckboxListTile(
                          value: mine.contains(r.id),
                          dense: true,
                          controlAffinity: ListTileControlAffinity.leading,
                          title: Row(children: [
                            Container(width: 12, height: 12, decoration: BoxDecoration(color: r.colorValue ?? MagnupColors.muted, shape: BoxShape.circle)),
                            const SizedBox(width: 8),
                            if (r.icon != null) ...[Text(r.icon!), const SizedBox(width: 6)],
                            Flexible(child: Text(r.name, overflow: TextOverflow.ellipsis)),
                          ]),
                          onChanged: (on) async {
                            final res = await app.mreq(accountId, 'role.assign', {'role': r.id, 'user': nick, 'on': on == true});
                            if (!res.ok && ctx.mounted) ScaffoldMessenger.of(ctx).showSnackBar(SnackBar(content: Text(res.message)));
                          },
                        ),
                    ]),
            ),
            actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonOk))],
          );
        },
      );
    },
  );
}

Future<int?> _askMute(BuildContext context, String nick) {
  final options = [(10, l10n.durMinutes(10)), (60, l10n.durHours(1)), (60 * 24, l10n.durDays(1)), (60 * 24 * 7, l10n.durWeeks(1))];
  return showDialog<int>(
    context: context,
    builder: (ctx) => SimpleDialog(
      title: Text(l10n.pplMuteHowLong(nick)),
      children: [
        for (final (m, label) in options) SimpleDialogOption(onPressed: () => Navigator.pop(ctx, m), child: Text(label)),
      ],
    ),
  );
}

Future<String?> _askReason(BuildContext context, bool ban, String nick, String channel) {
  return showDialog<String>(
    context: context,
    builder: (_) => WithText(builder: (ctx, controller) => AlertDialog(
      title: Text(ban ? l10n.pplBanQ(nick, channel) : l10n.pplKickQ(nick, channel)),
      scrollable: true,
      content: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(
          ban ? l10n.pplBanHelp : l10n.pplKickHelp,
          style: TextStyle(color: MagnupColors.muted),
        ),
        const SizedBox(height: 12),
        TextField(
          controller: controller,
          autofocus: true,
          decoration: InputDecoration(hintText: l10n.pplReasonHint),
          onSubmitted: (v) => Navigator.of(ctx).pop(v),
        ),
      ]),
      actions: [
        TextButton(onPressed: () => Navigator.of(ctx).pop(), child: Text(l10n.commonCancel)),
        FilledButton(
          style: FilledButton.styleFrom(backgroundColor: ban ? MagnupColors.danger : MagnupColors.warning),
          onPressed: () => Navigator.of(ctx).pop(controller.text.trim()),
          child: Text(ban ? l10n.pplBanBtn : l10n.pplKickBtn),
        ),
      ],
    )),
  );
}

// ---------------------------------------------------------------- profile card

Future<void> showMagnupProfile(BuildContext context, String accountId, String user) {
  return showDialog<void>(context: context, builder: (_) => _Profile(accountId: accountId, user: user));
}

class _Profile extends StatefulWidget {
  const _Profile({required this.accountId, required this.user});
  final String accountId;
  final String user;

  @override
  State<_Profile> createState() => _ProfileState();
}

class _ProfileState extends State<_Profile> {
  Map<String, dynamic>? _user;
  Map<String, dynamic>? _presence;
  String? _error;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_user == null && _error == null) _load();
  }

  Future<void> _load() async {
    final r = await AppScope.of(context).mreq(widget.accountId, 'profile.get', {'user': widget.user});
    if (!mounted) return;
    setState(() {
      if (r.ok) {
        _user = r.r['user'] as Map<String, dynamic>?;
        _presence = r.r['presence'] as Map<String, dynamic>?;
      } else {
        _error = r.message;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    final u = _user;
    final name = u?['username'] as String? ?? widget.user;
    final display = (u?['display_name'] as String? ?? '').trim();
    final about = (u?['about'] as String? ?? '').trim();
    final role = u?['role'] as String? ?? 'member';
    final bot = u?['bot'] == true;
    final status = _presence?['status'] as String?;
    final (stText, stColor) = switch (status) {
      'online' => (l10n.roleOnline, MagnupColors.online),
      'away' => (l10n.statusAway, MagnupColors.warning),
      'dnd' => (l10n.pplDnd, MagnupColors.danger),
      _ => (l10n.roleOffline, MagnupColors.muted),
    };
    final isMe = name.toLowerCase() == (s?.nick ?? '').toLowerCase();
    final common = [
      for (final b in s?.buffers.values ?? const <Buffer>[])
        if (b.isChannel && b.members.any((m) => m.nick.toLowerCase() == name.toLowerCase())) b.name,
    ];
    final roleKey = switch (role) { 'owner' => 'Owner', 'admin' => 'Admin', 'moderator' => 'Moderator', _ => '' };

    return Dialog(
      backgroundColor: MagnupColors.panel,
      child: SizedBox(
        width: 400,
        // Scrolls when it is taller than the screen (a phone on its side, large text).
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          SizedBox(
            height: 132,
            child: Stack(children: [
              Container(
                height: 84,
                decoration: BoxDecoration(
                  color: MagnupColors.nick(name).withValues(alpha: 0.35),
                  borderRadius: const BorderRadius.vertical(top: Radius.circular(18)),
                ),
              ),
              PositionedDirectional(top: 4, end: 4, child: IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.pop(context), icon: const Icon(Icons.close, size: 20))),
              PositionedDirectional(
                start: 18,
                top: 40,
                child: Container(
                  padding: const EdgeInsets.all(4),
                  decoration: BoxDecoration(color: MagnupColors.panel, shape: BoxShape.circle),
                  child: NickAvatar(nick: name, size: 84),
                ),
              ),
            ]),
          ),
          Padding(
              padding: const EdgeInsets.fromLTRB(22, 0, 22, 22),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                const SizedBox(height: 10),
                Row(children: [
                  Flexible(
                    child: Text(display.isNotEmpty ? display : name,
                        overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 21, fontWeight: FontWeight.w800)),
                  ),
                  if (bot) ...[const SizedBox(width: 8), const BotTag()],
                ]),
                Text('@$name', style: TextStyle(color: MagnupColors.muted)),
                const SizedBox(height: 12),
                Wrap(spacing: 8, runSpacing: 8, children: [
                  _Chip(dot: stColor, text: stText),
                  if (roleKey.isNotEmpty) _Chip(icon: RoleIcon(role: roleKey, size: 14), text: _roleTr(role)),
                ]),
                if (_error != null) ...[
                  const SizedBox(height: 14),
                  Text(_error!, style: TextStyle(color: MagnupColors.danger)),
                ],
                if (about.isNotEmpty) ...[
                  const SizedBox(height: 16),
                  Text(l10n.pplAbout, style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted)),
                  const SizedBox(height: 4),
                  Text(about, style: const TextStyle(fontSize: 14.5, height: 1.45)),
                ],
                if (common.isNotEmpty) ...[
                  const SizedBox(height: 16),
                  Text(isMe ? l10n.pplYourChannels : l10n.pplCommonChannels,
                      style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted)),
                  const SizedBox(height: 6),
                  Wrap(spacing: 6, runSpacing: 6, children: [for (final c in common) _Chip(text: c)]),
                ],
                if (!bot && s != null && s.isMagnup)
                  ProfileGames(
                    accountId: widget.accountId,
                    user: name,
                    isMe: isMe,
                    onInvite: () {
                      Navigator.pop(context);
                      inviteToGame(context, widget.accountId, name);
                    },
                  ),
                if (!isMe) ...[
                  const SizedBox(height: 18),
                  Row(children: [
                    Expanded(
                      child: FilledButton.icon(
                        onPressed: () {
                          Navigator.pop(context);
                          app.command(widget.accountId, '/query $name');
                        },
                        icon: const Icon(Icons.chat_bubble_outline, size: 18),
                        label: Text(l10n.pplSendMsg),
                      ),
                    ),
                    if (!bot && status != null) ...[
                      const SizedBox(width: 8),
                      IconButton.filledTonal(
                        tooltip: l10n.chvVoiceCall,
                        onPressed: () {
                          Navigator.pop(context);
                          app.startCall(widget.accountId, name);
                        },
                        icon: const Icon(Icons.call_outlined),
                      ),
                      IconButton.filledTonal(
                        tooltip: l10n.chvVideoCall,
                        onPressed: () {
                          Navigator.pop(context);
                          app.startCall(widget.accountId, name, video: true);
                        },
                        icon: const Icon(Icons.videocam_outlined),
                      ),
                    ],
                  ]),
                ],
              ]),
          ),
        ]),
        ),
      ),
    );
  }
}

class _Chip extends StatelessWidget {
  const _Chip({required this.text, this.dot, this.icon});
  final String text;
  final Color? dot;
  final Widget? icon;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
      decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(20), border: Border.all(color: MagnupColors.border)),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        if (dot != null) ...[Container(width: 8, height: 8, decoration: BoxDecoration(color: dot, shape: BoxShape.circle)), const SizedBox(width: 6)],
        if (icon != null) ...[icon!, const SizedBox(width: 6)],
        Flexible(child: Text(text, style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600))),
      ]),
    );
  }
}

// ---------------------------------------------------------------- channel settings

Future<void> showMagnupChannelSettings(BuildContext context, String accountId, String channel, {int tab = 0}) {
  return showDialog<void>(context: context, builder: (_) => _ChannelSettings(accountId: accountId, channel: channel, tab: tab));
}

const _slowOptions = [0, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 21600];

String slowLabel(int secs) {
  if (secs == 0) return l10n.dsOff;
  if (secs < 60) return l10n.durSeconds(secs);
  if (secs < 3600) return l10n.durMinutes(secs ~/ 60);
  return l10n.durHours(secs ~/ 3600);
}

class _ChannelSettings extends StatefulWidget {
  const _ChannelSettings({required this.accountId, required this.channel, required this.tab});
  final String accountId;
  final String channel;
  final int tab;

  @override
  State<_ChannelSettings> createState() => _ChannelSettingsState();
}

class _ChannelSettingsState extends State<_ChannelSettings> {
  late final TextEditingController _topic;
  final _rename = TextEditingController();
  /// The channel's current name: follows a rename made here or elsewhere.
  late String _name = widget.channel;
  List<Map<String, dynamic>>? _bans;
  String? _banError;
  bool _saving = false;
  /// "Kimler yazabilir" being edited (null: as the channel has it).
  String? _writeMode;
  List<int>? _writeRoles;

  @override
  void initState() {
    super.initState();
    _topic = TextEditingController();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final b = AppScope.of(context).sessions[widget.accountId]?.find(_name);
    if (_topic.text.isEmpty) _topic.text = b?.topic ?? '';
    if (_rename.text.isEmpty) _rename.text = _name.substring(1);
    if (_bans == null && _banError == null) _loadBans();
  }

  @override
  void dispose() {
    _topic.dispose();
    _rename.dispose();
    super.dispose();
  }

  Future<void> _loadBans() async {
    final r = await AppScope.of(context).mreq(widget.accountId, 'channel.bans', {'name': _name});
    if (!mounted) return;
    setState(() {
      if (r.ok) {
        _bans = (r.r['bans'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
      } else {
        _banError = r.code == 'forbidden' ? l10n.pplBansForbidden : r.message;
      }
    });
  }

  /// Asks twice (the name must be typed), then deletes the channel and everything in it.
  Future<void> _deleteChannel(BuildContext context, String name) async {
    final app = AppScope.of(context);
    final typed = TextEditingController();
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, set) => AlertDialog(
          title: Text(l10n.pplDeleteChanQ(name)),
          scrollable: true,
          content: SizedBox(width: 440, child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(l10n.pplDeleteChannelBody),
            const SizedBox(height: 14),
            Text(l10n.purgeTypeName(name.substring(1)), style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
            const SizedBox(height: 6),
            TextField(controller: typed, autofocus: true, onChanged: (_) => set(() {})),
          ])),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
            FilledButton(
              style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger, foregroundColor: Colors.white),
              onPressed: typed.text.trim().replaceFirst('#', '').toLowerCase() == name.substring(1).toLowerCase() ? () => Navigator.pop(ctx, true) : null,
              child: Text(l10n.pplDeleteForever),
            ),
          ],
        ),
      ),
    );
    typed.dispose();
    if (ok != true || !context.mounted) return;
    final r = await app.mreq(widget.accountId, 'channel.delete', {'name': name});
    if (!context.mounted) return;
    if (r.ok) {
      Navigator.pop(context);
    } else {
      _report(context, r, '');
    }
  }

  Future<void> _update(Map<String, dynamic> p, String done) async {
    final app = AppScope.of(context);
    final r = await app.mreq(widget.accountId, 'channel.update', {'name': _name, ...p});
    if (mounted) _report(context, r, done);
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    // Renamed by someone else while open: find it under its new name.
    var found = s?.find(_name);
    if (found == null && s != null && app.selectedAccount == widget.accountId) {
      final sel = s.find(app.selectedBuffer);
      if (sel != null && sel.isChannel) {
        found = sel;
        _name = sel.name;
      }
    }
    if (s == null || found == null) return const SizedBox.shrink();
    final b = found;
    final manageServer = s.can(P.manageServer);
    final manage = s.can(P.manageChannel, b);
    final managers = b.members.where((m) => m.prefixes.contains('%')).toList();

    return Dialog(
      backgroundColor: MagnupColors.panel,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 820, maxHeight: 680),
        child: DefaultTabController(
          length: 4,
          initialIndex: widget.tab.clamp(0, 3),
          child: MinHeightScroll(minHeight: 440, child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Padding(
              padding: const EdgeInsetsDirectional.fromSTEB(24, 18, 12, 4),
              child: Row(children: [
                Icon(b.private ? Icons.lock_outline : (b.voiceRoom ? Icons.volume_up_rounded : Icons.tag), size: 24, color: MagnupColors.muted),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(l10n.chsTitle(b.name.substring(1)), style: const TextStyle(fontSize: 19, fontWeight: FontWeight.w700)),
                    Text(
                      manage ? l10n.pplCanManage : l10n.pplCantManage,
                      style: TextStyle(fontSize: 12.5, color: manage ? MagnupColors.online : MagnupColors.muted),
                    ),
                  ]),
                ),
                IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.pop(context), icon: const Icon(Icons.close)),
              ]),
            ),
            TabBar(
              isScrollable: true,
              tabAlignment: TabAlignment.start,
              tabs: [Tab(text: l10n.cmdGroupGeneral), Tab(text: l10n.sidePerms), Tab(text: l10n.pplManagersTab), Tab(text: l10n.chvBanned)],
            ),
            Expanded(
              child: TabBarView(children: [
                ListView(padding: const EdgeInsets.all(24), children: [
                  Text(l10n.cmdJoinChannel, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
                  const SizedBox(height: 4),
                  Text(l10n.pplNameKeeps, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                  const SizedBox(height: 10),
                  Row(children: [
                    Expanded(
                      child: TextField(
                        controller: _rename,
                        enabled: manage,
                        maxLength: 32,
                        decoration: InputDecoration(prefixText: '# ', counterText: '', hintText: l10n.pplNameHint),
                      ),
                    ),
                    if (manage) ...[
                      const SizedBox(width: 10),
                      FilledButton(
                        onPressed: _saving
                            ? null
                            : () async {
                                final v = _rename.text.trim().replaceAll(' ', '-');
                                if (v.isEmpty || '#$v' == _name) return;
                                setState(() => _saving = true);
                                final r = await app.mreq(widget.accountId, 'channel.update', {'name': _name, 'rename': v});
                                if (!mounted) return;
                                setState(() {
                                  _saving = false;
                                  if (r.ok) _name = r.r['channel'] as String? ?? _name;
                                });
                                _report(context, r, l10n.pplRenamed);
                              },
                        child: Text(l10n.pplRenameBtn),
                      ),
                    ],
                  ]),
                  if (manageServer && s.categories.isNotEmpty) ...[
                    const SizedBox(height: 18),
                    Text(l10n.sideCategory, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
                    const SizedBox(height: 8),
                    DropdownButtonFormField<int?>(
                      initialValue: s.categories.any((c) => c.id == b.category) ? b.category : null,
                      items: [
                        DropdownMenuItem<int?>(value: null, child: Text(l10n.sideUncategorized)),
                        for (final c in s.categories) DropdownMenuItem<int?>(value: c.id, child: Text(c.name)),
                      ],
                      onChanged: (v) => _update({'category': v}, l10n.pplMoved),
                    ),
                  ],
                  const SizedBox(height: 18),
                  Divider(color: MagnupColors.border),
                  const SizedBox(height: 10),
                  Text(l10n.chsTopic, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
                  const SizedBox(height: 4),
                  Text(l10n.pplTopicHelp, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                  const SizedBox(height: 10),
                  TextField(controller: _topic, enabled: manage, maxLines: 3, maxLength: 390, decoration: InputDecoration(hintText: l10n.pplTopicHint)),
                  if (manage)
                    Align(
                      alignment: AlignmentDirectional.centerEnd,
                      child: FilledButton(
                        onPressed: _saving
                            ? null
                            : () async {
                                setState(() => _saving = true);
                                await _update({'topic': _topic.text.trim()}, l10n.pplTopicSaved);
                                if (mounted) setState(() => _saving = false);
                              },
                        child: Text(l10n.commonSave),
                      ),
                    ),
                  const SizedBox(height: 8),
                  Divider(color: MagnupColors.border),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    value: b.private,
                    onChanged: manage ? (v) => _update({'private': v}, v ? l10n.pplNowPrivate : l10n.pplNowPublic) : null,
                    title: Text(l10n.sideSecret),
                    subtitle: Text(
                      l10n.pplPrivateHelp,
                      style: TextStyle(color: MagnupColors.muted, fontSize: 13),
                    ),
                  ),
                  if (!b.voiceRoom && b.kind != 'ptt') ...[
                    const SizedBox(height: 6),
                    Text(l10n.writeWho, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
                    const SizedBox(height: 8),
                    if (manage) ...[
                      WritePicker(
                        session: s,
                        mode: _writeMode ?? b.writeMode,
                        roles: _writeRoles ?? b.writeRoles,
                        onChanged: (m, r) => setState(() {
                          _writeMode = m;
                          _writeRoles = r;
                        }),
                      ),
                      Align(
                        alignment: AlignmentDirectional.centerEnd,
                        child: FilledButton(
                          onPressed: (_writeMode == null && _writeRoles == null) || ((_writeMode ?? b.writeMode) == 'roles' && (_writeRoles ?? b.writeRoles).isEmpty)
                              ? null
                              : () async {
                                  final m = _writeMode ?? b.writeMode;
                                  await _update({'write': m, if (m == 'roles') 'write_roles': _writeRoles ?? b.writeRoles},
                                      m == 'everyone' ? l10n.pplAllWrite : (m == 'managers' ? l10n.pplNowReadOnly : l10n.pplRolesWrite));
                                  if (mounted) {
                                    setState(() {
                                      _writeMode = null;
                                      _writeRoles = null;
                                    });
                                  }
                                },
                          child: Text(l10n.commonSave),
                        ),
                      ),
                    ] else
                      Text(b.writeMode == 'everyone' ? l10n.writeEveryoneHelp2 : cannotWriteText(s, b), style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                    Divider(color: MagnupColors.border),
                  ],
                  if (manage && b.kind == 'text' && app.bridgesAvailable(s)) ChannelBridges(key: ValueKey(b.name), session: s, channel: b.name),
                  if (b.kind == 'forum')
                    ListTile(
                      contentPadding: EdgeInsets.zero,
                      title: Text(l10n.pplTags),
                      subtitle: Text(b.tags.isEmpty ? l10n.pplNoTags : b.tags.join(' · '), style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                      trailing: manage
                          ? TextButton(
                              onPressed: () async {
                                final c = TextEditingController(text: b.tags.join(', '));
                                final v = await showDialog<String>(
                                  context: context,
                                  builder: (ctx) => AlertDialog(
                                    title: Text(l10n.pplForumTags),
                                    content: TextField(controller: c, autofocus: true, decoration: InputDecoration(hintText: l10n.pplTagsHint)),
                                    actions: [
                                      TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
                                      FilledButton(onPressed: () => Navigator.pop(ctx, c.text), child: Text(l10n.commonSave)),
                                    ],
                                  ),
                                );
                                c.dispose();
                                if (v == null) return;
                                await _update({'tags': [for (final t in v.split(',')) t.trim()].where((t) => t.isNotEmpty).toList()}, l10n.pplTagsSaved);
                              },
                              child: Text(l10n.commonEdit),
                            )
                          : null,
                    ),
                  // Telsiz (karar 0053 Ek 2): how long clips are kept, from the server's
                  // allowed values; only people who manage the channel can change it.
                  if (b.kind == 'ptt') Builder(builder: (context) {
                    final info = app.ptt.info(widget.accountId, _name);
                    final ttls = info.ttls;
                    final cur = b.pttTtl ?? info.ttl;
                    return ListTile(
                      contentPadding: EdgeInsets.zero,
                      title: Text(l10n.pplPttTtl),
                      subtitle: Text(manage ? l10n.pplPttTtlHelp : l10n.pplPttTtlManagersOnly,
                          style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                      trailing: DropdownButton<int>(
                        value: ttls.contains(cur) ? cur : ttls.first,
                        onChanged: manage
                            ? (v) async {
                                final ttl = v ?? ttls.first;
                                final err = await app.ptt.setTtl(widget.accountId, _name, ttl);
                                if (!context.mounted) return;
                                ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.pplPttTtlSet(pttTtlLabel(ttl).toLowerCase()))));
                              }
                            : null,
                        items: [for (final o in ttls) DropdownMenuItem(value: o, child: Text(pttTtlLabel(o)))],
                      ),
                    );
                  }),
                  if (!b.voiceRoom && b.kind != 'ptt')
                    ListTile(
                      contentPadding: EdgeInsets.zero,
                      title: Text(l10n.pplSlowmode),
                      subtitle: Text(l10n.pplSlowmodeHelp,
                          style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                      trailing: DropdownButton<int>(
                        value: _slowOptions.contains(b.slowmode) ? b.slowmode : 0,
                        onChanged: manage ? (v) => _update({'slowmode': v ?? 0}, l10n.pplSlowmodeSet(slowLabel(v ?? 0))) : null,
                        items: [for (final o in _slowOptions) DropdownMenuItem(value: o, child: Text(slowLabel(o)))],
                      ),
                    ),
                  const SizedBox(height: 10),
                  Divider(color: MagnupColors.border),
                  const SizedBox(height: 10),
                  _InfoRow(l10n.pplKind, switch (b.kind) { 'voice' => l10n.chvVoiceRoom, 'stage' => l10n.kindStage, 'forum' => l10n.kindForum, 'ptt' => l10n.kindPtt, _ => l10n.pplTextChannel }),
                  _InfoRow(l10n.sideCategory, s.categories.where((c) => c.id == b.category).firstOrNull?.name ?? l10n.srvSaslNone),
                  _InfoRow(l10n.pplMembersInfo, l10n.pplMembersCount(b.members.length, b.members.where((m) => !m.offline).length)),
                  if ((s.serverInfo?['features'] as List? ?? const []).contains('privacy') && b.kind != 'ptt') ...[
                    const SizedBox(height: 10),
                    ...privacyFacts(context, s, b),
                    if (canSetDisappear(s, b))
                      Align(
                        alignment: AlignmentDirectional.centerStart,
                        child: TextButton.icon(
                          onPressed: () => showDisappearPicker(context, s, b),
                          icon: const Icon(Icons.timer_outlined, size: 18),
                          label: Text(l10n.pplChangeDisappear),
                        ),
                      ),
                  ],
                  if (manageServer) ...[
                    const SizedBox(height: 18),
                    Container(
                      padding: const EdgeInsets.all(14),
                      decoration: BoxDecoration(
                        border: Border.all(color: MagnupColors.danger.withValues(alpha: 0.45)),
                        borderRadius: BorderRadius.circular(12),
                      ),
                      child: Row(children: [
                        Expanded(
                          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                            Text(l10n.pplDeleteChannel, style: const TextStyle(fontWeight: FontWeight.w700)),
                            const SizedBox(height: 2),
                            Text(l10n.pplDeleteChannelSub,
                                style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                          ]),
                        ),
                        const SizedBox(width: 12),
                        OutlinedButton(
                          style: OutlinedButton.styleFrom(foregroundColor: MagnupColors.danger, side: BorderSide(color: MagnupColors.danger)),
                          onPressed: () => _deleteChannel(context, b.name),
                          child: Text(l10n.commonDelete),
                        ),
                      ]),
                    ),
                  ],
                ]),
                manage
                    ? PermissionOverrides(accountId: widget.accountId, scope: 'channel', channel: b.name, voice: b.voiceRoom)
                    : Center(child: Text(l10n.pplPermsManagersOnly, style: TextStyle(color: MagnupColors.muted))),
                ListView(padding: const EdgeInsets.fromLTRB(16, 16, 16, 24), children: [
                  Padding(
                    padding: const EdgeInsets.fromLTRB(8, 0, 8, 12),
                    child: Text(
                      l10n.pplManagersHelp,
                      style: TextStyle(color: MagnupColors.muted, fontSize: 13, height: 1.45),
                    ),
                  ),
                  _Heading(l10n.pplManagers),
                  if (managers.isEmpty)
                    Padding(padding: const EdgeInsets.all(8), child: Text(l10n.pplNoManagers, style: TextStyle(color: MagnupColors.muted)))
                  else
                    for (final m in managers) _PersonRow(member: m, accountId: widget.accountId, channel: b.name),
                ]),
                _bansTab(app, b, s.can(P.ban, b)),
              ]),
            ),
          ])),
        ),
      ),
    );
  }

  Widget _bansTab(AppState app, Buffer b, bool manage) {
    if (_banError != null) return Center(child: Padding(padding: const EdgeInsets.all(24), child: Text(_banError!, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted))));
    final list = _bans;
    if (list == null) return const Center(child: CircularProgressIndicator(strokeWidth: 2));
    if (list.isEmpty) return Center(child: Text(l10n.pplNoBans, style: TextStyle(color: MagnupColors.muted)));
    return ListView.separated(
      padding: const EdgeInsets.all(16),
      itemCount: list.length,
      separatorBuilder: (_, __) => Divider(height: 1, color: MagnupColors.border),
      itemBuilder: (context, i) {
        final x = list[i];
        final user = x['user'] as String? ?? '';
        final ts = DateTime.fromMillisecondsSinceEpoch((x['ts'] as num?)?.toInt() ?? 0);
        final reason = (x['reason'] as String? ?? '').trim();
        return ListTile(
          leading: NickAvatar(nick: user, size: 34),
          title: Text(user),
          subtitle: Text('${x['by'] ?? ''} · ${dayLabel(ts)}${reason.isEmpty ? '' : ' · $reason'}', style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
          trailing: manage
              ? TextButton(
                  onPressed: () async {
                    final r = await app.mreq(widget.accountId, 'channel.unban', {'name': b.name, 'user': user});
                    if (r.ok) setState(() => list.removeAt(i));
                    if (context.mounted) _report(context, r, l10n.pplUnbanned(user));
                  },
                  child: Text(l10n.pplUnban),
                )
              : null,
        );
      },
    );
  }
}

// ---------------------------------------------------------------- permission overrides

/// Per-channel (or per-category) permissions for @herkes, roles and people: each one
/// allowed, denied or left to their roles. Every click is saved at once.
class PermissionOverrides extends StatefulWidget {
  const PermissionOverrides({super.key, required this.accountId, required this.scope, this.channel, this.category, this.voice = false});
  final String accountId;

  /// "channel" or "category".
  final String scope;
  final String? channel;
  final int? category;
  final bool voice;

  @override
  State<PermissionOverrides> createState() => _PermissionOverridesState();
}

class _Ov {
  _Ov(this.kind, this.target, this.allow, this.deny);
  final String kind;
  final int target;
  int allow;
  int deny;
}

class _PermissionOverridesState extends State<PermissionOverrides> {
  List<_Ov>? _list;
  String? _error;
  String _selected = 'role:1';

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_list == null && _error == null) _load();
  }

  Future<void> _load() async {
    final app = AppScope.of(context);
    final r = widget.scope == 'channel'
        ? await app.mreq(widget.accountId, 'channel.perms', {'name': widget.channel})
        : await app.mreq(widget.accountId, 'category.perms', {'id': widget.category});
    if (!mounted) return;
    setState(() {
      if (!r.ok) {
        _error = r.message;
        return;
      }
      _list = [
        for (final o in (r.r['overrides'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>())
          _Ov(o['kind'] as String, (o['target'] as num).toInt(), (o['allow'] as num).toInt(), (o['deny'] as num).toInt()),
      ];
      if (!_list!.any((o) => o.kind == 'role' && o.target == 1)) _list!.insert(0, _Ov('role', 1, 0, 0));
    });
  }

  Future<void> _save(_Ov o) async {
    final app = AppScope.of(context);
    final p = {'kind': o.kind, 'target': o.target, 'allow': o.allow, 'deny': o.deny};
    final r = widget.scope == 'channel'
        ? await app.mreq(widget.accountId, 'channel.perms.set', {'name': widget.channel, ...p})
        : await app.mreq(widget.accountId, 'category.perms.set', {'id': widget.category, ...p});
    if (!r.ok && mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.message)));
      _list = null;
      _load();
    }
  }

  String _label(AccountSession s, _Ov o) {
    if (o.kind == 'role') return s.role(o.target)?.name ?? l10n.pplDeletedRole;
    for (final e in s.userIds.entries) {
      if (e.value == o.target) return e.key;
    }
    return l10n.pplPersonN(o.target);
  }

  Future<void> _add(AccountSession s) async {
    final used = {for (final o in _list!) '${o.kind}:${o.target}'};
    final roles = s.roles.where((r) => !used.contains('role:${r.id}')).toList();
    final people = s.userIds.entries.where((e) => !used.contains('user:${e.value}')).toList()..sort((a, b) => a.key.compareTo(b.key));
    final pick = await showDialog<String>(
      context: context,
      builder: (ctx) => SimpleDialog(
        title: Text(l10n.pplAddRoleOrPerson),
        children: [
          if (roles.isNotEmpty) Padding(padding: const EdgeInsets.fromLTRB(24, 4, 24, 4), child: Text(l10n.pplRolesHeader, style: const TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700))),
          for (final r in roles)
            SimpleDialogOption(
              onPressed: () => Navigator.pop(ctx, 'role:${r.id}'),
              child: Row(children: [
                Container(width: 10, height: 10, decoration: BoxDecoration(color: r.colorValue ?? MagnupColors.muted, shape: BoxShape.circle)),
                const SizedBox(width: 10),
                Text(r.name),
              ]),
            ),
          if (people.isNotEmpty) Padding(padding: const EdgeInsets.fromLTRB(24, 12, 24, 4), child: Text(l10n.pplPeopleHeader, style: const TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700))),
          for (final e in people.take(200))
            SimpleDialogOption(
              onPressed: () => Navigator.pop(ctx, 'user:${e.value}'),
              child: Row(children: [NickAvatar(nick: e.key, size: 20), const SizedBox(width: 10), Text(e.key)]),
            ),
        ],
      ),
    );
    if (pick == null) return;
    final parts = pick.split(':');
    setState(() {
      _list!.add(_Ov(parts[0], int.parse(parts[1]), 0, 0));
      _selected = pick;
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = AppScope.of(context).sessions[widget.accountId];
    if (s == null) return const SizedBox.shrink();
    if (_error != null) return Center(child: Text(_error!, style: TextStyle(color: MagnupColors.muted)));
    final list = _list;
    if (list == null) return const Center(child: CircularProgressIndicator(strokeWidth: 2));
    final cur = list.where((o) => '${o.kind}:${o.target}' == _selected).firstOrNull ?? list.first;
    final defs = s.permList.where((p) => p.channel).where((p) {
      // Hide what makes no sense for this kind of channel.
      const voiceOnly = {'connect', 'speak', 'video', 'screen', 'voice_moderate'};
      if (widget.scope == 'category') return true;
      return widget.voice || !voiceOnly.contains(p.key);
    }).toList();
    final groups = <String, List<PermDef>>{};
    for (final d in defs) {
      groups.putIfAbsent(d.group, () => []).add(d);
    }
    return Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      SizedBox(
        width: 220,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Expanded(
            child: ListView(padding: const EdgeInsets.all(10), children: [
              for (final o in list)
                ListTile(
                  dense: true,
                  selected: identical(o, cur),
                  selectedTileColor: MagnupColors.panel2,
                  shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
                  leading: o.kind == 'role'
                      ? Container(width: 12, height: 12, decoration: BoxDecoration(color: s.role(o.target)?.colorValue ?? MagnupColors.muted, shape: BoxShape.circle))
                      : NickAvatar(nick: _label(s, o), size: 22),
                  title: Text(_label(s, o), overflow: TextOverflow.ellipsis),
                  onTap: () => setState(() => _selected = '${o.kind}:${o.target}'),
                ),
            ]),
          ),
          Padding(
            padding: const EdgeInsets.all(10),
            child: OutlinedButton.icon(onPressed: () => _add(s), icon: const Icon(Icons.add, size: 18), label: Text(l10n.pplAddRoleOrPerson)),
          ),
        ]),
      ),
      VerticalDivider(width: 1, color: MagnupColors.border),
      Expanded(
        child: ListView(padding: const EdgeInsets.fromLTRB(20, 14, 20, 24), children: [
          Row(children: [
            Expanded(child: Text(_label(s, cur), style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700))),
            if (!(cur.kind == 'role' && cur.target == 1))
              TextButton.icon(
                onPressed: () {
                  setState(() {
                    cur.allow = 0;
                    cur.deny = 0;
                    list.remove(cur);
                    _selected = 'role:1';
                  });
                  _save(cur);
                },
                icon: const Icon(Icons.delete_outline, size: 18),
                label: Text(l10n.commonRemove),
              ),
          ]),
          Text(
            widget.scope == 'category'
                ? l10n.pplCatPermsHelp
                : l10n.pplPermsHelp,
            style: TextStyle(color: MagnupColors.muted, fontSize: 12.5, height: 1.4),
          ),
          for (final g in groups.entries) ...[
            const SizedBox(height: 14),
            Text(upperCase(g.key), style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted)),
            for (final d in g.value)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 3),
                child: Row(children: [
                  Expanded(child: Text(d.label, style: const TextStyle(fontSize: 14))),
                  _TriState(
                    value: cur.allow & d.bit != 0 ? 1 : (cur.deny & d.bit != 0 ? -1 : 0),
                    onChanged: (v) {
                      setState(() {
                        cur.allow &= ~d.bit;
                        cur.deny &= ~d.bit;
                        if (v == 1) cur.allow |= d.bit;
                        if (v == -1) cur.deny |= d.bit;
                      });
                      _save(cur);
                    },
                  ),
                ]),
              ),
          ],
        ]),
      ),
    ]);
  }
}

class _TriState extends StatelessWidget {
  const _TriState({required this.value, required this.onChanged});
  final int value;
  final ValueChanged<int> onChanged;

  @override
  Widget build(BuildContext context) {
    Widget seg(int v, IconData icon, Color on, String tip) {
      final active = value == v;
      return Tooltip(
        message: tip,
        child: InkWell(
          onTap: () => onChanged(v),
          borderRadius: BorderRadius.circular(6),
          child: Container(
            width: 34,
            height: 28,
            decoration: BoxDecoration(color: active ? on : Colors.transparent, borderRadius: BorderRadius.circular(6)),
            child: Icon(icon, size: 17, color: active ? Colors.white : MagnupColors.muted),
          ),
        ),
      );
    }

    return Container(
      padding: const EdgeInsets.all(2),
      decoration: BoxDecoration(border: Border.all(color: MagnupColors.border), borderRadius: BorderRadius.circular(8)),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        seg(-1, Icons.close_rounded, MagnupColors.danger, l10n.pplDeny),
        seg(0, Icons.horizontal_rule_rounded, MagnupColors.muted.withValues(alpha: 0.6), l10n.pplInherit),
        seg(1, Icons.check_rounded, MagnupColors.online, l10n.nbAllow),
      ]),
    );
  }
}

class _Heading extends StatelessWidget {
  const _Heading(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(8, 12, 8, 6),
        child: Text(upperCase(text), style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted)),
      );
}

class _PersonRow extends StatelessWidget {
  const _PersonRow({required this.member, required this.accountId, required this.channel});
  final Member member;
  final String accountId;
  final String channel;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      borderRadius: BorderRadius.circular(10),
      onTapUp: (d) => showMagnupMemberMenu(context, position: d.globalPosition, accountId: accountId, nick: member.nick, channel: channel),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
        child: Row(children: [
          NickAvatar(nick: member.nick, size: 30),
          const SizedBox(width: 12),
          Expanded(child: Text(member.nick, style: const TextStyle(fontSize: 14.5))),
          RoleIcon(role: member.role, size: 16),
          const SizedBox(width: 6),
          Text(MagnupColors.roleLabel(member.role), style: TextStyle(fontSize: 12.5, color: MagnupColors.role(member.role))),
        ]),
      ),
    );
  }
}

class _InfoRow extends StatelessWidget {
  const _InfoRow(this.label, this.value);
  final String label;
  final String value;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 6),
        child: Row(children: [
          SizedBox(width: 90, child: Text(label, style: TextStyle(color: MagnupColors.muted))),
          Expanded(child: Text(value)),
        ]),
      );
}


/// Asks before blocking someone (karar 0042) and says what it does.
Future<bool?> confirmBlock(BuildContext context, String nick) => showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.pplBlockQ(nick)),
        scrollable: true,
        content: SizedBox(
          width: 420,
          child: Text(l10n.pplBlockHelp),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger),
            onPressed: () => Navigator.pop(ctx, true),
            child: Text(l10n.pplBlock),
          ),
        ],
      ),
    );
