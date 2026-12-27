// Magnup channels in the sidebar (karar 0039): channels without a category first, then
// each category, every list in the server's order. People who may arrange channels drag
// them around and manage categories from their menus.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'buffer_list.dart' show ChannelTile;
import 'channel_list_dialog.dart';
import 'e2ee_ui.dart' show canEnableChannelE2ee, showChannelE2eeEnable;
import 'media_tab.dart';
import 'magnup_people.dart' show PermissionOverrides, showMagnupChannelSettings;
import 'scope.dart';
import 'purge_ui.dart';
import 'theme.dart';
import 'voice_ui.dart';
import 'write_picker.dart';
import '../l10n/l10n.dart';
import 'guest_ui.dart';

final Set<String> _collapsed = {};

/// Servers whose "Hidden channels" section is open (closed by default).
final Set<String> _hiddenOpen = {};

List<Widget> magnupChannelSections(BuildContext context, AccountSession s, bool Function(String) isSel, void Function(String) open) {
  final app = AppScope.of(context);
  final arrange = s.can(P.manageChannel);
  final channels = s.buffers.values.where((b) => b.isChannel).toList()
    ..sort((a, b) {
      final p = a.position.compareTo(b.position);
      return p != 0 ? p : a.name.toLowerCase().compareTo(b.name.toLowerCase());
    });
  final known = {for (final c in s.categories) c.id};
  // Hidden channels (4.2) stay out of their category, unless open on screen.
  final hidden = channels.where((b) => b.hidden && b.joined).toList();
  List<Buffer> inCat(int? id) => channels
      .where((b) => !(b.hidden && b.joined) || isSel(b.name))
      .where((b) => id == null ? (b.category == null || !known.contains(b.category)) : b.category == id)
      .toList();

  Widget tile(Buffer b, int? cat, List<Buffer> siblings) {
    final plain = b.voiceRoom
        ? VoiceRoomTile(session: s, buffer: b, selected: isSel(b.name), onOpen: () => open(b.name))
        : Builder(
            builder: (tctx) => ChannelTile(
              buffer: b,
              selected: isSel(b.name),
              onTap: () => open(b.name),
              onClose: () => app.closeBuffer(s.info.id, b.name),
              onMenu: () {
                final box = tctx.findRenderObject() as RenderBox;
                _channelMenu(context, s, b, box.localToGlobal(box.size.center(Offset.zero)));
              },
            ),
          );
    // Right click: the channel's settings (rename, category, delete — karar 0041).
    // Screen readers reach the same menu through the tile's long press action.
    final child = GestureDetector(
      behavior: HitTestBehavior.translucent,
      excludeFromSemantics: true,
      onSecondaryTapUp: (d) => _channelMenu(context, s, b, d.globalPosition),
      // Phones have no right click: a long press opens the same menu (people who arrange
      // channels drag them with it instead).
      onLongPressStart: arrange ? null : (d) => _channelMenu(context, s, b, d.globalPosition),
      child: plain,
    );
    if (!arrange) return child;
    // Drop a channel on another to put it just above.
    return DragTarget<String>(
      onWillAcceptWithDetails: (d) => d.data != b.name,
      onAcceptWithDetails: (d) => _move(context, s, d.data, cat, before: b.name),
      builder: (ctx, cand, _) => Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        if (cand.isNotEmpty) Container(height: 2, margin: const EdgeInsets.symmetric(horizontal: 12), color: MagnupColors.accent),
        LongPressDraggable<String>(
          data: b.name,
          delay: const Duration(milliseconds: 250),
          feedback: Material(
            color: Colors.transparent,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
              decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(8), boxShadow: const [BoxShadow(blurRadius: 12, color: Colors.black38)]),
              child: Text(b.name, style: TextStyle(color: MagnupColors.text, fontWeight: FontWeight.w600)),
            ),
          ),
          childWhenDragging: Opacity(opacity: 0.35, child: child),
          child: child,
        ),
      ]),
    );
  }

  final out = <Widget>[
    _Header(
      title: l10n.sideChannels,
      onAdd: s.state == ConnState.connected && !s.authRequired ? () => showCreateChannelDialog(context, s) : null,
      onNewCategory: arrange ? () => _categoryDialog(context, s) : null,
      onDrop: arrange ? (name) => _move(context, s, name, null) : null,
      // The channel list is always one click away (4.2).
      onBrowse: s.state == ConnState.connected && !s.authRequired ? () => showChannelListDialog(context, s.info.id) : null,
    ),
  ];
  final loose = inCat(null);
  if (loose.isEmpty && s.categories.isEmpty) {
    out.add(Padding(
      padding: const EdgeInsetsDirectional.fromSTEB(20, 2, 16, 8),
      child: Text(l10n.sideNoChannels, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
    ));
  }
  for (final b in loose) {
    out.add(tile(b, null, loose));
  }
  for (final c in s.categories) {
    final list = inCat(c.id);
    // Empty categories only matter to those who arrange channels.
    if (list.isEmpty && !arrange) continue;
    final key = '${s.info.id}/${c.id}';
    final folded = _collapsed.contains(key);
    final unread = list.any((b) => b.unread > 0);
    out.add(_Header(
      title: upperCase(c.name),
      folded: folded,
      dot: folded && unread,
      onToggle: () {
        folded ? _collapsed.remove(key) : _collapsed.add(key);
        app.changed();
      },
      onAdd: s.state == ConnState.connected && s.can(P.createChannels) ? () => showCreateChannelDialog(context, s, category: c.id) : null,
      onMenu: arrange ? (pos) => _categoryMenu(context, s, c, pos) : null,
      onDrop: arrange ? (name) => _move(context, s, name, c.id) : null,
    ));
    if (!folded) {
      for (final b in list) {
        out.add(tile(b, c.id, list));
      }
    } else {
      // A folded category still shows the open window.
      for (final b in list.where((b) => isSel(b.name))) {
        out.add(tile(b, c.id, list));
      }
    }
  }
  if (hidden.isNotEmpty) {
    final key = s.info.id;
    final open = _hiddenOpen.contains(key);
    out.add(_Header(
      title: upperCase(l10n.sideHiddenChannels(hidden.length)),
      folded: !open,
      onToggle: () {
        open ? _hiddenOpen.remove(key) : _hiddenOpen.add(key);
        app.changed();
      },
    ));
    if (open) {
      for (final b in hidden) {
        out.add(Opacity(opacity: 0.7, child: tile(b, b.category, hidden)));
      }
    }
  }
  return out;
}

