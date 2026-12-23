// Tavla (karar 0043, 0044): a walnut board with inlaid points, ivory and ebony checkers,
// rolling dice. Each player sees their own home at the bottom right. Drag a checker (or
// tap it, then tap where it goes); the legal targets glow. Every move slides, hits fly
// to the bar, the dice roll. The server rolls and checks every step.

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'game_kit.dart';
import 'game_screen.dart';
import '../l10n/l10n.dart';

const _pointRed = Color(0xFF8E2A22);
const _pointRedDeep = Color(0xFF6B1D17);
const _pointCream = Color(0xFFC9A46A);
const _pointCreamDeep = Color(0xFFA9844C);
const _inlay = Color(0xFFD9C39C); // the light wood the points are inlaid in

/// Where things are on a board of a given size (seat 0's view; seat 1 is mirrored by
/// numbering).
class _Geo {
  _Geo(this.size) {
    final w = size.width, h = size.height;
    frame = w * 0.032;
    tray = w * 0.075;
    bar = w * 0.058;
    field = (w - frame * 2 - tray - bar - frame * 0.6) / 2;
    pw = field / 6;
    inner = h - frame * 2;
    ph = inner * 0.415;
    d = math.min(pw * 0.9, inner / 10.6);
  }
  final Size size;
  late final double frame, tray, bar, field, pw, inner, ph, d;

  double slotX(int slot) {
    final col = slot % 12;
    return frame + col * pw + (col >= 6 ? bar : 0) + pw / 2;
  }

  bool slotTop(int slot) => slot < 12;

  /// Centre of the k-th checker on a slot holding `count`.
  Offset checker(int slot, int k, int count) {
    final step = count <= 5 ? d : math.min(d, (ph - d) / (count - 1));
    final x = slotX(slot);
    final y = slotTop(slot) ? frame + d / 2 + k * step : size.height - frame - d / 2 - k * step;
    return Offset(x, y);
  }

  double get barX => frame + field * 1 + bar / 2;
  double get trayX => frame + field * 2 + bar + frame * 0.6 + tray / 2;

  /// The k-th checker on the bar; `mine` ones sit in the lower half.
  Offset barChecker(bool lower, int k) => Offset(barX, size.height / 2 + (lower ? 1 : -1) * (d * 0.75 + k * d * 0.86));

  Rect slotRect(int slot) {
    final x = slotX(slot) - pw / 2;
    return slotTop(slot) ? Rect.fromLTWH(x, frame, pw, inner / 2) : Rect.fromLTWH(x, size.height / 2, pw, inner / 2);
  }

  Rect trayRect(bool lower) => Rect.fromLTWH(trayX - tray / 2, lower ? size.height / 2 + 4 : frame, tray, inner / 2 - 4);
}

// ------------------------------------------------------------------ rules (for staging)

/// The server's tavla rules (crates/magnupd/src/games/tavla.rs), so a turn can be played
/// out on this device before it is confirmed. pts[0..23] are points 1..24, positive for
/// seat 0. Seat 0's bar is 25 and its borne-off 0; seat 1's bar is 0 and borne-off 25.
class TavlaPos {
  TavlaPos(List<int> pts, List<int> bar, List<int> off, this.dice)
      : pts = [0, ...pts, 0],
        bar = [...bar],
        off = [...off];
  TavlaPos._(this.pts, this.bar, this.off, this.dice);
  final List<int> pts; // index 1..24
  final List<int> bar, off;
  final List<int> dice;

  TavlaPos copy() => TavlaPos._([...pts], [...bar], [...off], [...dice]);
  List<int> get points => pts.sublist(1, 25);

  int mine(int s, int p) => s == 0 ? math.max(0, pts[p]) : math.max(0, -pts[p]);
  int theirs(int s, int p) => mine(1 - s, p);
  bool allHome(int s) => bar[s] == 0 && [for (var p = 1; p <= 24; p++) p].where((p) => s == 0 ? p > 6 : p < 19).every((p) => mine(s, p) == 0);

  /// Steps (from, to, die) for one die.
  List<(int, int, int)> steps(int s, int d) {
    final out = <(int, int, int)>[];
    bool open(int p) => theirs(s, p) <= 1;
    if (bar[s] > 0) {
      final to = s == 0 ? 25 - d : d;
      if (open(to)) out.add((s == 0 ? 25 : 0, to, d));
      return out;
    }
    final home = allHome(s);
    for (var p = 1; p <= 24; p++) {
      if (mine(s, p) == 0) continue;
      final t = s == 0 ? p - d : p + d;
      if (t >= 1 && t <= 24) {
        if (open(t)) out.add((p, t, d));
      } else if (home) {
        final exact = t == 0 || t == 25;
        var farthest = true;
        if (s == 0) {
          for (var q = p + 1; q <= 6; q++) {
            if (mine(s, q) > 0) farthest = false;
          }
        } else {
          for (var q = 19; q < p; q++) {
            if (mine(s, q) > 0) farthest = false;
          }
        }
        if (exact || farthest) out.add((p, s == 0 ? 0 : 25, d));
      }
    }
    return out;
  }

  /// Plays a step (the die is taken from [dice]).
  void apply(int s, (int, int, int) st) {
    final (from, to, d) = st;
    final one = s == 0 ? 1 : -1;
    if (from == 25 || from == 0) {
      bar[s]--;
    } else {
      pts[from] -= one;
    }
    final i = dice.indexOf(d);
    if (i >= 0) dice.removeAt(i);
    if (to == 0 || to == 25) {
      off[s]++;
      return;
    }
    if (theirs(s, to) == 1) {
      pts[to] = 0;
      bar[1 - s]++;
    }
    pts[to] += one;
  }

  int best(int s, List<int> ds) {
    if (ds.isEmpty) return 0;
    var best = 0;
    final tried = <int>{};
    for (var i = 0; i < ds.length; i++) {
      if (!tried.add(ds[i])) continue;
      final rest = [...ds]..removeAt(i);
      for (final st in steps(s, ds[i])) {
        final b = copy()..apply(s, st);
        best = math.max(best, 1 + b.best(s, rest));
        if (best == ds.length) return best;
      }
    }
    return best;
  }

