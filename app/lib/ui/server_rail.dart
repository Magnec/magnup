// Left rail: one icon per server (Discord style) with unread/mention badges,
// "add server", saved messages, quick switch; settings at the bottom.
//
// Magnup servers and IRC networks share the list and can be dragged into any order and
// into folders (karar 0051 §C): with the mouse at once, on touch after a long press. A
// long press that does not move, a right click or the menu key opens the item's menu
// ("Yukarı taşı", "Aşağı taşı", "Klasöre ekle…"), which also serves the keyboard and,
// as custom actions, screen readers. The layout is kept on this device (AppState.railLayout).

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter/services.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import '../core/server_layout.dart';
import 'quick_switcher.dart';
import 'rail_folders.dart';
import 'saved_messages.dart';
import 'scope.dart';
import 'server_brand.dart';
import 'server_dialog.dart';
import 'settings_page.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

/// What is being dragged in the rail: a server or a folder, by id.
class RailDrag {
  const RailDrag(this.id);
  final String id;
  bool get isFolder => id.startsWith(ServerLayout.folderPrefix);
}

/// Where a drop lands relative to the item under the pointer.
enum RailZone { before, onto, after }

/// A server's badge: unread messages in windows that are not muted and whether one of them
/// mentions me (or is a private message). On Magnup servers the inbox counts too (mentions,
/// replies and private conversations the server knows are unread, maybe from windows this
/// device has not opened), so activity on a server I am not looking at is not missed.
({int unread, bool mention}) serverActivity(AppState app, AccountSession s) {
  var unread = 0;
  var mention = false;
  for (final b in s.buffers.values) {
    if (app.notifyLevel(s.info.id, b) == 'none') continue;
    // A hidden channel (4.2) only shows up here when someone mentions me in it.
    if (b.hidden && b.joined) {
      if (b.highlighted) mention = true;
      continue;
    }
    unread += b.unread;
    mention |= b.highlighted;
  }
  if (s.isMagnup && !s.authRequired && s.inboxUnread > 0) {
    if (s.inboxUnread > unread) unread = s.inboxUnread;
    mention = true;
  }
  return (unread: unread, mention: mention);
}

Duration _anim(BuildContext context, [int ms = 180]) =>
    MediaQuery.maybeOf(context)?.disableAnimations ?? false ? Duration.zero : Duration(milliseconds: ms);

class ServerRail extends StatefulWidget {
  const ServerRail({super.key});

  @override
  State<ServerRail> createState() => _ServerRailState();
}

class _ServerRailState extends State<ServerRail> {
  final _scroll = ScrollController();
  final _listKey = GlobalKey();
  final Map<String, FocusNode> _focus = {};
  RailDrag? _dragging;
  Timer? _scrollTimer;
  double _scrollSpeed = 0;

  /// On the web the browser's own menu would cover ours while the mouse is over the list.
  bool _browserMenuOff = false;

  void _browserMenu(bool off) {
    if (!kIsWeb || _browserMenuOff == off) return;
    _browserMenuOff = off;
    off ? BrowserContextMenu.disableContextMenu() : BrowserContextMenu.enableContextMenu();
  }

  @override
  void dispose() {
    _browserMenu(false);
    _scrollTimer?.cancel();
    _scroll.dispose();
    for (final n in _focus.values) {
      n.dispose();
    }
    super.dispose();
  }

  FocusNode _node(String id) => _focus.putIfAbsent(id, () => FocusNode(debugLabel: 'rail $id'));

