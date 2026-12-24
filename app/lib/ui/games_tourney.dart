// Turnuvalar (karar 0048 §E; docs/TURNUVA.md): the games lobby's second tab. Tournaments
// that run, take registrations or ended; a tournament's page with its bracket (eleme) or
// rounds and standings (lig, İsviçre usulü), joining and leaving, "Masana git" when my
// match's table is open, and for those who may: opening, starting and cancelling one.

import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'game_kit.dart';
import 'game_room.dart' show RankBadge;
import 'game_screen.dart';
import 'games_ui.dart' show clockKind, gameArt, gameBackdrop, timeLabel;
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

String _fmt(int ms) {
  final d = DateTime.fromMillisecondsSinceEpoch(ms);
  final months = [for (var i = 1; i <= 12; i++) l10n.monthName('$i')];
  final now = DateTime.now();
  final hm = '${d.hour.toString().padLeft(2, '0')}:${d.minute.toString().padLeft(2, '0')}';
  if (d.year == now.year && d.month == now.month && d.day == now.day) return l10n.laterToday(hm);
  final tomorrow = now.add(const Duration(days: 1));
  if (d.year == tomorrow.year && d.month == tomorrow.month && d.day == tomorrow.day) return l10n.laterTomorrow(hm);
  return l10n.trDate(l10n.dateDayMonth(months[d.month - 1], '${d.day}'), hm);
}

String _until(int ms) {
  final d = DateTime.fromMillisecondsSinceEpoch(ms).difference(DateTime.now());
  if (d.isNegative) return l10n.trSoon;
  if (d.inMinutes < 1) return l10n.dsInSeconds(d.inSeconds);
  if (d.inHours < 1) return l10n.dsInMinutes(d.inMinutes);
  if (d.inDays < 1) return l10n.dsInHoursMinutes(d.inHours, d.inMinutes % 60);
  return l10n.trInDays(d.inDays);
}

String _points(Object? p) {
  final v = (p as num?)?.toDouble() ?? 0;
  final whole = v.floor();
  final half = v - whole >= 0.5;
  if (!half) return '$whole';
  return whole == 0 ? '½' : '$whole½';
}

Map<String, String> get _formatAbout => {
  'elim': l10n.trAboutElim,
  'league': l10n.trAboutLeague,
  'swiss': l10n.trAboutSwiss,
};

/// Okey and 101 okey play at tables of four (karar 0050 §B).
bool _group(String? kind) => kind == 'okey' || kind == 'okey101';

Map<String, String> get _groupFormatAbout => {
  'elim': l10n.trGAboutElim,
  'league': l10n.trGAboutLeague,
  'swiss': l10n.trGAboutSwiss,
};

String _aboutOf(Map t) => (_group(t['kind'] as String?) ? _groupFormatAbout : _formatAbout)[t['format']] ?? '';

const _formatIcon = {'elim': Icons.account_tree_outlined, 'league': Icons.grid_view_rounded, 'swiss': Icons.shuffle_rounded};

Color _statusColor(String s) => switch (s) {
      'running' => const Color(0xFF3DDC84),
      'open' => MagnupColors.accent,
      'done' => GameMat.gold,
      _ => MagnupColors.muted,
    };

String _statusText(Map<String, dynamic> t) => switch (t['status']) {
      'running' => t['round_name'] != null ? l10n.trRunningRound(t['round_name']) : l10n.trRunning,
      'open' => l10n.trOpen,
      'done' => l10n.gBadgeDone,
      'cancelled' => l10n.tourneyCancelledShort,
      _ => '${t['status']}',
    };

class TourneyView extends StatefulWidget {
  const TourneyView({super.key, required this.session});
  final AccountSession session;

  @override
  State<TourneyView> createState() => _TourneyViewState();
}

class _TourneyViewState extends State<TourneyView> {
  bool _loaded = false, _canCreate = false;
  String? _error;
  List<Map<String, dynamic>> _kinds = [];

  String get _acc => widget.session.info.id;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _load());
  }

  Future<void> _load() async {
    final r = await AppScope.of(context).mreq(_acc, 'tourney.list');
    if (!mounted) return;
    if (!r.ok) {
      setState(() {
        _loaded = true;
        _error = r.message;
      });
      return;
    }
    final s = widget.session;
    for (final x in (r.r['tournaments'] as List? ?? const [])) {
      final t = (x as Map).cast<String, dynamic>();
      s.tourneys[(t['id'] as num).toInt()] = t;
    }
    setState(() {
      _loaded = true;
      _error = null;
      _canCreate = r.r['can_create'] == true;
      _kinds = [for (final k in (r.r['kinds'] as List? ?? const [])) (k as Map).cast<String, dynamic>()];
    });
  }

  Future<void> _create() async {
    final made = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _CreateTourney(session: widget.session, kinds: _kinds));
    if (made == null || !mounted) return;
    final r = await AppScope.of(context).mreq(_acc, 'tourney.create', made);
    if (!mounted) return;
    if (!r.ok) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.message)));
      return;
    }
    final t = (r.r['tournament'] as Map).cast<String, dynamic>();
    widget.session.tourneys[(t['id'] as num).toInt()] = t;
    await openTourney(context, _acc, (t['id'] as num).toInt());
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final s = widget.session;
    final all = s.tourneys.values.toList();
    int order(Map<String, dynamic> t) => switch (t['status']) { 'running' => 0, 'open' => 1, _ => 2 };
    all.sort((a, b) {
      final o = order(a).compareTo(order(b));
      if (o != 0) return o;
      final sa = (a['starts'] as num?)?.toInt() ?? 0, sb = (b['starts'] as num?)?.toInt() ?? 0;
      return order(a) == 1 ? sa.compareTo(sb) : sb.compareTo(sa);
    });
    final live = all.where((t) => t['status'] == 'running').toList();
    final open = all.where((t) => t['status'] == 'open').toList();
    final past = all.where((t) => t['status'] == 'done' || t['status'] == 'cancelled').take(12).toList();
    return LayoutBuilder(builder: (context, c) {
      final phone = c.maxWidth < 600;
      final cols = c.maxWidth > 1100 ? 3 : (c.maxWidth > 680 ? 2 : 1);
      Widget grid(List<Map<String, dynamic>> list) => LayoutBuilder(builder: (context, cc) {
            final w = (cc.maxWidth - 14 * (cols - 1)) / cols;
            return Wrap(spacing: 14, runSpacing: 14, children: [for (final t in list) SizedBox(width: w, child: _TourneyCard(session: s, t: t))]);
          });
      Widget heading(IconData icon, String text, int n) => Padding(
            padding: const EdgeInsets.only(bottom: 12, top: 6),
            child: Row(children: [
              Icon(icon, size: 19, color: MagnupColors.accent),
              const SizedBox(width: 8),
              Text(text, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w800)),
              const SizedBox(width: 8),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1),
                decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(10)),
                child: Text('$n', style: TextStyle(color: MagnupColors.muted, fontWeight: FontWeight.w700, fontSize: 12)),
              ),
            ]),
          );
      return RefreshIndicator(
        onRefresh: _load,
        child: ListView(
          padding: EdgeInsets.fromLTRB(phone ? 12 : 24, phone ? 12 : 18, phone ? 12 : 24, 40),
          children: [
            Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 1440),
                child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                  _Hero(phone: phone, canCreate: _canCreate, onCreate: _create, live: live.length, open: open.length),
                  const SizedBox(height: 22),
                  if (!_loaded) const Center(child: Padding(padding: EdgeInsets.all(30), child: CircularProgressIndicator())),
                  if (_error != null)
                    Padding(
                      padding: const EdgeInsets.all(20),
                      child: Column(children: [
                        Text(l10n.trLoadFailed(_error), textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)),
                        const SizedBox(height: 8),
                        TextButton(onPressed: _load, child: Text(l10n.commonRetry)),
                      ]),
                    ),
                  if (_loaded && _error == null && all.isEmpty)
                    Container(
                      padding: const EdgeInsets.symmetric(vertical: 30, horizontal: 20),
                      decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(16), border: Border.all(color: MagnupColors.border)),
                      child: Column(children: [
                        Icon(Icons.emoji_events_outlined, size: 38, color: MagnupColors.muted),
                        const SizedBox(height: 10),
                        Text(l10n.trNone, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 16)),
                        const SizedBox(height: 4),
                        Text(
                          _canCreate ? l10n.trNoneCreate : l10n.trNoneMember,
                          textAlign: TextAlign.center,
                          style: TextStyle(color: MagnupColors.muted),
                        ),
                        if (_canCreate) ...[
                          const SizedBox(height: 14),
                          FilledButton.icon(onPressed: _create, icon: const Icon(Icons.add_rounded), label: Text(l10n.trCreate)),
                        ],
                      ]),
                    ),
                  if (live.isNotEmpty) ...[heading(Icons.play_circle_outline_rounded, l10n.trLive, live.length), grid(live), const SizedBox(height: 22)],
                  if (open.isNotEmpty) ...[heading(Icons.how_to_reg_outlined, l10n.trOpen, open.length), grid(open), const SizedBox(height: 22)],
                  if (past.isNotEmpty) ...[heading(Icons.history_rounded, l10n.trFinished, past.length), grid(past)],
                ]),
              ),
            ),
          ],
        ),
      );
    });
  }
}

