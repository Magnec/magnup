// Reports, server rules and safety settings on Magnup servers (karar 0039).

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'messages.dart' show dayLabel, hhmm;
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

Map<String, String> get reportReasons => {
  'spam': l10n.repSpam,
  'harassment': l10n.repHarassment,
  'hate': l10n.repHate,
  'nsfw': l10n.repNsfw,
  'violence': l10n.repViolence,
  'impersonation': l10n.repImpersonation,
  'other': l10n.repOther,
};

/// Report a message (`messageId`) or a person (`user`) to the server's moderators.
/// `encrypted`: the server cannot read the message; its decrypted text goes to the
/// moderators only if the reporter ticks it (4.2).
Future<void> showReportDialog(BuildContext context, String accountId, {int? messageId, String? user, String? excerpt, bool encrypted = false}) async {
  final app = AppScope.of(context);
  var reason = 'spam';
  var share = false;
  final note = TextEditingController();
  final ok = await showDialog<bool>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) => AlertDialog(
        title: Text(messageId != null ? l10n.repMessage : l10n.repUser(user)),
        scrollable: true,
        content: SizedBox(
          width: 440,
          child: SingleChildScrollView(
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              if (excerpt != null && excerpt.isNotEmpty)
                Container(
                  width: double.infinity,
                  padding: const EdgeInsets.all(10),
                  margin: const EdgeInsets.only(bottom: 10),
                  decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(8), border: Border.all(color: MagnupColors.border)),
                  child: Text(excerpt, maxLines: 4, overflow: TextOverflow.ellipsis),
                ),
              Text(l10n.repPrivacy,
                  style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
              const SizedBox(height: 8),
              for (final e in reportReasons.entries)
                RadioListTile<String>(
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                  value: e.key,
                  groupValue: reason,
                  onChanged: (v) => set(() => reason = v ?? 'spam'),
                  title: Text(e.value),
                ),
              if (encrypted && excerpt != null && excerpt.isNotEmpty)
                CheckboxListTile(
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                  value: share,
                  onChanged: (v) => set(() => share = v ?? false),
                  title: Text(l10n.repShareText),
                ),
              TextField(controller: note, maxLines: 3, maxLength: 1000, decoration: InputDecoration(hintText: l10n.repNote)),
            ]),
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonSend)),
        ],
      ),
    ),
  );
  final text = note.text.trim();
  note.dispose();
  if (ok != true) return;
  final r = await app.mreq(accountId, 'report.create', {
    if (messageId != null) 'message': messageId,
    if (user != null && messageId == null) 'user': user,
    'reason': reason,
    if (text.isNotEmpty) 'note': text,
    if (encrypted && share && excerpt != null && excerpt.isNotEmpty) 'excerpt': excerpt,
  });
  if (context.mounted) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.ok ? l10n.repSent : r.message)));
  }
}

/// The rules, with "Kabul ediyorum" when the server asks for it.
Future<void> showRulesDialog(BuildContext context, String accountId) async {
  final app = AppScope.of(context);
  final s = app.sessions[accountId];
  if (s == null) return;
  final rules = (s.safety['rules'] as String? ?? '').trim();
  final accepted = s.safety['rules_accepted'] != null;
  final ask = !accepted && const {'rules', 'both'}.contains(s.safety['verification']);
  final ok = await showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(l10n.rulesDlgTitle(s.info.name)),
      scrollable: true,
      content: SizedBox(
        width: 520,
        child: SingleChildScrollView(
          child: SelectableText(rules.isEmpty ? l10n.rulesNoneShort : rules, style: const TextStyle(fontSize: 15, height: 1.5)),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(ask ? l10n.commonLater : l10n.commonClose)),
        if (ask) FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.welcomeAccept)),
      ],
    ),
  );
  if (ok == true) await app.acceptRules(accountId);
}

/// Why I cannot write here yet (null if I can).
String? verificationBlock(AccountSession s) {
  final v = s.safety['verification'] as String? ?? 'none';
  if (v == 'none' || s.safety['exempt'] == true) return null;
  final rules = (s.safety['rules'] as String? ?? '').trim();
  if ((v == 'rules' || v == 'both') && rules.isNotEmpty && s.safety['rules_accepted'] == null) {
    return 'rules';
  }
  if (v == 'age' || v == 'both') {
    final joined = (s.safety['joined'] as num?)?.toInt() ?? 0;
    final minutes = (s.safety['verify_minutes'] as num?)?.toInt() ?? 0;
    final wait = DateTime.fromMillisecondsSinceEpoch(joined + minutes * 60000).difference(DateTime.now());
    if (!wait.isNegative) return 'age:${wait.inMinutes + 1}';
  }
  return null;
}

