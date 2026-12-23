// Dama, Türk daması (karar 0048 §E; docs/OYUN-TASARIM.md §10). A single-coloured maple
// board with dark grid lines in a walnut frame, as in a kahvehane; round wooden men with
// a carved ring (ivory and ebony), a king (dama) is two men stacked with a gold crown.
// The server sends every legal move as a path; a piece is chosen by tap or drag, then
// the landing squares one by one (a multi-capture goes step by step, the taken pieces
// fade as they are jumped). Capturing is compulsory: when a capture is due only the
// pieces that can take are offered and a note says so.
// Premove (karar 0050 §C), as in chess: while the opponent thinks, a piece and its landing
// square are queued (blue); when the turn comes the move is played if a legal move goes
// from there to there (a capture that has become compulsory drops it), otherwise it is
// dropped quietly. A tap anywhere cancels it. The clock is the shell's chess clock.

import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'game_kit.dart';
import 'game_screen.dart' show MoveFn, showMoveError;
import '../l10n/l10n.dart';

int? _parse(Object? s) {
  if (s is! String || s.length != 2) return null;
  final f = s.codeUnitAt(0) - 97, r = s.codeUnitAt(1) - 49;
  if (f < 0 || f > 7 || r < 0 || r > 7) return null;
  return r * 8 + f;
}

String _name(int i) => '${String.fromCharCode(97 + i % 8)}${i ~/ 8 + 1}';

/// Where a piece might go when its turn comes (checked against the legal moves then): a
/// man one or two squares forward or sideways (two: a jump), a king anywhere along its
/// lines. Never onto one of my own pieces.
Set<int> _premoveTargets(List<String?> b, int from) {
  final p = b[from];
  if (p == null) return const {};
  final white = p.toLowerCase() == 'w';
  final king = p == p.toUpperCase();
  final f = from % 8, r = from ~/ 8;
  final out = <int>{};
  final dirs = king ? const [(1, 0), (-1, 0), (0, 1), (0, -1)] : [(0, white ? 1 : -1), (1, 0), (-1, 0)];
  for (final (df, dr) in dirs) {
    for (var k = 1; k <= (king ? 7 : 2); k++) {
      final nf = f + df * k, nr = r + dr * k;
      if (nf < 0 || nf > 7 || nr < 0 || nr > 7) break;
      out.add(nr * 8 + nf);
    }
  }
  out.removeWhere((t) => b[t] != null && (b[t]!.toLowerCase() == 'w') == white);
  return out;
}

/// A legal move from the server: the squares it passes and the pieces it takes.
class DamaMove {
  DamaMove(this.path, this.taken);
  final List<int> path;
  final List<int> taken;

  static DamaMove? of(Object? m) {
    if (m is! Map) return null;
    final p = (m['path'] as List? ?? const []).map(_parse).toList();
    final t = (m['taken'] as List? ?? const []).map(_parse).toList();
    if (p.length < 2 || p.contains(null) || t.contains(null)) return null;
    return DamaMove(p.cast<int>(), t.cast<int>());
  }
}

class _G {
  _G(Map<String, dynamic> t)
      : g = (t['game'] as Map?)?.cast<String, dynamic>() ?? const {},
        you = (t['you'] as num?)?.toInt(),
        status = t['status'] as String? ?? 'playing',
        outcome = t['outcome'] as Map?;
  final Map<String, dynamic> g;
  final int? you;
  final String status;
  final Map? outcome;

  List<String?> get board {
    final b = (g['board'] as List? ?? const []).map((x) => x as String?).toList();
    while (b.length < 64) {
      b.add(null);
    }
    return b;
  }

  bool get whiteToMove => g['white'] != false;
  int get mover => whiteToMove ? 0 : 1;
  bool get playing => status == 'playing';
  bool get myTurn => playing && you == mover;
  bool get flip => you == 1;
  bool get mustCapture => g['must_capture'] == true;
  List<DamaMove> get moves => (g['moves'] as List? ?? const []).map(DamaMove.of).whereType<DamaMove>().toList();
  DamaMove? get last => DamaMove.of(g['last']);
  List<String> get history => [for (final h in (g['history'] as List? ?? const [])) '$h'];
  int? get drawOffer => (g['draw_offer'] as num?)?.toInt();
  List<int> pieces(int side) => [for (final x in ((g['pieces'] as List?)?.elementAtOrNull(side) as List? ?? const [0, 0])) (x as num).toInt()];
}

class DamaBoard extends StatefulWidget {
  const DamaBoard({super.key, required this.t, required this.move});
  final Map<String, dynamic> t;
  final MoveFn move;

