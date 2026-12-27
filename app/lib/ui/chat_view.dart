// The open window, styled after the mockup: header, topic banner, messages with avatars
// and role icons, colored join/leave boxes, formatting toolbar and input.

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/app_state.dart';
import '../core/guest.dart';
import '../core/models.dart';
import '../core/plat/plat.dart' as plat;
import 'channel_settings_dialog.dart';
import 'channel_list_dialog.dart';
import 'command_menu.dart';
import 'conn_banner.dart';
import 'media_tab.dart';
import 'server_dialog.dart';
import 'irc_text.dart';
import 'member_menu.dart';
import 'composer_actions.dart';
import 'templates_ui.dart';
import 'welcome_ui.dart';
import 'forum_view.dart';
import 'guest_ui.dart';
import 'message_actions.dart';
import 'moderation_ui.dart';
import 'voice_recorder.dart';
import 'messages.dart';
import 'thread_panel.dart';
import 'whois_dialog.dart';
import 'magnup_pages.dart';
import 'magnup_ui.dart';
import 'notifications_ui.dart';
import 'scope.dart';
import 'voice_ui.dart';
import 'write_picker.dart';
import 'e2ee_ui.dart';
import 'nearby_ui.dart';
import 'privacy_ui.dart';
import 'ptt_view.dart';
import 'purge_ui.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class ChatView extends StatefulWidget {
  const ChatView({super.key, this.showMembersButton = false});

  /// When the member list is in a drawer, show a button that opens it.
  final bool showMembersButton;

  @override
  State<ChatView> createState() => _ChatViewState();
}

class _ChatViewState extends State<ChatView> {
  /// Windows whose topic banner the user closed (until the topic changes).
  final Map<String, String?> _hiddenBanners = {};
  bool _searching = false;
  String _query = '';
  final _searchController = TextEditingController();
  ChatLine? _replyTo;
  ChatLine? _editing;
  String? _replyKey;

  @override
  void dispose() {
    _searchController.dispose();
    super.dispose();
  }