  /// After a move from the menu or keyboard the moved item keeps the focus.
  void _refocus(String id) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _focus[id]?.requestFocus();
    });
  }

  void _dragStarted(RailDrag d) => setState(() => _dragging = d);

  void _dragEnded() {
    _scrollTimer?.cancel();
    _scrollTimer = null;
    _scrollSpeed = 0;
    if (mounted) setState(() => _dragging = null);
  }

  /// Scrolls the list while a drag is held near its top or bottom edge.
  void _pointerMove(PointerMoveEvent e) {
    if (_dragging == null) return;
    final box = _listKey.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) return;
    final y = box.globalToLocal(e.position).dy;
    const edge = 48.0;
    final h = box.size.height;
    _scrollSpeed = y < edge ? -(edge - y).clamp(0.0, edge) / 3 : (y > h - edge ? (y - (h - edge)).clamp(0.0, edge) / 3 : 0.0);
    if (_scrollSpeed == 0) {
      _scrollTimer?.cancel();
      _scrollTimer = null;
      return;
    }
    _scrollTimer ??= Timer.periodic(const Duration(milliseconds: 16), (_) {
      if (!_scroll.hasClients || _scrollSpeed == 0 || _dragging == null) return;
      final p = _scroll.position;
      _scroll.jumpTo((p.pixels + _scrollSpeed).clamp(p.minScrollExtent, p.maxScrollExtent));
    });
  }

  void _select(AppState app, AccountSession s) {
    final last = app.lastBufferOf(s.info.id);
    app.select(s.info.id, s.buffers.keys.contains(last) ? last : '');
  }

  Widget _server(AppState app, AccountSession s, {RailFolder? folder}) {
    final id = s.info.id;
    final c = serverActivity(app, s);
    final connected = s.state == ConnState.connected;
    final label = [
      s.title,
      if (!s.isMagnup) l10n.railIrcNetwork,
      if (!connected) l10n.railNotConnected,
      if (c.unread > 0) l10n.railUnread(c.unread),
      if (c.mention) l10n.railMentioned,
      if (folder != null) l10n.railInFolder(folderLabel(app, folder)),
    ].join(', ');
    final l = app.railLayout;
    return RailItem(
      key: ValueKey('rail-$id'),
      id: id,
      height: folder == null ? 62 : 56,
      focusNode: _node(id),
      tooltip: '${s.title}${connected ? '' : ' (${l10n.railNotConnected})'}',
      semanticsLabel: label,
      selected: app.selectedAccount == id,
      accepts: (d) => folder == null || !d.isFolder,
      zoneFor: (fy, d) {
        if (folder != null || d.isFolder) return fy < 0.5 ? RailZone.before : RailZone.after;
        return fy < 0.28 ? RailZone.before : (fy > 0.72 ? RailZone.after : RailZone.onto);
      },
      onDrop: (d, z) {
        if (z == RailZone.onto) {
          app.editRail((l) => l.combine(d.id, id) != null);
        } else {
          app.editRail((l) => l.move(d.id, id, after: z == RailZone.after));
        }
      },
      onTap: () => _select(app, s),
      onMenu: (at) => showRailServerMenu(context, app, s, at, onMoved: _refocus),
      onStep: (up) {
        if (app.editRail((l) => l.step(id, up: up))) _refocus(id);
      },
      actions: {
        if (l.canMove(id, up: true)) l10n.railMoveUp: () => app.editRail((l) => l.step(id, up: true)),
        if (l.canMove(id, up: false)) l10n.railMoveDown: () => app.editRail((l) => l.step(id, up: false)),
        l10n.folderAddTitle: () => showAddToFolderDialog(context, app, id),
        if (folder != null) l10n.railRemoveFromFolder: () => app.editRail((l) => l.removeFromFolder(id)),
      },
      onDragStarted: _dragStarted,
      onDragEnded: _dragEnded,
      dragActive: _dragging != null,
      feedback: ServerAvatar(session: s, active: true),
      builder: (context, st) => _ServerIcon(session: s, counts: c, selected: app.selectedAccount == id, state: st),
    );
  }

  Widget _folder(AppState app, RailFolder f) {
    final servers = [for (final id in f.servers) if (app.sessions[id] != null) app.sessions[id]!];
    var unread = 0;
    var mention = false;
    for (final s in servers) {
      final c = serverActivity(app, s);
      unread += c.unread;
      mention |= c.mention;
    }
    final name = folderLabel(app, f);
    final color = folderColor(f);
    final hasSelected = f.servers.contains(app.selectedAccount);
    final l = app.railLayout;
    final header = RailItem(
      key: ValueKey('rail-${f.id}'),
      id: f.id,
      height: f.collapsed ? 62 : 56,
      focusNode: _node(f.id),
      tooltip: f.name.isEmpty ? name : '${f.name} (${servers.length})',
      semanticsLabel: [
        l10n.railFolderLabel(name),
        l10n.railServerCount(servers.length),
        f.collapsed ? l10n.railCollapsed : l10n.railExpanded,
        if (unread > 0) l10n.railUnread(unread),
        if (mention) l10n.railMentioned,
      ].join(', '),
      semanticsHint: f.collapsed ? l10n.railTapExpand : l10n.railTapCollapse,
      expanded: !f.collapsed,
      selected: f.collapsed && hasSelected,
      accepts: (d) => true,
      zoneFor: (fy, d) {
        if (d.isFolder) return f.collapsed ? (fy < 0.5 ? RailZone.before : RailZone.after) : RailZone.before;
        if (fy < 0.28) return RailZone.before;
        return f.collapsed && fy > 0.72 ? RailZone.after : RailZone.onto;
      },
      onDrop: (d, z) {
        switch (z) {
          case RailZone.onto:
            app.editRail((l) => l.addToFolder(d.id, f.id, index: f.collapsed ? null : 0));
          case RailZone.before || RailZone.after:
            app.editRail((l) => l.move(d.id, f.id, after: z == RailZone.after));
        }
      },
      onTap: () => app.editRail((l) => l.setCollapsed(f.id, !f.collapsed)),
      onMenu: (at) => showRailFolderMenu(context, app, f, at, onMoved: _refocus),
      onStep: (up) {
        if (app.editRail((l) => l.step(f.id, up: up))) _refocus(f.id);
      },
      actions: {
        l10n.folderRenameTitle: () => showFolderDialog(context, app, f.id),
        if (l.canMove(f.id, up: true)) l10n.railMoveUp: () => app.editRail((l) => l.step(f.id, up: true)),
        if (l.canMove(f.id, up: false)) l10n.railMoveDown: () => app.editRail((l) => l.step(f.id, up: false)),
        l10n.folderDissolve: () => app.editRail((l) => l.dissolve(f.id)),
      },
      onDragStarted: _dragStarted,
      onDragEnded: _dragEnded,
      dragActive: _dragging != null,
      feedback: _FolderTile(servers: servers, color: color),
      builder: (context, st) => _FolderHeader(
        folder: f,
        servers: servers,
        color: color,
        unread: unread,
        mention: mention,
        selected: f.collapsed && hasSelected,
        state: st,
      ),
    );
    return _FolderBlock(
      key: ValueKey('block-${f.id}'),
      color: color,
      collapsed: f.collapsed,
      header: header,
      children: [for (final s in servers) _server(app, s, folder: f)],
    );
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final layout = app.railLayout;
    final shown = <String>{};
    final rows = <Widget>[];
    for (final e in layout.entries) {
      switch (e) {
        case RailServer():
          final s = app.sessions[e.id];
          if (s == null) continue;
          shown.add(e.id);
          rows.add(_server(app, s));
        case RailFolder():
          shown.addAll(e.servers);
          if (e.servers.any(app.sessions.containsKey)) rows.add(_folder(app, e));
      }
    }
    // Anything the layout does not know yet (it is synced when accounts load).
    for (final s in app.sessions.values) {
      if (!shown.contains(s.info.id)) rows.add(_server(app, s));
    }
    // Forget the focus nodes of items that are gone.
    final live = {...layout.serverIds, for (final f in layout.folders) f.id, ...app.sessions.keys};
    final gone = [for (final e in _focus.entries) if (!live.contains(e.key)) e];
    if (gone.isNotEmpty) {
      for (final e in gone) {
        _focus.remove(e.key);
      }
      // Disposed after the frame, once their Focus widgets have let go of them.
      WidgetsBinding.instance.addPostFrameCallback((_) {
        for (final e in gone) {
          e.value.dispose();
        }
      });
    }

    return Container(
      width: 72,
      color: MagnupColors.bg,
      padding: const EdgeInsets.symmetric(vertical: 12),
      child: Column(children: [
        Expanded(
          child: MouseRegion(
            onEnter: (_) => _browserMenu(true),
            onExit: (_) => _browserMenu(false),
            child: Listener(
            onPointerMove: _pointerMove,
            child: ListView(key: _listKey, controller: _scroll, padding: EdgeInsets.zero, children: [
              ...rows,
              _EndTarget(dragging: _dragging, onDrop: (d) => app.editRail((l) => l.moveToEnd(d.id))),
              _RailButton(icon: Icons.add, tooltip: l10n.railAddServer, onTap: () => showServerDialog(context), accentIcon: true),
              // Games and radio of the Magnup server in view (karar 0043).
              if (app.current case final cur? when cur.isMagnup && !cur.authRequired) ...[
                _RailButton(icon: Icons.sports_esports_outlined, tooltip: l10n.pageGames, onTap: () => app.select(cur.info.id, '~games')),
                if (cur.stations.isNotEmpty) _RailButton(icon: Icons.podcasts, tooltip: l10n.pageRadio, onTap: () => app.select(cur.info.id, '~radio')),
              ],
              if (app.showComingSoon) _RailButton(icon: Icons.group_outlined, tooltip: l10n.railFriends, onTap: () => comingSoon(context, l10n.railFriendList)),
            ]),
          ),
          ),
        ),
        _RailButton(icon: Icons.search, tooltip: l10n.railQuickSwitch, onTap: () => showQuickSwitcher(context)),
        _RailButton(
          icon: Icons.bookmark_border,
          tooltip: l10n.savedTitle,
          badge: app.saved.isEmpty ? null : '${app.saved.length}',
          onTap: () => showSavedMessages(context),
        ),
        _RailButton(
          icon: Icons.settings_outlined,
          tooltip: l10n.settingsTitle,
          onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const SettingsPage())),
        ),
      ]),
    );
  }
}

