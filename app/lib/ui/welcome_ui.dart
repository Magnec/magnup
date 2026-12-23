// The welcome flow (karar 0048 §D): a newcomer reads the rules (accepts them when the
// server asks), picks interest roles and is pointed at the "introduce yourself" channel.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

bool welcomePending(AccountSession s) => s.isMagnup && (s.safety['welcome'] as Map?)?['pending'] == true;

/// Shown above the composer until the welcome steps are done.
class WelcomeBanner extends StatelessWidget {
  const WelcomeBanner({super.key, required this.accountId});
  final String accountId;

  @override
  Widget build(BuildContext context) {
    final phone = MediaQuery.sizeOf(context).width < 600;
    final s = AppScope.of(context).sessions[accountId];
    return Container(
      margin: const EdgeInsets.fromLTRB(16, 4, 16, 12),
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      decoration: BoxDecoration(
        color: MagnupColors.accent.withValues(alpha: 0.08),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: MagnupColors.accent.withValues(alpha: 0.5)),
      ),
      child: Row(children: [
        Icon(Icons.waving_hand_outlined, color: MagnupColors.accent),
        const SizedBox(width: 12),
        Expanded(
          child: Text(phone ? l10n.welcomeBannerPhone : l10n.welcomeBanner(s?.network ?? s?.info.name ?? l10n.welcomeServerFallback)),
        ),
        const SizedBox(width: 8),
        FilledButton(onPressed: () => showWelcomeDialog(context, accountId), child: Text(l10n.commonStart)),
      ]),
    );
  }
}

Future<void> showWelcomeDialog(BuildContext context, String accountId) {
  final phone = MediaQuery.sizeOf(context).width < 600;
  return showDialog<void>(
    context: context,
    builder: (_) => phone
        ? Dialog.fullscreen(child: _WelcomeFlow(accountId: accountId))
        : Dialog(clipBehavior: Clip.antiAlias, child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 560, maxHeight: 720), child: _WelcomeFlow(accountId: accountId))),
  );
}

class _WelcomeFlow extends StatefulWidget {
  const _WelcomeFlow({required this.accountId});
  final String accountId;

  @override
  State<_WelcomeFlow> createState() => _WelcomeFlowState();
}

