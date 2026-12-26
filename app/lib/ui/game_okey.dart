// Okey table (karar 0043, 0044; docs/OYUN-TASARIM.md). A green felt table in a walnut
// frame; the others sit left, across and right with their racks face down; each
// player's discards land at their right-hand corner; the pile and the face-up indicator
// lie in the middle. My own two-tier wooden rack (ıstaka) stands in front of me: tiles go
// anywhere on it (gaps keep groups apart), by dragging or by tap-and-tap. Draws and
// discards fly; the others' moves are replayed one by one from the state difference.

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart' show DragStartBehavior;
import 'package:flutter/material.dart';

import 'game_kit.dart';
import 'game_okey_rack.dart';
import 'game_okey_tile.dart';
import 'game_screen.dart' show MoveFn;
import '../l10n/l10n.dart';

export 'game_okey_tile.dart' show OkeyTile, OkeyPreview, OkeyMiniRack, okeyTileName;

// ------------------------------------------------------------------ state snapshot

typedef _Tile = Map<String, dynamic>;

class _Snap {
  _Snap({
    required this.hand,
    required this.counts,
    required this.discards,
    required this.pile,
    required this.turn,
    required this.phase,
    required this.status,
    required this.indicator,
    required this.okey,
    required this.you,
    required this.seats,
    required this.bots,
    required this.outcome,
    this.handNo = 1,
    this.hands = 1,
    this.totals = const [],
    this.lastHand,
  });

  /// A table of several hands (karar 0050 §B): the hand now, how many, totals, the last
  /// finished hand while the table pauses.
  final int handNo, hands;
  final List<int> totals;
  final Map<String, dynamic>? lastHand;

  final List<_Tile> hand;
  final List<int> counts;
  final List<List<_Tile>> discards;
  final int pile;
  final int turn;
  final String phase, status;
  final _Tile? indicator, okey;
  final int? you;
  final List<String?> seats;
  final List<bool> bots;
  final Map? outcome;

  int get n => seats.length;
  int get me => you ?? 0;
  int get left => n == 0 ? 0 : (me + n - 1) % n;
  bool get playing => status == 'playing';
  bool get myTurn => you != null && playing && turn == you && phase != 'hand_end';
  Set<int> get handIds => {for (final t in hand) _id(t)};
  List<int> get winners => (outcome?['winners'] as List? ?? const []).map((x) => (x as num).toInt()).toList();

  static _Snap of(Map<String, dynamic> t) {
    final g = (t['game'] as Map?)?.cast<String, dynamic>() ?? const <String, dynamic>{};
    _Tile? tile(Object? x) => x is Map ? x.cast<String, dynamic>() : null;
    final seats = (t['seats'] as List<dynamic>? ?? const []).map((x) => x as String?).toList();
    final n = seats.length;
    final counts = (g['counts'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt()).toList();
    final discards = (g['discards'] as List<dynamic>? ?? const []).map((d) => [for (final x in (d as List)) (x as Map).cast<String, dynamic>()]).toList();
    while (counts.length < n) {
      counts.add(0);
    }
    while (discards.length < n) {
      discards.add([]);
    }
    return _Snap(
      hand: [for (final x in (g['hand'] as List<dynamic>? ?? const [])) (x as Map).cast<String, dynamic>()],
      counts: counts,
      discards: discards,
      pile: (g['pile'] as num?)?.toInt() ?? 0,
      turn: (g['turn'] as num?)?.toInt() ?? 0,
      phase: g['phase'] as String? ?? 'draw',
      status: t['status'] as String? ?? 'playing',
      indicator: tile(g['indicator']),
      okey: tile(g['okey']),
      you: (t['you'] as num?)?.toInt(),
      seats: seats,
      bots: (t['bots'] as List<dynamic>? ?? const []).map((x) => x == true).toList(),
      outcome: t['outcome'] as Map?,
      handNo: (g['hand_no'] as num?)?.toInt() ?? 1,
      hands: (g['hands'] as num?)?.toInt() ?? 1,
      totals: [for (final x in (g['totals'] as List? ?? const [])) (x as num).toInt()],
      lastHand: (g['last_hand'] as Map?)?.cast<String, dynamic>(),
    );
  }
}

int _id(_Tile t) => (t['id'] as num).toInt();

// ------------------------------------------------------------------ geometry

enum _Side { bottom, right, top, left }

enum _Corner { tl, tr, bl, br }

/// Every rectangle of the table, computed once per layout so drags, drops and flights all
/// use the same numbers.
class _Geo {
  _Geo(this.size) {
    final w = size.width, h = size.height;
    phone = w < 600;
    // A phone on its side: a wide, low table and a single long tier (karar 0047).
    short = h < 360 && w >= 520;
    tiers = short ? 1 : 2;
    final m = phone || short ? 4.0 : 12.0;
    padX = (w * 0.02).clamp(short ? 6.0 : 8.0, 18.0);
    if (short) {
      // Tiles as tall as a third of the height allows; as many slots as fit, at least 16.
      final byH = h * 0.27 / 1.42 / OkeyTile.ratio / 0.93;
      cols = ((w - 2 * m - 2 * padX) / byH).floor().clamp(18, 26);
    } else {
      // Upright phones get 11 roomy columns a tier (22 slots for 15 tiles).
      cols = w < 480 ? 11 : (w < 720 ? 14 : 15);
    }
    var sw = math.min((w - 2 * m - 2 * padX) / cols, 60.0);
    // The rack takes at most ~35 % of the height.
    if (!short) sw = math.min(sw, h * 0.35 / 2.63 / OkeyTile.ratio / 0.93);
    slotW = math.max(sw, 16);
    tileW = slotW * 0.93;
    tileH = tileW * OkeyTile.ratio;
    final padTop = tileH * 0.14;
    ledgeH = tileH * 0.17;
    final tierGap = tileH * 0.05;
    final rackH = tiers == 2 ? padTop + 2 * tileH + 2 * ledgeH + tierGap + tileH * 0.1 : padTop + tileH + ledgeH + tileH * 0.1;
    final rackW = slotW * cols + 2 * padX;
    rack = Rect.fromLTWH((w - rackW) / 2, h - m - rackH, rackW, rackH);
    tierTop = [rack.top + padTop, rack.top + padTop + tileH + ledgeH + tierGap];
    side = (w - rackW) / 2 >= 230;

    final tableW = math.min(w - 2 * m, 1500.0);
    table = Rect.fromLTRB((w - tableW) / 2, m, (w + tableW) / 2, rack.top + rackH * 0.45);
    rim = (math.min(w, h) * 0.02).clamp(8.0, 16.0);
    felt = table.deflate(rim);
    final barH = short ? 30.0 : (tileH * 0.95).clamp(32.0, 40.0);
    bar = side ? null : Rect.fromLTRB(felt.left + 6, rack.top - barH - 6, felt.right - 6, rack.top - 6);
    visBottom = side ? rack.top - 6 : bar!.top - 2;

    ci = phone || short ? 6 : 12;
    cornerW = short ? (tileW * 0.8).clamp(22.0, 36.0) : (tileW * (phone ? 1.4 : 0.92)).clamp(24.0, 50.0);
    cornerH = cornerW * OkeyTile.ratio;

    // The others' racks.
    final topRoom = felt.width - 2 * (2 * ci + cornerW);
    miniTw = math.min(tileW * (phone ? 0.52 : 0.42), topRoom / 16.5).clamp(6.0, 24.0);
    final ms = OkeyMiniRack.sizeFor(miniTw);
    miniTop = Rect.fromCenter(center: Offset(felt.center.dx, felt.top + ci + ms.height / 2), width: ms.width, height: ms.height);
    // Room between the corners, less the count disc above the rack.
    final sideRoom = (visBottom - 2 * ci - cornerH) - (felt.top + 2 * ci + cornerH) - (phone ? 2 * 28 : 0);
    sideTw = math.min(miniTw, sideRoom / 16.5).clamp(5.0, 24.0);
    final ss = OkeyMiniRack.sizeFor(sideTw, depth: miniTw * 1.3);
    final cy = (felt.top + visBottom) / 2;
    miniLeft = Rect.fromLTWH(felt.left + ci, cy - ss.width / 2, ss.height, ss.width);
    miniRight = Rect.fromLTWH(felt.right - ci - ss.height, cy - ss.width / 2, ss.height, ss.width);

    // The middle: pile, indicator, the okey chip, the prompt, the finish target.
    final top = miniTop.bottom + 6, bottom = visBottom;
    final cx = felt.center.dx;
    if (short) {
      // Low table: captions small, the okey chip beside the pile, the prompt below.
      capH = 22;
      chipH = 24;
      ctW = math.min(tileW * 1.05, (bottom - top - capH - 6 - 20) / OkeyTile.ratio).clamp(24.0, 48.0);
      final ctH = ctW * OkeyTile.ratio;
      final groupH = capH + ctH + 6 + 20;
      final gy = math.max(top, (top + bottom) / 2 - groupH / 2);
      final gap = math.max(ctW * 0.6, 72 - ctW);
      pile = Rect.fromLTWH(cx - gap / 2 - ctW, gy + capH, ctW, ctH);
      indicator = Rect.fromLTWH(cx + gap / 2, gy + capH, ctW, ctH);
      chip = Rect.fromLTWH(pile.left - 24 - 150, pile.center.dy - chipH / 2, 150, chipH);
      prompt = Rect.fromCenter(center: Offset(cx, pile.bottom + 6 + 10), width: math.min(felt.width - 4 * ci - 2 * miniLeft.width, 460), height: 20);
    } else {
      capH = 26;
      ctW = (tileW * (phone ? 1.25 : 1.0)).clamp(30.0, 56.0);
      final ctH = ctW * OkeyTile.ratio;
      chipH = phone ? 26 : 30;
      final groupH = 26 + ctH + 10 + chipH + 8 + 22;
      final gy = math.max(top, (top + bottom) / 2 - groupH / 2);
      final gap = math.max(ctW * 0.45, 70 - ctW);
      pile = Rect.fromLTWH(cx - gap / 2 - ctW, gy + 26, ctW, ctH);
      indicator = Rect.fromLTWH(cx + gap / 2, gy + 26, ctW, ctH);
      chip = Rect.fromCenter(center: Offset(cx, pile.bottom + 10 + chipH / 2), width: math.min(felt.width - 2 * ci, 260), height: chipH);
      prompt = Rect.fromCenter(center: Offset(cx, chip.bottom + 8 + 11), width: math.min(felt.width - 4 * ci - 2 * miniLeft.width, 460), height: 22);
    }
    final gap = indicator.left - pile.right;
    final fw = ctW * 1.55;
    finish = Rect.fromLTWH(indicator.right + gap * 1.3, pile.top - 4, fw, pile.height + 8);
    if (finish.right > miniRight.left - ci) finish = finish.shift(Offset(miniRight.left - ci - finish.right, 0));
  }

