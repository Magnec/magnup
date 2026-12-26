// End-to-end encryption in the app (karar 0043): the lock in private chats, the banner
// that asks to set it up or to unlock it on this device, the passphrase windows, and the
// settings section.

import 'package:flutter/material.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../core/app_state.dart';
import '../core/e2ee.dart';
import '../core/models.dart';
import 'messages.dart' show dayLabel;
import 'privacy_ui.dart' show canScanQr, scanSafetyQr;
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

/// The lock next to a private chat's name; a tap shows the details and the safety
/// number.
class E2eeLock extends StatelessWidget {
  const E2eeLock({super.key, required this.session, required this.buffer});
  final AccountSession session;
  final Buffer buffer;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final st = app.e2ee.of(session.info.id).status;
    if (st == E2eeStatus.ready && buffer.encrypted == null) {
      WidgetsBinding.instance.addPostFrameCallback((_) => app.e2eeCheckBuffer(session.info.id, buffer.name));
    }
    final on = buffer.encrypted;
    if (on == null) return const SizedBox.shrink();
    final verified = on && app.e2ee.isVerified(session.info.id, buffer.name);
    return Tooltip(
      message: !on
          ? l10n.e2eePeerOff(buffer.name)
          : buffer.e2eeMode == 2
              ? l10n.e2eeOnPfs
              : l10n.e2eeOnV1,
      child: Semantics(
        button: true,
        label: l10n.e2eeDetails,
        child: InkWell(
          borderRadius: BorderRadius.circular(8),
          onTap: () => showE2eeInfo(context, session, buffer),
          // At least 44 px so a finger finds it.
          child: Container(
            constraints: const BoxConstraints(minWidth: 44, minHeight: 44),
            alignment: Alignment.center,
            padding: const EdgeInsets.symmetric(horizontal: 4),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              Icon(on ? Icons.lock_rounded : Icons.lock_open_rounded, size: 15, color: on ? MagnupColors.online : MagnupColors.muted),
              if (verified) Icon(Icons.verified_rounded, size: 14, color: MagnupColors.online),
            ]),
          ),
        ),
      ),
    );
  }
}

/// A private chat's encryption: which scheme, who verified, the safety number.
Future<void> showE2eeInfo(BuildContext context, AccountSession session, Buffer buffer) async {
  final app = AppScope.of(context);
  final id = session.info.id;
  await app.e2eeCheckBuffer(id, buffer.name);
  if (!context.mounted) return;
  final mode = buffer.encrypted == true ? buffer.e2eeMode : 0;
  final verified = app.e2ee.isVerified(id, buffer.name);
  await showDialog<void>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Row(children: [
        Icon(mode > 0 ? Icons.lock_rounded : Icons.lock_open_rounded, color: mode > 0 ? MagnupColors.online : MagnupColors.muted),
        const SizedBox(width: 10),
        Expanded(child: Text(l10n.e2eeTitle)),
      ]),
      scrollable: true,
      content: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 440),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(switch (mode) {
            2 => l10n.e2eeInfoPfs,
            1 => l10n.e2eeInfoV1(buffer.name),
            _ => app.e2ee.of(id).status == E2eeStatus.ready
                ? l10n.e2eePeerOff(buffer.name)
                : l10n.e2eeOffHere,
          }, style: const TextStyle(height: 1.4)),
          if (mode > 0) ...[
            const SizedBox(height: 14),
            Row(children: [
              Icon(verified ? Icons.verified_rounded : Icons.help_outline_rounded, size: 18, color: verified ? MagnupColors.online : MagnupColors.muted),
              const SizedBox(width: 8),
              Expanded(
                child: Text(verified ? l10n.e2eeVerified : l10n.e2eeNotVerified,
                    style: TextStyle(color: verified ? MagnupColors.online : MagnupColors.muted)),
              ),
            ]),
          ],
        ]),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonClose)),
        if (mode > 0)
          FilledButton(
            onPressed: () {
              Navigator.pop(ctx);
              showSafetyNumber(context, session, buffer);
            },
            child: Text(l10n.e2eeSafetyNumber),
          ),
      ],
    ),
  );
}