class _Hero extends StatelessWidget {
  const _Hero({required this.phone, required this.canCreate, required this.onCreate, required this.live, required this.open});
  final bool phone, canCreate;
  final VoidCallback onCreate;
  final int live, open;

  @override
  Widget build(BuildContext context) => ClipRRect(
        borderRadius: BorderRadius.circular(22),
        child: SizedBox(
          height: phone ? 140 : 150,
          child: Stack(children: [
            Positioned.fill(child: CustomPaint(painter: FeltPainter(seed: 41, color: const Color(0xFF1D3B5E), edge: const Color(0xFF10233A)))),
            if (!phone) const PositionedDirectional(end: 26, top: 18, bottom: 18, child: _BracketArt()),
            Padding(
              padding: EdgeInsetsDirectional.fromSTEB(phone ? 18 : 28, phone ? 16 : 20, phone ? 18 : 300, phone ? 16 : 20),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(l10n.trTitle, style: TextStyle(color: Colors.white, fontSize: phone ? 22 : 28, fontWeight: FontWeight.w900)),
                const SizedBox(height: 4),
                Text(l10n.trHeroSub, maxLines: 2, style: TextStyle(color: Colors.white.withValues(alpha: 0.78), fontSize: 13.5)),
                const Spacer(),
                Row(children: [
                  if (canCreate)
                    FilledButton.icon(
                      style: FilledButton.styleFrom(backgroundColor: GameMat.gold, foregroundColor: const Color(0xFF2A1D14)),
                      onPressed: onCreate,
                      icon: const Icon(Icons.add_rounded),
                      label: Text(l10n.trCreate, style: const TextStyle(fontWeight: FontWeight.w800)),
                    ),
                  if (canCreate) const SizedBox(width: 14),
                  Flexible(
                    child: Text(
                      [if (live > 0) l10n.trLiveN(live), if (open > 0) l10n.trOpenN(open), if (live == 0 && open == 0) l10n.trNoneOpen].join(' · '),
                      style: const TextStyle(color: GameMat.cream, fontWeight: FontWeight.w600),
                    ),
                  ),
                ]),
              ]),
            ),
          ]),
        ),
      );
}

/// A small bracket drawn on the hero.
class _BracketArt extends StatelessWidget {
  const _BracketArt();

  @override
  Widget build(BuildContext context) => SizedBox(width: 230, child: CustomPaint(painter: _BracketArtPainter()));
}

class _BracketArtPainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final line = Paint()
      ..color = Colors.white.withValues(alpha: 0.35)
      ..strokeWidth = 1.6
      ..style = PaintingStyle.stroke;
    final box = Paint()..color = Colors.white.withValues(alpha: 0.12);
    final h = size.height;
    const bw = 58.0, bh = 16.0;
    final ys = [h * 0.08, h * 0.32, h * 0.6, h * 0.84];
    for (final y in ys) {
      canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(0, y - bh / 2, bw, bh), const Radius.circular(4)), box);
    }
    final mid = [(ys[0] + ys[1]) / 2, (ys[2] + ys[3]) / 2];
    for (var k = 0; k < 2; k++) {
      final p = Path()
        ..moveTo(bw, ys[2 * k])
        ..lineTo(bw + 20, ys[2 * k])
        ..lineTo(bw + 20, ys[2 * k + 1])
        ..lineTo(bw, ys[2 * k + 1])
        ..moveTo(bw + 20, mid[k])
        ..lineTo(bw + 40, mid[k]);
      canvas.drawPath(p, line);
      canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(bw + 40, mid[k] - bh / 2, bw, bh), const Radius.circular(4)), box);
    }
    final x2 = bw * 2 + 40;
    final p = Path()
      ..moveTo(x2, mid[0])
      ..lineTo(x2 + 16, mid[0])
      ..lineTo(x2 + 16, mid[1])
      ..lineTo(x2, mid[1])
      ..moveTo(x2 + 16, h / 2)
      ..lineTo(x2 + 30, h / 2);
    canvas.drawPath(p, line);
    final cup = Offset(x2 + 46, h / 2);
    canvas.drawCircle(cup, 16, Paint()..color = GameMat.gold.withValues(alpha: 0.9));
    final tp = TextPainter(text: const TextSpan(text: '🏆', style: TextStyle(fontSize: 16)), textDirection: TextDirection.ltr)..layout();
    tp.paint(canvas, cup - Offset(tp.width / 2, tp.height / 2));
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}

class _TourneyCard extends StatelessWidget {
  const _TourneyCard({required this.session, required this.t});
  final AccountSession session;
  final Map<String, dynamic> t;

  @override
  Widget build(BuildContext context) {
    final kind = t['kind'] as String? ?? '';
    final players = (t['players'] as List? ?? const []);
    final me = session.nick?.toLowerCase();
    final joined = players.any((p) => '$p'.toLowerCase() == me);
    final status = t['status'] as String? ?? '';
    final role = (t['prize_role'] as Map?)?.cast<String, dynamic>();
    return Material(
      color: MagnupColors.panel,
      borderRadius: BorderRadius.circular(18),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: () => openTourney(context, session.info.id, (t['id'] as num).toInt()),
        child: Container(
          decoration: BoxDecoration(borderRadius: BorderRadius.circular(18), border: Border.all(color: joined ? MagnupColors.accent.withValues(alpha: 0.6) : MagnupColors.border)),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            SizedBox(
              height: 92,
              child: Stack(children: [
                Positioned.fill(child: CustomPaint(painter: gameBackdrop(kind))),
                PositionedDirectional(end: 0, top: 0, bottom: 0, width: 170, child: Padding(padding: const EdgeInsets.all(10), child: gameArt(kind, small: true))),
                Positioned.fill(
                  child: DecoratedBox(
                    decoration: BoxDecoration(gradient: LinearGradient(colors: [Colors.black.withValues(alpha: 0.72), Colors.black.withValues(alpha: 0.05)], stops: const [0.4, 1])),
                  ),
                ),
                PositionedDirectional(
                  start: 14,
                  top: 12,
                  end: 120,
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Container(
                      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
                      decoration: BoxDecoration(color: _statusColor(status).withValues(alpha: 0.2), borderRadius: BorderRadius.circular(8), border: Border.all(color: _statusColor(status).withValues(alpha: 0.7))),
                      child: Text(_statusText(t), style: TextStyle(color: _statusColor(status), fontSize: 11.5, fontWeight: FontWeight.w800)),
                    ),
                    const SizedBox(height: 6),
                    Text(t['name'] as String? ?? '', maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: Colors.white, fontSize: 17, fontWeight: FontWeight.w900)),
                  ]),
                ),
              ]),
            ),
            Padding(
              padding: const EdgeInsetsDirectional.fromSTEB(14, 10, 12, 12),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Row(children: [
                  Icon(_formatIcon[t['format']] ?? Icons.emoji_events_outlined, size: 16, color: MagnupColors.muted),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Text(
                      [t['kind_name'], t['format_name'], if (t['time'] != null) t['time']].join(' · '),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(color: MagnupColors.muted, fontSize: 13),
                    ),
                  ),
                ]),
                const SizedBox(height: 6),
                Row(children: [
                  Icon(Icons.groups_2_outlined, size: 16, color: MagnupColors.muted),
                  const SizedBox(width: 6),
                  Text(l10n.trPlayersOf(players.length, t['max_players']), style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 13)),
                  const SizedBox(width: 12),
                  Icon(Icons.schedule_rounded, size: 16, color: MagnupColors.muted),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Text(
                      status == 'open'
                          ? '${_fmt((t['starts'] as num).toInt())} · ${_until((t['starts'] as num).toInt())}'
                          : status == 'done'
                              ? l10n.tourneyWinner(t['winner'] ?? '—')
                              : (status == 'running' ? l10n.trRound(t['round'], t['rounds']) : _fmt((t['starts'] as num).toInt())),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(fontSize: 13, fontWeight: status == 'done' ? FontWeight.w800 : FontWeight.w500, color: status == 'done' ? GameMat.gold : null),
                    ),
                  ),
                ]),
                if (role != null || joined) ...[
                  const SizedBox(height: 8),
                  Wrap(spacing: 6, runSpacing: 6, children: [
                    if (joined) _Chip(icon: Icons.check_circle_rounded, text: l10n.trRegistered, color: MagnupColors.accent),
                    if (role != null) _Chip(icon: Icons.workspace_premium_outlined, text: l10n.trPrize(role['name']), color: GameMat.gold),
                  ]),
                ],
              ]),
            ),
          ]),
        ),
      ),
    );
  }
}

