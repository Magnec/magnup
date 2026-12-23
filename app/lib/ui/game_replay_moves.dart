// The move list of a recorded game (karar 0047): every recording frame is the spectator's
// view after a change, so the moves are read from the differences between frames. Chess
// uses its own algebraic notation (the server sends SAN); tavla, okey and the small games
// get a short readable line.

import 'package:flutter/material.dart';

import 'game_cards.dart' show cardName, suitNames;
import 'game_card_table.dart' show kingContractName;
import 'game_chess.dart' show chessSanSpans;
import 'game_dama.dart' show damaNotation;
import 'game_kit.dart';
import 'game_okey_tile.dart';
import 'game_room.dart' show asInt;
import '../l10n/l10n.dart';

/// One line of the list; [frame] is where the board jumps when it is chosen.
class ReplayMove {
  ReplayMove({required this.frame, required this.text, this.seat, this.san = false, this.dice});
  final int frame;
  final String text;
  final int? seat;

  /// The text is chess SAN (drawn with figurines).
  final bool san;

  /// A tavla roll (shown as two small dice).
  final List<int>? dice;
}

Map<String, dynamic> _view(Map<String, dynamic> f) => (f['view'] as Map?)?.cast<String, dynamic>() ?? const {};
List<dynamic> _list(Map<String, dynamic> v, String k) => v[k] as List<dynamic>? ?? const [];

List<String> get _xoxCells => [for (var i = 0; i < 9; i++) l10n.xoxCells('$i')];
Map<String, String> get _rpsNames => {'tas': l10n.rpsRock, 'kagit': l10n.rpsPaper, 'makas': l10n.rpsScissors};

/// Reads the moves of a recording.
List<ReplayMove> replayMoves(String kind, List<Map<String, dynamic>> frames, List<String> names) {
  String name(int? s) => s == null ? '' : (names.elementAtOrNull(s) ?? l10n.replayPlayerN(s + 1));
  final out = <ReplayMove>[];
  if (const {'pisti', 'batak', 'king'}.contains(kind)) return _cards(kind, frames, name);
  for (var i = 1; i < frames.length; i++) {
    final a = _view(frames[i - 1]), b = _view(frames[i]);
    final seat = asInt(frames[i]['seat']);
    switch (kind) {
      case 'chess':
        final ha = _list(a, 'history'), hb = _list(b, 'history');
        for (var k = ha.length; k < hb.length; k++) {
          out.add(ReplayMove(frame: i, text: '${hb[k]}', seat: k.isEven ? 0 : 1, san: true));
        }
      case 'tavla':
        out.addAll(_tavla(i, a, b, name));
      case 'okey':
        out.addAll(_okey(i, a, b, name));
      case 'okey101':
        out.addAll(_okey101(i, a, b, name));
      case 'dama':
        final ha = _list(a, 'history'), hb = _list(b, 'history');
        for (var k = ha.length; k < hb.length; k++) {
          out.add(ReplayMove(frame: i, text: '${k ~/ 2 + 1}. ${name(k.isEven ? 0 : 1)} · ${damaNotation('${hb[k]}')}', seat: k.isEven ? 0 : 1));
        }
      case 'xox':
        final ca = _list(a, 'cells'), cb = _list(b, 'cells');
        for (var k = 0; k < cb.length && k < 9; k++) {
          if (cb[k] != null && (k >= ca.length || ca[k] == null)) {
            final mark = '${cb[k]}';
            out.add(ReplayMove(frame: i, text: '$mark · ${_xoxCells[k]}', seat: mark == 'X' ? 0 : 1));
          }
        }
      case 'rps':
        final ra = _list(a, 'rounds'), rb = _list(b, 'rounds');
        for (var k = ra.length; k < rb.length; k++) {
          final r = (rb[k] as Map).cast<String, dynamic>();
          final picks = (r['picks'] as List?) ?? const [];
          final w = asInt(r['winner']);
          final p0 = _rpsNames[picks.elementAtOrNull(0)] ?? '?', p1 = _rpsNames[picks.elementAtOrNull(1)] ?? '?';
          out.add(ReplayMove(frame: i, text: l10n.replayRound(k + 1, p0, p1, w == null ? l10n.replayDraw : l10n.replayTook(name(w))), seat: w));
        }
      case 'dice':
        final ra = _list(a, 'rolls'), rb = _list(b, 'rolls');
        final hb = _list(b, 'history'), ha = _list(a, 'history');
        // A round that closed in this frame: the rolls are in its history entry.
        final closed = hb.length > ha.length ? (hb.last as List?) ?? const [] : null;
        final now = closed ?? rb;
        for (var s = 0; s < now.length; s++) {
          final r = now[s] as List?;
          final before = s < ra.length ? ra[s] : null;
          if (r != null && r.length == 2 && before == null) {
            out.add(ReplayMove(frame: i, text: '${name(s)} · ${r[0]} + ${r[1]} = ${asInt(r[0])! + asInt(r[1])!}', seat: s));
          }
        }
      case 'quiz':
        final ia = asInt(a['index']), ib = asInt(b['index']);
        if (ib != null && ib != ia) out.add(ReplayMove(frame: i, text: l10n.quizReplayQ(ib + 1, b['question'] ?? '')));
        final aa = _list(a, 'answered'), ab = _list(b, 'answered');
        for (var s = 0; s < ab.length; s++) {
          if (ab[s] == true && (ib != ia || s >= aa.length || aa[s] != true)) out.add(ReplayMove(frame: i, text: l10n.quizAnswered2(name(s)), seat: s));
        }
        if (b['phase'] == 'reveal' && a['phase'] != 'reveal') {
          final right = asInt(b['right']);
          final opts = _list(b, 'options');
          out.add(ReplayMove(frame: i, text: l10n.replayRightAnswer(right == null ? '' : opts.elementAtOrNull(right) ?? '')));
        }
      default:
        if (seat != null) out.add(ReplayMove(frame: i, text: l10n.replayPlayed(name(seat)), seat: seat));
    }
  }
  return out;
}