/// The safety number of two people: 60 digits and a QR code to compare (karar 0047 §7).
Future<void> showSafetyNumber(BuildContext context, AccountSession session, Buffer buffer) async {
  final app = AppScope.of(context);
  final id = session.info.id;
  final number = await app.e2ee.safetyNumber(id, buffer.name);
  if (!context.mounted) return;
  if (number == null) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.e2eeSafetyNeedsBoth)));
    return;
  }
  final code = app.e2ee.safetyCode(id, buffer.name) ?? number;
  final groups = [for (var i = 0; i < 60; i += 5) number.substring(i, i + 5)];
  await showDialog<void>(
    context: context,
    builder: (ctx) => StatefulBuilder(builder: (ctx, setState) {
      final verified = app.e2ee.isVerified(id, buffer.name);
      return AlertDialog(
        title: Text(l10n.e2eeSafetyWith(buffer.name)),
        content: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 420),
          child: SingleChildScrollView(
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              Container(
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(color: Colors.white, borderRadius: BorderRadius.circular(12)),
                child: QrImageView(data: code, size: 170, backgroundColor: Colors.white, semanticsLabel: l10n.e2eeSafetyQr),
              ),
              const SizedBox(height: 16),
              Semantics(
                label: l10n.e2eeSafetyLabel(groups.join(' ')),
                // Three rows of four groups, as Signal shows it.
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 340),
                  child: Wrap(
                  alignment: WrapAlignment.center,
                  spacing: 14,
                  runSpacing: 8,
                  children: [
                    for (final g in groups)
                      Text(g, style: TextStyle(fontFamily: 'JetBrainsMono', fontSize: 18, letterSpacing: 1.5, color: MagnupColors.text, fontWeight: FontWeight.w600)),
                  ],
                  ),
                ),
              ),
              const SizedBox(height: 16),
              Text(
                (canScanQr ? l10n.e2eeSafetyHelpQr : l10n.e2eeSafetyHelp)(L10n.isTurkish ? '${buffer.name} ${_deDa(buffer.name)}' : buffer.name),
                style: TextStyle(fontSize: 13, color: MagnupColors.muted, height: 1.4),
              ),
              if (verified) ...[
                const SizedBox(height: 12),
                Row(mainAxisAlignment: MainAxisAlignment.center, children: [
                  Icon(Icons.verified_rounded, color: MagnupColors.online, size: 20),
                  const SizedBox(width: 6),
                  Text(l10n.e2eeVerifiedShort, style: TextStyle(color: MagnupColors.online, fontWeight: FontWeight.w700)),
                ]),
              ],
            ]),
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonClose)),
          // Android: read the other screen's QR code with the camera (karar 0048 §G).
          if (canScanQr && !verified)
            TextButton.icon(
              icon: const Icon(Icons.qr_code_scanner_rounded, size: 18),
              onPressed: () async {
                final scanned = await scanSafetyQr(ctx);
                if (scanned == null || !ctx.mounted) return;
                final match = app.e2ee.checkSafetyCode(id, buffer.name, scanned);
                if (match == true) {
                  await app.e2ee.setVerified(id, buffer.name, true);
                  buffer.identityWarning = false;
                  setState(() {});
                  app.changed();
                }
                if (!ctx.mounted) return;
                await showDialog<void>(
                  context: ctx,
                  builder: (c2) => AlertDialog(
                    icon: Icon(match == true ? Icons.verified_rounded : Icons.gpp_bad_outlined, color: match == true ? MagnupColors.online : MagnupColors.danger, size: 36),
                    title: Text(switch (match) {
                      true => l10n.e2eeMatch,
                      false => l10n.e2eeNoMatch,
                      null => l10n.e2eeNotCode,
                    }),
                    content: Text(switch (match) {
                      true => l10n.e2eeMatchBody(buffer.name),
                      false => l10n.e2eeNoMatchBody,
                      null => l10n.e2eeScanHelp,
                    }),
                    actions: [TextButton(onPressed: () => Navigator.pop(c2), child: Text(l10n.commonOk))],
                  ),
                );
              },
              label: Text(l10n.e2eeScanQr),
            ),
          if (verified)
            TextButton(
              onPressed: () async {
                await app.e2ee.setVerified(id, buffer.name, false);
                setState(() {});
                app.changed();
              },
              child: Text(l10n.e2eeUnverify),
            )
          else
            FilledButton.icon(
              icon: const Icon(Icons.verified_rounded, size: 18),
              onPressed: () async {
                await app.e2ee.setVerified(id, buffer.name, true);
                buffer.identityWarning = false;
                setState(() {});
                app.changed();
              },
              label: Text(l10n.e2eeMarkVerified),
            ),
        ],
      );
    }),
  );
}