class _Chip extends StatelessWidget {
  const _Chip({required this.icon, required this.text, required this.color});
  final IconData icon;
  final String text;
  final Color color;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
        decoration: BoxDecoration(color: color.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(9), border: Border.all(color: color.withValues(alpha: 0.5))),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Icon(icon, size: 14, color: color),
          const SizedBox(width: 4),
          Flexible(child: Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: color, fontSize: 12, fontWeight: FontWeight.w700))),
        ]),
      );
}

// ------------------------------------------------------------------ a tournament's page

Future<void> openTourney(BuildContext context, String accountId, int id) => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => TourneyPage(accountId: accountId, id: id)));

class TourneyPage extends StatefulWidget {
  const TourneyPage({super.key, required this.accountId, required this.id});
  final String accountId;
  final int id;

  @override
  State<TourneyPage> createState() => _TourneyPageState();
}

class _TourneyPageState extends State<TourneyPage> {
  Map<String, dynamic>? _t;
  String? _error;
  bool _busy = false;
  int _tab = 0;
  int _rev = -1;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _load());
  }

  Future<void> _load() async {
    final r = await AppScope.of(context).mreq(widget.accountId, 'tourney.get', {'id': widget.id});
    if (!mounted) return;
    setState(() {
      if (r.ok) {
        _t = (r.r['tournament'] as Map).cast<String, dynamic>();
        _error = null;
      } else {
        _error = r.message;
      }
    });
  }

  Future<void> _call(String m, [Map<String, dynamic> extra = const {}]) async {
    setState(() => _busy = true);
    final r = await AppScope.of(context).mreq(widget.accountId, m, {'id': widget.id, ...extra});
    if (!mounted) return;
    setState(() {
      _busy = false;
      if (r.ok && r.r['tournament'] is Map) _t = (r.r['tournament'] as Map).cast<String, dynamic>();
    });
    if (!r.ok) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.message)));
  }

  Future<void> _goTable(int table) async {
    // Going to my table says I am ready (karar 0048 §E).
    final app = AppScope.of(context);
    await app.gameCall(widget.accountId, 'game.join', {'id': table});
    if (!mounted) return;
    await openGame(context, widget.accountId, table);
    if (mounted) _load();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    // A change elsewhere (a result, a new round): fetch the details again.
    if (s != null && s.tourneyRev != _rev) {
      final first = _rev == -1;
      _rev = s.tourneyRev;
      if (!first) WidgetsBinding.instance.addPostFrameCallback((_) => _load());
    }
    final t = _t;
    return Scaffold(
      backgroundColor: MagnupColors.bg,
      appBar: AppBar(
        title: Text(t?['name'] as String? ?? l10n.trTourney),
        actions: [IconButton(tooltip: l10n.commonRefresh, onPressed: _load, icon: const Icon(Icons.refresh_rounded))],
      ),
      body: t == null
          ? Center(child: _error != null ? Text(_error!, style: TextStyle(color: MagnupColors.muted)) : const CircularProgressIndicator())
          : LayoutBuilder(builder: (context, c) {
              final phone = c.maxWidth < 600;
              return ListView(padding: EdgeInsets.fromLTRB(phone ? 12 : 24, 14, phone ? 12 : 24, 40), children: [
                Center(
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 1200),
                    child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                      _header(t, phone),
                      const SizedBox(height: 16),
                      if (t['status'] != 'open') ...[
                        SegmentedButton<int>(
                          showSelectedIcon: false,
                          segments: [
                            ButtonSegment(value: 0, label: Text(t['format'] == 'elim' ? l10n.trBracket : l10n.trRounds)),
                            ButtonSegment(value: 1, label: Text(l10n.trStandings)),
                          ],
                          selected: {_tab},
                          onSelectionChanged: (v) => setState(() => _tab = v.first),
                        ),
                        const SizedBox(height: 14),
                        if (_tab == 0)
                          (t['format'] == 'elim' ? (_group(t['kind'] as String?) ? _GroupBracket(t: t, me: s?.nick, onTable: _openTable) : _Bracket(t: t, me: s?.nick, onTable: _openTable)) : _Rounds(t: t, me: s?.nick, onTable: _openTable))
                        else
                          (_group(t['kind'] as String?) ? _GroupStandings(t: t, me: s?.nick) : _Standings(t: t, me: s?.nick)),
                      ] else
                        _Registered(t: t, me: s?.nick),
                    ]),
                  ),
                ),
              ]);
            }),
    );
  }

  Future<void> _openTable(int table) => openGame(context, widget.accountId, table);

  Widget _header(Map<String, dynamic> t, bool phone) {
    final status = t['status'] as String? ?? '';
    final joined = t['joined'] == true;
    final my = (t['my_table'] as Map?)?.cast<String, dynamic>();
    final players = (t['players'] as List? ?? const []);
    final full = players.length >= ((t['max_players'] as num?)?.toInt() ?? 0);
    final role = (t['prize_role'] as Map?)?.cast<String, dynamic>();
    final manage = t['can_manage'] == true;
    Widget fact(IconData i, String text) => Padding(
          padding: const EdgeInsetsDirectional.only(end: 16, bottom: 6),
          child: Row(mainAxisSize: MainAxisSize.min, children: [Icon(i, size: 16, color: MagnupColors.muted), const SizedBox(width: 6), Text(text, style: const TextStyle(fontSize: 13.5))]),
        );
    return Container(
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(18), border: Border.all(color: MagnupColors.border)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          ClipRRect(
            borderRadius: BorderRadius.circular(12),
            child: SizedBox(width: 64, height: 64, child: Stack(children: [Positioned.fill(child: CustomPaint(painter: gameBackdrop(t['kind'] as String? ?? ''))), Positioned.fill(child: Padding(padding: const EdgeInsets.all(6), child: gameArt(t['kind'] as String? ?? '', small: true)))])),
          ),
          const SizedBox(width: 14),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(t['name'] as String? ?? '', style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w900)),
              const SizedBox(height: 4),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
                decoration: BoxDecoration(color: _statusColor(status).withValues(alpha: 0.15), borderRadius: BorderRadius.circular(8)),
                child: Text(_statusText(t), style: TextStyle(color: _statusColor(status), fontWeight: FontWeight.w800, fontSize: 12.5)),
              ),
            ]),
          ),
        ]),
        const SizedBox(height: 14),
        Wrap(children: [
          fact(Icons.sports_esports_outlined, [t['kind_name'], if (t['time'] != null) t['time']].join(' · ')),
          fact(_formatIcon[t['format']] ?? Icons.emoji_events_outlined, '${t['format_name']}${t['options']?['double'] == true ? ' (${l10n.trDouble})' : ''}'),
          fact(Icons.groups_2_outlined, l10n.trPlayersOf(players.length, t['max_players'])),
          fact(Icons.schedule_rounded, status == 'open' ? l10n.trStarts(_fmt((t['starts'] as num).toInt()), _until((t['starts'] as num).toInt())) : l10n.trStarted(_fmt((t['starts'] as num).toInt()))),
          fact(Icons.timer_outlined, _group(t['kind'] as String?) ? l10n.trForfeitBot(((t['forfeit'] as num?)?.toInt() ?? 300) ~/ 60) : l10n.trForfeit(((t['forfeit'] as num?)?.toInt() ?? 300) ~/ 60)),
          if (_group(t['kind'] as String?)) fact(Icons.view_module_outlined, [
            l10n.optHands((t['options']?['hands'] as num?)?.toInt() ?? 1),
            if (t['options']?['swap'] == true) l10n.optSwap,
            if (t['options']?['katlama'] == true) l10n.optDouble,
            if (t['options']?['indicator'] == true) l10n.optIndicator,
          ].join(' · ')),
          if (role != null) fact(Icons.workspace_premium_outlined, l10n.trPrizeRole(role['name'])),
          if (t['channel'] != null) fact(Icons.campaign_outlined, 'Duyurular: ${t['channel']}'),
          if (t['by'] != null) fact(Icons.person_outline_rounded, l10n.trBy(t['by'])),
        ]),
        if ((t['about'] as String? ?? '').isNotEmpty) Padding(padding: const EdgeInsets.only(top: 4), child: Text(t['about'] as String, style: TextStyle(color: MagnupColors.muted))),
        Padding(padding: const EdgeInsets.only(top: 6), child: Text(_aboutOf(t), style: TextStyle(color: MagnupColors.muted, fontSize: 12.5))),
        if (status == 'done' && t['winner'] != null)
          Container(
            margin: const EdgeInsets.only(top: 12),
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(color: GameMat.gold.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(12), border: Border.all(color: GameMat.gold.withValues(alpha: 0.5))),
            child: Row(children: [
              const Icon(Icons.emoji_events_rounded, color: GameMat.gold, size: 28),
              const SizedBox(width: 10),
              NickAvatar(nick: '${t['winner']}', size: 32),
              const SizedBox(width: 10),
              Expanded(child: Text(l10n.trWinner(t['winner']), style: const TextStyle(fontWeight: FontWeight.w900, fontSize: 16))),
            ]),
          ),
        const SizedBox(height: 12),
        Wrap(spacing: 8, runSpacing: 8, children: [
          if (my != null)
            FilledButton.icon(
              style: FilledButton.styleFrom(backgroundColor: GameMat.gold, foregroundColor: const Color(0xFF2A1D14)),
              onPressed: _busy ? null : () => _goTable((my['id'] as num).toInt()),
              icon: const Icon(Icons.table_restaurant_rounded),
              label: Text(l10n.trGoTable, style: const TextStyle(fontWeight: FontWeight.w800)),
            ),
          if (status == 'open' && !joined)
            FilledButton.icon(onPressed: _busy || full ? null : () => _call('tourney.join'), icon: const Icon(Icons.how_to_reg_rounded), label: Text(full ? l10n.trFull : l10n.commonJoin)),
          if (status == 'open' && joined) OutlinedButton.icon(onPressed: _busy ? null : () => _call('tourney.leave'), icon: const Icon(Icons.logout_rounded), label: Text(l10n.trUnregister)),
          if (status == 'running' && joined)
            TextButton.icon(
              onPressed: _busy
                  ? null
                  : () async {
                      final ok = await showDialog<bool>(
                        context: context,
                        builder: (ctx) => AlertDialog(
                          title: Text(l10n.trWithdrawQ),
                          scrollable: true,
                          content: Text(_group(t['kind'] as String?)
                              ? l10n.trWithdrawGroup
                              : l10n.trWithdraw1v1),
                          actions: [TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)), FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.gResign))],
                        ),
                      );
                      if (ok == true) await _call('tourney.leave');
                    },
              icon: const Icon(Icons.flag_outlined),
              label: Text(l10n.gResign),
            ),
          if (manage && status == 'open') OutlinedButton.icon(onPressed: _busy || players.length < 2 ? null : () => _call('tourney.start'), icon: const Icon(Icons.play_arrow_rounded), label: Text(l10n.trStartNow)),
          if (manage && (status == 'open' || status == 'running'))
            TextButton.icon(
              style: TextButton.styleFrom(foregroundColor: MagnupColors.danger),
              onPressed: _busy
                  ? null
                  : () async {
                      final ok = await showDialog<bool>(
                        context: context,
                        builder: (ctx) => AlertDialog(
                          title: Text(l10n.trCancelQ),
                          scrollable: true,
                          content: Text(l10n.trCancelBody),
                          actions: [TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)), FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.laterCancel))],
                        ),
                      );
                      if (ok == true) await _call('tourney.cancel');
                    },
              icon: const Icon(Icons.cancel_outlined),
              label: Text(l10n.laterCancel),
            ),
        ]),
      ]),
    );
  }
}