/// Visual state of a rail item, handed to its builder.
class RailItemState {
  const RailItemState({this.hover = false, this.onto = false, this.focused = false});
  final bool hover;

  /// Something is held over the middle of the item (makes or fills a folder).
  final bool onto;

  /// Focused from the keyboard: draw a ring.
  final bool focused;
}

/// Mouse drags start at once, touch drags after a long press; nesting one of each lets a
/// single item serve both.
class _RailDraggable extends Draggable<RailDrag> {
  const _RailDraggable({
    required this.touch,
    required super.child,
    required super.feedback,
    required super.data,
    super.childWhenDragging,
    super.onDragStarted,
    super.onDragEnd,
  }) : super(dragAnchorStrategy: pointerDragAnchorStrategy);

  final bool touch;

  static const _touchKinds = {PointerDeviceKind.touch, PointerDeviceKind.stylus, PointerDeviceKind.invertedStylus, PointerDeviceKind.unknown};
  static const _mouseKinds = {PointerDeviceKind.mouse, PointerDeviceKind.trackpad};

  @override
  MultiDragGestureRecognizer createRecognizer(GestureMultiDragStartCallback onStart) {
    if (touch) {
      return DelayedMultiDragGestureRecognizer(supportedDevices: _touchKinds)
        ..onStart = (Offset p) {
          final d = onStart(p);
          if (d != null) HapticFeedback.selectionClick();
          return d;
        };
    }
    return ImmediateMultiDragGestureRecognizer(supportedDevices: _mouseKinds, allowedButtonsFilter: (b) => b == kPrimaryButton)
      ..onStart = onStart;
  }
}