// ------------------------------------------------------------------ encrypted channels (4.2)

/// Whether this person may turn on end-to-end encryption in a channel: a manager of a
/// private text channel on a 4.2 server (karar 0061 §B).
bool canEnableChannelE2ee(AccountSession s, Buffer b) =>
    s.isMagnup &&
    b.isChannel &&
    b.joined &&
    b.private &&
    b.kind == 'text' &&
    b.e2eeChannel == null &&
    s.can(P.manageChannel, b) &&
    (s.serverInfo?['features'] as List? ?? const []).contains('e2ee_channels');

/// The lock next to an encrypted channel's name.
class E2eeChannelLock extends StatelessWidget {
  const E2eeChannelLock({super.key, required this.session, required this.buffer});
  final AccountSession session;
  final Buffer buffer;

  @override
  Widget build(BuildContext context) {
    if (buffer.e2eeChannel == null) return const SizedBox.shrink();
    final ready = AppScope.of(context).e2ee.of(session.info.id).status == E2eeStatus.ready;
    // The server no longer reports what this device saw: a warning, not a lock.
    final down = buffer.e2eeDowngraded;
    return Tooltip(
      message: down ? l10n.e2eeChServerDowngrade : l10n.e2eeChOn,
      child: Semantics(
        button: true,
        label: down ? l10n.e2eeChServerDowngrade : l10n.e2eeChOn,
        child: InkWell(
          borderRadius: BorderRadius.circular(8),
          onTap: () => showChannelE2eeInfo(context, session, buffer),
          // At least 44 px, like the timer chip beside it, so a finger finds it.
          child: ConstrainedBox(
            constraints: const BoxConstraints(minWidth: 44, minHeight: 44),
            // Its own size, not the whole line's (as a Container's alignment would take).
            child: Center(
              widthFactor: 1,
              heightFactor: 1,
              child: down
                ? Icon(Icons.gpp_maybe_rounded, size: 16, color: MagnupColors.danger)
                : Icon(Icons.lock_rounded, size: 15, color: ready ? MagnupColors.online : MagnupColors.muted),
            ),
          ),
        ),
      ),
    );
  }
}

/// Asks a manager to confirm, with what it means, then turns it on for good.
Future<void> showChannelE2eeEnable(BuildContext context, AccountSession session, Buffer buffer) async {
  final app = AppScope.of(context);
  final ok = await showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Row(children: [
        Icon(Icons.lock_rounded, color: MagnupColors.online),
        const SizedBox(width: 10),
        Expanded(child: Text(l10n.e2eeChTurnOnTitle(buffer.name))),
      ]),
      scrollable: true,
      content: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 480),
        child: SingleChildScrollView(child: Text(l10n.e2eeChTurnOnBody, style: const TextStyle(height: 1.45))),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
        FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.e2eeChTurnOnConfirm)),
      ],
    ),
  );
  if (ok != true) return;
  final err = await app.enableChannelE2ee(session.info.id, buffer.name);
  if (!context.mounted) return;
  ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.e2eeChTurnedOn(buffer.name))));
}

