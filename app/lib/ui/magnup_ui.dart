// Magnup servers: choosing the server type, adding a Magnup server, and the
// login / register / verify / forgot-password screens (karar 0032).

import 'dart:async';

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import '../core/plat/plat.dart' as plat;
import 'brand.dart';
import 'account_ui.dart';
import '../core/passkey.dart' show passkeysSupported;
import 'privacy_ui.dart' show passkeyLogin, serverHasPasskeys;
import 'discover_page.dart';
import 'scope.dart';
import 'server_brand.dart';
import 'theme.dart';
import '../l10n/l10n.dart';
import 'guest_ui.dart';
import 'table_link.dart';

/// First step of "Sunucu ekle": Magnup server or classic IRC network.
Future<String?> chooseServerKind(BuildContext context) {
  return showDialog<String>(
    context: context,
    builder: (ctx) {
      Widget card(String kind, IconData icon, String title, String body, {bool recommended = false}) => InkWell(
            borderRadius: BorderRadius.circular(14),
            onTap: () => Navigator.pop(ctx, kind),
            child: Container(
              padding: const EdgeInsets.all(16),
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(14),
                border: Border.all(color: recommended ? MagnupColors.accent : MagnupColors.border, width: recommended ? 1.6 : 1),
                color: recommended ? MagnupColors.accent.withValues(alpha: 0.06) : null,
              ),
              child: Row(children: [
                Container(
                  width: 44,
                  height: 44,
                  decoration: BoxDecoration(color: MagnupColors.accent.withValues(alpha: 0.13), borderRadius: BorderRadius.circular(12)),
                  child: Icon(icon, color: MagnupColors.accent, size: 23),
                ),
                const SizedBox(width: 14),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Wrap(spacing: 8, runSpacing: 4, crossAxisAlignment: WrapCrossAlignment.center, children: [
                      Text(title, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700)),
                      if (recommended)
                        Container(
                          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
                          decoration: BoxDecoration(color: MagnupColors.accent, borderRadius: BorderRadius.circular(20)),
                          child: Text(l10n.addRecommended, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.onAccent, fontSize: 11, fontWeight: FontWeight.w700)),
                        ),
                    ]),
                    const SizedBox(height: 4),
                    Text(body, style: TextStyle(color: MagnupColors.muted, fontSize: 13, height: 1.35)),
                  ]),
                ),
                const SizedBox(width: 8),
                Icon(Icons.chevron_right, color: MagnupColors.muted),
              ]),
            ),
          );
      return AlertDialog(
        title: Text(l10n.railAddServer),
        scrollable: true,
        content: SizedBox(width: 460, child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          card('magnup', Icons.forum_rounded, l10n.addMagnupServer,
              l10n.addMagnupSub,
              recommended: true),
          const SizedBox(height: 10),
          card('irc', Icons.tag_rounded, l10n.railIrcNetwork, l10n.addIrcSub),
          const SizedBox(height: 10),
          card('discover', Icons.explore_outlined, l10n.discTitle, l10n.addDiscoverSub),
        ])),
        actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel))],
      );
    },
  );
}

Future<void> showMagnupAddDialog(BuildContext context) {
  return showDialog<void>(context: context, builder: (_) => const _MagnupAddDialog());
}

class _MagnupAddDialog extends StatefulWidget {
  const _MagnupAddDialog();
  @override
  State<_MagnupAddDialog> createState() => _MagnupAddDialogState();
}

class _MagnupAddDialogState extends State<_MagnupAddDialog> {
  final _server = TextEditingController(text: 'chat.magnup.com');
  bool _saving = false;
  String? _error;

