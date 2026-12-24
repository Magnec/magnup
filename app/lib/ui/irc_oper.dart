// IRC operatör desteği: /oper girişi (parola görünmez, geçmişe yazılmaz) ve operatör olunca
// açılan panel. Panel komutları sunucuya ham IRC satırı olarak gider; cevaplar sunucu
// penceresinde görünür. Komut adları UnrealIRCd / InspIRCd'deki gibidir; ağın sunucusu
// bir komutu bilmiyorsa sunucu penceresine "Unknown command" düşer.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

/// "Oper girişi": ad ve parola sorar, `OPER ad parola` gönderir.
Future<void> showOperLogin(BuildContext context, String accountId) async {
  final app = AppScope.of(context);
  final name = TextEditingController(text: app.sessions[accountId]?.nick ?? '');
  final pass = TextEditingController();
  var hide = true;
  final ok = await showDialog<bool>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) => AlertDialog(
        title: Text(l10n.operLoginTitle),
        scrollable: true,
        content: SizedBox(
          width: 380,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(l10n.operLoginHelp,
                style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
            const SizedBox(height: 14),
            TextField(controller: name, autofocus: true, decoration: InputDecoration(labelText: l10n.operName)),
            const SizedBox(height: 10),
            TextField(
              controller: pass,
              obscureText: hide,
              decoration: InputDecoration(
                labelText: l10n.operPassOpt,
                suffixIcon: IconButton(
                  tooltip: hide ? l10n.operShowPw : l10n.operHidePw,
                  icon: Icon(hide ? Icons.visibility_outlined : Icons.visibility_off_outlined),
                  onPressed: () => set(() => hide = !hide),
                ),
              ),
              onSubmitted: (_) => Navigator.pop(ctx, true),
            ),
          ]),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.loginSignIn)),
        ],
      ),
    ),
  );
  final n = name.text.trim(), p = pass.text;
  name.dispose();
  pass.dispose();
  if (ok != true || n.isEmpty || n.contains(' ') || p.contains(' ')) return;
  app.sendIrcLine(accountId, p.isEmpty ? '/oper $n' : '/oper $n $p');
  if (context.mounted) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.operSent)));
  }
}

/// One action of the panel: its fields and how they become a command line.
class _Action {
  const _Action(this.icon, this.title, this.hint, this.fields, this.build, {this.danger = false, this.confirm});
  final IconData icon;
  final String title;
  final String hint;
  final List<(String, String)> fields; // (label, placeholder)
  final String? Function(List<String> v) build; // null = missing input
  final bool danger;
  final String? confirm;
}

String _reason(String r) => r.trim().isEmpty ? '' : ' :${r.trim()}';