/// An encrypted channel's details: what is protected, who cannot read it yet, and the
/// members' safety numbers.
Future<void> showChannelE2eeInfo(BuildContext context, AccountSession session, Buffer buffer) async {
  final app = AppScope.of(context);
  final id = session.info.id;
  final info = buffer.e2eeChannel;
  if (info == null) return;
  final me = (session.nick ?? '').toLowerCase();
  final members = [for (final m in buffer.members) if (m.nick.toLowerCase() != me) m.nick]..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
  final since = (info['since'] as num?)?.toInt() ?? 0;
  final unreadable = app.channelE2eeUnreadable(id, buffer.name);
  await showDialog<void>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Row(children: [
        Icon(Icons.lock_rounded, color: MagnupColors.online),
        const SizedBox(width: 10),
        Expanded(child: Text(l10n.e2eeChOn)),
      ]),
      scrollable: true,
      content: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 460, maxHeight: 520),
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            if (buffer.e2eeDowngraded) ...[
              Text(l10n.e2eeChServerDowngrade, style: TextStyle(color: MagnupColors.danger, fontWeight: FontWeight.w600, height: 1.4)),
              const SizedBox(height: 10),
            ],
            Text(l10n.e2eeChInfo, style: const TextStyle(height: 1.4)),
            if (since > 0) ...[
              const SizedBox(height: 10),
              Text(l10n.e2eeChSince(info['by'] ?? '', dayLabel(DateTime.fromMillisecondsSinceEpoch(since))),
                  style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
            ],
            const SizedBox(height: 12),
            FutureBuilder<List<String>?>(
              future: unreadable,
              builder: (_, snap) {
                final list = snap.data;
                if (list == null) return const SizedBox.shrink();
                return Text(list.isEmpty ? l10n.e2eeChAllCanRead : l10n.e2eeChUnreadable(list.join(', ')),
                    style: TextStyle(color: list.isEmpty ? MagnupColors.online : MagnupColors.muted));
              },
            ),
            if (members.isNotEmpty) ...[
              const SizedBox(height: 14),
              Text(l10n.e2eeChMembers, style: const TextStyle(fontWeight: FontWeight.w700)),
              const SizedBox(height: 4),
              for (final m in members)
                ListTile(
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                  leading: Icon(app.e2ee.isVerified(id, m) ? Icons.verified_rounded : Icons.person_outline,
                      size: 20, color: app.e2ee.isVerified(id, m) ? MagnupColors.online : MagnupColors.muted),
                  title: Text(m),
                  subtitle: app.e2ee.isVerified(id, m) ? Text(l10n.e2eeChMemberVerified) : null,
                  // An icon button: the name and the state keep the width on a phone.
                  trailing: IconButton(
                    tooltip: l10n.e2eeSafetyNumber,
                    onPressed: () => showSafetyNumber(ctx, session, session.find(m) ?? Buffer(m)),
                    icon: const Icon(Icons.pin_outlined),
                  ),
                ),
            ],
          ]),
        ),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonClose))],
    ),
  );
}

/// In a private chat whose verified safety number changed.
class E2eeIdentityBanner extends StatelessWidget {
  const E2eeIdentityBanner({super.key, required this.session, required this.buffer});
  final AccountSession session;
  final Buffer buffer;

  @override
  Widget build(BuildContext context) {
    if (!buffer.identityWarning) return const SizedBox.shrink();
    final app = AppScope.of(context);
    final text = Text(
      l10n.e2eeKeyChanged(buffer.name),
      style: const TextStyle(fontSize: 13),
    );
    final buttons = [
      TextButton(
        onPressed: () {
          buffer.identityWarning = false;
          app.changed();
        },
        child: Text(l10n.commonClose),
      ),
      FilledButton(onPressed: () => showSafetyNumber(context, session, buffer), child: Text(l10n.e2eeCompare)),
    ];
    final icon = Icon(Icons.warning_amber_rounded, size: 22, color: MagnupColors.warning);
    return Container(
      margin: const EdgeInsets.fromLTRB(12, 8, 12, 0),
      padding: const EdgeInsetsDirectional.fromSTEB(14, 10, 8, 10),
      decoration: BoxDecoration(
        color: MagnupColors.warning.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: MagnupColors.warning.withValues(alpha: 0.5)),
      ),
      // On a phone the buttons go under the text, so the text keeps its width.
      child: LayoutBuilder(
        builder: (ctx, c) => c.maxWidth < 560
            ? Column(crossAxisAlignment: CrossAxisAlignment.end, children: [
                Row(crossAxisAlignment: CrossAxisAlignment.start, children: [icon, const SizedBox(width: 10), Expanded(child: text)]),
                const SizedBox(height: 6),
                Row(mainAxisAlignment: MainAxisAlignment.end, children: buttons),
              ])
            : Row(children: [icon, const SizedBox(width: 10), Expanded(child: text), ...buttons]),
      ),
    );
  }
}