  /// Legal next steps: as many dice as possible, the higher one when only one can be used.
  List<(int, int, int)> legal(int s) {
    if (dice.isEmpty || off[s] == 15) return const [];
    final b0 = best(s, dice);
    if (b0 == 0) return const [];
    final out = <(int, int, int)>[];
    final seen = <int>{};
    for (var i = 0; i < dice.length; i++) {
      if (!seen.add(dice[i])) continue;
      final rest = [...dice]..removeAt(i);
      for (final st in steps(s, dice[i])) {
        final b = copy()..apply(s, st);
        if (1 + b.best(s, rest) == b0) out.add(st);
      }
    }
    if (b0 == 1 && dice.length == 2 && dice[0] != dice[1]) {
      final hi = math.max(dice[0], dice[1]);
      if (out.any((st) => st.$3 == hi)) out.retainWhere((st) => st.$3 == hi);
    }
    return out;
  }

  /// Plays from → to as the server would (the smallest die that gets there).
  bool play(int s, int from, int to) {
    final c = legal(s).where((st) => st.$1 == from && st.$2 == to).toList()..sort((a, b) => a.$3.compareTo(b.$3));
    if (c.isEmpty) return false;
    apply(s, c.first);
    return true;
  }
}

/// A tavla value from the server, bounded to what a real game can hold (15 checkers a
/// side, four dice of 1..6) before it drives loops and the move search: `points` is
/// exactly 24 entries, `bar`/`off` exactly two, `dice` at most four. Anything else would
/// let a server freeze the app.
List<int> tavlaInts(Object? raw, String key, int n) {
  final xs = [if (raw is List) for (final x in raw) x is num ? x.toInt() : 0];
  switch (key) {
    case 'points':
      return [for (var i = 0; i < 24; i++) (xs.elementAtOrNull(i) ?? 0).clamp(-15, 15)];
    case 'bar':
    case 'off':
      return [for (var i = 0; i < 2; i++) (xs.elementAtOrNull(i) ?? 0).clamp(0, 15)];
    case 'dice':
      return [for (final d in xs.take(4)) d.clamp(1, 6)];
  }
  return xs.length > n && n > 0 ? xs.sublist(0, n) : xs;
}

class TavlaBoard extends StatefulWidget {
  const TavlaBoard({super.key, required this.t, required this.move});
  final Map<String, dynamic> t;
  final MoveFn move;

  @override
  State<TavlaBoard> createState() => _TavlaBoardState();
}

/// A checker on its way somewhere (animation overlay).
class _Flight {
  _Flight(this.from, this.to, this.white, this.started);
  final Offset from, to;
  final bool white;
  final DateTime started;
}

class _TavlaBoardState extends State<TavlaBoard> with TickerProviderStateMixin {
  int? _from;
  Offset? _drag; // the dragged checker's centre
  int? _dragFrom;
  List<int>? _prevPts;
  List<int>? _prevBar, _prevOff;
  String? _prevRoll;
  bool _seen = false;
  final List<_Flight> _flights = [];
  late final AnimationController _anim = AnimationController(vsync: this, duration: const Duration(milliseconds: 1));
  late final AnimationController _roll = AnimationController(vsync: this, duration: GameMotion.dice);
  int _rollSeed = 0;
  bool _skipNextAnim = false;

  // Staging (karar 0047): on a server that takes whole turns, my steps are played here and
  // sent together with "Onayla"; "Geri al" takes the last one back.
  final List<(int, int)> _staged = [];
  String? _stageBase;
  bool _confirming = false;

  bool get _canStage => _g['turn_moves'] == true && widget.t['replay'] != true;
  String get _serverSig => '${_g['points']}|${_g['bar']}|${_g['off']}|${_g['rolled']}|${_g['turn']}|${_g['dice']}|${widget.t['status']}';

  @override
  void didUpdateWidget(TavlaBoard old) {
    super.didUpdateWidget(old);
    if (_staged.isNotEmpty && _stageBase != _serverSig) {
      _staged.clear();
      _stageBase = null;
    }
  }

  /// The position on the board: the server's, with my staged steps played on it.
  _View _view() {
    final pts = _ints('points', 24), bar = _ints('bar', 2), off = _ints('off', 2), dice = _ints('dice', 0);
    final serverLegal = (_g['legal'] as List<dynamic>? ?? const []).map((x) => (x as List).map((y) => (y as num).toInt()).toList()).toList();
    final you = _you;
    if (_staged.isEmpty || you == null) return _View(pts, bar, off, dice, serverLegal, false);
    final pos = TavlaPos(pts, bar, off, dice);
    for (final (f, t) in _staged) {
      if (!pos.play(you, f, t)) break;
    }
    final legal = [for (final st in pos.legal(you)) [st.$1, st.$2]];
    return _View(pos.points, pos.bar, pos.off, pos.dice, legal, legal.isEmpty);
  }

  @override
  void dispose() {
    _anim.dispose();
    _roll.dispose();
    super.dispose();
  }

  Map<String, dynamic> get _g => (widget.t['game'] as Map?)?.cast<String, dynamic>() ?? const {};
  int? get _you => (widget.t['you'] as num?)?.toInt();
  bool get _flip => _you == 1;

  List<int> _ints(String k, int n) => tavlaInts(_g[k], k, n);

  /// Display slot → point number (1..24).
  int _pointAt(int slot) {
    final p = slot < 12 ? 13 + slot : 12 - (slot - 12);
    return _flip ? 25 - p : p;
  }

  int _slotOf(int point) {
    for (var s = 0; s < 24; s++) {
      if (_pointAt(s) == point) return s;
    }
    return 0;
  }

