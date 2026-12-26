// Boards of the small games (karar 0043, 0044): XOX on an inlaid walnut board, rock-paper-
// scissors with cards that turn over together, dice on a felt tray, the quiz as a stage.
// Whose turn it is, the clock and the players are shown by the room around the board
// (game_screen), so the boards only show the game.

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'game_icons.dart';
import 'game_kit.dart';
import 'game_screen.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

int? _you(Map<String, dynamic> t) => (t['you'] as num?)?.toInt();
Map<String, dynamic> _g(Map<String, dynamic> t) => (t['game'] as Map?)?.cast<String, dynamic>() ?? const {};
bool _myTurn(Map<String, dynamic> t) {
  final you = _you(t);
  if (you == null || t['status'] != 'playing') return false;
  final turn = (t['turn'] as num?)?.toInt();
  final waiting = (t['waiting'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt());
  return turn == you || (turn == null && waiting.contains(you));
}

List<String> _seats(Map<String, dynamic> t) => (t['seats'] as List<dynamic>? ?? const []).map((x) => x as String? ?? '').toList();

/// A small caption on the room (under / over a board).
class _Caption extends StatelessWidget {
  const _Caption(this.text, {this.strong = false});
  final String text;
  final bool strong;

  @override
  Widget build(BuildContext context) => AnimatedSwitcher(
        duration: GameMotion.turn,
        child: Text(
          text,
          key: ValueKey(text),
          textAlign: TextAlign.center,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: TextStyle(color: strong ? GameMat.gold : GameMat.mutedOnRoom, fontWeight: strong ? FontWeight.w800 : FontWeight.w600, fontSize: 14, letterSpacing: 0.2),
        ),
      );
}

// ================================================================== XOX

class XoxBoard extends StatefulWidget {
  const XoxBoard({super.key, required this.t, required this.move});
  final Map<String, dynamic> t;
  final MoveFn move;

  @override
  State<XoxBoard> createState() => _XoxBoardState();
}

class _XoxBoardState extends State<XoxBoard> with SingleTickerProviderStateMixin {
  int? _hover;
  int? _last;
  List<String?> _prev = List.filled(9, null);
  late final AnimationController _line = AnimationController(vsync: this, duration: const Duration(milliseconds: 420));

  @override
  void dispose() {
    _line.dispose();
    super.dispose();
  }

  @override
  void didUpdateWidget(XoxBoard old) {
    super.didUpdateWidget(old);
    final cells = _cells;
    for (var i = 0; i < 9; i++) {
      if (cells[i] != null && _prev[i] == null) {
        _last = i;
        GameSounds.instance.play('place');
      }
    }
    if (_lineCells.isNotEmpty && !_line.isCompleted && !_line.isAnimating) _line.forward(from: 0);
    if (_lineCells.isEmpty) _line.reset();
    _prev = cells;
  }

  @override
  void initState() {
    super.initState();
    _prev = _cells;
    if (_lineCells.isNotEmpty) _line.value = 1;
  }

  List<String?> get _cells => (_g(widget.t)['cells'] as List<dynamic>? ?? List.filled(9, null)).cast<String?>();
  List<int> get _lineCells => (_g(widget.t)['line'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt()).toList();

  @override
  Widget build(BuildContext context) {
    final t = widget.t;
    final cells = _cells;
    final my = _myTurn(t);
    final you = _you(t);
    final myMark = you == 0 ? 'X' : 'O';
    final line = _lineCells;
    return Column(children: [
      Expanded(
        child: BoardBox(
          max: 520,
          child: LayoutBuilder(builder: (context, c) {
            final s = c.maxWidth;
            final pad = s * 0.07;
            final cell = (s - pad * 2) / 3;
            return Container(
              decoration: BoxDecoration(borderRadius: BorderRadius.circular(s * 0.05), boxShadow: tableShadow),
              child: Stack(children: [
                Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: WoodPainter(radius: s * 0.05, seed: 5, groove: true)))),
                Positioned.fill(child: CustomPaint(painter: _XoxGrid(pad: pad))),
                for (var i = 0; i < 9; i++)
                  Positioned(
                    left: pad + (i % 3) * cell,
                    top: pad + (i ~/ 3) * cell,
                    width: cell,
                    height: cell,
                    child: MouseRegion(
                      cursor: my && cells[i] == null ? SystemMouseCursors.click : MouseCursor.defer,
                      onEnter: (_) => setState(() => _hover = i),
                      onExit: (_) => setState(() => _hover = _hover == i ? null : _hover),
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTap: my && cells[i] == null ? () async => showMoveError(context, await widget.move({'cell': i})) : null,
                        child: Semantics(
                          label: cells[i] == null ? l10n.tttCellEmpty(i ~/ 3 + 1, i % 3 + 1) : l10n.tttCell(i ~/ 3 + 1, i % 3 + 1, cells[i]),
                          button: my && cells[i] == null,
                          child: Padding(
                            padding: EdgeInsets.all(cell * 0.18),
                            child: cells[i] != null
                                ? TweenAnimationBuilder<double>(
                                    key: ValueKey('${cells[i]}$i'),
                                    tween: Tween(begin: i == _last ? 0 : 1, end: 1),
                                    duration: const Duration(milliseconds: 320),
                                    curve: Curves.easeOutBack,
                                    builder: (_, v, __) => Transform.scale(
                                      scale: 0.6 + 0.4 * v.clamp(0, 1.2),
                                      child: Opacity(opacity: v.clamp(0, 1), child: CustomPaint(painter: _Mark(cells[i]!, progress: v.clamp(0, 1)))),
                                    ),
                                  )
                                : (my && _hover == i ? Opacity(opacity: 0.28, child: CustomPaint(painter: _Mark(myMark))) : const SizedBox()),
                          ),
                        ),
                      ),
                    ),
                  ),
                if (line.length == 3)
                  Positioned.fill(
                    child: IgnorePointer(
                      child: AnimatedBuilder(
                        animation: _line,
                        builder: (_, __) => CustomPaint(painter: _WinLine(line: line, pad: pad, cell: cell, progress: Curves.easeOutCubic.transform(_line.value))),
                      ),
                    ),
                  ),
              ]),
            );
          }),
        ),
      ),
      const SizedBox(height: 10),
      if (you != null && t['status'] == 'playing') _Caption(myMark == 'X' ? l10n.tttYouPlayX : l10n.tttYouPlayO),
    ]);
  }
}

