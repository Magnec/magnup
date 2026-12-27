// The "more" menu of a Magnup message: forward, remind me, report.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'composer_actions.dart';
import 'messages.dart' show MenuAction, actionMenuItem;
import 'moderation_ui.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

Future<void> showMessageMoreMenu(BuildContext context, AccountSession s, Buffer b, ChatLine line, Offset pos, [List<MenuAction> first = const []]) async {
  final id = int.tryParse(line.msgid ?? '');
  if (id == null) return;
  PopupMenuItem<String> item(String v, IconData icon, String label, {Color? color}) => PopupMenuItem(
        value: v,
        height: 40,
        child: Row(children: [Icon(icon, size: 18, color: color ?? MagnupColors.text), const SizedBox(width: 12), Flexible(child: Text(label, style: TextStyle(color: color)))]),
      );
  final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
  final choice = await showMenu<String>(
    context: context,
    color: MagnupColors.panel2,
    position: RelativeRect.fromRect(pos & const Size(1, 1), Offset.zero & overlay.size),
    items: [
      for (var k = 0; k < first.length; k++) actionMenuItem('first:$k', first[k]),
      if (first.isNotEmpty) const PopupMenuDivider(),
      ...extraMessageItems(s, b, line).map((e) => item(e.$1, e.$2, e.$3)),
      if (!line.isSelf && s.guest == null) item('report', Icons.flag_outlined, l10n.msgReport, color: MagnupColors.danger),
    ],
  );
  if (choice == null || !context.mounted) return;
  if (choice.startsWith('first:')) {
    first[int.parse(choice.substring(6))].run();
    return;
  }
  if (choice == 'report') {
    await showReportDialog(context, s.info.id, messageId: id, excerpt: line.text, encrypted: line.extra?['e2ee'] is Map || line.extra?['e2ee_ch'] is Map);
    return;
  }
  await runExtraMessageItem(context, s, b, line, choice);
}

List<(String, IconData, String)> extraMessageItems(AccountSession s, Buffer b, ChatLine line) => [
      if (s.guest == null) ...[
        ('forward', Icons.shortcut_rounded, l10n.msgForward),
        ('remind', Icons.alarm_add_outlined, l10n.msgRemindMe),
      ],
      ('copy', Icons.copy_rounded, l10n.msgCopyText),
    ];

Future<void> runExtraMessageItem(BuildContext context, AccountSession s, Buffer b, ChatLine line, String choice) async {
  final app = AppScope.of(context);
  final id = int.parse(line.msgid!);
  switch (choice) {
    case 'copy':
      await Clipboard.setData(ClipboardData(text: line.text));
    case 'remind':
      final at = await pickLaterTime(context, title: l10n.msgRemindWhen);
      if (at == null || !context.mounted) return;
      final r = await app.mreq(s.info.id, 'msg.remind', {'id': id, 'at': at.millisecondsSinceEpoch});
      if (context.mounted) {
        ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.ok ? l10n.msgRemindOk(laterLabel(at)) : r.message)));
      }
    case 'forward':
      await _forward(context, s, line, id);
  }
}

Future<void> _forward(BuildContext context, AccountSession s, ChatLine line, int id) async {
  final app = AppScope.of(context);
  final comment = TextEditingController();
  final places = [
    for (final x in s.buffers.values)
      if (!x.isServer && (!x.isChannel || (x.joined && x.kind != 'forum' && !x.voiceRoom))) x,
  ]..sort((a, b) => (a.isChannel ? 0 : 1).compareTo(b.isChannel ? 0 : 1));
  String filter = '';
  final pick = await showDialog<Buffer>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) {
        final shown = places.where((x) => filter.isEmpty || x.name.toLowerCase().contains(filter)).toList();
        return AlertDialog(
          title: Text(l10n.msgForwardTitle),
          content: SizedBox(
            width: 440,
            height: 460,
            child: Column(children: [
              TextField(
                autofocus: true,
                decoration: InputDecoration(isDense: true, prefixIcon: const Icon(Icons.search, size: 19), hintText: l10n.msgForwardSearch),
                onChanged: (v) => set(() => filter = v.toLowerCase()),
              ),
              const SizedBox(height: 8),
              Expanded(
                child: ListView(children: [
                  for (final x in shown)
                    ListTile(
                      dense: true,
                      leading: x.isChannel ? Icon(x.private ? Icons.lock_outline : Icons.tag, size: 20) : NickAvatar(nick: x.name, size: 26),
                      title: Text(x.isChannel ? x.name.substring(1) : x.name),
                      onTap: () => Navigator.pop(ctx, x),
                    ),
                ]),
              ),
              TextField(controller: comment, decoration: InputDecoration(hintText: l10n.msgForwardComment)),
            ]),
          ),
          actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel))],
        );
      },
    ),
  );
  final text = comment.text.trim();
  comment.dispose();
  if (pick == null) return;
  // An encrypted message cannot be forwarded by the server (it cannot read it): its
  // text goes as a new message, encrypted again if the new place allows.
  final String? err;
  // Into an encrypted channel (4.2) a forward goes the same way: as a new, encrypted message.
  if (line.extra?['e2ee'] is Map || line.extra?['e2ee_ch'] is Map || app.isEncryptedChannel(s.info.id, pick.name)) {
    final body = line.spans.map((x) => x.text).join();
    final quoted = '↪ ${line.from}: $body${text.isEmpty ? '' : '\n$text'}';
    err = await app.sendText(s.info.id, pick.name, quoted);
  } else {
    err = await app.sendSpecial(s.info.id, targetOf(pick), {'forward': id, 'text': text});
  }
  if (context.mounted) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.msgForwarded(pick.name))));
  }
}
