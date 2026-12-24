// "İstemci sertifikası" (CertFP) part of the IRC network form: make, import or remove a
// client certificate, show its fingerprints and where to register them.
// The certificate is kept in the account file; its private key goes to the keyring
// when the form is saved (AppState.addAccount / updateAccount). See docs/IRC-SERTIFIKA.md.

import 'dart:convert';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

/// A certificate being edited in the form. [key] is set only when it was made or
/// imported in this form (otherwise the stored key stays as it is).
class PendingCert {
  const PendingCert({required this.cert, this.key, required this.sha256, required this.sha512});
  final String cert;
  final String? key;
  final String sha256;
  final String sha512;

  static PendingCert? fromReply(Map<String, dynamic> r) {
    if (r['ok'] != true) return null;
    return PendingCert(
      cert: r['cert'] as String,
      key: r['key'] as String?,
      sha256: r['sha256'] as String,
      sha512: r['sha512'] as String,
    );
  }
}

class ClientCertSection extends StatelessWidget {
  const ClientCertSection({
    super.key,
    required this.cert,
    required this.tls,
    required this.nick,
    required this.onChanged,
  });

  final PendingCert? cert;
  final bool tls;
  final String nick;

  /// Called with the new certificate, or null when it is removed.
  final ValueChanged<PendingCert?> onChanged;

  Future<void> _generate(BuildContext context) async {
    if (cert != null && !await _confirmReplace(context)) return;
    if (!context.mounted) return;
    final r = AppScope.of(context).generateClientCert(nick.trim().isEmpty ? 'Magnup' : nick.trim());
    final made = PendingCert.fromReply(r);
    if (made == null) {
      _snack(context, r['error'] as String? ?? l10n.certCreateFailed);
      return;
    }
    onChanged(made);
  }

  Future<void> _import(BuildContext context) async {
    if (cert != null && !await _confirmReplace(context)) return;
    if (!context.mounted) return;
    final got = await showDialog<PendingCert>(context: context, builder: (_) => const _ImportDialog());
    if (got != null) onChanged(got);
  }

  Future<bool> _confirmReplace(BuildContext context) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.certReplaceTitle),
        scrollable: true,
        content: Text(
            l10n.certReplaceBody),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonReplace)),
        ],
      ),
    );
    return ok ?? false;
  }

  static void _snack(BuildContext context, String text) {
    ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(content: Text(text)));
  }

  @override
  Widget build(BuildContext context) {
    final muted = TextStyle(fontSize: 12.5, color: MagnupColors.muted, height: 1.4);
    final c = cert;
    return Container(
      margin: const EdgeInsets.only(bottom: 12),
      padding: const EdgeInsets.fromLTRB(14, 12, 14, 12),
      decoration: BoxDecoration(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: MagnupColors.border),
      ),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          Icon(Icons.verified_user_outlined, size: 18, color: MagnupColors.muted),
          const SizedBox(width: 8),
          Expanded(child: Text(l10n.certTitle, style: const TextStyle(fontWeight: FontWeight.w600))),
        ]),
        const SizedBox(height: 6),
        if (c == null)
          Text(
            l10n.certIntro,
            style: muted,
          )
        else ...[
          _FingerprintRow(label: 'SHA-256', value: c.sha256),
          _FingerprintRow(label: 'SHA-512', value: c.sha512),
          const SizedBox(height: 4),
          Text(
            l10n.certWhere,
            style: muted,
          ),
        ],
        if (!tls) ...[
          const SizedBox(height: 8),
          Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Icon(Icons.warning_amber_rounded, size: 16, color: MagnupColors.warning),
            const SizedBox(width: 6),
            Expanded(
              child: Text(
                l10n.certTlsOff,
                style: TextStyle(fontSize: 12.5, color: MagnupColors.warning, height: 1.4),
              ),
            ),
          ]),
        ],
        const SizedBox(height: 10),
        Wrap(spacing: 8, runSpacing: 8, children: [
          if (c == null)
            FilledButton.tonalIcon(
              onPressed: () => _generate(context),
              icon: const Icon(Icons.add_moderator_outlined, size: 18),
              label: Text(l10n.certCreate),
            )
          else
            OutlinedButton.icon(
              onPressed: () => _generate(context),
              icon: const Icon(Icons.autorenew, size: 18),
              label: Text(l10n.certCreateNew),
            ),
          OutlinedButton.icon(
            onPressed: () => _import(context),
            icon: const Icon(Icons.file_open_outlined, size: 18),
            label: Text(l10n.certImport),
          ),
          if (c != null)
            TextButton.icon(
              style: TextButton.styleFrom(foregroundColor: MagnupColors.danger),
              onPressed: () => onChanged(null),
              icon: const Icon(Icons.delete_outline, size: 18),
              label: Text(l10n.commonRemove),
            ),
        ]),
      ]),
    );
  }
}