  final Size size;
  late final bool phone, side, short;
  late final int cols, tiers;
  late final double padX, slotW, tileW, tileH, ledgeH, rim, visBottom, ci, cornerW, cornerH, miniTw, sideTw, ctW, chipH, capH;
  late final Rect rack, table, felt, miniTop, miniLeft, miniRight, pile, indicator, chip, prompt;
  late Rect finish;
  late final Rect? bar;
  late final List<double> tierTop;

  Rect slot(int s) {
    final t = tierOf(s).clamp(0, tiers - 1), c = colOf(s);
    return Rect.fromLTWH(rack.left + padX + c * slotW + (slotW - tileW) / 2, tierTop[t], tileW, tileH);
  }

  /// The rack slot under a point, if the point is on (or near) the rack.
  int? slotAt(Offset p) {
    if (!rack.inflate(tileH * 0.35).contains(p)) return null;
    final c = ((p.dx - rack.left - padX) / slotW).floor().clamp(0, cols - 1);
    final t = tiers == 1 || p.dy < tierTop[1] - ledgeH * 0.5 ? 0 : 1;
    return slotOf(t, c);
  }

  Rect corner(_Corner c) => switch (c) {
        _Corner.tl => Rect.fromLTWH(felt.left + ci, felt.top + ci, cornerW, cornerH),
        _Corner.tr => Rect.fromLTWH(felt.right - ci - cornerW, felt.top + ci, cornerW, cornerH),
        _Corner.bl => Rect.fromLTWH(felt.left + ci, visBottom - ci - cornerH - 4, cornerW, cornerH),
        _Corner.br => Rect.fromLTWH(felt.right - ci - cornerW, visBottom - ci - cornerH - 4, cornerW, cornerH),
      };

  Rect mini(_Side s) => switch (s) {
        _Side.top => miniTop,
        _Side.left => miniLeft,
        _Side.right => miniRight,
        _Side.bottom => rack,
      };
}

// ------------------------------------------------------------------ events and flights

enum _Ev { draw, discard }

class _Event {
  _Event(this.kind, this.seat, {this.fromLeft = false, this.tile, this.newId, this.fromSlot, this.placed = false, this.drop});
  final _Ev kind;
  final int seat;
  final bool fromLeft;
  _Tile? tile;

  /// My drawn tile's id (it waits hidden on the rack until the flight lands).
  final int? newId;

  /// Where my discarded tile stood on the rack.
  final int? fromSlot;

  /// Already shown where it lands (dropped there by hand): no flight.
  final bool placed;
  final Future<void>? drop;
}

/// A place a flight starts or ends, resolved against the current layout.
class _Spot {
  const _Spot.pile() : kind = 0, v = 0, rect = null;
  const _Spot.corner(int seat) : kind = 1, v = seat, rect = null;
  const _Spot.mini(int seat) : kind = 2, v = seat, rect = null;
  const _Spot.slot(int slot) : kind = 3, v = slot, rect = null;
  const _Spot.tileId(int id) : kind = 4, v = id, rect = null;
  const _Spot.at(Rect r) : kind = 5, v = 0, rect = r;
  final int kind, v;
  final Rect? rect;
}

class _Flight {
  _Flight({required this.key, required this.tile, required this.from, required this.to, required this.downFrom, required this.downTo, required this.duration, this.arc = 0.18});
  final int key;
  final _Tile? tile;
  final _Spot from, to;
  final bool downFrom, downTo;
  final Duration duration;
  final double arc;
  final Completer<void> done = Completer<void>();
}

enum _Src { rack, pile, left }

class _Drag {
  _Drag(this.src, this.tile, this.grab, this.pos, this.size);
  final _Src src;
  final _Tile? tile;
  final Offset grab;
  final Size size;
  Offset pos;
  int? slot;
  bool overCorner = false, overFinish = false;
}

// ------------------------------------------------------------------ the board

class OkeyBoard extends StatefulWidget {
  const OkeyBoard({super.key, required this.t, required this.move});
  final Map<String, dynamic> t;
  final MoveFn move;

  @override
  State<OkeyBoard> createState() => _OkeyBoardState();
}

class _OkeyBoardState extends State<OkeyBoard> {
  late _Snap _s;
  Slots _pos = {};
  int _cols = 15;
  int _tiers = 2;
  int? _sel;
  bool _busy = false;
  final _boardKey = GlobalKey();
  _Geo? _geo;

  _Drag? _drag;
  int? _ghostSlot; // a drawn tile dropped on the rack, waiting for the server
  bool _ghostDown = true;
  _Tile? _ghostTile;
  int? _placedId; // a tile dropped on my discard corner, waiting for the server
  Future<void>? _placedFlight;

  // Replaying the others' moves.
  int _gen = 0;
  List<List<_Tile>>? _dispD;
  List<int>? _dispCounts;
  int? _dispPile;
  int? _actor;
  final Set<int> _hidden = {};
  final List<_Flight> _flights = [];
  int _flightSeq = 0;
  int? _fresh; // my newly drawn tile, glowing for a moment
  int _moves = 0; // moves seen at this table since it opened here
  Timer? _freshT;

  bool get _replaying => _dispD != null;

  @override
  void initState() {
    super.initState();
    _s = _Snap.of(widget.t);
    _needsArrange = true;
  }

  @override
  void didUpdateWidget(OkeyBoard old) {
    super.didUpdateWidget(old);
    final next = _Snap.of(widget.t);
    final prev = _s;
    _s = next;
    final newGame = (next.hand.isNotEmpty && prev.handIds.intersection(next.handIds).isEmpty && next.discards.every((d) => d.isEmpty)) || next.handNo != prev.handNo;
    if (newGame || prev.n != next.n) {
      _flush();
      _sel = null;
      _pos = {};
      _needsArrange = true;
      return;
    }
    _diff(prev, next);
  }

  @override
  void dispose() {
    _gen++;
    _freshT?.cancel();
    super.dispose();
  }

  /// A new hand is laid out once, as series, when the rack's width is known.
  bool _needsArrange = false;

  /// Stops any replay at once and shows the real state.
  void _flush() {
    _gen++;
    _dispD = null;
    _dispCounts = null;
    _dispPile = null;
    _actor = null;
    for (final f in _flights) {
      if (!f.done.isCompleted) f.done.complete();
    }
    _flights.clear();
    _hidden.removeWhere((id) => id != _placedId);
  }

  // ---------------------------------------------------------------- diffing

  static String _sig(_Snap s) =>
      '${s.status}|${s.turn}|${s.phase}|${s.pile}|${s.counts}|${[for (final d in s.discards) d.map(_id).join(',')]}|${s.handIds.toList()..sort()}';

  void _diff(_Snap a, _Snap b) {
    final n = b.n;
    // The same game state again (a clock tick, a chat line): nothing to replay.
    if (n == 0 || _sig(a) == _sig(b)) return;
    // A replay still running: finish it now, then compare with the real previous state.
    if (_replaying || _flights.isNotEmpty) _flush();
    final removed = List<int>.filled(n, 0);
    final added = List.generate(n, (_) => <_Tile>[]);
    for (var s = 0; s < n; s++) {
      final x = a.discards[s], y = b.discards[s];
      var p = 0;
      while (p < x.length && p < y.length && _id(x[p]) == _id(y[p])) {
        p++;
      }
      removed[s] = x.length - p;
      added[s] = y.sublist(p);
    }
    final newIds = b.handIds.difference(a.handIds).toList();
    final gone = [for (final t in a.hand) if (!b.handIds.contains(_id(t))) t];
    final events = <_Event>[];
    // Computer players move all at once, so a discard is often taken by the next player
    // before we see it: that discard "vanished" and the next draw took it.
    final discarded = <int>{};
    final vanished = <int, _Event>{};

    _Event draw(int s) {
      final l = (s + n - 1) % n;
      int? id;
      if (s == b.you && newIds.isNotEmpty) id = newIds.removeAt(0);
      final myTile = id == null ? null : b.hand.firstWhere((t) => _id(t) == id);
      var fromLeft = false;
      _Tile? tile;
      if (discarded.contains(l)) {
        final v = vanished.remove(l);
        if (v != null) {
          fromLeft = true;
          v.tile ??= myTile;
          tile = v.tile;
        }
      } else if (removed[l] > 0) {
        fromLeft = true;
        removed[l]--;
        tile = a.discards[l].elementAtOrNull(a.discards[l].length - 1 - removed[l]);
      }
      return _Event(_Ev.draw, s, fromLeft: fromLeft, tile: myTile ?? tile, newId: id, placed: id != null && _ghostSlot != null);
    }

    _Event discard(int s) {
      discarded.add(s);
      final mine = s == b.you;
      _Tile? tile;
      final visible = added[s].isNotEmpty;
      if (visible) {
        tile = added[s].removeAt(0);
        if (mine) gone.removeWhere((t) => _id(t) == _id(tile!));
      } else if (mine && gone.isNotEmpty) {
        tile = gone.removeAt(0);
      }
      final id = tile == null ? null : _id(tile);
      final placed = mine && id != null && id == _placedId;
      final e = _Event(_Ev.discard, s, tile: tile, fromSlot: mine && id != null ? _pos[id] : null, placed: placed, drop: placed ? _placedFlight : null);
      if (!visible) vanished[s] = e;
      return e;
    }

    if (a.turn != b.turn || a.phase != b.phase) {
      var s = a.turn, ph = a.phase;
      for (var guard = 0; guard < 2 * n + 2; guard++) {
        if (ph == 'draw') {
          events.add(draw(s));
          ph = 'discard';
          if (s == b.turn && ph == b.phase) break;
        }
        events.add(discard(s));
        s = (s + 1) % n;
        ph = 'draw';
        if (s == b.turn && ph == b.phase) break;
      }
    }
    // Whatever is left (the finishing tile) lands too.
    for (var k = 0; k < n; k++) {
      final s = (a.turn + k) % n;
      while (added[s].isNotEmpty) {
        events.add(discard(s));
      }
    }

    // My rack: drop tiles that left, put new ones where they were dropped or at the end.
    final prefer = <int, int>{};
    for (final e in events) {
      if (e.kind == _Ev.draw && e.newId != null && _ghostSlot != null) prefer[e.newId!] = _ghostSlot!;
    }
    for (final id in newIds) {
      if (_ghostSlot != null && prefer.isEmpty) prefer[id] = _ghostSlot!;
    }
    _pos = reconcile(_pos, b.handIds, _cols, prefer: prefer, tiers: _tiers);
    _ghostSlot = null;
    _ghostTile = null;
    if (_placedId != null && !b.handIds.contains(_placedId)) {
      _placedId = null;
    }
    if (_sel != null && !b.handIds.contains(_sel)) _sel = null;

    if (events.isEmpty) return;
    _moves += events.length;
    for (final e in events) {
      if (e.kind == _Ev.draw && e.newId != null && !e.placed) _hidden.add(e.newId!);
    }
    _dispD = [for (final d in a.discards) List<_Tile>.of(d)];
    _dispCounts = List<int>.of(a.counts);
    _dispPile = a.pile;
    _run(events, ++_gen);
  }