  @override
  State<DamaBoard> createState() => _DamaBoardState();
}

class _DamaBoardState extends State<DamaBoard> {
  /// Squares chosen so far: the piece, then landings of a capture.
  List<int> _partial = [];

  /// Piece identity per square, so a moved piece slides instead of popping.
  Map<int, int> _ids = {};
  int _nextId = 1;
  List<String?> _lastBoard = const [];

  /// A move sent and waiting for the server: shown at once.
  DamaMove? _pending;
  List<String?>? _pendingBoard;
  int? _drag;
  Offset? _dragPos;
  int? _hover;
  double _q = 40;

  /// A queued premove (from, to).
  (int, int)? _premove;

  @override
  void initState() {
    super.initState();
    _sync(_G(widget.t).board, null);
  }

  @override
  void didUpdateWidget(DamaBoard old) {
    super.didUpdateWidget(old);
    final g = _G(widget.t);
    final b = g.board;
    if (!_same(b, _lastBoard)) {
      final last = g.last;
      final mine = _pending != null && last != null && _samePath(last.path, _pending!.path);
      _sync(b, last);
      if (!mine && last != null && old.t['game'] != null) {
        GameSounds.instance.play(last.taken.isNotEmpty ? 'capture' : 'move');
      }
      _pending = null;
      _pendingBoard = null;
      // A premove in the making keeps its piece.
      if (!_premoving(g)) _partial = [];
    }
    if (!g.playing) _premove = null;
    // My turn came: play the premove if a legal move goes there, otherwise drop it.
    final pm = _premove;
    if (pm != null && g.myTurn && _pending == null) {
      _premove = null;
      final ok = [for (final m in g.moves) if (m.path.first == pm.$1 && m.path.last == pm.$2) m];
      if (ok.isNotEmpty) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted && _G(widget.t).myTurn && _pending == null) _send(ok.first);
        });
      }
    }
  }

  /// The opponent is to move (or my move is on its way): a premove may be queued.
  bool _premoving(_G g) => g.playing && g.you != null && widget.t['replay'] != true && (!g.myTurn || _pending != null);

  bool _mine(_G g, int sq) {
    final p = _shown[sq];
    return p != null && (p.toLowerCase() == 'w') == (g.you == 0);
  }

  static bool _same(List<String?> a, List<String?> b) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (a[i] != b[i]) return false;
    }
    return true;
  }

  static bool _samePath(List<int> a, List<int> b) => a.length == b.length && List.generate(a.length, (i) => a[i] == b[i]).every((x) => x);

  /// Keeps piece ids across boards: the last move's piece travels, the others stay.
  void _sync(List<String?> b, DamaMove? last) {
    final next = <int, int>{};
    final old = Map<int, int>.from(_ids);
    if (last != null && old.containsKey(last.path.first) && b[last.path.last] != null) {
      next[last.path.last] = old.remove(last.path.first)!;
    }
    for (var s = 0; s < 64; s++) {
      if (b[s] == null || next.containsKey(s)) continue;
      next[s] = old[s] ?? _nextId++;
    }
    _ids = next;
    _lastBoard = b;
  }

  List<String?> get _shown => _pendingBoard ?? _G(widget.t).board;

  /// Moves still possible after the squares chosen.
  List<DamaMove> _candidates(_G g) {
    if (_partial.isEmpty) return g.moves;
    return [
      for (final m in g.moves)
        if (m.path.length > _partial.length - 1 && List.generate(_partial.length, (i) => m.path[i] == _partial[i]).every((x) => x)) m
    ];
  }

  Set<int> _movable(_G g) => {for (final m in g.moves) m.path.first};

  /// Where the chosen piece can go next.
  Set<int> _targets(_G g) {
    if (_partial.isEmpty) return {};
    if (_premoving(g)) return _premoveTargets(_shown, _partial.first);
    return {for (final m in _candidates(g)) if (m.path.length > _partial.length) m.path[_partial.length]};
  }

  void _tap(int sq) {
    final g = _G(widget.t);
    if (_premove != null) {
      setState(() => _premove = null);
      return;
    }
    if (_premoving(g)) {
      if (_partial.isNotEmpty && _targets(g).contains(sq)) {
        setState(() {
          _premove = (_partial.first, sq);
          _partial = [];
        });
        return;
      }
      setState(() => _partial = _mine(g, sq) && _partial.firstOrNull != sq ? [sq] : []);
      return;
    }
    if (!g.myTurn || _pending != null) return;
    if (_partial.isNotEmpty && _targets(g).contains(sq)) {
      _step(sq);
      return;
    }
    if (_movable(g).contains(sq)) {
      setState(() => _partial = _partial.length == 1 && _partial.first == sq ? [] : [sq]);
      return;
    }
    if (_partial.length > 1) return; // in the middle of a capture: stay
    final b = _shown;
    final mine = b[sq] != null && ((b[sq]!.toLowerCase() == 'w') == (g.you == 0));
    if (mine && g.mustCapture) {
      showMoveError(context, l10n.damaMustCapture);
    }
    setState(() => _partial = []);
  }

  void _step(int sq) {
    final g = _G(widget.t);
    final next = [..._partial, sq];
    final fits = [for (final m in _candidates(g)) if (m.path.length >= next.length && m.path[next.length - 1] == sq) m];
    final done = fits.where((m) => m.path.length == next.length).toList();
    // The move is complete when one path ends here and no longer path goes on (the server
    // offers only the longest captures, so a path that ends here is the whole move).
    if (done.length == 1 && fits.length == 1) {
      _send(done.first);
    } else if (fits.length == 1 && fits.first.path.length > next.length && g.mustCapture) {
      // Only one way on: finish it in one go.
      _send(fits.first);
    } else {
      setState(() => _partial = next);
    }
  }

  Future<void> _send(DamaMove m) async {
    final b = [..._shown];
    final p = b[m.path.first];
    b[m.path.first] = null;
    for (final t in m.taken) {
      b[t] = null;
    }
    final row = m.path.last ~/ 8;
    final crown = p != null && p == p.toLowerCase() && ((p == 'w' && row == 7) || (p == 'b' && row == 0));
    b[m.path.last] = crown ? p.toUpperCase() : p;
    setState(() {
      _pending = m;
      _pendingBoard = b;
      _partial = [];
      final id = _ids.remove(m.path.first);
      for (final t in m.taken) {
        _ids.remove(t);
      }
      if (id != null) _ids[m.path.last] = id;
    });
    GameSounds.instance.play(m.taken.isNotEmpty ? 'capture' : 'move');
    final err = await widget.move({'path': [for (final s in m.path) _name(s)]});
    if (!mounted) return;
    if (err != null) {
      setState(() {
        _pending = null;
        _pendingBoard = null;
        _sync(_G(widget.t).board, null);
      });
      showMoveError(context, err);
    }
  }

  Offset _topLeft(int sq, bool flip) {
    final f = sq % 8, r = sq ~/ 8;
    final col = flip ? 7 - f : f;
    final row = flip ? r : 7 - r;
    return Offset(col * _q, row * _q);
  }

  int? _squareAt(Offset p, bool flip) {
    if (p.dx < 0 || p.dy < 0 || p.dx >= _q * 8 || p.dy >= _q * 8) return null;
    final col = (p.dx / _q).floor(), row = (p.dy / _q).floor();
    final f = flip ? 7 - col : col;
    final r = flip ? row : 7 - row;
    return r * 8 + f;
  }

  @override
  Widget build(BuildContext context) {
    final g = _G(widget.t);
    return LayoutBuilder(builder: (context, c) {
      final w = c.maxWidth.isFinite ? c.maxWidth : 560.0;
      final h = c.maxHeight.isFinite ? c.maxHeight : w;
      // A low space (a phone on its side): no strips, the plates beside say the same.
      final strips = h >= 420;
      final stripH = strips ? 26.0 : 0.0, gap = strips ? 6.0 : 0.0;
      var s = math.min(w, h - 2 * (stripH + gap));
      s = math.max(s, 180.0);
      final frame0 = (s * 0.042).clamp(13.0, 30.0);
      _q = ((s - 2 * frame0) / 8).floorToDouble();
      final inner = _q * 8;
      final frame = (s - inner) / 2;
      final bottomSeat = g.flip ? 1 : 0;
      final offer = g.drawOffer;
      final incoming = g.playing && offer != null && g.you != null && offer != g.you;
      return Center(
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          if (strips) ...[_strip(g, 1 - bottomSeat, s, stripH), SizedBox(height: gap)],
          SizedBox(
            width: s,
            height: s,
            child: Stack(clipBehavior: Clip.none, children: [
              Positioned.fill(
                child: RepaintBoundary(
                  child: DecoratedBox(
                    decoration: BoxDecoration(borderRadius: BorderRadius.circular(frame * 0.45), boxShadow: tableShadow),
                    child: CustomPaint(painter: _FramePainter(frame: frame, q: _q, flip: g.flip)),
                  ),
                ),
              ),
              Positioned(left: frame, top: frame, width: inner, height: inner, child: _squares(g)),
              if (incoming)
                Positioned(
                  left: 0,
                  right: 0,
                  top: s * 0.36,
                  child: Center(
                    child: _DrawOffer(
                      onAccept: () async => showMoveError(context, await widget.move({'draw': 'accept'})),
                      onDecline: () async => showMoveError(context, await widget.move({'draw': 'decline'})),
                    ),
                  ),
                ),
            ]),
          ),
          if (strips) ...[SizedBox(height: gap), _strip(g, bottomSeat, s, stripH)],
        ]),
      );
    });
  }

  /// Under / over the board: the pieces each side still has, and notes.
  Widget _strip(_G g, int seat, double width, double h) {
    final p = g.pieces(seat);
    final note = seat == g.you && g.myTurn && g.mustCapture
        ? (g.moves.isNotEmpty && g.moves.first.taken.length > 1 ? l10n.damaMustCaptureMax(g.moves.first.taken.length) : l10n.damaCaptureRequired)
        : (g.drawOffer == seat && g.playing ? l10n.gameOfferedDraw : null);
    final pre = seat == g.you && _premove != null;
    final colour = seat == 0 ? l10n.colorWhite : l10n.colorBlack;
    return SizedBox(
      width: width,
      height: h,
      child: Row(children: [
        SizedBox(width: h * 0.8, height: h * 0.8, child: CustomPaint(painter: _PiecePainter(white: seat == 0, king: false))),
        const SizedBox(width: 6),
        Text('${l10n.damaPieces(colour, p[0])}${p[1] > 0 ? ' · ${l10n.damaKings(p[1])}' : ''}', style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12.5, fontWeight: FontWeight.w600, fontFeatures: tabular)),
        const Spacer(),
        if (pre)
          Tooltip(
            message: l10n.gamePremoveHelp,
            child: Container(
              margin: const EdgeInsets.only(left: 6),
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
              decoration: BoxDecoration(color: const Color(0xFF3B82C4).withValues(alpha: 0.85), borderRadius: BorderRadius.circular(12)),
              child: Text(l10n.gamePremove, style: const TextStyle(color: Colors.white, fontSize: 12, fontWeight: FontWeight.w800)),
            ),
          ),
        if (note != null)
          Flexible(
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
              decoration: BoxDecoration(color: GameMat.gold.withValues(alpha: 0.18), borderRadius: BorderRadius.circular(12), border: Border.all(color: GameMat.gold.withValues(alpha: 0.5))),
              child: Text(note, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: GameMat.gold, fontSize: 12, fontWeight: FontWeight.w700)),
            ),
          ),
      ]),
    );
  }

  Widget _squares(_G g) {
    final flip = g.flip;
    final b = _shown;
    final last = _pending ?? g.last;
    final premoving = _premoving(g);
    final movable = g.myTurn && _pending == null ? _movable(g) : <int>{};
    final targets = _targets(g);
    final slide = GameMotion.of(context, GameMotion.slide);
    final pieces = <Widget>[];
    final entries = _ids.entries.toList()..sort((a, b) => (a.key == (last?.path.last ?? -1) ? 1 : 0).compareTo(b.key == (last?.path.last ?? -1) ? 1 : 0));
    for (final e in entries) {
      final p = b[e.key];
      if (p == null) continue;
      final tl = _topLeft(e.key, flip);
      final dragging = _drag == e.key && _dragPos != null;
      final selected = _partial.isNotEmpty && _partial.first == e.key;
      pieces.add(AnimatedPositioned(
        key: ValueKey('p${e.value}'),
        duration: dragging ? Duration.zero : slide * ((last?.path.length ?? 2) - 1).clamp(1, 4),
        curve: GameMotion.curve,
        left: dragging ? _dragPos!.dx - _q / 2 : tl.dx,
        top: dragging ? _dragPos!.dy - _q / 2 : tl.dy,
        width: _q,
        height: _q,
        child: IgnorePointer(
          child: AnimatedScale(
            scale: dragging ? 1.1 : (selected ? 1.05 : 1),
            duration: const Duration(milliseconds: 120),
            child: CustomPaint(painter: _PiecePainter(white: p.toLowerCase() == 'w', king: p == p.toUpperCase(), lifted: dragging || selected)),
          ),
        ),
      ));
    }
    return Semantics(
      label: l10n.damaBoard,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTapUp: (d) {
          final sq = _squareAt(d.localPosition, flip);
          if (sq != null) _tap(sq);
        },
        onPanStart: (d) {
          final sq = _squareAt(d.localPosition, flip);
          if (sq == null) return;
          if (_partial.length > 1 && _partial.last == sq) return;
          if (_premove != null) return;
          if (!(premoving ? _mine(g, sq) : movable.contains(sq)) || _partial.length > 1) return;
          setState(() {
            _drag = sq;
            _dragPos = d.localPosition;
            _partial = [sq];
          });
        },
        onPanUpdate: (d) {
          if (_drag == null) return;
          setState(() {
            _dragPos = d.localPosition;
            _hover = _squareAt(d.localPosition, flip);
          });
        },
        onPanEnd: (_) {
          final to = _hover;
          setState(() {
            _drag = null;
            _dragPos = null;
            _hover = null;
          });
          if (to != null && to != _partial.firstOrNull) {
            final g2 = _G(widget.t);
            if (_premoving(g2)) {
              if (_targets(g2).contains(to)) {
                setState(() {
                  _premove = (_partial.first, to);
                  _partial = [];
                });
              }
              return;
            }
            // Dropped on a final square: the only path there, if there is one.
            final ends = [for (final m in _candidates(g2)) if (m.path.last == to) m];
            if (ends.length == 1) {
              _send(ends.first);
            } else if (_targets(g2).contains(to)) {
              _step(to);
            }
          }
        },
        child: Stack(clipBehavior: Clip.none, children: [
          Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: _SquaresPainter(q: _q)))),
          Positioned.fill(
            child: CustomPaint(
              painter: _MarksPainter(
                q: _q,
                flip: flip,
                last: last,
                movable: movable,
                chosen: _partial,
                targets: targets,
                hover: _hover,
                capture: g.mustCapture,
                premove: _premove,
              ),
            ),
          ),
          ...pieces,
        ]),
      ),
    );
  }
}