String _pt(int p, int seat) {
  // Each side counts its own way home (24 → 1), like the usual notation.
  final own = seat == 0 ? p : 25 - p;
  if (own == 25) return 'bar';
  if (own == 0) return l10n.tavlaBearOff;
  return '$own';
}

List<ReplayMove> _tavla(int i, Map<String, dynamic> a, Map<String, dynamic> b, String Function(int?) name) {
  final out = <ReplayMove>[];
  final la = _list(a, 'last'), lb = _list(b, 'last');
  final ta = asInt(a['turn']) ?? 0;
  final rolledA = (a['rolled'] as List?)?.map((x) => asInt(x)!).toList();
  // New steps: the last list grew (same turn), maybe the whole turn at once.
  var prefix = lb.length > la.length;
  for (var k = 0; prefix && k < la.length; k++) {
    if ('${la[k]}' != '${lb[k]}') prefix = false;
  }
  if (prefix) {
    final steps = lb.sublist(la.length).map((x) => (x as List).map((y) => asInt(y)!).toList()).toList();
    final barA = _list(a, 'bar'), barB = _list(b, 'bar');
    final hit = (asInt(barB.elementAtOrNull(1 - ta)) ?? 0) > (asInt(barA.elementAtOrNull(1 - ta)) ?? 0);
    final parts = [for (final s in steps) '${_pt(s[0], ta)}/${_pt(s[1], ta)}'];
    if (hit && parts.isNotEmpty) parts[parts.length - 1] = '${parts.last}*';
    out.add(ReplayMove(frame: i, text: '${name(ta)} · ${parts.join(', ')}', seat: ta, dice: rolledA));
  }
  final note = b['note'] as String?;
  if (note != null && note.isNotEmpty && note != a['note']) out.add(ReplayMove(frame: i, text: '${name(ta)} · $note', seat: ta));
  return out;
}