/// Inlaid light-wood lines between the squares.
class _XoxGrid extends CustomPainter {
  _XoxGrid({required this.pad});
  final double pad;

  @override
  void paint(Canvas canvas, Size size) {
    final cell = (size.width - pad * 2) / 3;
    final w = size.width * 0.018;
    for (var k = 1; k < 3; k++) {
      for (final vertical in [true, false]) {
        final a = vertical ? Offset(pad + k * cell, pad * 1.1) : Offset(pad * 1.1, pad + k * cell);
        final b = vertical ? Offset(pad + k * cell, size.height - pad * 1.1) : Offset(size.width - pad * 1.1, pad + k * cell);
        // Groove shadow, then the inlay, then its highlight.
        canvas.drawLine(a + const Offset(0, 1.5), b + const Offset(0, 1.5), Paint()
          ..color = Colors.black.withValues(alpha: 0.45)
          ..strokeWidth = w + 2
          ..strokeCap = StrokeCap.round);
        canvas.drawLine(a, b, Paint()
          ..shader = LinearGradient(colors: [GameMat.cream.withValues(alpha: 0.85), const Color(0xFFCDB38A)]).createShader(Rect.fromPoints(a, b))
          ..strokeWidth = w
          ..strokeCap = StrokeCap.round);
      }
    }
  }

  @override
  bool shouldRepaint(_XoxGrid o) => o.pad != pad;
}

/// X in ebony, O in ivory; drawn as strokes so they can draw themselves in.
class _Mark extends CustomPainter {
  _Mark(this.mark, {this.progress = 1});
  final String mark;
  final double progress;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.shortestSide;
    final w = s * 0.17;
    final c = size.center(Offset.zero);
    final x = mark == 'X';
    final shadow = Paint()
      ..color = Colors.black.withValues(alpha: 0.5)
      ..strokeWidth = w
      ..strokeCap = StrokeCap.round
      ..style = PaintingStyle.stroke
      ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 3);
    final rect = Rect.fromCircle(center: c, radius: s / 2);
    final body = Paint()
      ..strokeWidth = w
      ..strokeCap = StrokeCap.round
      ..style = PaintingStyle.stroke
      ..shader = LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: x ? const [Color(0xFFE0605A), Color(0xFFC0392B), Color(0xFF8E2219)] : const [Colors.white, GameMat.ivory, GameMat.ivoryEdge],
      ).createShader(rect);
    final shine = Paint()
      ..strokeWidth = w * 0.22
      ..strokeCap = StrokeCap.round
      ..style = PaintingStyle.stroke
      ..color = Colors.white.withValues(alpha: x ? 0.35 : 0.6);
    if (x) {
      final r = s * 0.36;
      final p1 = math.min(1.0, progress * 2), p2 = math.max(0.0, progress * 2 - 1);
      for (final (a, b, p) in [(c + Offset(-r, -r), c + Offset(r, r), p1), (c + Offset(r, -r), c + Offset(-r, r), p2)]) {
        if (p <= 0) continue;
        final e = Offset.lerp(a, b, p)!;
        canvas.drawLine(a + const Offset(0, 3), e + const Offset(0, 3), shadow);
        canvas.drawLine(a, e, body);
        canvas.drawLine(a + Offset(w * 0.15, -w * 0.15), e + Offset(w * 0.15, -w * 0.15), shine);
      }
    } else {
      final r = s * 0.33;
      final sweep = math.pi * 2 * progress;
      final arc = Rect.fromCircle(center: c, radius: r);
      canvas.drawArc(arc.shift(const Offset(0, 3)), -math.pi / 2, sweep, false, shadow);
      canvas.drawArc(arc, -math.pi / 2, sweep, false, body);
      canvas.drawArc(Rect.fromCircle(center: c, radius: r + w * 0.22), math.pi * 1.1, math.min(sweep, 1.1), false, shine);
    }
  }

  @override
  bool shouldRepaint(_Mark o) => o.mark != mark || o.progress != progress;
}

class _WinLine extends CustomPainter {
  _WinLine({required this.line, required this.pad, required this.cell, required this.progress});
  final List<int> line;
  final double pad, cell, progress;

  @override
  void paint(Canvas canvas, Size size) {
    Offset at(int i) => Offset(pad + (i % 3 + 0.5) * cell, pad + (i ~/ 3 + 0.5) * cell);
    final a = at(line.first), b = at(line.last);
    final d = (b - a) / (b - a).distance;
    final start = a - d * cell * 0.38, end = b + d * cell * 0.38;
    final e = Offset.lerp(start, end, progress)!;
    canvas.drawLine(start, e, Paint()
      ..color = GameMat.gold.withValues(alpha: 0.45)
      ..strokeWidth = cell * 0.16
      ..strokeCap = StrokeCap.round
      ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 8));
    canvas.drawLine(start, e, Paint()
      ..color = GameMat.gold
      ..strokeWidth = cell * 0.06
      ..strokeCap = StrokeCap.round);
  }

  @override
  bool shouldRepaint(_WinLine o) => o.progress != progress;
}

// ================================================================== Taş-kağıt-makas

List<(String, String, String)> get _picks => [('tas', 'tas', l10n.rpsRock), ('kagit', 'kagit', l10n.rpsPaper), ('makas', 'makas', l10n.rpsScissors)];
(String, String, String)? _pick(String? k) => _picks.where((p) => p.$1 == k).firstOrNull;

class RpsBoard extends StatefulWidget {
  const RpsBoard({super.key, required this.t, required this.move});
  final Map<String, dynamic> t;
  final MoveFn move;

  @override
  State<RpsBoard> createState() => _RpsBoardState();
}

class _RpsBoardState extends State<RpsBoard> {
  int _seenRounds = 0;
  bool _revealing = false;
  Timer? _reveal;

  @override
  void initState() {
    super.initState();
    _seenRounds = _rounds.length;
  }

  @override
  void dispose() {
    _reveal?.cancel();
    super.dispose();
  }

  List<Map> get _rounds => (_g(widget.t)['rounds'] as List<dynamic>? ?? const []).cast<Map>();