/// Before the start: who registered (with ratings, which decide the seeds).
class _Registered extends StatelessWidget {
  const _Registered({required this.t, required this.me});
  final Map<String, dynamic> t;
  final String? me;

  @override
  Widget build(BuildContext context) {
    final ps = [for (final p in (t['players_detail'] as List? ?? const [])) (p as Map).cast<String, dynamic>()]
      ..sort((a, b) => ((b['rating'] as num?) ?? 0).compareTo((a['rating'] as num?) ?? 0));
    return Container(
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(18), border: Border.all(color: MagnupColors.border)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(l10n.trSignedUp(ps.length), style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 15.5)),
        const SizedBox(height: 4),
        Text(l10n.trSeeding, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
        const SizedBox(height: 10),
        if (ps.isEmpty) Text(l10n.trNobodyYet, style: TextStyle(color: MagnupColors.muted)),
        for (final (i, p) in ps.indexed)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 5),
            child: Row(children: [
              SizedBox(width: 26, child: Text('${i + 1}.', style: TextStyle(color: MagnupColors.muted, fontFeatures: tabular))),
              NickAvatar(nick: p['user'] as String? ?? '', size: 28),
              const SizedBox(width: 10),
              Expanded(child: Text(p['user'] as String? ?? '', style: TextStyle(fontWeight: p['user'] == me ? FontWeight.w900 : FontWeight.w600))),
              RankBadge(rating: (p['rating'] as num?)?.toInt() ?? 1200, compact: true),
            ]),
          ),
      ]),
    );
  }
}

/// The standings table: points, games, and the tie-breaks of the format.
class _Standings extends StatelessWidget {
  const _Standings({required this.t, required this.me});
  final Map<String, dynamic> t;
  final String? me;

  @override
  Widget build(BuildContext context) {
    final rows = [for (final r in (t['standings'] as List? ?? const [])) (r as Map).cast<String, dynamic>()];
    final swiss = t['format'] == 'swiss', elim = t['format'] == 'elim';
    final rounds = (t['rounds'] as num?)?.toInt() ?? 0;
    String reached(int r) {
      if (r > rounds) return l10n.trChampion;
      final left = rounds - r;
      return switch (left) { 0 => l10n.trFinal, 1 => l10n.trSemi, 2 => l10n.trQuarter, _ => l10n.trRoundN(r) };
    }

    return Container(
      decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(18), border: Border.all(color: MagnupColors.border)),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: DataTable(
          columnSpacing: 22,
          columns: [
            const DataColumn(label: Text('#')),
            DataColumn(label: Text(l10n.trPlayer)),
            if (elim) DataColumn(label: Text(l10n.trReached)) else DataColumn(numeric: true, label: Text(l10n.trPointsCol)),
            DataColumn(numeric: true, label: Tooltip(message: l10n.trPwdlTip, child: Text(l10n.trPwdl))),
            if (swiss) DataColumn(numeric: true, label: Tooltip(message: l10n.trBuchholzTip, child: const Text('Buchholz'))),
            if (!elim) DataColumn(numeric: true, label: Tooltip(message: l10n.trSbTip, child: const Text('SB'))),
          ],
          rows: [
            for (final (i, r) in rows.indexed)
              DataRow(
                color: WidgetStatePropertyAll(r['user'] == me ? MagnupColors.accent.withValues(alpha: 0.08) : null),
                cells: [
                  DataCell(Row(mainAxisSize: MainAxisSize.min, children: [
                    if (i < 3 && t['status'] == 'done') Icon(Icons.emoji_events_rounded, size: 16, color: [GameMat.gold, const Color(0xFFC0C6CC), const Color(0xFFCD7F32)][i]) else Text('${i + 1}'),
                  ])),
                  DataCell(Row(mainAxisSize: MainAxisSize.min, children: [
                    NickAvatar(nick: r['user'] as String? ?? '', size: 24),
                    const SizedBox(width: 8),
                    Text('${r['user']}', style: TextStyle(fontWeight: FontWeight.w700, decoration: r['withdrawn'] == true ? TextDecoration.lineThrough : null)),
                    if (r['withdrawn'] == true) Text('  ${l10n.trWithdrawn}', style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
                  ])),
                  if (elim) DataCell(Text(reached(math.max(1, (r['reached'] as num?)?.toInt() ?? 1)))) else DataCell(Text(_points(r['points']), style: const TextStyle(fontWeight: FontWeight.w900, fontFeatures: tabular))),
                  DataCell(Text('${r['played']}  ${r['won']}  ${r['drawn']}  ${r['lost']}', style: const TextStyle(fontFeatures: tabular))),
                  if (swiss) DataCell(Text(_points(r['buchholz']), style: const TextStyle(fontFeatures: tabular))),
                  if (!elim) DataCell(Text(_points(r['sb']), style: const TextStyle(fontFeatures: tabular))),
                ],
              ),
          ],
        ),
      ),
    );
  }
}

/// A match line: two names, the result, and a live table to watch or play.
class _MatchBox extends StatelessWidget {
  const _MatchBox({required this.m, required this.me, required this.onTable, this.width});
  final Map<String, dynamic> m;
  final String? me;
  final void Function(int) onTable;
  final double? width;

  static const height = 96.0;