Future<void> _channelMenu(BuildContext context, AccountSession s, Buffer b, Offset pos) async {
  final app = AppScope.of(context);
  final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
  final choice = await showMenu<String>(
    context: context,
    color: MagnupColors.panel2,
    position: RelativeRect.fromRect(pos & const Size(1, 1), Offset.zero & overlay.size),
    items: [
      PopupMenuItem(value: 'settings', child: Text(s.can(P.manageChannel) ? l10n.sideChannelSettings : l10n.sideChannelInfo)),
      if (b.joined && app.canHideChannels(s)) PopupMenuItem(value: 'hide', child: Text(b.hidden ? l10n.sideUnhideChannel : l10n.sideHideChannel)),
      if (b.joined) PopupMenuItem(value: 'mute', child: Text(app.notifyLevel(s.info.id, b) == 'none' ? l10n.sideUnmuteChannel : l10n.sideMuteChannel)),
      if (b.joined && !b.voiceRoom && app.hasMediaTab(s)) PopupMenuItem(value: 'media', child: Text(l10n.mediaTitle)),
      if (canCallGuest(s, b)) PopupMenuItem(value: 'guest', child: Text(l10n.guestCall)),
      if (canEnableChannelE2ee(s, b)) PopupMenuItem(value: 'e2ee_on', child: Text(l10n.e2eeChTurnOn)),
      if (canPurge(s, b)) PopupMenuItem(value: 'purge', child: Text(l10n.sidePurge, style: TextStyle(color: MagnupColors.danger))),
      if (b.joined && !b.voiceRoom) PopupMenuItem(value: 'leave', child: Text(l10n.cmdLeaveDesc)),
    ],
  );
  if (choice == null || !context.mounted) return;
  switch (choice) {
    case 'settings':
      await showMagnupChannelSettings(context, s.info.id, b.name);
    case 'hide':
      final err = await app.setChannelHidden(s.info.id, b.name, !b.hidden);
      if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
    case 'mute':
      app.setNotifyLevel(s.info.id, b.name, app.notifyLevel(s.info.id, b) == 'none' ? 'mentions' : 'none');
    case 'guest':
      await showCallGuest(context, s, channel: b.name);
    case 'media':
      await showMediaTab(context, s.info.id, b.name);
    case 'purge':
      await showPurgeDialog(context, s, b);
    case 'e2ee_on':
      await showChannelE2eeEnable(context, s, b);
    case 'leave':
      app.closeBuffer(s.info.id, b.name);
  }
}