List<ReplayMove> _okey(int i, Map<String, dynamic> a, Map<String, dynamic> b, String Function(int?) name) {
  final out = <ReplayMove>[];
  final da = _list(a, 'discards'), db = _list(b, 'discards');
  final okey = (b['okey'] as Map?)?.cast<String, dynamic>();
  final n = db.length;
  for (var s = 0; s < n; s++) {
    final x = s < da.length ? (da[s] as List) : const [], y = db[s] as List;
    var p = 0;
    while (p < x.length && p < y.length && '${(x[p] as Map)['id']}' == '${(y[p] as Map)['id']}') {
      p++;
    }
    // Taken from the left: the next seat picked it up.
    for (var k = x.length - 1; k >= p; k--) {
      final taker = (s + 1) % n;
      out.add(ReplayMove(frame: i, text: l10n.okeyTookSide(name(taker), okeyTileName((x[k] as Map).cast<String, dynamic>(), okey: okey)), seat: taker));
    }
    for (var k = p; k < y.length; k++) {
      out.add(ReplayMove(frame: i, text: l10n.okeyDiscarded(name(s), okeyTileName((y[k] as Map).cast<String, dynamic>(), okey: okey)), seat: s));
    }
  }
  final w = asInt(b['reveal']);
  if (w != null && a['reveal'] == null) out.add(ReplayMove(frame: i, text: '${name(w)} bitirdi', seat: w));
  return out;
}

/// 101 okey: discards like okey, plus melds laid (açtı / dizdi / işledi) and hand ends.
List<ReplayMove> _okey101(int i, Map<String, dynamic> a, Map<String, dynamic> b, String Function(int?) name) {
  final out = <ReplayMove>[];
  final ha = asInt(a['hand_no']) ?? 1, hb = asInt(b['hand_no']) ?? 1;
  if (hb != ha) {
    out.add(ReplayMove(frame: i, text: l10n.okeyHandDealt(hb)));
    return out;
  }
  final ma = _list(a, 'melds'), mb = _list(b, 'melds');
  final oa = _list(a, 'opened'), ob = _list(b, 'opened');
  final laid = <int, int>{};
  for (var k = ma.length; k < mb.length; k++) {
    final o = asInt((mb[k] as Map)['owner']) ?? 0;
    laid[o] = (laid[o] ?? 0) + 1;
  }
  for (final e in laid.entries) {
    final opened = e.key < ob.length && ob[e.key] != null && (e.key >= oa.length || oa[e.key] == null);
    final how = ob.elementAtOrNull(e.key) == 'pairs' ? l10n.okeyFromPairs : l10n.okeyFromRuns;
    out.add(ReplayMove(frame: i, text: opened ? l10n.okeyOpened(name(e.key), how, e.value) : l10n.okeyLaid(name(e.key), e.value), seat: e.key));
  }
  var added = 0;
  for (var k = 0; k < ma.length && k < mb.length; k++) {
    added += ((mb[k] as Map)['tiles'] as List).length - ((ma[k] as Map)['tiles'] as List).length;
  }
  if (added > 0) {
    final s = asInt(b['turn']);
    out.add(ReplayMove(frame: i, text: l10n.okeyAdded(added), seat: s));
  }
  out.addAll(_okey(i, a, b, name).where((m) => !m.text.endsWith('bitirdi')));
  final last = b['last_hand'] as Map?;
  if (last != null && a['last_hand'] == null) {
    final w = asInt(last['winner']);
    out.add(ReplayMove(frame: i, text: l10n.replayHandOver(last['hand'], w == null ? last['reason'] : l10n.replayFinished(name(w))), seat: w));
  }
  return out;
}