  @override
  Widget build(BuildContext context) {
    final a = m['a'] as String?, b = m['b'] as String?;
    final r = m['result'] as String?;
    final table = (m['table'] as Map?)?.cast<String, dynamic>();
    Widget side(String? name, bool won, bool lost) => Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
          child: Row(children: [
            if (name != null) NickAvatar(nick: name, size: 20) else Icon(Icons.remove_rounded, size: 18, color: MagnupColors.muted),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                name ?? 'bay',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(fontWeight: won ? FontWeight.w900 : FontWeight.w600, color: lost ? MagnupColors.muted : (name == me ? MagnupColors.accent : null), fontStyle: name == null ? FontStyle.italic : null),
              ),
            ),
            if (won) const Icon(Icons.check_rounded, size: 16, color: Color(0xFF3DDC84)),
            if (r == 'draw') Text('½', style: TextStyle(color: MagnupColors.muted, fontWeight: FontWeight.w800)),
          ]),
        );
    final mine = me != null && (a == me || b == me);
    return Container(
      width: width,
      height: height,
      decoration: BoxDecoration(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: mine && r == null ? MagnupColors.accent : MagnupColors.border, width: mine && r == null ? 1.5 : 1),
      ),
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        side(a, r == 'a' || r == 'bye', r == 'b' || r == 'none'),
        Divider(height: 1, color: MagnupColors.border),
        side(b, r == 'b', r == 'a' || r == 'none'),
        const Spacer(),
        if (r == null && table != null)
          InkWell(
            onTap: () => onTable((table['id'] as num).toInt()),
            child: Container(
              height: 22,
              decoration: BoxDecoration(color: (table['status'] == 'playing' ? const Color(0xFF3DDC84) : MagnupColors.accent).withValues(alpha: 0.12), borderRadius: const BorderRadius.vertical(bottom: Radius.circular(9))),
              child: Row(mainAxisAlignment: MainAxisAlignment.center, children: [
                Icon(table['status'] == 'playing' ? Icons.visibility_outlined : Icons.hourglass_top_rounded, size: 14, color: table['status'] == 'playing' ? const Color(0xFF3DDC84) : MagnupColors.accent),
                const SizedBox(width: 5),
                Text(table['status'] == 'playing' ? (mine ? l10n.trPlayingBack : l10n.trPlayingWatch) : l10n.trTableWaiting, style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w700)),
              ]),
            ),
          )
        else if ((m['reason'] as String? ?? '').isNotEmpty && r != 'bye')
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 0, 10, 5),
            child: Tooltip(message: m['reason'] as String, child: Text(m['reason'] as String, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 11.5))),
          )
        else
          const SizedBox(height: 22),
      ]),
    );
  }
}

/// An elimination bracket: a column per round, lines joining each pair to the next match.
/// What a tournament page draws at most, whatever a server sends: rounds (an elimination
/// of 4096 players has 12) and matches in a round.
const trMaxRounds = 12;
const trMaxMatches = 512;

List<Map<String, dynamic>> _roundsDetail(Map<String, dynamic> t) =>
    [for (final r in (t['rounds_detail'] as List? ?? const []).take(trMaxRounds)) (r as Map).cast<String, dynamic>()];

int _totalRounds(Map<String, dynamic> t, List<Map<String, dynamic>> rounds) =>
    math.max((t['rounds'] as num?)?.toInt() ?? rounds.length, rounds.length).clamp(0, trMaxRounds);

/// For tests: how many rounds a tournament page draws.
@visibleForTesting
int debugTotalRounds(Map<String, dynamic> t) => _totalRounds(t, _roundsDetail(t));

class _Bracket extends StatelessWidget {
  const _Bracket({required this.t, required this.me, required this.onTable});
  final Map<String, dynamic> t;
  final String? me;
  final void Function(int) onTable;

  @override
  Widget build(BuildContext context) {
    final rounds = _roundsDetail(t);
    final total = _totalRounds(t, rounds);
    if (rounds.isEmpty) return const SizedBox();
    final first = math.min((rounds.first['matches'] as List).length, trMaxMatches);
    const boxW = 200.0, gapX = 46.0, slotH = _MatchBox.height + 18;
    final height = math.max(first, 1) * slotH;
    final width = total * boxW + (total - 1) * gapX;
    final kids = <Widget>[];
    for (var r = 0; r < total; r++) {
      final matches = r < rounds.length ? [for (final m in (rounds[r]['matches'] as List)) (m as Map).cast<String, dynamic>()] : <Map<String, dynamic>>[];
      final count = first ~/ (1 << r);
      final cell = height / math.max(count, 1);
      final x = r * (boxW + gapX);
      final name = r < rounds.length ? rounds[r]['name'] as String : (total - r == 1 ? l10n.trFinal : (total - r == 2 ? l10n.trSemi : l10n.trRoundN(r + 1)));
      kids.add(PositionedDirectional(start: x, top: 0, width: boxW, child: Text(name, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted, fontWeight: FontWeight.w800, fontSize: 12.5))));
      for (var k = 0; k < count; k++) {
        final m = matches.where((m) => (m['slot'] as num?)?.toInt() == k).firstOrNull;
        final cy = 24 + cell * k + cell / 2;
        kids.add(PositionedDirectional(
          start: x,
          top: cy - _MatchBox.height / 2,
          width: boxW,
          child: m == null
              ? Container(height: _MatchBox.height, decoration: BoxDecoration(borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border.withValues(alpha: 0.6))), alignment: Alignment.center, child: Text('—', style: TextStyle(color: MagnupColors.muted)))
              : _MatchBox(m: m, me: me, onTable: onTable, width: boxW),
        ));
      }
    }
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(18), border: Border.all(color: MagnupColors.border)),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: SizedBox(
          width: width,
          height: height + 30,
          child: Stack(children: [
            Positioned.fill(child: CustomPaint(painter: _BracketLines(rounds: total, first: first, boxW: boxW, gapX: gapX, height: height, color: MagnupColors.border))),
            ...kids,
            if (t['status'] == 'done' && t['winner'] != null)
              PositionedDirectional(
                end: 0,
                top: 0,
                child: Row(children: [const Icon(Icons.emoji_events_rounded, color: GameMat.gold, size: 18), const SizedBox(width: 4), Text('${t['winner']}', style: const TextStyle(fontWeight: FontWeight.w900))]),
              ),
          ]),
        ),
      ),
    );
  }
}

class _BracketLines extends CustomPainter {
  _BracketLines({required this.rounds, required this.first, required this.boxW, required this.gapX, required this.height, required this.color});
  final int rounds, first;
  final double boxW, gapX, height;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = color
      ..strokeWidth = 1.5
      ..style = PaintingStyle.stroke;
    for (var r = 0; r < rounds - 1; r++) {
      final count = first ~/ (1 << r);
      final cell = height / math.max(count, 1);
      final x = r * (boxW + gapX) + boxW;
      for (var k = 0; k + 1 < count; k += 2) {
        final y1 = 24 + cell * k + cell / 2, y2 = 24 + cell * (k + 1) + cell / 2;
        final mid = (y1 + y2) / 2;
        final path = Path()
          ..moveTo(x, y1)
          ..lineTo(x + gapX / 2, y1)
          ..lineTo(x + gapX / 2, y2)
          ..lineTo(x, y2)
          ..moveTo(x + gapX / 2, mid)
          ..lineTo(x + gapX, mid);
        canvas.drawPath(path, p);
      }
    }
  }

  @override
  bool shouldRepaint(_BracketLines o) => o.rounds != rounds || o.first != first || o.color != color;
}

/// League and Swiss: the rounds one under the other.
class _Rounds extends StatelessWidget {
  const _Rounds({required this.t, required this.me, required this.onTable});
  final Map<String, dynamic> t;
  final String? me;
  final void Function(int) onTable;

