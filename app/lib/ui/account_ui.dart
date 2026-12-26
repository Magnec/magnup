// "Hesabım" on a Magnup server (karar 0039): two-step login, download my data, delete my
// account. Everything here asks the server; nothing is stored on this computer.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../core/links.dart';
import '../core/app_state.dart';
import '../core/models.dart';
import 'privacy_ui.dart' show showPasskeys;
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

Future<void> showAccountDialog(BuildContext context, String accountId) {
  return showDialog<void>(context: context, builder: (_) => _AccountDialog(accountId: accountId));
}

class _AccountDialog extends StatefulWidget {
  const _AccountDialog({required this.accountId});
  final String accountId;

  @override
  State<_AccountDialog> createState() => _AccountDialogState();
}

class _AccountDialogState extends State<_AccountDialog> {
  Map<String, dynamic>? _status;
  bool _busy = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_status == null) _load();
  }

  Future<void> _load() async {
    final r = await AppScope.of(context).mreq(widget.accountId, 'account.status', {});
    if (mounted && r.ok) setState(() => _status = r.r);
  }

  void _snack(String text) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
  }

  Future<void> _enable2fa() async {
    final app = AppScope.of(context);
    final r = await app.mreq(widget.accountId, 'account.2fa.setup', {});
    if (!r.ok) return _snack(r.message);
    if (!mounted) return;
    final secret = r.r['secret'] as String;
    final uri = r.r['uri'] as String;
    final code = TextEditingController();
    final pw = TextEditingController();
    final recovery = await showDialog<List<String>>(
      context: context,
      builder: (ctx) {
        String? err;
        return StatefulBuilder(
          builder: (ctx, set) => AlertDialog(
            title: Text(l10n.tfaEnableTitle),
            scrollable: true,
            content: SizedBox(
              width: 460,
              child: SingleChildScrollView(
                child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(l10n.tfaScan),
                  const SizedBox(height: 12),
                  Center(
                    child: Container(
                      padding: const EdgeInsets.all(10),
                      color: Colors.white,
                      child: QrImageView(data: uri, size: 190, backgroundColor: Colors.white),
                    ),
                  ),
                  const SizedBox(height: 10),
                  Text(l10n.tfaManual, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                  Row(children: [
                    Expanded(child: SelectableText(secret, style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 13.5))),
                    IconButton(
                      tooltip: l10n.commonCopy,
                      onPressed: () => Clipboard.setData(ClipboardData(text: secret)),
                      icon: const Icon(Icons.copy, size: 18),
                    ),
                  ]),
                  const SizedBox(height: 10),
                  Text(l10n.tfaEnterCode),
                  TextField(
                    controller: code,
                    autofocus: true,
                    maxLength: 6,
                    keyboardType: TextInputType.number,
                    decoration: InputDecoration(hintText: '123456', errorText: err),
                  ),
                  // Since 4.1 the server asks the account password before turning it on.
                  TextField(
                    key: const ValueKey('tfa-password'),
                    controller: pw,
                    obscureText: true,
                    decoration: InputDecoration(labelText: l10n.accPasswordLabel),
                  ),
                ]),
              ),
            ),
            actions: [
              TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
              AsyncFilledButton(
                onPressed: () async {
                  if (pw.text.isEmpty) return set(() => err = l10n.errPasswordRequired);
                  final res = await app.mreq(widget.accountId, 'account.2fa.enable', {'code': code.text.trim(), 'password': pw.text});
                  if (!res.ok) return set(() => err = res.code == 'invalid_code' ? l10n.tfaBadCode : res.message);
                  if (ctx.mounted) Navigator.pop(ctx, [for (final x in res.r['recovery'] as List<dynamic>) x as String]);
                },
                child: Text(l10n.tfaTurnOn),
              ),
            ],
          ),
        );
      },
    );
    code.dispose();
    pw.dispose();
    if (recovery != null && mounted) {
      await _showRecovery(recovery);
      _load();
    }
  }

  Future<void> _showRecovery(List<String> codes) {
    return showDialog<void>(
      context: context,
      barrierDismissible: false,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.tfaRecoveryTitle),
        scrollable: true,
        content: SizedBox(
          width: 420,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(l10n.tfaRecoveryHelp),
            const SizedBox(height: 12),
            Container(
              width: double.infinity,
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(10)),
              child: SelectableText(codes.join('\n'), style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 15, height: 1.6)),
            ),
          ]),
        ),
        actions: [
          TextButton(onPressed: () => Clipboard.setData(ClipboardData(text: codes.join('\n'))), child: Text(l10n.commonCopy)),
          FilledButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.tfaSavedCodes)),
        ],
      ),
    );
  }

  /// Password and a current code: for turning it off or new recovery codes.
  Future<(String, String)?> _askPasswordAndCode(String title) async {
    final pw = TextEditingController();
    final code = TextEditingController();
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(title),
        scrollable: true,
        content: SizedBox(
          width: 380,
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            TextField(controller: pw, obscureText: true, decoration: InputDecoration(labelText: l10n.srvSaslPassword)),
            TextField(controller: code, decoration: InputDecoration(labelText: l10n.tfaCodeOrRecovery)),
          ]),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.sideContinue)),
        ],
      ),
    );
    final out = ok == true ? (pw.text, code.text.trim()) : null;
    pw.dispose();
    code.dispose();
    return out;
  }

  Future<void> _export() async {
    setState(() => _busy = true);
    final r = await AppScope.of(context).mreq(widget.accountId, 'account.export', {});
    if (!mounted) return;
    setState(() => _busy = false);
    if (!r.ok) return _snack(r.message);
    final url = r.r['url'] as String;
    final mb = ((r.r['size'] as num?) ?? 0) / (1024 * 1024);
    await openWebUrl(url);
    _snack(l10n.accExportReady(mb.toStringAsFixed(1)));
  }

  Future<void> _delete() async {
    final app = AppScope.of(context);
    final pw = TextEditingController();
    final code = TextEditingController();
    var messages = false;
    final two = _status?['two_factor'] == true;
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, set) => AlertDialog(
          title: Text(l10n.accDeleteTitle),
          scrollable: true,
          content: SizedBox(
            width: 460,
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(l10n.accDeleteIn7),
              const SizedBox(height: 8),
              Text(l10n.accDeleteWhat, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                value: messages,
                onChanged: (v) => set(() => messages = v == true),
                title: Text(l10n.accDeleteMsgs),
                subtitle: Text(
                  messages ? l10n.accDeleteMsgsOn : l10n.accDeleteMsgsOff,
                  style: TextStyle(color: MagnupColors.muted, fontSize: 12.5),
                ),
              ),
              TextField(controller: pw, obscureText: true, decoration: InputDecoration(labelText: l10n.srvSaslPassword)),
              if (two) TextField(controller: code, decoration: InputDecoration(labelText: l10n.tfaCode)),
            ]),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
            FilledButton(
              style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger),
              onPressed: () => Navigator.pop(ctx, true),
              child: Text(l10n.accDeleteMine),
            ),
          ],
        ),
      ),
    );
    final p = {'password': pw.text, 'delete_messages': messages, if (two) 'code': code.text.trim()};
    pw.dispose();
    code.dispose();
    if (ok != true) return;
    final r = await app.mreq(widget.accountId, 'account.delete', p);
    if (!r.ok) return _snack(r.message);
    setState(() => _status = r.r);
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    final st = _status;
    final two = st?['two_factor'] == true;
    final deleteAt = (st?['delete_at'] as num?)?.toInt();
    return AlertDialog(
      title: Text(l10n.accTitle(s?.nick ?? '')),
      content: SizedBox(
        width: 520,
        child: st == null
            ? const SizedBox(height: 120, child: Center(child: CircularProgressIndicator(strokeWidth: 2)))
            : SingleChildScrollView(child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                if (s != null) ..._privacy(app, s),
                if (deleteAt != null)
                  Container(
                    padding: const EdgeInsets.all(12),
                    margin: const EdgeInsets.only(bottom: 12),
                    decoration: BoxDecoration(color: MagnupColors.danger.withValues(alpha: 0.14), borderRadius: BorderRadius.circular(10)),
                    child: Row(children: [
                      Expanded(child: Text(l10n.accDeletingOn(_date(deleteAt)))),
                      TextButton(
                        onPressed: () async {
                          final r = await app.mreq(widget.accountId, 'account.delete.cancel', {});
                          if (r.ok) setState(() => _status = r.r);
                        },
                        child: Text(l10n.laterCancel),
                      ),
                    ]),
                  ),
                _Row(
                  icon: Icons.verified_user_outlined,
                  title: l10n.tfaTitle,
                  subtitle: two
                      ? l10n.tfaOn((st['recovery_left'] as num?)?.toInt() ?? 0)
                      : l10n.tfaOff,
                  trailing: two
                      ? Wrap(spacing: 6, children: [
                          TextButton(
                            onPressed: () async {
                              final x = await _askPasswordAndCode(l10n.tfaNewCodesTitle);
                              if (x == null || !mounted) return;
                              final r = await app.mreq(widget.accountId, 'account.2fa.recovery', {'password': x.$1, 'code': x.$2});
                              if (!r.ok) return _snack(r.message);
                              await _showRecovery([for (final c in r.r['recovery'] as List<dynamic>) c as String]);
                              _load();
                            },
                            child: Text(l10n.tfaNewCodes),
                          ),
                          TextButton(
                            onPressed: () async {
                              final x = await _askPasswordAndCode(l10n.tfaDisable);
                              if (x == null) return;
                              final r = await app.mreq(widget.accountId, 'account.2fa.disable', {'password': x.$1, 'code': x.$2});
                              if (!r.ok) return _snack(r.message);
                              _load();
                            },
                            child: Text(l10n.tfaTurnOff),
                          ),
                        ])
                      : FilledButton(onPressed: _enable2fa, child: Text(l10n.tfaTurnOn)),
                ),
                if (st.containsKey('passkeys')) ...[
                  const Divider(),
                  _Row(
                    icon: Icons.key_rounded,
                    title: l10n.passkeysTitle,
                    subtitle: switch ((st['passkeys'] as num?)?.toInt() ?? 0) {
                      0 => l10n.passkeysNone,
                      final n => l10n.passkeysCount(n),
                    },
                    trailing: OutlinedButton(
                      onPressed: () async {
                        await showPasskeys(context, widget.accountId);
                        _load();
                      },
                      child: Text(l10n.passkeysManage),
                    ),
                  ),
                ],
                const Divider(),
                _Row(
                  icon: Icons.download_outlined,
                  title: l10n.accExport,
                  subtitle: l10n.accExportSub,
                  trailing: OutlinedButton(onPressed: _busy ? null : _export, child: _busy ? const SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2)) : Text(l10n.accPrepare)),
                ),
                const Divider(),
                _Row(
                  icon: Icons.delete_forever_outlined,
                  title: l10n.accDeleteMine,
                  subtitle: l10n.accDeleteSub,
                  trailing: TextButton(onPressed: deleteAt == null ? _delete : null, child: Text(l10n.commonDelete, style: TextStyle(color: MagnupColors.danger))),
                ),
              ])),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.tfaTurnOff))],
    );
  }

  /// Who may call me and the people I blocked (karar 0042).
  List<Widget> _privacy(AppState app, AccountSession s) {
    final labels = {for (final k in const ['everyone', 'contacts', 'nobody']) k: l10n.callWho(k)};
    final blocked = s.blocks.toList()..sort();
    String shown(String lower) => s.userIds.keys.firstWhere((k) => k.toLowerCase() == lower, orElse: () => lower);
    return [
      _Row(
        icon: Icons.call_outlined,
        title: l10n.callWhoTitle,
        subtitle: switch (s.callPolicy) {
          'contacts' => l10n.callWhoContacts,
          'nobody' => l10n.callWhoNobody,
          _ => l10n.callWhoEveryone,
        },
        trailing: DropdownButton<String>(
          value: labels.containsKey(s.callPolicy) ? s.callPolicy : 'everyone',
          underline: const SizedBox(),
          items: [for (final e in labels.entries) DropdownMenuItem(value: e.key, child: Text(e.value))],
          onChanged: (v) async {
            if (v == null) return;
            final err = await app.setCallPolicy(widget.accountId, v);
            if (err != null) _snack(err);
            if (mounted) setState(() {});
          },
        ),
      ),
      const Divider(),
      _Row(
        icon: Icons.block,
        title: l10n.blockedTitle,
        subtitle: blocked.isEmpty
            ? l10n.blocksNone
            : l10n.blocksHelp,
        trailing: const SizedBox(),
      ),
      for (final b in blocked)
        Padding(
          padding: const EdgeInsetsDirectional.only(start: 38, bottom: 4),
          child: Row(children: [
            Expanded(child: Text(shown(b), style: const TextStyle(fontWeight: FontWeight.w600))),
            TextButton(
              onPressed: () async {
                final err = await app.setBlocked(widget.accountId, shown(b), false);
                if (err != null) _snack(err);
                if (mounted) setState(() {});
              },
              child: Text(l10n.blocksUnblock),
            ),
          ]),
        ),
      const Divider(),
    ];
  }

  static String _date(int ms) {
    final d = DateTime.fromMillisecondsSinceEpoch(ms);
    return '${d.day.toString().padLeft(2, '0')}.${d.month.toString().padLeft(2, '0')}.${d.year}';
  }
}