/// Above a private chat: set up encryption, or unlock it on this device.
class E2eeBanner extends StatelessWidget {
  const E2eeBanner({super.key, required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final id = session.info.id;
    final st = app.e2ee.of(id).status;
    final (icon, text, action) = switch (st) {
      E2eeStatus.off when !app.e2eeSkipped.contains(id) => (
          Icons.lock_outline_rounded,
          l10n.e2eeBannerOff,
          l10n.e2eeTurnOn,
        ),
      E2eeStatus.locked => (
          Icons.key_rounded,
          l10n.e2eeBannerLocked,
          l10n.e2eeUnlock,
        ),
      _ => (null, '', ''),
    };
    if (icon == null) return const SizedBox.shrink();
    return Container(
      margin: const EdgeInsets.fromLTRB(12, 8, 12, 0),
      padding: const EdgeInsetsDirectional.fromSTEB(14, 10, 8, 10),
      decoration: BoxDecoration(
        color: MagnupColors.accent.withValues(alpha: 0.1),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: MagnupColors.accent.withValues(alpha: 0.35)),
      ),
      child: Row(children: [
        Icon(icon, size: 20, color: MagnupColors.accent),
        const SizedBox(width: 10),
        Expanded(child: Text(text, style: const TextStyle(fontSize: 13))),
        if (st == E2eeStatus.off) TextButton(onPressed: () => app.e2eeSkip(id), child: Text(l10n.e2eeNotNow)),
        FilledButton(
          onPressed: () => st == E2eeStatus.locked ? showE2eeUnlock(context, id) : showE2eeSetup(context, id),
          child: Text(action),
        ),
      ]),
    );
  }
}