  @override
  Widget build(BuildContext context) {
    final rounds = [for (final r in (t['rounds_detail'] as List? ?? const [])) (r as Map).cast<String, dynamic>()];
    final current = (t['round'] as num?)?.toInt() ?? 0;
    final shown = rounds.reversed.where((r) => ((r['round'] as num?)?.toInt() ?? 0) <= current || t['status'] != 'running').toList();
    final upcoming = rounds.where((r) => ((r['round'] as num?)?.toInt() ?? 0) > current && t['status'] == 'running').length;
    return LayoutBuilder(builder: (context, c) {
      final cols = c.maxWidth > 900 ? 3 : (c.maxWidth > 560 ? 2 : 1);
      final w = (c.maxWidth - 32 - 10 * (cols - 1)) / cols;
      return Container(
        padding: const EdgeInsets.all(16),
        decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(18), border: Border.all(color: MagnupColors.border)),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          for (final r in shown) ...[
            Row(children: [
              Text('${r['name']}', style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 15)),
              if ((r['round'] as num?)?.toInt() == current && t['status'] == 'running') ...[
                const SizedBox(width: 8),
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 1),
                  decoration: BoxDecoration(color: const Color(0xFF3DDC84).withValues(alpha: 0.15), borderRadius: BorderRadius.circular(8)),
                  child: Text(l10n.agoNow, style: const TextStyle(color: const Color(0xFF3DDC84), fontSize: 11.5, fontWeight: FontWeight.w800)),
                ),
              ],
            ]),
            const SizedBox(height: 8),
            Wrap(spacing: 10, runSpacing: 10, children: [
              for (final m in (r['matches'] as List))
                _group(t['kind'] as String?) ? _TableBox(m: (m as Map).cast<String, dynamic>(), me: me, onTable: onTable, width: w) : _MatchBox(m: (m as Map).cast<String, dynamic>(), me: me, onTable: onTable, width: w),
            ]),
            const SizedBox(height: 16),
          ],
          if (upcoming > 0) Text(l10n.trMoreRounds(upcoming), style: TextStyle(color: MagnupColors.muted)),
        ]),
      );
    });
  }
}

// ------------------------------------------------------------------ four-player tables

/// A table of four (karar 0050 §B): its people with place, placement points and game
/// score, the computer seats, and the live table to watch or play.
class _TableBox extends StatelessWidget {
  const _TableBox({required this.m, required this.me, required this.onTable, this.width, this.elim = false});
  final Map<String, dynamic> m;
  final String? me;
  final void Function(int) onTable;
  final double? width;
  final bool elim;

  @override
  Widget build(BuildContext context) {
    final r = m['result'] as String?;
    final bye = r == 'bye';
    final table = (m['table'] as Map?)?.cast<String, dynamic>();
    final players = [for (final p in (m['players'] as List? ?? const [])) (p as Map).cast<String, dynamic>()];
    final bots = ((m['bots'] as num?)?.toInt() ?? 0).clamp(0, 3);
    final mine = me != null && players.any((p) => p['user'] == me);
    final order = [...players]..sort((a, b) => ((a['place'] as num?) ?? 9).compareTo((b['place'] as num?) ?? 9));
    final shown = r == 'done' ? order : players;
    Widget line(Map<String, dynamic> p) {
      final place = (p['place'] as num?)?.toInt();
      final through = p['through'] == true && r != null && elim;
      final name = p['user'] as String? ?? '?';
      return Padding(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
        child: Row(children: [
          SizedBox(
            width: 22,
            child: place == null
                ? const SizedBox()
                : Text('$place.', style: TextStyle(fontWeight: FontWeight.w800, color: place == 1 ? GameMat.gold : MagnupColors.muted, fontFeatures: tabular)),
          ),
          NickAvatar(nick: name, size: 20),
          const SizedBox(width: 8),
          Expanded(
            child: Text(name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(fontWeight: through ? FontWeight.w900 : FontWeight.w600, color: name == me ? MagnupColors.accent : (r == 'done' && elim && !through ? MagnupColors.muted : null))),
          ),
          if (p['points'] != null && !bye && !elim) Text('+${_points(p['points'])}', style: TextStyle(color: MagnupColors.muted, fontSize: 12, fontFeatures: tabular)),
          if (through) Padding(padding: const EdgeInsetsDirectional.only(start: 6), child: Tooltip(message: l10n.trThrough, child: const Icon(Icons.arrow_forward_rounded, size: 16, color: const Color(0xFF3DDC84)))),
        ]),
      );
    }

    return Container(
      width: width,
      decoration: BoxDecoration(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: mine && r == null ? MagnupColors.accent : MagnupColors.border, width: mine && r == null ? 1.5 : 1),
      ),
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(10, 7, 10, 3),
          child: Text(bye ? l10n.trBye : l10n.trTableN(((m['slot'] as num?)?.toInt() ?? 0) + 1), style: TextStyle(color: MagnupColors.muted, fontSize: 11.5, fontWeight: FontWeight.w800, letterSpacing: 0.3)),
        ),
        for (final p in shown) line(p),
        for (var i = 0; i < bots; i++)
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
            child: Row(children: [
              const SizedBox(width: 22),
              Icon(Icons.smart_toy_outlined, size: 18, color: MagnupColors.muted),
              const SizedBox(width: 8),
              Text(l10n.gComputer, style: TextStyle(color: MagnupColors.muted, fontStyle: FontStyle.italic)),
            ]),
          ),
        const SizedBox(height: 4),
        if (r == null && table != null)
          InkWell(
            onTap: () => onTable((table['id'] as num).toInt()),
            child: Container(
              constraints: const BoxConstraints(minHeight: 30),
              decoration: BoxDecoration(color: (table['status'] == 'playing' ? const Color(0xFF3DDC84) : MagnupColors.accent).withValues(alpha: 0.12), borderRadius: const BorderRadius.vertical(bottom: Radius.circular(9))),
              child: Row(mainAxisAlignment: MainAxisAlignment.center, children: [
                Icon(table['status'] == 'playing' ? Icons.visibility_outlined : Icons.hourglass_top_rounded, size: 14, color: table['status'] == 'playing' ? const Color(0xFF3DDC84) : MagnupColors.accent),
                const SizedBox(width: 5),
                Text(table['status'] == 'playing' ? (mine ? l10n.trPlayingBack : l10n.trPlayingWatch) : (mine ? l10n.trTableGo : l10n.trTableWaiting), style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w700)),
              ]),
            ),
          )
        else if ((m['reason'] as String? ?? '').isNotEmpty && !bye)
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 0, 10, 7),
            child: Tooltip(message: m['reason'] as String, child: Text(m['reason'] as String, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 11.5))),
          )
        else
          const SizedBox(height: 4),
      ]),
    );
  }
}

/// Masa elemesi: a column per round with its tables (and byes); the best two of each table
/// carry an arrow to the next round.
class _GroupBracket extends StatelessWidget {
  const _GroupBracket({required this.t, required this.me, required this.onTable});
  final Map<String, dynamic> t;
  final String? me;
  final void Function(int) onTable;

  @override
  Widget build(BuildContext context) {
    final rounds = _roundsDetail(t);
    final total = _totalRounds(t, rounds);
    if (rounds.isEmpty) return const SizedBox();
    return LayoutBuilder(builder: (context, c) {
      // Phones: the rounds one under the other; wider: side by side.
      final narrow = c.maxWidth < 560;
      const colW = 230.0;
      Widget column(int r) {
        final matches = r < rounds.length ? [for (final m in (rounds[r]['matches'] as List)) (m as Map).cast<String, dynamic>()] : <Map<String, dynamic>>[];
        final name = r < rounds.length ? rounds[r]['name'] as String : (total - r == 1 ? l10n.trFinal : l10n.trRoundN(r + 1));
        return SizedBox(
          width: narrow ? double.infinity : colW,
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Text(name, textAlign: narrow ? TextAlign.start : TextAlign.center, style: TextStyle(color: MagnupColors.muted, fontWeight: FontWeight.w800, fontSize: 12.5)),
            ),
            if (matches.isEmpty)
              Container(
                height: 120,
                decoration: BoxDecoration(borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border.withValues(alpha: 0.6))),
                alignment: Alignment.center,
                child: Text(l10n.trAfterPrev, style: TextStyle(color: MagnupColors.muted)),
              ),
            for (final m in matches) Padding(padding: const EdgeInsets.only(bottom: 10), child: _TableBox(m: m, me: me, onTable: onTable, elim: true)),
          ]),
        );
      }

      final winner = t['status'] == 'done' && t['winner'] != null
          ? Padding(
              padding: const EdgeInsets.only(bottom: 10),
              child: Row(children: [const Icon(Icons.emoji_events_rounded, color: GameMat.gold, size: 18), const SizedBox(width: 4), Text('${t['winner']}', style: const TextStyle(fontWeight: FontWeight.w900))]),
            )
          : const SizedBox();
      return Container(
        padding: const EdgeInsets.all(14),
        decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(18), border: Border.all(color: MagnupColors.border)),
        child: narrow
            ? Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [winner, for (var r = 0; r < total; r++) column(r)])
            : Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                winner,
                SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    for (var r = 0; r < total; r++) ...[
                      if (r > 0) Padding(padding: const EdgeInsets.fromLTRB(8, 60, 8, 0), child: Icon(Icons.chevron_right_rounded, color: MagnupColors.muted)),
                      column(r),
                    ],
                  ]),
                ),
              ]),
      );
    });
  }
}

/// Four-player standings: placement points (or the round reached), tables, firsts, game
/// score and (İsviçre usulü) Buchholz.
class _GroupStandings extends StatelessWidget {
  const _GroupStandings({required this.t, required this.me});
  final Map<String, dynamic> t;
  final String? me;