  /// Where a point's top checker is (for animations), or the bar / tray.
  Offset _posOf(_Geo geo, int point, bool white, List<int> pts, List<int> bar, List<int> off, {int delta = 0}) {
    final side = white ? 0 : 1;
    final mineLower = (side == 0) != _flip;
    if ((white && point == 25) || (!white && point == 0)) {
      return geo.barChecker(mineLower, math.max(0, bar[side] - 1 + delta));
    }
    if ((white && point == 0) || (!white && point == 25)) {
      final r = geo.trayRect(mineLower);
      return Offset(r.center.dx, mineLower ? r.bottom - 10 : r.top + 10);
    }
    final slot = _slotOf(point);
    final n = pts[point - 1].abs();
    return geo.checker(slot, math.max(0, n - 1 + delta), math.max(1, n + delta));
  }

  /// New state: find what moved and fly it; roll the dice when they changed.
  void _diff(_Geo geo, List<int> pts, List<int> bar, List<int> off) {
    final rolled = _g['rolled']?.toString();
    if (_seen && rolled != null && rolled != _prevRoll) {
      _rollSeed++;
      _roll.forward(from: 0);
      GameSounds.instance.play('dice');
    }
    _prevRoll = rolled;
    _seen = true;
    final prev = _prevPts;
    if (prev != null && !_skipNextAnim) {
      // Per colour: where checkers left (sources) and arrived (targets).
      for (final white in [true, false]) {
        final side = white ? 0 : 1;
        int cnt(List<int> p, int i) => white ? math.max(0, p[i]) : math.max(0, -p[i]);
        final from = <int>[], to = <int>[];
        for (var i = 0; i < 24; i++) {
          final d = cnt(pts, i) - cnt(prev, i);
          for (var k = 0; k < d.abs(); k++) {
            (d > 0 ? to : from).add(i + 1);
          }
        }
        final barD = bar[side] - (_prevBar?[side] ?? 0);
        final offD = off[side] - (_prevOff?[side] ?? 0);
        final barPoint = white ? 25 : 0, offPoint = white ? 0 : 25;
        for (var k = 0; k < barD.abs(); k++) {
          (barD > 0 ? to : from).add(barPoint);
        }
        for (var k = 0; k < offD; k++) {
          to.add(offPoint);
        }
        // Pair them nearest first.
        final n = math.min(from.length, to.length);
        for (var k = 0; k < n; k++) {
          final a = _posOf(geo, from[k], white, prev, _prevBar ?? bar, _prevOff ?? off);
          final b = _posOf(geo, to[k], white, pts, bar, off);
          _flights.add(_Flight(a, b, white, DateTime.now().add(Duration(milliseconds: k * 120))));
        }
        if (n > 0) GameSounds.instance.play('place');
      }
      if (_flights.isNotEmpty) {
        _anim.duration = GameMotion.of(context, GameMotion.slide) + Duration(milliseconds: _flights.length * 120);
        _anim.forward(from: 0).whenComplete(() {
          if (mounted) setState(_flights.clear);
        });
      }
    } else if (_skipNextAnim && prev != null) {
      GameSounds.instance.play('place');
    }
    _skipNextAnim = false;
    _prevPts = pts;
    _prevBar = bar;
    _prevOff = off;
  }

  Future<void> _go(int from, int to) async {
    if (_canStage) {
      setState(() {
        _from = null;
        _drag = null;
        _dragFrom = null;
        _skipNextAnim = true;
        _stageBase ??= _serverSig;
        _staged.add((from, to));
      });
      return;
    }
    setState(() {
      _from = null;
      _drag = null;
      _dragFrom = null;
      _skipNextAnim = true;
    });
    final err = await widget.move({'from': from, 'to': to});
    if (err != null && mounted) {
      _skipNextAnim = false;
      showBoardNotice(context, err);
    }
  }

  void _undo() {
    if (_staged.isEmpty || _confirming) return;
    setState(() {
      _from = null;
      _staged.removeLast();
      if (_staged.isEmpty) _stageBase = null;
    });
  }