/// One draggable, droppable, focusable row of the rail (a server or a folder header).
class RailItem extends StatefulWidget {
  const RailItem({
    super.key,
    required this.id,
    required this.height,
    required this.builder,
    required this.feedback,
    required this.tooltip,
    required this.semanticsLabel,
    required this.accepts,
    required this.zoneFor,
    required this.onDrop,
    required this.onTap,
    required this.onMenu,
    required this.onStep,
    required this.onDragStarted,
    required this.onDragEnded,
    this.focusNode,
    this.semanticsHint,
    this.selected = false,
    this.expanded,
    this.dragActive = false,
    this.actions = const {},
  });

  final String id;
  final double height;
  final Widget Function(BuildContext context, RailItemState state) builder;
  final Widget feedback;
  final String tooltip;
  final String semanticsLabel;
  final String? semanticsHint;
  final bool selected;
  final bool? expanded;

  /// A drag is in progress somewhere in the rail: no hover effects then.
  final bool dragActive;
  final FocusNode? focusNode;
  final bool Function(RailDrag d) accepts;

  /// Zone for a drag at fraction [fy] (0 top … 1 bottom) of the item's height.
  final RailZone Function(double fy, RailDrag d) zoneFor;
  final void Function(RailDrag d, RailZone z) onDrop;
  final VoidCallback onTap;
  final void Function(Offset globalPosition) onMenu;
  final void Function(bool up) onStep;
  final void Function(RailDrag d) onDragStarted;
  final VoidCallback onDragEnded;

