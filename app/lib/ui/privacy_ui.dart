// Security and privacy in the app (karar 0048 §G, docs/GUVENLIK.md): the disappearing-
// message timer, the retention line in channel info, passkeys (Hesabım and login), and
// scanning the other person's safety-number QR code on Android.

import 'package:flutter/material.dart';
import 'package:mobile_scanner/mobile_scanner.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import '../core/passkey.dart';
import '../core/plat/plat.dart' as plat;
import 'account_ui.dart' show askTotpCode;
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

// ---------------------------------------------------------------- disappearing messages

/// The timers offered (seconds); 0 is off.
const disappearChoices = [0, 300, 3600, 86400, 604800];

String disappearShort(int secs) => switch (secs) {
      300 => l10n.durMinutesShort(5),
      3600 => l10n.durHoursShort(1),
      86400 => l10n.durDays(1),
      604800 => l10n.durWeeks(1),
      _ => l10n.dsOffShort,
    };

String disappearLong(int secs) => switch (secs) {
      300 => l10n.durMinutes(5),
      3600 => l10n.durHours(1),
      86400 => l10n.durDays(1),
      604800 => l10n.durWeeks(1),
      _ => l10n.dsOff,
    };

/// "3 sa 20 dk sonra" for the tooltip of a message's timer.
String timeLeft(DateTime when) {
  final d = when.difference(DateTime.now());
  if (d.inSeconds <= 0) return l10n.agoNow;
  if (d.inDays >= 1) return l10n.dsInDaysHours(d.inDays, d.inHours % 24);
  if (d.inHours >= 1) return l10n.dsInHoursMinutes(d.inHours, d.inMinutes % 60);
  if (d.inMinutes >= 1) return l10n.dsInMinutes(d.inMinutes);
  return l10n.dsInSeconds(d.inSeconds);
}

/// The small timer after a disappearing message's text.
InlineSpan disappearMark(DateTime expires) => WidgetSpan(
      alignment: PlaceholderAlignment.middle,
      child: Padding(
        padding: const EdgeInsetsDirectional.only(start: 6),
        child: Tooltip(
          message: l10n.dsMsgTimer(timeLeft(expires)),
          child: Icon(Icons.timer_outlined, size: 13, semanticLabel: l10n.dsMsg, color: MagnupColors.muted),
        ),
      ),
    );

/// Who may change the timer: either person in a private chat, people who manage the
/// channel in a channel (servers from 2.0 on).
bool canSetDisappear(AccountSession s, Buffer b) {
  if (!s.isMagnup || b.isServer || b.name.startsWith('~')) return false;
  if (!(s.serverInfo?['features'] as List? ?? const []).contains('privacy')) return false;
  // Telsiz clips have their own lifetime (karar 0051 §B), not the disappearing timer.
  if (b.isChannel) return b.joined && b.kind != 'ptt' && s.can(P.manageChannel, b);
  return !s.bots.contains(b.name.toLowerCase());
}

/// Next to the conversation's name while its timer is on.
class DisappearChip extends StatelessWidget {
  const DisappearChip({super.key, required this.session, required this.buffer});
  final AccountSession session;
  final Buffer buffer;

  @override
  Widget build(BuildContext context) {
    final can = canSetDisappear(session, buffer);
    return Tooltip(
      message: '${l10n.dsOnTip(disappearLong(buffer.disappear).toLowerCase())}${can ? ' ${l10n.dsTapChange}' : ''}',
      child: Semantics(
        button: can,
        label: l10n.dsLabel(disappearLong(buffer.disappear)),
        child: InkWell(
          borderRadius: BorderRadius.circular(8),
          onTap: can ? () => showDisappearPicker(context, session, buffer) : null,
          // At least 44 px high so a finger finds it on a phone.
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 44, minWidth: 44),
            child: Padding(
            padding: const EdgeInsets.fromLTRB(8, 4, 8, 4),
            child: Row(mainAxisSize: MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.center, children: [
              Icon(Icons.timer_outlined, size: 15, color: MagnupColors.accent),
              const SizedBox(width: 3),
              Flexible(child: Text(disappearShort(buffer.disappear), maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, color: MagnupColors.accent))),
            ]),
            ),
          ),
        ),
      ),
    );
  }
}