  Future<void> _confirm() async {
    if (_staged.isEmpty || _confirming) return;
    setState(() => _confirming = true);
    final err = await widget.move({
      'steps': [for (final (f, t) in _staged) [f, t]],
    });
    if (!mounted) return;
    setState(() => _confirming = false);
    if (err != null) {
      showBoardNotice(context, err);
      setState(() {
        _staged.clear();
        _stageBase = null;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = widget.t;
    final g = _g;
    final v = _view();
    final pts = v.pts;
    final bar = v.bar;
    final off = v.off;
    final dice = v.dice;
    final rolled = (g['rolled'] as List<dynamic>?)?.map((x) => (x as num).toInt()).toList();
    final legal = v.legal;
    final turn = (g['turn'] as num?)?.toInt();
    final needRoll = g['need_roll'] == true;
    final my = _you != null && turn == _you && t['status'] == 'playing';
    final note = g['note'] as String?;
    final myBar = _you == 1 ? 0 : 25;
    final myOff = _you == 1 ? 25 : 0;
    final sources = {for (final l in legal) l[0]};
    final targets = {for (final l in legal) if (l[0] == (_dragFrom ?? _from)) l[1]};
    final lastMoves = _staged.isNotEmpty ? [for (final (f, to) in _staged) [f, to]] : (g['last'] as List<dynamic>? ?? const []).map((x) => (x as List).map((y) => (y as num).toInt()).toList()).toList();
    final lastTo = {for (final m in lastMoves) m[1]};
    final lastFrom = {for (final m in lastMoves) m[0]};

    return BoardBox(
      aspect: 1.46,
      max: 1100,
      child: LayoutBuilder(builder: (context, c) {
        final geo = _Geo(Size(c.maxWidth, c.maxHeight));
        // Diff once per new state.
        final sig = '$pts$bar$off${g['rolled']}';
        if (sig != _lastSig) {
          _lastSig = sig;
          WidgetsBinding.instance.addPostFrameCallback((_) {
            if (mounted) setState(() => _diff(geo, pts, bar, off));
          });
        }

        int? hitPoint(Offset p) {
          for (var s = 0; s < 24; s++) {
            if (geo.slotRect(s).inflate(2).contains(p)) return _pointAt(s);
          }
          if (geo.trayRect(true).inflate(6).contains(p)) return myOff;
          return null;
        }

        final children = <Widget>[
          Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: _BoardPainter(geo: geo, flip: _flip)))),
        ];

        // Target glows on points.
        for (var s = 0; s < 24; s++) {
          final p = _pointAt(s);
          final r = geo.slotRect(s);
          final isTarget = targets.contains(p);
          final wasMoved = lastTo.contains(p) || lastFrom.contains(p);
          children.add(Positioned.fromRect(
            rect: r,
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: !my || needRoll
                  ? null
                  : () {
                      if (_from != null && targets.contains(p)) {
                        _go(_from!, p);
                      } else {
                        setState(() => _from = sources.contains(p) ? p : null);
                      }
                    },
              child: CustomPaint(painter: _PointGlow(top: geo.slotTop(s), target: isTarget, recent: wasMoved && !isTarget, d: geo.d)),
            ),
          ));
        }

        // Checkers on points.
        final flyingTo = <String, int>{};
        for (final f in _flights) {
          final k = '${f.to.dx.round()}:${f.to.dy.round()}';
          flyingTo[k] = (flyingTo[k] ?? 0) + 1;
        }
        for (var s = 0; s < 24; s++) {
          final p = _pointAt(s);
          final n = pts[p - 1];
          final count = n.abs();
          final white = n > 0;
          for (var k = 0; k < count; k++) {
            final pos = geo.checker(s, k, count);
            final top = k == count - 1;
            final hiddenForFlight = flyingTo.containsKey('${pos.dx.round()}:${pos.dy.round()}') && _anim.isAnimating;
            if (hiddenForFlight) continue;
            final draggable = top && my && !needRoll && sources.contains(p) && (white == (_you == 0));
            final dragging = _dragFrom == p && top && _drag != null;
            children.add(_checkerAt(
              geo,
              dragging ? _drag! : pos,
              white,
              selected: top && _from == p,
              lift: dragging,
              label: top && count > 5 ? '$count' : null,
              hint: draggable && _from == null && _dragFrom == null,
              onTap: draggable ? () => setState(() => _from = _from == p ? null : p) : null,
              onDrag: draggable
                  ? (d) => setState(() {
                        _dragFrom = p;
                        _from = null;
                        _drag = (_drag ?? pos) + d;
                      })
                  : null,
              onDragEnd: draggable
                  ? () {
                      final at = _drag;
                      final target = at == null ? null : hitPoint(at);
                      final ok = target != null && legal.any((l) => l[0] == p && l[1] == target);
                      if (ok) {
                        _go(p, target);
                      } else {
                        setState(() {
                          _drag = null;
                          _dragFrom = null;
                        });
                      }
                    }
                  : null,
            ));
          }
        }

        // The bar.
        for (final side in [0, 1]) {
          final lower = (side == 0) != _flip;
          final n = bar[side];
          final barPoint = side == 0 ? 25 : 0;
          for (var k = 0; k < math.min(n, 4); k++) {
            final pos = geo.barChecker(lower, k);
            final top = k == math.min(n, 4) - 1;
            final draggable = top && my && !needRoll && sources.contains(barPoint) && barPoint == myBar;
            final dragging = _dragFrom == barPoint && top && _drag != null;
            children.add(_checkerAt(
              geo,
              dragging ? _drag! : pos,
              side == 0,
              selected: top && _from == barPoint,
              lift: dragging,
              label: top && n > 1 ? '$n' : null,
              hint: draggable && _from == null,
              onTap: draggable ? () => setState(() => _from = _from == barPoint ? null : barPoint) : null,
              onDrag: draggable
                  ? (d) => setState(() {
                        _dragFrom = barPoint;
                        _from = null;
                        _drag = (_drag ?? pos) + d;
                      })
                  : null,
              onDragEnd: draggable
                  ? () {
                      final target = _drag == null ? null : hitPoint(_drag!);
                      if (target != null && legal.any((l) => l[0] == barPoint && l[1] == target)) {
                        _go(barPoint, target);
                      } else {
                        setState(() {
                          _drag = null;
                          _dragFrom = null;
                        });
                      }
                    }
                  : null,
            ));
          }
        }

        // Borne-off trays: checkers on their edge, mine below.
        for (final side in [0, 1]) {
          final lower = (side == 0) != _flip;
          final r = geo.trayRect(lower);
          final isTarget = targets.contains(side == 0 ? 0 : 25) && (side == 0 ? 0 : 25) == myOff;
          children.add(Positioned.fromRect(
            rect: r,
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: isTarget && _from != null ? () => _go(_from!, myOff) : null,
              child: CustomPaint(painter: _TrayPainter(count: off[side], white: side == 0, lower: lower, target: isTarget, d: geo.d)),
            ),
          ));
        }

        // Dice in the mover's half (right field), rolling when new.
        if (rolled != null && t['status'] == 'playing') {
          final moverLower = turn == null ? true : ((turn == 0) != _flip);
          final cx = geo.frame + geo.field * 1.5 + geo.bar;
          final cy = geo.size.height / 2;
          final size = geo.d * 1.08;
          final double_ = rolled.length == 2 && rolled[0] == rolled[1];
          for (var i = 0; i < 2; i++) {
            final face = rolled[i];
            // Spent: for a double, the first die once two are gone and the second once all
            // four; otherwise when its number is no longer among the dice left.
            final used = double_ ? (i == 0 ? dice.length <= 2 : dice.isEmpty) : !dice.contains(face) || (rolled[0] != rolled[1] && i == 1 && dice.where((x) => x == face).isEmpty);
            children.add(AnimatedBuilder(
              animation: _roll,
              builder: (_, __) {
                final v = Curves.easeOutCubic.transform(_roll.value);
                final rolling = _roll.isAnimating;
                final rnd = math.Random(_rollSeed * 31 + i);
                final shownFace = rolling && v < 0.85 ? 1 + ((v * 14 + i * 3 + rnd.nextInt(6)).floor() % 6) : face;
                final startX = cx + (moverLower ? 1 : -1) * geo.field * 0.45;
                final x = rolling ? startX + (cx + (i == 0 ? -size * 0.7 : size * 0.7) - startX) * v : cx + (i == 0 ? -size * 0.7 : size * 0.7);
                final hop = rolling ? math.sin(v * math.pi * 3) * (1 - v) * size * 0.6 : 0.0;
                final angle = rolling ? (1 - v) * (i == 0 ? 4.0 : -5.0) : (i == 0 ? -0.08 : 0.1);
                return Positioned(
                  left: x - size / 2,
                  top: cy - size / 2 - hop.abs() + (moverLower ? geo.d * 0.0 : 0),
                  width: size,
                  height: size,
                  child: Transform.rotate(angle: angle, child: _Die(face: shownFace, used: !rolling && used)),
                );
              },
            ));
          }
          if (double_ && dice.isNotEmpty && !_roll.isAnimating) {
            children.add(Positioned(
              left: cx + size * 1.4,
              top: cy - 10,
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
                decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.55), borderRadius: BorderRadius.circular(9)),
                child: Text('×${dice.length}', style: const TextStyle(color: GameMat.cream, fontWeight: FontWeight.w800, fontSize: 12)),
              ),
            ));
          }
        }

        // Roll button for me.
        if (my && needRoll) {
          final cx = geo.frame + geo.field * 1.5 + geo.bar;
          children.add(Positioned(
            left: cx - 80,
            width: 160,
            top: geo.size.height / 2 - 26,
            height: 52,
            child: GoldPulse(
              min: 0.8,
              child: FilledButton.icon(
                onPressed: () async {
                  final err = await widget.move({'roll': true});
                  if (err != null && context.mounted) showBoardNotice(context, err);
                },
                style: FilledButton.styleFrom(
                  backgroundColor: GameMat.gold,
                  foregroundColor: const Color(0xFF2A1D14),
                  elevation: 8,
                  shadowColor: Colors.black,
                  shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(26)),
                ),
                icon: const Icon(Icons.casino_rounded),
                label: Text(l10n.tavlaRoll, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 16)),
              ),
            ),
          ));
        }

        // My staged turn: take back, confirm.
        if (my && !needRoll && _staged.isNotEmpty) {
          final cx = geo.frame + geo.field * 0.5;
          final bh = (geo.inner - 2 * geo.ph - 8).clamp(40.0, 46.0);
          final compact = geo.field < 190;
          children.add(Positioned(
            left: cx - geo.field / 2 + 4,
            width: geo.field - 8,
            top: geo.size.height / 2 - bh / 2,
            height: bh,
            child: _StageBar(
              done: v.done,
              busy: _confirming,
              compact: compact,
              height: bh,
              onUndo: _undo,
              onConfirm: _confirm,
            ),
          ));
        }

        // Flights on top.
        if (_flights.isNotEmpty) {
          children.add(AnimatedBuilder(
            animation: _anim,
            builder: (_, __) {
              final now = DateTime.now();
              return Stack(children: [
                for (final f in _flights)
                  Builder(builder: (_) {
                    final ms = now.difference(f.started).inMilliseconds;
                    final p = (ms / GameMotion.of(context, GameMotion.slide).inMilliseconds).clamp(0.0, 1.0);
                    final e = GameMotion.curve.transform(p);
                    final pos = Offset.lerp(f.from, f.to, e)!;
                    final arc = math.sin(p * math.pi) * geo.d * 0.5;
                    return _checkerAt(geo, pos - Offset(0, arc), f.white, lift: p > 0 && p < 1);
                  }),
              ]);
            },
          ));
        }

        if (note != null && note.isNotEmpty) {
          children.add(Positioned(
            left: 0,
            right: 0,
            top: geo.size.height / 2 + geo.d * 0.9,
            child: Center(
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 5),
                decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.6), borderRadius: BorderRadius.circular(14)),
                child: Text(note, style: const TextStyle(color: GameMat.cream, fontWeight: FontWeight.w600, fontSize: 12.5)),
              ),
            ),
          ));
        }

        return Container(
          decoration: BoxDecoration(borderRadius: BorderRadius.circular(geo.frame * 0.8), boxShadow: tableShadow),
          child: Stack(clipBehavior: Clip.none, children: children),
        );
      }),
    );
  }

  String? _lastSig;

  Widget _checkerAt(
    _Geo geo,
    Offset c,
    bool white, {
    bool selected = false,
    bool lift = false,
    bool hint = false,
    String? label,
    VoidCallback? onTap,
    void Function(Offset delta)? onDrag,
    VoidCallback? onDragEnd,
  }) {
    final d = geo.d * (lift ? 1.08 : 1);
    // A checker that cannot be picked up lets taps through to its point (tapping anywhere
    // on a point selects its top checker).
    return Positioned(
      left: c.dx - d / 2,
      top: c.dy - d / 2,
      width: d,
      height: d,
      child: IgnorePointer(
        ignoring: onTap == null && onDrag == null,
        child: GestureDetector(
        onTap: onTap,
        onPanUpdate: onDrag == null ? null : (e) => onDrag(e.delta),
        onPanEnd: onDragEnd == null ? null : (_) => onDragEnd(),
        child: Semantics(
          label: white ? l10n.tavlaWhiteChecker : l10n.tavlaBlackChecker,
          button: onTap != null,
          child: _Checker(white: white, selected: selected, lift: lift, hint: hint, label: label),
        ),
      ),
      ),
    );
  }
}