/// The incoming draw offer, over the board.
class _DrawOffer extends StatelessWidget {
  const _DrawOffer({required this.onAccept, required this.onDecline});
  final VoidCallback onAccept, onDecline;

  @override
  Widget build(BuildContext context) => Container(
        constraints: const BoxConstraints(maxWidth: 360),
        padding: const EdgeInsets.fromLTRB(14, 12, 12, 10),
        decoration: BoxDecoration(
          color: const Color(0xE6171009),
          borderRadius: BorderRadius.circular(16),
          border: Border.all(color: GameMat.gold.withValues(alpha: 0.4)),
          boxShadow: const [BoxShadow(color: Color(0x66000000), blurRadius: 18, offset: Offset(0, 6))],
        ),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Row(children: [
            const Icon(Icons.handshake_outlined, color: GameMat.gold),
            const SizedBox(width: 10),
            Expanded(child: Text(l10n.gameDrawOffered, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w800))),
          ]),
          const SizedBox(height: 8),
          Row(mainAxisAlignment: MainAxisAlignment.end, children: [
            TextButton(onPressed: onDecline, style: TextButton.styleFrom(foregroundColor: GameMat.textOnRoom), child: Text(l10n.commonDecline)),
            const SizedBox(width: 6),
            FilledButton(
              onPressed: onAccept,
              style: FilledButton.styleFrom(backgroundColor: GameMat.gold, foregroundColor: const Color(0xFF2A1D14)),
              child: Text(l10n.commonAccept, style: const TextStyle(fontWeight: FontWeight.w800)),
            ),
          ]),
        ]),
      );
}