/// Choose a recovery passphrase and turn encryption on. With `replace`, a forgotten
/// passphrase's key is replaced (old encrypted messages are lost).
Future<void> showE2eeSetup(BuildContext context, String accountId, {bool replace = false, bool change = false}) async {
  final app = AppScope.of(context);
  final p1 = TextEditingController(), p2 = TextEditingController(), pw = TextEditingController();
  String? error;
  var busy = false;
  await showDialog<void>(
    context: context,
    barrierDismissible: false,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) => AlertDialog(
        title: Text(change ? l10n.e2eeChangePass : (replace ? l10n.e2eeNewKey : l10n.e2eeEncryptDms)),
        scrollable: true,
        content: SizedBox(
          width: 440,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(
              change
                  ? l10n.e2eeChangeHelp
                  : replace
                      ? l10n.e2eeReplaceHelp
                      : l10n.e2eeSetupHelp,
              style: TextStyle(color: MagnupColors.muted, fontSize: 13),
            ),
            const SizedBox(height: 14),
            TextField(controller: p1, obscureText: true, autofocus: true, decoration: InputDecoration(labelText: l10n.e2eePass10)),
            const SizedBox(height: 8),
            TextField(controller: p2, obscureText: true, decoration: InputDecoration(labelText: l10n.e2eePassAgain)),
            // Since 4.1 the server asks the account password before a key is replaced.
            if (replace) ...[
              const SizedBox(height: 8),
              TextField(
                key: const ValueKey('e2ee-account-password'),
                controller: pw,
                obscureText: true,
                decoration: InputDecoration(labelText: l10n.accPasswordLabel),
              ),
            ],
            const SizedBox(height: 12),
            Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Icon(Icons.warning_amber_rounded, size: 18, color: MagnupColors.warning),
              const SizedBox(width: 8),
              Expanded(
                child: Text(l10n.e2eeForgetWarn,
                    style: TextStyle(fontSize: 12, color: MagnupColors.warning)),
              ),
            ]),
            if (error != null) ...[const SizedBox(height: 10), Text(error!, style: TextStyle(color: MagnupColors.danger))],
          ]),
        ),
        actions: [
          TextButton(onPressed: busy ? null : () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
          FilledButton(
            // A new key loses the old encrypted messages for good: it looks dangerous.
            style: replace ? FilledButton.styleFrom(backgroundColor: MagnupColors.danger, foregroundColor: Colors.white) : null,
            onPressed: busy
                ? null
                : () async {
                    if (p1.text.length < 10) return set(() => error = l10n.e2eeMin10);
                    if (p1.text != p2.text) return set(() => error = l10n.e2eeMismatch);
                    if (replace && !change && pw.text.isEmpty) return set(() => error = l10n.errPasswordRequired);
                    set(() {
                      busy = true;
                      error = null;
                    });
                    final err = change ? await app.e2ee.changePassphrase(accountId, p1.text) : await app.e2eeSetUp(accountId, p1.text, replace: replace, password: replace ? pw.text : null);
                    if (!ctx.mounted) return;
                    if (err != null) return set(() {
                      busy = false;
                      error = err;
                    });
                    Navigator.pop(ctx);
                    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(change ? l10n.e2eePassChanged : l10n.e2eeOn)));
                  },
            child: busy ? const SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2)) : Text(change ? l10n.commonReplace : (replace ? l10n.e2eeCreateKey : l10n.e2eeTurnOn)),
          ),
        ],
      ),
    ),
  );
  p1.dispose();
  p2.dispose();
  pw.dispose();
}

/// Open this device's key with the recovery passphrase.
Future<void> showE2eeUnlock(BuildContext context, String accountId) async {
  final app = AppScope.of(context);
  final p = TextEditingController();
  String? error;
  var busy = false;
  await showDialog<void>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) {
        Future<void> go() async {
          set(() {
            busy = true;
            error = null;
          });
          final ok = await app.e2eeUnlock(accountId, p.text);
          if (!ctx.mounted) return;
          if (!ok) return set(() {
            busy = false;
            error = l10n.e2eeWrongPass;
          });
          Navigator.pop(ctx);
        }

        return AlertDialog(
          title: Text(l10n.e2eeUnlockTitle),
          scrollable: true,
          content: SizedBox(
            width: 420,
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(l10n.e2eeUnlockHelp,
                  style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
              const SizedBox(height: 14),
              TextField(controller: p, obscureText: true, autofocus: true, decoration: InputDecoration(labelText: l10n.e2eePass), onSubmitted: (_) => busy ? null : go()),
              if (error != null) ...[const SizedBox(height: 10), Text(error!, style: TextStyle(color: MagnupColors.danger))],
              const SizedBox(height: 22),
              const Divider(height: 1),
              const SizedBox(height: 12),
              Text(l10n.e2eeForgotHelp,
                  style: TextStyle(color: MagnupColors.text.withValues(alpha: 0.85), fontSize: 12.5)),
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: TextButton.icon(
                  style: TextButton.styleFrom(foregroundColor: MagnupColors.danger, padding: const EdgeInsets.symmetric(horizontal: 4)),
                  onPressed: busy
                      ? null
                      : () async {
                          Navigator.pop(ctx);
                          await showE2eeSetup(context, accountId, replace: true);
                        },
                  icon: const Icon(Icons.key_off_outlined, size: 18),
                  label: Text(l10n.e2eeForgot),
                ),
              ),
            ]),
          ),
          actions: [
            TextButton(onPressed: busy ? null : () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
            FilledButton(
              onPressed: busy ? null : go,
              child: busy
                  ? Row(mainAxisSize: MainAxisSize.min, children: [
                      const SizedBox(width: 16, height: 16, child: const CircularProgressIndicator(strokeWidth: 2)),
                      const SizedBox(width: 10),
                      Text(l10n.e2eeOpening),
                    ])
                  : Text(l10n.e2eeUnlock),
            ),
          ],
        );
      },
    ),
  );
  p.dispose();
}