class _Row extends StatelessWidget {
  const _Row({required this.icon, required this.title, required this.subtitle, required this.trailing});
  final IconData icon;
  final String title;
  final String subtitle;
  final Widget trailing;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: Row(children: [
          Icon(icon, color: MagnupColors.muted),
          const SizedBox(width: 14),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(title, style: const TextStyle(fontWeight: FontWeight.w700)),
              const SizedBox(height: 2),
              Text(subtitle, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
            ]),
          ),
          const SizedBox(width: 10),
          trailing,
        ]),
      );
}

/// What [askTotpCode] returns when the person chose a passkey instead of the code.
const totpUsePasskey = '\u0000passkey';

/// After `auth.login` asked for it: the code from the authenticator app (or a recovery
/// code). With `passkey`, a passkey can be used instead ([totpUsePasskey]).
Future<String?> askTotpCode(BuildContext context, {bool passkey = false}) async {
  final c = TextEditingController();
  final v = await showDialog<String>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(l10n.tfaTitle),
      scrollable: true,
      content: SizedBox(
        width: 360,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(l10n.tfaLoginHelp, style: const TextStyle(height: 1.4)),
          const SizedBox(height: 16),
          TextField(controller: c, autofocus: true, onSubmitted: (v) => Navigator.pop(ctx, v), decoration: const InputDecoration(hintText: '123456')),
        ]),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
        if (passkey)
          TextButton.icon(
            onPressed: () => Navigator.pop(ctx, totpUsePasskey),
            icon: const Icon(Icons.key_rounded, size: 18),
            label: Text(l10n.pkUse),
          ),
        FilledButton(onPressed: () => Navigator.pop(ctx, c.text), child: Text(l10n.loginSignIn)),
      ],
    ),
  );
  c.dispose();
  return v?.trim();
}