  Future<void> _run(List<_Event> events, int gen) async {
    final n = _s.n;
    for (var i = 0; i < events.length; i++) {
      final e = events[i];
      if (gen != _gen || !mounted) return;
      final mine = e.seat == _s.you;
      setState(() => _actor = e.seat);
      if (e.kind == _Ev.draw) {
        final l = (e.seat + n - 1) % n;
        setState(() {
          if (e.fromLeft) {
            final d = _dispD![l];
            if (d.isNotEmpty) d.removeLast();
          } else {
            _dispPile = math.max(0, (_dispPile ?? 1) - 1);
          }
        });
        GameSounds.instance.play('draw');
        if (!e.placed) {
          await _fly(_Flight(
            key: ++_flightSeq,
            tile: e.tile,
            from: e.fromLeft ? _Spot.corner(l) : const _Spot.pile(),
            to: mine && e.newId != null ? _Spot.tileId(e.newId!) : _Spot.mini(e.seat),
            downFrom: !e.fromLeft || e.tile == null,
            downTo: !mine || e.tile == null,
            duration: GameMotion.of(context, GameMotion.draw),
            arc: mine ? 0.22 : 0.1,
          ));
        }
        if (gen != _gen || !mounted) return;
        setState(() {
          _dispCounts![e.seat]++;
          if (e.newId != null) {
            _hidden.remove(e.newId);
            _markFresh(e.newId!);
          }
        });
        if (!mine) await Future<void>.delayed(GameMotion.of(context, const Duration(milliseconds: 90)));
      } else {
        setState(() => _dispCounts![e.seat]--);
        if (e.placed) {
          await (e.drop ?? Future<void>.value());
        } else {
          await _fly(_Flight(
            key: ++_flightSeq,
            tile: e.tile,
            from: mine ? (e.fromSlot != null ? _Spot.slot(e.fromSlot!) : const _Spot.pile()) : _Spot.mini(e.seat),
            to: _Spot.corner(e.seat),
            downFrom: !mine || e.tile == null,
            downTo: e.tile == null,
            duration: GameMotion.of(context, mine ? GameMotion.discard : GameMotion.draw),
            arc: 0.12,
          ));
        }
        if (gen != _gen || !mounted) return;
        setState(() {
          _dispD![e.seat].add(e.tile ?? {'id': -1000 - i, 'unknown': true});
          if (e.tile != null && _placedId == _id(e.tile!)) {
            _hidden.remove(_placedId);
            _placedId = null;
          }
        });
        GameSounds.instance.play('tile');
        if (i < events.length - 1) await Future<void>.delayed(GameMotion.of(context, const Duration(milliseconds: 170)));
      }
    }
    if (gen != _gen || !mounted) return;
    setState(() {
      _dispD = null;
      _dispCounts = null;
      _dispPile = null;
      _actor = null;
    });
  }

  Future<void> _fly(_Flight f) {
    setState(() => _flights.add(f));
    // A hidden tab draws no frames; the replay must not wait for them.
    Timer(f.duration + const Duration(milliseconds: 350), () {
      if (!f.done.isCompleted) f.done.complete();
    });
    return f.done.future.then((_) {
      if (mounted) setState(() => _flights.remove(f));
    });
  }

  void _markFresh(int id) {
    _fresh = id;
    _freshT?.cancel();
    _freshT = Timer(const Duration(milliseconds: 1600), () {
      if (mounted) setState(() => _fresh = null);
    });
  }

  // ---------------------------------------------------------------- moves

  bool get _canDraw => _s.myTurn && _s.phase == 'draw' && !_busy;
  bool get _canDiscard => _s.myTurn && _s.phase == 'discard' && !_busy;

  Future<bool> _act(Map<String, dynamic> mv, {bool flush = true}) async {
    if (_busy) return false;
    if (flush) _flush();
    setState(() => _busy = true);
    final err = await widget.move(mv);
    if (!mounted) return false;
    setState(() => _busy = false);
    if (err != null) {
      showBoardNotice(context, err);
      return false;
    }
    return true;
  }

  Future<void> _drawFrom(bool left) async {
    if (!_canDraw) return;
    if (left && (_s.discards.elementAtOrNull(_s.left)?.isEmpty ?? true)) return;
    final ok = await _act({'draw': left ? 'left' : 'pile'});
    if (!ok && mounted) setState(() => _ghostSlot = null);
  }

  Future<void> _discard(int id, {Rect? from}) async {
    final tile = _s.hand.where((t) => _id(t) == id).firstOrNull;
    if (!_canDiscard || tile == null) {
      setState(() => _hidden.remove(id));
      return;
    }
    _flush();
    setState(() => _sel = null);
    if (from != null) {
      _hidden.add(id);
      _placedId = id;
      final f = _Flight(
        key: ++_flightSeq,
        tile: tile,
        from: _Spot.at(from),
        to: _Spot.corner(_s.me),
        downFrom: false,
        downTo: false,
        duration: GameMotion.of(context, const Duration(milliseconds: 160)),
        arc: 0,
      );
      _placedFlight = _fly(f);
    }
    final ok = await _act({'discard': id}, flush: false);
    if (!ok && mounted) {
      final placed = _placedId == id;
      _placedId = null;
      if (placed) {
        final tile = _s.hand.where((t) => _id(t) == id).firstOrNull;
        final slot = _pos[id];
        if (tile != null && slot != null) {
          await _fly(_Flight(key: ++_flightSeq, tile: tile, from: _Spot.corner(_s.me), to: _Spot.slot(slot), downFrom: false, downTo: false, duration: GameMotion.of(context, GameMotion.slide)));
        }
        if (mounted) setState(() => _hidden.remove(id));
      }
    } else if (ok) {
      GameSounds.instance.play('tile');
    }
  }

  Future<void> _finish(int id) async {
    if (!_canDiscard) return;
    final tile = _s.hand.where((t) => _id(t) == id).firstOrNull;
    if (tile == null) return;
    final ok = await showDialog<bool>(
      context: context,
      barrierColor: Colors.black.withValues(alpha: 0.55),
      builder: (ctx) => _FinishDialog(tile: tile, okey: _s.okey),
    );
    if (ok != true || !mounted) return;
    if (await _act({'finish': id}) && mounted) setState(() => _sel = null);
  }

  void _sort(RackSort how) {
    if (_s.hand.isEmpty) return;
    setState(() {
      _sel = null;
      _pos = arrange([for (final t in _s.hand) RackPiece.of(t, _s.okey)], _cols, how, tiers: _tiers);
    });
    GameSounds.instance.play('tile', volume: 55);
  }

  void _moveTo(int id, int slot) {
    if (_pos[id] == slot) return;
    setState(() => _pos = placeAt(_pos, id, slot, _cols, tiers: _tiers));
    GameSounds.instance.play('tile', volume: 50);
  }

  // ---------------------------------------------------------------- dragging

  Offset _local(Offset global) {
    final box = _boardKey.currentContext?.findRenderObject() as RenderBox?;
    return box == null ? global : box.globalToLocal(global);
  }

  void _dragStart(_Src src, DragStartDetails d, Rect from, {_Tile? tile}) {
    if (_s.you == null || _busy) return;
    if (src != _Src.rack && !_canDraw) return;
    if (_replaying) _flush();
    final p = _local(d.globalPosition);
    setState(() {
      _drag = _Drag(src, tile, p - from.topLeft, p, from.size);
      if (src == _Src.rack) {
        _sel = null;
        _hidden.add(_id(tile!));
      }
      _hover(p);
    });
  }

  void _hover(Offset pointer) {
    final d = _drag!, g = _geo!;
    d.pos = pointer;
    // Where the tile itself is, not where the finger holds it.
    final p = ((pointer - d.grab) & d.size).center;
    d.overCorner = false;
    d.overFinish = false;
    d.slot = null;
    if (d.src == _Src.rack && _canDiscard) {
      if (g.corner(_Corner.br).inflate(g.cornerW * 0.7).contains(p)) {
        d.overCorner = true;
        return;
      }
      if (g.finish.inflate(8).contains(p)) {
        d.overFinish = true;
        return;
      }
    }
    d.slot = g.slotAt(p);
  }

