// Server rail folders (karar 0051 §C): the colours a folder can take, the "Klasörü adlandır"
// dialog, "Klasöre ekle…" and the right-click / long-press menus of servers and folders.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import '../core/server_layout.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

/// The colours a folder can take, with their names for screen readers. A folder without a
/// colour uses the theme's accent.
List<(int, String)> get folderColors => <(int, String)>[
  (0xFF5865F2, l10n.colorBlue),
  (0xFF3BA55C, l10n.colorGreen),
  (0xFFFAA61A, l10n.colorYellow),
  (0xFFF57731, l10n.colorOrange),
  (0xFFED4245, l10n.colorRed),
  (0xFFEB459E, l10n.colorPink),
  (0xFF9B59B6, l10n.colorPurple),
  (0xFF1ABC9C, l10n.colorTeal),
  (0xFF95A5A6, l10n.colorGray),
  (0xFFB0703C, l10n.colorBrown),
];

Color folderColor(RailFolder f) => f.color == null ? MagnupColors.accent : Color(f.color!);

/// The name shown for a folder: its own, or the names of its first servers.
String folderLabel(AppState app, RailFolder f) {
  if (f.name.isNotEmpty) return f.name;
  final names = [for (final id in f.servers) app.sessions[id]?.title ?? '?'];
  if (names.length <= 3) return names.join(', ');
  return l10n.folderMoreServers(names.take(3).join(', '), names.length - 3);
}

PopupMenuItem<String> _item(String value, IconData icon, String label, {bool enabled = true, bool danger = false}) {
  return PopupMenuItem(
    value: value,
    enabled: enabled,
    height: 42,
    child: Row(children: [
      Icon(icon, size: 18, color: !enabled ? MagnupColors.border : (danger ? MagnupColors.danger : MagnupColors.muted)),
      const SizedBox(width: 12),
      Flexible(child: Text(label, style: TextStyle(color: !enabled ? MagnupColors.muted : (danger ? MagnupColors.danger : null)))),
    ]),
  );
}

RelativeRect _at(BuildContext context, Offset global) {
  final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
  final p = overlay.globalToLocal(global);
  return RelativeRect.fromLTRB(p.dx, p.dy, overlay.size.width - p.dx, overlay.size.height - p.dy);
}