  @override
  void didUpdateWidget(RpsBoard old) {
    super.didUpdateWidget(old);
    if (_rounds.length > _seenRounds) {
      _seenRounds = _rounds.length;
      // A round just closed: hold its two cards face up for a moment.
      setState(() => _revealing = true);
      GameSounds.instance.play('draw');
      _reveal?.cancel();
      _reveal = Timer(const Duration(milliseconds: 1900), () {
        if (mounted) setState(() => _revealing = false);
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = widget.t;
    final g = _g(t);
    final you = _you(t);
    final me = you ?? 0;
    final other = 1 - me;
    final seats = _seats(t);
    final rounds = _rounds;
    final wins = (g['wins'] as List<dynamic>? ?? const [0, 0]).map((x) => (x as num).toInt()).toList();
    final mine = g['mine'] as String?;
    final chosen = (g['chosen'] as List<dynamic>? ?? const [false, false]).cast<bool>();
    final my = _myTurn(t) && mine == null;
    final lastRound = rounds.isEmpty ? null : rounds.last;
    final showLast = (_revealing || t['status'] == 'done') && lastRound != null;
    final lastPicks = showLast ? (lastRound['picks'] as List).cast<String?>() : null;
    final lastWinner = showLast ? (lastRound['winner'] as num?)?.toInt() : null;

    Widget slot(int seat) {
      final up = lastPicks?[seat];
      final ready = showLast || chosen.elementAtOrNull(seat) == true || (seat == you && mine != null);
      final face = up ?? (seat == you ? mine : null);
      final highlight = showLast && lastWinner == seat;
      return Column(mainAxisSize: MainAxisSize.min, children: [
        Text(seats.elementAtOrNull(seat) ?? '', style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w700)),
        const SizedBox(height: 8),
        _PlayingCard(face: face, faceUp: showLast || (seat == you && mine != null), empty: !ready, win: highlight, lose: showLast && lastWinner != null && lastWinner != seat),
        const SizedBox(height: 8),
        _Pips(wins: wins.elementAtOrNull(seat) ?? 0),
      ]);
    }

    String caption() {
      if (t['status'] != 'playing') return '';
      if (showLast) return lastWinner == null ? l10n.rpsDraw : (lastWinner == you ? l10n.rpsYouWon : l10n.rpsTheyWon(seats.elementAtOrNull(lastWinner) ?? ''));
      if (you == null) return l10n.rpsRevealTogether;
      if (mine == null) return l10n.rpsPick;
      return chosen.elementAtOrNull(other) == true ? l10n.rpsRevealing : l10n.rpsWaiting;
    }

    return LayoutBuilder(builder: (context, c) {
      final phone = c.maxWidth < 560;
      // A phone on its side: the choice cards stand beside the table.
      final short = c.maxHeight < 360 && c.maxWidth > c.maxHeight * 1.4;
      final parts = <Widget>[
        Expanded(
          child: BoardBox(
            aspect: phone ? 0.95 : 1.45,
            max: 900,
            child: Container(
              decoration: BoxDecoration(borderRadius: BorderRadius.circular(28), boxShadow: tableShadow),
              child: Stack(children: [
                Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: WoodPainter(radius: 28, seed: 9)))),
                Positioned.fill(child: Padding(padding: const EdgeInsets.all(14), child: CustomPaint(painter: FeltPainter(radius: 18)))),
                Positioned.fill(
                  child: Padding(
                    padding: EdgeInsets.all(c.maxHeight < 420 ? 20 : 26),
                    child: LayoutBuilder(builder: (context, felt) => Column(children: [
                      if (felt.maxHeight > 200) Text(l10n.rpsBestOf3, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: GameMat.ivory.withValues(alpha: 0.85), fontSize: 13.5, letterSpacing: 0.4)),
                      Expanded(
                        child: Row(mainAxisAlignment: MainAxisAlignment.spaceEvenly, children: [
                          Flexible(child: FittedBox(fit: BoxFit.scaleDown, child: slot(me))),
                          Text('VS', style: TextStyle(color: GameMat.ivory.withValues(alpha: 0.8), fontWeight: FontWeight.w900, fontSize: 22, letterSpacing: 2)),
                          Flexible(child: FittedBox(fit: BoxFit.scaleDown, child: slot(other))),
                        ]),
                      ),
                      _Caption(caption(), strong: my),
                      const SizedBox(height: 4),
                      // One line, smaller when there are many rounds.
                      if (rounds.isNotEmpty && felt.maxHeight > 160)
                        FittedBox(fit: BoxFit.scaleDown, child: Row(mainAxisSize: MainAxisSize.min, spacing: 6, children: [
                          for (final (i, r) in rounds.indexed)
                            Tooltip(
                              message: l10n.gameRoundN(i + 1),
                              child: Container(
                                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                                decoration: BoxDecoration(
                                  color: Colors.black.withValues(alpha: 0.28),
                                  borderRadius: BorderRadius.circular(10),
                                  border: Border.all(color: r['winner'] == null ? Colors.white12 : (r['winner'] == you ? GameMat.gold.withValues(alpha: 0.6) : Colors.white24)),
                                ),
                                child: Row(mainAxisSize: MainAxisSize.min, children: [
                                  for (final k in [(r['picks'] as List)[me] as String?, (r['picks'] as List)[other] as String?])
                                    Padding(padding: const EdgeInsets.symmetric(horizontal: 1), child: k == null ? const SizedBox(width: 20) : RpsIcon(k, size: 20)),
                                ]),
                              ),
                            ),
                        ])),
                    ])),
                  ),
                ),
              ]),
            ),
          ),
        ),
        const SizedBox(height: 12),
        if (you != null && t['status'] == 'playing')
          // Under the table; beside it, one above the other, on a phone on its side.
          FittedBox(fit: BoxFit.scaleDown, child: Flex(direction: short ? Axis.vertical : Axis.horizontal, mainAxisSize: MainAxisSize.min, children: [
            for (final p in _picks)
              Padding(
                padding: EdgeInsets.symmetric(horizontal: short ? 0 : 6, vertical: short ? 5 : 0),
                child: _ChoiceCard(
                  pick: p.$2,
                  label: p.$3,
                  selected: mine == p.$1,
                  enabled: my,
                  compact: phone || short,
                  onTap: () async => showMoveError(context, await widget.move({'pick': p.$1})),
                ),
              ),
          ])),
      ];
      if (short) return Row(children: [parts.first, if (parts.length > 2) ...[const SizedBox(width: 12), parts.last]]);
      return Column(children: parts);
    });
  }
}