  void _dragUpdate(DragUpdateDetails u) {
    if (_drag == null) return;
    setState(() => _hover(_local(u.globalPosition)));
  }

  Future<void> _dragEnd() async {
    final d = _drag;
    if (d == null) return;
    final g = _geo!;
    final rect = (d.pos - d.grab) & d.size;
    setState(() => _drag = null);
    if (d.src == _Src.rack) {
      final id = _id(d.tile!);
      if (d.overCorner) {
        await _discard(id, from: rect);
        return;
      }
      if (d.slot != null) {
        final target = d.slot!;
        setState(() => _pos = placeAt(_pos, id, target, _cols, tiers: _tiers));
        GameSounds.instance.play('tile', volume: 55);
        await _fly(_Flight(key: ++_flightSeq, tile: d.tile, from: _Spot.at(rect), to: _Spot.slot(target), downFrom: false, downTo: false, duration: GameMotion.of(context, const Duration(milliseconds: 140)), arc: 0));
        if (mounted) setState(() => _hidden.remove(id));
        return;
      }
      // Back to its place (also when dropped on "Bitir": the dialog decides).
      final slot = _pos[id];
      if (slot != null) {
        await _fly(_Flight(key: ++_flightSeq, tile: d.tile, from: _Spot.at(rect), to: _Spot.slot(slot), downFrom: false, downTo: false, duration: GameMotion.of(context, GameMotion.slide), arc: 0));
      }
      if (mounted) setState(() => _hidden.remove(id));
      if (d.overFinish) await _finish(id);
      return;
    }
    // A draw dragged from the pile or the left discard.
    if (d.slot != null && _canDraw) {
      setState(() {
        _ghostSlot = d.slot;
        _ghostDown = d.src == _Src.pile;
        _ghostTile = d.tile;
      });
      await _drawFrom(d.src == _Src.left);
      return;
    }
    final back = d.src == _Src.pile ? g.pile : g.corner(_Corner.bl);
    await _fly(_Flight(key: ++_flightSeq, tile: d.tile, from: _Spot.at(rect), to: _Spot.at(back), downFrom: d.src == _Src.pile, downTo: d.src == _Src.pile, duration: GameMotion.of(context, GameMotion.slide), arc: 0));
  }

  // ---------------------------------------------------------------- layout helpers

  _Side _sideOf(int seat) {
    final n = _s.n;
    final rel = (seat - _s.me + n) % n;
    return switch (n) {
      4 => const [_Side.bottom, _Side.right, _Side.top, _Side.left][rel],
      3 => const [_Side.bottom, _Side.right, _Side.left][rel],
      2 => const [_Side.bottom, _Side.top][rel],
      _ => _Side.bottom,
    };
  }

  /// Each player throws to their right-hand corner; the left neighbour's lands at my left.
  _Corner _cornerOf(int seat) {
    if (seat == _s.me) return _Corner.br;
    if (seat == _s.left) return _Corner.bl;
    return switch (_sideOf(seat)) {
      _Side.right => _Corner.tr,
      _Side.top => _Corner.tl,
      _Side.left => _Corner.bl,
      _Side.bottom => _Corner.br,
    };
  }

  int? _seatAtSide(_Side side) {
    for (var s = 0; s < _s.n; s++) {
      if (s != _s.me && _sideOf(s) == side) return s;
    }
    return null;
  }

  Rect _resolve(_Spot s, _Geo g, Slots shown) {
    switch (s.kind) {
      case 0:
        return g.pile;
      case 1:
        return g.corner(_cornerOf(s.v));
      case 2:
        if (s.v == _s.me) return Rect.fromCenter(center: g.rack.center, width: g.tileW, height: g.tileH);
        final r = g.mini(_sideOf(s.v));
        final w = (_sideOf(s.v) == _Side.top ? g.miniTw : g.sideTw) * 1.6;
        return Rect.fromCenter(center: r.center, width: w, height: w * OkeyTile.ratio);
      case 3:
        return g.slot(s.v);
      case 4:
        final slot = shown[s.v] ?? _pos[s.v];
        return slot == null ? g.pile : g.slot(slot);
      default:
        return s.rect!;
    }
  }

  String _name(int s) {
    final n = _s.seats.elementAtOrNull(s);
    if (n == null) return l10n.gameEmptySeat;
    return n;
  }

  // ---------------------------------------------------------------- build

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(builder: (context, c) {
      final g = _Geo(Size(c.maxWidth, c.maxHeight.isFinite ? c.maxHeight : 640));
      if (g.cols != _cols || g.tiers != _tiers) {
        _cols = g.cols;
        _tiers = g.tiers;
        _pos = reconcile(reflow(_pos, _cols, tiers: _tiers), _s.handIds, _cols, tiers: _tiers);
      }
      if (_needsArrange && _s.hand.isNotEmpty) {
        _needsArrange = false;
        _pos = reconcile(arrange([for (final t in _s.hand) RackPiece.of(t, _s.okey)], _cols, RackSort.series, tiers: _tiers), _s.handIds, _cols, tiers: _tiers);
      }
      _geo = g;
      final s = _s;
      final discards = _dispD ?? s.discards;
      final counts = _dispCounts ?? s.counts;
      final pile = _dispPile ?? s.pile;
      final actor = _replaying ? _actor : (s.playing ? s.turn : null);
      final idle = !_replaying;
      final canDraw = _canDraw && idle;
      final canDiscard = _canDiscard;

      // Where my tiles stand now (with room made for a hovering or dropped tile).
      Slots shown = _pos;
      final d = _drag;
      if (d != null && d.slot != null) {
        shown = placeAt(_pos, d.src == _Src.rack ? _id(d.tile!) : -1, d.slot!, _cols, tiers: _tiers);
      } else if (_ghostSlot != null) {
        shown = placeAt(_pos, -1, _ghostSlot!, _cols, tiers: _tiers);
      }

      final kids = <Widget>[
        _table(g),
        ..._minis(g, counts, actor),
        ..._corners(g, discards, canDraw, canDiscard),
        ..._center(g, pile, canDraw, canDiscard, actor),
        ..._controls(g, canDiscard),
        ..._rack(g, shown, canDiscard),
        for (final f in _flights)
          _FlightView(
            key: ValueKey('f${f.key}'),
            flight: f,
            from: _resolve(f.from, g, shown),
            to: _resolve(f.to, g, shown),
            okey: s.okey,
          ),
        if (d != null) _floating(g, d),
        if ((s.phase == 'hand_end' || s.status == 'done') && s.hands > 1 && s.lastHand != null) _handEnd(g, s),
      ];
      return Stack(key: _boardKey, clipBehavior: Clip.none, children: kids);
    });
  }

  Widget _table(_Geo g) => Positioned.fromRect(key: const ValueKey('table'), 
        rect: g.table,
        child: IgnorePointer(
          child: RepaintBoundary(
            child: DecoratedBox(
            decoration: BoxDecoration(borderRadius: BorderRadius.circular(g.rim * 1.6), boxShadow: tableShadow),
            child: Stack(children: [
              Positioned.fill(child: CustomPaint(painter: WoodPainter(radius: g.rim * 1.6, seed: 17))),
              Positioned.fill(
                left: g.rim,
                top: g.rim,
                right: g.rim,
                bottom: g.rim,
                child: CustomPaint(painter: FeltPainter(radius: g.rim * 0.7, seed: 9), foregroundPainter: _FeltMarks(center: Offset(0, (g.pile.center.dy + g.chip.center.dy) / 2 - g.felt.top))),
              ),
            ]),
            ),
          ),
        ),
      );

  List<Widget> _minis(_Geo g, List<int> counts, int? actor) {
    final out = <Widget>[];
    for (final side in const [_Side.top, _Side.left, _Side.right]) {
      final seat = _seatAtSide(side);
      if (seat == null) continue;
      final r = g.mini(side);
      final tw = side == _Side.top ? g.miniTw : g.sideTw;
      final count = counts.elementAtOrNull(seat) ?? 0;
      final active = actor == seat && _s.playing;
      Widget rack = OkeyMiniRack(count: count, tileW: tw, depth: g.miniTw * 1.3, active: active);
      rack = RotatedBox(quarterTurns: side == _Side.top ? 0 : (side == _Side.left ? 3 : 1), child: rack);
      out.add(Positioned.fromRect(key: ValueKey('mini$seat'), 
        rect: r,
        child: Semantics(label: l10n.okeyRackLabel(_name(seat), count, active ? ', ${l10n.okeyOnTurn}' : ''), child: RepaintBoundary(child: rack)),
      ));
      // The count, as a small brass-edged disc beside the rack.
      final dot = (tw * 1.25).clamp(18.0, 26.0);
      final at = switch (side) {
        _Side.top => Offset(r.right + 6, r.center.dy - dot / 2),
        _Side.left => g.phone ? Offset(r.center.dx - dot / 2, r.top - dot - 6) : Offset(r.right + 8, r.center.dy - dot / 2),
        _Side.right => g.phone ? Offset(r.center.dx - dot / 2, r.top - dot - 6) : Offset(r.left - 8 - dot, r.center.dy - dot / 2),
        _Side.bottom => Offset.zero,
      };
      out.add(Positioned(key: ValueKey('count$seat'), 
        left: at.dx,
        top: at.dy,
        width: dot,
        height: dot,
        child: IgnorePointer(child: _CountDisc(count: count, active: active)),
      ));
    }
    return out;
  }