// ------------------------------------------------------------------ painting

class _BoardPainter extends CustomPainter {
  _BoardPainter({required this.geo, required this.flip});
  final _Geo geo;
  final bool flip;

  @override
  void paint(Canvas canvas, Size size) {
    final r = RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(geo.frame * 0.8));
    // Walnut case.
    WoodPainter(radius: geo.frame * 0.8, seed: 11).paint(canvas, size);
    // The two playing fields: light inlay wood.
    for (final left in [geo.frame, geo.frame + geo.field + geo.bar]) {
      final f = Rect.fromLTWH(left, geo.frame, geo.field, geo.inner);
      canvas.drawRect(f, Paint()..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFFE2CDA6), _inlay, Color(0xFFCBB38A)]).createShader(f));
      // Fine grain on the inlay.
      final rnd = math.Random(left.round());
      for (var i = 0; i < 60; i++) {
        final x = f.left + rnd.nextDouble() * f.width;
        canvas.drawLine(Offset(x, f.top), Offset(x + rnd.nextDouble() * 6 - 3, f.bottom), Paint()
          ..color = const Color(0xFFB89B6E).withValues(alpha: 0.12)
          ..strokeWidth = 0.7);
      }
      // Inner shadow where the field sinks into the case.
      canvas.drawRect(
        f,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 4
          ..color = Colors.black.withValues(alpha: 0.35)
          ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 3),
      );
    }
    // Points.
    for (var slot = 0; slot < 24; slot++) {
      final top = slot < 12;
      final x = geo.slotX(slot);
      final w = geo.pw * 0.94;
      final red = slot % 2 == 0;
      final base = top ? geo.frame : size.height - geo.frame;
      final tip = top ? geo.frame + geo.ph : size.height - geo.frame - geo.ph;
      final path = Path()
        ..moveTo(x - w / 2, base)
        ..lineTo(x + w / 2, base)
        ..lineTo(x, tip)
        ..close();
      canvas.drawPath(
        path,
        Paint()
          ..shader = LinearGradient(
            begin: top ? Alignment.topCenter : Alignment.bottomCenter,
            end: top ? Alignment.bottomCenter : Alignment.topCenter,
            colors: red ? [_pointRed, _pointRedDeep] : [_pointCream, _pointCreamDeep],
          ).createShader(path.getBounds()),
      );
      canvas.drawPath(path, Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.8
        ..color = Colors.black.withValues(alpha: 0.25));
      // A thin inlaid line down the middle, like a real board.
      canvas.drawLine(Offset(x, base + (top ? 6 : -6)), Offset(x, tip + (top ? -geo.ph * 0.25 : geo.ph * 0.25)), Paint()
        ..color = (red ? Colors.white : _pointRed).withValues(alpha: 0.08)
        ..strokeWidth = 1);
    }
    // The bar: darker walnut with brass hinges.
    final barRect = Rect.fromLTWH(geo.frame + geo.field, 0, geo.bar, size.height);
    canvas.save();
    canvas.translate(barRect.left, 0);
    WoodPainter(radius: 2, seed: 23, base: GameMat.woodDark, vertical: true).paint(canvas, barRect.size);
    canvas.restore();
    for (final y in [size.height * 0.22, size.height * 0.78]) {
      final h = Rect.fromCenter(center: Offset(barRect.center.dx, y), width: geo.bar * 0.42, height: geo.bar * 0.9);
      canvas.drawRRect(
        RRect.fromRectAndRadius(h, const Radius.circular(3)),
        Paint()..shader = const LinearGradient(colors: [Color(0xFF8C6A2F), Color(0xFFE0B860), Color(0xFF8C6A2F)]).createShader(h),
      );
      canvas.drawLine(Offset(h.left, h.center.dy), Offset(h.right, h.center.dy), Paint()
        ..color = Colors.black.withValues(alpha: 0.35)
        ..strokeWidth = 1);
    }
    // The tray groove on the right.
    final tray = Rect.fromLTWH(geo.trayX - geo.tray / 2, geo.frame, geo.tray, geo.inner);
    canvas.drawRRect(RRect.fromRectAndRadius(tray, const Radius.circular(6)), Paint()..color = GameMat.woodEdge.withValues(alpha: 0.9));
    canvas.drawRRect(
      RRect.fromRectAndRadius(tray, const Radius.circular(6)),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 3
        ..color = Colors.black.withValues(alpha: 0.5)
        ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 2),
    );
    canvas.drawLine(Offset(tray.left + 6, size.height / 2), Offset(tray.right - 6, size.height / 2), Paint()
      ..color = GameMat.woodLight.withValues(alpha: 0.5)
      ..strokeWidth = 1.5);
    // Point numbers on the case, from the viewer's side.
    final tp = TextPainter(textDirection: TextDirection.ltr);
    for (var slot = 0; slot < 24; slot++) {
      final top = slot < 12;
      final p0 = slot < 12 ? 13 + slot : 12 - (slot - 12);
      final p = flip ? 25 - p0 : p0;
      tp.text = TextSpan(text: '$p', style: TextStyle(color: GameMat.cream.withValues(alpha: 0.72), fontSize: geo.frame * 0.58, fontWeight: FontWeight.w600));
      tp.layout();
      tp.paint(canvas, Offset(geo.slotX(slot) - tp.width / 2, top ? (geo.frame - tp.height) / 2 : size.height - geo.frame + (geo.frame - tp.height) / 2));
    }
    // Outer edge highlight.
    canvas.drawRRect(r.deflate(0.5), Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1
      ..color = Colors.white.withValues(alpha: 0.12));
  }

  @override
  bool shouldRepaint(_BoardPainter o) => o.geo.size != geo.size || o.flip != flip;
}