/// A card on the felt: back (patterned) until it turns over.
class _PlayingCard extends StatelessWidget {
  const _PlayingCard({this.face, this.faceUp = false, this.empty = false, this.win = false, this.lose = false});
  final String? face;
  final bool faceUp, empty, win, lose;

  @override
  Widget build(BuildContext context) {
    const w = 104.0, h = 144.0;
    if (empty) {
      return Container(
        width: w,
        height: h,
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(14),
          border: Border.all(color: GameMat.cream.withValues(alpha: 0.25), width: 2),
        ),
        child: Center(child: Icon(Icons.hourglass_empty_rounded, color: GameMat.cream.withValues(alpha: 0.35))),
      );
    }
    return TweenAnimationBuilder<double>(
      tween: Tween(begin: 0, end: faceUp ? 1 : 0),
      duration: const Duration(milliseconds: 420),
      curve: Curves.easeInOutCubic,
      builder: (_, v, __) {
        final showFace = v > 0.5;
        return Transform(
          alignment: Alignment.center,
          transform: Matrix4.identity()
            ..setEntry(3, 2, 0.0015)
            ..rotateY(math.pi * v + (showFace ? math.pi : 0)),
          child: AnimatedScale(
            scale: win ? 1.08 : 1,
            duration: GameMotion.turn,
            child: AnimatedOpacity(
              opacity: lose ? 0.55 : 1,
              duration: GameMotion.turn,
              child: Container(
                width: w,
                height: h,
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(14),
                  gradient: showFace
                      ? const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Colors.white, GameMat.ivory, GameMat.ivoryShade])
                      : const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Color(0xFF7A1F1A), Color(0xFF4E1411)]),
                  border: Border.all(color: win ? GameMat.gold : (showFace ? GameMat.ivoryEdge : const Color(0xFFB98B4E)), width: win ? 3 : 1.5),
                  boxShadow: [
                    const BoxShadow(color: Color(0x80000000), blurRadius: 10, offset: Offset(0, 6)),
                    if (win) BoxShadow(color: GameMat.gold.withValues(alpha: 0.5), blurRadius: 18),
                  ],
                ),
                child: showFace
                    ? Column(mainAxisAlignment: MainAxisAlignment.center, children: [
                        face == null ? const Icon(Icons.help_outline_rounded, size: 54, color: Color(0xFF8A7A5A)) : RpsIcon(face!, size: 66),
                        const SizedBox(height: 6),
                        Text(_pick(face)?.$3 ?? '', style: const TextStyle(color: Color(0xFF3B2A16), fontWeight: FontWeight.w800)),
                      ])
                    : CustomPaint(painter: _CardBack()),
              ),
            ),
          ),
        );
      },
    );
  }
}

class _CardBack extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final inner = (Offset.zero & size).deflate(8);
    canvas.drawRRect(RRect.fromRectAndRadius(inner, const Radius.circular(8)), Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..color = const Color(0xFFD9B26A).withValues(alpha: 0.7));
    canvas.save();
    canvas.clipRRect(RRect.fromRectAndRadius(inner.deflate(4), const Radius.circular(6)));
    final p = Paint()
      ..color = const Color(0xFFD9B26A).withValues(alpha: 0.18)
      ..strokeWidth = 1;
    for (var x = -size.height; x < size.width + size.height; x += 9) {
      canvas.drawLine(Offset(x, 0), Offset(x + size.height, size.height), p);
      canvas.drawLine(Offset(x + size.height, 0), Offset(x, size.height), p);
    }
    canvas.restore();
    canvas.drawCircle(size.center(Offset.zero), 16, Paint()..color = const Color(0xFF4E1411));
    canvas.drawCircle(size.center(Offset.zero), 16, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..color = const Color(0xFFD9B26A));
    final tp = TextPainter(text: const TextSpan(text: 'M', style: TextStyle(color: Color(0xFFD9B26A), fontWeight: FontWeight.w900, fontSize: 16)), textDirection: TextDirection.ltr)..layout();
    tp.paint(canvas, size.center(Offset(-tp.width / 2, -tp.height / 2)));
  }

  @override
  bool shouldRepaint(_CardBack o) => false;
}

/// Rounds won as two gold pips.
class _Pips extends StatelessWidget {
  const _Pips({required this.wins});
  final int wins;

  @override
  Widget build(BuildContext context) => Row(mainAxisSize: MainAxisSize.min, children: [
        for (var i = 0; i < 2; i++)
          AnimatedContainer(
            duration: GameMotion.turn,
            margin: const EdgeInsets.symmetric(horizontal: 3),
            width: 14,
            height: 14,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: i < wins ? GameMat.gold : Colors.transparent,
              border: Border.all(color: GameMat.gold.withValues(alpha: 0.7), width: 1.5),
              boxShadow: i < wins ? [BoxShadow(color: GameMat.gold.withValues(alpha: 0.5), blurRadius: 8)] : null,
            ),
          ),
      ]);
}

class _ChoiceCard extends StatefulWidget {
  const _ChoiceCard({required this.pick, required this.label, required this.selected, required this.enabled, required this.onTap, this.compact = false});
  final String pick, label;
  final bool selected, enabled, compact;
  final VoidCallback onTap;

  @override
  State<_ChoiceCard> createState() => _ChoiceCardState();
}