  /// Screen-reader actions: label → action.
  final Map<String, VoidCallback> actions;

  @override
  State<RailItem> createState() => _RailItemState();
}

class _RailItemState extends State<RailItem> {
  RailZone? _zone;
  bool _hover = false;
  bool _focused = false;
  Offset? _down;

  RailZone? _zoneAt(Offset global, RailDrag d) {
    final box = context.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) return null;
    final y = box.globalToLocal(global).dy;
    return widget.zoneFor((y / box.size.height).clamp(0.0, 1.0), d);
  }

  Offset _center() {
    final box = context.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) return Offset.zero;
    return box.localToGlobal(Offset(box.size.width - 8, box.size.height / 2));
  }

  KeyEventResult _key(FocusNode node, KeyEvent e) {
    if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
    final k = e.logicalKey;
    final kb = HardwareKeyboard.instance;
    if (kb.isAltPressed && (k == LogicalKeyboardKey.arrowUp || k == LogicalKeyboardKey.arrowDown)) {
      widget.onStep(k == LogicalKeyboardKey.arrowUp);
      return KeyEventResult.handled;
    }
    if (e is KeyRepeatEvent) return KeyEventResult.ignored;
    if (k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.numpadEnter || k == LogicalKeyboardKey.space) {
      widget.onTap();
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.contextMenu || (k == LogicalKeyboardKey.f10 && kb.isShiftPressed)) {
      widget.onMenu(_center());
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    final data = RailDrag(widget.id);
    final dur = _anim(context, 120);
    return DragTarget<RailDrag>(
      onWillAcceptWithDetails: (d) => d.data.id != widget.id && widget.accepts(d.data),
      onMove: (d) {
        if (d.data.id == widget.id || !widget.accepts(d.data)) return;
        final z = _zoneAt(d.offset, d.data);
        if (z != _zone) setState(() => _zone = z);
      },
      onLeave: (_) => setState(() => _zone = null),
      onAcceptWithDetails: (d) {
        final z = _zoneAt(d.offset, d.data) ?? _zone;
        setState(() => _zone = null);
        if (z != null) widget.onDrop(d.data, z);
      },
      builder: (context, candidates, _) {
        final zone = candidates.isEmpty ? null : _zone;
        final focusRing = _focused && FocusManager.instance.highlightMode == FocusHighlightMode.traditional;
        final st = RailItemState(hover: _hover && !widget.dragActive, onto: zone == RailZone.onto, focused: focusRing);
        final visual = SizedBox(height: widget.height, child: widget.builder(context, st));
        final ghost = Opacity(opacity: 0.3, child: SizedBox(height: widget.height, child: widget.builder(context, const RailItemState())));
        final feedback = Transform.translate(
          offset: const Offset(-24, -24),
          child: Material(
            type: MaterialType.transparency,
            child: Opacity(
              opacity: 0.92,
              child: DecoratedBox(
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(16),
                  boxShadow: const [BoxShadow(color: Colors.black54, blurRadius: 14, offset: Offset(0, 6))],
                ),
                child: SizedBox(width: 48, height: 48, child: widget.feedback),
              ),
            ),
          ),
        );
        Widget w = _RailDraggable(
          touch: false,
          data: data,
          feedback: feedback,
          childWhenDragging: ghost,
          onDragStarted: () => widget.onDragStarted(data),
          onDragEnd: (_) => widget.onDragEnded(),
          child: visual,
        );
        w = _RailDraggable(
          touch: true,
          data: data,
          feedback: feedback,
          childWhenDragging: ghost,
          onDragStarted: () => widget.onDragStarted(data),
          onDragEnd: (d) {
            widget.onDragEnded();
            // A long press that went nowhere opens the menu.
            final down = _down;
            if (!d.wasAccepted && down != null && (d.offset - down).distance < 16) widget.onMenu(down);
          },
          child: w,
        );
        w = Listener(
          onPointerDown: (e) => _down = e.position,
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: widget.onTap,
            onSecondaryTapUp: (d) => widget.onMenu(d.globalPosition),
            child: w,
          ),
        );
        w = MouseRegion(
          cursor: SystemMouseCursors.click,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: Tooltip(
            message: widget.tooltip,
            preferBelow: false,
            triggerMode: TooltipTriggerMode.manual,
            excludeFromSemantics: true,
            child: w,
          ),
        );
        // Drop line between items.
        Widget line(bool top) => PositionedDirectional(
              start: 4,
              end: 4,
              top: top ? -2 : null,
              bottom: top ? null : -2,
              child: AnimatedOpacity(
                duration: dur,
                opacity: (top ? zone == RailZone.before : zone == RailZone.after) ? 1 : 0,
                child: Container(
                  height: 4,
                  decoration: BoxDecoration(color: MagnupColors.online, borderRadius: BorderRadius.circular(2)),
                ),
              ),
            );
        return Semantics(
          container: true,
          button: true,
          selected: widget.selected,
          expanded: widget.expanded,
          label: widget.semanticsLabel,
          hint: widget.semanticsHint,
          onTap: widget.onTap,
          customSemanticsActions: {
            for (final a in widget.actions.entries) CustomSemanticsAction(label: a.key): a.value,
          },
          child: ExcludeSemantics(
            child: Focus(
              focusNode: widget.focusNode,
              onFocusChange: (f) => setState(() => _focused = f),
              onKeyEvent: _key,
              child: Stack(clipBehavior: Clip.none, fit: StackFit.passthrough, children: [w, line(true), line(false)]),
            ),
          ),
        );
      },
    );
  }
}