  List<Widget> _corners(_Geo g, List<List<_Tile>> discards, bool canDraw, bool canDiscard) {
    final out = <Widget>[];
    final s = _s;
    final winner = s.status == 'done' && s.winners.length == 1 ? s.winners.first : null;
    final usedCorners = <_Corner>{};
    for (var seat = 0; seat < s.n; seat++) {
      final corner = _cornerOf(seat);
      if (!usedCorners.add(corner)) continue;
      final r = g.corner(corner);
      final ds = discards.elementAtOrNull(seat) ?? const <_Tile>[];
      final mine = seat == s.you;
      final takeable = seat == s.left && s.you != null && _canDraw && (s.discards.elementAtOrNull(seat)?.isNotEmpty ?? false);
      final glowing = takeable && canDraw && ds.isNotEmpty;
      // The drop marks show only while a tile is being dragged; tapping uses the buttons.
      final target = mine && canDiscard && _drag != null;
      final dragOver = _drag?.overCorner == true && mine;
      final won = winner == seat && ds.isNotEmpty;
      final hiddenTop = _drag?.src == _Src.left && seat == s.left;
      final under = math.min(3, ds.length - 1).clamp(0, 3);
      final top = ds.isEmpty ? null : ds.last;

      // The tray mark on the cloth, the stack, the top tile.
      final layers = <Widget>[
        Positioned.fill(
          child: CustomPaint(painter: _TrayPainter(target: target, hot: dragOver, radius: g.cornerW * 0.14)),
        ),
        for (var k = under; k >= 1; k--)
          Positioned(
            left: -k * 1.6,
            top: k * 1.4,
            child: OkeyTile(tile: ds[ds.length - 1 - k], width: g.cornerW, okey: s.okey, shadow: 0.5, dim: true),
          ),
        if (top != null && !(hiddenTop && ds.length == 1))
          Positioned(
            left: 0,
            top: 0,
            child: hiddenTop
                ? (ds.length >= 2 ? OkeyTile(tile: ds[ds.length - 2], width: g.cornerW, okey: s.okey) : const SizedBox())
                : OkeyTile(tile: top, width: g.cornerW, okey: s.okey, glow: won || glowing),
          ),
        if (top == null && target)
          Positioned.fill(
            child: Center(child: Text(l10n.okeyDiscardBtn, style: TextStyle(color: GameMat.gold.withValues(alpha: 0.9), fontWeight: FontWeight.w800, fontSize: g.cornerW * 0.34))),
          ),
      ];
      Widget stack = SizedBox(width: r.width, height: r.height, child: Stack(clipBehavior: Clip.none, children: layers));
      if (glowing) {
        stack = Stack(clipBehavior: Clip.none, children: [
          Positioned(
            left: -5,
            top: -5,
            right: -5,
            bottom: -5,
            child: GoldPulse(
              child: DecoratedBox(
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(g.cornerW * 0.2),
                  border: Border.all(color: GameMat.gold, width: 2),
                  boxShadow: [BoxShadow(color: GameMat.gold.withValues(alpha: 0.5), blurRadius: 14)],
                ),
              ),
            ),
          ),
          stack,
        ]);
      }
      final label = glowing
          ? 'Al'
          : won
              ? l10n.okeyFinishingTile
              : (target ? (top == null ? null : l10n.okeyDiscardBtn) : null);
      out.add(Positioned.fromRect(key: ValueKey('corner$seat'), 
        rect: r,
        child: Semantics(
          button: takeable || target,
          label: takeable
              ? l10n.okeyTakeLeft(okeyTileName(top, okey: s.okey))
              : '${mine ? l10n.okeyDiscardsMine : l10n.okeyDiscardsOf(_name(seat))}, ${top == null ? l10n.okeyDiscardsEmpty : l10n.okeyDiscardsTop(okeyTileName(top, okey: s.okey))}',
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: () {
              if (takeable) {
                _drawFrom(true);
              } else if (target && _sel != null) {
                _discard(_sel!);
              } else if (target) {
                showBoardNotice(context, l10n.okeyPickToDiscard);
              } else {
                _history(seat);
              }
            },
            dragStartBehavior: DragStartBehavior.down,
            onPanStart: takeable ? (dd) => _dragStart(_Src.left, dd, r, tile: s.discards[seat].last) : null,
            onPanUpdate: takeable ? _dragUpdate : null,
            onPanEnd: takeable ? (_) => _dragEnd() : null,
            onPanCancel: takeable ? _dragEnd : null,
            child: stack,
          ),
        ),
      ));
      if (label != null) {
        final above = corner == _Corner.bl || corner == _Corner.br;
        out.add(Positioned(key: ValueKey('tag$seat'), 
          left: r.left - 30,
          width: r.width + 60,
          top: above ? r.top - 22 : r.bottom + 6,
          height: 18,
          child: IgnorePointer(child: Center(child: _Tag(text: label, gold: true))),
        ));
      }
    }
    return out;
  }

  List<Widget> _center(_Geo g, int pile, bool canDraw, bool canDiscard, int? actor) {
    final s = _s;
    final out = <Widget>[];
    final caption = TextStyle(color: GameMat.cream.withValues(alpha: 0.72), fontSize: g.phone || g.short ? 10.5 : 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.4, fontFeatures: tabular);
    // Captions.
    out.add(Positioned(key: const ValueKey('cap-pile'), 
      left: g.pile.left - 20,
      width: g.pile.width + 40,
      top: g.pile.top - g.capH - 1,
      child: IgnorePointer(child: Text(l10n.okeyDeck(pile), textAlign: TextAlign.center, style: caption)),
    ));
    out.add(Positioned(key: const ValueKey('cap-ind'), 
      left: g.indicator.left - 20,
      width: g.indicator.width + 40,
      top: g.indicator.top - g.capH - 1,
      child: IgnorePointer(child: Text(l10n.okeyIndicator, textAlign: TextAlign.center, style: caption)),
    ));
    // The pile: a few backs, slightly offset, the top one draggable in my draw phase.
    final layers = pile <= 0 ? 0 : math.min(3, (pile / 12).ceil());
    final dragging = _drag?.src == _Src.pile;
    out.add(Positioned.fromRect(key: const ValueKey('pile'), 
      rect: g.pile,
      child: Semantics(
        button: canDraw,
        label: l10n.okeyDeckLabel(pile, canDraw ? ': ${l10n.okeyDraw}' : ''),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: _canDraw ? () => _drawFrom(false) : null,
          dragStartBehavior: DragStartBehavior.down,
          onPanStart: _canDraw ? (dd) => _dragStart(_Src.pile, dd, g.pile) : null,
          onPanUpdate: _canDraw ? _dragUpdate : null,
          onPanEnd: _canDraw ? (_) => _dragEnd() : null,
          onPanCancel: _canDraw ? _dragEnd : null,
          child: Stack(clipBehavior: Clip.none, children: [
            if (canDraw)
              Positioned(
                left: -6 - layers * 2,
                top: -6 - layers * 2,
                right: -6,
                bottom: -6,
                child: GoldPulse(
                  child: DecoratedBox(
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(g.ctW * 0.2),
                      border: Border.all(color: GameMat.gold, width: 2),
                      boxShadow: [BoxShadow(color: GameMat.gold.withValues(alpha: 0.5), blurRadius: 16)],
                    ),
                  ),
                ),
              ),
            if (pile <= 0)
              Positioned.fill(child: CustomPaint(painter: _TrayPainter(target: false, hot: false, radius: g.ctW * 0.14))),
            for (var k = layers; k >= 1; k--)
              Positioned(
                left: -k * 2.4,
                top: -k * 2.4,
                child: (k == 1 && dragging) ? OkeyTile(tile: null, width: g.ctW, shadow: 0.6) : OkeyTile(tile: null, width: g.ctW, shadow: k == layers ? 1 : 0.4),
              ),
          ]),
        ),
      ),
    ));
    out.add(Positioned.fromRect(key: const ValueKey('indicator'), 
      rect: g.indicator,
      child: IgnorePointer(child: s.indicator == null ? const SizedBox() : OkeyTile(tile: s.indicator, width: g.ctW, okey: s.okey)),
    ));
    // "Okey: Kırmızı 7"
    if (s.okey != null) {
      final oc = ((s.okey!['c'] as num?)?.toInt() ?? 0).clamp(0, 3);
      out.add(Positioned.fromRect(key: const ValueKey('chip'), 
        rect: g.chip,
        child: IgnorePointer(
          child: FittedBox(
            fit: BoxFit.scaleDown,
            child: Semantics(
              label: 'Okey: ${okeyColorNames[oc]} ${s.okey!['n']}',
              child: Container(
                height: g.chipH,
                padding: EdgeInsets.fromLTRB(5, 3, g.phone ? 10 : 13, 3),
                decoration: BoxDecoration(
                  color: const Color(0x8C0C1A12),
                  borderRadius: BorderRadius.circular(g.chipH / 2),
                  border: Border.all(color: GameMat.gold.withValues(alpha: 0.35)),
                ),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  OkeyTile(tile: {'id': -1, 'c': oc, 'n': s.okey!['n']}, width: (g.chipH - 8) / OkeyTile.ratio, shadow: 0),
                  const SizedBox(width: 7),
                  Text(l10n.okeyJoker, style: TextStyle(color: GameMat.mutedOnRoom, fontWeight: FontWeight.w600, fontSize: g.phone ? 12 : 13.5)),
                  const SizedBox(width: 6),
                  Text('${okeyColorNames[oc]} ${s.okey!['n']}', style: TextStyle(color: okeyInkOnDark[oc], fontWeight: FontWeight.w800, fontSize: g.phone ? 13 : 14.5, fontFeatures: tabular)),
                ]),
              ),
            ),
          ),
        ),
      ));
    }
    // What is happening.
    final text = _promptText(actor, canDraw, canDiscard);
    out.add(Positioned.fromRect(key: const ValueKey('prompt'), 
      rect: g.prompt,
      child: IgnorePointer(
        child: AnimatedSwitcher(
          duration: GameMotion.of(context, GameMotion.turn),
          child: Text(
            text.$1,
            key: ValueKey(text.$1),
            textAlign: TextAlign.center,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              color: text.$2 ? GameMat.gold : GameMat.textOnRoom.withValues(alpha: 0.78),
              fontWeight: text.$2 ? FontWeight.w800 : FontWeight.w600,
              fontSize: g.phone ? 12.5 : 14,
              shadows: const [Shadow(color: Color(0x99000000), blurRadius: 4, offset: Offset(0, 1))],
            ),
          ),
        ),
      ),
    ));
    // Finish target, only in my discard phase.
    out.add(Positioned.fromRect(key: const ValueKey('finish'), 
      rect: g.finish,
      child: IgnorePointer(
        ignoring: !canDiscard || _drag == null,
        child: AnimatedOpacity(
          opacity: canDiscard && _drag != null ? 1 : 0,
          duration: GameMotion.of(context, GameMotion.turn),
          child: Semantics(
            button: true,
            label: l10n.okeyFinishLabel,
            child: GestureDetector(
              onTap: () {
                if (_sel != null) {
                  _finish(_sel!);
                } else {
                  showBoardNotice(context, l10n.okeyPickThenFinish);
                }
              },
              child: CustomPaint(
                painter: _TrayPainter(target: true, hot: _drag?.overFinish == true, radius: 10, dashed: true),
                child: Center(
                  child: Column(mainAxisSize: MainAxisSize.min, children: [
                    Icon(Icons.flag_rounded, color: GameMat.gold, size: g.ctW * 0.42),
                    const SizedBox(height: 2),
                    Text(l10n.commonFinish, style: TextStyle(color: GameMat.gold, fontWeight: FontWeight.w800, fontSize: g.phone ? 12 : 14)),
                  ]),
                ),
              ),
            ),
          ),
        ),
      ),
    ));
    return out;
  }

  /// Between two hands of a multi-hand table: who went out, the hand's points, the totals.
  Widget _handEnd(_Geo g, _Snap s) {
    final h = s.lastHand!;
    final scores = [for (final x in (h['scores'] as List? ?? const [])) (x as num).toInt()];
    final w = (h['winner'] as num?)?.toInt();
    final done = s.status == 'done';
    return Positioned.fromRect(
      key: const ValueKey('hand-end'),
      rect: g.table,
      child: Center(
        child: Container(
          margin: const EdgeInsets.all(12),
          constraints: const BoxConstraints(maxWidth: 420),
          padding: const EdgeInsets.fromLTRB(16, 14, 16, 12),
          decoration: BoxDecoration(
            gradient: const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xF22A1D14), Color(0xF217100B)]),
            borderRadius: BorderRadius.circular(16),
            border: Border.all(color: GameMat.gold.withValues(alpha: 0.4)),
            boxShadow: tableShadow,
          ),
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Text(l10n.okeyHandReason(h['hand'], h['reason']), style: const TextStyle(color: GameMat.gold, fontWeight: FontWeight.w800, fontSize: 16)),
            if (w != null) Text(l10n.replayFinished(w == s.you ? l10n.youSubject : _name(w)), style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w600)),
            const SizedBox(height: 8),
            for (var i = 0; i < s.n; i++)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 2),
                child: Row(children: [
                  Expanded(child: Text(i == s.you ? l10n.youSubject : _name(i), maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: i == w ? GameMat.gold : GameMat.textOnRoom, fontWeight: FontWeight.w700))),
                  SizedBox(width: 56, child: Text('+${scores.elementAtOrNull(i) ?? 0}', textAlign: TextAlign.right, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w800, fontFeatures: tabular))),
                  SizedBox(width: 56, child: Text('${s.totals.elementAtOrNull(i) ?? 0}', textAlign: TextAlign.right, style: const TextStyle(color: GameMat.mutedOnRoom, fontFeatures: tabular))),
                ]),
              ),
            const SizedBox(height: 6),
            Row(children: [
              Expanded(child: Text(done ? l10n.okeyGameOver : l10n.okeyNextHand(s.handNo, s.hands), style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12.5))),
              Text(l10n.okeyHandTotal, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 11.5)),
            ]),
          ]),
        ),
      ),
    );
  }

  (String, bool) _promptText(int? actor, bool canDraw, bool canDiscard) {
    final s = _s;
    if (s.phase == 'hand_end') return (l10n.okeyHandOver, true);
    final tag = s.hands > 1 ? '${l10n.okeyHandTag(s.handNo, s.hands)} · ' : '';
    if (s.status == 'done') {
      final w = s.winners;
      final reason = s.outcome?['reason'] as String? ?? '';
      if (w.length == 1) return (w.first == s.you ? l10n.okeyYouFinished(reason) : l10n.okeyFinishedReason(_name(w.first), reason), true);
      return (reason.isEmpty ? l10n.okeyGameOverShort : reason, false);
    }
    if (!s.playing) return ('', false);
    if (s.you == null) return (l10n.okeyWatching(_name(s.turn)), false);
    if (canDraw) return (l10n.okeyYourTurnDraw(tag), true);
    if (canDiscard && !_replaying) {
      return (_moves == 0 && s.hand.length >= 15 && s.discards.every((d) => d.isEmpty) ? l10n.okeyYouStart : l10n.okeyDiscardOrFinish, true);
    }
    final a = actor ?? s.turn;
    if (a == s.you) return (l10n.gaTurn, true);
    return (l10n.okeyPlaying(_name(a)), false);
  }

  List<Widget> _controls(_Geo g, bool canDiscard) {
    if (_s.you == null || _s.status != 'playing' && _s.hand.isEmpty) return const [];
    final sel = _sel;
    final sorts = _SortButtons(onSort: _sort, compact: g.phone, vertical: g.side, iconsOnly: !g.side && canDiscard && g.bar!.width < 440);
    // Beside the longer sort names there may be no room for hidden buttons.
    final roomForActions = g.side || canDiscard || g.bar!.width >= 440;
    final actions = AnimatedOpacity(
      opacity: canDiscard ? 1 : 0,
      duration: GameMotion.of(context, GameMotion.turn),
      child: IgnorePointer(
        ignoring: !canDiscard,
        child: Flex(
          direction: g.side ? Axis.vertical : Axis.horizontal,
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            _TableButton(
              label: l10n.okeyDiscardBtn,
              icon: Icons.south_east_rounded,
              primary: true,
              compact: g.phone,
              onTap: sel == null ? null : () => _discard(sel),
            ),
            SizedBox(width: g.side ? 0 : 8, height: g.side ? 8 : 0),
            _TableButton(
              label: l10n.commonFinish,
              icon: Icons.flag_rounded,
              compact: g.phone,
              onTap: sel == null ? null : () => _finish(sel),
            ),
          ],
        ),
      ),
    );
    if (g.side) {
      return [
        Positioned(key: const ValueKey('sorts'), right: g.size.width - g.rack.left + 14, bottom: g.size.height - g.felt.bottom + 8, width: 132, child: sorts),
        Positioned(key: const ValueKey('actions'), left: g.rack.right + 14, bottom: g.size.height - g.felt.bottom + 8, width: 132, child: actions),
      ];
    }
    final b = g.bar!;
    return [
      Positioned.fromRect(key: const ValueKey('bar'), 
        rect: b,
        // Each shrinks inside its share; the sort names get more of a wide table.
        child: Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [
          Flexible(flex: b.width < 440 ? 1 : 3, child: FittedBox(fit: BoxFit.scaleDown, child: sorts)),
          if (roomForActions) ...[
            const SizedBox(width: 8),
            Flexible(flex: b.width < 440 ? 1 : 2, child: FittedBox(fit: BoxFit.scaleDown, child: SizedBox(height: b.height, child: actions))),
          ],
        ]),
      ),
    ];
  }

  List<Widget> _rack(_Geo g, Slots shown, bool canDiscard) {
    final s = _s;
    final out = <Widget>[];
    out.add(Positioned.fromRect(key: const ValueKey('rack'), 
      rect: g.rack,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTapUp: (u) {
          final sel = _sel;
          if (sel == null) return;
          final slot = g.slotAt(_local(u.globalPosition));
          if (slot != null) _moveTo(sel, slot);
        },
        child: DecoratedBox(
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(g.tileW * 0.28),
            boxShadow: const [
              BoxShadow(color: Color(0x99000000), blurRadius: 26, spreadRadius: 1, offset: Offset(0, 14)),
              BoxShadow(color: Color(0x55000000), blurRadius: 6, offset: Offset(0, 3)),
            ],
          ),
          child: RepaintBoundary(
            child: CustomPaint(
            painter: _RackPainter(
              radius: g.tileW * 0.28,
              tiers: [for (final t in g.tierTop.take(g.tiers)) t - g.rack.top],
              tileH: g.tileH,
              ledgeH: g.ledgeH,
              padX: g.padX,
            ),
          ),
          ),
        ),
      ),
    ));
    if (s.you == null) {
      // Spectator: the bottom player's rack with its tiles face down, and a note.
      final count = s.counts.elementAtOrNull(s.me) ?? 0;
      final row = g.tiers == 1 ? 0 : math.min(count, g.cols);
      for (var i = 0; i < row; i++) {
        final r = g.slot(slotOf(0, i)).shift(Offset((g.cols - row) * g.slotW / 2, 0));
        out.add(Positioned.fromRect(rect: r, child: IgnorePointer(child: OkeyTile(tile: null, width: g.tileW, dim: true))));
      }
      out.add(Positioned.fromRect(
        rect: Rect.fromLTWH(g.rack.left, g.tierTop[g.tiers - 1], g.rack.width, g.tileH),
        child: IgnorePointer(
          child: Center(
            child: Container(
              padding: EdgeInsets.symmetric(horizontal: g.phone ? 12 : 18, vertical: g.phone ? 6 : 9),
              decoration: BoxDecoration(color: const Color(0xB3120C08), borderRadius: BorderRadius.circular(20), border: Border.all(color: GameMat.glassBorder)),
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                Icon(Icons.visibility_outlined, size: g.phone ? 15 : 18, color: GameMat.cream),
                const SizedBox(width: 8),
                Flexible(
                  child: Text.rich(
                    TextSpan(children: [
                      TextSpan(text: l10n.okeyWatchingShort, style: const TextStyle(fontWeight: FontWeight.w800, color: GameMat.textOnRoom)),
                      TextSpan(text: '  ·  ${l10n.okeyOnlyPlayersSee}', style: TextStyle(color: GameMat.mutedOnRoom, fontSize: g.phone ? 11.5 : 13)),
                    ]),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(fontSize: g.phone ? 12.5 : 14.5),
                  ),
                ),
              ]),
            ),
          ),
        ),
      ));
      return out;
    }
    // Slot hints while choosing a place.
    final choosing = _sel != null || _drag != null;
    if (choosing) {
      final used = shown.values.toSet();
      for (var t = 0; t < g.tiers; t++) {
        for (var col = 0; col < g.cols; col++) {
          final sl = slotOf(t, col);
          if (used.contains(sl) && _drag?.slot != sl) continue;
          out.add(Positioned.fromRect(key: ValueKey('hint$sl'), 
            rect: g.slot(sl),
            child: IgnorePointer(child: CustomPaint(painter: _SlotHint(hot: _drag?.slot == sl, radius: g.tileW * 0.13))),
          ));
        }
      }
    }
    // A drawn tile dropped on the rack, waiting for the server.
    if (_ghostSlot != null) {
      out.add(Positioned.fromRect(key: const ValueKey('ghost'), 
        rect: g.slot(_ghostSlot!),
        child: IgnorePointer(child: OkeyTile(tile: _ghostDown ? null : _ghostTile, width: g.tileW, okey: s.okey)),
      ));
    }
    final lift = g.tileH * 0.16;
    final slide = GameMotion.of(context, GameMotion.slide);
    // Upper tier first so the lower tier's shadows fall over it.
    final hand = List<_Tile>.of(s.hand)..sort((a, b) => (shown[_id(a)] ?? 0).compareTo(shown[_id(b)] ?? 0));
    for (final t in hand) {
      final id = _id(t);
      final slot = shown[id];
      if (slot == null) continue;
      final r = g.slot(slot);
      final selected = _sel == id;
      final hidden = _hidden.contains(id);
      out.add(AnimatedPositioned(
        key: ValueKey('t$id'),
        duration: slide,
        curve: GameMotion.curve,
        left: r.left,
        top: r.top - (selected ? lift : 0),
        width: r.width,
        height: r.height,
        child: Opacity(
          opacity: hidden ? 0 : 1,
          child: Semantics(
            button: true,
            selected: selected,
            hint: selected ? l10n.okeyTileHintSelected : l10n.okeyTileHint,
            child: GestureDetector(
              onTap: () {
                setState(() => _sel = selected ? null : id);
                if (!selected) GameSounds.instance.play('tile', volume: 30);
              },
              dragStartBehavior: DragStartBehavior.down,
              onPanStart: (dd) => _dragStart(_Src.rack, dd, g.slot(slot), tile: t),
              onPanUpdate: _dragUpdate,
              onPanEnd: (_) => _dragEnd(),
              onPanCancel: _dragEnd,
              child: OkeyTile(tile: t, width: r.width, okey: s.okey, selected: selected, glow: _fresh == id, shadow: selected ? 2 : 1),
            ),
          ),
        ),
      ));
    }
    return out;
  }

  Widget _floating(_Geo g, _Drag d) {
    final r = (d.pos - d.grab) & d.size;
    return Positioned(
      left: r.left,
      top: r.top,
      width: r.width,
      height: r.height,
      child: IgnorePointer(
        child: Transform.scale(
          scale: 1.08,
          child: OkeyTile(tile: d.src == _Src.pile ? null : d.tile, width: r.width, okey: _s.okey, shadow: 2),
        ),
      ),
    );
  }

  void _history(int seat) {
    final ds = _s.discards.elementAtOrNull(seat) ?? const [];
    showDialog<void>(
      context: context,
      barrierColor: Colors.black.withValues(alpha: 0.5),
      builder: (ctx) => _TableDialog(
        title: seat == _s.you ? l10n.okeyMyDiscards : l10n.okeyTheirDiscards(_name(seat)),
        child: ds.isEmpty
            ? Padding(
                padding: const EdgeInsets.symmetric(vertical: 12),
                child: Text(l10n.okeyNoDiscards, style: const TextStyle(color: GameMat.mutedOnRoom)),
              )
            : Wrap(spacing: 6, runSpacing: 10, children: [for (final t in ds) OkeyTile(tile: t, width: 32, okey: _s.okey)]),
        actions: [_TableButton(label: l10n.commonClose, onTap: () => Navigator.pop(ctx))],
      ),
    );
  }
}