class _WelcomeFlowState extends State<_WelcomeFlow> {
  Map<String, dynamic>? _w;
  final Set<int> _picked = {};
  bool _busy = false;
  String? _error;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_w == null) _load();
  }

  Future<void> _load() async {
    final r = await AppScope.of(context).mreq(widget.accountId, 'welcome.get');
    if (!mounted) return;
    setState(() {
      if (!r.ok) {
        _error = r.message;
        return;
      }
      _w = r.r;
      _picked
        ..clear()
        ..addAll([for (final x in (r.r['roles'] as List<dynamic>? ?? [])) if (x['selected'] == true) (x['id'] as num).toInt()]);
    });
  }

  bool get _mustAccept => _w?['rules_required'] == true && _w?['rules_accepted'] == null;

  Future<void> _accept() async {
    final app = AppScope.of(context);
    setState(() => _busy = true);
    await app.acceptRules(widget.accountId);
    await _load();
    if (mounted) setState(() => _busy = false);
  }

  Future<void> _finish() async {
    final app = AppScope.of(context);
    setState(() {
      _busy = true;
      _error = null;
    });
    if ((_w?['roles'] as List?)?.isNotEmpty == true) {
      final r = await app.mreq(widget.accountId, 'welcome.roles', {'roles': _picked.toList()});
      if (!r.ok) {
        if (mounted) {
          setState(() {
            _busy = false;
            _error = r.err['msg'] as String? ?? r.message;
          });
        }
        return;
      }
    }
    final r = await app.mreq(widget.accountId, 'welcome.done');
    if (!mounted) return;
    if (!r.ok) {
      setState(() {
        _busy = false;
        _error = r.message;
      });
      return;
    }
    final intro = _w?['intro_channel'] as String?;
    Navigator.pop(context);
    if (intro != null) app.select(widget.accountId, intro);
  }

  Widget _step(int n, String title, {bool done = false}) => Padding(
        padding: const EdgeInsets.only(top: 20, bottom: 10),
        child: Row(children: [
          Container(
            width: 26,
            height: 26,
            alignment: Alignment.center,
            decoration: BoxDecoration(color: done ? MagnupColors.online : MagnupColors.accent, shape: BoxShape.circle),
            child: done ? const Icon(Icons.check, size: 16, color: Colors.white) : Text('$n', style: const TextStyle(color: Colors.white, fontWeight: FontWeight.w800, fontSize: 13)),
          ),
          const SizedBox(width: 10),
          Expanded(child: Text(title, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w800))),
        ]),
      );

  @override
  Widget build(BuildContext context) {
    final w = _w;
    final phone = MediaQuery.sizeOf(context).width < 600;
    if (w == null) {
      return Center(child: _error != null ? Padding(padding: const EdgeInsets.all(24), child: Text(_error!)) : const CircularProgressIndicator());
    }
    final roles = (w['roles'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    final max = (w['max_roles'] as num?)?.toInt() ?? 0;
    final rules = (w['rules'] as String? ?? '').trim();
    final intro = w['intro_channel'] as String?;
    var n = 0;
    return Material(
      color: MagnupColors.panel,
      child: SafeArea(
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Expanded(
            child: ListView(padding: EdgeInsets.fromLTRB(phone ? 18 : 28, 24, phone ? 18 : 28, 12), children: [
              Text(l10n.welcomeTitle(w['server']), style: TextStyle(fontSize: phone ? 21 : 24, fontWeight: FontWeight.w800)),
              if ((w['welcome'] as String? ?? '').isNotEmpty) ...[
                const SizedBox(height: 8),
                Text(w['welcome'] as String, style: TextStyle(color: MagnupColors.muted, fontSize: 15, height: 1.4)),
              ],
              if (rules.isNotEmpty) ...[
                _step(++n, l10n.welcomeRules, done: !_mustAccept && w['rules_required'] == true),
                Container(
                  constraints: const BoxConstraints(maxHeight: 220),
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(12), border: Border.all(color: MagnupColors.border)),
                  child: SingleChildScrollView(child: SelectableText(rules, style: const TextStyle(fontSize: 14.5, height: 1.5))),
                ),
                if (_mustAccept) ...[
                  const SizedBox(height: 10),
                  Align(
                    alignment: AlignmentDirectional.centerStart,
                    child: FilledButton.icon(onPressed: _busy ? null : _accept, icon: const Icon(Icons.check), label: Text(l10n.welcomeAccept)),
                  ),
                ],
              ],
              if (roles.isNotEmpty) ...[
                _step(++n, l10n.welcomeInterests),
                Text(max > 0 ? l10n.welcomeInterestsMax(max) : l10n.welcomeInterestsAny,
                    style: TextStyle(color: MagnupColors.muted, fontSize: 13.5)),
                const SizedBox(height: 10),
                Opacity(
                  opacity: _mustAccept ? 0.5 : 1,
                  child: Wrap(spacing: 8, runSpacing: 8, children: [
                    for (final r in roles)
                      Tooltip(
                        message: r['description'] as String? ?? '',
                        child: FilterChip(
                          selected: _picked.contains((r['id'] as num).toInt()),
                          avatar: (r['emoji'] as String? ?? '').isEmpty ? null : Text(r['emoji'] as String),
                          label: Text(r['name'] as String? ?? ''),
                          onSelected: _mustAccept
                              ? null
                              : (on) => setState(() {
                                    final id = (r['id'] as num).toInt();
                                    if (on && max > 0 && _picked.length >= max) return;
                                    on ? _picked.add(id) : _picked.remove(id);
                                  }),
                        ),
                      ),
                  ]),
                ),
              ],
              if (intro != null) ...[
                _step(++n, l10n.welcomeIntro),
                Text(l10n.welcomeIntroHelp(intro), style: TextStyle(color: MagnupColors.muted, fontSize: 14)),
              ],
              if (_error != null) ...[const SizedBox(height: 14), Text(_error!, style: TextStyle(color: MagnupColors.danger))],
            ]),
          ),
          Divider(height: 1, color: MagnupColors.border),
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 10, 16, 12),
            child: Row(children: [
              TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonLater)),
              const Spacer(),
              FilledButton(onPressed: _busy || _mustAccept ? null : _finish, child: Text(intro != null ? l10n.welcomeFinishGo(intro) : l10n.commonFinish)),
            ]),
          ),
        ]),
      ),
    );
  }
}