class _ChoiceCardState extends State<_ChoiceCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final lift = widget.enabled && _hover ? -8.0 : (widget.selected ? -12.0 : 0.0);
    final w = widget.compact ? 86.0 : 104.0;
    return MouseRegion(
      cursor: widget.enabled ? SystemMouseCursors.click : MouseCursor.defer,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        onTap: widget.enabled ? widget.onTap : null,
        child: Semantics(
          button: true,
          enabled: widget.enabled,
          label: widget.label,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 160),
            curve: Curves.easeOut,
            transform: Matrix4.translationValues(0, lift, 0),
            width: w,
            height: w * 1.25,
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(16),
              gradient: const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Colors.white, GameMat.ivory, GameMat.ivoryShade]),
              border: Border.all(color: widget.selected ? GameMat.gold : GameMat.ivoryEdge, width: widget.selected ? 3 : 1),
              boxShadow: [
                BoxShadow(color: Colors.black.withValues(alpha: 0.5), blurRadius: _hover || widget.selected ? 16 : 6, offset: Offset(0, _hover || widget.selected ? 10 : 4)),
                if (widget.selected) BoxShadow(color: GameMat.gold.withValues(alpha: 0.45), blurRadius: 18),
              ],
            ),
            child: Opacity(
              opacity: widget.enabled || widget.selected ? 1 : 0.5,
              child: Column(mainAxisAlignment: MainAxisAlignment.center, children: [
                RpsIcon(widget.pick, size: widget.compact ? 50 : 60),
                const SizedBox(height: 6),
                Text(widget.label, style: const TextStyle(color: Color(0xFF3B2A16), fontWeight: FontWeight.w800)),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

// ================================================================== Zar

/// An ivory die with dark pips (the one is red); public for the lobby and other boards.
class IvoryDie extends StatelessWidget {
  const IvoryDie({super.key, required this.face, this.size = 56});
  final int face;
  final double size;

  static const _pips = {
    1: [(0.5, 0.5)],
    2: [(0.27, 0.27), (0.73, 0.73)],
    3: [(0.27, 0.27), (0.5, 0.5), (0.73, 0.73)],
    4: [(0.27, 0.27), (0.73, 0.27), (0.27, 0.73), (0.73, 0.73)],
    5: [(0.27, 0.27), (0.73, 0.27), (0.5, 0.5), (0.27, 0.73), (0.73, 0.73)],
    6: [(0.27, 0.25), (0.73, 0.25), (0.27, 0.5), (0.73, 0.5), (0.27, 0.75), (0.73, 0.75)],
  };

  @override
  Widget build(BuildContext context) {
    final s = size;
    return Container(
      width: s,
      height: s,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(s * 0.2),
        gradient: const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Colors.white, Color(0xFFF2EBDD), Color(0xFFD9CDB4)]),
        boxShadow: const [BoxShadow(color: Color(0x99000000), blurRadius: 6, offset: Offset(2, 5)), BoxShadow(color: Color(0xFFBFB08F), offset: Offset(1.5, 2.5))],
      ),
      child: Stack(children: [
        for (final (x, y) in _pips[face.clamp(1, 6)]!)
          Positioned(
            left: s * x - s * 0.085,
            top: s * y - s * 0.085,
            width: s * 0.17,
            height: s * 0.17,
            child: DecoratedBox(decoration: BoxDecoration(shape: BoxShape.circle, color: face == 1 ? const Color(0xFFB3261E) : const Color(0xFF1F1A15))),
          ),
      ]),
    );
  }
}

/// Two dice that tumble in when the roll changes.
class _RollingPair extends StatefulWidget {
  const _RollingPair({required this.roll, required this.size});
  final List<int> roll;
  final double size;

  @override
  State<_RollingPair> createState() => _RollingPairState();
}

class _RollingPairState extends State<_RollingPair> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: GameMotion.dice);
  final _rnd = math.Random();

  @override
  void initState() {
    super.initState();
    _c.value = 1;
  }

  @override
  void didUpdateWidget(_RollingPair old) {
    super.didUpdateWidget(old);
    if (old.roll.join() != widget.roll.join()) {
      _c.forward(from: 0);
      GameSounds.instance.play('dice');
    }
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
        animation: _c,
        builder: (_, __) {
          final v = Curves.easeOutCubic.transform(_c.value);
          final rolling = _c.isAnimating && v < 0.85;
          return Row(mainAxisSize: MainAxisSize.min, children: [
            for (var i = 0; i < widget.roll.length; i++)
              Padding(
                padding: EdgeInsets.symmetric(horizontal: widget.size * 0.08),
                child: Transform.translate(
                  offset: Offset((1 - v) * (i == 0 ? -40 : 40), -math.sin(v * math.pi * 2.5).abs() * (1 - v) * widget.size * 0.5),
                  child: Transform.rotate(
                    angle: (1 - v) * (i == 0 ? 5 : -6) + (i == 0 ? -0.08 : 0.1),
                    child: IvoryDie(face: rolling ? 1 + _rnd.nextInt(6) : widget.roll[i], size: widget.size),
                  ),
                ),
              ),
          ]);
        },
      );
}

class DiceBoard extends StatelessWidget {
  const DiceBoard({super.key, required this.t, required this.move});
  final Map<String, dynamic> t;
  final MoveFn move;