// ---------------------------------------------------------------- reports inbox

class ReportsTab extends StatefulWidget {
  const ReportsTab({super.key, required this.accountId});
  final String accountId;

  @override
  State<ReportsTab> createState() => _ReportsTabState();
}

class _ReportsTabState extends State<ReportsTab> {
  String _status = 'open';
  List<Map<String, dynamic>>? _list;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_list == null) _load();
  }

  Future<void> _load() async {
    final r = await AppScope.of(context).mreq(widget.accountId, 'report.list', {'status': _status});
    if (!mounted) return;
    setState(() => _list = (r.r['reports'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>());
  }

  Future<void> _resolve(Map<String, dynamic> rep, String status) async {
    final app = AppScope.of(context);
    String outcome = '';
    if (status == 'resolved') {
      final c = TextEditingController();
      final ok = await showDialog<bool>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Text(l10n.repWhatDone),
          content: TextField(controller: c, autofocus: true, decoration: InputDecoration(hintText: l10n.repWhatDoneHint)),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
            FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.repResolve)),
          ],
        ),
      );
      outcome = c.text.trim();
      c.dispose();
      if (ok != true) return;
    }
    final r = await app.mreq(widget.accountId, 'report.resolve', {'id': rep['id'], 'status': status, 'outcome': outcome});
    if (!r.ok && mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.message)));
    _load();
  }

  @override
  Widget build(BuildContext context) {
    final list = _list;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(20, 14, 20, 6),
        child: Wrap(spacing: 6, children: [
          for (final e in {for (final k in const ['open', 'resolved', 'dismissed', 'all']) k: l10n.repStatus(k)}.entries)
            ChoiceChip(
              label: Text(e.value),
              selected: _status == e.key,
              onSelected: (_) {
                setState(() {
                  _status = e.key;
                  _list = null;
                });
                _load();
              },
            ),
        ]),
      ),
      Expanded(
        child: list == null
            ? const Center(child: CircularProgressIndicator(strokeWidth: 2))
            : list.isEmpty
                ? Center(child: Text(_status == 'open' ? l10n.repNoneOpen : l10n.repNone, style: TextStyle(color: MagnupColors.muted)))
                : ListView.separated(
                    padding: const EdgeInsets.fromLTRB(16, 4, 16, 16),
                    itemCount: list.length,
                    separatorBuilder: (_, __) => const SizedBox(height: 10),
                    itemBuilder: (ctx, i) {
                      final r = list[i];
                      final ts = DateTime.fromMillisecondsSinceEpoch((r['ts'] as num).toInt());
                      final open = r['status'] == 'open';
                      return Container(
                        padding: const EdgeInsets.all(14),
                        decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(12), border: Border.all(color: MagnupColors.border)),
                        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                          Row(children: [
                            Icon(r['kind'] == 'message' ? Icons.chat_bubble_outline : Icons.person_outline, size: 18, color: MagnupColors.warning),
                            const SizedBox(width: 8),
                            Expanded(
                              child: Text.rich(TextSpan(children: [
                                TextSpan(text: reportReasons[r['reason']] ?? '${r['reason']}', style: const TextStyle(fontWeight: FontWeight.w700)),
                                TextSpan(text: '  ·  ${r['user'] ?? l10n.repDeletedAccount}${r['channel'] != null ? ' · ${r['channel']}' : ''}'),
                              ])),
                            ),
                            Text('${dayLabel(ts)} ${hhmm(ts)}', style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
                          ]),
                          if ((r['excerpt'] as String? ?? '').isNotEmpty) ...[
                            const SizedBox(height: 8),
                            Container(
                              width: double.infinity,
                              padding: const EdgeInsets.all(10),
                              decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(8)),
                              child: Text(r['excerpt'] as String),
                            ),
                          ],
                          if ((r['note'] as String? ?? '').isNotEmpty) ...[
                            const SizedBox(height: 6),
                            Text(l10n.repNoteLine(r['note']), style: TextStyle(color: MagnupColors.muted)),
                          ],
                          const SizedBox(height: 6),
                          Text(l10n.repReporter(r['reporter'] ?? l10n.repDeletedAccount), style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                          if (!open)
                            Text('${r['status'] == 'resolved' ? l10n.repResolvedBy : l10n.repDismissedBy}: ${r['handled_by'] ?? ''}${(r['outcome'] as String? ?? '').isEmpty ? '' : ' · ${r['outcome']}'}',
                                style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                          const SizedBox(height: 8),
                          Row(mainAxisAlignment: MainAxisAlignment.end, children: [
                            if (open) ...[
                              TextButton(onPressed: () => _resolve(r, 'dismissed'), child: Text(l10n.commonDecline)),
                              const SizedBox(width: 6),
                              FilledButton(onPressed: () => _resolve(r, 'resolved'), child: Text(l10n.repResolve)),
                            ] else
                              TextButton(onPressed: () => _resolve(r, 'open'), child: Text(l10n.repReopen)),
                          ]),
                        ]),
                      );
                    },
                  ),
      ),
    ]);
  }
}

