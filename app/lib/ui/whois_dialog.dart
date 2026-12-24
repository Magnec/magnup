// Profile card from /whois.

import 'package:flutter/material.dart';

import 'magnup_people.dart';

import '../core/models.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

Future<void> showWhoisDialog(BuildContext context, String accountId, String nick) {
  if (AppScope.of(context).sessions[accountId]?.isMagnup ?? false) return showMagnupProfile(context, accountId, nick);
  return showDialog<void>(context: context, builder: (_) => _WhoisDialog(accountId: accountId, nick: nick));
}

class _WhoisDialog extends StatefulWidget {
  const _WhoisDialog({required this.accountId, required this.nick});
  final String accountId;
  final String nick;

  @override
  State<_WhoisDialog> createState() => _WhoisDialogState();
}

class _WhoisDialogState extends State<_WhoisDialog> {
  final DateTime _opened = DateTime.now();

  @override
  void initState() {
    super.initState();
    // Re-check after the timeout so the "no answer" text can appear.
    Future.delayed(const Duration(seconds: 9), () {
      if (mounted) setState(() {});
    });
  }

  String _duration(int secs) {
    if (secs < 60) return l10n.durSeconds(secs);
    if (secs < 3600) return l10n.durMinutes(secs ~/ 60);
    if (secs < 86400) return '${l10n.durHours(secs ~/ 3600)} ${l10n.durMinutes((secs % 3600) ~/ 60)}';
    return l10n.durDays(secs ~/ 86400);
  }

  String _date(DateTime d) =>
      '${d.day.toString().padLeft(2, '0')}.${d.month.toString().padLeft(2, '0')}.${d.year} '
      '${d.hour.toString().padLeft(2, '0')}:${d.minute.toString().padLeft(2, '0')}';

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    final key = widget.nick.toLowerCase();
    final WhoisData? w = s?.whois[key];
    final missing = s?.whoisMissing.contains(key) ?? false;
    final waitedTooLong = DateTime.now().difference(_opened).inSeconds > 8;

    Widget body;
    if (w != null) {
      body = Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          NickAvatar(nick: w.nick, size: 56),
          const SizedBox(width: 16),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(w.nick, style: const TextStyle(fontSize: 22, fontWeight: FontWeight.w700)),
              if (w.realname.isNotEmpty) Text(w.realname, style: TextStyle(color: MagnupColors.muted)),
              const SizedBox(height: 6),
              Wrap(spacing: 6, runSpacing: 6, children: [
                if (w.account != null) _chip(Icons.verified_user_outlined, l10n.whoisRegistered(w.account), MagnupColors.online),
                if (w.operator) _chip(Icons.admin_panel_settings_outlined, l10n.whoisOper, MagnupColors.founder),
                if (w.secure) _chip(Icons.lock_outline, l10n.whoisSecure, MagnupColors.voice),
                if (w.away != null) _chip(Icons.bedtime_outlined, l10n.statusAway, MagnupColors.warning),
              ]),
            ]),
          ),
        ]),
        const SizedBox(height: 16),
        _row(l10n.whoisAddress, '${w.user}@${w.host}'),
        if (w.server != null) _row(l10n.whoisServer, '${w.server}${w.serverInfo == null ? '' : ' · ${w.serverInfo}'}'),
        if (w.channels.isNotEmpty) _row(l10n.whoisChannels, w.channels.join('  ')),
        if (w.idleSecs != null) _row(l10n.whoisIdle, _duration(w.idleSecs!)),
        if (w.signon != null) _row(l10n.whoisSignon, _date(w.signon!)),
        if (w.away != null) _row(l10n.whoisAway, w.away!),
        for (final e in w.extra) _row('', e),
      ]);
    } else if (missing) {
      body = Text(l10n.whoisNoSuch(widget.nick));
    } else if (waitedTooLong) {
      body = Text(l10n.whoisNoReply);
    } else {
      body = const SizedBox(height: 80, child: Center(child: CircularProgressIndicator()));
    }

    return AlertDialog(
      backgroundColor: MagnupColors.panel,
      title: Text(l10n.profileTitle),
      scrollable: true,
      content: SizedBox(width: 460, child: SelectionArea(child: body)),
      actions: [
        if (w != null && w.nick.toLowerCase() != (s?.nick ?? '').toLowerCase())
          TextButton.icon(
            onPressed: () {
              app.command(widget.accountId, '/query ${w.nick}');
              Navigator.of(context).pop();
            },
            icon: const Icon(Icons.chat_bubble_outline, size: 18),
            label: Text(l10n.commonPrivateMessage),
          ),
        TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(l10n.commonClose)),
      ],
    );
  }

  Widget _chip(IconData icon, String label, Color color) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
        decoration: BoxDecoration(
          color: color.withValues(alpha: 0.12),
          borderRadius: BorderRadius.circular(8),
          border: Border.all(color: color.withValues(alpha: 0.4)),
        ),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Icon(icon, size: 14, color: color),
          const SizedBox(width: 4),
          Text(label, style: TextStyle(fontSize: 12, color: color)),
        ]),
      );

  Widget _row(String label, String value) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 4),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          SizedBox(width: 110, child: Text(label, style: TextStyle(color: MagnupColors.muted))),
          Expanded(child: Text(value)),
        ]),
      );
}