  void _toggleSearch() {
    setState(() {
      _searching = !_searching;
      if (!_searching) {
        _query = '';
        _searchController.clear();
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.current;
    final b = app.currentBuffer;
    if (s == null || b == null) return const SizedBox.shrink();
    if (s.isMagnup && s.authRequired) return MagnupAuthPanel(key: ValueKey('auth-${s.info.id}'), session: s);
    // Pages of the server: home, inbox, events, … (karar 0043).
    if (s.isMagnup && app.selectedBuffer.startsWith('~')) return MagnupPageView(key: ValueKey('page-${app.selectedBuffer}'), session: s, page: app.selectedBuffer);

    final key = '${s.info.id}/${b.name.toLowerCase()}';
    final title = b.isServer ? l10n.switcherServerInfo : (b.isChannel ? b.name.substring(1) : b.name);
    final subtitle = b.isServer
        ? '${s.info.settings.host}${s.network != null ? ' · ${s.network}' : ''}'
        : (b.isChannel ? '${s.isMagnup ? (b.voiceRoom ? l10n.chvVoiceRoom : (b.kind == 'ptt' ? l10n.kindPtt : l10n.chvChannel)) : l10n.chvIrcChannel} · ${s.info.name}' : '${l10n.chvPrivate} · ${s.info.name}');
    final topic = stripIrc(b.topic ?? '').trim();
    final showBanner = b.isChannel && topic.isNotEmpty && _hiddenBanners[key] != b.topic;
    final roles = {for (final m in b.members) m.nick.toLowerCase(): m.role};
    if (_replyKey != key) {
      _replyTo = null;
      _editing = null;
    }
    final typingNow = b.typingNow.where((n) => n.toLowerCase() != (s.nick ?? '').toLowerCase()).toList();
    final inCallHere = VoiceRoomPanel.callIn(app, s, b);
    // Drawn over the whole screen by the home page instead.
    final stageElsewhere = VoiceRoomPanel.fillsScreen(context, app);
    final stageBar = VoiceRoomPanel.shortScreen(context) && app.voiceBeside;
    final focusStage = app.voiceFocus && (inCallHere || (s.isMagnup && b.voiceRoom && VoiceRoomPanel.stageActive(app, s, b)));
    // Phones: one compact bar with the menu button; secondary actions go in the menu.
    final phone = MediaQuery.sizeOf(context).width < 600;
    // Small phones: search and video call move into the menu, so the name stays readable.
    final tiny = MediaQuery.sizeOf(context).width < 400;
    final badges = <Widget>[
      if (s.isMagnup && !b.isChannel && !b.isServer) E2eeLock(session: s, buffer: b),
      if (s.isMagnup && b.isChannel && b.e2eeChannel != null) E2eeChannelLock(session: s, buffer: b),
      if (s.isMagnup && !b.isServer && b.disappear > 0) DisappearChip(session: s, buffer: b),
      if (s.isMagnup && b.isChannel && s.guest == null) GuestsHereChip(session: s, buffer: b),
    ];
    // Where the name would get squeezed (phones, mid-size windows, large text), the lock
    // and the timer go on a line under it.
    final badgesBelow = MediaQuery.sizeOf(context).width < 1000 || MediaQuery.textScalerOf(context).scale(1) > 1.3;
    // A guest (5.2) has this one place: no search, pins, settings or member list, and none
    // of the buttons for what the server would refuse.
    final visit = s.guest;
    final guest = visit != null;
    final canCall = s.isMagnup && !b.isChannel && !b.isServer && !s.bots.contains(b.name.toLowerCase()) && !inCallHere && !s.isBlocked(b.name);

    return PanelCard(
      child: MinHeightScroll(
      minHeight: screenMinHeight(context),
      child: Column(children: [
        // Header
        // A minimum, not a fixed height: large text makes it taller instead of cutting it.
        Container(
          constraints: BoxConstraints(minHeight: phone ? 56 : 68),
          padding: EdgeInsets.symmetric(horizontal: phone ? (guest ? 14 : 2) : 16, vertical: 4),
          child: Row(children: [
            if (phone && !guest)
              Builder(
                builder: (ctx) => IconButton(
                  tooltip: l10n.pagesChannelsServers,
                  icon: Badge(
                    isLabelVisible: app.sessions.values.any((x) => x.buffers.values.any((bb) => bb.highlighted && bb != b)) || otherServersActive(app),
                    smallSize: 8,
                    child: const Icon(Icons.menu_rounded),
                  ),
                  onPressed: () => Scaffold.of(ctx).openDrawer(),
                ),
              ),
            if (b.isChannel && b.voiceRoom && s.isMagnup)
              Icon(b.kind == 'stage' ? Icons.podcasts_rounded : Icons.volume_up_rounded, size: phone ? 21 : 26, color: MagnupColors.muted)
            else if (b.isChannel && s.isMagnup && b.kind == 'ptt')
              Icon(Icons.cell_tower_rounded, size: phone ? 20 : 24, color: MagnupColors.muted)
            else if (b.isChannel && s.isMagnup && (b.private || b.kind == 'forum'))
              Icon(b.kind == 'forum' ? Icons.forum_outlined : Icons.lock_outline, size: phone ? 20 : 24, color: MagnupColors.muted)
            else if (b.isChannel)
              Text('#', style: TextStyle(fontSize: phone ? 23 : 30, color: MagnupColors.muted, height: 1))
            else if (b.isServer)
              Icon(Icons.dns_outlined, size: phone ? 21 : 26, color: MagnupColors.muted)
            else
              NickAvatar(nick: b.name, size: phone ? 28 : 32),
            SizedBox(width: phone ? 8 : 14),
            Expanded(
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
                Row(children: [
                  Flexible(
                    child: Text(title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: phone ? 16.5 : 18, fontWeight: FontWeight.w700)),
                  ),
                  if (!badgesBelow) ...badges,
                ]),
                if (badgesBelow && badges.isNotEmpty) Wrap(crossAxisAlignment: WrapCrossAlignment.center, children: badges),
                if (!phone || b.voiceRoom || !b.isChannel)
                  Text(phone && b.isChannel ? (b.kind == 'stage' ? l10n.kindStage : l10n.chvVoiceRoom) : subtitle,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(fontSize: phone ? 11.5 : 12.5, color: MagnupColors.muted)),
              ]),
            ),
            if (b.isChannel && !guest)
              Builder(
                builder: (ctx) => phone
                    ? IconButton(
                        tooltip: l10n.chvMembers(b.members.length),
                        icon: const Icon(Icons.group_outlined, size: 22),
                        color: MagnupColors.muted,
                        onPressed: widget.showMembersButton ? () => Scaffold.of(ctx).openEndDrawer() : null,
                      )
                    : Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 4),
                        child: OutlinedButton.icon(
                          onPressed: widget.showMembersButton ? () => Scaffold.of(ctx).openEndDrawer() : null,
                          icon: const Icon(Icons.group_outlined, size: 18),
                          label: Text('${b.members.length}'),
                          style: OutlinedButton.styleFrom(
                            foregroundColor: MagnupColors.muted,
                            disabledForegroundColor: MagnupColors.muted,
                            side: BorderSide.none,
                            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
                            shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
                          ),
                        ),
                      ),
              ),
            if (canCall) ...[
              _HeaderButton(
                icon: Icons.call_outlined,
                tooltip: l10n.chvVoiceCall,
                onTap: () async {
                  final err = await app.startCall(s.info.id, b.name);
                  if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
                },
              ),
              if (!tiny)
                _HeaderButton(
                  icon: Icons.videocam_outlined,
                  tooltip: l10n.chvVideoCall,
                  onTap: () async {
                    final err = await app.startCall(s.info.id, b.name, video: true);
                    if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
                  },
                ),
            ],
            if (s.isMagnup && !b.isServer && !phone && !guest)
              Builder(
                builder: (ctx) => _HeaderButton(
                  icon: Icons.push_pin_outlined,
                  tooltip: l10n.pinsTitle,
                  onTap: () {
                    final box = ctx.findRenderObject() as RenderBox;
                    showPinnedMessages(context, s.info.id, b.name, box.localToGlobal(Offset(box.size.width, box.size.height)));
                  },
                ),
              ),
            if (tiny || guest)
              const SizedBox.shrink()
            else if (s.isMagnup)
              _HeaderButton(
                icon: app.searchOpen ? Icons.search_off : Icons.search,
                tooltip: app.searchOpen ? l10n.chvCloseSearch : l10n.chvSearchCtrlF,
                onTap: () => app.toggleSearch(),
              )
            else
              _HeaderButton(
                icon: _searching ? Icons.search_off : Icons.search,
                tooltip: _searching ? l10n.chvCloseSearch : l10n.searchTitle,
                onTap: _toggleSearch,
              ),
            // Phones have no top bar: the bell lives in every window's header (karar 0054).
            if (phone && !guest) const NotificationBell(compact: true),
            if (!guest)
              PopupMenuButton<String>(
              tooltip: l10n.msgsMore,
              color: MagnupColors.panel2,
              position: PopupMenuPosition.under,
              icon: const Icon(Icons.more_vert, size: 21),
              style: IconButton.styleFrom(
                foregroundColor: MagnupColors.muted,
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
              ),
              onSelected: (v) async {
                switch (v) {
                  case 'search':
                    s.isMagnup ? app.toggleSearch() : _toggleSearch();
                  case 'video':
                    final err = await app.startCall(s.info.id, b.name, video: true);
                    if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
                  case 'guest':
                    showCallGuest(context, s, channel: b.name);
                  case 'media':
                    showMediaTab(context, s.info.id, b.name);
                  case 'hide':
                    final err = await app.setChannelHidden(s.info.id, b.name, !b.hidden);
                    if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
                  case 'pinned':
                    final w = MediaQuery.sizeOf(context).width;
                    showPinnedMessages(context, s.info.id, b.name, Offset(w - 8, 56));
                  case 'settings':
                    showChannelSettings(context, s.info.id, b.name);
                  case 'bans':
                    showChannelSettings(context, s.info.id, b.name, tab: 1);
                  case 'info':
                    showChannelSettings(context, s.info.id, b.name, tab: 3);
                  case 'disappear':
                    showDisappearPicker(context, s, b);
                  case 'purge':
                    showPurgeDialog(context, s, b);
                  case 'e2ee_on':
                    showChannelE2eeEnable(context, s, b);
                  case 'whois':
                    app.whois(s.info.id, b.name);
                    showWhoisDialog(context, s.info.id, b.name);
                  case 'close':
                    app.closeBuffer(s.info.id, b.name);
                  case 'connect':
                    app.connect(s.info.id);
                  case 'disconnect':
                    app.disconnect(s.info.id);
                  case 'notify_all':
                    app.setNotifyLevel(s.info.id, b.name, 'all');
                  case 'notify_mentions':
                    app.setNotifyLevel(s.info.id, b.name, 'mentions');
                  case 'notify_none':
                    app.setNotifyLevel(s.info.id, b.name, 'none');
                  case 'delete_conv':
                    final ok = await showDialog<bool>(
                      context: context,
                      builder: (ctx) => AlertDialog(
                        title: Text(b.isChannel ? l10n.chvDeleteChannel(b.name) : l10n.chvDeleteDm(b.name)),
                        scrollable: true,
                        content: Text(
                          b.isChannel
                              ? l10n.chvDeleteChannelBody
                              : l10n.chvDeleteDmBody,
                        ),
                        actions: [
                          TextButton(onPressed: () => Navigator.of(ctx).pop(false), child: Text(l10n.commonCancel)),
                          FilledButton(
                            style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger, foregroundColor: Colors.white),
                            onPressed: () => Navigator.of(ctx).pop(true),
                            child: Text(l10n.commonDelete),
                          ),
                        ],
                      ),
                    );
                    if (ok == true) app.deleteConversation(s.info.id, b.name);
                }
              },
              itemBuilder: (_) => [
                if (tiny) ...[
                  PopupMenuItem(
                    value: 'search',
                    child: Row(children: [
                      Icon((s.isMagnup ? app.searchOpen : _searching) ? Icons.search_off : Icons.search, size: 18),
                      const SizedBox(width: 10),
                      Flexible(child: Text((s.isMagnup ? app.searchOpen : _searching) ? l10n.chvCloseSearch : l10n.searchTitle)),
                    ]),
                  ),
                  if (canCall)
                    PopupMenuItem(
                      value: 'video',
                      child: Row(children: [const Icon(Icons.videocam_outlined, size: 18), const SizedBox(width: 10), Flexible(child: Text(l10n.chvVideoCall))]),
                    ),
                  const PopupMenuDivider(),
                ],
                if (phone && s.isMagnup && !b.isServer) ...[
                  PopupMenuItem(
                    value: 'pinned',
                    child: Row(children: [const Icon(Icons.push_pin_outlined, size: 18), const SizedBox(width: 10), Flexible(child: Text(l10n.pinsTitle))]),
                  ),
                  const PopupMenuDivider(),
                ],
                if (!b.isServer) ...[
                  PopupMenuItem(
                    enabled: false,
                    height: 30,
                    child: Text(l10n.chvNotifications, style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, color: MagnupColors.muted)),
                  ),
                  for (final (v, label, icon) in [
                    ('all', l10n.chvNotifyAll, Icons.notifications_active_outlined),
                    ('mentions', l10n.chvNotifyMentions, Icons.alternate_email),
                    ('none', l10n.blMuted, Icons.notifications_off_outlined),
                  ])
                    PopupMenuItem(
                      value: 'notify_$v',
                      child: Row(children: [
                        Icon(icon, size: 18),
                        const SizedBox(width: 10),
                        Flexible(child: Text(label)),
                        if (app.notifyLevel(s.info.id, b) == v) ...[const Spacer(), Icon(Icons.check, size: 16, color: MagnupColors.accent)],
                      ]),
                    ),
                  const PopupMenuDivider(),
                ],
                if (!b.isServer) ...[
                  PopupMenuItem(
                    value: 'delete_conv',
                    child: Row(children: [
                      Icon(Icons.delete_outline, size: 18, color: MagnupColors.danger),
                      const SizedBox(width: 10),
                      Flexible(child: Text(l10n.chvDeleteConv, style: TextStyle(color: MagnupColors.danger))),
                    ]),
                  ),
                  const PopupMenuDivider(),
                ],
                if (canCallGuest(s, b))
                  PopupMenuItem(
                    value: 'guest',
                    child: Row(children: [const Icon(Icons.person_add_alt_outlined, size: 18), const SizedBox(width: 10), Flexible(child: Text(l10n.guestCall))]),
                  ),
                if (s.isMagnup && !b.isServer && app.hasMediaTab(s))
                  PopupMenuItem(
                    value: 'media',
                    child: Row(children: [const Icon(Icons.perm_media_outlined, size: 18), const SizedBox(width: 10), Flexible(child: Text(l10n.mediaTitle))]),
                  ),
                if (s.isMagnup && b.isChannel && b.joined && app.canHideChannels(s))
                  PopupMenuItem(
                    value: 'hide',
                    child: Row(children: [
                      Icon(b.hidden ? Icons.visibility_outlined : Icons.visibility_off_outlined, size: 18),
                      const SizedBox(width: 10),
                      Flexible(child: Text(b.hidden ? l10n.sideUnhideChannel : l10n.sideHideChannel)),
                    ]),
                  ),
                if (canEnableChannelE2ee(s, b))
                  PopupMenuItem(
                    value: 'e2ee_on',
                    child: Row(children: [const Icon(Icons.lock_outline_rounded, size: 18), const SizedBox(width: 10), Flexible(child: Text(l10n.e2eeChTurnOn))]),
                  ),
                if (b.isChannel && b.joined) ...[
                  PopupMenuItem(value: 'settings', child: Text(l10n.sideChannelSettings)),
                  PopupMenuItem(value: 'bans', child: Text(s.isMagnup ? l10n.chvBanned : l10n.chsTabBans)),
                  if (!s.isMagnup) PopupMenuItem(value: 'info', child: Text(l10n.chvChannelInfoFounder)),
                  const PopupMenuDivider(),
                ],
                if (canPurge(s, b))
                  PopupMenuItem(
                    value: 'purge',
                    child: Row(children: [
                      Icon(Icons.delete_sweep_outlined, size: 18, color: MagnupColors.danger),
                      const SizedBox(width: 10),
                      Flexible(child: Text(l10n.sidePurge, style: TextStyle(color: MagnupColors.danger))),
                    ]),
                  ),
                if (canSetDisappear(s, b))
                  PopupMenuItem(
                    value: 'disappear',
                    child: Row(children: [
                      Icon(Icons.timer_outlined, size: 18, color: MagnupColors.muted),
                      const SizedBox(width: 10),
                      Flexible(child: Text(b.disappear > 0 ? l10n.dsLabel(disappearShort(b.disappear)) : l10n.chvDisappearing)),
                    ]),
                  ),
                if (!b.isChannel && !b.isServer) PopupMenuItem(value: 'whois', child: Text(s.isMagnup ? l10n.profileTitle : l10n.memberWhois)),
                if (b.isServer && s.state == ConnState.disconnected)
                  PopupMenuItem(value: 'connect', child: Text(l10n.blConnect))
                else if (b.isServer)
                  PopupMenuItem(value: 'disconnect', child: Text(l10n.blDisconnect))
                else
                  PopupMenuItem(value: 'close', child: Text(b.isChannel ? l10n.cmdLeaveDesc : l10n.chvCloseWindow)),
              ],
            ),
          ]),
        ),
        Divider(height: 1, color: MagnupColors.border),
        // The strips under the header never take more than a part of the height (a phone
        // on its side, large text): past that they scroll, the messages stay in sight.
        _Capped(fraction: 0.35, children: [
        // 4.2: the connection state is always in sight.
        ConnBanner(session: s),
        // 4.2.3: browser notifications, asked in the app's words first.
        if (!guest) const WebNotifBanner(),
        // 5.2: someone without an account waits to be let in.
        if (s.isMagnup && b.isChannel && !guest) GuestDoorBanner(session: s, buffer: b),
        if (showBanner)
          _TopicBanner(text: topic, onClose: () => setState(() => _hiddenBanners[key] = b.topic)),
        if (_searching)
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 10, 12, 0),
            child: TextField(
              controller: _searchController,
              autofocus: true,
              onChanged: (v) => setState(() => _query = v),
              decoration: InputDecoration(
                isDense: true,
                prefixIcon: const Icon(Icons.search, size: 20),
                hintText: l10n.chvSearchHint,
                suffixIcon: IconButton(tooltip: l10n.commonClose, icon: const Icon(Icons.close, size: 18), onPressed: _toggleSearch),
              ),
            ),
          ),
        if (b.isServer) _ServerSummary(session: s),
        ]),
        if (stageElsewhere)
          const SizedBox.shrink()
        else if (stageBar && (inCallHere || (s.isMagnup && b.voiceRoom && VoiceRoomPanel.stageActive(app, s, b))))
          VoiceRoomPanel(session: s, buffer: b, callRoom: inCallHere ? app.voice.room : null)
        else if (inCallHere)
          Expanded(flex: app.voiceFocus ? 1 : 3, child: VoiceRoomPanel(session: s, buffer: b, callRoom: app.voice.room))
        else if (s.isMagnup && b.voiceRoom && VoiceRoomPanel.stageActive(app, s, b))
          // A shared screen gets most of the column (karar 0042).
          Expanded(flex: app.voiceFocus ? 1 : (VoiceRoomPanel.screenShared(app, s, b) ? 5 : 3), child: VoiceRoomPanel(session: s, buffer: b))
        else if (s.isMagnup && b.voiceRoom)
          VoiceRoomPanel(session: s, buffer: b),
        _Capped(fraction: 0.25, children: [
          if (s.isMagnup && !guest) NearbyBanners(session: s),
          if (s.isMagnup && !b.isChannel && !b.isServer && !s.bots.contains(b.name.toLowerCase())) E2eeBanner(session: s),
          if (s.isMagnup && !b.isChannel && !b.isServer) E2eeIdentityBanner(session: s, buffer: b),
        ]),
        if (!focusStage && s.isMagnup && b.isChannel && b.kind == 'forum')
          Expanded(flex: 2, child: ForumView(session: s, buffer: b))
        else if (!focusStage && s.isMagnup && b.isChannel && b.kind == 'ptt')
          Expanded(flex: 2, child: PttView(key: ValueKey('ptt-$key'), session: s, buffer: b))
        else if (!focusStage)
          Expanded(
          flex: 2,
          child: MessageList(
            key: ValueKey('msgs-$key'),
            buffer: b,
            roles: roles,
            query: _query,
            onLoadOlder: b.isServer
                ? null
                : s.isMagnup
                    ? () => app.loadOlder(s.info.id, b.name)
                    : (app.historyEnabled ? () => app.loadOlderIrc(s.info.id, b.name) : null),
            callbacks: MessageCallbacks(
              onNick: (nick, pos) => showMemberMenu(
                context,
                position: pos,
                accountId: s.info.id,
                nick: nick,
                channel: b.isChannel ? b.name : null,
              ),
              onReact: (line, emoji) => app.react(s.info.id, b.name, line.msgid!, emoji),
              onReply: (line) => setState(() {
                _replyTo = line;
                _replyKey = key;
              }),
              onSave: guest ? null : (line) => app.toggleSaved(s.info.id, b.name, line),
              isSaved: (line) => app.isSaved(s.info.id, b.name, line),
              canReact: guest ? visit.allows('write') : s.supportsTags || s.isMagnup,
              autoPreview: app.previewsAuto,
              myNick: s.nick ?? '',
              nicks: {for (final m in b.members) m.nick.toLowerCase()},
              onEdit: s.isMagnup
                  ? (line) => setState(() {
                        _editing = line;
                        _replyTo = null;
                        _replyKey = key;
                      })
                  : null,
              onDelete: s.isMagnup
                  ? (line) async {
                      final ok = await showDialog<bool>(
                        context: context,
                        builder: (ctx) => AlertDialog(
                          title: Text(l10n.chvDeleteMsg),
                          scrollable: true,
                          content: Text(l10n.chvDeleteMsgBody),
                          actions: [
                            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
                            FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonDelete)),
                          ],
                        ),
                      );
                      if (ok == true) app.deleteMessage(s.info.id, b.name, line);
                    }
                  : null,
              canDelete: (line) => app.canDeleteLine(s.info.id, b, line),
              onThread: s.isMagnup && !b.isServer ? (line) => app.openThreadOf(s.info.id, b.name, line.msgid!) : null,
              onPin: app.canPin(s, b) ? (line) => app.setPinned(s.info.id, line.msgid!, !line.pinned) : null,
              onMore: s.isMagnup && !b.isServer ? (line, pos, [first = const []]) => showMessageMoreMenu(context, s, b, line, pos, first) : null,
              onVote: s.isMagnup ? (line, o) => app.vote(s.info.id, line, o) : null,
              onJump: s.isMagnup ? (t, id) => app.openMessage(s.info.id, t, '$id') : null,
              emoji: s.emoji,
              bots: s.bots,
              onComponent: s.isMagnup ? (line, id, values) => app.clickComponent(s.info.id, b.name, line, id, values) : null,
              onDismiss: (line) => app.dismissEphemeral(s.info.id, b.name, line),
            ),
          ),
        ),
        if (focusStage || (s.isMagnup && b.isChannel && b.kind == 'ptt'))
          SizedBox(height: focusStage ? 12 : 0)
        else
          SizedBox(
          height: 20,
          child: typingNow.isEmpty
              ? null
              : Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 22),
                  child: Row(children: [
                    const _TypingDots(),
                    const SizedBox(width: 8),
                    Flexible(
                      child: Text(
                        typingNow.length > 3
                            ? l10n.chvSeveralTyping
                            : l10n.chvTyping(typingNow.map(shownNameTagged).join(', ')),
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 12.5, color: MagnupColors.muted),
                      ),
                    ),
                  ]),
                ),
        ),
        // The welcome flow (karar 0048): above the box, or in its place while the rules wait.
        if (!focusStage && b.isChannel && s.state == ConnState.connected && welcomePending(s) && verificationBlock(s) != 'rules')
          WelcomeBanner(accountId: s.info.id),
        if (!focusStage && b.isChannel && s.state == ConnState.connected && welcomePending(s) && verificationBlock(s) == 'rules')
          WelcomeBanner(accountId: s.info.id)
        else if (!focusStage && s.isMagnup && b.isChannel && s.state == ConnState.connected && verificationBlock(s) != null)
          VerificationBanner(accountId: s.info.id, block: verificationBlock(s)!)
        else if (s.isMagnup && b.isChannel && b.kind == 'ptt')
          const SizedBox.shrink()
        else if (!focusStage && s.isMagnup && b.isChannel && b.joined && b.perms != 0 && !s.can(P.send, b) && (!b.voiceRoom || guest))
          Container(
            margin: const EdgeInsets.fromLTRB(16, 4, 16, 12),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 14),
            decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(12), border: Border.all(color: MagnupColors.border)),
            child: Row(children: [
              Icon(b.writeMode == 'everyone' ? Icons.lock_outline : Icons.campaign_outlined, size: 18, color: MagnupColors.muted),
              const SizedBox(width: 10),
              Expanded(child: Text(guest ? l10n.guestNoWrite : cannotWriteText(s, b), style: TextStyle(color: MagnupColors.muted))),
            ]),
          )
        else if (!focusStage && s.isMagnup && !b.isChannel && !b.isServer && s.isBlocked(b.name))
          Container(
            margin: const EdgeInsets.fromLTRB(16, 4, 16, 12),
            padding: const EdgeInsetsDirectional.fromSTEB(16, 8, 8, 8),
            decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(12), border: Border.all(color: MagnupColors.border)),
            child: Row(children: [
              Icon(Icons.block, size: 18, color: MagnupColors.muted),
              const SizedBox(width: 10),
              Expanded(child: Text(l10n.chvYouBlocked(b.name), style: TextStyle(color: MagnupColors.muted))),
              TextButton(onPressed: () => app.setBlocked(s.info.id, b.name, false), child: Text(l10n.blocksUnblock)),
            ]),
          )
        else if (!focusStage && !(s.isMagnup && b.isChannel && b.kind == 'forum'))
          _Composer(
          key: ValueKey('input-$key'),
          enabled: s.state == ConnState.connected,
          hint: b.isServer
              ? l10n.chvHintServer
              : (b.isChannel ? l10n.chvHintChannel(b.name) : l10n.chvHintDm(L10n.isTurkish ? dativeOf(b.name) : b.name)),
          showToolbar: !b.isServer,
          nicks: b.members.map((m) => m.nick).toList(),
          isPrivate: !b.isChannel && !b.isServer,
          initialText: app.draftOf(s.info.id, b.name),
          onDraft: (t) => app.setDraft(s.info.id, b.name, t),
          replyTo: _replyTo,
          onCancelReply: () => setState(() => _replyTo = null),
          editing: _editing,
          onCancelEdit: () => setState(() => _editing = null),
          uploading: app.uploading > 0,
          plusItems: [
            // Polls and scheduled messages would be plain text on the server: not in an
            // encrypted channel (4.2).
            if (s.isMagnup && !guest && !b.isServer && b.e2eeChannel == null && (!b.isChannel || s.can(P.polls, b))) (Icons.poll_outlined, l10n.pollTitle, () => showPollDialog(context, s, b)),
            if (s.isMagnup && b.isChannel && b.kind == 'forum') (Icons.post_add_outlined, l10n.forumNewPost, () => showForumPostDialog(context, s, b, b.tags)),
            if (s.isMagnup && s.scheduled.any((x) => (x['target'] as String).toLowerCase() == targetOf(b).toLowerCase()))
              (Icons.event_note_outlined, l10n.laterListTitle, () => showScheduledDialog(context, s.info.id, target: targetOf(b))),
          ],
          onSchedule: s.isMagnup && !guest && !b.isServer && b.e2eeChannel == null ? (text) => scheduleMessage(context, s, b, text) : null,
          onTemplate: s.isMagnup && !guest && !b.isServer ? () => showTemplatePicker(context, s.info.id) : null,
          onVoice: s.isMagnup && (!guest || visit.allows('files')) && !b.isServer && (!b.isChannel || s.can(P.voiceMessages, b))
              ? (rec) async {
                  final err = await app.sendVoice(s.info.id, b.name, rec.path, rec.durationMs, rec.waveform);
                  if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
                }
              : null,
          onAttach: s.isMagnup && !b.isServer && (!guest || visit.allows('files'))
              ? () async {
                  final files = await openFiles();
                  if (files.isEmpty) return;
                  // In the browser a picked file has no path: keep its bytes until uploaded.
                  final paths = <String>[];
                  for (final f in files) {
                    if (plat.isWeb) {
                      final p = 'upload/${DateTime.now().microsecondsSinceEpoch}/${f.name}';
                      await plat.writeBytes(p, await f.readAsBytes());
                      paths.add(p);
                    } else {
                      paths.add(f.path);
                    }
                  }
                  final err = await app.sendFiles(s.info.id, b.name, paths);
                  if (err != null && context.mounted) {
                    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
                  }
                }
              : null,
          onSend: (text) {
            final e = _editing;
            if (e != null) {
              if (text.trim() != e.text.trim()) app.editMessage(s.info.id, b.name, e, text);
              setState(() => _editing = null);
              return;
            }
            final r = _replyTo;
            if (r != null && !text.startsWith('/')) {
              app.reply(s.info.id, b.name, r, text);
              setState(() => _replyTo = null);
            } else {
              app.send(text);
            }
            app.typing(s.info.id, b.name, 'done');
          },
          onTyping: (empty) => app.typing(s.info.id, b.name, empty ? 'done' : 'active'),
          onNudge: () => app.nudge(s.info.id, b.name),
          onWink: (name) => app.wink(s.info.id, b.name, name),
          onShareSong: app.nowPlaying == null || guest ? null : () => app.shareNowPlaying(s.info.id, b.name),
          commands: s.isMagnup && !guest && !b.isServer ? () => app.commandsFor(s.info.id, b.name) : null,
          onPickBot: (name, bot) => app.pickCommandBot(s.info.id, b.name, name, bot),
        ),
      ]),
      ),
    );
  }
}