class _PointGlow extends CustomPainter {
  _PointGlow({required this.top, required this.target, required this.recent, required this.d});
  final bool top, target, recent;
  final double d;

  @override
  void paint(Canvas canvas, Size size) {
    if (!target && !recent) return;
    final w = size.width * 0.94;
    final x = size.width / 2;
    final h = size.height * 0.83;
    final path = Path();
    if (top) {
      path
        ..moveTo(x - w / 2, 0)
        ..lineTo(x + w / 2, 0)
        ..lineTo(x, h);
    } else {
      path
        ..moveTo(x - w / 2, size.height)
        ..lineTo(x + w / 2, size.height)
        ..lineTo(x, size.height - h);
    }
    path.close();
    if (target) {
      // One look for every legal target, whatever the point's colour underneath.
      canvas.drawPath(path, Paint()..color = const Color(0xFFFFF3CF).withValues(alpha: 0.55));
      canvas.drawPath(path, Paint()..color = GameMat.gold.withValues(alpha: 0.45));
      canvas.drawPath(path, Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2
        ..color = GameMat.gold);
      // A marker where the checker would land.
      final cy = top ? d * 0.55 : size.height - d * 0.55;
      canvas.drawCircle(Offset(x, cy), d * 0.2, Paint()..color = GameMat.gold);
    } else {
      canvas.drawPath(path, Paint()..color = GameMat.gold.withValues(alpha: 0.14));
    }
  }