/// The card games (karar 0048) keep a public log with running numbers: each frame lists
/// the entries that are new since the frame before.
List<ReplayMove> _cards(String kind, List<Map<String, dynamic>> frames, String Function(int?) name) {
  final out = <ReplayMove>[];
  var seen = 0;
  String signed(int x) => x > 0 ? '+$x' : '$x';
  for (var i = 0; i < frames.length; i++) {
    final v = _view(frames[i]);
    for (final x in _list(v, 'log')) {
      final e = (x as Map).cast<String, dynamic>();
      final n = asInt(e['n']) ?? 0;
      if (n <= seen) continue;
      seen = n;
      final s = asInt(e['seat']);
      final card = (e['card'] as Map?)?['id'];
      String? text;
      switch (e['t']) {
        case 'hand':
          text = l10n.replayHandHeader(e['hand']);
        case 'play':
          final take = e['take'] as Map?;
          final pisti = asInt(take?['pisti']) ?? 0;
          text = '${name(s)} · ${card == null ? '' : cardName(asInt(card)!)}${take == null ? '' : ' · ${l10n.pistiTook(take['cards'])}'}${pisti > 0 ? ' · ${pisti >= 20 ? l10n.pistiJack : l10n.pistiPisti} +$pisti' : ''}';
        case 'trick':
          final pts = asInt(e['points']) ?? 0;
          text = l10n.cardsTookTrick(name(s), kind == 'king' && pts != 0 ? ' (${signed(pts)})' : '');
        case 'sweep':
          text = l10n.pistiSweep(e['cards'], name(s));
        case 'bid':
          text = l10n.batakBid(name(s), e['bid']);
        case 'pass':
          text = l10n.batakPass(name(s));
        case 'say':
          text = l10n.batakSay(name(s), e['bid']);
        case 'won':
          text = l10n.batakWon(name(s), e['bid'], e['forced'] == true ? ' (${l10n.batakForced})' : '');
        case 'trump':
          text = l10n.batakTrump(name(s), suitNames[(asInt(e['suit']) ?? 0) % 4].toLowerCase());
        case 'contract':
          text = '${name(s)} · ${kingContractName(e['contract'] as String? ?? '', asInt(e['trump']))}';
        case 'scored':
          final pts = (e['points'] as List<dynamic>? ?? const []).map((p) => signed(asInt(p) ?? 0)).join(' / ');
          text = l10n.replayHandScored(e['hand'], pts);
      }
      if (text != null) out.add(ReplayMove(frame: i, text: text, seat: e['t'] == 'hand' || e['t'] == 'scored' ? null : s));
    }
  }
  return out;
}

// ------------------------------------------------------------------ the list

/// The index of the move shown at frame [frame]: the last one at or before it.
int currentMove(List<ReplayMove> moves, int frame) {
  var cur = -1;
  for (var k = 0; k < moves.length; k++) {
    if (moves[k].frame <= frame) cur = k;
  }
  return cur;
}

const _seatInk = [Color(0xFFF7F1E3), Color(0xFF8AB4FF), Color(0xFFF2B33D), Color(0xFFFF8A80), Color(0xFF7EE0B5), Color(0xFFD7A6FF), Color(0xFFFFB07A), Color(0xFF9EE6FF)];

/// The full list (a side panel): chess in numbered pairs, the rest one line per move.
class ReplayMoveList extends StatefulWidget {
  const ReplayMoveList({super.key, required this.kind, required this.moves, required this.frame, required this.onPick, this.result});
  final String kind;
  final List<ReplayMove> moves;
  final int frame;
  final ValueChanged<int> onPick;
  final String? result;

  @override
  State<ReplayMoveList> createState() => _ReplayMoveListState();
}

class _ReplayMoveListState extends State<ReplayMoveList> {
  final _scroll = ScrollController();
  final _keys = <int, GlobalKey>{};