/// Menu of a server in the rail. [onMoved] gets the id that should keep the focus.
Future<void> showRailServerMenu(BuildContext context, AppState app, AccountSession s, Offset at,
    {void Function(String id)? onMoved}) async {
  final l = app.railLayout;
  final id = s.info.id;
  final inFolder = l.folderOf(id);
  final v = await showMenu<String>(
    context: context,
    position: _at(context, at),
    color: MagnupColors.panel,
    items: [
      PopupMenuItem<String>(
        enabled: false,
        height: 34,
        child: Text(s.title, overflow: TextOverflow.ellipsis, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
      ),
      _item('up', Icons.arrow_upward_rounded, l10n.railMoveUp, enabled: l.canMove(id, up: true)),
      _item('down', Icons.arrow_downward_rounded, l10n.railMoveDown, enabled: l.canMove(id, up: false)),
      _item('folder', Icons.create_new_folder_outlined, l10n.railAddToFolder),
      if (inFolder != null) _item('out', Icons.drive_file_move_rtl_outlined, l10n.railRemoveFromFolder),
    ],
  );
  if (!context.mounted || v == null) return;
  switch (v) {
    case 'up' || 'down':
      if (app.editRail((l) => l.step(id, up: v == 'up'))) onMoved?.call(id);
    case 'out':
      if (app.editRail((l) => l.removeFromFolder(id))) onMoved?.call(id);
    case 'folder':
      await showAddToFolderDialog(context, app, id);
      onMoved?.call(id);
  }
}

/// Menu of a folder in the rail.
Future<void> showRailFolderMenu(BuildContext context, AppState app, RailFolder f, Offset at,
    {void Function(String id)? onMoved}) async {
  final l = app.railLayout;
  final v = await showMenu<String>(
    context: context,
    position: _at(context, at),
    color: MagnupColors.panel,
    items: [
      PopupMenuItem<String>(
        enabled: false,
        height: 34,
        child: Text(folderLabel(app, f), overflow: TextOverflow.ellipsis, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
      ),
      _item('toggle', f.collapsed ? Icons.unfold_more_rounded : Icons.unfold_less_rounded, f.collapsed ? l10n.folderExpand : l10n.folderCollapse),
      _item('rename', Icons.edit_outlined, l10n.folderRename),
      _item('up', Icons.arrow_upward_rounded, l10n.railMoveUp, enabled: l.canMove(f.id, up: true)),
      _item('down', Icons.arrow_downward_rounded, l10n.railMoveDown, enabled: l.canMove(f.id, up: false)),
      const PopupMenuDivider(),
      _item('dissolve', Icons.folder_off_outlined, l10n.folderDissolve, danger: true),
    ],
  );
  if (!context.mounted || v == null) return;
  switch (v) {
    case 'toggle':
      app.editRail((l) => l.setCollapsed(f.id, !f.collapsed));
    case 'rename':
      await showFolderDialog(context, app, f.id);
    case 'up' || 'down':
      if (app.editRail((l) => l.step(f.id, up: v == 'up'))) onMoved?.call(f.id);
    case 'dissolve':
      final first = f.servers.first;
      if (app.editRail((l) => l.dissolve(f.id))) onMoved?.call(first);
  }
}

/// "Klasöre ekle…": an existing folder or a new one.
Future<void> showAddToFolderDialog(BuildContext context, AppState app, String serverId) async {
  final l = app.railLayout;
  final current = l.folderOf(serverId);
  final folders = l.folders.where((f) => f != current).toList();
  final v = await showDialog<String>(
    context: context,
    builder: (ctx) => SimpleDialog(
      backgroundColor: MagnupColors.panel,
      title: Text(l10n.folderAddTitle),
      children: [
        for (final f in folders)
          SimpleDialogOption(
            onPressed: () => Navigator.pop(ctx, f.id),
            child: Row(children: [
              Icon(Icons.folder_rounded, color: folderColor(f)),
              const SizedBox(width: 12),
              Expanded(child: Text(folderLabel(app, f), overflow: TextOverflow.ellipsis)),
              Text('${f.servers.length}', style: TextStyle(color: MagnupColors.muted)),
            ]),
          ),
        SimpleDialogOption(
          onPressed: () => Navigator.pop(ctx, '+new'),
          child: Row(children: [
            Icon(Icons.create_new_folder_outlined, color: MagnupColors.online),
            const SizedBox(width: 12),
            Flexible(child: Text(l10n.folderNew)),
          ]),
        ),
      ],
    ),
  );
  if (v == null || !context.mounted) return;
  if (v == '+new') {
    String? id;
    app.editRail((l) => (id = l.newFolder(serverId)) != null);
    if (id != null && context.mounted) await showFolderDialog(context, app, id!);
  } else {
    app.editRail((l) => l.addToFolder(serverId, v));
  }
}

/// "Klasörü adlandır": name and colour of a folder.
Future<void> showFolderDialog(BuildContext context, AppState app, String folderId) {
  return showDialog<void>(context: context, builder: (_) => FolderDialog(app: app, folderId: folderId));
}

class FolderDialog extends StatefulWidget {
  const FolderDialog({super.key, required this.app, required this.folderId});
  final AppState app;
  final String folderId;

  @override
  State<FolderDialog> createState() => _FolderDialogState();
}

class _FolderDialogState extends State<FolderDialog> {
  late final TextEditingController _name;
  int? _color;

  RailFolder? get _folder => widget.app.railLayout.folder(widget.folderId);

  @override
  void initState() {
    super.initState();
    _name = TextEditingController(text: _folder?.name ?? '');
    _color = _folder?.color;
  }

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _save() {
    widget.app.editRail((l) => l.rename(widget.folderId, _name.text) | l.setColor(widget.folderId, _color));
    Navigator.pop(context);
  }

  Widget _swatch(int? argb, String label) {
    final c = argb == null ? MagnupColors.accent : Color(argb);
    final on = _color == argb;
    return Semantics(
      button: true,
      selected: on,
      label: label,
      child: Tooltip(
        message: label,
        child: InkWell(
          onTap: () => setState(() => _color = argb),
          customBorder: const CircleBorder(),
          child: Container(
            width: 36,
            height: 36,
            decoration: BoxDecoration(
              color: c,
              shape: BoxShape.circle,
              border: Border.all(color: on ? MagnupColors.text : Colors.transparent, width: 3),
            ),
            child: on ? Icon(Icons.check_rounded, size: 18, color: c.computeLuminance() > 0.5 ? Colors.black : Colors.white) : null,
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final f = _folder;
    if (f == null) {
      return AlertDialog(
        backgroundColor: MagnupColors.panel,
        scrollable: true,
        content: Text(l10n.folderGone),
        actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonOk))],
      );
    }
    final preview = _color == null ? MagnupColors.accent : Color(_color!);
    return AlertDialog(
      backgroundColor: MagnupColors.panel,
      title: Row(children: [
        Icon(Icons.folder_rounded, color: preview),
        const SizedBox(width: 10),
        Expanded(child: Text(l10n.folderRenameTitle)),
      ]),
      scrollable: true,
      content: SizedBox(
        width: 380,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          TextField(
            controller: _name,
            autofocus: true,
            maxLength: 40,
            textInputAction: TextInputAction.done,
            onSubmitted: (_) => _save(),
            decoration: InputDecoration(
              labelText: l10n.folderName,
              hintText: folderLabel(widget.app, RailFolder(id: f.id, servers: f.servers)),
              hintMaxLines: 1,
            ),
          ),
          const SizedBox(height: 8),
          Text(l10n.folderColor, style: TextStyle(color: MagnupColors.muted, fontSize: 13, fontWeight: FontWeight.w600)),
          const SizedBox(height: 10),
          Wrap(spacing: 10, runSpacing: 10, children: [
            _swatch(null, l10n.folderThemeColor),
            for (final (argb, label) in folderColors) _swatch(argb, label),
          ]),
          const SizedBox(height: 14),
          Text(
            l10n.folderServersNote(f.servers.length),
            style: TextStyle(color: MagnupColors.muted, fontSize: 12.5, height: 1.4),
          ),
        ]),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
        FilledButton(onPressed: _save, child: Text(l10n.commonSave)),
      ],
    );
  }
}