class _HeaderButton extends StatelessWidget {
  const _HeaderButton({required this.icon, required this.tooltip, required this.onTap});

  final IconData icon;
  final String tooltip;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    // Phones: no gaps, but a full finger-sized target (small phones move the less used
    // buttons into the menu instead).
    final phone = MediaQuery.sizeOf(context).width < 600;
    return Padding(
      padding: EdgeInsets.symmetric(horizontal: phone ? 0 : 3),
      child: IconButton(
        tooltip: tooltip,
        onPressed: onTap,
        icon: Icon(icon, size: 21),
        style: IconButton.styleFrom(
          foregroundColor: MagnupColors.muted,
          hoverColor: MagnupColors.text.withValues(alpha: 0.06),
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
        ),
      ),
    );
  }
}

class _TopicBanner extends StatelessWidget {
  const _TopicBanner({required this.text, required this.onClose});

  final String text;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    return Container(
      margin: const EdgeInsets.fromLTRB(12, 12, 12, 4),
      padding: const EdgeInsetsDirectional.fromSTEB(14, 10, 6, 10),
      decoration: BoxDecoration(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: MagnupColors.border),
      ),
      child: Row(children: [
        Icon(Icons.info_outline_rounded, color: MagnupColors.accent, size: 20),
        const SizedBox(width: 10),
        Text('${l10n.chsTopic}  ', style: TextStyle(color: MagnupColors.accent, fontWeight: FontWeight.w700)),
        Expanded(child: Text(text, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.text))),
        IconButton(
          tooltip: l10n.commonClose,
          visualDensity: VisualDensity.compact,
          icon: Icon(Icons.close, size: 18, color: MagnupColors.text),
          onPressed: onClose,
        ),
      ]),
    );
  }
}