  @override
  void didUpdateWidget(ReplayMoveList old) {
    super.didUpdateWidget(old);
    if (old.frame != widget.frame) _reveal();
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _reveal() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final cur = currentMove(widget.moves, widget.frame);
      final row = widget.kind == 'chess' ? cur ~/ 2 : cur;
      final ctx = _keys[row]?.currentContext;
      if (ctx != null) {
        Scrollable.ensureVisible(ctx, alignment: 0.5, duration: const Duration(milliseconds: 180));
      } else if (_scroll.hasClients && cur >= 0) {
        // Not built yet (far away): jump near it first.
        final rows = widget.kind == 'chess' ? (widget.moves.length + 1) ~/ 2 : widget.moves.length;
        _scroll.jumpTo((_scroll.position.maxScrollExtent * row / (rows == 0 ? 1 : rows)).clamp(0, _scroll.position.maxScrollExtent));
        WidgetsBinding.instance.addPostFrameCallback((_) {
          final c2 = _keys[row]?.currentContext;
          if (c2 != null) Scrollable.ensureVisible(c2, alignment: 0.5);
        });
      }
    });
  }

  GlobalKey _key(int row) => _keys.putIfAbsent(row, GlobalKey.new);

  @override
  Widget build(BuildContext context) {
    final moves = widget.moves;
    final cur = currentMove(moves, widget.frame);
    if (moves.isEmpty) {
      return Center(child: Text(l10n.replayNoMoves, style: const TextStyle(color: GameMat.mutedOnRoom)));
    }
    final chess = widget.kind == 'chess';
    final rows = chess ? (moves.length + 1) ~/ 2 : moves.length;
    return Semantics(
      label: l10n.replayMoveList,
      child: ListView.builder(
        controller: _scroll,
        padding: const EdgeInsets.fromLTRB(8, 6, 8, 12),
        itemCount: rows + 1 + (widget.result != null ? 1 : 0),
        itemBuilder: (context, r) {
          if (r == 0) {
            return _Line(
              selected: widget.frame == 0,
              onTap: () => widget.onPick(0),
              child: Text(l10n.replayBeginning, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 13.5, fontWeight: FontWeight.w600)),
            );
          }
          r--;
          if (r == rows) {
            return Padding(
              padding: const EdgeInsets.fromLTRB(10, 10, 10, 4),
              child: Text(widget.result!, style: const TextStyle(color: GameMat.gold, fontWeight: FontWeight.w800, fontSize: 13.5)),
            );
          }
          if (chess) {
            final w = r * 2, bl = r * 2 + 1;
            return Container(
              key: _key(r),
              height: 34,
              decoration: BoxDecoration(color: r.isOdd ? Colors.white.withValues(alpha: 0.03) : null, borderRadius: BorderRadius.circular(6)),
              child: Row(children: [
                SizedBox(width: 34, child: Text('${r + 1}.', textAlign: TextAlign.right, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 13, fontFeatures: tabular))),
                const SizedBox(width: 6),
                Expanded(child: _ChessCell(move: moves[w], selected: cur == w, onTap: () => widget.onPick(moves[w].frame))),
                const SizedBox(width: 4),
                Expanded(child: bl < moves.length ? _ChessCell(move: moves[bl], selected: cur == bl, onTap: () => widget.onPick(moves[bl].frame)) : const SizedBox()),
              ]),
            );
          }
          final m = moves[r];
          return KeyedSubtree(
            key: _key(r),
            child: _Line(
              selected: cur == r,
              onTap: () => widget.onPick(m.frame),
              child: _MoveText(move: m),
            ),
          );
        },
      ),
    );
  }
}

/// A horizontal strip of the moves (phones).
class ReplayMoveStrip extends StatefulWidget {
  const ReplayMoveStrip({super.key, required this.kind, required this.moves, required this.frame, required this.onPick});
  final String kind;
  final List<ReplayMove> moves;
  final int frame;
  final ValueChanged<int> onPick;

  @override
  State<ReplayMoveStrip> createState() => _ReplayMoveStripState();
}

class _ReplayMoveStripState extends State<ReplayMoveStrip> {
  final _keys = <int, GlobalKey>{};

  @override
  void didUpdateWidget(ReplayMoveStrip old) {
    super.didUpdateWidget(old);
    if (old.frame != widget.frame) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        final ctx = _keys[currentMove(widget.moves, widget.frame)]?.currentContext;
        if (ctx != null) Scrollable.ensureVisible(ctx, alignment: 0.5, duration: const Duration(milliseconds: 180));
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final moves = widget.moves;
    if (moves.isEmpty) return const SizedBox.shrink();
    final cur = currentMove(moves, widget.frame);
    final chess = widget.kind == 'chess';
    return SizedBox(
      height: 40,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.symmetric(horizontal: 12),
        child: Row(children: [
          for (var k = 0; k < moves.length; k++) ...[
            if (chess && k.isEven)
              Padding(
                padding: const EdgeInsets.only(left: 6, right: 2),
                child: Text('${k ~/ 2 + 1}.', style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12.5, fontFeatures: tabular)),
              ),
            Padding(
              key: _keys.putIfAbsent(k, GlobalKey.new),
              padding: const EdgeInsets.symmetric(horizontal: 2),
              child: _Line(
                compact: true,
                selected: cur == k,
                onTap: () => widget.onPick(moves[k].frame),
                child: chess ? _san(moves[k].text, cur == k) : _MoveText(move: moves[k], compact: true),
              ),
            ),
          ],
        ]),
      ),
    );
  }
}

Widget _san(String san, bool selected) {
  final style = TextStyle(color: GameMat.textOnRoom.withValues(alpha: selected ? 1 : 0.88), fontSize: 14, fontWeight: selected ? FontWeight.w800 : FontWeight.w600, fontFeatures: tabular);
  return Text.rich(TextSpan(style: style, children: chessSanSpans(san, style)), maxLines: 1, softWrap: false);
}

