// "Sunucu ekle" / "Sunucuyu düzenle" form.

import 'package:flutter/material.dart';

import '../core/models.dart';
import '../core/plat/plat.dart' as plat;
import 'discover_page.dart';
import 'irc_cert.dart';
import 'magnup_ui.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class _Preset {
  const _Preset(this.name, this.host, this.port, this.tls);
  final String name;
  final String host;
  final int port;
  final bool tls;
}

const _presets = [
  _Preset('Ayna', 'irc.ayna.org', 6697, true),
  _Preset('Libera.Chat', 'irc.libera.chat', 6697, true),
  _Preset('OFTC', 'irc.oftc.net', 6697, true),
  _Preset('EFnet', 'irc.efnet.org', 6697, true),
];

Future<void> showServerDialog(BuildContext context, {AccountInfo? existing}) async {
  if (existing != null && existing.isMagnup) {
    final s = AppScope.of(context).sessions[existing.id];
    if (s != null) await showMagnupEditDialog(context, s);
    return;
  }
  // The browser cannot open the TCP connections IRC needs (karar 0039).
  if (existing == null && plat.isWeb) return showMagnupAddDialog(context);
  if (existing == null) {
    final kind = await chooseServerKind(context);
    if (kind == null || !context.mounted) return;
    if (kind == 'magnup') return showMagnupAddDialog(context);
    if (kind == 'discover') return showDiscoverPage(context);
  }
  if (!context.mounted) return;
  return showDialog<void>(context: context, builder: (_) => _ServerDialog(existing: existing));
}

class _ServerDialog extends StatefulWidget {
  const _ServerDialog({this.existing});
  final AccountInfo? existing;

  @override
  State<_ServerDialog> createState() => _ServerDialogState();
}

class _ServerDialogState extends State<_ServerDialog> {
  final _form = GlobalKey<FormState>();
  late final TextEditingController _name, _host, _port, _nick, _alt, _real, _channels, _saslAcc, _saslPass, _serverPass;
  bool _tls = true;
  bool _turkish = false;
  bool _autoconnect = true;
  bool _showAdvanced = false;
  bool _saving = false;
  String? _error;
  SaslMode _sasl = SaslMode.none;

  /// The client certificate in the form; [_certChanged] once made, imported or removed here.
  PendingCert? _cert;
  bool _certChanged = false;

  bool get _editing => widget.existing != null;

  @override
  void initState() {
    super.initState();
    final e = widget.existing;
    final s = e?.settings;
    _name = TextEditingController(text: e?.name ?? '');
    _host = TextEditingController(text: s?.host ?? '');
    _port = TextEditingController(text: '${s?.port ?? 6697}');
    _nick = TextEditingController(text: s?.nick ?? '');
    _alt = TextEditingController(text: s?.altNick ?? '');
    _real = TextEditingController(text: s?.realname ?? 'Magnup');
    _channels = TextEditingController(text: (s?.autojoin ?? const []).join(', '));
    _saslAcc = TextEditingController(text: s?.saslAccount ?? '');
    _saslPass = TextEditingController();
    _serverPass = TextEditingController();
    _tls = s?.tls ?? true;
    _turkish = s?.turkishEncoding ?? false;
    _autoconnect = e?.autoconnect ?? true;
    _sasl = s?.effectiveSasl ?? SaslMode.none;
    _showAdvanced = _sasl != SaslMode.none || s?.clientCert != null || _turkish;
  }

  bool _defaults = false;