  @override
  Widget build(BuildContext context) {
    final g = _g(t);
    final seats = _seats(t);
    final rolls = (g['rolls'] as List<dynamic>? ?? const []);
    final alive = (g['alive'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt()).toSet();
    final history = (g['history'] as List<dynamic>? ?? const []);
    final my = _myTurn(t);
    final turn = (t['turn'] as num?)?.toInt();
    final you = _you(t);
    List<int>? rollOf(int i) => i < rolls.length && rolls[i] != null ? (rolls[i] as List).map((x) => (x as num).toInt()).toList() : null;
    final totals = [for (var i = 0; i < seats.length; i++) rollOf(i)?.fold<int>(0, (a, b) => a + b)];
    final best = totals.whereType<int>().fold<int>(0, math.max);

    return LayoutBuilder(builder: (context, c) {
      final phone = c.maxWidth < 560;
      final n = seats.length;
      // A phone on its side: a wide, low table with the button beside it.
      final short = c.maxHeight < 360 && c.maxWidth > c.maxHeight * 1.4;
      final aspect = phone && !short ? 0.9 : (short ? (c.maxWidth / c.maxHeight).clamp(1.5, 2.4) : 1.5);
      final parts = <Widget>[
        Expanded(
          child: BoardBox(
            aspect: aspect,
            max: 960,
            child: Container(
              decoration: BoxDecoration(borderRadius: BorderRadius.circular(30), boxShadow: tableShadow),
              child: Stack(children: [
                Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: WoodPainter(radius: 30, seed: 17)))),
                Positioned.fill(child: Padding(padding: const EdgeInsets.all(16), child: CustomPaint(painter: FeltPainter(radius: 20, seed: 7)))),
                Positioned.fill(
                  child: Padding(
                    padding: const EdgeInsets.all(26),
                    child: Column(children: [
                      Flexible(child: Text(
                        history.isNotEmpty ? l10n.diceTie : l10n.diceHighest,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        textAlign: TextAlign.center,
                        style: TextStyle(color: history.isNotEmpty ? GameMat.gold : GameMat.cream.withValues(alpha: 0.75), fontWeight: history.isNotEmpty ? FontWeight.w800 : FontWeight.w500, fontSize: 13),
                      )),
                      const SizedBox(height: 6),
                      Expanded(
                        flex: 8,
                        child: LayoutBuilder(builder: (context, inner) {
                          // As many seats side by side as keep room for a name and two dice.
                          final most = ((inner.maxWidth + 14) / 134).floor().clamp(1, 4);
                          final cols = n <= most ? n : (n == 4 && most == 3 ? 2 : most);
                          final seatW = ((inner.maxWidth - 14 * (cols - 1)) / cols).clamp(0.0, 340.0);
                          final die = ((seatW - 30) / 2.4).clamp(20.0, short ? 40.0 : 54.0);
                          return FittedBox(fit: BoxFit.scaleDown, child: SizedBox(width: inner.maxWidth, child: Wrap(alignment: WrapAlignment.center, runAlignment: WrapAlignment.center, spacing: 14, runSpacing: 14, children: [
                            for (var i = 0; i < n; i++)
                              SizedBox(
                                width: seatW,
                                child: _DiceSeat(
                                  name: seats[i],
                                  roll: rollOf(i),
                                  total: totals[i],
                                  leading: totals[i] != null && totals[i] == best && alive.contains(i),
                                  out: !alive.contains(i),
                                  active: turn == i && t['status'] == 'playing',
                                  me: i == you,
                                  dieSize: die,
                                ),
                              ),
                          ])));
                        }),
                      ),
                    ]),
                  ),
                ),
              ]),
            ),
          ),
        ),
        SizedBox(width: short ? (my ? 12 : 0) : 0, height: 12),
        SizedBox(
          height: 56,
          child: my
              ? GoldPulse(
                  min: 0.8,
                  child: FilledButton.icon(
                    style: FilledButton.styleFrom(
                      backgroundColor: GameMat.gold,
                      foregroundColor: const Color(0xFF2A1D14),
                      minimumSize: Size(short ? 120 : 200, 54),
                      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(27)),
                      elevation: 6,
                    ),
                    onPressed: () async => showMoveError(context, await move({'roll': true})),
                    icon: const Icon(Icons.casino_rounded),
                    label: Text(l10n.tavlaRoll, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w800)),
                  ),
                )
              : const SizedBox(),
        ),
      ];
      return short ? Row(children: parts) : Column(children: parts);
    });
  }
}

class _DiceSeat extends StatelessWidget {
  const _DiceSeat({
    required this.name,
    required this.roll,
    required this.total,
    required this.leading,
    required this.out,
    required this.active,
    required this.me,
    required this.dieSize,
  });
  final String name;
  final List<int>? roll;
  final int? total;
  final bool leading, out, active, me;
  final double dieSize;

  @override
  Widget build(BuildContext context) => AnimatedOpacity(
        duration: GameMotion.turn,
        opacity: out ? 0.4 : 1,
        child: AnimatedContainer(
          duration: GameMotion.turn,
          padding: const EdgeInsets.fromLTRB(14, 10, 14, 12),
          decoration: BoxDecoration(
            color: Colors.black.withValues(alpha: active ? 0.32 : 0.2),
            borderRadius: BorderRadius.circular(18),
            border: Border.all(color: active ? GameMat.gold : (leading ? GameMat.gold.withValues(alpha: 0.4) : Colors.white10), width: active ? 2 : 1),
            boxShadow: active ? [BoxShadow(color: GameMat.gold.withValues(alpha: 0.25), blurRadius: 16)] : null,
          ),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Row(children: [
              // A narrow seat (small phones) keeps the name and the total.
              if (dieSize > 34) ...[NickAvatar(nick: name, size: 26), const SizedBox(width: 8)],
              Expanded(
                child: Text(
                  me ? l10n.nameYou(name) : name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w700),
                ),
              ),
              if (total != null)
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 2),
                  decoration: BoxDecoration(color: leading ? GameMat.gold : Colors.white12, borderRadius: BorderRadius.circular(10)),
                  child: Text('$total', style: TextStyle(fontWeight: FontWeight.w900, color: leading ? const Color(0xFF2A1D14) : GameMat.textOnRoom, fontFeatures: tabular)),
                ),
            ]),
            const SizedBox(height: 10),
            SizedBox(
              height: dieSize + 8,
              child: roll != null
                  ? _RollingPair(roll: roll!, size: dieSize)
                  : Center(
                      child: Text(active ? (me ? l10n.diceYourTurn : l10n.diceRolling) : l10n.diceWaitingTurn, maxLines: 2, overflow: TextOverflow.ellipsis, textAlign: TextAlign.center, style: TextStyle(color: active ? GameMat.gold : GameMat.mutedOnRoom, fontSize: 12.5)),
                    ),
            ),
          ]),
        ),
      );
}

// ================================================================== Bilgi yarışması

/// The most progress dots a quiz board draws, whatever count a server sends.
const quizMaxQuestions = 50;

class QuizBoard extends StatefulWidget {
  const QuizBoard({super.key, required this.t, required this.move});
  final Map<String, dynamic> t;
  final MoveFn move;

  @override
  State<QuizBoard> createState() => _QuizBoardState();
}

class _QuizBoardState extends State<QuizBoard> {
  Timer? _clock;
  int? _pending;
  String _lastPhase = '';
  int _lastIndex = -1;

  static const _letterColors = [Color(0xFF3E7BFA), Color(0xFFE0A030), Color(0xFF2EB67D), Color(0xFFD9534F)];

  @override
  void initState() {
    super.initState();
    _clock = Timer.periodic(const Duration(milliseconds: 200), (_) {
      if (mounted) setState(() {});
    });
  }

  @override
  void dispose() {
    _clock?.cancel();
    super.dispose();
  }