// ------------------------------------------------------------------ pieces

/// A tile in flight between two places, with a little arc; it turns over half way when it
/// goes from face down to face up (or back).
class _FlightView extends StatefulWidget {
  const _FlightView({super.key, required this.flight, required this.from, required this.to, required this.okey});
  final _Flight flight;
  final Rect from, to;
  final _Tile? okey;

  @override
  State<_FlightView> createState() => _FlightViewState();
}

class _FlightViewState extends State<_FlightView> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: widget.flight.duration);

  @override
  void initState() {
    super.initState();
    _c.forward().whenCompleteOrCancel(() {
      if (!widget.flight.done.isCompleted) widget.flight.done.complete();
    });
  }

  @override
  void dispose() {
    _c.dispose();
    if (!widget.flight.done.isCompleted) widget.flight.done.complete();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
        animation: _c,
        builder: (context, _) {
          final f = widget.flight;
          final t = GameMotion.curve.transform(_c.value);
          final r = Rect.lerp(widget.from, widget.to, t)!;
          final dist = (widget.to.center - widget.from.center).distance;
          final up = math.sin(math.pi * t) * dist * f.arc;
          final flips = f.downFrom != f.downTo;
          final down = flips ? (t < 0.5 ? f.downFrom : f.downTo) : f.downFrom;
          final sx = flips ? (math.cos(math.pi * t)).abs().clamp(0.08, 1.0) : 1.0;
          final lift = math.sin(math.pi * t);
          return Positioned(
            left: r.left,
            top: r.top - up,
            width: r.width,
            height: r.height,
            child: IgnorePointer(
              child: Transform(
                alignment: Alignment.center,
                transform: Matrix4.diagonal3Values(sx * (1 + 0.06 * lift), 1 + 0.06 * lift, 1),
                child: OkeyTile(tile: down ? null : f.tile, width: r.width, okey: widget.okey, shadow: 1 + lift),
              ),
            ),
          );
        },
      );
}