/// Formatting toolbar + "+" button + text field + send button.
class _Composer extends StatefulWidget {
  const _Composer({
    super.key,
    required this.enabled,
    required this.hint,
    required this.nicks,
    required this.onSend,
    required this.isPrivate,
    this.showToolbar = true,
    this.initialText = '',
    required this.onDraft,
    this.replyTo,
    required this.onCancelReply,
    this.editing,
    this.onCancelEdit,
    this.onAttach,
    this.uploading = false,
    required this.onTyping,
    required this.onNudge,
    required this.onWink,
    this.onShareSong,
    this.plusItems = const [],
    this.onSchedule,
    this.onTemplate,
    this.onVoice,
    this.commands,
    this.onPickBot,
  });

  /// Magnup windows (karar 0047): the `/` menu's commands, and the bot chosen when two
  /// bots use the same name.
  final Future<List<CommandInfo>> Function()? commands;
  final void Function(String name, String bot)? onPickBot;

  /// Magnup: more things the + button offers (poll …), "send later" with the typed text, and
  /// a recorded voice message.
  final List<(IconData, String, VoidCallback)> plusItems;
  final Future<bool> Function(String text)? onSchedule;

  /// Magnup (karar 0048): picks a message template; its text goes into the box.
  final Future<String?> Function()? onTemplate;
  final void Function(VoiceRecording rec)? onVoice;