  @override
  bool shouldRepaint(_PointGlow o) => o.target != target || o.recent != recent || o.d != d;
}

class _TrayPainter extends CustomPainter {
  _TrayPainter({required this.count, required this.white, required this.lower, required this.target, required this.d});
  final int count;
  final bool white, lower, target;
  final double d;

  @override
  void paint(Canvas canvas, Size size) {
    if (target) {
      canvas.drawRRect(RRect.fromRectAndRadius(Offset.zero & size, const Radius.circular(6)), Paint()..color = GameMat.gold.withValues(alpha: 0.3));
      canvas.drawRRect(RRect.fromRectAndRadius((Offset.zero & size).deflate(1), const Radius.circular(6)), Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2
        ..color = GameMat.gold);
    }
    // Borne-off checkers lie on their edge.
    final h = math.max(3.0, math.min(d * 0.28, (size.height - 20) / 15));
    for (var i = 0; i < count; i++) {
      final y = lower ? size.height - 6 - (i + 1) * (h + 1) : 6 + i * (h + 1);
      final r = Rect.fromLTWH(size.width * 0.12, y, size.width * 0.76, h);
      canvas.drawRRect(
        RRect.fromRectAndRadius(r, Radius.circular(h / 2)),
        Paint()..shader = LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: white ? [GameMat.ivory, GameMat.ivoryEdge] : [const Color(0xFF4A4A4A), GameMat.ebonyDeep]).createShader(r),
      );
    }
    if (count > 0) {
      final tp = TextPainter(
        text: TextSpan(text: '$count', style: TextStyle(color: GameMat.cream, fontSize: d * 0.3, fontWeight: FontWeight.w800)),
        textDirection: TextDirection.ltr,
      )..layout();
      final y = lower ? size.height - 6 - count * (h + 1) - tp.height - 2 : 6 + count * (h + 1) + 2;
      tp.paint(canvas, Offset((size.width - tp.width) / 2, y));
    }
  }

  @override
  bool shouldRepaint(_TrayPainter o) => o.count != count || o.target != target || o.d != d;
}

class _Checker extends StatelessWidget {
  const _Checker({required this.white, this.selected = false, this.lift = false, this.hint = false, this.label});
  final bool white, selected, lift, hint;
  final String? label;

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, c) {
        final d = c.maxWidth;
        return Stack(alignment: Alignment.center, children: [
          Container(
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              boxShadow: [
                BoxShadow(color: Colors.black.withValues(alpha: lift ? 0.55 : 0.45), blurRadius: lift ? 10 : 3, offset: Offset(0, lift ? 7 : 2)),
                if (selected) BoxShadow(color: GameMat.gold.withValues(alpha: 0.9), blurRadius: 10, spreadRadius: 2),
              ],
              gradient: RadialGradient(
                center: const Alignment(-0.35, -0.4),
                radius: 0.95,
                colors: white ? const [Color(0xFFFFFFFF), GameMat.ivory, GameMat.ivoryShade, Color(0xFFBFB08F)] : const [Color(0xFF6A6A6A), GameMat.ebony, Color(0xFF1D1D1D), Color(0xFF050505)],
                stops: const [0, 0.35, 0.8, 1],
              ),
              border: Border.all(color: selected ? GameMat.gold : (white ? const Color(0xFFA8997A) : Colors.black), width: selected ? 2 : 1),
            ),
          ),
          // Turned rings, like a lathe-cut checker.
          FractionallySizedBox(
            widthFactor: 0.66,
            heightFactor: 0.66,
            child: Container(
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                border: Border.all(color: white ? const Color(0x33806A45) : const Color(0x22FFFFFF), width: math.max(1, d * 0.035)),
              ),
            ),
          ),
          FractionallySizedBox(
            widthFactor: 0.36,
            heightFactor: 0.36,
            child: Container(
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                border: Border.all(color: white ? const Color(0x26806A45) : const Color(0x1AFFFFFF), width: math.max(1, d * 0.03)),
              ),
            ),
          ),
          if (hint) Positioned.fill(child: IgnorePointer(child: GoldPulse(min: 0.0, child: Container(decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: GameMat.gold.withValues(alpha: 0.8), width: 2)))))),
          if (label != null)
            Text(label!, style: TextStyle(fontWeight: FontWeight.w900, fontSize: d * 0.36, color: white ? const Color(0xFF3B2A16) : GameMat.cream)),
        ]);
      });
}

/// An ivory die with dark pips; used ones fade.
class _Die extends StatelessWidget {
  const _Die({required this.face, this.used = false});
  final int face;
  final bool used;

  static const _pips = {
    1: [(0.5, 0.5)],
    2: [(0.27, 0.27), (0.73, 0.73)],
    3: [(0.27, 0.27), (0.5, 0.5), (0.73, 0.73)],
    4: [(0.27, 0.27), (0.73, 0.27), (0.27, 0.73), (0.73, 0.73)],
    5: [(0.27, 0.27), (0.73, 0.27), (0.5, 0.5), (0.27, 0.73), (0.73, 0.73)],
    6: [(0.27, 0.25), (0.73, 0.25), (0.27, 0.5), (0.73, 0.5), (0.27, 0.75), (0.73, 0.75)],
  };