/// The wooden rack: walnut back, two shelves the tiles stand on.
class _RackPainter extends CustomPainter {
  _RackPainter({required this.radius, required this.tiers, required this.tileH, required this.ledgeH, required this.padX});
  final double radius, tileH, ledgeH, padX;
  final List<double> tiers;

  @override
  void paint(Canvas canvas, Size size) {
    WoodPainter(radius: radius, seed: 23, groove: false, base: const Color(0xFF684328)).paint(canvas, size);
    for (final top in tiers) {
      // The recess behind the tiles: darker, as if the back slopes away.
      final back = RRect.fromRectAndRadius(Rect.fromLTWH(padX * 0.45, top - tileH * 0.08, size.width - padX * 0.9, tileH * 1.02), Radius.circular(radius * 0.4));
      canvas.drawRRect(
        back,
        Paint()
          ..shader = LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: [Colors.black.withValues(alpha: 0.30), Colors.black.withValues(alpha: 0.12), Colors.black.withValues(alpha: 0.32)],
          ).createShader(back.outerRect),
      );
      // The shelf: a lighter strip with a bright front edge and a shadow under it.
      final y = top + tileH - ledgeH * 0.12;
      final shelf = RRect.fromRectAndRadius(Rect.fromLTWH(padX * 0.3, y, size.width - padX * 0.6, ledgeH), Radius.circular(ledgeH * 0.35));
      canvas.drawRRect(
        shelf.shift(Offset(0, ledgeH * 0.25)),
        Paint()
          ..color = Colors.black.withValues(alpha: 0.45)
          ..maskFilter = MaskFilter.blur(BlurStyle.normal, ledgeH * 0.3),
      );
      canvas.drawRRect(
        shelf,
        Paint()
          ..shader = const LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: [Color(0xFF9A6A43), Color(0xFF7A5132), Color(0xFF51341F)],
            stops: [0, 0.45, 1],
          ).createShader(shelf.outerRect),
      );
      canvas.drawLine(
        Offset(shelf.left + 4, y + 0.8),
        Offset(shelf.right - 4, y + 0.8),
        Paint()
          ..color = Colors.white.withValues(alpha: 0.28)
          ..strokeWidth = 1.1,
      );
    }
    // Outer bevel.
    final r = RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(radius));
    canvas.drawRRect(
      r.deflate(1.2),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2
        ..color = Colors.black.withValues(alpha: 0.35),
    );
  }

  @override
  bool shouldRepaint(_RackPainter o) => o.radius != radius || o.tileH != tileH || o.padX != padX || o.tiers.first != tiers.first;
}

/// A faint ring pressed into the cloth under the pile.
class _FeltMarks extends CustomPainter {
  _FeltMarks({required this.center});
  final Offset center;

  @override
  void paint(Canvas canvas, Size size) {
    final c = Offset(size.width / 2, center.dy);
    final r = math.min(size.width, size.height) * 0.24;
    canvas.drawCircle(
      c,
      r,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2
        ..color = Colors.black.withValues(alpha: 0.12),
    );
    canvas.drawCircle(
      c.translate(0, 1.2),
      r,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = Colors.white.withValues(alpha: 0.05),
    );
    canvas.drawCircle(
      c,
      r * 0.93,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.8
        ..color = GameMat.gold.withValues(alpha: 0.07),
    );
  }

  @override
  bool shouldRepaint(_FeltMarks o) => o.center != center;
}

/// Where a corner's discards lie: a soft darker patch on the cloth; dashed gold when it
/// is a place to drop on.
class _TrayPainter extends CustomPainter {
  _TrayPainter({required this.target, required this.hot, required this.radius, this.dashed = false});
  final bool target, hot, dashed;
  final double radius;