  Future<void> _add() async {
    final app = AppScope.of(context);
    final addr = _server.text.trim();
    if (addr.isEmpty || addr.contains(' ')) {
      setState(() => _error = l10n.addEnterAddress);
      return;
    }
    final normalized = MagnupSettings.normalize(addr);
    final dup = app.sessions.values.any((s) => s.isMagnup && s.info.magnup!.server == normalized);
    if (dup) {
      setState(() => _error = l10n.addAlready);
      return;
    }
    setState(() => _saving = true);
    final err = await app.addMagnupAccount(addr);
    if (!mounted) return;
    if (err != null) {
      setState(() {
        _saving = false;
        _error = err;
      });
      return;
    }
    Navigator.pop(context);
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Text(l10n.addMagnupTitle),
      scrollable: true,
      content: SizedBox(
        width: 420,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          TextField(
            controller: _server,
            autofocus: true,
            decoration: InputDecoration(labelText: l10n.srvHost, hintText: 'chat.magnup.com'),
            onSubmitted: (_) => _add(),
          ),
          const SizedBox(height: 10),
          Text(l10n.addNextStep,
              style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
          const SizedBox(height: 6),
          TextButton.icon(
            style: TextButton.styleFrom(padding: EdgeInsets.zero),
            onPressed: () {
              Navigator.pop(context);
              showDiscoverPage(context);
            },
            icon: const Icon(Icons.explore_outlined, size: 18),
            label: Text(l10n.addDontKnow),
          ),
          if (_error != null) ...[
            const SizedBox(height: 10),
            Text(_error!, style: TextStyle(color: MagnupColors.danger)),
          ],
        ]),
      ),
      actions: [
        TextButton(onPressed: _saving ? null : () => Navigator.pop(context), child: Text(l10n.commonCancel)),
        FilledButton(onPressed: _saving ? null : _add, child: Text(_saving ? l10n.addAdding : l10n.sideContinue)),
      ],
    );
  }
}

/// Editing a Magnup server: its name in the list, auto-connect, log out, remove.
Future<void> showMagnupEditDialog(BuildContext context, AccountSession s) {
  return showDialog<void>(context: context, builder: (_) => _MagnupEditDialog(s));
}

class _MagnupEditDialog extends StatefulWidget {
  const _MagnupEditDialog(this.s);
  final AccountSession s;
  @override
  State<_MagnupEditDialog> createState() => _MagnupEditDialogState();
}

class _MagnupEditDialogState extends State<_MagnupEditDialog> {
  late final _name = TextEditingController(text: widget.s.info.name);
  late bool _auto = widget.s.info.autoconnect;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = widget.s;
    return AlertDialog(
      title: Text(l10n.addMagnupServer),
      scrollable: true,
      content: SizedBox(
        width: 420,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(s.info.magnup!.server, style: TextStyle(color: MagnupColors.muted)),
          if ((s.nick ?? '').isNotEmpty) ...[
            const SizedBox(height: 4),
            Text('${l10n.accAccount(s.nick)}${s.isAdmin ? ' · ${s.serverRole == 'owner' ? l10n.accOwner : l10n.accAdmin}' : ''}',
                style: TextStyle(color: MagnupColors.muted)),
          ],
          const SizedBox(height: 14),
          TextField(controller: _name, decoration: InputDecoration(labelText: l10n.accListName)),
          const SizedBox(height: 8),
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            value: _auto,
            onChanged: (v) => setState(() => _auto = v),
            title: Text(l10n.accConnectOnStart),
          ),
        ]),
      ),
      actions: [
        if (!s.authRequired)
          TextButton(
            onPressed: () async {
              await app.magnupLogout(s.info.id);
              if (context.mounted) Navigator.pop(context);
            },
            child: Text(l10n.logout),
          ),
        TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
        FilledButton(
          onPressed: () {
            s.info.name = _name.text.trim().isEmpty ? s.info.magnup!.host : _name.text.trim();
            s.info.autoconnect = _auto;
            app.saveMagnupAccount(s);
            Navigator.pop(context);
          },
          child: Text(l10n.commonSave),
        ),
      ],
    );
  }
}

/// Shown instead of the chat while a Magnup server waits for login.
class MagnupAuthPanel extends StatefulWidget {
  const MagnupAuthPanel({super.key, required this.session});
  final AccountSession session;
  @override
  State<MagnupAuthPanel> createState() => _MagnupAuthPanelState();
}

enum _Step { login, register, verify, forgot, reset, guest }

class _MagnupAuthPanelState extends State<MagnupAuthPanel> {
  _Step _step = _Step.login;
  final _login = TextEditingController();
  final _password = TextEditingController();
  final _username = TextEditingController();
  final _email = TextEditingController();
  final _invite = TextEditingController();
  final _code = TextEditingController();
  bool _busy = false;
  String? _error;
  String? _info;
  bool _showPassword = false;