/// Chooses the timer of a conversation.
Future<void> showDisappearPicker(BuildContext context, AccountSession s, Buffer b) async {
  final app = AppScope.of(context);
  await app.loadConvSettings(s.info.id, b.name, force: true);
  if (!context.mounted) return;
  var choice = b.disappear;
  String? error;
  var busy = false;
  await showDialog<void>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) => AlertDialog(
        title: Row(children: [const Icon(Icons.timer_outlined), const SizedBox(width: 10), Expanded(child: Text(l10n.dsTitle))]),
        scrollable: true,
        content: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 420),
          child: SingleChildScrollView(
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(
                b.isChannel
                    ? l10n.dsHelpChannel
                    : l10n.dsHelpDm,
                style: TextStyle(color: MagnupColors.muted, height: 1.4),
              ),
              const SizedBox(height: 8),
              RadioGroup<int>(
                groupValue: choice,
                onChanged: (v) => set(() => choice = v ?? 0),
                child: Column(children: [
                  for (final c in disappearChoices)
                    RadioListTile<int>(
                      value: c,
                      dense: true,
                      contentPadding: EdgeInsets.zero,
                      title: Text(disappearLong(c)),
                    ),
                ]),
              ),
              Text(
                l10n.dsTrust,
                style: TextStyle(fontSize: 12.5, color: MagnupColors.muted, height: 1.35),
              ),
              if (retentionText(b) case final r?) ...[
                const SizedBox(height: 8),
                Text(r, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted, height: 1.35)),
              ],
              if (error != null) ...[
                const SizedBox(height: 10),
                Text(error!, style: TextStyle(color: MagnupColors.danger)),
              ],
            ]),
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
          FilledButton(
            onPressed: busy || choice == b.disappear
                ? null
                : () async {
                    set(() => busy = true);
                    final err = await app.setDisappear(s.info.id, b.name, choice);
                    if (!ctx.mounted) return;
                    if (err == null) {
                      Navigator.pop(ctx);
                    } else {
                      set(() {
                        busy = false;
                        error = err;
                      });
                    }
                  },
            child: Text(l10n.commonSave),
          ),
        ],
      ),
    ),
  );
}

/// "Bu sunucu mesajları 90 gün saklar …" for channel info, or null when kept forever.
String? retentionText(Buffer b) {
  final d = b.retentionDays;
  if (d == null || d <= 0) return null;
  final span = d == 365 ? l10n.durYears(1) : l10n.durDays(d);
  final channel = b.retentionSource == 'channel';
  return channel ? l10n.retentionChannel(span) : l10n.retentionServer(span);
}

/// For channel info: retention and the timer, as short rows.
List<Widget> privacyFacts(BuildContext context, AccountSession s, Buffer b) {
  final app = AppScope.of(context);
  if (b.retentionDays == null) {
    WidgetsBinding.instance.addPostFrameCallback((_) => app.loadConvSettings(s.info.id, b.name));
  }
  final r = retentionText(b);
  Widget row(IconData icon, String title, String text) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 6),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Icon(icon, size: 18, color: MagnupColors.muted),
          const SizedBox(width: 10),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(title, style: const TextStyle(fontWeight: FontWeight.w600)),
              Text(text, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted, height: 1.35)),
            ]),
          ),
        ]),
      );
  return [
    row(Icons.history_toggle_off, l10n.retention, r ?? l10n.retentionForever),
    row(Icons.timer_outlined, l10n.dsTitle,
        b.disappear > 0 ? l10n.dsOnInfo(disappearLong(b.disappear).toLowerCase()) : l10n.dsOffDot),
  ];
}

// ---------------------------------------------------------------- passkeys

/// Does this server offer passkeys (it has a domain and runs 2.0)?
bool serverHasPasskeys(AccountSession s) => (s.serverInfo?['features'] as List? ?? const []).contains('passkeys');

/// Turkish text for a server error about passkeys.
String _passkeyError(MagnupReply r) => switch (r.err['msg'] as String? ?? '') {
      'No passkey for this account' => l10n.pkErrNoPasskey,
      'Passkeys need the server to have a domain name' => l10n.pkErrNoDomain,
      'The passkey could not be verified' => l10n.pkErrVerify,
      'The passkey could not be added' => l10n.pkErrAdd,
      'This passkey is already added' => l10n.pkErrExists,
      'At most 10 passkeys per account' => l10n.pkErrMax,
      'The request expired, start again' || 'The passkey request expired, try again' => l10n.pkErrExpired,
      'Wrong password' => l10n.pkErrWrongPw,
      'Too many passkey requests, try again later' => l10n.pkErrTooMany,
      _ => r.message,
    };