/// Puts `name` into category `cat`, above `before` or at the end.
Future<void> _move(BuildContext context, AccountSession s, String name, int? cat, {String? before}) async {
  final app = AppScope.of(context);
  final known = {for (final c in s.categories) c.id};
  final list = s.buffers.values
      .where((b) => b.isChannel && b.name.toLowerCase() != name.toLowerCase())
      .where((b) => cat == null ? (b.category == null || !known.contains(b.category)) : b.category == cat)
      .toList()
    ..sort((a, b) => a.position.compareTo(b.position));
  final names = [for (final b in list) b.name];
  final at = before == null ? -1 : names.indexWhere((n) => n.toLowerCase() == before.toLowerCase());
  names.insert(at < 0 ? names.length : at, s.find(name)?.name ?? name);
  final err = await app.arrangeChannels(s.info.id, cat, names);
  if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
}

class _Header extends StatelessWidget {
  const _Header({required this.title, this.folded = false, this.dot = false, this.onToggle, this.onAdd, this.onNewCategory, this.onMenu, this.onDrop, this.onBrowse});

  final String title;
  final bool folded;
  final bool dot;
  final VoidCallback? onToggle;
  final VoidCallback? onAdd;
  final VoidCallback? onNewCategory;
  final void Function(Offset)? onMenu;
  final void Function(String)? onDrop;
  final VoidCallback? onBrowse;

  @override
  Widget build(BuildContext context) {
    Widget row(bool hover) => Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(14, 12, 6, 2),
          child: Container(
            decoration: hover ? BoxDecoration(color: MagnupColors.accent.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(6)) : null,
            child: Row(children: [
              Icon(folded ? Icons.chevron_right : Icons.expand_more, size: 16, color: MagnupColors.muted),
              const SizedBox(width: 4),
              Expanded(
                child: Text(title,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600, color: dot ? MagnupColors.text : MagnupColors.muted, letterSpacing: 0.4)),
              ),
              if (onBrowse != null)
                IconButton(
                  tooltip: l10n.sideBrowseChannels,
                  iconSize: 18,
                  visualDensity: VisualDensity.compact,
                  icon: Icon(Icons.travel_explore, color: MagnupColors.muted),
                  onPressed: onBrowse,
                ),
              if (onNewCategory != null)
                IconButton(
                  tooltip: l10n.sideNewCategory,
                  iconSize: 18,
                  visualDensity: VisualDensity.compact,
                  icon: Icon(Icons.create_new_folder_outlined, color: MagnupColors.muted),
                  onPressed: onNewCategory,
                ),
              if (onAdd != null)
                IconButton(
                  tooltip: l10n.sideCreateJoin,
                  iconSize: 18,
                  visualDensity: VisualDensity.compact,
                  icon: Icon(Icons.add, color: MagnupColors.muted),
                  onPressed: onAdd,
                ),
            ]),
          ),
        );
    Widget content(bool hover) => GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: onToggle,
          onSecondaryTapUp: onMenu == null ? null : (d) => onMenu!(d.globalPosition),
          onLongPressStart: onMenu == null ? null : (d) => onMenu!(d.globalPosition),
          child: row(hover),
        );
    if (onDrop == null) return content(false);
    return DragTarget<String>(
      onAcceptWithDetails: (d) => onDrop!(d.data),
      builder: (ctx, cand, _) => content(cand.isNotEmpty),
    );
  }
}