// ------------------------------------------------------------------ painting

/// The walnut frame with coordinates (a–h, 1–8) read from the player's side.
class _FramePainter extends CustomPainter {
  _FramePainter({required this.frame, required this.q, required this.flip});
  final double frame, q;
  final bool flip;

  @override
  void paint(Canvas canvas, Size size) {
    WoodPainter(radius: frame * 0.45, seed: 23, base: GameMat.wood).paint(canvas, size);
    final inner = Rect.fromLTWH(frame, frame, q * 8, q * 8);
    canvas.drawRect(
      inner.inflate(2.5),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 3
        ..color = GameMat.woodEdge,
    );
    canvas.drawRect(
      inner.inflate(4.5),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = Colors.white.withValues(alpha: 0.10),
    );
    final fs = (frame * 0.46).clamp(8.5, 14.0);
    void label(String s, Offset c) {
      final tp = TextPainter(
        text: TextSpan(text: s, style: TextStyle(fontSize: fs, fontWeight: FontWeight.w600, color: GameMat.cream.withValues(alpha: 0.88), height: 1)),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, c - Offset(tp.width / 2, tp.height / 2));
    }

    for (var i = 0; i < 8; i++) {
      final file = String.fromCharCode(97 + (flip ? 7 - i : i));
      final rank = '${flip ? i + 1 : 8 - i}';
      label(file, Offset(frame + q * i + q / 2, size.height - frame / 2 + 0.5));
      label(rank, Offset(frame / 2, frame + q * i + q / 2));
    }
  }