class _FingerprintRow extends StatelessWidget {
  const _FingerprintRow({required this.label, required this.value});
  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    final name = Text(label, style: TextStyle(fontSize: 12, fontWeight: FontWeight.w600, color: MagnupColors.muted));
    final copy = _copyButton(context);
    final hex = SelectableText(value, style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 12, height: 1.45));
    return LayoutBuilder(builder: (context, box) {
      // Phones: the name above, so the long hex gets the whole width.
      if (box.maxWidth < 420) {
        return Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Row(children: [Expanded(child: name), copy]),
            hex,
          ]),
        );
      }
      return Padding(
        padding: const EdgeInsets.only(bottom: 4),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          SizedBox(width: 62, child: Padding(padding: const EdgeInsets.only(top: 3), child: name)),
          Expanded(child: hex),
          copy,
        ]),
      );
    });
  }

  Widget _copyButton(BuildContext context) {
    return IconButton(
      tooltip: l10n.certCopyFp(label),
      visualDensity: VisualDensity.compact,
      constraints: const BoxConstraints(minWidth: 44, minHeight: 44),
      onPressed: () {
        Clipboard.setData(ClipboardData(text: value));
        ScaffoldMessenger.maybeOf(context)
            ?.showSnackBar(SnackBar(content: Text(l10n.certFpCopied(label)), duration: const Duration(seconds: 2)));
      },
      icon: const Icon(Icons.copy, size: 17),
    );
  }
}

/// Paste or pick a PEM certificate and its private key (one file or two).
class _ImportDialog extends StatefulWidget {
  const _ImportDialog();

  @override
  State<_ImportDialog> createState() => _ImportDialogState();
}

class _ImportDialogState extends State<_ImportDialog> {
  final _text = TextEditingController();
  String? _error;

  @override
  void initState() {
    super.initState();
    _text.addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  Future<void> _pick() async {
    final group = XTypeGroup(label: l10n.certFileGroup, extensions: ['pem', 'crt', 'cer', 'key', 'txt']);
    final file = await openFile(acceptedTypeGroups: [group]);
    if (file == null) return;
    final bytes = await file.readAsBytes();
    if (bytes.length > 64 * 1024) {
      setState(() => _error = l10n.certTooBig);
      return;
    }
    final content = utf8.decode(bytes, allowMalformed: true);
    setState(() {
      _error = null;
      final sep = _text.text.isEmpty || _text.text.endsWith('\n') ? '' : '\n';
      _text.text = '${_text.text}$sep$content';
    });
  }

  void _import() {
    final r = AppScope.of(context).importClientCert(_text.text);
    final got = PendingCert.fromReply(r);
    if (got == null) {
      setState(() => _error = r['error'] as String? ?? l10n.certReadFailed);
      return;
    }
    Navigator.pop(context, got);
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Text(l10n.certImportTitle),
      content: SizedBox(
        width: 480,
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Text(
              l10n.certImportHelp,
              style: TextStyle(fontSize: 12.5, color: MagnupColors.muted, height: 1.4),
            ),
            const SizedBox(height: 10),
            TextField(
              controller: _text,
              minLines: 6,
              maxLines: 10,
              style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 11.5),
              decoration: const InputDecoration(
                hintText: '-----BEGIN CERTIFICATE-----\n…\n-----BEGIN PRIVATE KEY-----\n…',
                border: OutlineInputBorder(),
              ),
            ),
            if (_error != null)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(_error!, style: TextStyle(color: MagnupColors.danger, fontSize: 13)),
              ),
          ]),
        ),
      ),
      actions: [
        TextButton.icon(onPressed: _pick, icon: const Icon(Icons.folder_open, size: 18), label: Text(l10n.commonChooseFile)),
        TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
        FilledButton(onPressed: _text.text.trim().isEmpty ? null : _import, child: Text(l10n.certImportDo)),
      ],
    );
  }
}