Future<void> _categoryMenu(BuildContext context, AccountSession s, MCategory c, Offset pos) async {
  final app = AppScope.of(context);
  final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
  final choice = await showMenu<String>(
    context: context,
    color: MagnupColors.panel2,
    position: RelativeRect.fromRect(pos & const Size(1, 1), Offset.zero & overlay.size),
    items: [
      PopupMenuItem(value: 'rename', child: Text(l10n.sideRename)),
      PopupMenuItem(value: 'perms', child: Text(l10n.sidePerms)),
      PopupMenuItem(value: 'up', child: Text(l10n.railMoveUp)),
      PopupMenuItem(value: 'down', child: Text(l10n.railMoveDown)),
      PopupMenuItem(value: 'delete', child: Text(l10n.sideDeleteCategory)),
    ],
  );
  if (choice == null || !context.mounted) return;
  MagnupReply? r;
  switch (choice) {
    case 'rename':
      await _categoryDialog(context, s, edit: c);
    case 'perms':
      await showDialog<void>(
        context: context,
        builder: (ctx) => Dialog(
          backgroundColor: MagnupColors.panel,
          child: SizedBox(
            width: 780,
            height: 600,
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(24, 16, 12, 8),
                child: Row(children: [
                  Expanded(child: Text(l10n.sideCategoryPerms(c.name), style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w700))),
                  IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.pop(ctx), icon: const Icon(Icons.close)),
                ]),
              ),
              Divider(height: 1, color: MagnupColors.border),
              Expanded(child: PermissionOverrides(accountId: s.info.id, scope: 'category', category: c.id)),
            ]),
          ),
        ),
      );
    case 'up' || 'down':
      final ids = [for (final x in s.categories) x.id];
      final i = ids.indexOf(c.id);
      final j = choice == 'up' ? i - 1 : i + 1;
      if (j < 0 || j >= ids.length) return;
      ids[i] = ids[j];
      ids[j] = c.id;
      r = await app.mreq(s.info.id, 'channel.reorder', {'categories': ids});
    case 'delete':
      final ok = await showDialog<bool>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Text(l10n.sideDeleteCatQ(c.name)),
          scrollable: true,
          content: Text(l10n.sideDeleteCategoryBody),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
            FilledButton(style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger), onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonDelete)),
          ],
        ),
      );
      if (ok == true) r = await app.mreq(s.info.id, 'category.delete', {'id': c.id});
  }
  if (r != null && !r.ok && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.message)));
}

Future<void> _categoryDialog(BuildContext context, AccountSession s, {MCategory? edit}) async {
  final app = AppScope.of(context);
  final c = TextEditingController(text: edit?.name ?? '');
  final name = await showDialog<String>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(edit == null ? l10n.sideNewCategory : l10n.sideCategoryName),
      content: TextField(
        controller: c,
        autofocus: true,
        maxLength: 40,
        decoration: InputDecoration(hintText: l10n.sideCategoryHint),
        onSubmitted: (v) => Navigator.pop(ctx, v),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
        FilledButton(onPressed: () => Navigator.pop(ctx, c.text), child: Text(edit == null ? l10n.certCreate : l10n.commonSave)),
      ],
    ),
  );
  c.dispose();
  final n = (name ?? '').trim();
  if (n.isEmpty) return;
  final r = edit == null ? await app.mreq(s.info.id, 'category.create', {'name': n}) : await app.mreq(s.info.id, 'category.update', {'id': edit.id, 'name': n});
  if (!r.ok && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.message)));
}