/// Settings: each Magnup account's encryption.
class E2eeSettings extends StatelessWidget {
  const E2eeSettings({super.key});

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final accounts = app.sessions.values.where((s) => s.isMagnup && app.e2ee.of(s.info.id).status != E2eeStatus.unknown).toList();
    if (accounts.isEmpty) {
      return Text(l10n.e2eeConnectFirst, style: TextStyle(color: MagnupColors.muted));
    }
    return Column(children: [
      for (final s in accounts)
        Builder(builder: (context) {
          final st = app.e2ee.of(s.info.id).status;
          final (label, color) = switch (st) {
            E2eeStatus.ready => (l10n.e2eeStatusOn, MagnupColors.online),
            E2eeStatus.locked => (l10n.e2eeLockedHere, MagnupColors.warning),
            _ => (l10n.dsOff, MagnupColors.muted),
          };
          final acc = app.e2ee.of(s.info.id);
          return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            ListTile(
              contentPadding: EdgeInsets.zero,
              leading: Icon(st == E2eeStatus.ready ? Icons.lock_rounded : Icons.lock_open_rounded, color: color),
              title: Text('${s.info.name} · ${s.nick ?? ''}'),
              subtitle: Text(label, style: TextStyle(color: color)),
              trailing: switch (st) {
                E2eeStatus.ready => TextButton(onPressed: () => showE2eeSetup(context, s.info.id, change: true), child: Text(l10n.e2eeChangePass)),
                E2eeStatus.locked => FilledButton(onPressed: () => showE2eeUnlock(context, s.info.id), child: Text(l10n.e2eeUnlock)),
                _ => FilledButton(onPressed: () => showE2eeSetup(context, s.info.id), child: Text(l10n.tfaTurnOn)),
              },
            ),
            if (st == E2eeStatus.ready && acc.device != null) ...[
              SwitchListTile(
                contentPadding: const EdgeInsetsDirectional.only(start: 56),
                title: Text(l10n.e2eeBackup),
                subtitle: Text(l10n.e2eeBackupSub),
                value: acc.historyBackup,
                onChanged: (v) async {
                  await app.e2ee.setHistoryBackup(s.info.id, v);
                  app.changed();
                },
              ),
              Padding(
                padding: const EdgeInsetsDirectional.only(start: 56, bottom: 8),
                child: _RestoreButton(accountId: s.info.id),
              ),
            ],
          ]);
        }),
    ]);
  }
}

class _RestoreButton extends StatefulWidget {
  const _RestoreButton({required this.accountId});
  final String accountId;

  @override
  State<_RestoreButton> createState() => _RestoreButtonState();
}

class _RestoreButtonState extends State<_RestoreButton> {
  bool _busy = false;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    return OutlinedButton.icon(
      icon: _busy ? const SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2)) : const Icon(Icons.history_rounded, size: 18),
      label: Text(_busy ? l10n.e2eeRestoring : l10n.e2eeRestore),
      onPressed: _busy
          ? null
          : () async {
              setState(() => _busy = true);
              final n = await app.e2eeRestore(widget.accountId);
              if (!mounted) return;
              setState(() => _busy = false);
              ScaffoldMessenger.of(context).showSnackBar(SnackBar(
                  content: Text(n == null
                      ? l10n.e2eeRestoreFailed
                      : n == 0
                          ? l10n.e2eeRestoreNone
                          : l10n.e2eeRestored(n))));
            },
    );
  }
}

/// Turkish only: the "de/da" (also) after a name: "Ece de", "Bora da".
// i18n-ignore-start
String _deDa(String name) {
  for (final ch in name.toLowerCase().split('').reversed) {
    if ('aıou'.contains(ch)) return 'da';
    if ('eiöü'.contains(ch)) return 'de';
  }
  return 'de';
}
// i18n-ignore-end
