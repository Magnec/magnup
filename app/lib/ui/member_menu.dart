// Right-click (or long-press) menu on a nick: profile, private message, ranks, kick/ban,
// ChanServ access, ignore.

import 'package:flutter/material.dart';

import 'irc_oper.dart';
import 'magnup_people.dart';
import 'scope.dart';
import 'theme.dart';
import 'whois_dialog.dart';
import '../l10n/l10n.dart';

Future<void> showMemberMenu(
  BuildContext context, {
  required Offset position,
  required String accountId,
  required String nick,
  String? channel,
}) async {
  final app = AppScope.of(context);
  final s = app.sessions[accountId];
  if (s == null) return;
  if (s.isMagnup) {
    return showMagnupMemberMenu(context, position: position, accountId: accountId, nick: nick, channel: channel);
  }
  final isMe = nick.toLowerCase() == (s.nick ?? '').toLowerCase();
  final inChannel = channel != null && (s.find(channel)?.joined ?? false);
  final manage = inChannel && app.canManage(accountId, channel);
  String theirPrefixes = '';
  if (inChannel) {
    for (final m in s.find(channel)!.members) {
      if (m.nick.toLowerCase() == nick.toLowerCase()) theirPrefixes = m.prefixes;
    }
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
        height: 36,
        child: Text(nick, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
      ),
      item('whois', Icons.badge_outlined, l10n.memberWhois),
      if (!isMe) item('query', Icons.chat_bubble_outline, l10n.commonPrivateMessage),
      if (manage) ...[
        const PopupMenuDivider(),
        theirPrefixes.contains('@')
            ? item('deop', Icons.remove_moderator_outlined, l10n.memberDeop)
            : item('op', Icons.add_moderator_outlined, l10n.memberOp),
        theirPrefixes.contains('%')
            ? item('dehop', Icons.shield_outlined, l10n.memberDehop)
            : item('hop', Icons.shield, l10n.memberHop),
        theirPrefixes.contains('+')
            ? item('devoice', Icons.mic_off_outlined, l10n.memberDevoice)
            : item('voice', Icons.mic_none, l10n.memberVoice),
        if (!isMe) ...[
          const PopupMenuDivider(),
          item('kick', Icons.logout, l10n.memberKick, color: MagnupColors.warning),
          item('ban', Icons.block, l10n.memberBan, color: MagnupColors.danger),
          item('kb', Icons.gavel, l10n.memberKickBan, color: MagnupColors.danger),
        ],
      ],
      if (inChannel && !isMe) ...[
        const PopupMenuDivider(),
        item('aop', Icons.star_outline, l10n.memberAop),
        item('sop', Icons.shield_outlined, l10n.memberSop),
        item('vop', Icons.record_voice_over_outlined, l10n.memberVop),
      ],
      if (s.ircOper && !isMe) ...[
        const PopupMenuDivider(),
        item('okill', Icons.person_off_outlined, l10n.memberKill, color: MagnupColors.danger),
        item('ogline', Icons.block, l10n.memberGline, color: MagnupColors.danger),
        item('opanel', Icons.shield, l10n.memberOperPanel),
      ],
      if (!isMe) ...[
        const PopupMenuDivider(),
        item('ignore', Icons.visibility_off_outlined, l10n.memberIgnore),
        if (s.avatars[nick.toLowerCase()] != null) item('report_avatar', Icons.flag_outlined, l10n.memberReportAvatar, color: MagnupColors.danger),
      ],
    ],
  );
  if (choice == null || !context.mounted) return;

  void cmd(String line) => channel == null ? app.command(accountId, line) : app.channelCommand(accountId, channel, line);

  switch (choice) {
    case 'whois':
      app.whois(accountId, nick);
      await showWhoisDialog(context, accountId, nick);
    case 'query':
      app.command(accountId, '/query $nick');
    case 'op' || 'deop' || 'hop' || 'dehop' || 'voice' || 'devoice':
      cmd('/$choice $nick');
    case 'kick' || 'ban' || 'kb':
      final reason = await _askReason(context, choice, nick);
      if (reason == null) return;
      final r = reason.trim();
      cmd(switch (choice) {
        'kick' => '/kick $nick${r.isEmpty ? '' : ' $r'}',
        'ban' => '/ban $nick',
        _ => '/kb $nick${r.isEmpty ? '' : ' $r'}',
      });
    case 'aop' || 'sop' || 'vop':
      cmd('/cs ${choice.toUpperCase()} $channel ADD $nick');
    case 'okill' || 'ogline':
      final reason = await _askReason(context, choice, nick);
      if (reason == null) return;
      final r = reason.trim().isEmpty ? l10n.memberByOperator : reason.trim();
      if (choice == 'okill') {
        app.sendIrcLine(accountId, '/kill $nick $r');
      } else {
        // UnrealIRCd turns a nick into its *@host itself.
        app.sendIrcLine(accountId, '/gline $nick 1d :$r');
      }
    case 'opanel':
      await showOperPanel(context, accountId);
    case 'ignore':
      app.addIgnore(accountId, nick);
    case 'report_avatar':
      final url = s.avatars[nick.toLowerCase()];
      if (url == null) return;
      final ok = await app.reportIrcAvatar(url, '$nick, ${s.network ?? s.info.name}');
      // Hide it here at once, whatever the store decides.
      s.avatars.remove(nick.toLowerCase());
      app.changed();
      if (context.mounted) {
        ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(ok ? l10n.memberReportSent : l10n.memberReportFailed)));
      }
  }
}

/// Asks for a kick reason (empty allowed). Returns null if cancelled.
Future<String?> _askReason(BuildContext context, String action, String nick) {
  final controller = TextEditingController();
  final title = switch (action) {
    'kick' => l10n.memberConfirmKick(nick),
    'ban' => l10n.memberConfirmBan(nick),
    'okill' => l10n.memberConfirmKill(nick),
    'ogline' => l10n.memberConfirmGline(nick),
    _ => l10n.memberConfirmKickBan(nick),
  };
  return showDialog<String>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(title),
      content: action == 'ban'
          ? Text(l10n.memberBanMaskHelp)
          : TextField(
              controller: controller,
              autofocus: true,
              decoration: InputDecoration(hintText: l10n.memberReasonHint),
              onSubmitted: (v) => Navigator.of(ctx).pop(v),
            ),
      actions: [
        TextButton(onPressed: () => Navigator.of(ctx).pop(), child: Text(l10n.commonCancel)),
        FilledButton(
          style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger),
          onPressed: () => Navigator.of(ctx).pop(controller.text),
          child: Text(l10n.commonApply),
        ),
      ],
    ),
  ).whenComplete(controller.dispose);
}