/// Logs in with a passkey (`login`: name or e-mail). With `password` the passkey stands
/// in for the two-step code. Returns an error for the person, or null when logged in
/// (or cancelled: `cancelled` is then true).
/// An empty `login` asks for a nameless login (karar 0050 §F): the phone or browser offers
/// the passkeys it keeps for this server and the passkey names the account.
Future<(String?, bool)> passkeyLogin(AppState app, String accountId, String login, String device, {String? password}) async {
  final b = await app.mreq(accountId, 'auth.passkey.begin', {if (login.isNotEmpty) 'login': login});
  if (!b.ok) return (_passkeyError(b), false);
  final Map<String, dynamic> answer;
  try {
    answer = await passkeyGet((b.r['options'] as Map).cast<String, dynamic>(), serverHost: app.sessions[accountId]?.info.magnup?.host ?? '');
  } on PasskeyCancelled {
    return (null, true);
  } on PasskeyError catch (e) {
    return (e.message, false);
  }
  final r = await app.mreq(accountId, 'auth.login', {
    if (login.isNotEmpty) 'login': login,
    if (password != null) 'password': password,
    'passkey': {'challenge': b.r['challenge'], 'credential': answer},
    'device': device,
  });
  if (r.ok) return (null, false);
  if (r.code == 'expired') return (l10n.pkErrExpired, false);
  // Without a name, an unknown passkey is most likely one deleted from the account.
  if (login.isEmpty && r.code == 'unauthorized') return (l10n.pkErrNotLinked, false);
  return (_passkeyError(r), false);
}

/// Hesabım → Passkey'ler: the list, adding one (password first), removing.
Future<void> showPasskeys(BuildContext context, String accountId) =>
    showDialog<void>(context: context, builder: (_) => _PasskeysDialog(accountId: accountId));

class _PasskeysDialog extends StatefulWidget {
  const _PasskeysDialog({required this.accountId});
  final String accountId;

  @override
  State<_PasskeysDialog> createState() => _PasskeysDialogState();
}

class _PasskeysDialogState extends State<_PasskeysDialog> {
  List<Map<String, dynamic>>? _list;
  bool _available = true;
  String? _error;
  bool _busy = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_list == null) _load();
  }

  Future<void> _load() async {
    final r = await AppScope.of(context).mreq(widget.accountId, 'account.passkey.list', {});
    if (!mounted) return;
    setState(() {
      if (r.ok) {
        _list = [for (final p in (r.r['passkeys'] as List? ?? const [])) (p as Map).cast<String, dynamic>()];
        _available = r.r['available'] != false;
      } else {
        _list = const [];
        _error = r.message;
      }
    });
  }

  Future<void> _add() async {
    final app = AppScope.of(context);
    final pass = TextEditingController();
    final name = TextEditingController(text: plat.isWeb ? l10n.pkBrowser : (plat.isWindows ? l10n.pkWindows : l10n.pkAndroid));
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.pkAdd),
        scrollable: true,
        content: SizedBox(
          width: 380,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(l10n.pkAddHelp,
                style: TextStyle(color: MagnupColors.muted, height: 1.4)),
            const SizedBox(height: 10),
            TextField(controller: pass, obscureText: true, autofocus: true, decoration: InputDecoration(labelText: l10n.srvSaslPassword)),
            TextField(controller: name, decoration: InputDecoration(labelText: l10n.pkName), maxLength: 60),
          ]),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.sideContinue)),
        ],
      ),
    );
    final password = pass.text, label = name.text.trim();
    pass.dispose();
    name.dispose();
    if (ok != true || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    String? err;
    var b = await app.mreq(widget.accountId, 'account.passkey.begin', {'password': password});
    if (b.code == 'totp_required' && mounted) {
      // With two-step login on, adding a passkey asks for its code too (server 4.1).
      final code = await askTotpCode(context);
      if (code != null && code.isNotEmpty) {
        b = await app.mreq(widget.accountId, 'account.passkey.begin', {'password': password, 'code': code});
      }
    }
    if (!b.ok) {
      err = _passkeyError(b);
    } else {
      try {
        final cred = await passkeyCreate((b.r['options'] as Map).cast<String, dynamic>(), serverHost: app.sessions[widget.accountId]?.info.magnup?.host ?? '');
        final f = await app.mreq(widget.accountId, 'account.passkey.finish', {'challenge': b.r['challenge'], 'credential': cred, 'name': label});
        if (!f.ok) err = _passkeyError(f);
      } on PasskeyCancelled {
        err = null;
      } on PasskeyError catch (e) {
        err = e.message;
      }
    }
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = err;
    });
    await _load();
  }

  Future<void> _remove(Map<String, dynamic> p) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.pkRemoveTitle(p['name'])),
        scrollable: true,
        content: Text(l10n.pkRemoveBody),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger), onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonRemove)),
        ],
      ),
    );
    if (ok != true || !mounted) return;
    final r = await AppScope.of(context).mreq(widget.accountId, 'account.passkey.delete', {'id': p['id']});
    if (!r.ok && mounted) setState(() => _error = r.message);
    await _load();
  }

  static String _date(int? ms) {
    if (ms == null) return l10n.pkNeverUsed;
    final d = DateTime.fromMillisecondsSinceEpoch(ms);
    return '${d.day.toString().padLeft(2, '0')}.${d.month.toString().padLeft(2, '0')}.${d.year}';
  }

  @override
  Widget build(BuildContext context) {
    final list = _list;
    final canAdd = passkeysSupported && _available;
    return AlertDialog(
      title: Text(l10n.pkTitle),
      scrollable: true,
      content: SizedBox(
        width: 480,
        child: list == null
            ? const SizedBox(height: 100, child: Center(child: CircularProgressIndicator(strokeWidth: 2)))
            : SingleChildScrollView(
                child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                  Text(
                    l10n.pkIntro,
                    style: TextStyle(color: MagnupColors.muted, height: 1.4),
                  ),
                  const SizedBox(height: 12),
                  if (!_available)
                    _note(Icons.info_outline, l10n.pkErrNoDomain)
                  else if (!passkeysSupported)
                    _note(Icons.info_outline,
                        l10n.pkCantAddHere),
                  if (list.isEmpty && _available)
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 12),
                      child: Text(l10n.pkNone, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)),
                    ),
                  for (final p in list)
                    ListTile(
                      contentPadding: EdgeInsets.zero,
                      leading: const Icon(Icons.key_rounded),
                      title: Text('${p['name']}', maxLines: 1, overflow: TextOverflow.ellipsis),
                      subtitle: Text(l10n.pkAddedUsed(_date((p['created'] as num?)?.toInt()), _date((p['last_used'] as num?)?.toInt()))),
                      trailing: IconButton(tooltip: l10n.commonRemove, icon: Icon(Icons.delete_outline, color: MagnupColors.danger), onPressed: () => _remove(p)),
                    ),
                  if (_error != null) Padding(padding: const EdgeInsets.only(top: 8), child: Text(_error!, style: TextStyle(color: MagnupColors.danger))),
                ]),
              ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose)),
        if (canAdd)
          FilledButton.icon(
            onPressed: _busy ? null : _add,
            icon: _busy ? const SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2)) : const Icon(Icons.add, size: 18),
            label: Text(l10n.pkAdd),
          ),
      ],
    );
  }

  Widget _note(IconData icon, String text) => Container(
        padding: const EdgeInsets.all(10),
        margin: const EdgeInsets.only(bottom: 8),
        decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(10)),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Icon(icon, size: 18, color: MagnupColors.muted),
          const SizedBox(width: 8),
          Expanded(child: Text(text, style: const TextStyle(height: 1.35))),
        ]),
      );
}