  final bool enabled;
  final String hint;
  final List<String> nicks;
  final void Function(String) onSend;
  final bool isPrivate;

  /// Formatting buttons (hidden in the server window, where you type commands).
  final bool showToolbar;

  /// Saved draft for this window, and where to report changes.
  final String initialText;
  final void Function(String) onDraft;
  final ChatLine? replyTo;
  final VoidCallback onCancelReply;

  /// Magnup: the message being edited, file upload.
  final ChatLine? editing;
  final VoidCallback? onCancelEdit;
  final VoidCallback? onAttach;
  final bool uploading;
  final void Function(bool empty) onTyping;

  /// Return seconds to wait when rate limited, 0 when sent.
  final int Function() onNudge;
  final int Function(String name) onWink;
  final VoidCallback? onShareSong;

  @override
  State<_Composer> createState() => _ComposerState();
}

class _ComposerState extends State<_Composer> {
  bool _recording = false;
  final _controller = TextEditingController();
  final _focus = FocusNode();
  final List<String> _history = [];
  int _historyPos = -1;

  // The `/` menu.
  List<CommandInfo>? _commands;
  bool _loadingCommands = false;
  bool _commandsFresh = false;
  CommandMenuModel? _menu;
  int _menuSel = 0;
  String? _menuClosedFor;
  final _menuScroll = ScrollController();

  void _updateMenu() {
    final t = _controller.text;
    final load = widget.commands;
    if (load == null || !t.startsWith('/')) {
      if (_menu != null) setState(() => _menu = null);
      _menuClosedFor = null;
      _commandsFresh = false;
      return;
    }
    // Asked again each time a `/` starts a line (the app keeps the list until it changes).
    if (!_commandsFresh && !_loadingCommands) {
      _commandsFresh = true;
      _loadingCommands = true;
      load().then((list) {
        _loadingCommands = false;
        if (!mounted) return;
        _commands = list;
        _updateMenu();
      });
    }
    final m = _menuClosedFor == t ? null : CommandMenuModel.of(t, _commands ?? const [], widget.nicks);
    final same = m != null && _menu != null && m.command == _menu!.command && m.param == _menu!.param && m.count == _menu!.count;
    setState(() {
      _menu = m;
      if (!same) _menuSel = 0;
      if (m != null && _menuSel >= m.count) _menuSel = 0;
    });
  }

  bool get _menuOpen => _menu != null && _menu!.count > 0;

  void _menuMove(int d) {
    final m = _menu;
    if (m == null || m.count == 0) return;
    setState(() => _menuSel = (_menuSel + d) % m.count);
    final h = m.command == null ? CommandMenuView.rowHeight : 44.0;
    if (_menuScroll.hasClients) {
      final pos = _menuScroll.position;
      final top = _menuSel * h;
      if (top < pos.pixels) _menuScroll.jumpTo(top);
      if (top + h > pos.pixels + pos.viewportDimension) _menuScroll.jumpTo(top + h - pos.viewportDimension);
    }
  }

  /// Inserts the highlighted (or tapped) row. `send`: Enter on a command without
  /// parameters runs it at once.
  void _menuPick(int i, {bool send = false}) {
    final m = _menu;
    if (m == null || i >= m.count) return;
    if (m.command == null) {
      final c = m.commands[i];
      if (c.display != c.name && c.bot != null) widget.onPickBot?.call(c.name, c.bot!);
      final hasArgs = c.options.isNotEmpty;
      _setText('/${c.name}${hasArgs ? ' ' : ''}');
      _focus.requestFocus();
      if (!hasArgs && send) {
        _menu = null;
        _menuClosedFor = _controller.text;
        _send();
        return;
      }
      if (!hasArgs) _menuClosedFor = _controller.text;
      _updateMenu();
      return;
    }
    final t = _controller.text;
    final cut = t.length - m.partial.length - (t.endsWith('"') ? 1 : 0);
    var start = cut;
    // A quoted partial word also loses its opening quote.
    if (start > 0 && (t[start - 1] == '"' || t[start - 1] == '“')) start--;
    _setText('${t.substring(0, start.clamp(0, t.length))}${m.picks[i].insert} ');
    _focus.requestFocus();
    _updateMenu();
  }

  @override
  void initState() {
    super.initState();
    if (widget.initialText.isNotEmpty) {
      _controller.value = TextEditingValue(
        text: widget.initialText,
        selection: TextSelection.collapsed(offset: widget.initialText.length),
      );
    }
    _lastText = widget.initialText;
    _controller.addListener(_changed);
    _focus.addListener(() {
      if (mounted) setState(() {});
    });
  }

  String _lastText = '';

  @override
  void didUpdateWidget(covariant _Composer old) {
    super.didUpdateWidget(old);
    final e = widget.editing;
    if (e != null && e != old.editing) {
      _setText(e.text);
      _focus.requestFocus();
    } else if (e == null && old.editing != null) {
      _controller.clear();
    }
  }

  void _changed() {
    final t = _controller.text;
    if (t == _lastText) return;
    _lastText = t;
    widget.onDraft(t);
    _updateMenu();
    if (t.startsWith('/')) return; // commands are not "typing"
    widget.onTyping(t.isEmpty);
  }