  @override
  Widget build(BuildContext context) {
    final rows = [for (final r in (t['standings'] as List? ?? const [])) (r as Map).cast<String, dynamic>()];
    final swiss = t['format'] == 'swiss', elim = t['format'] == 'elim';
    final rounds = (t['rounds'] as num?)?.toInt() ?? 0;
    String reached(int r) {
      if (r > rounds) return l10n.trChampion;
      return rounds - r == 0 ? l10n.trFinalTable : l10n.trRoundN(r);
    }

    return Container(
      decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(18), border: Border.all(color: MagnupColors.border)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: DataTable(
            columnSpacing: 20,
            columns: [
              const DataColumn(label: Text('#')),
              DataColumn(label: Text(l10n.trPlayer)),
              if (elim) DataColumn(label: Text(l10n.trReached)) else DataColumn(numeric: true, label: Tooltip(message: l10n.trRankPtsTip, child: Text(l10n.trPointsCol))),
              DataColumn(numeric: true, label: Tooltip(message: l10n.trTablesTip, child: Text(l10n.trTablesCol))),
              DataColumn(numeric: true, label: Tooltip(message: l10n.trWinsTip, child: const Text('1.'))),
              if (swiss) DataColumn(numeric: true, label: Tooltip(message: l10n.trBuchholzGTip, child: const Text('Buchholz'))),
              DataColumn(numeric: true, label: Tooltip(message: t['kind'] == 'okey101' ? l10n.trPenaltyInv : l10n.trHandPoints, child: Text(l10n.trGamePoints))),
            ],
            rows: [
              for (final (i, r) in rows.indexed)
                DataRow(
                  color: WidgetStatePropertyAll(r['user'] == me ? MagnupColors.accent.withValues(alpha: 0.08) : null),
                  cells: [
                    DataCell(i < 3 && t['status'] == 'done' ? Icon(Icons.emoji_events_rounded, size: 16, color: [GameMat.gold, const Color(0xFFC0C6CC), const Color(0xFFCD7F32)][i]) : Text('${i + 1}')),
                    DataCell(Row(mainAxisSize: MainAxisSize.min, children: [
                      NickAvatar(nick: r['user'] as String? ?? '', size: 24),
                      const SizedBox(width: 8),
                      Text('${r['user']}', style: TextStyle(fontWeight: FontWeight.w700, decoration: r['withdrawn'] == true ? TextDecoration.lineThrough : null)),
                      if (r['withdrawn'] == true) Text('  ${l10n.trWithdrawn}', style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
                    ])),
                    if (elim) DataCell(Text(reached(math.max(1, (r['reached'] as num?)?.toInt() ?? 1)))) else DataCell(Text(_points(r['points']), style: const TextStyle(fontWeight: FontWeight.w900, fontFeatures: tabular))),
                    DataCell(Text('${r['played'] ?? 0}', style: const TextStyle(fontFeatures: tabular))),
                    DataCell(Text('${r['firsts'] ?? 0}', style: const TextStyle(fontFeatures: tabular))),
                    if (swiss) DataCell(Text(_points(r['buchholz']), style: const TextStyle(fontFeatures: tabular))),
                    DataCell(Text('${r['score'] ?? 0}', style: const TextStyle(fontFeatures: tabular))),
                  ],
                ),
            ],
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 4, 16, 12),
          child: Text(
            elim ? l10n.trOrderElim : (swiss ? l10n.trOrderSwiss : l10n.trOrderLeague),
            style: TextStyle(color: MagnupColors.muted, fontSize: 12),
          ),
        ),
      ]),
    );
  }
}

// ------------------------------------------------------------------ opening one

class _CreateTourney extends StatefulWidget {
  const _CreateTourney({required this.session, required this.kinds});
  final AccountSession session;
  final List<Map<String, dynamic>> kinds;

  @override
  State<_CreateTourney> createState() => _CreateTourneyState();
}

class _CreateTourneyState extends State<_CreateTourney> {
  final _name = TextEditingController();
  final _about = TextEditingController();
  late String _kind = widget.kinds.isNotEmpty ? widget.kinds.first['key'] as String : 'chess';
  String _format = 'elim';
  int _startIn = 30; // minutes; 0 means a chosen date
  DateTime? _at;
  int _max = 16;
  int _rounds = 0;
  bool _double = false;
  Object? _time;
  int _forfeit = 300;
  int? _role;
  String? _channel;

  /// Four-player games: hands per table and 101's table rules.
  int? _hands;
  final Set<String> _rules101 = {};

  @override
  void dispose() {
    _name.dispose();
    _about.dispose();
    super.dispose();
  }

  Map<String, dynamic>? get _kindInfo => widget.session.gameKinds.where((k) => k['key'] == _kind).firstOrNull;