  @override
  bool shouldRepaint(_FramePainter o) => o.frame != frame || o.q != q || o.flip != flip;
}

/// A Turkish draughts board is one colour: light maple planks with burnt grid lines.
class _SquaresPainter extends CustomPainter {
  _SquaresPainter({required this.q});
  final double q;

  @override
  void paint(Canvas canvas, Size size) {
    final all = Rect.fromLTWH(0, 0, q * 8, q * 8);
    canvas.drawRect(all, Paint()..color = const Color(0xFFE3C48F));
    final rnd = math.Random(5);
    // Planks running across with their own grain.
    for (var plank = 0; plank < 8; plank++) {
      final top = plank * q;
      final tone = (rnd.nextDouble() - 0.5) * 0.06;
      canvas.drawRect(Rect.fromLTWH(0, top, all.width, q), Paint()..color = Color.lerp(const Color(0xFFE3C48F), tone > 0 ? Colors.white : const Color(0xFF8A6239), tone.abs())!);
      final grain = Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = math.max(0.6, q * 0.012);
      for (var k = 0; k < 9; k++) {
        final off = top + rnd.nextDouble() * q;
        final amp = q * (0.01 + rnd.nextDouble() * 0.025);
        final ph = rnd.nextDouble() * 6.28;
        grain.color = const Color(0xFF9C7446).withValues(alpha: 0.06 + rnd.nextDouble() * 0.08);
        final path = Path();
        for (var x = 0.0; x <= all.width + 0.1; x += q / 6) {
          final y = off + math.sin(x / q * 1.7 + ph) * amp;
          x == 0 ? path.moveTo(x, y) : path.lineTo(x, y);
        }
        canvas.drawPath(path, grain);
      }
    }
    // Burnt grid lines.
    final line = Paint()
      ..color = const Color(0xFF5A3A1E).withValues(alpha: 0.75)
      ..strokeWidth = math.max(1.0, q * 0.025);
    for (var i = 0; i <= 8; i++) {
      canvas.drawLine(Offset(i * q, 0), Offset(i * q, all.height), line);
      canvas.drawLine(Offset(0, i * q), Offset(all.width, i * q), line);
    }
    canvas.drawRect(
      all,
      Paint()..shader = const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Color(0x18FFFFFF), Color(0x00FFFFFF), Color(0x1A000000)]).createShader(all),
    );
    canvas.drawRect(
      all.inflate(q * 0.05),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = q * 0.16
        ..color = Colors.black.withValues(alpha: 0.26)
        ..maskFilter = MaskFilter.blur(BlurStyle.normal, q * 0.07),
    );
  }

  @override
  bool shouldRepaint(_SquaresPainter o) => o.q != q;
}