List<(String, List<_Action>)> get _sections => <(String, List<_Action>)>[
  (
    l10n.operSecUsers,
    [
      _Action(Icons.person_off_outlined, l10n.operKill, l10n.operKillSub, [(l10n.operFieldNick, 'nick'), (l10n.operFieldReason, 'spam')],
          (v) => v[0].isEmpty ? null : '/kill ${v[0]}${v[1].trim().isEmpty ? ' ${l10n.memberByOperator}' : ' ${v[1].trim()}'}', danger: true),
      _Action(Icons.drive_file_rename_outline, l10n.operSanick, l10n.operSanickSub, [(l10n.operFieldNick, l10n.operHintOld), (l10n.operFieldNewNick, l10n.operHintNew)],
          (v) => v[0].isEmpty || v[1].isEmpty ? null : '/sanick ${v[0]} ${v[1]}'),
      _Action(Icons.login, l10n.operSajoin, l10n.operSajoinSub, [(l10n.operFieldNick, 'nick'), (l10n.operFieldChannel, l10n.operHintChannel)],
          (v) => v[0].isEmpty || v[1].isEmpty ? null : '/sajoin ${v[0]} ${v[1]}'),
      _Action(Icons.logout, l10n.operSapart, l10n.operSapartSub, [(l10n.operFieldNick, 'nick'), (l10n.operFieldChannel, l10n.operHintChannel)],
          (v) => v[0].isEmpty || v[1].isEmpty ? null : '/sapart ${v[0]} ${v[1]}'),
      _Action(Icons.dns_outlined, l10n.operChghost, l10n.operChghostSub, [(l10n.operFieldNick, 'nick'), (l10n.operFieldNewHost, l10n.operHintHost)],
          (v) => v[0].isEmpty || v[1].isEmpty ? null : '/chghost ${v[0]} ${v[1]}'),
      _Action(Icons.tune, l10n.operSamode, l10n.operSamodeSub, [(l10n.operFieldChannel, l10n.operHintChannel), (l10n.operFieldMode, '+o nick')],
          (v) => v[0].isEmpty || v[1].isEmpty ? null : '/samode ${v[0]} ${v[1]}'),
    ]
  ),
  (
    l10n.operSecBans,
    [
      for (final (cmd, what, mask) in [
        ('gline', l10n.operGline, l10n.operHintMask),
        ('kline', l10n.operKline, l10n.operHintMask),
        ('zline', l10n.operZline, '1.2.3.4'),
        ('shun', l10n.operShun, l10n.operHintMask),
      ])
        _Action(Icons.block, what, l10n.operBanHelp(mask),
            [(l10n.operFieldMask, mask), (l10n.operFieldDuration, '1d'), (l10n.operFieldReason, 'spam')],
            (v) => v[0].isEmpty ? null : (v[0].startsWith('-') ? '/$cmd ${v[0]}' : '/$cmd ${v[0]} ${v[1].trim().isEmpty ? '1d' : v[1].trim()}${_reason(v[2])}'),
            danger: true),
    ]
  ),
  (
    l10n.operSecNotices,
    [
      _Action(Icons.campaign_outlined, l10n.operWallops, l10n.operWallopsSub, [(l10n.operFieldMessage, l10n.operHintMaint)],
          (v) => v[0].trim().isEmpty ? null : '/wallops :${v[0].trim()}'),
      _Action(Icons.shield_outlined, l10n.operGlobops, l10n.operGlobopsSub, [(l10n.operFieldMessage, l10n.operHintSpam)],
          (v) => v[0].trim().isEmpty ? null : '/globops :${v[0].trim()}'),
    ]
  ),
  (
    l10n.whoisServer,
    [
      _Action(Icons.bar_chart, l10n.operStats, l10n.operStatsSub,
          [(l10n.operFieldLetter, 'u')], (v) => v[0].trim().isEmpty ? null : '/stats ${v[0].trim()[0]}'),
      _Action(Icons.people_outline, l10n.operLusers, l10n.operLusersSub, const [], (v) => '/lusers'),
      _Action(Icons.account_tree_outlined, l10n.operMap, l10n.operMapSub, const [], (v) => '/map'),
      _Action(Icons.route_outlined, l10n.operTrace, l10n.operTraceSub, [(l10n.operFieldNickOrServer, 'nick')],
          (v) => v[0].trim().isEmpty ? '/trace' : '/trace ${v[0].trim()}'),
      _Action(Icons.refresh, l10n.operRehash, l10n.operRehashSub, const [], (v) => '/rehash',
          danger: true, confirm: l10n.operRehashConfirm),
    ]
  ),
];

/// The operator panel (only while we are an IRC operator).
Future<void> showOperPanel(BuildContext context, String accountId) {
  final phone = MediaQuery.sizeOf(context).width < 640;
  final body = _OperPanel(accountId: accountId);
  if (phone) {
    return Navigator.of(context).push(MaterialPageRoute<void>(fullscreenDialog: true, builder: (_) => body));
  }
  return showDialog<void>(
    context: context,
    builder: (ctx) => Dialog(
      insetPadding: const EdgeInsets.all(24),
      clipBehavior: Clip.antiAlias,
      child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 860, maxHeight: 760), child: body),
    ),
  );
}

class _OperPanel extends StatefulWidget {
  const _OperPanel({required this.accountId});
  final String accountId;

  @override
  State<_OperPanel> createState() => _OperPanelState();
}