// ---------------------------------------------------------------- QR safety numbers (Android)

/// Can this device scan QR codes with its camera?
bool get canScanQr => plat.isAndroid && !plat.isWeb;

/// Opens the camera and reads the other person's safety-number QR code. Returns what it
/// read, or null when closed.
Future<String?> scanSafetyQr(BuildContext context) => Navigator.of(context).push<String>(
      MaterialPageRoute(fullscreenDialog: true, builder: (_) => const _QrScanPage()),
    );

class _QrScanPage extends StatefulWidget {
  const _QrScanPage();

  @override
  State<_QrScanPage> createState() => _QrScanPageState();
}

class _QrScanPageState extends State<_QrScanPage> {
  final _controller = MobileScannerController(formats: const [BarcodeFormat.qrCode], detectionSpeed: DetectionSpeed.noDuplicates);
  bool _done = false;

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: Colors.black,
      appBar: AppBar(backgroundColor: Colors.black, foregroundColor: Colors.white, title: Text(l10n.e2eeScanQr)),
      body: SafeArea(
        child: Stack(children: [
          MobileScanner(
            controller: _controller,
            onDetect: (capture) {
              final v = capture.barcodes.map((b) => b.rawValue).whereType<String>().firstOrNull;
              if (v == null || _done) return;
              _done = true;
              Navigator.pop(context, v);
            },
            errorBuilder: (context, error) => Center(
              child: Padding(
                padding: const EdgeInsets.all(24),
                child: Text(
                  error.errorCode == MobileScannerErrorCode.permissionDenied
                      ? l10n.camNoPermission
                      : l10n.camFailed,
                  textAlign: TextAlign.center,
                  style: const TextStyle(color: Colors.white, height: 1.4),
                ),
              ),
            ),
          ),
          Center(
            child: Container(
              width: 240,
              height: 240,
              decoration: BoxDecoration(border: Border.all(color: Colors.white, width: 3), borderRadius: BorderRadius.circular(20)),
            ),
          ),
          PositionedDirectional(
            start: 24,
            end: 24,
            bottom: 32,
            child: Text(
              l10n.qrScanHelp,
              textAlign: TextAlign.center,
              style: const TextStyle(color: Colors.white, fontSize: 15, height: 1.4),
            ),
          ),
        ]),
      ),
    );
  }
}