/// Last move (gold path, taken squares with a soft red cross), pieces that may move
/// (thin gold ring when a capture is due), the chosen path and the next landings (dots).
class _MarksPainter extends CustomPainter {
  _MarksPainter({required this.q, required this.flip, required this.last, required this.movable, required this.chosen, required this.targets, required this.hover, required this.capture, this.premove});
  final double q;
  final bool flip;
  final DamaMove? last;
  final Set<int> movable;
  final List<int> chosen;
  final Set<int> targets;
  final int? hover;
  final bool capture;
  final (int, int)? premove;

  Offset _c(int sq) {
    final f = sq % 8, r = sq ~/ 8;
    return Offset(((flip ? 7 - f : f) + 0.5) * q, ((flip ? r : 7 - r) + 0.5) * q);
  }

  Rect _r(int sq) => Rect.fromCenter(center: _c(sq), width: q, height: q);

  @override
  void paint(Canvas canvas, Size size) {
    final l = last;
    if (l != null) {
      for (final s in [l.path.first, l.path.last]) {
        canvas.drawRect(_r(s).deflate(1), Paint()..color = GameMat.gold.withValues(alpha: 0.32));
      }
      if (l.path.length > 2 || l.taken.isNotEmpty) {
        final p = Path()..moveTo(_c(l.path.first).dx, _c(l.path.first).dy);
        for (final s in l.path.skip(1)) {
          p.lineTo(_c(s).dx, _c(s).dy);
        }
        canvas.drawPath(
          p,
          Paint()
            ..style = PaintingStyle.stroke
            ..strokeWidth = q * 0.07
            ..strokeCap = StrokeCap.round
            ..strokeJoin = StrokeJoin.round
            ..color = GameMat.gold.withValues(alpha: 0.55),
        );
      }
      for (final t in l.taken) {
        final c = _c(t), d = q * 0.16;
        final x = Paint()
          ..strokeWidth = q * 0.06
          ..strokeCap = StrokeCap.round
          ..color = GameMat.danger.withValues(alpha: 0.55);
        canvas.drawLine(c - Offset(d, d), c + Offset(d, d), x);
        canvas.drawLine(c + Offset(-d, d), c + Offset(d, -d), x);
      }
    }
    if (chosen.isEmpty && capture) {
      for (final s in movable) {
        canvas.drawCircle(
          _c(s),
          q * 0.47,
          Paint()
            ..style = PaintingStyle.stroke
            ..strokeWidth = q * 0.05
            ..color = GameMat.gold.withValues(alpha: 0.9),
        );
      }
    }
    if (chosen.isNotEmpty) {
      canvas.drawRect(_r(chosen.first).deflate(1), Paint()..color = GameMat.gold.withValues(alpha: 0.42));
      for (var i = 1; i < chosen.length; i++) {
        canvas.drawLine(_c(chosen[i - 1]), _c(chosen[i]), Paint()
          ..strokeWidth = q * 0.06
          ..strokeCap = StrokeCap.round
          ..color = GameMat.gold.withValues(alpha: 0.8));
        canvas.drawCircle(_c(chosen[i]), q * 0.14, Paint()..color = GameMat.gold.withValues(alpha: 0.9));
      }
    }
    final pm = premove;
    if (pm != null) {
      // The queued premove: blue squares, as in chess.
      for (final s in [pm.$1, pm.$2]) {
        canvas.drawRect(_r(s).deflate(1), Paint()..color = const Color(0xFF3B82C4).withValues(alpha: 0.45));
      }
    }
    for (final t in targets) {
      final over = t == hover;
      canvas.drawCircle(_c(t), q * (over ? 0.24 : 0.16), Paint()..color = const Color.fromARGB(90, 20, 12, 6));
      if (over) {
        canvas.drawRect(_r(t).deflate(2), Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 3
          ..color = GameMat.gold);
      }
    }
  }