  @override
  void didUpdateWidget(QuizBoard old) {
    super.didUpdateWidget(old);
    final g = _g(widget.t);
    final phase = g['phase'] as String? ?? 'question';
    final index = (g['index'] as num?)?.toInt() ?? 0;
    if (phase != _lastPhase || index != _lastIndex) {
      if (phase == 'reveal') {
        final mine = (g['mine'] as num?)?.toInt();
        final right = (g['right'] as num?)?.toInt();
        if (mine != null) GameSounds.instance.play(mine == right ? 'win' : 'lose', volume: 55);
      } else if (index != _lastIndex) {
        GameSounds.instance.play('turn');
        _pending = null;
      }
      _lastPhase = phase;
      _lastIndex = index;
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = widget.t;
    final g = _g(t);
    final seats = _seats(t);
    final phase = g['phase'] as String? ?? 'question';
    // A quiz question has at most four answers (A–D); more from a server are not drawn.
    final options = (g['options'] as List<dynamic>? ?? const []).whereType<String>().take(4).toList();
    final mine = (g['mine'] as num?)?.toInt() ?? _pending;
    final right = (g['right'] as num?)?.toInt();
    final answers = (g['answers'] as List<dynamic>?);
    final scores = (g['scores'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt()).toList();
    final answered = (g['answered'] as List<dynamic>? ?? const []).cast<bool>();
    final deadline = (g['deadline'] as num?)?.toInt() ?? 0;
    final total = 15.0;
    final left = ((deadline - DateTime.now().millisecondsSinceEpoch) / 1000).clamp(0.0, total);
    final you = _you(t);
    final canAnswer = phase == 'question' && you != null && mine == null && t['status'] == 'playing';
    final index = (g['index'] as num? ?? 0).toInt();
    // Server values bound what is built: a quiz has ten questions (at most 50 drawn).
    final count = (g['count'] as num? ?? 10).toInt().clamp(0, quizMaxQuestions);
    final order = [for (var i = 0; i < seats.length; i++) i]..sort((a, b) => (scores.elementAtOrNull(b) ?? 0).compareTo(scores.elementAtOrNull(a) ?? 0));

    return LayoutBuilder(builder: (context, c) {
      final phone = c.maxWidth < 640;
      // A phone on its side: less air, so the question and its answers fit the height.
      final short = c.maxHeight < 400 && !phone;
      final questionCard = Container(
        padding: short ? const EdgeInsets.fromLTRB(18, 10, 18, 14) : EdgeInsets.fromLTRB(phone ? 18 : 28, phone ? 18 : 24, phone ? 18 : 28, phone ? 20 : 28),
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(24),
          gradient: const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Color(0xFF2B2140), Color(0xFF17122A)]),
          border: Border.all(color: Colors.white.withValues(alpha: 0.1)),
          boxShadow: tableShadow,
        ),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          Row(children: [
            // Progress dots for the ten questions.
            Expanded(
              child: Wrap(spacing: 5, runSpacing: 5, children: [
                for (var i = 0; i < count; i++)
                  AnimatedContainer(
                    duration: GameMotion.turn,
                    width: i == index ? 22 : 8,
                    height: 8,
                    decoration: BoxDecoration(color: i < index ? GameMat.gold.withValues(alpha: 0.7) : (i == index ? GameMat.gold : Colors.white24), borderRadius: BorderRadius.circular(4)),
                  ),
              ]),
            ),
            const SizedBox(width: 12),
            _TimerRing(left: phase == 'question' ? left : 0, total: total, size: short ? 40 : (phone ? 48 : 58)),
          ]),
          SizedBox(height: short ? 4 : 14),
          Row(children: [
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
              decoration: BoxDecoration(color: GameMat.gold.withValues(alpha: 0.16), borderRadius: BorderRadius.circular(10)),
              child: Text(upperCase(g['category'] as String? ?? ''), style: const TextStyle(color: GameMat.gold, fontSize: 11.5, fontWeight: FontWeight.w800, letterSpacing: 1)),
            ),
            const SizedBox(width: 10),
            Flexible(child: Text(l10n.quizQuestionN(index + 1, count), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: GameMat.mutedOnRoom, fontWeight: FontWeight.w600))),
          ]),
          SizedBox(height: short ? 8 : 14),
          AnimatedSwitcher(
            duration: GameMotion.curtain,
            transitionBuilder: (c, a) => FadeTransition(opacity: a, child: SlideTransition(position: Tween(begin: const Offset(0.04, 0), end: Offset.zero).animate(a), child: c)),
            layoutBuilder: (cur, prev) => Stack(alignment: Alignment.centerLeft, children: [...prev, if (cur != null) cur]),
            child: Text(
              g['question'] as String? ?? '',
              key: ValueKey(index),
              style: TextStyle(color: Colors.white, fontSize: phone || short ? 19 : 24, fontWeight: FontWeight.w800, height: 1.3),
            ),
          ),
          SizedBox(height: short ? 10 : 20),
          LayoutBuilder(builder: (context, cc) {
            final two = cc.maxWidth > (short ? 380 : 520);
            final w = two ? (cc.maxWidth - 12) / 2 : cc.maxWidth;
            return Wrap(spacing: 12, runSpacing: 12, children: [
              for (final (i, o) in options.indexed)
                SizedBox(
                  width: w,
                  child: _AnswerButton(
                    letter: 'ABCD'[i],
                    color: _letterColors[i % 4],
                    text: o,
                    enabled: canAnswer,
                    chosen: mine == i,
                    right: right == null ? null : right == i,
                    reveal: right != null,
                    who: [
                      if (answers != null)
                        for (var s = 0; s < answers.length; s++)
                          if (answers[s] == i) seats.elementAtOrNull(s) ?? '',
                    ],
                    onTap: () async {
                      setState(() => _pending = i);
                      final err = await widget.move({'answer': i});
                      if (err != null && mounted) {
                        setState(() => _pending = null);
                        if (context.mounted) showMoveError(context, err);
                      }
                    },
                  ),
                ),
            ]);
          }),
          if (phase == 'question' && mine != null) ...[
            const SizedBox(height: 14),
            Center(child: Text(l10n.quizAnswered, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 13))),
          ],
        ]),
      );

      final board = Container(
        width: phone ? double.infinity : 250,
        padding: const EdgeInsets.all(14),
        decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.3), borderRadius: BorderRadius.circular(20), border: Border.all(color: GameMat.glassBorder)),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          Text(l10n.gameScoreboard, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 11.5, fontWeight: FontWeight.w800, letterSpacing: 1)),
          const SizedBox(height: 10),
          for (final (place, s) in order.indexed)
            AnimatedContainer(
              duration: GameMotion.turn,
              margin: const EdgeInsets.only(bottom: 6),
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
              decoration: BoxDecoration(
                color: s == you ? GameMat.gold.withValues(alpha: 0.12) : Colors.white.withValues(alpha: 0.04),
                borderRadius: BorderRadius.circular(12),
              ),
              child: Row(children: [
                SizedBox(
                  width: 22,
                  child: place == 0 && (scores.elementAtOrNull(s) ?? 0) > 0
                      ? const CrownIcon(size: 18)
                      : Text('${place + 1}', style: const TextStyle(color: GameMat.mutedOnRoom, fontWeight: FontWeight.w800)),
                ),
                NickAvatar(nick: seats.elementAtOrNull(s) ?? '', size: 24),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    seats.elementAtOrNull(s) ?? '',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(color: GameMat.textOnRoom, fontWeight: s == you ? FontWeight.w800 : FontWeight.w600),
                  ),
                ),
                if (phase == 'question')
                  AnimatedOpacity(
                    duration: GameMotion.turn,
                    opacity: s < answered.length && answered[s] ? 1 : 0,
                    child: const Padding(padding: EdgeInsets.only(right: 6), child: Icon(Icons.check_circle_rounded, size: 16, color: Color(0xFF2EB67D))),
                  ),
                TweenAnimationBuilder<double>(
                  tween: Tween(end: (scores.elementAtOrNull(s) ?? 0).toDouble()),
                  duration: const Duration(milliseconds: 600),
                  builder: (_, v, __) => Text('${v.round()}', style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w900, fontSize: 16, fontFeatures: tabular)),
                ),
              ]),
            ),
        ]),
      );

      if (phone) {
        return ListView(padding: const EdgeInsets.fromLTRB(4, 4, 4, 16), children: [questionCard, const SizedBox(height: 12), board]);
      }
      return Center(
        child: SingleChildScrollView(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 1080),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Expanded(child: questionCard),
              const SizedBox(width: 16),
              board,
            ]),
          ),
        ),
      );
    });
  }
}