/// Space under the last item: dropping here moves to the end of the list (out of a folder).
class _EndTarget extends StatelessWidget {
  const _EndTarget({required this.dragging, required this.onDrop});
  final RailDrag? dragging;
  final void Function(RailDrag d) onDrop;

  @override
  Widget build(BuildContext context) {
    return DragTarget<RailDrag>(
      onAcceptWithDetails: (d) => onDrop(d.data),
      builder: (context, candidates, _) {
        final over = candidates.isNotEmpty;
        return AnimatedContainer(
          duration: _anim(context),
          height: dragging == null ? 18 : 44,
          alignment: Alignment.center,
          child: Container(
            width: over ? 52 : 32,
            height: over ? 4 : 2,
            decoration: BoxDecoration(
              color: over ? MagnupColors.online : MagnupColors.border,
              borderRadius: BorderRadius.circular(2),
            ),
          ),
        );
      },
    );
  }
}

/// A server's round icon (brand icon or initials).
class ServerAvatar extends StatelessWidget {
  const ServerAvatar({super.key, required this.session, this.size = 48, this.active = false, this.selected = false});
  final AccountSession session;
  final double size;

  /// Hovered or selected: squarer corners, brand colour.
  final bool active;
  final bool selected;

  static String initialsOf(String name) {
    final letters = name.replaceAll(RegExp(r'[^A-Za-z0-9ÇĞİÖŞÜçğıöşü]'), ' ') // i18n-ignore
        .trim().split(RegExp(r'\s+'));
    return letters.isEmpty || letters.first.isEmpty
        ? '?'
        : (letters.length > 1 ? '${letters[0][0]}${letters[1][0]}' : letters[0].substring(0, letters[0].length.clamp(1, 2)))
            .toUpperCase();
  }

  @override
  Widget build(BuildContext context) {
    final s = session;
    final name = s.title;
    final initials = initialsOf(name);
    final color = MagnupColors.nick(name);
    final connected = s.state == ConnState.connected;
    final small = size < 30;
    final fontSize = small ? size * 0.42 : 15.0;
    final text = Text(
      small ? initials.substring(0, 1) : initials,
      style: TextStyle(
        fontWeight: FontWeight.w800,
        fontSize: fontSize,
        height: 1,
        color: active ? MagnupColors.onAccent : (connected ? color : MagnupColors.muted),
      ),
    );
    return AnimatedContainer(
      duration: _anim(context),
      width: size,
      height: size,
      alignment: Alignment.center,
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(
        color: active ? (s.brandColor ?? MagnupColors.accent) : MagnupColors.panel2,
        borderRadius: BorderRadius.circular(active ? size / 3 : size / 2),
        border: small ? null : Border.all(color: selected ? (s.brandColor ?? MagnupColors.accent) : MagnupColors.border),
      ),
      child: s.brandIcon != null
          ? Opacity(
              opacity: connected ? 1 : 0.55,
              child: Image.network(s.brandIcon!, width: size, height: size, fit: BoxFit.cover, filterQuality: FilterQuality.medium,
                  errorBuilder: (_, __, ___) => text),
            )
          : text,
    );
  }
}