/// Create a channel (any kind, optionally private and in a category) or join one by name.
Future<void> showCreateChannelDialog(BuildContext context, AccountSession s, {int? category, String kind = 'text'}) async {
  final app = AppScope.of(context);
  final name = TextEditingController(text: '#');
  var k = kind;
  var private = false;
  var addEveryone = true;
  var write = 'everyone';
  var writeRoles = <int>[];
  var pttTtl = 300;
  int? cat = category;
  final canCreate = s.can(P.createChannels);
  final canPlace = s.can(P.manageChannel);
  final go = await showDialog<bool>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) {
        Widget kindTile(String value, IconData icon, String title, String sub) => RadioListTile<String>(
              value: value,
              groupValue: k,
              dense: true,
              onChanged: canCreate ? (v) => set(() => k = v ?? 'text') : null,
              secondary: Icon(icon, color: MagnupColors.muted),
              title: Text(title),
              subtitle: Text(sub, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
            );
        return AlertDialog(
          title: Text(l10n.sideCreateJoin),
          scrollable: true,
          content: SizedBox(
            width: 440,
            child: SingleChildScrollView(
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
                TextField(
                  controller: name,
                  autofocus: true,
                  decoration: InputDecoration(labelText: l10n.cmdJoinChannel, hintText: l10n.sideChannelHint),
                  onSubmitted: (_) => Navigator.pop(ctx, true),
                ),
                const SizedBox(height: 6),
                Text(
                  canCreate ? l10n.sideCreateHelp : l10n.sideJoinOnlyHelp,
                  style: TextStyle(color: MagnupColors.muted, fontSize: 12.5),
                ),
                if (canCreate) ...[
                  const SizedBox(height: 10),
                  kindTile('text', Icons.tag, l10n.kindText, l10n.kindTextSub),
                  kindTile('voice', Icons.volume_up_rounded, l10n.kindVoice, l10n.kindVoiceSub),
                  kindTile('forum', Icons.forum_outlined, l10n.kindForum, l10n.kindForumSub),
                  kindTile('stage', Icons.podcasts_rounded, l10n.kindStage, l10n.kindStageSub),
                  kindTile('ptt', Icons.cell_tower_rounded, l10n.kindPtt, l10n.kindPttSub),
                  if (k == 'ptt')
                    Padding(
                      padding: const EdgeInsetsDirectional.fromSTEB(16, 4, 0, 8),
                      child: DropdownButtonFormField<int>(
                        initialValue: pttTtl,
                        decoration: InputDecoration(
                          labelText: l10n.pttKeepHow,
                          helperText: l10n.pttKeepHelp,
                          helperMaxLines: 2,
                        ),
                        items: [for (final t in const [300, 3600, 21600, 86400, 259200, 604800, 0]) DropdownMenuItem(value: t, child: Text(t == 0 ? l10n.pttForever : t == 300 ? l10n.pttFiveMinReal : pttTtlLabel(t)))],
                        onChanged: (v) => set(() => pttTtl = v ?? 300),
                      ),
                    ),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    value: private,
                    onChanged: (v) => set(() => private = v),
                    title: Text(l10n.sideSecret),
                    subtitle: Text(l10n.sideSecretSub, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                  ),
                  // Since 4.2 every public channel is in everyone's list anyway.
                  if (!private && !((s.serverInfo?['features'] as List?)?.contains('public_channels') ?? false))
                    SwitchListTile(
                      contentPadding: EdgeInsets.zero,
                      value: addEveryone,
                      onChanged: (v) => set(() => addEveryone = v),
                      title: Text(l10n.sideAddEveryone),
                      subtitle: Text(
                          addEveryone
                              ? l10n.sideAddEveryoneOn
                              : l10n.sideAddEveryoneOff,
                          style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                    ),
                  if (k == 'text' || k == 'forum') ...[
                    const SizedBox(height: 8),
                    Text(l10n.writeWho, style: const TextStyle(fontWeight: FontWeight.w600)),
                    const SizedBox(height: 8),
                    WritePicker(session: s, mode: write, roles: writeRoles, onChanged: (m, r) => set(() {
                          write = m;
                          writeRoles = r;
                        })),
                    const SizedBox(height: 4),
                  ],
                  if (canPlace && s.categories.isNotEmpty)
                    DropdownButtonFormField<int?>(
                      initialValue: cat,
                      decoration: InputDecoration(labelText: l10n.sideCategory),
                      items: [
                        DropdownMenuItem<int?>(value: null, child: Text(l10n.sideUncategorized)),
                        for (final c in s.categories) DropdownMenuItem<int?>(value: c.id, child: Text(c.name)),
                      ],
                      onChanged: (v) => set(() => cat = v),
                    ),
                ],
              ]),
            ),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
            FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.sideContinue)),
          ],
        );
      },
    ),
  );
  var n = name.text.trim().replaceAll(' ', '-');
  name.dispose();
  if (go != true || n.isEmpty || n == '#') return;
  if (!n.startsWith('#')) n = '#$n';
  final writable = k == 'text' || k == 'forum';
  final err = await app.createChannel(s.info.id, n,
      kind: k,
      private: private,
      category: canPlace ? cat : null,
      addEveryone: canCreate && !private && addEveryone,
      write: canCreate && writable && !(write == 'roles' && writeRoles.isEmpty) ? write : 'everyone',
      writeRoles: writeRoles,
      pttTtl: k == 'ptt' ? pttTtl : null);
  if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
}