class _TimerRing extends StatelessWidget {
  const _TimerRing({required this.left, required this.total, required this.size});
  final double left, total, size;

  @override
  Widget build(BuildContext context) {
    final urgent = left > 0 && left < 5;
    final color = urgent ? GameMat.danger : GameMat.gold;
    return SizedBox(
      width: size,
      height: size,
      child: Stack(alignment: Alignment.center, children: [
        CircularProgressIndicator(value: left / total, strokeWidth: 4, color: color, backgroundColor: Colors.white12),
        Text(left > 0 ? '${left.ceil()}' : '—', style: TextStyle(color: color, fontWeight: FontWeight.w900, fontSize: size * 0.34, fontFeatures: tabular)),
      ]),
    );
  }
}

class _AnswerButton extends StatefulWidget {
  const _AnswerButton({
    required this.letter,
    required this.color,
    required this.text,
    required this.enabled,
    required this.chosen,
    required this.right,
    required this.reveal,
    required this.who,
    required this.onTap,
  });
  final String letter, text;
  final Color color;
  final bool enabled, chosen, reveal;
  final bool? right;
  final List<String> who;
  final VoidCallback onTap;

  @override
  State<_AnswerButton> createState() => _AnswerButtonState();
}

class _AnswerButtonState extends State<_AnswerButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final right = widget.right == true;
    final wrongPick = widget.reveal && widget.chosen && !right;
    final dim = widget.reveal && !right && !widget.chosen;
    final bg = right
        ? const Color(0xFF1F7A52)
        : wrongPick
            ? const Color(0xFF8A2B2B)
            : widget.chosen
                ? widget.color.withValues(alpha: 0.35)
                : Colors.white.withValues(alpha: _hover && widget.enabled ? 0.12 : 0.06);
    return MouseRegion(
      cursor: widget.enabled ? SystemMouseCursors.click : MouseCursor.defer,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        onTap: widget.enabled ? widget.onTap : null,
        child: Semantics(
          button: true,
          enabled: widget.enabled,
          label: '${widget.letter}: ${widget.text}',
          child: AnimatedOpacity(
            duration: GameMotion.turn,
            opacity: dim ? 0.45 : 1,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 180),
              constraints: const BoxConstraints(minHeight: 58),
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
              transform: Matrix4.translationValues(0, _hover && widget.enabled ? -2 : 0, 0),
              decoration: BoxDecoration(
                color: bg,
                borderRadius: BorderRadius.circular(16),
                border: Border.all(color: right ? const Color(0xFF3DDC97) : (widget.chosen ? widget.color : Colors.white12), width: right || widget.chosen ? 2 : 1),
                boxShadow: right ? [BoxShadow(color: const Color(0xFF3DDC97).withValues(alpha: 0.35), blurRadius: 18)] : null,
              ),
              child: Row(children: [
                Container(
                  width: 32,
                  height: 32,
                  alignment: Alignment.center,
                  decoration: BoxDecoration(color: widget.color, borderRadius: BorderRadius.circular(10)),
                  child: Text(widget.letter, style: const TextStyle(color: Colors.white, fontWeight: FontWeight.w900)),
                ),
                const SizedBox(width: 12),
                Expanded(child: Text(widget.text, style: const TextStyle(color: Colors.white, fontSize: 16, fontWeight: FontWeight.w600))),
                for (final w in widget.who.take(4))
                  // Three or more overlap, so the answer keeps its room.
                  Align(widthFactor: widget.who.length > 2 ? 0.6 : 1.12, child: Tooltip(message: w, child: NickAvatar(nick: w, size: 22))),
                if (right) const Padding(padding: EdgeInsets.only(left: 6), child: Icon(Icons.check_circle_rounded, color: Colors.white)),
                if (wrongPick) const Padding(padding: EdgeInsets.only(left: 6), child: Icon(Icons.cancel_rounded, color: Colors.white)),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

/// An X and an O as on the board, for the lobby card.
class XoxArt extends StatelessWidget {
  const XoxArt({super.key, this.size = 34});
  final double size;

  @override
  Widget build(BuildContext context) => Center(
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          SizedBox(width: size, height: size, child: CustomPaint(painter: _Mark('X'))),
          SizedBox(width: size * 0.3),
          SizedBox(width: size, height: size, child: CustomPaint(painter: _Mark('O'))),
        ]),
      );
}