class _OperPanelState extends State<_OperPanel> {
  int _tab = 0;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    final phone = MediaQuery.sizeOf(context).width < 640;
    final oper = s?.ircOper ?? false;
    return Scaffold(
      backgroundColor: MagnupColors.panel,
      appBar: AppBar(
        backgroundColor: MagnupColors.panel,
        title: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(l10n.memberOperPanel, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 17)),
          Text('${s?.network ?? s?.info.name ?? ''} · ${s?.nick ?? ''}${s != null && s.ircModes.isNotEmpty ? ' · mod +${s.ircModes}' : ''}',
              style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
        ]),
        actions: [
          if (oper)
            TextButton.icon(
              onPressed: () {
                app.sendIrcLine(widget.accountId, '/raw MODE ${s!.nick} -o');
                Navigator.of(context).pop();
              },
              icon: const Icon(Icons.logout, size: 18),
              label: Text(l10n.operDeoper),
            ),
          IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.of(context).pop(), icon: const Icon(Icons.close)),
        ],
      ),
      body: !oper
          ? Center(
              child: Column(mainAxisSize: MainAxisSize.min, children: [
                Icon(Icons.shield_outlined, size: 48, color: MagnupColors.muted),
                const SizedBox(height: 10),
                Text(l10n.operNotOper),
                const SizedBox(height: 12),
                FilledButton(onPressed: () => showOperLogin(context, widget.accountId), child: Text(l10n.operLogin)),
              ]),
            )
          : Column(children: [
              SizedBox(
                height: 48,
                child: ListView(scrollDirection: Axis.horizontal, padding: const EdgeInsets.symmetric(horizontal: 12), children: [
                  for (var i = 0; i < _sections.length; i++)
                    Padding(
                      padding: const EdgeInsetsDirectional.only(end: 8, top: 6, bottom: 6),
                      child: ChoiceChip(label: Text(_sections[i].$1), selected: _tab == i, onSelected: (_) => setState(() => _tab = i)),
                    ),
                ]),
              ),
              Expanded(
                child: LayoutBuilder(builder: (context, c) {
                  final cols = phone ? 1 : (c.maxWidth > 760 ? 2 : 1);
                  final w = (c.maxWidth - 32 - (cols - 1) * 12) / cols;
                  return SingleChildScrollView(
                    padding: const EdgeInsets.fromLTRB(16, 8, 16, 24),
                    child: Wrap(spacing: 12, runSpacing: 12, children: [
                      for (final a in _sections[_tab].$2) SizedBox(width: w, child: _ActionCard(a: a, app: app, accountId: widget.accountId)),
                    ]),
                  );
                }),
              ),
              Container(
                width: double.infinity,
                padding: const EdgeInsets.fromLTRB(16, 10, 16, 12),
                color: MagnupColors.panel2,
                child: Text(l10n.operReplies,
                    style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
              ),
            ]),
    );
  }
}

class _ActionCard extends StatefulWidget {
  const _ActionCard({required this.a, required this.app, required this.accountId});
  final _Action a;
  final AppState app;
  final String accountId;

  @override
  State<_ActionCard> createState() => _ActionCardState();
}

class _ActionCardState extends State<_ActionCard> {
  late final List<TextEditingController> _c = [for (final _ in widget.a.fields) TextEditingController()];

  @override
  void dispose() {
    for (final c in _c) {
      c.dispose();
    }
    super.dispose();
  }

  Future<void> _run() async {
    final line = widget.a.build([for (final c in _c) c.text.trim()]);
    if (line == null) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.operFillRequired)));
      return;
    }
    if (widget.a.confirm != null || widget.a.danger) {
      final ok = await showDialog<bool>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Text(widget.a.confirm ?? l10n.operConfirm(widget.a.title)),
          scrollable: true,
          content: Text(line, style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 13)),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
            FilledButton(style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger), onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonSend)),
          ],
        ),
      );
      if (ok != true) return;
    }
    widget.app.sendIrcLine(widget.accountId, line);
    for (final c in _c) {
      c.clear();
    }
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.operSentLine(line))));
  }

  @override
  Widget build(BuildContext context) {
    final a = widget.a;
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(14), border: Border.all(color: MagnupColors.border)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Icon(a.icon, size: 20, color: a.danger ? MagnupColors.danger : MagnupColors.accent),
          const SizedBox(width: 10),
          Expanded(child: Text(a.title, style: const TextStyle(fontWeight: FontWeight.w800))),
        ]),
        const SizedBox(height: 4),
        Text(a.hint, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
        for (var i = 0; i < a.fields.length; i++) ...[
          const SizedBox(height: 8),
          TextField(
            controller: _c[i],
            decoration: InputDecoration(labelText: a.fields[i].$1, hintText: a.fields[i].$2, isDense: true),
            onSubmitted: (_) => _run(),
          ),
        ],
        const SizedBox(height: 10),
        Align(
          alignment: AlignmentDirectional.centerEnd,
          child: a.danger
              ? FilledButton.tonal(onPressed: _run, child: Text(l10n.commonSend))
              : FilledButton(onPressed: _run, child: Text(a.fields.isEmpty ? l10n.operRun : l10n.commonSend)),
        ),
      ]),
    );
  }
}