  void _rateLimited(int wait) {
    if (wait <= 0) return;
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.chvWait(wait))));
  }

  @override
  void dispose() {
    _menuScroll.dispose();
    _controller.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _send() {
    final text = _controller.text;
    if (text.trim().isEmpty) {
      // Enter in an empty box must not take the focus away.
      _focus.requestFocus();
      return;
    }
    // Enter in the `/` menu chooses the highlighted command or choice.
    if (_menuOpen) {
      final m = _menu!;
      bool pick;
      if (m.command == null) {
        // "/dice" typed in full: send it; otherwise complete the highlighted name.
        final typed = foldCommand(text.trim());
        pick = !m.commands.any((c) => '/${foldCommand(c.name)}' == typed && !c.options.any((o) => o.required));
      } else {
        final o = m.command!.options[m.param];
        final typed = foldCommand(m.partial.replaceAll('"', ''));
        final exact = m.picks.any((p) => foldCommand(p.insert.replaceAll('"', '')) == typed || foldCommand(p.label) == typed);
        pick = !exact && (typed.isNotEmpty || o.required);
      }
      if (pick) {
        _menuPick(_menuSel, send: true);
        return;
      }
    }
    widget.onSend(text);
    // An /oper line carries a password: it is not kept in the input history.
    final oper = RegExp(r'^\s*/oper\s+(\S+)', caseSensitive: false).firstMatch(text);
    _history.insert(0, oper != null ? '/oper ${oper.group(1)} ' : text);
    if (_history.length > 100) _history.removeLast();
    _historyPos = -1;
    _controller.clear();
    _focus.requestFocus();
  }

  void _setText(String t) {
    _controller.value = TextEditingValue(text: t, selection: TextSelection.collapsed(offset: t.length));
  }

  /// Inserts text at the cursor, or wraps the selection with an mIRC code.
  void _insert(String before, [String after = '']) {
    final v = _controller.value;
    final sel = v.selection.isValid ? v.selection : TextSelection.collapsed(offset: v.text.length);
    final selected = v.text.substring(sel.start, sel.end);
    final text = v.text.replaceRange(sel.start, sel.end, '$before$selected$after');
    final pos = sel.start + before.length + selected.length;
    _controller.value = TextEditingValue(text: text, selection: TextSelection.collapsed(offset: pos));
    _focus.requestFocus();
  }

  void _complete() {
    final text = _controller.text;
    final cursor = _controller.selection.baseOffset < 0 ? text.length : _controller.selection.baseOffset;
    final start = text.lastIndexOf(' ', cursor - 1) + 1;
    final prefix = text.substring(start, cursor).toLowerCase();
    if (prefix.isEmpty) return;
    final match = widget.nicks.where((n) => n.toLowerCase().startsWith(prefix)).toList();
    if (match.isEmpty) return;
    final suffix = start == 0 ? ': ' : ' ';
    final completed = text.substring(0, start) + match.first + suffix + text.substring(cursor);
    final pos = start + match.first.length + suffix.length;
    _controller.value = TextEditingValue(text: completed, selection: TextSelection.collapsed(offset: pos));
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
    if (e.logicalKey == LogicalKeyboardKey.escape && widget.editing != null) {
      widget.onCancelEdit?.call();
      return KeyEventResult.handled;
    }
    if (_menuOpen) {
      if (e.logicalKey == LogicalKeyboardKey.arrowDown || e.logicalKey == LogicalKeyboardKey.arrowUp) {
        _menuMove(e.logicalKey == LogicalKeyboardKey.arrowDown ? 1 : -1);
        return KeyEventResult.handled;
      }
      if (e.logicalKey == LogicalKeyboardKey.tab) {
        _menuPick(_menuSel);
        return KeyEventResult.handled;
      }
    }
    if (_menu != null && e.logicalKey == LogicalKeyboardKey.escape) {
      setState(() {
        _menuClosedFor = _controller.text;
        _menu = null;
      });
      return KeyEventResult.handled;
    }
    if (e.logicalKey == LogicalKeyboardKey.tab) {
      _complete();
      return KeyEventResult.handled;
    }
    if (e.logicalKey == LogicalKeyboardKey.arrowUp && _history.isNotEmpty) {
      _historyPos = (_historyPos + 1).clamp(0, _history.length - 1);
      _setText(_history[_historyPos]);
      return KeyEventResult.handled;
    }
    if (e.logicalKey == LogicalKeyboardKey.arrowDown && _historyPos >= 0) {
      _historyPos--;
      _setText(_historyPos < 0 ? '' : _history[_historyPos]);
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  Future<void> _pickEmoji(BuildContext context, Offset at) async {
    final picked = await showEmojiPicker(context, at, full: true);
    if (picked != null) _insert(picked);
  }

  /// A message template's text goes where the cursor is (karar 0048).
  Future<void> _pickTemplate() async {
    final t = await widget.onTemplate!();
    if (t == null || !mounted) return;
    final v = _controller.value;
    final at = v.selection.isValid ? v.selection.start : v.text.length;
    final end = v.selection.isValid ? v.selection.end : v.text.length;
    _controller.value = TextEditingValue(text: v.text.replaceRange(at, end, t), selection: TextSelection.collapsed(offset: at + t.length));
    _focus.requestFocus();
  }

  /// Phones: the "+" menu holds what the desktop toolbar has (attachments, polls,
  /// sending later, and in private chats nudges and animations).
  Future<void> _phonePlus(BuildContext ctx) async {
    final items = <(IconData, String, VoidCallback)>[
      if (widget.onAttach != null) (Icons.attach_file_rounded, l10n.chvFileOrImage, widget.onAttach!),
      ...widget.plusItems,
      if (widget.onTemplate != null) (Icons.text_snippet_outlined, l10n.tplTitle, _pickTemplate),
      if (widget.onSchedule != null)
        (Icons.schedule_send_outlined, l10n.chvSendLater, () async {
          if (await widget.onSchedule!(_controller.text)) {
            _controller.clear();
            widget.onDraft('');
          }
        }),
      if (widget.isPrivate) ...[
        (Icons.vibration, l10n.chvNudge, () => _rateLimited(widget.onNudge())),
        (Icons.water_drop_outlined, l10n.chvSendBalloon, () => _rateLimited(widget.onWink('balloon'))),
        (Icons.celebration_outlined, l10n.chvSendConfetti, () => _rateLimited(widget.onWink('confetti'))),
        (Icons.favorite_border, l10n.chvSendHeart, () => _rateLimited(widget.onWink('hearts'))),
        (Icons.waving_hand_outlined, l10n.chvSendApplause, () => _rateLimited(widget.onWink('applause'))),
      ],
      if (widget.onShareSong != null) (Icons.music_note_rounded, l10n.chvShareSong, widget.onShareSong!),
    ];
    if (items.isEmpty) return;
    final pick = await showModalBottomSheet<VoidCallback>(
      context: context,
      backgroundColor: MagnupColors.panel,
      showDragHandle: true,
      builder: (c) => SafeArea(
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            for (final it in items) ListTile(leading: Icon(it.$1), title: Text(it.$2), onTap: () => Navigator.pop(c, it.$3)),
            const SizedBox(height: 8),
          ]),
        ),
      ),
    );
    pick?.call();
  }

  Widget _phoneBanner(IconData icon, String text, VoidCallback? onClose) => Container(
        padding: const EdgeInsetsDirectional.fromSTEB(14, 6, 4, 6),
        decoration: BoxDecoration(
          color: MagnupColors.accent.withValues(alpha: 0.10),
          borderRadius: BorderRadius.circular(10),
        ),
        margin: const EdgeInsets.only(bottom: 6),
        child: Row(children: [
          Icon(icon, size: 17, color: MagnupColors.accent),
          const SizedBox(width: 8),
          Expanded(child: Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13, color: MagnupColors.muted))),
          IconButton(tooltip: l10n.commonClose, visualDensity: VisualDensity.compact, icon: const Icon(Icons.close, size: 16), onPressed: onClose),
        ]),
      );

  /// The `/` menu over the message box, when there is something to show.
  Widget _withMenu(Widget composer, EdgeInsets pad) {
    final m = _menu;
    final show = m != null && !(m.command == null && m.commands.isEmpty);
    // The same tree with or without the menu, so the text field keeps its focus.
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      if (show) Padding(key: const ValueKey('menu'), padding: pad, child: CommandMenuView(model: m, selected: _menuSel, controller: _menuScroll, onPick: (i) => _menuPick(i))),
      KeyedSubtree(key: const ValueKey('box'), child: composer),
    ]);
  }

  Widget _buildPhone(BuildContext context) => _withMenu(_buildPhoneBox(context), const EdgeInsets.fromLTRB(8, 0, 8, 6));

  Widget _buildPhoneBox(BuildContext context) {
    final enabled = widget.enabled;
    final hasPlus = widget.onAttach != null || widget.plusItems.isNotEmpty || widget.onSchedule != null || widget.isPrivate;
    return Container(
      decoration: BoxDecoration(color: MagnupColors.panel, border: Border(top: BorderSide(color: MagnupColors.border))),
      padding: const EdgeInsetsDirectional.fromSTEB(6, 8, 8, 8),
      child: Column(mainAxisSize: MainAxisSize.min, children: [
        if (widget.editing != null) _phoneBanner(Icons.edit_outlined, l10n.chvEditing, widget.onCancelEdit),
        if (widget.replyTo != null) _phoneBanner(Icons.reply_rounded, '${shownNameTagged(widget.replyTo!.from ?? '')}: ${widget.replyTo!.text}', widget.onCancelReply),
        Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
          if (hasPlus)
            Padding(
              padding: const EdgeInsets.only(bottom: 2),
              child: widget.uploading
                  ? const SizedBox(width: 44, height: 44, child: Padding(padding: EdgeInsets.all(12), child: CircularProgressIndicator(strokeWidth: 2)))
                  : Builder(
                      builder: (ctx) => IconButton(
                        tooltip: l10n.commonAdd,
                        onPressed: enabled ? () => _phonePlus(ctx) : null,
                        icon: const Icon(Icons.add_circle_outline_rounded, size: 28),
                        color: MagnupColors.muted,
                      ),
                    ),
            ),
          if (_recording)
            Expanded(
              child: VoiceRecordBar(
                onCancel: () => setState(() => _recording = false),
                onDone: (rec) {
                  setState(() => _recording = false);
                  widget.onVoice?.call(rec);
                },
              ),
            )
          else ...[
            Expanded(
              child: Container(
                constraints: const BoxConstraints(minHeight: 44),
                decoration: BoxDecoration(
                  color: MagnupColors.panel2,
                  borderRadius: BorderRadius.circular(22),
                  border: Border.all(color: _focus.hasFocus ? MagnupColors.accent.withValues(alpha: 0.5) : MagnupColors.border),
                ),
                child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
                  Expanded(
                    child: Focus(
                      onKeyEvent: _onKey,
                      child: TextField(
                        controller: _controller,
                        focusNode: _focus,
                        enabled: enabled,
                        minLines: 1,
                        maxLines: 5,
                        keyboardType: TextInputType.multiline,
                        textCapitalization: TextCapitalization.sentences,
                        style: const TextStyle(fontSize: 15.5),
                        decoration: InputDecoration(
                          hintText: enabled ? widget.hint : l10n.commonNotConnectedShort,
                          hintMaxLines: 1,
                          isDense: true,
                          filled: false,
                          border: InputBorder.none,
                          enabledBorder: InputBorder.none,
                          focusedBorder: InputBorder.none,
                          disabledBorder: InputBorder.none,
                          contentPadding: const EdgeInsetsDirectional.fromSTEB(16, 12, 4, 12),
                        ),
                      ),
                    ),
                  ),
                  Builder(
                    builder: (ctx) => IconButton(
                      tooltip: 'Emoji',
                      icon: Icon(Icons.sentiment_satisfied_alt_rounded, color: MagnupColors.muted),
                      onPressed: enabled
                          ? () {
                              final box = ctx.findRenderObject() as RenderBox;
                              _pickEmoji(context, box.localToGlobal(Offset.zero));
                            }
                          : null,
                    ),
                  ),
                ]),
              ),
            ),
            const SizedBox(width: 6),
            // One round button: a microphone while empty, send once there is text.
            ValueListenableBuilder<TextEditingValue>(
              valueListenable: _controller,
              builder: (ctx, v, _) {
                final voice = v.text.trim().isEmpty && widget.onVoice != null && widget.editing == null;
                // A finger-sized target with a name for screen readers.
                return Tooltip(
                  message: voice ? l10n.chvRecordVoice : l10n.commonSend,
                  child: SizedBox(
                  width: 48,
                  height: 48,
                  child: FilledButton(
                    onPressed: !enabled ? null : (voice ? () => setState(() => _recording = true) : _send),
                    style: FilledButton.styleFrom(
                      backgroundColor: voice ? MagnupColors.panel2 : MagnupColors.accent,
                      foregroundColor: voice ? MagnupColors.text : MagnupColors.onAccent,
                      padding: EdgeInsets.zero,
                      shape: const CircleBorder(),
                    ),
                    child: Icon(voice ? Icons.mic_none_rounded : Icons.send_rounded, size: 21, semanticLabel: voice ? l10n.chvRecordVoice : l10n.commonSend),
                  ),
                ),
                );
              },
            ),
          ],
        ]),
      ]),
    );
  }

  @override
  Widget build(BuildContext context) {
    final enabled = widget.enabled;
    if (MediaQuery.sizeOf(context).width < 600) return _buildPhone(context);
    return _withMenu(_buildDesktop(context, enabled), const EdgeInsets.fromLTRB(16, 0, 16, 0));
  }

  Widget _buildDesktop(BuildContext context, bool enabled) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
      child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
        if (widget.onAttach != null) ...[
          SizedBox(
            height: 48,
            child: widget.uploading
                ? const Padding(
                    padding: EdgeInsets.symmetric(horizontal: 14),
                    child: Center(child: SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2))),
                  )
                : (widget.plusItems.isEmpty && widget.onSchedule == null
                    ? _SquareButton(icon: Icons.add, tooltip: l10n.chvSendFile, onTap: enabled ? widget.onAttach! : () {})
                    : Builder(
                        builder: (ctx) => _SquareButton(
                          icon: Icons.add,
                          tooltip: l10n.commonAdd,
                          onTap: !enabled
                              ? () {}
                              : () async {
                                  final box = ctx.findRenderObject() as RenderBox;
                                  final at = box.localToGlobal(Offset.zero);
                                  final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
                                  final items = <(IconData, String, VoidCallback)>[
                                    (Icons.attach_file_rounded, l10n.chvFileOrImage, widget.onAttach!),
                                    ...widget.plusItems,
                                    if (widget.onTemplate != null)
                                      (Icons.text_snippet_outlined, l10n.tplTitle, _pickTemplate),
                                    if (widget.onSchedule != null)
                                      (Icons.schedule_send_outlined, l10n.chvSendLater, () async {
                                        if (await widget.onSchedule!(_controller.text)) {
                                          _controller.clear();
                                          widget.onDraft('');
                                        }
                                      }),
                                  ];
                                  final pick = await showMenu<int>(
                                    context: context,
                                    color: MagnupColors.panel2,
                                    position: RelativeRect.fromRect(Rect.fromLTWH(at.dx, at.dy - 8, 1, 1), Offset.zero & overlay.size),
                                    items: [
                                      for (var i = 0; i < items.length; i++)
                                        PopupMenuItem(
                                          value: i,
                                          height: 42,
                                          child: Row(children: [Icon(items[i].$1, size: 19), const SizedBox(width: 12), Flexible(child: Text(items[i].$2))]),
                                        ),
                                    ],
                                  );
                                  if (pick != null) items[pick].$3();
                                },
                        ),
                      )),
          ),
          const SizedBox(width: 10),
        ] else if (AppScope.of(context).showComingSoon) ...[
          _SquareButton(icon: Icons.add, tooltip: l10n.chvAddFile, onTap: () => comingSoon(context, l10n.chvFileSharing)),
          const SizedBox(width: 10),
        ],
        if (_recording)
          Expanded(
            child: VoiceRecordBar(
              onCancel: () => setState(() => _recording = false),
              onDone: (rec) {
                setState(() => _recording = false);
                widget.onVoice?.call(rec);
              },
            ),
          )
        else
        Expanded(
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 150),
            decoration: BoxDecoration(
              color: MagnupColors.panel2,
              borderRadius: BorderRadius.circular(12),
              border: Border.all(
                color: _focus.hasFocus ? MagnupColors.accent.withValues(alpha: 0.5) : MagnupColors.border,
                width: _focus.hasFocus ? 1.4 : 1,
              ),
            ),
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              if (widget.showToolbar)
              // From the start of the box, over the text; scrolls sideways when the window is too
              // narrow for every tool.
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  padding: const EdgeInsetsDirectional.fromSTEB(5, 4, 8, 0),
                  child: Row(children: [
                    _ToolButton(label: 'B', tooltip: l10n.chvBold, style: const TextStyle(fontWeight: FontWeight.w800), onTap: enabled ? () => _insert('\x02', '\x02') : null),
                    _ToolButton(label: 'I', tooltip: l10n.chvItalic, style: const TextStyle(fontStyle: FontStyle.italic, fontFamily: 'serif'), onTap: enabled ? () => _insert('\x1D', '\x1D') : null),
                    _ToolButton(label: 'U', tooltip: l10n.chvUnderline, style: const TextStyle(decoration: TextDecoration.underline), onTap: enabled ? () => _insert('\x1F', '\x1F') : null),
                    _ToolButton(icon: Icons.link, tooltip: l10n.colLink, onTap: enabled ? () => _insert('https://') : null),
                    Builder(
                      builder: (ctx) => _ToolButton(
                        icon: Icons.sentiment_satisfied_alt,
                        tooltip: 'Emoji',
                        onTap: enabled
                            ? () {
                                final box = ctx.findRenderObject() as RenderBox;
                                _pickEmoji(context, box.localToGlobal(Offset.zero));
                              }
                            : null,
                      ),
                    ),
                    if (widget.onShareSong != null)
                      _ToolButton(icon: Icons.music_note_rounded, tooltip: l10n.chvShareSong, onTap: enabled ? widget.onShareSong : null),
                    if (widget.isPrivate) ...[
                      _ToolButton(
                        icon: Icons.vibration,
                        tooltip: l10n.chvNudge,
                        onTap: enabled ? () => _rateLimited(widget.onNudge()) : null,
                      ),
                      PopupMenuButton<String>(
                        tooltip: l10n.chvSendAnimation,
                        enabled: enabled,
                        color: MagnupColors.panel2,
                        onSelected: (v) => _rateLimited(widget.onWink(v)),
                        itemBuilder: (_) => [
                          PopupMenuItem(value: 'balloon', child: Text(l10n.chvBalloon)),
                          PopupMenuItem(value: 'confetti', child: Text(l10n.chvConfetti)),
                          PopupMenuItem(value: 'hearts', child: Text(l10n.chvHearts)),
                          PopupMenuItem(value: 'applause', child: Text(l10n.chvApplause)),
                        ],
                        child: SizedBox(
                          width: 34,
                          height: 32,
                          child: Icon(Icons.celebration_outlined, size: 19, color: enabled ? MagnupColors.text : MagnupColors.muted),
                        ),
                      ),
                    ],
                  ]),
                ),
              ),
              if (widget.showToolbar) Divider(height: 1, color: MagnupColors.border),
              if (widget.editing != null)
                Container(
                  color: MagnupColors.accent.withValues(alpha: 0.10),
                  padding: const EdgeInsetsDirectional.fromSTEB(12, 6, 4, 6),
                  child: Row(children: [
                    Icon(Icons.edit_outlined, size: 17, color: MagnupColors.accent),
                    const SizedBox(width: 8),
                    Expanded(child: Text(l10n.chvEditingEsc, style: TextStyle(fontSize: 13, color: MagnupColors.muted))),
                    IconButton(
                      tooltip: l10n.chvCancelEdit,
                      visualDensity: VisualDensity.compact,
                      icon: const Icon(Icons.close, size: 16),
                      onPressed: widget.onCancelEdit,
                    ),
                  ]),
                ),
              if (widget.replyTo != null)
                Container(
                  color: MagnupColors.accent.withValues(alpha: 0.10),
                  padding: const EdgeInsetsDirectional.fromSTEB(12, 6, 4, 6),
                  child: Row(children: [
                    Icon(Icons.reply_rounded, size: 18, color: MagnupColors.accent),
                    const SizedBox(width: 8),
                    Text('${l10n.chvReplyTo(widget.replyTo!.from)} ',
                        style: TextStyle(fontSize: 13, color: MagnupColors.muted)),
                    Expanded(
                      child: Text(widget.replyTo!.text,
                          maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 13)),
                    ),
                    IconButton(
                      tooltip: l10n.chvCancelReply,
                      visualDensity: VisualDensity.compact,
                      icon: const Icon(Icons.close, size: 16),
                      onPressed: widget.onCancelReply,
                    ),
                  ]),
                ),
              Focus(
                onKeyEvent: _onKey,
                child: TextField(
                  controller: _controller,
                  focusNode: _focus,
                  autofocus: true,
                  enabled: enabled,
                  textInputAction: TextInputAction.send,
                  onSubmitted: (_) => _send(),
                  decoration: InputDecoration(
                    hintText: enabled ? widget.hint : l10n.commonNotConnectedShort,
                    hintMaxLines: 1,
                    filled: false,
                    border: InputBorder.none,
                    enabledBorder: InputBorder.none,
                    focusedBorder: InputBorder.none,
                    disabledBorder: InputBorder.none,
                    contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 14),
                  ),
                ),
              ),
            ]),
          ),
        ),
        if (!_recording && widget.onVoice != null) ...[
          const SizedBox(width: 10),
          SizedBox(
            height: 48,
            child: _SquareButton(icon: Icons.mic_none_rounded, tooltip: l10n.chvRecordVoice, onTap: enabled ? () => setState(() => _recording = true) : null),
          ),
        ],
        if (!_recording) const SizedBox(width: 10),
        if (!_recording)
        Tooltip(
          message: l10n.commonSend,
          child: SizedBox(
          width: 64,
          height: 48,
          child: FilledButton(
            onPressed: enabled ? _send : null,
            style: FilledButton.styleFrom(
              backgroundColor: MagnupColors.accent,
              padding: EdgeInsets.zero,
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
            ),
            child: Icon(Icons.send_rounded, size: 24, semanticLabel: l10n.commonSend),
          ),
        ),
        ),
      ]),
    );
  }
}