// ---------------------------------------------------------------- safety settings

class SafetyTab extends StatefulWidget {
  const SafetyTab({super.key, required this.accountId});
  final String accountId;

  @override
  State<SafetyTab> createState() => _SafetyTabState();
}

class _SafetyTabState extends State<SafetyTab> {
  final _rules = TextEditingController();
  final _defaults = TextEditingController();
  bool _emailVerify = true;
  String _verification = 'none';
  int _minutes = 10;
  bool _twoFactor = false;
  int _auditDays = 90;
  bool _loaded = false;
  bool _busy = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_loaded) return;
    final s = AppScope.of(context).sessions[widget.accountId];
    final st = s?.safety ?? const {};
    _rules.text = st['rules'] as String? ?? '';
    _verification = st['verification'] as String? ?? 'none';
    _minutes = (st['verify_minutes'] as num?)?.toInt() ?? 10;
    _twoFactor = st['require_2fa_admins'] == true;
    _emailVerify = st['email_verify'] != false;
    _defaults.text = ((st['default_channels'] as List?) ?? const ['#genel']).join(', ');
    _loaded = true;
  }

  @override
  void dispose() {
    _rules.dispose();
    _defaults.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    setState(() => _busy = true);
    final r = await AppScope.of(context).mreq(widget.accountId, 'server.safety', {
      'verification': _verification,
      'verify_minutes': _minutes,
      'rules': _rules.text,
      'require_2fa_admins': _twoFactor,
      'audit_days': _auditDays,
      'email_verify': _emailVerify,
      'default_channels': _defaults.text.split(RegExp(r'[\s,]+')).where((x) => x.isNotEmpty).toList(),
    });
    if (!mounted) return;
    setState(() => _busy = false);
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.ok ? l10n.commonSaved : r.message)));
  }

  @override
  Widget build(BuildContext context) {
    const minuteOptions = [0, 5, 10, 30, 60, 360, 1440, 10080];
    String label(int m) => m == 0 ? l10n.modNoWait : (m < 60 ? l10n.durMinutes(m) : (m < 1440 ? l10n.durHours(m ~/ 60) : (m < 10080 ? l10n.durDays(m ~/ 1440) : l10n.durWeeks(1))));
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Expanded(
        child: ListView(padding: const EdgeInsets.all(24), children: [
          Text(l10n.modNewMembers, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700)),
          const SizedBox(height: 4),
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            value: _emailVerify,
            onChanged: (v) => setState(() => _emailVerify = v),
            title: Text(l10n.modEmailVerify),
            subtitle: Text(
                _emailVerify
                    ? l10n.modEmailVerifyOn
                    : l10n.modEmailVerifyOff,
                style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
          ),
          const SizedBox(height: 6),
          TextField(
            controller: _defaults,
            decoration: InputDecoration(
              labelText: l10n.modDefaultChannels,
              hintText: l10n.modDefaultChannelsHint,
              helperText: l10n.modDefaultChannelsHelp,
            ),
          ),
          const SizedBox(height: 22),
          Text(l10n.modBeforeWriting, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700)),
          const SizedBox(height: 4),
          Text(l10n.modBeforeWritingHelp,
              style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
          for (final e in {
            'none': (l10n.modGateNone, l10n.modGateNoneSub),
            'rules': (l10n.modGateRules, l10n.modGateRulesSub),
            'age': (l10n.modGateAge, l10n.modGateAgeSub),
            'both': (l10n.modGateBoth, l10n.modGateBothSub),
          }.entries)
            RadioListTile<String>(
              value: e.key,
              groupValue: _verification,
              onChanged: (v) => setState(() => _verification = v ?? 'none'),
              title: Text(e.value.$1),
              subtitle: Text(e.value.$2, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
            ),
          if (_verification == 'age' || _verification == 'both')
            ListTile(
              title: Text(l10n.modWaitTime),
              trailing: DropdownButton<int>(
                value: minuteOptions.contains(_minutes) ? _minutes : 10,
                items: [for (final m in minuteOptions) DropdownMenuItem(value: m, child: Text(label(m)))],
                onChanged: (v) => setState(() => _minutes = v ?? 10),
              ),
            ),
          const SizedBox(height: 18),
          Text(l10n.pageRules, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700)),
          const SizedBox(height: 4),
          Text(l10n.modRulesHelp, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
          const SizedBox(height: 8),
          TextField(
            controller: _rules,
            maxLines: 10,
            minLines: 5,
            maxLength: 6000,
            decoration: InputDecoration(hintText: l10n.modRulesHint),
          ),
          const SizedBox(height: 12),
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            value: _twoFactor,
            onChanged: (v) => setState(() => _twoFactor = v),
            title: Text(l10n.modAdmin2fa),
            subtitle: Text(l10n.modAdmin2faSub, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
          ),
          ListTile(
            contentPadding: EdgeInsets.zero,
            title: Text(l10n.modAuditRetention),
            trailing: DropdownButton<int>(
              value: _auditDays,
              items: [
                DropdownMenuItem(value: 30, child: Text(l10n.durDays(30))),
                DropdownMenuItem(value: 90, child: Text(l10n.durDays(90))),
                DropdownMenuItem(value: 180, child: Text(l10n.durDays(180))),
                DropdownMenuItem(value: 365, child: Text(l10n.durYears(1))),
              ],
              onChanged: (v) => setState(() => _auditDays = v ?? 90),
            ),
          ),
        ]),
      ),
      Divider(height: 1, color: MagnupColors.border),
      Padding(
        padding: const EdgeInsets.fromLTRB(24, 10, 24, 12),
        child: Row(mainAxisAlignment: MainAxisAlignment.end, children: [
          FilledButton(onPressed: _busy ? null : _save, child: Text(l10n.commonSave)),
        ]),
      ),
    ]);
  }
}