  @override
  Widget build(BuildContext context) => AnimatedOpacity(
        duration: const Duration(milliseconds: 200),
        opacity: used ? 0.38 : 1,
        child: LayoutBuilder(builder: (context, c) {
          final s = c.maxWidth;
          return Container(
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(s * 0.2),
              gradient: const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Color(0xFFFFFFFF), Color(0xFFF2EBDD), Color(0xFFD9CDB4)]),
              boxShadow: const [
                BoxShadow(color: Color(0x99000000), blurRadius: 6, offset: Offset(2, 5)),
                BoxShadow(color: Color(0xFFBFB08F), offset: Offset(1.5, 2.5)),
              ],
            ),
            child: Stack(children: [
              for (final (x, y) in _pips[face.clamp(1, 6)]!)
                Positioned(
                  left: s * x - s * 0.085,
                  top: s * y - s * 0.085,
                  width: s * 0.17,
                  height: s * 0.17,
                  child: Container(
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: face == 1 ? const Color(0xFFB3261E) : const Color(0xFF1F1A15),
                      boxShadow: const [BoxShadow(color: Color(0x55FFFFFF), offset: Offset(0.5, 0.8))],
                    ),
                  ),
                ),
            ]),
          );
        }),
      );
}

/// Small decorative board corner for the lobby card.
class TavlaPreview extends StatelessWidget {
  const TavlaPreview({super.key});

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, c) {
        final geo = _Geo(Size(c.maxWidth * 1.6, c.maxWidth * 1.6 / 1.46));
        return ClipRect(
          child: OverflowBox(
            alignment: Alignment.topRight,
            maxWidth: geo.size.width,
            maxHeight: geo.size.height,
            child: SizedBox(
              width: geo.size.width,
              height: geo.size.height,
              child: Stack(children: [
                Positioned.fill(child: CustomPaint(painter: _BoardPainter(geo: geo, flip: false))),
                for (final (slot, n, white) in [(23, 2, false), (18, 5, true), (16, 3, true), (12, 5, false), (11, 5, true), (6, 3, false), (17, 1, false)])
                  for (var k = 0; k < n; k++)
                    Positioned(
                      left: geo.checker(slot, k, n).dx - geo.d / 2,
                      top: geo.checker(slot, k, n).dy - geo.d / 2,
                      width: geo.d,
                      height: geo.d,
                      child: _Checker(white: white),
                    ),
                Positioned(left: geo.frame + geo.field * 1.5 + geo.bar - geo.d * 1.3, top: geo.size.height / 2 - geo.d / 2, width: geo.d, height: geo.d, child: const _Die(face: 6)),
                Positioned(left: geo.frame + geo.field * 1.5 + geo.bar + geo.d * 0.3, top: geo.size.height / 2 - geo.d / 2, width: geo.d, height: geo.d, child: const _Die(face: 5)),
              ]),
            ),
          ),
        );
      });
}

/// What the board shows (the server's position, maybe with my staged steps).
class _View {
  _View(this.pts, this.bar, this.off, this.dice, this.legal, this.done);
  final List<int> pts, bar, off, dice;
  final List<List<int>> legal;

  /// Every usable die is staged: the turn can be confirmed.
  final bool done;
}

/// "Geri al" and "Onayla" in the empty middle of the left field.
class _StageBar extends StatelessWidget {
  const _StageBar({required this.done, required this.busy, required this.compact, required this.height, required this.onUndo, required this.onConfirm});
  final bool done, busy, compact;
  final double height;
  final VoidCallback onUndo, onConfirm;

  @override
  Widget build(BuildContext context) {
    final r = BorderRadius.circular(height / 2);
    final fs = compact ? 12.0 : 14.5;
    final undo = Tooltip(
      message: l10n.tavlaUndoStep,
      child: OutlinedButton.icon(
        onPressed: busy ? null : onUndo,
        style: OutlinedButton.styleFrom(
          foregroundColor: GameMat.cream,
          backgroundColor: Colors.black.withValues(alpha: 0.55),
          side: BorderSide(color: GameMat.cream.withValues(alpha: 0.5)),
          minimumSize: Size(0, height),
          padding: EdgeInsets.symmetric(horizontal: compact ? 4 : 14),
          shape: RoundedRectangleBorder(borderRadius: r),
        ),
        icon: compact ? const SizedBox.shrink() : const Icon(Icons.undo_rounded, size: 18),
        label: Text(l10n.commonUndo, maxLines: 1, softWrap: false, style: TextStyle(fontWeight: FontWeight.w700, fontSize: fs)),
      ),
    );
    final confirm = FilledButton.icon(
      onPressed: done && !busy ? onConfirm : null,
      style: FilledButton.styleFrom(
        backgroundColor: GameMat.gold,
        foregroundColor: const Color(0xFF2A1D14),
        disabledBackgroundColor: Colors.black.withValues(alpha: 0.45),
        disabledForegroundColor: GameMat.cream.withValues(alpha: 0.45),
        elevation: done ? 8 : 0,
        shadowColor: Colors.black,
        minimumSize: Size(0, height),
        padding: EdgeInsets.symmetric(horizontal: compact ? 4 : 16),
        shape: RoundedRectangleBorder(borderRadius: r),
      ),
      icon: busy
          ? SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2, color: GameMat.cream.withValues(alpha: 0.7)))
          : (compact ? const SizedBox.shrink() : const Icon(Icons.check_rounded, size: 18)),
      label: Text(l10n.commonConfirm, maxLines: 1, softWrap: false, style: TextStyle(fontWeight: FontWeight.w800, fontSize: fs)),
    );
    return Row(mainAxisAlignment: MainAxisAlignment.center, children: [
      Flexible(child: undo),
      SizedBox(width: compact ? 6 : 10),
      Flexible(child: done ? GoldPulse(min: 0.85, child: confirm) : Tooltip(message: l10n.tavlaPlayAllDice, child: confirm)),
    ]);
  }
}