class _ToolButton extends StatelessWidget {
  const _ToolButton({this.label, this.icon, required this.tooltip, this.style, this.onTap});

  final String? label;
  final IconData? icon;
  final String tooltip;
  final TextStyle? style;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final color = onTap == null ? MagnupColors.muted : MagnupColors.text;
    return Tooltip(
      message: tooltip,
      child: InkWell(
        borderRadius: BorderRadius.circular(6),
        onTap: onTap,
        child: SizedBox(
          width: 34,
          height: 32,
          child: Center(
            child: icon != null
                ? Icon(icon, size: 19, color: color)
                : Text(label!, style: (style ?? const TextStyle()).copyWith(fontSize: 16, color: color)),
          ),
        ),
      ),
    );
  }
}

class _SquareButton extends StatelessWidget {
  const _SquareButton({required this.icon, required this.tooltip, required this.onTap});

  final IconData icon;
  final String tooltip;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: Opacity(
        opacity: onTap == null ? 0.5 : 1,
        child: Material(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(12),
        child: InkWell(
          borderRadius: BorderRadius.circular(12),
          onTap: onTap,
          child: Container(
            width: 48,
            height: 48,
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(12),
              border: Border.all(color: MagnupColors.border),
            ),
            child: Icon(icon, color: MagnupColors.text),
          ),
        ),
      ),
      ),
    );
  }
}