class _ChessCell extends StatelessWidget {
  const _ChessCell({required this.move, required this.selected, required this.onTap});
  final ReplayMove move;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Align(
        alignment: Alignment.centerLeft,
        child: _Line(compact: true, selected: selected, onTap: onTap, child: _san(move.text, selected)),
      );
}

class _Line extends StatefulWidget {
  const _Line({required this.child, required this.selected, required this.onTap, this.compact = false});
  final Widget child;
  final bool selected, compact;
  final VoidCallback onTap;

  @override
  State<_Line> createState() => _LineState();
}

class _LineState extends State<_Line> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) => MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: widget.onTap,
          child: Semantics(
            button: true,
            selected: widget.selected,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              padding: widget.compact ? const EdgeInsets.symmetric(horizontal: 8, vertical: 4) : const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
              margin: widget.compact ? EdgeInsets.zero : const EdgeInsets.symmetric(vertical: 1),
              decoration: BoxDecoration(
                color: widget.selected ? GameMat.gold.withValues(alpha: 0.2) : (_hover ? Colors.white.withValues(alpha: 0.06) : null),
                borderRadius: BorderRadius.circular(7),
                border: Border.all(color: widget.selected ? GameMat.gold.withValues(alpha: 0.5) : Colors.transparent),
              ),
              child: widget.child,
            ),
          ),
        ),
      );
}

class _MoveText extends StatelessWidget {
  const _MoveText({required this.move, this.compact = false});
  final ReplayMove move;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final s = move.seat;
    final style = TextStyle(color: GameMat.textOnRoom, fontSize: compact ? 13 : 13.5, fontWeight: FontWeight.w600, fontFeatures: tabular);
    return Row(mainAxisSize: compact ? MainAxisSize.min : MainAxisSize.max, children: [
      if (s != null) ...[
        Container(
          width: 9,
          height: 9,
          decoration: BoxDecoration(shape: BoxShape.circle, color: _seatInk[s % _seatInk.length], border: Border.all(color: Colors.black45)),
        ),
        const SizedBox(width: 8),
      ],
      if (compact)
        Text(move.text, style: style, maxLines: 1, softWrap: false)
      else
        Flexible(child: Text(move.text, style: style, maxLines: 2, overflow: TextOverflow.ellipsis)),
      if (move.dice != null) ...[
        const SizedBox(width: 8),
        for (final d in move.dice!) Padding(padding: const EdgeInsets.only(right: 3), child: _MiniDie(face: d)),
      ],
    ]);
  }
}

/// A tiny ivory die for a roll in the list.
class _MiniDie extends StatelessWidget {
  const _MiniDie({required this.face});
  final int face;

  @override
  Widget build(BuildContext context) => Semantics(
        label: '$face',
        child: SizedBox(width: 17, height: 17, child: CustomPaint(painter: _MiniDiePainter(face))),
      );
}

class _MiniDiePainter extends CustomPainter {
  _MiniDiePainter(this.face);
  final int face;

  @override
  void paint(Canvas canvas, Size size) {
    final r = RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(size.width * 0.22));
    canvas.drawRRect(r, Paint()..shader = const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Colors.white, GameMat.ivory, GameMat.ivoryShade]).createShader(Offset.zero & size));
    final w = size.width;
    const pos = {
      1: [(0.5, 0.5)],
      2: [(0.27, 0.27), (0.73, 0.73)],
      3: [(0.27, 0.27), (0.5, 0.5), (0.73, 0.73)],
      4: [(0.27, 0.27), (0.73, 0.27), (0.27, 0.73), (0.73, 0.73)],
      5: [(0.27, 0.27), (0.73, 0.27), (0.5, 0.5), (0.27, 0.73), (0.73, 0.73)],
      6: [(0.27, 0.24), (0.73, 0.24), (0.27, 0.5), (0.73, 0.5), (0.27, 0.76), (0.73, 0.76)],
    };
    for (final (x, y) in pos[face] ?? const <(double, double)>[]) {
      canvas.drawCircle(Offset(x * w, y * w), w * 0.09, Paint()..color = face == 1 ? const Color(0xFFC0262D) : const Color(0xFF231A14));
    }
  }

  @override
  bool shouldRepaint(_MiniDiePainter o) => o.face != face;
}