  @override
  bool shouldRepaint(_MarksPainter o) => true;
}

/// A turned wooden man: ivory or ebony, a carved ring and a darker rim; a king (dama) is
/// two men stacked with a small gold crown on top.
class _PiecePainter extends CustomPainter {
  _PiecePainter({required this.white, required this.king, this.lifted = false});
  final bool white, king, lifted;

  void _disc(Canvas canvas, Offset c, double r) {
    final rim = white ? const Color(0xFFBFAF8C) : const Color(0xFF080808);
    final top = white ? GameMat.ivory : const Color(0xFF3B3B3B);
    final deep = white ? GameMat.ivoryShade : GameMat.ebonyDeep;
    // Thickness.
    canvas.drawCircle(c + Offset(0, r * 0.12), r, Paint()..color = rim);
    final face = Rect.fromCircle(center: c, radius: r);
    canvas.drawCircle(c, r, Paint()..shader = RadialGradient(center: const Alignment(-0.35, -0.45), radius: 1.05, colors: [top, deep]).createShader(face));
    // Carved rings.
    canvas.drawCircle(c, r * 0.72, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = r * 0.07
      ..color = (white ? const Color(0xFF9E8B66) : Colors.black).withValues(alpha: 0.55));
    canvas.drawCircle(c + Offset(0, r * 0.03), r * 0.72, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = r * 0.03
      ..color = Colors.white.withValues(alpha: white ? 0.6 : 0.12));
    canvas.drawCircle(c, r * 0.3, Paint()..color = (white ? const Color(0xFF9E8B66) : Colors.black).withValues(alpha: 0.18));
    // Shine.
    canvas.drawArc(Rect.fromCircle(center: c, radius: r * 0.88), math.pi * 1.1, math.pi * 0.5, false, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = r * 0.08
      ..strokeCap = StrokeCap.round
      ..color = Colors.white.withValues(alpha: white ? 0.55 : 0.18));
  }