/// Strips stacked under a header, at most [fraction] of the screen's height; they scroll
/// past that.
class _Capped extends StatelessWidget {
  const _Capped({required this.fraction, required this.children});
  final double fraction;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    if (children.isEmpty) return const SizedBox.shrink();
    final h = MediaQuery.sizeOf(context).height - MediaQuery.viewInsetsOf(context).bottom;
    return ConstrainedBox(
      constraints: BoxConstraints(maxHeight: (h * fraction).clamp(120.0, double.infinity)),
      child: SingleChildScrollView(
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: children),
      ),
    );
  }
}

/// Three dots pulsing one after another ("yazıyor...").
class _TypingDots extends StatefulWidget {
  const _TypingDots();

  @override
  State<_TypingDots> createState() => _TypingDotsState();
}

class _TypingDotsState extends State<_TypingDots> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1100))..repeat();

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _c,
      builder: (_, __) => Row(mainAxisSize: MainAxisSize.min, children: [
        for (var i = 0; i < 3; i++)
          Container(
            width: 6,
            height: 6,
            margin: const EdgeInsets.symmetric(horizontal: 1.5),
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: MagnupColors.text.withValues(alpha: 0.3 + 0.7 * (((_c.value * 3 - i) % 3) < 1 ? 1 - ((_c.value * 3 - i) % 3) : 0)),
            ),
          ),
      ]),
    );
  }
}

/// Top of the server window: where you are connected and quick actions.
class _ServerSummary extends StatelessWidget {
  const _ServerSummary({required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = session;
    final st = s.info.settings;
    final (stateText, stateColor) = switch (s.state) {
      ConnState.connected => (l10n.chvConnected, MagnupColors.online),
      ConnState.connecting => (l10n.chvConnecting, MagnupColors.warning),
      ConnState.reconnecting => (l10n.chvReconnecting, MagnupColors.warning),
      ConnState.disconnected => (l10n.commonNotConnectedShort, MagnupColors.muted),
    };
    Widget fact(IconData icon, String label, String value, {Color? color}) => Padding(
          padding: const EdgeInsetsDirectional.only(end: 28),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Icon(icon, size: 17, color: color ?? MagnupColors.muted),
            const SizedBox(width: 8),
            Flexible(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                Text(label, style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
                Text(value, style: TextStyle(fontSize: 14, fontWeight: FontWeight.w600, color: color ?? MagnupColors.text)),
              ]),
            ),
          ]),
        );
    final channels = s.buffers.values.where((b) => b.isChannel && b.joined).length;
    return Container(
      margin: const EdgeInsets.fromLTRB(12, 12, 12, 0),
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: MagnupColors.border),
      ),
      // The buttons go under the facts when they do not fit beside them (phones, large text).
      child: Wrap(alignment: WrapAlignment.spaceBetween, crossAxisAlignment: WrapCrossAlignment.center, runSpacing: 12, children: [
          Wrap(runSpacing: 12, children: [
            fact(Icons.circle, l10n.chvStatus, stateText, color: stateColor),
            if (s.isMagnup)
              // A Magnup address is a web address; its port (if any) is already in it.
              fact(s.info.magnup!.host.startsWith('http://') ? Icons.lock_open : Icons.lock_outline, l10n.whoisAddress, s.info.magnup!.host.replaceFirst(RegExp(r'^\w+://'), ''))
            else
              fact(st.tls ? Icons.lock_outline : Icons.lock_open, l10n.whoisAddress, '${st.host}:${st.port}${st.tls ? '  (TLS)' : ''}'),
            fact(Icons.alternate_email, l10n.chvNick, s.nick ?? st.nick),
            fact(Icons.tag, l10n.whoisChannels, '$channels'),
            if (s.latencyMs != null) fact(Icons.speed, 'Ping', '${s.latencyMs} ms'),
          ]),
        Row(mainAxisSize: MainAxisSize.min, children: [
        if (s.state == ConnState.connected)
          Flexible(
            child: OutlinedButton.icon(
              onPressed: () => showChannelListDialog(context, s.info.id),
              icon: const Icon(Icons.travel_explore, size: 18),
              label: Text(l10n.chanListTitle, overflow: TextOverflow.ellipsis),
            ),
          )
        else if (s.state == ConnState.disconnected)
          Flexible(
            child: FilledButton.icon(
              onPressed: () => app.connect(s.info.id),
              icon: const Icon(Icons.power_settings_new, size: 18),
              label: Text(l10n.blConnect, overflow: TextOverflow.ellipsis),
            ),
          ),
        const SizedBox(width: 8),
        IconButton(
          tooltip: l10n.srvEdit,
          onPressed: () => showServerDialog(context, existing: s.info),
          icon: Icon(Icons.edit_outlined, color: MagnupColors.muted),
        ),
        ]),
      ]),
    );
  }
}

/// Turkish only: "Deniz" → "Deniz'e", "Ece" → "Ece'ye", "Bora" → "Bora'ya" (Turkish dative
/// with an apostrophe, as for names).
String dativeOf(String name) {
  const back = 'aıouAIOU', front = 'eiöüEİÖÜ'; // i18n-ignore
  String? vowel;
  for (final ch in name.split('').reversed) {
    if (back.contains(ch) || front.contains(ch)) {
      vowel = ch;
      break;
    }
  }
  final a = vowel == null || back.contains(vowel) ? 'a' : 'e';
  final last = name.isEmpty ? '' : name[name.length - 1];
  final endsVowel = back.contains(last) || front.contains(last);
  return "$name'${endsVowel ? 'y' : ''}$a";
}