Widget _pill(BuildContext context, {required bool selected, required bool hover, required bool unread}) => PositionedDirectional(
      start: 0,
      child: AnimatedContainer(
        duration: _anim(context),
        width: 4,
        height: selected ? 36 : (hover ? 18 : (unread ? 8 : 0)),
        decoration: BoxDecoration(
          color: MagnupColors.text,
          borderRadius: const BorderRadius.horizontal(right: Radius.circular(4)),
        ),
      ),
    );

Widget _badge(int unread, bool mention, {double right = 8, double bottom = 6}) => PositionedDirectional(
      end: right,
      bottom: bottom,
      child: Container(
        constraints: const BoxConstraints(minWidth: 18),
        height: 18,
        padding: const EdgeInsets.symmetric(horizontal: 5),
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: mention ? MagnupColors.danger : MagnupColors.muted,
          borderRadius: BorderRadius.circular(9),
          border: Border.all(color: MagnupColors.bg, width: 2),
        ),
        child: Text(
          mention && unread == 0 ? '@' : (unread > 99 ? '99+' : '$unread'),
          style: const TextStyle(fontSize: 10, fontWeight: FontWeight.w800, color: Colors.white),
        ),
      ),
    );

/// Ring around an item: something is held over it, or it has the keyboard focus.
BoxDecoration? _ring(RailItemState st, double radius) {
  if (!st.onto && !st.focused) return null;
  return BoxDecoration(
    borderRadius: BorderRadius.circular(radius),
    border: Border.all(color: st.onto ? MagnupColors.online : MagnupColors.text, width: st.onto ? 3 : 2),
  );
}

class _ServerIcon extends StatelessWidget {
  const _ServerIcon({required this.session, required this.counts, required this.selected, required this.state});
  final AccountSession session;
  final ({int unread, bool mention}) counts;
  final bool selected;
  final RailItemState state;

  @override
  Widget build(BuildContext context) {
    final s = session;
    final connected = s.state == ConnState.connected;
    final hover = state.hover || state.onto;
    final ring = _ring(state, 19);
    return Stack(alignment: Alignment.center, children: [
      // Selection / unread pill on the left edge.
      _pill(context, selected: selected, hover: state.hover, unread: counts.unread > 0),
      ServerAvatar(session: s, active: selected || hover, selected: selected),
      if (ring != null) IgnorePointer(child: Container(width: 56, height: 56, decoration: ring)),
      if (counts.mention || counts.unread > 0) _badge(counts.unread, counts.mention),
      if (!connected)
        PositionedDirectional(
          end: 10,
          top: 6,
          child: Container(
            width: 10,
            height: 10,
            decoration: BoxDecoration(
              color: s.state == ConnState.connecting ? MagnupColors.warning : MagnupColors.muted,
              shape: BoxShape.circle,
              border: Border.all(color: MagnupColors.bg, width: 2),
            ),
          ),
        ),
    ]);
  }
}

/// Collapsed folder: a tinted tile with up to four of its servers.
class _FolderTile extends StatelessWidget {
  const _FolderTile({required this.servers, required this.color, this.hover = false});
  final List<AccountSession> servers;
  final Color color;
  final bool hover;

  @override
  Widget build(BuildContext context) {
    final shown = servers.take(4).toList();
    return AnimatedContainer(
      duration: _anim(context),
      width: 48,
      height: 48,
      padding: const EdgeInsets.all(5),
      decoration: BoxDecoration(
        color: Color.alphaBlend(color.withValues(alpha: hover ? 0.45 : 0.3), MagnupColors.bg),
        borderRadius: BorderRadius.circular(16),
      ),
      child: Wrap(
        spacing: 2,
        runSpacing: 2,
        children: [for (final s in shown) ServerAvatar(session: s, size: 17)],
      ),
    );
  }
}