  @override
  void paint(Canvas canvas, Size size) {
    final r = size.shortestSide * 0.38;
    final c = Offset(size.width / 2, size.height / 2 + (king ? r * 0.1 : 0));
    canvas.drawCircle(c + Offset(r * 0.06, r * (lifted ? 0.42 : 0.22)), r * 1.02, Paint()
      ..color = Colors.black.withValues(alpha: lifted ? 0.42 : 0.35)
      ..maskFilter = MaskFilter.blur(BlurStyle.normal, r * (lifted ? 0.3 : 0.16)));
    _disc(canvas, c, r);
    if (king) {
      final c2 = c - Offset(0, r * 0.26);
      _disc(canvas, c2, r);
      // Crown.
      final w = r * 0.62, h = r * 0.42;
      final b = c2 + Offset(-w / 2, h * 0.45);
      final p = Path()
        ..moveTo(b.dx, b.dy)
        ..lineTo(b.dx, b.dy - h * 0.7)
        ..lineTo(b.dx + w * 0.25, b.dy - h * 0.25)
        ..lineTo(b.dx + w * 0.5, b.dy - h)
        ..lineTo(b.dx + w * 0.75, b.dy - h * 0.25)
        ..lineTo(b.dx + w, b.dy - h * 0.7)
        ..lineTo(b.dx + w, b.dy)
        ..close();
      canvas.drawPath(p.shift(Offset(0, r * 0.03)), Paint()..color = Colors.black.withValues(alpha: 0.35));
      canvas.drawPath(p, Paint()..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFFFFE08A), Color(0xFFC8921E)]).createShader(p.getBounds()));
    }
  }

  @override
  bool shouldRepaint(_PiecePainter o) => o.white != white || o.king != king || o.lifted != lifted;
}

/// The move list (the side panel's "Hamleler" for dama): numbered pairs, captures with ×.
class DamaMoveList extends StatelessWidget {
  const DamaMoveList({super.key, required this.t});
  final Map<String, dynamic> t;

  @override
  Widget build(BuildContext context) {
    final h = _G(t).history;
    if (h.isEmpty) {
      return Center(child: Text(l10n.gameNoMoves, style: const TextStyle(color: GameMat.mutedOnRoom)));
    }
    final rows = (h.length + 1) ~/ 2;
    return ListView.builder(
      padding: const EdgeInsets.symmetric(vertical: 8, horizontal: 10),
      itemCount: rows,
      itemBuilder: (_, i) {
        String cell(int k) => k < h.length ? damaNotation(h[k]) : '';
        return Padding(
          padding: const EdgeInsets.symmetric(vertical: 3),
          child: Row(children: [
            SizedBox(width: 34, child: Text('${i + 1}.', style: const TextStyle(color: GameMat.mutedOnRoom, fontFeatures: tabular))),
            Expanded(child: Text(cell(2 * i), style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w600, fontFeatures: tabular))),
            Expanded(child: Text(cell(2 * i + 1), style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w600, fontFeatures: tabular))),
          ]),
        );
      },
    );
  }
}

/// "d4xd6xd8D" → "d4×d6×d8 (dama)".
String damaNotation(String s) {
  final crowned = s.endsWith('D');
  final body = (crowned ? s.substring(0, s.length - 1) : s).replaceAll('x', '×').replaceAll('-', '–');
  return crowned ? '$body ♛' : body;
}

/// The lobby card's picture: a corner of the board in play.
class DamaPreview extends StatelessWidget {
  const DamaPreview({super.key});

  static const _white = ['a2', 'b2', 'c2', 'e2', 'f3', 'g2', 'h2', 'a3', 'c3', 'd4'];
  static const _black = ['a6', 'b6', 'c7', 'd6', 'e6', 'f6', 'g7', 'h6', 'e5'];

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
        child: LayoutBuilder(builder: (context, c) {
          final w = c.maxWidth.isFinite ? c.maxWidth : 320.0;
          final h = c.maxHeight.isFinite ? c.maxHeight : w * 0.6;
          final q = math.max(w / 8, h / 6);
          // Ranks 7 down to 2 of the board, cut by the card.
          Offset at(String s) {
            final i = _parse(s)!;
            return Offset((i % 8) * q, (6 - i ~/ 8) * q);
          }

          return ClipRect(
            child: Stack(children: [
              Positioned(left: 0, top: -q, width: q * 8, height: q * 8, child: CustomPaint(painter: _SquaresPainter(q: q))),
              Positioned(left: at('d4').dx, top: at('d4').dy, width: q, height: q, child: ColoredBox(color: GameMat.gold.withValues(alpha: 0.32))),
              Positioned(left: at('d3').dx, top: at('d3').dy, width: q, height: q, child: ColoredBox(color: GameMat.gold.withValues(alpha: 0.32))),
              for (final s in _white) Positioned(left: at(s).dx, top: at(s).dy, width: q, height: q, child: CustomPaint(painter: _PiecePainter(white: true, king: s == 'f3'))),
              for (final s in _black) Positioned(left: at(s).dx, top: at(s).dy, width: q, height: q, child: CustomPaint(painter: _PiecePainter(white: false, king: false))),
            ]),
          );
        }),
      );
}