  Widget _label(String text) => Padding(
        padding: const EdgeInsets.only(bottom: 8, top: 16),
        child: Text(text.toUpperCase(), style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w800, letterSpacing: 0.8, color: MagnupColors.muted)),
      );

  Future<void> _pickDate() async {
    final now = DateTime.now();
    final d = await showDatePicker(context: context, firstDate: now, lastDate: now.add(const Duration(days: 30)), initialDate: _at ?? now);
    if (d == null || !mounted) return;
    final t = await showTimePicker(context: context, initialTime: TimeOfDay.fromDateTime(_at ?? now.add(const Duration(hours: 1))));
    if (t == null) return;
    setState(() {
      _at = DateTime(d.year, d.month, d.day, t.hour, t.minute);
      _startIn = 0;
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = widget.session;
    final phone = MediaQuery.sizeOf(context).width < 600;
    final info = _kindInfo;
    final times = (info?['times'] as List?) ?? const [];
    final time = _time ?? info?['default_time'];
    final channels = [for (final b in s.buffers.values) if (b.isChannel && !b.voiceRoom) b.name]..sort();
    final roles = s.roles.where((r) => r.builtin != 'everyone' && r.builtin != 'admin' && r.perms & P.admin == 0).toList();
    final starts = _startIn > 0 ? DateTime.now().add(Duration(minutes: _startIn)) : _at;
    final ok = _name.text.trim().isNotEmpty && starts != null;
    Widget choice<T>(T value, T group, String title, String sub, void Function(T) on, {IconData? icon}) {
      final sel = value == group;
      return InkWell(
        borderRadius: BorderRadius.circular(12),
        onTap: () => setState(() => on(value)),
        child: Container(
          width: phone ? double.infinity : 180,
          padding: const EdgeInsets.all(10),
          decoration: BoxDecoration(
            color: sel ? MagnupColors.accent.withValues(alpha: 0.12) : MagnupColors.panel2,
            borderRadius: BorderRadius.circular(12),
            border: Border.all(color: sel ? MagnupColors.accent : MagnupColors.border, width: sel ? 1.5 : 1),
          ),
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            if (icon != null) ...[Icon(icon, size: 20, color: sel ? MagnupColors.accent : MagnupColors.muted), const SizedBox(width: 8)],
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(title, style: const TextStyle(fontWeight: FontWeight.w800)),
                const SizedBox(height: 2),
                Text(sub, style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
              ]),
            ),
          ]),
        ),
      );
    }

    return Dialog(
      backgroundColor: MagnupColors.panel,
      insetPadding: EdgeInsets.all(phone ? 12 : 40),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(20)),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 640, maxHeight: 820),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsetsDirectional.fromSTEB(22, 18, 10, 0),
            child: Row(children: [
              const Icon(Icons.emoji_events_rounded, color: GameMat.gold),
              const SizedBox(width: 10),
              Expanded(child: Text(l10n.trCreate, style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w900))),
              IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.pop(context), icon: const Icon(Icons.close_rounded)),
            ]),
          ),
          Flexible(
            child: SingleChildScrollView(
              padding: const EdgeInsets.fromLTRB(22, 0, 22, 8),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                _label(l10n.commonName),
                TextField(controller: _name, maxLength: 60, onChanged: (_) => setState(() {}), decoration: InputDecoration(hintText: l10n.trNameHint, isDense: true, counterText: '')),
                _label(l10n.gameFallback),
                Wrap(spacing: 8, runSpacing: 8, children: [
                  for (final k in widget.kinds)
                    ChoiceChip(
                      avatar: Icon(gameIcon(k['key'] as String), size: 16),
                      label: Text(k['name'] as String),
                      selected: _kind == k['key'],
                      onSelected: (_) => setState(() {
                        _kind = k['key'] as String;
                        _time = null;
                        _hands = null;
                        if (_group(_kind) && _format == 'league' && _rounds == 0) _rounds = 3;
                      }),
                    ),
                ]),
                if (times.isNotEmpty) ...[
                  _label(clockKind(_kind) ? l10n.pollDuration : l10n.gTimeMove),
                  Wrap(spacing: 8, runSpacing: 8, children: [
                    for (final v in times)
                      if (v != 'none' && v != 0) ChoiceChip(label: Text(timeLabel(_kind, v)), selected: '$time' == '$v', onSelected: (_) => setState(() => _time = v)),
                  ]),
                ],
                if (_group(_kind)) ...[
                  _label(l10n.trHandsPerTable),
                  Wrap(spacing: 8, runSpacing: 8, children: [
                    for (final h in _kind == 'okey' ? const [2, 4, 6, 8] : const [1, 3, 5])
                      ChoiceChip(label: Text(l10n.optHands(h)), selected: (_hands ?? (_kind == 'okey' ? 4 : 1)) == h, onSelected: (_) => setState(() => _hands = h)),
                  ]),
                  const SizedBox(height: 6),
                  Text(_kind == 'okey' ? l10n.trOkeyScoring : l10n.trO101Scoring, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                ],
                if (_kind == 'okey101') ...[
                  _label(l10n.trTableRules),
                  for (final (k, t, sub) in [
                    ('swap', l10n.trSwap, l10n.trSwapSub),
                    ('katlama', l10n.trDoubling, l10n.trDoublingSub),
                    ('indicator', l10n.trShowInd, l10n.trShowIndSub),
                  ])
                    SwitchListTile(
                      contentPadding: EdgeInsets.zero,
                      dense: true,
                      value: _rules101.contains(k),
                      onChanged: (v) => setState(() => v ? _rules101.add(k) : _rules101.remove(k)),
                      title: Text(t),
                      subtitle: Text(sub),
                    ),
                  Text(l10n.trNoTeams, style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
                ],
                _label(l10n.trFormat),
                Wrap(spacing: 8, runSpacing: 8, children: _group(_kind)
                    ? [
                        choice('elim', _format, l10n.trTableElim, l10n.trTableElimSub, (v) => _format = v, icon: Icons.account_tree_outlined),
                        choice('league', _format, l10n.trPointLeague, l10n.trPointLeagueSub, (v) {
                              _format = v;
                              if (_rounds == 0) _rounds = 3;
                            }, icon: Icons.grid_view_rounded),
                        choice('swiss', _format, l10n.trSwissTables, l10n.trSwissTablesSub, (v) {
                              _format = v;
                              if (_rounds == 0) _rounds = 3;
                            }, icon: Icons.shuffle_rounded),
                      ]
                    : [
                        choice('elim', _format, l10n.trElim, l10n.trElimSub, (v) => _format = v, icon: Icons.account_tree_outlined),
                        choice('league', _format, l10n.trLeague, l10n.trLeagueSub, (v) => _format = v, icon: Icons.grid_view_rounded),
                        choice('swiss', _format, l10n.trSwiss, l10n.trSwissSub, (v) => _format = v, icon: Icons.shuffle_rounded),
                      ]),
                const SizedBox(height: 6),
                Text((_group(_kind) ? _groupFormatAbout : _formatAbout)[_format]!, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                if (_group(_kind) && _format != 'elim') ...[
                  _label(l10n.trRoundCount),
                  Wrap(spacing: 8, runSpacing: 8, children: [
                    for (final r in const [2, 3, 4, 5, 6]) ChoiceChip(label: Text(l10n.gRounds(r)), selected: (_rounds == 0 ? 3 : _rounds) == r, onSelected: (_) => setState(() => _rounds = r)),
                  ]),
                ],
                if (_format == 'swiss' && !_group(_kind)) ...[
                  _label(l10n.trRoundCount),
                  Wrap(spacing: 8, runSpacing: 8, children: [
                    ChoiceChip(label: Text(l10n.trAuto), selected: _rounds == 0, onSelected: (_) => setState(() => _rounds = 0)),
                    for (final r in const [3, 4, 5, 6, 7]) ChoiceChip(label: Text(l10n.gRounds(r)), selected: _rounds == r, onSelected: (_) => setState(() => _rounds = r)),
                  ]),
                ],
                if (_format == 'league' && !_group(_kind)) SwitchListTile(contentPadding: EdgeInsets.zero, value: _double, onChanged: (v) => setState(() => _double = v), title: Text(l10n.trDoubleRound), subtitle: Text(l10n.trDoubleRoundSub)),
                _label(l10n.trMaxPlayers),
                Wrap(spacing: 8, runSpacing: 8, children: [
                  for (final n in _format == 'league' && !_group(_kind) ? const [4, 6, 8, 10, 12, 16] : const [4, 8, 16, 32, 64]) ChoiceChip(label: Text('$n'), selected: _max == n, onSelected: (_) => setState(() => _max = n)),
                ]),
                _label(l10n.trStartLabel),
                Wrap(spacing: 8, runSpacing: 8, children: [
                  for (final (m, t) in [(15, l10n.laterInMinutes(15)), (30, l10n.laterInMinutes(30)), (60, l10n.laterIn1h), (180, l10n.laterIn3h)]) ChoiceChip(label: Text(t), selected: _startIn == m, onSelected: (_) => setState(() => _startIn = m)),
                  ActionChip(avatar: const Icon(Icons.event_rounded, size: 16), label: Text(_startIn == 0 && _at != null ? _fmt(_at!.millisecondsSinceEpoch) : l10n.evPickDate), onPressed: _pickDate),
                ]),
                _label(_group(_kind) ? l10n.trNoShowBotLabel : l10n.trNoShowLabel),
                Wrap(spacing: 8, runSpacing: 8, children: [
                  for (final (sec, t) in [(120, l10n.durMinutesShort(2)), (300, l10n.durMinutesShort(5)), (600, l10n.durMinutesShort(10)), (1200, l10n.durMinutesShort(20))]) ChoiceChip(label: Text(t), selected: _forfeit == sec, onSelected: (_) => setState(() => _forfeit = sec)),
                ]),
                _label(l10n.trPrizeRoleLabel),
                DropdownButtonFormField<int?>(
                  initialValue: _role,
                  isDense: true,
                  decoration: const InputDecoration(isDense: true),
                  items: [DropdownMenuItem<int?>(value: null, child: Text(l10n.trNoPrize)), for (final r in roles) DropdownMenuItem<int?>(value: r.id, child: Text(r.name))],
                  onChanged: (v) => setState(() => _role = v),
                ),
                _label(l10n.trAnnounce),
                DropdownButtonFormField<String?>(
                  initialValue: _channel,
                  isDense: true,
                  decoration: const InputDecoration(isDense: true),
                  items: [DropdownMenuItem<String?>(value: null, child: Text(l10n.trNoAnnounce)), for (final c in channels) DropdownMenuItem<String?>(value: c, child: Text(c))],
                  onChanged: (v) => setState(() => _channel = v),
                ),
                _label(l10n.evAbout),
                TextField(controller: _about, maxLength: 300, maxLines: 2, decoration: InputDecoration(isDense: true, hintText: l10n.trAboutHint)),
              ]),
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(22, 6, 22, 16),
            child: Row(children: [
              Expanded(child: Text(starts == null ? l10n.trPickStart : l10n.trStartsAt(_fmt(starts.millisecondsSinceEpoch)), style: TextStyle(color: MagnupColors.muted, fontSize: 12.5))),
              TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
              const SizedBox(width: 8),
              FilledButton.icon(
                onPressed: !ok
                    ? null
                    : () => Navigator.pop(context, {
                          'name': _name.text.trim(),
                          'kind': _kind,
                          'format': _format,
                          'starts': starts.millisecondsSinceEpoch,
                          'max_players': _max,
                          'forfeit': _forfeit,
                          if (_format == 'swiss' && _rounds > 0 && !_group(_kind)) 'rounds': _rounds,
                          if (_group(_kind) && _format != 'elim') 'rounds': _rounds == 0 ? 3 : _rounds,
                          if (_format == 'league' && !_group(_kind)) 'double': _double,
                          'options': {
                            if (clockKind(_kind)) 'time': time else if (time != null) 'move_time': time,
                            if (_group(_kind)) 'hands': _hands ?? (_kind == 'okey' ? 4 : 1),
                            for (final r in _rules101) if (_kind == 'okey101') r: true,
                          },
                          if (_role != null) 'prize_role': _role,
                          if (_channel != null) 'channel': _channel,
                          if (_about.text.trim().isNotEmpty) 'about': _about.text.trim(),
                        }),
                icon: const Icon(Icons.emoji_events_rounded, size: 18),
                label: Text(l10n.trOpenIt),
              ),
            ]),
          ),
        ]),
      ),
    );
  }
}