class _FolderHeader extends StatelessWidget {
  const _FolderHeader({
    required this.folder,
    required this.servers,
    required this.color,
    required this.unread,
    required this.mention,
    required this.selected,
    required this.state,
  });
  final RailFolder folder;
  final List<AccountSession> servers;
  final Color color;
  final int unread;
  final bool mention;
  final bool selected;
  final RailItemState state;

  @override
  Widget build(BuildContext context) {
    final hover = state.hover || state.onto;
    final ring = _ring(state, 19);
    return Stack(alignment: Alignment.center, children: [
      if (folder.collapsed) _pill(context, selected: selected, hover: state.hover, unread: unread > 0),
      if (folder.collapsed)
        _FolderTile(servers: servers, color: color, hover: hover)
      else
        AnimatedContainer(
          duration: _anim(context),
          width: 48,
          height: 44,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: hover ? color.withValues(alpha: 0.18) : Colors.transparent,
            borderRadius: BorderRadius.circular(14),
          ),
          child: Icon(Icons.folder_rounded, color: color, size: 28),
        ),
      if (ring != null) IgnorePointer(child: Container(width: 56, height: folder.collapsed ? 56 : 50, decoration: ring)),
      if (folder.collapsed && (mention || unread > 0)) _badge(unread, mention),
    ]);
  }
}

/// A folder in the rail: its header and, when open, its servers on a tinted background
/// with a bar in the folder's colour.
class _FolderBlock extends StatelessWidget {
  const _FolderBlock({super.key, required this.color, required this.collapsed, required this.header, required this.children});
  final Color color;
  final bool collapsed;
  final Widget header;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final dur = _anim(context, 200);
    return Padding(
      padding: EdgeInsets.symmetric(vertical: collapsed ? 0 : 3),
      child: Stack(fit: StackFit.passthrough, children: [
        Positioned.fill(
          left: 7,
          right: 7,
          child: AnimatedOpacity(
            duration: dur,
            opacity: collapsed ? 0 : 1,
            child: Container(
              decoration: BoxDecoration(
                color: Color.alphaBlend(color.withValues(alpha: 0.13), MagnupColors.bg),
                borderRadius: BorderRadius.circular(18),
              ),
              alignment: AlignmentDirectional.centerStart,
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 14),
                child: Container(width: 3, decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(2))),
              ),
            ),
          ),
        ),
        AnimatedSize(
          duration: dur,
          curve: Curves.easeOutCubic,
          alignment: Alignment.topCenter,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            header,
            if (!collapsed) ...children,
          ]),
        ),
      ]),
    );
  }
}

class _RailButton extends StatelessWidget {
  const _RailButton({required this.icon, required this.tooltip, this.onTap, this.accentIcon = false, this.badge});

  final IconData icon;
  final String tooltip;
  final VoidCallback? onTap;
  final bool accentIcon;
  final String? badge;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: Center(
        child: Tooltip(
          message: tooltip,
          preferBelow: false,
          child: Stack(clipBehavior: Clip.none, children: [
            Material(
              color: MagnupColors.panel2,
              borderRadius: BorderRadius.circular(24),
              child: InkWell(
                borderRadius: BorderRadius.circular(24),
                onTap: onTap,
                hoverColor: MagnupColors.accent.withValues(alpha: 0.18),
                child: SizedBox(
                  width: 48,
                  height: 48,
                  child: Icon(icon, color: accentIcon ? MagnupColors.online : MagnupColors.muted, size: 23),
                ),
              ),
            ),
            if (badge != null)
              PositionedDirectional(
                end: -2,
                top: -2,
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                  decoration: BoxDecoration(
                    color: MagnupColors.accent,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: MagnupColors.bg, width: 2),
                  ),
                  child: Text(badge!, style: TextStyle(fontSize: 10, fontWeight: FontWeight.w800, color: MagnupColors.onAccent)),
                ),
              ),
          ]),
        ),
      ),
    );
  }
}