  @override
  void paint(Canvas canvas, Size size) {
    final r = RRect.fromRectAndRadius((Offset.zero & size).inflate(2), Radius.circular(radius));
    canvas.drawRRect(r, Paint()..color = Colors.black.withValues(alpha: hot ? 0.26 : 0.11));
    if (!target) {
      // A faint pressed edge in the cloth where the tiles are put down.
      canvas.drawRRect(
        r.deflate(0.5),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1
          ..color = Colors.white.withValues(alpha: 0.05),
      );
    }
    if (hot) {
      canvas.drawRRect(
        r.inflate(2),
        Paint()
          ..color = GameMat.gold.withValues(alpha: 0.45)
          ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 8),
      );
    }
    if (!target) return;
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = hot ? 2.2 : 1.5
      ..color = GameMat.gold.withValues(alpha: hot ? 1 : 0.75);
    final path = Path()..addRRect(r);
    for (final m in path.computeMetrics()) {
      var d = 0.0;
      while (d < m.length) {
        canvas.drawPath(m.extractPath(d, math.min(d + 6, m.length)), paint);
        d += 10;
      }
    }
  }

  @override
  bool shouldRepaint(_TrayPainter o) => o.target != target || o.hot != hot || o.radius != radius;
}

class _SlotHint extends CustomPainter {
  _SlotHint({required this.hot, required this.radius});
  final bool hot;
  final double radius;

  @override
  void paint(Canvas canvas, Size size) {
    final r = RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(radius));
    canvas.drawRRect(r, Paint()..color = (hot ? GameMat.gold : Colors.white).withValues(alpha: hot ? 0.22 : 0.05));
    canvas.drawRRect(
      r.deflate(0.5),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = hot ? 1.8 : 1
        ..color = (hot ? GameMat.gold : GameMat.cream).withValues(alpha: hot ? 0.95 : 0.22),
    );
  }

  @override
  bool shouldRepaint(_SlotHint o) => o.hot != hot || o.radius != radius;
}

class _CountDisc extends StatelessWidget {
  const _CountDisc({required this.count, required this.active});
  final int count;
  final bool active;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, c) => Container(
          alignment: Alignment.center,
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            gradient: const RadialGradient(colors: [Color(0xFF2A2018), Color(0xFF120C08)]),
            border: Border.all(color: active ? GameMat.gold : GameMat.cream.withValues(alpha: 0.35), width: 1.2),
            boxShadow: const [BoxShadow(color: Color(0x66000000), blurRadius: 4, offset: Offset(0, 2))],
          ),
          child: Text('$count', style: TextStyle(color: active ? GameMat.gold : GameMat.textOnRoom, fontWeight: FontWeight.w800, fontSize: c.maxWidth * 0.48, fontFeatures: tabular, height: 1)),
        ),
      );
}

class _Tag extends StatelessWidget {
  const _Tag({required this.text, this.gold = false});
  final String text;
  final bool gold;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1.5),
        decoration: BoxDecoration(
          color: gold ? GameMat.gold : const Color(0xCC120C08),
          borderRadius: BorderRadius.circular(9),
          boxShadow: const [BoxShadow(color: Color(0x66000000), blurRadius: 4, offset: Offset(0, 1))],
        ),
        child: Text(text, style: TextStyle(color: gold ? const Color(0xFF2A1D0C) : GameMat.textOnRoom, fontSize: 11, fontWeight: FontWeight.w800, height: 1.25)),
      );
}

/// A button that belongs on the table: dark glass with cream text, or gold for the main act.
class _TableButton extends StatefulWidget {
  const _TableButton({required this.label, this.icon, this.onTap, this.primary = false, this.compact = false});
  final String label;
  final IconData? icon;
  final VoidCallback? onTap;
  final bool primary, compact;

  @override
  State<_TableButton> createState() => _TableButtonState();
}

class _TableButtonState extends State<_TableButton> {
  bool _hover = false, _down = false;

  @override
  Widget build(BuildContext context) {
    final on = widget.onTap != null;
    final gold = widget.primary && on;
    final fg = gold ? const Color(0xFF2A1D0C) : (on ? GameMat.textOnRoom : GameMat.mutedOnRoom.withValues(alpha: 0.6));
    return Semantics(
      button: true,
      enabled: on,
      label: widget.label,
      child: MouseRegion(
        cursor: on ? SystemMouseCursors.click : SystemMouseCursors.basic,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTapDown: on ? (_) => setState(() => _down = true) : null,
          onTapUp: on ? (_) => setState(() => _down = false) : null,
          onTapCancel: () => setState(() => _down = false),
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 120),
            height: 40, // a comfortable touch target (karar 0048)
            padding: EdgeInsets.symmetric(horizontal: widget.compact ? 12 : 16),
            transform: Matrix4.translationValues(0, _down ? 1 : 0, 0),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(10),
              gradient: gold
                  ? LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [_hover ? const Color(0xFFFFD877) : const Color(0xFFF7CF6A), const Color(0xFFD9A62E)])
                  : null,
              color: gold ? null : (_hover && on ? const Color(0x80000000) : const Color(0x66000000)),
              border: Border.all(color: gold ? const Color(0xFFFFE6A3) : (on ? GameMat.gold.withValues(alpha: 0.45) : GameMat.glassBorder)),
              boxShadow: on ? const [BoxShadow(color: Color(0x59000000), blurRadius: 6, offset: Offset(0, 2))] : null,
            ),
            child: Row(mainAxisSize: MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.center, children: [
              if (widget.icon != null) ...[Icon(widget.icon, size: widget.compact ? 15 : 17, color: fg), const SizedBox(width: 6)],
              Text(widget.label, style: TextStyle(color: fg, fontWeight: FontWeight.w800, fontSize: widget.compact ? 13 : 14)),
            ]),
          ),
        ),
      ),
    );
  }
}

/// "Seri diz · Çift diz · Sayı" in one glass bar (or a column on a wide table).
class _SortButtons extends StatelessWidget {
  const _SortButtons({required this.onSort, required this.compact, required this.vertical, this.iconsOnly = false});
  final void Function(RackSort) onSort;
  final bool compact, vertical, iconsOnly;

  @override
  Widget build(BuildContext context) {
    final items = [
      (RackSort.series, l10n.okeySortSeries, Icons.view_week_rounded, l10n.okeySortSeriesSub),
      (RackSort.pairs, l10n.okeySortPairs, Icons.copy_all_rounded, l10n.okeySortPairsSub),
      (RackSort.numbers, compact ? l10n.okeySortNum : l10n.okeySortNumLong, Icons.format_list_numbered_rounded, l10n.okeySortNumSub),
    ];
    if (vertical) {
      return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        for (final (i, it) in items.indexed) ...[
          if (i > 0) const SizedBox(height: 8),
          Tooltip(message: it.$4, child: _TableButton(label: it.$2, icon: it.$3, onTap: () => onSort(it.$1))),
        ],
      ]);
    }
    return Container(
      height: compact ? 32 : 36,
      decoration: BoxDecoration(color: const Color(0x66000000), borderRadius: BorderRadius.circular(10), border: Border.all(color: GameMat.gold.withValues(alpha: 0.3))),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        for (final (i, it) in items.indexed) ...[
          if (i > 0) Container(width: 1, height: 18, color: GameMat.glassBorder),
          Tooltip(
            message: it.$4,
            child: Semantics(
              button: true,
              label: it.$2,
              child: InkWell(
                borderRadius: BorderRadius.circular(10),
                onTap: () => onSort(it.$1),
                child: Padding(
                  padding: EdgeInsets.symmetric(horizontal: iconsOnly ? 11 : (compact ? 8 : 13)),
                  child: Row(mainAxisSize: MainAxisSize.min, children: [
                    Icon(it.$3, size: compact ? 15 : 16, color: GameMat.cream),
                    if (!iconsOnly) ...[
                      SizedBox(width: compact ? 4 : 6),
                      Text(it.$2, style: TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w700, fontSize: compact ? 12 : 13.5)),
                    ],
                  ]),
                ),
              ),
            ),
          ),
        ],
      ]),
    );
  }
}

/// A dark, walnut-edged dialog in the room's style.
class _TableDialog extends StatelessWidget {
  const _TableDialog({required this.title, required this.child, required this.actions});
  final String title;
  final Widget child;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) => Dialog(
        backgroundColor: Colors.transparent,
        elevation: 0,
        insetPadding: const EdgeInsets.all(20),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 420),
          child: Container(
            padding: const EdgeInsets.fromLTRB(22, 20, 22, 16),
            decoration: BoxDecoration(
              gradient: const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFF2A1D14), Color(0xFF17100B)]),
              borderRadius: BorderRadius.circular(18),
              border: Border.all(color: GameMat.gold.withValues(alpha: 0.35)),
              boxShadow: tableShadow,
            ),
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(title, style: const TextStyle(color: GameMat.textOnRoom, fontSize: 18, fontWeight: FontWeight.w800)),
              const SizedBox(height: 14),
              child,
              const SizedBox(height: 18),
              Row(mainAxisAlignment: MainAxisAlignment.end, children: [
                for (final (i, a) in actions.indexed) ...[if (i > 0) const SizedBox(width: 10), a],
              ]),
            ]),
          ),
        ),
      );
}

class _FinishDialog extends StatelessWidget {
  const _FinishDialog({required this.tile, required this.okey});
  final _Tile tile;
  final _Tile? okey;

  @override
  Widget build(BuildContext context) => _TableDialog(
        title: l10n.okeyFinishTitle,
        actions: [
          _TableButton(label: l10n.commonCancel, onTap: () => Navigator.pop(context, false)),
          _TableButton(label: l10n.commonFinish, icon: Icons.flag_rounded, primary: true, onTap: () => Navigator.pop(context, true)),
        ],
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          OkeyTile(tile: tile, width: 46, okey: okey),
          const SizedBox(width: 16),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text.rich(
                TextSpan(children: [
                  // The tile's name is bold wherever the language puts it.
                  for (final (i, part) in l10n.okeyFinishBody('\u0001').split('\u0001').indexed) ...[
                    if (i > 0) TextSpan(text: okeyTileName(tile, okey: okey), style: const TextStyle(fontWeight: FontWeight.w800, color: GameMat.gold)),
                    TextSpan(text: part),
                  ],
                ]),
                style: const TextStyle(color: GameMat.textOnRoom, fontSize: 14.5, height: 1.4),
              ),
              const SizedBox(height: 8),
              Text(
                l10n.okeyFinishRule,
                style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 13, height: 1.45),
              ),
            ]),
          ),
        ]),
      );
}