  AccountSession get s => widget.session;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // An invite-only server most likely means a new account; start on "Kayıt ol" when
    // nobody has logged in on this server yet.
    if (_username.text.isEmpty) {
      final app = AppScope.of(context);
      if (app.profileNick.isNotEmpty) _username.text = app.profileNick;
    }
    // Opened from an invite link in the browser: straight to "Kayıt ol" with the code.
    final app = AppScope.of(context);
    final inv = app.pendingInvite;
    if (inv != null && _invite.text.isEmpty) {
      _invite.text = inv;
      app.pendingInvite = null;
      _step = _Step.register;
    }
    // Opened with a guest link (5.2): the place behind it, not a login form.
    if (app.pendingGuest != null || s.guestWait != null) _step = _Step.guest;
    // Opened with a game table's link (5.3): who calls, then the door or the login form.
    if (app.pendingTable != null && app.tableCall == null && !_tableAsked && s.state == ConnState.connected) {
      _tableAsked = true;
      WidgetsBinding.instance.addPostFrameCallback((_) async {
        // This page goes with a link that does not work: said below it.
        final say = ScaffoldMessenger.of(context);
        final err = await app.loadTableCall(s.info.id);
        if (err != null) say.showSnackBar(SnackBar(content: Text(err)));
        if (!mounted) return;
        setState(() {
          _tableAsked = app.tableCall != null || err != null;
          if (app.pendingGuest != null) _step = _Step.guest;
        });
      });
    }
  }

  bool _tableAsked = false;

  String get _device {
    final app = AppScope.of(context);
    return plat.isWeb ? 'Magnup Web ${app.version}' : 'Magnup ${app.version}';
  }

  Future<void> _run(Future<String?> Function(AppState app) f) async {
    final app = AppScope.of(context);
    setState(() {
      _busy = true;
      _error = null;
      _info = null;
    });
    final err = await f(app);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = err;
    });
  }

  Future<void> _doLogin() => _run((app) async {
        if (_login.text.trim().isEmpty || _password.text.isEmpty) return l10n.loginNeedBoth;
        var r = await app.mreq(s.info.id, 'auth.login', {'login': _login.text.trim(), 'password': _password.text, 'device': _device});
        if (r.code == 'totp_required' && mounted) {
          final code = await askTotpCode(context, passkey: _passkeys);
          if (code == null || code.isEmpty) return null;
          if (code == totpUsePasskey) {
            // A passkey instead of the code (karar 0048 §G).
            final (err, _) = await passkeyLogin(app, s.info.id, _login.text.trim(), _device, password: _password.text);
            return err;
          }
          r = await app.mreq(s.info.id, 'auth.login', {'login': _login.text.trim(), 'password': _password.text, 'device': _device, 'totp': code});
        }
        if (r.ok) {
          if (r.r['deletion_cancelled'] == true && mounted) {
            ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.loginDeletionCancelled)));
          }
          return null;
        }
        if (r.code == 'unverified') {
          _username.text = _login.text.trim();
          await app.mreq(s.info.id, 'auth.resend', {'username': _login.text.trim()});
          setState(() => _step = _Step.verify);
          return l10n.loginUnverified;
        }
        return r.message;
      });

  /// Passkeys work here: the server offers them and this device can use them.
  bool get _passkeys => serverHasPasskeys(s) && passkeysSupported;

  /// With the name field empty the phone or browser offers the passkeys it keeps for this
  /// server (karar 0050 §F); with a name, only that account's.
  Future<void> _doPasskey() => _run((app) async {
        final (err, _) = await passkeyLogin(app, s.info.id, _login.text.trim(), _device);
        return err;
      });

  Future<void> _doRegister() => _run((app) async {
        final r = await app.mreq(s.info.id, 'auth.register', {
          'username': _username.text.trim(),
          'email': _email.text.trim(),
          'password': _password.text,
          'invite': _invite.text.trim(),
          'device': _device,
        });
        if (!r.ok) return r.message;
        // A server without e-mail checks signs the new account in at once.
        if (r.r['token'] != null) return null;
        setState(() {
          _step = _Step.verify;
          _info = r.r['mail'] == 'retrying' ? l10n.loginMailDelayed : l10n.loginCodeSent(_email.text.trim());
        });
        return r.r['mail'] == 'failed' ? l10n.loginMailFailed : null;
      });

  Future<void> _doVerify() => _run((app) async {
        final r = await app.mreq(s.info.id, 'auth.verify', {'username': _username.text.trim(), 'code': _code.text.trim(), 'device': _device});
        return r.ok ? null : r.message;
      });

  Future<void> _doResend() => _run((app) async {
        final r = await app.mreq(s.info.id, 'auth.resend', {'username': _username.text.trim()});
        if (!r.ok) return r.message;
        // The server says when the mail did not go out at once (docs/EPOSTA.md).
        if (r.r['mail'] == 'failed') return l10n.loginMailFailed;
        setState(() => _info = r.r['mail'] == 'retrying' ? l10n.loginMailDelayed : l10n.loginNewCode);
        return null;
      });

  Future<void> _doForgot() => _run((app) async {
        if (!_email.text.contains('@')) return l10n.loginNeedEmail;
        await app.mreq(s.info.id, 'auth.reset_request', {'email': _email.text.trim()});
        setState(() {
          _step = _Step.reset;
          _info = l10n.loginResetSent;
        });
        return null;
      });

  Future<void> _doReset() => _run((app) async {
        final r = await app.mreq(s.info.id, 'auth.reset', {'email': _email.text.trim(), 'code': _code.text.trim(), 'password': _password.text});
        if (!r.ok) return r.message;
        setState(() {
          _step = _Step.login;
          _login.text = _email.text.trim();
          _password.clear();
          _code.clear();
          _info = l10n.loginPwChanged;
        });
        return null;
      });

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final info = s.serverInfo;
    final connected = s.state == ConnState.connected;
    final serverName = (info?['name'] as String?) ?? s.info.magnup!.host;
    final registration = info?['registration'] as String? ?? 'invite';

    Widget field(TextEditingController ctl, String label,
            {bool password = false, String? hint, TextInputType? type, VoidCallback? submit, bool autofocus = false}) =>
        Padding(
          padding: const EdgeInsets.only(bottom: 12),
          child: TextField(
            key: ValueKey('${_step.name}-$label'),
            controller: ctl,
            obscureText: password && !_showPassword,
            keyboardType: type,
            autofocus: autofocus,
            enabled: !_busy,
            onSubmitted: submit == null ? null : (_) => submit(),
            decoration: InputDecoration(
              labelText: label,
              hintText: hint,
              suffixIcon: password
                  ? IconButton(
                      tooltip: _showPassword ? l10n.inboxHide : l10n.msgsShow,
                      icon: Icon(_showPassword ? Icons.visibility_off_outlined : Icons.visibility_outlined, size: 20),
                      onPressed: () => setState(() => _showPassword = !_showPassword),
                    )
                  : null,
            ),
          ),
        );

    final (title, subtitle, fields, primary, onPrimary) = switch (_step) {
      _Step.login => (
          l10n.loginSignIn,
          l10n.loginContinueWith(serverName),
          [
            field(_login, l10n.loginUserOrEmail, autofocus: true),
            field(_password, l10n.srvSaslPassword, password: true, submit: _doLogin),
          ],
          l10n.loginSignIn,
          _doLogin,
        ),
      _Step.register => (
          l10n.loginCreate,
          registration == 'invite' ? l10n.loginInviteOnly(serverName) : l10n.loginJoin(serverName),
          [
            if (registration == 'invite') field(_invite, l10n.loginInvite, hint: l10n.loginInviteHint, autofocus: true),
            field(_username, l10n.purgeUsername, hint: l10n.loginUsernameHint),
            field(_email, l10n.loginEmail, type: TextInputType.emailAddress, hint: l10n.loginEmailHint),
            field(_password, l10n.srvSaslPassword, password: true, hint: l10n.loginPwHint, submit: _doRegister),
          ],
          l10n.loginSignUp,
          _doRegister,
        ),
      _Step.verify => (
          l10n.loginVerifyTitle,
          l10n.loginVerifySub,
          [field(_code, l10n.loginCode, type: TextInputType.number, autofocus: true, submit: _doVerify)],
          l10n.loginVerify,
          _doVerify,
        ),
      _Step.forgot => (
          l10n.loginForgot,
          l10n.loginForgotSub,
          [field(_email, l10n.loginEmail, type: TextInputType.emailAddress, autofocus: true, submit: _doForgot)],
          l10n.loginSendCode,
          _doForgot,
        ),
      _Step.reset => (
          l10n.loginNewPw,
          l10n.loginNewPwSub,
          [
            field(_code, l10n.loginCode, type: TextInputType.number, autofocus: true),
            field(_password, l10n.loginNewPw, password: true, hint: l10n.loginPwHint, submit: _doReset),
          ],
          l10n.loginChangePw,
          _doReset,
        ),
      // Drawn by [GuestDoor].
      _Step.guest => ('', '', const <Widget>[], '', _doLogin),
    };

    final banner = s.brandBanner;
    final welcome = s.brandWelcome;
    final statusLine = Row(children: [
      Container(
        width: 7,
        height: 7,
        decoration: BoxDecoration(shape: BoxShape.circle, color: connected ? MagnupColors.online : MagnupColors.muted),
      ),
      const SizedBox(width: 6),
      Flexible(
        child: Text(
          connected ? s.info.magnup!.host : (s.state == ConnState.reconnecting ? l10n.loginRetryIn(s.reconnectIn ?? '') : l10n.loginConnecting),
          overflow: TextOverflow.ellipsis,
          style: TextStyle(color: MagnupColors.muted, fontSize: 12.5),
        ),
      ),
    ]);
    final hasLogo = s.brandIcon != null;
    // The server's identity on the login screen (karar 0046): its banner behind the card,
    // its logo, description and welcome text.
    return Stack(fit: StackFit.expand, children: [
      if (banner != null) ...[
        Opacity(opacity: 0.35, child: Image.network(banner, fit: BoxFit.cover, errorBuilder: (_, __, ___) => const SizedBox.shrink())),
        DecoratedBox(
          decoration: BoxDecoration(
            gradient: LinearGradient(colors: [MagnupColors.bg.withValues(alpha: 0.35), MagnupColors.bg], begin: Alignment.topCenter, end: Alignment.bottomCenter),
          ),
        ),
      ],
      Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(24),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 420),
          child: Container(
            clipBehavior: Clip.antiAlias,
            decoration: BoxDecoration(
              color: MagnupColors.panel,
              borderRadius: BorderRadius.circular(18),
              border: Border.all(color: MagnupColors.border),
              boxShadow: banner != null ? const [BoxShadow(color: Colors.black45, blurRadius: 30, offset: Offset(0, 12))] : null,
            ),
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              if (banner != null) ServerBanner(session: s, height: 110, radius: 0, shade: false),
              Padding(
                padding: const EdgeInsets.fromLTRB(28, 22, 28, 20),
                child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              Row(children: [
                if (hasLogo) ServerLogo(session: s, size: 44, radius: 12) else const MagnupMascot(size: 40),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(serverName, style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w700)),
                    if (s.brandDescription != null)
                      Text(s.brandDescription!, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.text.withValues(alpha: 0.8), fontSize: 12.5)),
                    statusLine,
                  ]),
                ),
              ]),
              if (s.guestEnded != null) ...[
                const SizedBox(height: 14),
                Container(
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(color: MagnupColors.warning.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.warning.withValues(alpha: 0.4))),
                  child: Row(children: [
                    Icon(Icons.info_outline_rounded, size: 19, color: MagnupColors.warning),
                    const SizedBox(width: 10),
                    Expanded(child: Text(guestEndedText(s.guestEnded!), style: const TextStyle(height: 1.35))),
                  ]),
                ),
              ],
              if (welcome != null && (_step == _Step.login || _step == _Step.register || _step == _Step.guest)) ...[
                const SizedBox(height: 14),
                Container(
                  padding: const EdgeInsets.fromLTRB(12, 10, 12, 10),
                  decoration: BoxDecoration(
                    color: (s.brandColor ?? MagnupColors.accent).withValues(alpha: 0.1),
                    borderRadius: BorderRadius.circular(10),
                    border: Border(left: BorderSide(color: s.brandColor ?? MagnupColors.accent, width: 3)),
                  ),
                  child: Text(welcome, style: TextStyle(color: MagnupColors.text, fontSize: 13.5, height: 1.4)),
                ),
              ],
              if (app.pendingTable != null && app.tableCall != null) ...[const SizedBox(height: 14), TableCall(info: app.tableCall!)],
              const SizedBox(height: 22),
              if (_step == _Step.guest)
                GuestDoor(session: s, device: _device, onBack: () => setState(() => _step = _Step.login))
              else ...[
              Text(title, style: const TextStyle(fontSize: 22, fontWeight: FontWeight.w800)),
              const SizedBox(height: 4),
              Text(subtitle, style: TextStyle(color: MagnupColors.muted)),
              const SizedBox(height: 20),
              ...fields,
              if (_info != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: 10),
                  child: Text(_info!, style: TextStyle(color: MagnupColors.online, fontSize: 13)),
                ),
              if (_error != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: 10),
                  child: Text(_error!, style: TextStyle(color: MagnupColors.danger, fontSize: 13)),
                ),
              const SizedBox(height: 4),
              FilledButton(
                onPressed: _busy || !connected ? null : onPrimary,
                style: FilledButton.styleFrom(padding: const EdgeInsets.symmetric(vertical: 14)),
                child: Text(_busy ? l10n.loginWait : primary),
              ),
              if (_step == _Step.login && _passkeys) ...[
                const SizedBox(height: 8),
                OutlinedButton.icon(
                  onPressed: _busy || !connected ? null : _doPasskey,
                  icon: const Icon(Icons.key_rounded, size: 18),
                  label: Text(l10n.loginPasskey),
                  style: OutlinedButton.styleFrom(padding: const EdgeInsets.symmetric(vertical: 13)),
                ),
                Padding(
                  padding: const EdgeInsets.only(top: 6),
                  child: Text(l10n.loginPasskeyHelp,
                      textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
                ),
              ],
              if (_step == _Step.login && (app.guestButton(s) || (app.pendingTable != null && app.tableCall?['guests'] == true))) ...[
                const SizedBox(height: 8),
                OutlinedButton.icon(
                  key: const Key('guestButton'),
                  onPressed: _busy || !connected
                      ? null
                      : () => setState(() {
                            if (app.tableCall?['guests'] == true) app.pendingGuest = app.pendingTable;
                            _step = _Step.guest;
                          }),
                  icon: const Icon(Icons.meeting_room_outlined, size: 18),
                  label: Text(l10n.guestLoginButton),
                  style: OutlinedButton.styleFrom(padding: const EdgeInsets.symmetric(vertical: 13)),
                ),
              ],
              const SizedBox(height: 10),
              Wrap(alignment: WrapAlignment.spaceBetween, children: [
                if (_step == _Step.login) ...[
                  if (registration != 'closed')
                    TextButton(onPressed: () => setState(() => _step = _Step.register), child: Text(l10n.loginNoAccount)),
                  TextButton(onPressed: () => setState(() => _step = _Step.forgot), child: Text(l10n.loginForgot)),
                ],
                if (_step == _Step.verify)
                  TextButton(onPressed: _busy ? null : _doResend, child: Text(l10n.loginResend)),
                if (_step != _Step.login)
                  TextButton(
                    onPressed: () => setState(() {
                      _step = _Step.login;
                      _error = null;
                      _info = null;
                    }),
                    child: Text(l10n.loginBack),
                  ),
                TextButton(
                  onPressed: () async {
                    final ok = await showDialog<bool>(
                      context: context,
                      builder: (ctx) => AlertDialog(
                        title: Text(l10n.blRemoveServer),
                        scrollable: true,
                        content: Text(l10n.loginRemoveConfirm(serverName)),
                        actions: [
                          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
                          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonRemove)),
                        ],
                      ),
                    );
                    if (ok == true) app.removeAccount(s.info.id);
                  },
                  child: Text(l10n.blRemoveServer, style: TextStyle(color: MagnupColors.muted)),
                ),
              ]),
              ],
                ]),
              ),
            ]),
          ),
        ),
      ),
      ),
    ]);
  }
}

/// Human file size: 1,2 MB
String fileSize(int bytes) {
  if (bytes < 1024) return '$bytes B';
  if (bytes < 1024 * 1024) return '${(bytes / 1024).toStringAsFixed(0)} KB';
  return '${(bytes / (1024 * 1024)).toStringAsFixed(1).replaceAll('.', ',')} MB';
}