/// Shown instead of the message box when I cannot write yet.
class VerificationBanner extends StatelessWidget {
  const VerificationBanner({super.key, required this.accountId, required this.block});
  final String accountId;
  final String block;

  @override
  Widget build(BuildContext context) {
    final rules = block == 'rules';
    final minutes = rules ? 0 : int.tryParse(block.split(':').last) ?? 1;
    return Container(
      margin: const EdgeInsets.fromLTRB(16, 4, 16, 12),
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(12), border: Border.all(color: MagnupColors.border)),
      child: Row(children: [
        Icon(rules ? Icons.gavel_rounded : Icons.hourglass_top_rounded, color: MagnupColors.warning),
        const SizedBox(width: 12),
        Expanded(
          child: Text(rules
              ? l10n.modGateRulesMsg
              : l10n.modGateAgeMsg(minutes)),
        ),
        if (rules) FilledButton(onPressed: () => showRulesDialog(context, accountId), child: Text(l10n.modReadRules)),
      ]),
    );
  }
}

/// A compact line for the open-report count in menus.
class ReportsBadge extends StatelessWidget {
  const ReportsBadge({super.key, required this.count});
  final int count;

  @override
  Widget build(BuildContext context) {
    if (count <= 0) return const SizedBox.shrink();
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 1),
      decoration: BoxDecoration(color: MagnupColors.danger, borderRadius: BorderRadius.circular(10)),
      child: Text('$count', style: const TextStyle(color: Colors.white, fontSize: 12, fontWeight: FontWeight.w700)),
    );
  }
}