  /// New servers start with the nick and name from the profile.
  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_defaults) return;
    _defaults = true;
    final app = AppScope.of(context);
    final stored = widget.existing?.settings.clientCert;
    if (stored != null) {
      final r = app.clientCertFingerprints(stored);
      if (r['ok'] == true) {
        _cert = PendingCert(cert: stored, sha256: r['sha256'] as String, sha512: r['sha512'] as String);
      }
    }
    if (_editing) return;
    if (app.profileNick.isNotEmpty) _nick.text = app.profileNick;
    if (app.profileAltNick.isNotEmpty) _alt.text = app.profileAltNick;
    if (app.profileRealName.isNotEmpty) _real.text = app.profileRealName;
  }

  @override
  void dispose() {
    for (final c in [_name, _host, _port, _nick, _alt, _real, _channels, _saslAcc, _saslPass, _serverPass]) {
      c.dispose();
    }
    super.dispose();
  }

  void _applyPreset(_Preset p) {
    setState(() {
      _name.text = p.name;
      _host.text = p.host;
      _port.text = '${p.port}';
      _tls = p.tls;
    });
  }

  Future<void> _save() async {
    if (!_form.currentState!.validate()) return;
    final problem = switch (_sasl) {
      SaslMode.plain when _saslAcc.text.trim().isEmpty => l10n.srvSaslNeedAccount,
      SaslMode.external when _cert == null =>
        l10n.srvSaslNeedCert,
      _ => null,
    };
    if (problem != null) {
      setState(() {
        _showAdvanced = true;
        _error = problem;
      });
      return;
    }
    setState(() {
      _saving = true;
      _error = null;
    });
    final settings = ServerSettings(
      host: _host.text.trim(),
      port: int.parse(_port.text.trim()),
      tls: _tls,
      nick: _nick.text.trim(),
      altNick: _alt.text.trim(),
      realname: _real.text.trim(),
      saslAccount: _sasl == SaslMode.plain ? _saslAcc.text.trim() : '',
      saslMode: _sasl,
      clientCert: _cert?.cert,
      autojoin: _channels.text
          .split(RegExp(r'[,\s]+'))
          .where((c) => c.isNotEmpty)
          .map((c) => c.startsWith('#') || c.startsWith('&') ? c : '#$c')
          .toList(),
      turkishEncoding: _turkish,
    );
    final name = _name.text.trim().isEmpty ? settings.host : _name.text.trim();
    final app = AppScope.of(context);
    final String? err;
    if (_editing) {
      err = await app.updateAccount(
        widget.existing!.id,
        name,
        settings,
        saslPassword: _sasl != SaslMode.plain ? '' : (_saslPass.text.isEmpty ? null : _saslPass.text),
        serverPassword: _serverPass.text.isEmpty ? null : _serverPass.text,
        clientKey: _certChanged ? (_cert?.key ?? '') : null,
        autoconnect: _autoconnect,
      );
    } else {
      err = await app.addAccount(
        name,
        settings,
        saslPassword: _sasl == SaslMode.plain ? _saslPass.text : null,
        serverPassword: _serverPass.text,
        clientKey: _cert?.key,
        autoconnect: _autoconnect,
      );
    }
    if (!mounted) return;
    if (err != null) {
      setState(() {
        _saving = false;
        _error = err;
      });
    } else {
      Navigator.of(context).pop();
    }
  }

  @override
  Widget build(BuildContext context) {
    return Dialog(
      backgroundColor: MagnupColors.panel,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 520, maxHeight: 720),
        child: Form(
          key: _form,
          child: MinHeightScroll(minHeight: 320, child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(24, 22, 24, 8),
              child: Text(_editing ? l10n.srvEdit : l10n.railAddServer,
                  style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w700)),
            ),
            Flexible(
              child: SingleChildScrollView(
                padding: const EdgeInsets.fromLTRB(24, 8, 24, 8),
                child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                  if (!_editing) ...[
                    Wrap(spacing: 8, runSpacing: 8, children: [
                      for (final p in _presets)
                        ActionChip(label: Text(p.name), onPressed: () => _applyPreset(p)),
                    ]),
                    const SizedBox(height: 16),
                  ],
                  _field(_name, l10n.srvDisplayName, hint: l10n.srvDisplayNameHint),
                  Row(children: [
                    Expanded(
                      flex: 3,
                      child: _field(_host, l10n.srvHost,
                          hint: 'irc.ornek.net',
                          validator: (v) => (v ?? '').trim().isEmpty ? l10n.srvHostRequired : null),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: _field(_port, 'Port', keyboard: TextInputType.number, validator: (v) {
                        final p = int.tryParse((v ?? '').trim());
                        return p == null || p < 1 || p > 65535 ? l10n.srvInvalid : null;
                      }),
                    ),
                  ]),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    title: Text(l10n.srvTls),
                    subtitle: Text(l10n.srvTlsSub),
                    value: _tls,
                    onChanged: (v) => setState(() {
                      _tls = v;
                      if (_port.text == '6697' && !v) _port.text = '6667';
                      if (_port.text == '6667' && v) _port.text = '6697';
                    }),
                  ),
                  Row(children: [
                    Expanded(
                      child: _field(_nick, 'Nick',
                          validator: (v) {
                            final t = (v ?? '').trim();
                            if (t.isEmpty) return l10n.srvNickRequired;
                            if (t.contains(' ')) return l10n.srvNoSpaces;
                            return null;
                          }),
                    ),
                    const SizedBox(width: 12),
                    Expanded(child: _field(_alt, l10n.srvAltNick, hint: l10n.srvOptional)),
                  ]),
                  _field(_channels, l10n.srvAutoJoin, hint: l10n.srvAutoJoinHint),
                  CheckboxListTile(
                    contentPadding: EdgeInsets.zero,
                    controlAffinity: ListTileControlAffinity.leading,
                    title: Text(l10n.srvAutoConnect),
                    value: _autoconnect,
                    onChanged: (v) => setState(() => _autoconnect = v ?? true),
                  ),
                  TextButton.icon(
                    style: TextButton.styleFrom(alignment: AlignmentDirectional.centerStart),
                    onPressed: () => setState(() => _showAdvanced = !_showAdvanced),
                    icon: Icon(_showAdvanced ? Icons.expand_less : Icons.expand_more),
                    label: Text(l10n.srvAdvanced),
                  ),
                  if (_showAdvanced) ...[
                    const SizedBox(height: 8),
                    _field(_real, l10n.profileRealName),
                    Text(l10n.srvSasl, style: TextStyle(fontSize: 13, color: MagnupColors.muted)),
                    const SizedBox(height: 6),
                    SegmentedButton<SaslMode>(
                      showSelectedIcon: false,
                      segments: [
                        ButtonSegment(value: SaslMode.none, label: Text(l10n.srvSaslNone)),
                        ButtonSegment(value: SaslMode.plain, label: Text(l10n.srvSaslPassword), tooltip: l10n.srvSaslPlainTip),
                        ButtonSegment(
                            value: SaslMode.external, label: Text(l10n.srvSaslCert), tooltip: l10n.srvSaslExtTip),
                      ],
                      selected: {_sasl},
                      onSelectionChanged: (v) => setState(() {
                        _sasl = v.first;
                        _error = null;
                      }),
                    ),
                    const SizedBox(height: 10),
                    if (_sasl == SaslMode.plain)
                      Row(children: [
                        Expanded(child: _field(_saslAcc, l10n.srvSaslAccount, hint: l10n.srvSaslAccountHint)),
                        const SizedBox(width: 12),
                        Expanded(
                          child: _field(_saslPass, l10n.srvSaslPass,
                              obscure: true, hint: _editing ? l10n.srvTypeToChange : null),
                        ),
                      ]),
                    if (_sasl == SaslMode.external)
                      Padding(
                        padding: const EdgeInsets.only(bottom: 12),
                        child: Text(
                          _cert == null
                              ? l10n.srvExtNeedCert
                              : l10n.srvExtInfo,
                          style: TextStyle(
                              fontSize: 12.5, height: 1.4, color: _cert == null ? MagnupColors.warning : MagnupColors.muted),
                        ),
                      ),
                    _field(_serverPass, l10n.srvServerPass,
                        obscure: true, hint: _editing ? l10n.srvTypeToChange : l10n.srvServerPassHint),
                    ClientCertSection(
                      cert: _cert,
                      tls: _tls,
                      nick: _nick.text,
                      onChanged: (c) => setState(() {
                        _cert = c;
                        _certChanged = true;
                        _error = null;
                      }),
                    ),
                    SwitchListTile(
                      contentPadding: EdgeInsets.zero,
                      title: Text(l10n.srvTurkishEncoding),
                      subtitle: Text(l10n.srvTurkishEncodingSub),
                      value: _turkish,
                      onChanged: (v) => setState(() => _turkish = v),
                    ),
                    Text(l10n.srvSecretsNote,
                        style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
                  ],
                  if (_error != null)
                    Padding(
                      padding: const EdgeInsets.only(top: 12),
                      child: Text(_error!, style: TextStyle(color: MagnupColors.danger)),
                    ),
                ]),
              ),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(24, 8, 24, 20),
              // Side by side, or one under the other when they do not fit.
              child: OverflowBar(alignment: MainAxisAlignment.end, overflowAlignment: OverflowBarAlignment.end, spacing: 8, overflowSpacing: 4, children: [
                TextButton(onPressed: _saving ? null : () => Navigator.of(context).pop(), child: Text(l10n.commonCancel)),
                FilledButton(
                  onPressed: _saving ? null : _save,
                  child: Text(_editing ? l10n.commonSave : l10n.srvAddConnect),
                ),
              ]),
            ),
          ])),
        ),
      ),
    );
  }

  Widget _field(TextEditingController c, String label,
      {String? hint, bool obscure = false, TextInputType? keyboard, String? Function(String?)? validator}) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: TextFormField(
        controller: c,
        obscureText: obscure,
        keyboardType: keyboard,
        validator: validator,
        decoration: InputDecoration(labelText: label, hintText: hint),
      ),
    );
  }
}
