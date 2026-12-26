// 101 okey (karar 0048 §E; docs/OYUN-TASARIM.md §10). The okey table's materials (felt,
// walnut, ivory tiles, the two-tier rack) with what 101 needs on top: the runs, sets and
// pairs laid on the cloth, a counter of what my rack's groups are worth (101 to open, or
// five pairs), adding a tile to a meld on the table (işlemek) and the score sheet of the
// hands. Groups are what stands together on my rack: tiles side by side form a group, a
// gap ends it — the same way people sort a real ıstaka.
// Table rules (karar 0050 §D) when the table has them: a chosen real tile can take an okey
// off a meld (the meld glows blue), the indicator's twin can be shown in the first turn,
// partners' totals are added up (eşli), and the opening bar rises (katlamalı).

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart' show DragStartBehavior;
import 'package:flutter/material.dart';

import 'game_kit.dart';
import 'game_okey_rack.dart';
import 'game_okey_tile.dart';
import 'game_screen.dart' show MoveFn;
import '../l10n/l10n.dart';

typedef _Tile = Map<String, dynamic>;

int _id(_Tile t) => (t['id'] as num).toInt();

/// What a tile is: null for the wild okey, else (colour, number); a false joker is the
/// okey's own face.
(int, int)? _eff(_Tile t, _Tile? okey) {
  final oc = (okey?['c'] as num?)?.toInt() ?? -1, on = (okey?['n'] as num?)?.toInt() ?? -1;
  if (t['fake'] == true) return (oc, on);
  final c = (t['c'] as num?)?.toInt() ?? 0, n = (t['n'] as num?)?.toInt() ?? 0;
  if (c == oc && n == on) return null;
  return (c, n);
}

/// A group on my rack read as a run or a set (the more valuable), as the server does.
({String kind, int value})? okey101Group(List<_Tile> tiles, _Tile? okey) {
  if (tiles.length < 3) return null;
  final wild = tiles.where((t) => _eff(t, okey) == null).length;
  final real = [for (final t in tiles) if (_eff(t, okey) != null) _eff(t, okey)!];
  if (real.isEmpty) return null;
  ({String kind, int value})? best;
  final n = real.first.$2;
  final colours = real.map((r) => r.$1).toSet();
  if (tiles.length <= 4 && real.every((r) => r.$2 == n) && colours.length == real.length) {
    best = (kind: 'set', value: n * tiles.length);
  }
  real.sort((a, b) => a.$2.compareTo(b.$2));
  final c = real.first.$1;
  final distinct = real.map((r) => r.$2).toSet().length == real.length;
  if (real.every((r) => r.$1 == c) && distinct) {
    final lo = real.first.$2, hi = real.last.$2;
    final gaps = (hi - lo + 1) - real.length;
    if (gaps <= wild) {
      final extra = wild - gaps;
      final hi2 = math.min(13, hi + extra);
      final lo2 = lo - (extra - (hi2 - hi));
      if (lo2 >= 1) {
        var v = 0;
        for (var x = lo2; x <= hi2; x++) {
          v += x;
        }
        if (best == null || v > best.value) best = (kind: 'run', value: v);
      }
    }
  }
  return best;
}

bool okey101Pair(List<_Tile> tiles, _Tile? okey) {
  if (tiles.length != 2) return false;
  final a = _eff(tiles[0], okey), b = _eff(tiles[1], okey);
  return a == null || b == null || a == b;
}

/// Could this tile be added to that meld on the table?
bool okey101Fits(Map<String, dynamic> meld, _Tile t, _Tile? okey) {
  final kind = meld['kind'];
  final tiles = [for (final x in (meld['tiles'] as List? ?? const [])) (x as Map).cast<String, dynamic>()];
  if (tiles.isEmpty || kind == 'pair') return false;
  (int, int) face(_Tile x) => ((x['as']?['c'] as num?)?.toInt() ?? 0, (x['as']?['n'] as num?)?.toInt() ?? 0);
  final f = _eff(t, okey);
  if (kind == 'set') {
    if (tiles.length >= 4) return false;
    final n = face(tiles.first).$2;
    return f == null || (f.$2 == n && !tiles.any((x) => face(x).$1 == f.$1));
  }
  final c = face(tiles.first).$1, lo = face(tiles.first).$2, hi = face(tiles.last).$2;
  if (f == null) return lo > 1 || hi < 13;
  return f.$1 == c && ((f.$2 == hi + 1 && hi < 13) || (f.$2 == lo - 1 && lo > 1));
}

/// Could this real tile take the okey's place in that meld (okeyi gerçek taşla değiştirme)?
bool okey101Swaps(Map<String, dynamic> meld, _Tile t, _Tile? okey) {
  final kind = meld['kind'];
  final tiles = [for (final x in (meld['tiles'] as List? ?? const [])) (x as Map).cast<String, dynamic>()];
  if (tiles.isEmpty || kind == 'pair') return false;
  final f = _eff(t, okey);
  if (f == null) return false;
  (int, int) face(_Tile x) => ((x['as']?['c'] as num?)?.toInt() ?? 0, (x['as']?['n'] as num?)?.toInt() ?? 0);
  final wild = [for (final x in tiles) if (_eff(x, okey) == null) x];
  if (wild.isEmpty) return false;
  if (kind == 'run') return wild.any((x) => face(x) == f);
  final n = face(tiles.first).$2;
  return f.$2 == n && !tiles.any((x) => _eff(x, okey) != null && face(x).$1 == f.$1);
}

class _S {
  _S(Map<String, dynamic> t)
      : g = (t['game'] as Map?)?.cast<String, dynamic>() ?? const {},
        you = (t['you'] as num?)?.toInt(),
        status = t['status'] as String? ?? 'playing',
        seats = (t['seats'] as List? ?? const []).map((x) => x as String?).toList(),
        outcome = t['outcome'] as Map?;
  final Map<String, dynamic> g;
  final int? you;
  final String status;
  final List<String?> seats;
  final Map? outcome;

  List<_Tile> get hand => [for (final x in (g['hand'] as List? ?? const [])) (x as Map).cast<String, dynamic>()];
  Set<int> get handIds => {for (final t in hand) _id(t)};
  _Tile? get okey => (g['okey'] as Map?)?.cast<String, dynamic>();
  _Tile? get indicator => (g['indicator'] as Map?)?.cast<String, dynamic>();
  int get pile => (g['pile'] as num?)?.toInt() ?? 0;
  int get turn => (g['turn'] as num?)?.toInt() ?? 0;
  String get phase => g['phase'] as String? ?? 'draw';
  int get n => seats.length;
  int get me => you ?? 0;
  int get left => n == 0 ? 0 : (me + n - 1) % n;
  bool get playing => status == 'playing';
  bool get myTurn => you != null && playing && turn == you && phase != 'hand_end';
  List<List<_Tile>> get discards => [for (final d in (g['discards'] as List? ?? const [])) [for (final x in (d as List)) (x as Map).cast<String, dynamic>()]];
  List<Map<String, dynamic>> get melds => [for (final m in (g['melds'] as List? ?? const [])) (m as Map).cast<String, dynamic>()];
  List<String?> get opened => [for (final o in (g['opened'] as List? ?? const [])) o as String?];
  String? get myOpened => you == null ? null : opened.elementAtOrNull(you!);
  bool get openedNow => g['opened_now'] == true;
  int? get fromLeft => (g['from_left'] as num?)?.toInt();
  List<int> get totals => [for (final x in (g['totals'] as List? ?? const [])) (x as num).toInt()];
  List<int> get penalties => [for (final x in (g['penalties'] as List? ?? const [])) (x as num).toInt()];
  List<List<int>> get past => [for (final h in (g['past'] as List? ?? const [])) [for (final x in (h as List)) (x as num).toInt()]];
  int get handNo => (g['hand_no'] as num?)?.toInt() ?? 1;
  int get hands => (g['hands'] as num?)?.toInt() ?? 1;
  Map<String, dynamic>? get lastHand => (g['last_hand'] as Map?)?.cast<String, dynamic>();
  String name(int s) => seats.elementAtOrNull(s) ?? l10n.replayPlayerN(s + 1);
  Map get rules => (g['rules'] as Map?) ?? const {};
  bool get team => rules['team'] == true;
  List<int>? get teamTotals => (g['team_totals'] as List?)?.map((x) => (x as num).toInt()).toList();
  int? get swapped => (g['swapped'] as num?)?.toInt();
  bool get canShow => g['can_show'] == true;
  Set<int> get shown => {for (final x in (g['indicator_shown'] as List? ?? const [])) (x as num).toInt()};
  List<int> get bonus => [for (final x in (g['bonus'] as List? ?? const [])) (x as num).toInt()];

  /// My tiles that are the indicator's twin and not shown yet.
  List<_Tile> get showable {
    final ind = indicator;
    if (!canShow || ind == null) return const [];
    return [for (final t in hand) if (t['c'] == ind['c'] && t['n'] == ind['n'] && t['fake'] != true && !shown.contains(_id(t))) t];
  }

  /// "Eşin" for the partner across at an eşli table.
  String who(int s) => s == you ? l10n.youSubject : (team && you != null && s == (you! + 2) % 4 ? l10n.o101Partner(name(s)) : name(s));
}

class Okey101Board extends StatefulWidget {
  const Okey101Board({super.key, required this.t, required this.move});
  final Map<String, dynamic> t;
  final MoveFn move;

  @override
  State<Okey101Board> createState() => _Okey101BoardState();
}

class _Okey101BoardState extends State<Okey101Board> {
  Slots _pos = {};
  int _cols = 15;
  int _tiers = 2;
  int? _sel;
  bool _busy = false;
  bool _arrange = true;

  /// Groups on the rack left out of the next "Aç / Diz" (by their first tile's id).
  final Set<int> _skip = {};
  int _handNo = 0;
  int? _dragId;
  Offset? _dragPos;
  int? _dragSlot;
  int? _dragMeld;
  bool _overTray = false;
  final _key = GlobalKey();
  Timer? _tick;

  _S get _s => _S(widget.t);

  @override
  void initState() {
    super.initState();
    _handNo = _s.handNo;
    // The pause between hands counts down.
    _tick = Timer.periodic(const Duration(seconds: 1), (_) {
      if (mounted && _s.phase == 'hand_end') setState(() {});
    });
  }

  @override
  void dispose() {
    _tick?.cancel();
    super.dispose();
  }

  @override
  void didUpdateWidget(Okey101Board old) {
    super.didUpdateWidget(old);
    final s = _s;
    if (s.handNo != _handNo) {
      _handNo = s.handNo;
      _pos = {};
      _arrange = true;
      _skip.clear();
      _sel = null;
      _shownEndAt = null;
    }
    final before = _S(old.t);
    if (before.melds.length != s.melds.length || before.pile != s.pile) GameSounds.instance.play('tile', volume: 60);
    if (_sel != null && !s.handIds.contains(_sel)) _sel = null;
  }

  int? _shownEndAt;

  bool get _canDraw => _s.myTurn && _s.phase == 'draw' && !_busy;
  bool get _canPlay => _s.myTurn && _s.phase == 'play' && !_busy;

  Future<bool> _act(Map<String, dynamic> mv) async {
    if (_busy) return false;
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

  /// Groups standing together on my rack, left to right, upper tier first.
  List<List<_Tile>> _segments(Slots pos) {
    final byId = {for (final t in _s.hand) _id(t): t};
    final at = <int, int>{for (final e in pos.entries) e.value: e.key};
    final out = <List<_Tile>>[];
    for (var tier = 0; tier < _tiers; tier++) {
      var cur = <_Tile>[];
      for (var c = 0; c <= _cols; c++) {
        final id = c < _cols ? at[slotOf(tier, c)] : null;
        if (id != null && byId[id] != null) {
          cur.add(byId[id]!);
        } else if (cur.isNotEmpty) {
          out.add(cur);
          cur = [];
        }
      }
    }
    return out;
  }

  /// What "Aç" / "Diz" would lay now: (groups, as pairs, value, enough to open).
  ({List<List<_Tile>> groups, bool pairs, int value, bool ok}) _plan() {
    final s = _s;
    final segs = _segments(_pos).where((g) => !_skip.contains(_id(g.first))).toList();
    final runs = [for (final g in segs) if (okey101Group(g, s.okey) != null) g];
    final pairs = [for (final g in segs) if (okey101Pair(g, s.okey)) g];
    final value = runs.fold(0, (v, g) => v + okey101Group(g, s.okey)!.value);
    final opened = s.myOpened;
    final rule = (s.g['rule'] as Map?) ?? const {};
    final need = (rule['open'] as num?)?.toInt() ?? 101, needPairs = (rule['pairs'] as num?)?.toInt() ?? 5;
    final asPairs = opened == 'pairs' || (opened == null && value < need && pairs.length >= needPairs);
    final groups = asPairs ? pairs : runs;
    final used = groups.fold(0, (v, g) => v + g.length);
    final keepsOne = used < s.hand.length;
    final ok = groups.isNotEmpty && keepsOne && (opened != null || (asPairs ? pairs.length >= needPairs : value >= need));
    return (groups: groups, pairs: asPairs, value: value, ok: ok);
  }

  Future<void> _meld() async {
    final p = _plan();
    if (!p.ok) return;
    final ok = await _act({
      'meld': [for (final g in p.groups) [for (final t in g) _id(t)]],
    });
    if (ok) GameSounds.instance.play('tile');
  }

  /// Okeyi gerçek taşla değiştirme: the chosen tile goes in, the okey comes to my rack.
  Future<void> _swap(int tile, int meld) async {
    if (!_canPlay) return;
    final ok = await _act({'swap': tile, 'to': meld});
    if (ok) {
      setState(() => _sel = null);
      GameSounds.instance.play('tile');
      if (mounted) showBoardNotice(context, l10n.o101TookOkey);
    }
  }

  /// A tap on a meld: add the tile, take the okey, or ask when both are possible.
  Future<void> _onMeld(int tile, int meld, bool fits, bool swaps) async {
    if (fits && swaps) {
      final pick = await showDialog<String>(
        context: context,
        builder: (ctx) => AlertDialog(
          backgroundColor: const Color(0xFF241A14),
          title: Text(l10n.o101WhatToDo, style: const TextStyle(color: GameMat.textOnRoom)),
          scrollable: true,
          content: Text(l10n.o101AddOrSwap, style: const TextStyle(color: GameMat.mutedOnRoom, height: 1.4)),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
            TextButton(onPressed: () => Navigator.pop(ctx, 'add'), child: Text(l10n.o101Add)),
            FilledButton(onPressed: () => Navigator.pop(ctx, 'swap'), child: Text(l10n.o101TakeOkey)),
          ],
        ),
      );
      if (pick == 'add') await _add(tile, meld);
      if (pick == 'swap') await _swap(tile, meld);
      return;
    }
    if (swaps) return _swap(tile, meld);
    if (fits) return _add(tile, meld);
  }

  Future<void> _add(int tile, int meld) async {
    if (!_canPlay) return;
    final ok = await _act({'add': tile, 'to': meld});
    if (ok) {
      setState(() => _sel = null);
      GameSounds.instance.play('tile');
    }
  }

  Future<void> _discard(int id) async {
    if (!_canPlay) return;
    final s = _s;
    final t = s.hand.firstWhere((x) => _id(x) == id, orElse: () => const {});
    if (t.isEmpty) return;
    // Warn before a discard that costs 101.
    final wild = _eff(t, s.okey) == null;
    final fits = !wild && s.melds.any((m) => okey101Fits(m, t, s.okey));
    final last = s.hand.length == 1;
    final unused = s.fromLeft != null;
    final keptOkey = s.swapped != null && s.swapped != id;
    if (!last && (wild || fits || unused || keptOkey)) {
      final why = wild ? l10n.o101PenaltyWild : (fits ? l10n.o101PenaltyFits : (unused ? l10n.o101PenaltyUnused : l10n.o101PenaltyKept));
      final yes = await showDialog<bool>(
        context: context,
        builder: (ctx) => AlertDialog(
          backgroundColor: const Color(0xFF241A14),
          title: Text(l10n.o101PenaltyTitle, style: const TextStyle(color: GameMat.textOnRoom)),
          scrollable: true,
          content: Text(why, style: const TextStyle(color: GameMat.mutedOnRoom, height: 1.4)),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
            FilledButton(onPressed: () => Navigator.pop(ctx, true), style: FilledButton.styleFrom(backgroundColor: GameMat.danger), child: Text(l10n.okeyDiscardBtn)),
          ],
        ),
      );
      if (yes != true || !mounted) return;
    }
    if (await _act({'discard': id})) {
      setState(() => _sel = null);
      GameSounds.instance.play('tile');
    }
  }

  void _sort(RackSort how) {
    if (_s.hand.isEmpty) return;
    setState(() {
      _sel = null;
      _skip.clear();
      _pos = _arrange101(_s.hand, _s.okey, how, _cols, _tiers);
    });
    GameSounds.instance.play('tile', volume: 55);
  }

  Offset _local(Offset g) {
    final box = _key.currentContext?.findRenderObject() as RenderBox?;
    return box == null ? g : box.globalToLocal(g);
  }

  @override
  Widget build(BuildContext context) {
    final s = _s;
    return LayoutBuilder(builder: (context, c) {
      final w = c.maxWidth, h = c.maxHeight.isFinite ? c.maxHeight : 640.0;
      final phone = w < 600;
      // 22 tiles and room for gaps: three tiers on an upright phone, one long tier on a
      // phone on its side (any low, wide board, also beside a notch), two elsewhere.
      final short = h < 420 && w >= 420 && w > h * 1.3;
      final tierN = short ? 1 : (phone ? 3 : 2);
      final cols = short ? (w / 25).floor().clamp(26, 32) : (phone ? 11 : (w < 900 ? 15 : 17));
      if (cols != _cols || tierN != _tiers) {
        _pos = reflow(_pos, cols, tiers: tierN);
        _cols = cols;
        _tiers = tierN;
      }
      _pos = reconcile(_pos, s.handIds, _cols, tiers: _tiers);
      if (_arrange && s.hand.isNotEmpty) {
        _arrange = false;
        _pos = reconcile(_arrange101(s.hand, s.okey, RackSort.series, _cols, _tiers), s.handIds, _cols, tiers: _tiers);
      }
      const m = 4.0;
      final padX = phone ? 6.0 : 12.0;
      var slotW = math.min((w - 2 * m - 2 * padX) / _cols, 56.0);
      slotW = math.min(slotW, h * (short ? 0.2 : 0.36) / (_tiers + 0.5) / OkeyTile.ratio);
      final tileW = slotW * 0.93, tileH = tileW * OkeyTile.ratio;
      final ledge = tileH * 0.17;
      final step = tileH + ledge + tileH * 0.05;
      final rackH = s.you == null ? 0.0 : tileH * 0.14 + _tiers * step + tileH * 0.1;
      final rackW = slotW * _cols + 2 * padX;
      final rack = Rect.fromLTWH((w - rackW) / 2, h - m - rackH, rackW, rackH);
      final tiers = [for (var k = 0; k < _tiers; k++) rack.top + tileH * 0.14 + k * step];
      Rect slotRect(int sl) => Rect.fromLTWH(rack.left + padX + colOf(sl) * slotW + (slotW - tileW) / 2, tiers[tierOf(sl).clamp(0, _tiers - 1)], tileW, tileH);
      int? slotAt(Offset p) {
        if (!rack.inflate(tileH * 0.3).contains(p)) return null;
        final col = ((p.dx - rack.left - padX) / slotW).floor().clamp(0, _cols - 1);
        var t = 0;
        while (t < _tiers - 1 && p.dy >= tiers[t + 1] - ledge * 0.5) {
          t++;
        }
        return slotOf(t, col);
      }

      final barH = s.you == null ? 0.0 : (short ? 36.0 : 44.0);
      final table = Rect.fromLTRB(m, m, w - m, (s.you == null ? h - m : rack.top - barH - 6));
      final shown = _dragId != null && _dragSlot != null ? placeAt(_pos, _dragId!, _dragSlot!, _cols, tiers: _tiers) : _pos;
      final kids = <Widget>[
        Positioned.fromRect(rect: table, child: _felt(s, phone, table.size, side: short || table.height < 200)),
        if (s.you != null) ...[
          Positioned(left: m, right: m, top: rack.top - barH - 4, height: barH, child: _bar(s, phone)),
          Positioned.fromRect(rect: rack, child: _rackBack(rack, tiers, tileH, ledge, padX, slotAt)),
          ..._groupBadges(s, shown, slotRect, tileH),
          ..._tiles(s, shown, slotRect, slotAt, tileW, tileH),
          if (_dragId != null && _dragPos != null)
            Positioned(
              left: _dragPos!.dx - tileW / 2,
              top: _dragPos!.dy - tileH / 2,
              child: IgnorePointer(child: Transform.scale(scale: 1.08, child: OkeyTile(tile: s.hand.firstWhere((t) => _id(t) == _dragId, orElse: () => const {'id': -1}), width: tileW, okey: s.okey, shadow: 2))),
            ),
        ],
      ];
      return Stack(key: _key, clipBehavior: Clip.none, children: kids);
    });
  }

  // ---------------------------------------------------------------- the table

  final Map<int, GlobalKey> _meldKeys = {};

  /// The cloth. [side]: a low, wide table (a phone on its side): the pile, the discards and
  /// the hand's info stand in columns at the ends, so the melds get the whole height.
  Widget _felt(_S s, bool phone, Size size, {bool side = false}) {
    final low = size.height < 240;
    final melds = s.melds;
    final sel = _sel == null ? null : s.hand.where((t) => _id(t) == _sel).firstOrNull;
    final canAdd = _canPlay && s.myOpened != null && !s.openedNow;
    final canSwap = canAdd && s.rules['swap'] == true && s.swapped == null;
    final caption = TextStyle(color: GameMat.cream.withValues(alpha: 0.75), fontSize: phone ? 10.5 : 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.3, fontFeatures: tabular);
    final ctW = side ? 24.0 : (low ? 22.0 : (phone ? 28.0 : 36.0));
    final left = s.discards.elementAtOrNull(s.left) ?? const [];
    final mine = s.discards.elementAtOrNull(s.me) ?? const [];
    final takeLeft = _canDraw && left.isNotEmpty;
    final oc = ((s.okey?['c'] as num?)?.toInt() ?? 0).clamp(0, 3);

    // Captions over the tiles shrink rather than widen the row (longer languages).
    Widget cap(String text) => ConstrainedBox(
          constraints: BoxConstraints(maxWidth: ctW * (phone ? 1.9 : 2.6)),
          child: FittedBox(fit: BoxFit.scaleDown, child: Text(text, maxLines: 1, style: caption)),
        );

    Widget pileBox() => GestureDetector(
          onTap: _canDraw ? () => _act({'draw': 'pile'}) : null,
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            cap(l10n.okeyDeck(s.pile)),
            const SizedBox(height: 4),
            _glow(on: _canDraw, child: OkeyTile(tile: null, width: ctW)),
          ]),
        );

    Widget stack(String label, List<_Tile> d, {bool glow = false, VoidCallback? onTap, bool target = false}) => GestureDetector(
          onTap: onTap,
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            cap(label),
            const SizedBox(height: 4),
            _glow(
              on: glow || (target && _overTray),
              child: d.isEmpty
                  ? Container(
                      width: ctW,
                      height: ctW * OkeyTile.ratio,
                      decoration: BoxDecoration(borderRadius: BorderRadius.circular(6), border: Border.all(color: (target ? GameMat.gold : GameMat.cream).withValues(alpha: target ? 0.6 : 0.25), width: 1.4)),
                      child: target ? Center(child: Text(l10n.okeyDiscardBtn, style: const TextStyle(color: GameMat.gold, fontWeight: FontWeight.w800, fontSize: 12))) : null,
                    )
                  : OkeyTile(tile: d.last, width: ctW, okey: s.okey),
            ),
          ]),
        );

    final fromLeft = stack(l10n.o101FromLeft, left, glow: takeLeft, onTap: takeLeft ? () => _act({'draw': 'left'}) : null);
    final indicator = Column(mainAxisSize: MainAxisSize.min, children: [
      cap(l10n.okeyIndicator),
      const SizedBox(height: 4),
      if (s.indicator != null) OkeyTile(tile: s.indicator, width: ctW, okey: s.okey),
      // Göstergeyi gösterme: in my first turn, with the twin in my hand.
      if (s.showable.isNotEmpty && s.myTurn && !_busy)
        Padding(
          padding: const EdgeInsets.only(top: 4),
          child: Tooltip(
            message: l10n.o101ShowIndicatorTip,
            child: InkWell(
              borderRadius: BorderRadius.circular(8),
              onTap: () => _act({'show': _id(s.showable.first)}),
              child: Container(
                constraints: const BoxConstraints(minHeight: 32),
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                decoration: BoxDecoration(color: GameMat.gold, borderRadius: BorderRadius.circular(8)),
                child: Text(l10n.o101ShowIndicator, style: const TextStyle(color: const Color(0xFF2A1D14), fontWeight: FontWeight.w800, fontSize: 11.5)),
              ),
            ),
          ),
        ),
    ]);
    final info = Column(crossAxisAlignment: side ? CrossAxisAlignment.center : CrossAxisAlignment.end, mainAxisSize: MainAxisSize.min, children: [
      Text(l10n.o101Hand(s.handNo, s.hands), style: TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w800, fontSize: phone ? 13 : 15)),
      if (_ruleNames(s).isNotEmpty && !low && !side)
        Text(_ruleNames(s), maxLines: 1, overflow: TextOverflow.ellipsis, style: caption.copyWith(color: GameMat.gold.withValues(alpha: 0.85))),
      const SizedBox(height: 2),
      Text.rich(
        TextSpan(children: [
          TextSpan(text: '${l10n.okeyJoker} '),
          TextSpan(text: '${okeyColorNames[oc]} ${s.okey?['n'] ?? ''}', style: TextStyle(color: okeyInkOnDark[oc], fontWeight: FontWeight.w800)),
        ]),
        style: caption,
      ),
      const SizedBox(height: 4),
      InkWell(
        borderRadius: BorderRadius.circular(8),
        onTap: () => _scores(s),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
          decoration: BoxDecoration(color: const Color(0x66000000), borderRadius: BorderRadius.circular(8), border: Border.all(color: GameMat.gold.withValues(alpha: 0.35))),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            const Icon(Icons.table_rows_rounded, size: 14, color: GameMat.cream),
            const SizedBox(width: 5),
            Text(phone ? l10n.o101Points : l10n.o101Scoreboard, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w700, fontSize: 12.5)),
          ]),
        ),
      ),
    ]);
    final discard = stack(
      l10n.o101Discards,
      mine,
      target: _canPlay,
      onTap: _canPlay
          ? () {
              if (_sel != null) {
                _discard(_sel!);
              } else {
                showBoardNotice(context, l10n.okeyPickToDiscard);
              }
            }
          : null,
    );
    // The hand's info shrinks rather than overflow on a narrow table.
    final top = Padding(
      padding: EdgeInsets.fromLTRB(phone ? 8 : 14, low ? 4 : (phone ? 6 : 10), phone ? 8 : 14, low ? 0 : 4),
      child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
        fromLeft,
        SizedBox(width: phone ? 10 : 18),
        pileBox(),
        SizedBox(width: phone ? 8 : 14),
        indicator,
        SizedBox(width: phone ? 8 : 14),
        Expanded(child: Align(alignment: AlignmentDirectional.bottomEnd, child: FittedBox(fit: BoxFit.scaleDown, alignment: AlignmentDirectional.bottomEnd, child: info))),
        SizedBox(width: phone ? 10 : 18),
        discard,
      ]),
    );
    // A column at one end of a low table: shrinks to the height it has.
    Widget end(List<Widget> kids) => Padding(
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
          child: FittedBox(
            fit: BoxFit.scaleDown,
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              for (final (i, k) in kids.indexed) ...[if (i > 0) const SizedBox(height: 8), k],
            ]),
          ),
        );

    // The melds on the cloth, each player's together.
    final tw = low ? 16.0 : (phone ? 19.0 : 26.0);
    final byOwner = <int, List<int>>{};
    for (var i = 0; i < melds.length; i++) {
      byOwner.putIfAbsent((melds[i]['owner'] as num?)?.toInt() ?? 0, () => []).add(i);
    }
    final owners = byOwner.keys.toList()..sort((a, b) => ((a - s.me + s.n) % s.n).compareTo((b - s.me + s.n) % s.n));
    Widget meldView(int i) {
      final m = melds[i];
      final tiles = [for (final x in (m['tiles'] as List? ?? const [])) (x as Map).cast<String, dynamic>()];
      final fits = sel != null && canAdd && okey101Fits(m, sel, s.okey);
      final swaps = sel != null && canSwap && okey101Swaps(m, sel, s.okey);
      final hot = _dragMeld == i;
      const swapBlue = Color(0xFF5AA9E6);
      final mark = swaps && !fits ? swapBlue : GameMat.gold;
      return Container(
        key: _meldKeys.putIfAbsent(i, GlobalKey.new),
        child: GestureDetector(
          onTap: fits || swaps ? () => _onMeld(_sel!, i, fits, swaps) : null,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 150),
            padding: const EdgeInsets.all(3),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(7),
              color: fits || swaps ? mark.withValues(alpha: hot ? 0.35 : 0.14) : Colors.transparent,
              border: Border.all(color: fits || swaps ? mark : Colors.transparent, width: 1.5),
            ),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              for (final t in tiles) Padding(padding: const EdgeInsets.only(right: 1), child: OkeyTile(tile: t, width: tw, okey: s.okey, shadow: 0.4)),
            ]),
          ),
        ),
      );
    }

    final body = melds.isEmpty
        ? Center(
            child: Padding(
              padding: EdgeInsets.all(low ? 4 : 16),
              child: Text(
                s.you == null || low ? l10n.o101NobodyOpened : l10n.o101NobodyOpenedHelp,
                textAlign: TextAlign.center,
                style: TextStyle(color: GameMat.cream.withValues(alpha: 0.6), fontSize: phone ? 12 : 13.5, height: 1.4),
              ),
            ),
          )
        : SingleChildScrollView(
            padding: EdgeInsets.symmetric(horizontal: phone ? 8 : 14, vertical: 4),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              for (final o in owners) ...[
                Padding(
                  padding: const EdgeInsets.only(top: 6, bottom: 3),
                  child: Text(
                    '${s.who(o)} · ${s.opened.elementAtOrNull(o) == 'pairs' ? l10n.o101OpenedPairs : l10n.o101OpenedRuns}',
                    style: caption,
                  ),
                ),
                Wrap(spacing: 6, runSpacing: 6, children: [for (final i in byOwner[o]!) meldView(i)]),
              ],
            ]),
          );

    final prompt = _prompt(s);
    final promptText = Padding(
      padding: const EdgeInsets.symmetric(horizontal: 8),
      child: AnimatedSwitcher(
        duration: GameMotion.of(context, GameMotion.turn),
        child: Text(prompt.$1,
            key: ValueKey(prompt.$1),
            maxLines: 2,
            textAlign: TextAlign.center,
            style: TextStyle(color: prompt.$2 ? GameMat.gold : GameMat.textOnRoom.withValues(alpha: 0.8), fontWeight: prompt.$2 ? FontWeight.w800 : FontWeight.w600, fontSize: phone ? 12.5 : 14)),
      ),
    );
    return DecoratedBox(
      decoration: BoxDecoration(borderRadius: BorderRadius.circular(16), boxShadow: tableShadow),
      child: Stack(children: [
        Positioned.fill(child: CustomPaint(painter: WoodPainter(radius: 16, seed: 17))),
        Positioned.fill(
          left: 10,
          top: 10,
          right: 10,
          bottom: 10,
          child: CustomPaint(
            painter: FeltPainter(radius: 8, seed: 9),
            child: side
                ? Row(children: [
                    end([fromLeft, pileBox(), indicator]),
                    Expanded(child: Column(children: [Padding(padding: const EdgeInsets.only(top: 4), child: promptText), Expanded(child: body)])),
                    end([info, discard]),
                  ])
                : Column(children: [top, promptText, Expanded(child: body)]),
          ),
        ),
        if ((s.phase == 'hand_end' || s.status == 'done') && s.lastHand != null) Positioned.fill(
            child: LayoutBuilder(
              // A phone on its side: smaller rather than cut off.
              builder: (context, b) => FittedBox(fit: BoxFit.scaleDown, child: SizedBox(width: b.maxWidth.clamp(300.0, 544.0), child: _handEnd(s, phone))),
            ),
          ),
      ]),
    );
  }

  Widget _glow({required bool on, required Widget child}) => Stack(clipBehavior: Clip.none, children: [
        if (on)
          Positioned(
            left: -5,
            top: -5,
            right: -5,
            bottom: -5,
            child: GoldPulse(
              child: DecoratedBox(
                decoration: BoxDecoration(borderRadius: BorderRadius.circular(8), border: Border.all(color: GameMat.gold, width: 2), boxShadow: [BoxShadow(color: GameMat.gold.withValues(alpha: 0.5), blurRadius: 14)]),
              ),
            ),
          ),
        child,
      ]);

  (String, bool) _prompt(_S s) {
    if (s.status == 'done') return (s.outcome?['reason'] as String? ?? l10n.okeyGameOverShort, true);
    if (s.phase == 'hand_end') return (l10n.okeyHandOver, true);
    if (!s.playing) return ('', false);
    if (s.you == null) return (l10n.okeyWatching(s.name(s.turn)), false);
    if (_canDraw) return (l10n.o101YourTurnDraw, true);
    if (_canPlay) {
      if (s.swapped != null) return (l10n.o101AddKeptOkey, true);
      if (s.fromLeft != null && s.myOpened == null) return (l10n.o101MustOpenLeft, true);
      if (s.fromLeft != null) return (l10n.o101UseLeft, true);
      if (s.myOpened == null) return (l10n.o101OpenThenDiscard, true);
      if (s.openedNow) return (l10n.o101OpenedNow, true);
      return (l10n.o101Arrange, true);
    }
    return (l10n.okeyPlaying(s.name(s.turn)), false);
  }

  /// The table's rules in a line: "Eşli · Katlamalı · Okey değiştirme · Gösterge".
  String _ruleNames(_S s) => [
        if (s.team) l10n.o101RuleTeam,
        if (s.rules['katlama'] == true) l10n.o101RuleDouble,
        if (s.rules['swap'] == true) l10n.o101RuleSwap,
        if (s.rules['indicator'] == true) l10n.okeyIndicator,
      ].join(' · ');

  // ---------------------------------------------------------------- hand end and scores

  Widget _handEnd(_S s, bool phone) {
    final h = s.lastHand!;
    final scores = [for (final x in (h['scores'] as List? ?? const [])) (x as num).toInt()];
    final w = (h['winner'] as num?)?.toInt();
    final hands = [for (final x in (h['hands'] as List? ?? const [])) [for (final t in (x as List)) (t as Map).cast<String, dynamic>()]];
    _shownEndAt ??= DateTime.now().millisecondsSinceEpoch;
    final left = s.status == 'done' ? 0 : math.max(0, (((s.g['next_in'] as num?)?.toInt() ?? 9000) - (DateTime.now().millisecondsSinceEpoch - _shownEndAt!)) ~/ 1000);
    return Container(
      margin: const EdgeInsets.all(12),
      constraints: const BoxConstraints(maxWidth: 520),
      padding: const EdgeInsets.fromLTRB(16, 14, 16, 12),
      decoration: BoxDecoration(
        gradient: const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xF22A1D14), Color(0xF217100B)]),
        borderRadius: BorderRadius.circular(16),
        border: Border.all(color: GameMat.gold.withValues(alpha: 0.4)),
        boxShadow: tableShadow,
      ),
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(l10n.okeyHandReason(h['hand'], h['reason']), style: const TextStyle(color: GameMat.gold, fontWeight: FontWeight.w800, fontSize: 16)),
        if (w != null) Text(l10n.replayFinished(w == s.you ? l10n.youSubject : s.name(w)), style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w600)),
        const SizedBox(height: 10),
        for (var i = 0; i < s.n; i++)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Row(children: [
              SizedBox(width: phone ? 78 : 110, child: Text(i == s.you ? l10n.youSubject : s.name(i), maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: i == w ? GameMat.gold : GameMat.textOnRoom, fontWeight: FontWeight.w700))),
              Expanded(
                child: SizedBox(
                  height: phone ? 22 : 28,
                  child: ListView(scrollDirection: Axis.horizontal, children: [
                    for (final t in hands.elementAtOrNull(i) ?? const <_Tile>[]) Padding(padding: const EdgeInsets.only(right: 1), child: OkeyTile(tile: t, width: phone ? 15 : 19, okey: s.okey, shadow: 0)),
                  ]),
                ),
              ),
              SizedBox(
                width: 64,
                child: Text('${scores.elementAtOrNull(i) ?? 0}', textAlign: TextAlign.right, style: TextStyle(color: (scores.elementAtOrNull(i) ?? 0) < 0 ? const Color(0xFF7CE0A3) : GameMat.textOnRoom, fontWeight: FontWeight.w800, fontFeatures: tabular)),
              ),
              SizedBox(width: 64, child: Text('${s.totals.elementAtOrNull(i) ?? 0}', textAlign: TextAlign.right, style: const TextStyle(color: GameMat.mutedOnRoom, fontFeatures: tabular))),
            ]),
          ),
        const SizedBox(height: 6),
        if (s.team && s.teamTotals != null)
          Padding(
            padding: const EdgeInsets.only(bottom: 4),
            child: Text(
              l10n.o101Teams(s.name(0), s.name(2), s.teamTotals![0], s.name(1), s.name(3), s.teamTotals![1]),
              maxLines: 2,
              style: const TextStyle(color: GameMat.gold, fontWeight: FontWeight.w700, fontSize: 12.5, fontFeatures: tabular),
            ),
          ),
        Row(children: [
          Expanded(child: Text(s.status == 'done' ? (s.team ? l10n.o101OverTeam : l10n.o101Over) : l10n.o101NextHandIn(left), style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12.5))),
          Text(l10n.okeyHandTotal, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 11.5)),
        ]),
      ]),
    );
  }

  void _scores(_S s) {
    showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: const Color(0xFF241A14),
        title: Text(l10n.o101Scoreboard, style: const TextStyle(color: GameMat.textOnRoom)),
        content: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: DataTable(
            headingTextStyle: const TextStyle(color: GameMat.gold, fontWeight: FontWeight.w800),
            dataTextStyle: const TextStyle(color: GameMat.textOnRoom, fontFeatures: tabular),
            columns: [DataColumn(label: Text(l10n.o101ColHand)), for (var i = 0; i < s.n; i++) DataColumn(numeric: true, label: Text(i == s.you ? l10n.youSubject : s.name(i)))],
            rows: [
              for (final (k, h) in s.past.indexed) DataRow(cells: [DataCell(Text('${k + 1}')), for (var i = 0; i < s.n; i++) DataCell(Text('${h.elementAtOrNull(i) ?? 0}'))]),
              if (s.phase != 'hand_end' && s.status == 'playing')
                DataRow(cells: [DataCell(Text(l10n.o101PenaltyRow(s.handNo))), for (var i = 0; i < s.n; i++) DataCell(Text('${s.penalties.elementAtOrNull(i) ?? 0}'))]),
              if (s.phase != 'hand_end' && s.status == 'playing' && s.bonus.any((b) => b != 0))
                DataRow(cells: [DataCell(Text(l10n.o101IndicatorRow(s.handNo))), for (var i = 0; i < s.n; i++) DataCell(Text('${s.bonus.elementAtOrNull(i) ?? 0}'))]),
              DataRow(cells: [
                DataCell(Text(l10n.cardTotal, style: const TextStyle(fontWeight: FontWeight.w800))),
                for (var i = 0; i < s.n; i++) DataCell(Text('${s.totals.elementAtOrNull(i) ?? 0}', style: const TextStyle(fontWeight: FontWeight.w800))),
              ]),
              if (s.team && s.teamTotals != null)
                DataRow(cells: [
                  DataCell(Text(l10n.o101Team, style: const TextStyle(fontWeight: FontWeight.w800, color: GameMat.gold))),
                  for (var i = 0; i < s.n; i++) DataCell(Text('${s.teamTotals![i % 2]}', style: const TextStyle(fontWeight: FontWeight.w800, color: GameMat.gold))),
                ]),
            ],
          ),
        ),
        actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonClose))],
      ),
    );
  }

  // ---------------------------------------------------------------- my rack

  Widget _bar(_S s, bool phone) {
    final p = _plan();
    final opened = s.myOpened;
    final rule = (s.g['rule'] as Map?) ?? const {};
    final need = (rule['open'] as num?)?.toInt() ?? 101;
    final needPairs = (rule['pairs'] as num?)?.toInt() ?? 5;
    final info = opened == null
        ? (p.pairs ? l10n.o101Pairs('${p.groups.length}${needPairs > 5 ? ' / $needPairs' : ''}') : l10n.o101SetsOf(p.value, need))
        : (opened == 'pairs' ? l10n.o101OpenedPairsYou : l10n.o101OpenedRunsYou);
    final label = opened == null ? (p.pairs ? l10n.o101OpenPairs : '${l10n.o101Open}${p.value > 0 ? ' · ${p.value}' : ''}') : l10n.o101LayDown;
    return Row(children: [
      _SortBar(onSort: _sort, compact: phone),
      const SizedBox(width: 8),
      Expanded(
        flex: 2,
        child: Text(info,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(color: p.ok && opened == null ? GameMat.gold : GameMat.mutedOnRoom, fontWeight: FontWeight.w700, fontSize: phone ? 12 : 13.5, fontFeatures: tabular)),
      ),
      const SizedBox(width: 6),
      // The buttons shrink before they leave the screen (small phones, longer languages).
      Expanded(
        flex: 3,
        child: Align(
          alignment: AlignmentDirectional.centerEnd,
          child: FittedBox(
            fit: BoxFit.scaleDown,
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              _Btn(label: label, icon: Icons.playlist_add_check_rounded, primary: p.ok && _canPlay, compact: phone, onTap: _canPlay && p.ok ? _meld : null),
              const SizedBox(width: 6),
              _Btn(label: l10n.okeyDiscardBtn, icon: Icons.south_east_rounded, compact: phone, onTap: _canPlay && _sel != null ? () => _discard(_sel!) : null),
            ]),
          ),
        ),
      ),
    ]);
  }

  Widget _rackBack(Rect rack, List<double> tiers, double tileH, double ledge, double padX, int? Function(Offset) slotAt) => GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTapUp: (u) {
          final sel = _sel;
          if (sel == null) return;
          final slot = slotAt(_local(u.globalPosition));
          if (slot != null) setState(() => _pos = placeAt(_pos, sel, slot, _cols, tiers: _tiers));
        },
        child: DecoratedBox(
          decoration: BoxDecoration(borderRadius: BorderRadius.circular(tileH * 0.2), boxShadow: const [BoxShadow(color: Color(0x99000000), blurRadius: 26, offset: Offset(0, 14))]),
          child: CustomPaint(painter: _RackPainter(radius: tileH * 0.2, tiers: [for (final t in tiers) t - rack.top], tileH: tileH, ledge: ledge, padX: padX)),
        ),
      );

  /// Under each group on the rack: what it is worth; tap to leave it out of "Aç / Diz".
  List<Widget> _groupBadges(_S s, Slots shown, Rect Function(int) slotRect, double tileH) {
    final out = <Widget>[];
    if (_dragId != null) return out;
    final at = <int, int>{for (final e in shown.entries) e.key: e.value};
    for (final g in _segments(shown)) {
      final grp = okey101Group(g, s.okey);
      final pair = okey101Pair(g, s.okey);
      if (grp == null && !pair) continue;
      final first = slotRect(at[_id(g.first)]!), last = slotRect(at[_id(g.last)]!);
      final off = _skip.contains(_id(g.first));
      final text = grp != null ? '${grp.kind == 'run' ? l10n.o101Run : l10n.o101Group} ${grp.value}' : l10n.o101Pair;
      out.add(Positioned(
        left: first.left,
        width: last.right - first.left,
        top: first.bottom + 1,
        height: 13,
        child: GestureDetector(
          onTap: () => setState(() => off ? _skip.remove(_id(g.first)) : _skip.add(_id(g.first))),
          child: Center(
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 5),
              decoration: BoxDecoration(color: off ? const Color(0x99000000) : GameMat.gold.withValues(alpha: 0.9), borderRadius: BorderRadius.circular(6)),
              child: Text(text,
                  maxLines: 1,
                  style: TextStyle(fontSize: 9.5, height: 1.3, fontWeight: FontWeight.w800, color: off ? GameMat.mutedOnRoom : const Color(0xFF2A1D0C), decoration: off ? TextDecoration.lineThrough : null)),
            ),
          ),
        ),
      ));
    }
    return out;
  }

  List<Widget> _tiles(_S s, Slots shown, Rect Function(int) slotRect, int? Function(Offset) slotAt, double tileW, double tileH) {
    final out = <Widget>[];
    final slide = GameMotion.of(context, GameMotion.slide);
    final lift = tileH * 0.16;
    final hand = List<_Tile>.of(s.hand)..sort((a, b) => (shown[_id(a)] ?? 0).compareTo(shown[_id(b)] ?? 0));
    for (final t in hand) {
      final id = _id(t);
      final slot = shown[id];
      if (slot == null) continue;
      final r = slotRect(slot);
      final selected = _sel == id;
      final fromLeft = s.fromLeft == id;
      out.add(AnimatedPositioned(
        key: ValueKey('t$id'),
        duration: slide,
        curve: GameMotion.curve,
        left: r.left,
        top: r.top - (selected ? lift : 0),
        width: r.width,
        height: r.height,
        child: Opacity(
          opacity: _dragId == id ? 0 : 1,
          child: GestureDetector(
            onTap: () {
              setState(() => _sel = selected ? null : id);
              if (!selected) GameSounds.instance.play('tile', volume: 30);
            },
            dragStartBehavior: DragStartBehavior.down,
            onPanStart: (d) => setState(() {
              _dragId = id;
              _sel = id;
              _dragPos = _local(d.globalPosition);
            }),
            onPanUpdate: (d) {
              final p = _local(d.globalPosition);
              setState(() {
                _dragPos = p;
                _dragSlot = slotAt(p);
                _dragMeld = _meldAt(d.globalPosition, t);
                _overTray = _dragSlot == null && _dragMeld == null && _canPlay && p.dy < slotRect(slotOf(0, 0)).top - 50;
              });
            },
            onPanEnd: (_) => _drop(id),
            onPanCancel: () => _drop(id),
            child: OkeyTile(tile: t, width: r.width, okey: s.okey, selected: selected, glow: fromLeft, shadow: selected ? 2 : 1),
          ),
        ),
      ));
    }
    return out;
  }

  int? _meldAt(Offset global, _Tile t) {
    final s = _s;
    if (!_canPlay || s.myOpened == null || s.openedNow) return null;
    for (final e in _meldKeys.entries) {
      if (e.key >= s.melds.length) continue;
      final box = e.value.currentContext?.findRenderObject() as RenderBox?;
      if (box == null || !box.attached) continue;
      final r = box.localToGlobal(Offset.zero) & box.size;
      if (r.inflate(6).contains(global) && okey101Fits(s.melds[e.key], t, s.okey)) return e.key;
    }
    return null;
  }

  void _drop(int id) {
    final slot = _dragSlot, meld = _dragMeld, tray = _overTray;
    setState(() {
      _dragId = null;
      _dragPos = null;
      _dragSlot = null;
      _dragMeld = null;
      _overTray = false;
      if (slot != null) _pos = placeAt(_pos, id, slot, _cols, tiers: _tiers);
    });
    if (meld != null) {
      _add(id, meld);
    } else if (tray) {
      _discard(id);
    }
  }
}

/// Sorts a 101 hand on the rack: the runs and sets (or pairs) that 101 counts, each
/// followed by a gap, a group never split between tiers; the loose tiles after them by
/// colour, packed. Falls back to the okey arrangement when it does not fit.
Slots _arrange101(List<_Tile> hand, _Tile? okey, RackSort how, int cols, int tiers) {
  final wild = [for (final t in hand) if (_eff(t, okey) == null) t];
  var pool = [for (final t in hand) if (_eff(t, okey) != null) t];
  int c(_Tile t) => _eff(t, okey)!.$1;
  int n(_Tile t) => _eff(t, okey)!.$2;
  final groups = <List<_Tile>>[];
  List<List<_Tile>> runs(List<_Tile> from) {
    final out = <List<_Tile>>[];
    final left = List<_Tile>.of(from);
    for (var col = 0; col < 4; col++) {
      while (true) {
        final byN = <int, _Tile>{};
        for (final t in left) {
          if (c(t) == col) byN.putIfAbsent(n(t), () => t);
        }
        List<_Tile>? best;
        for (var start = 1; start <= 11; start++) {
          final r = <_Tile>[];
          for (var k = start; k <= 13 && byN.containsKey(k); k++) {
            r.add(byN[k]!);
          }
          if (r.length >= 3 && (best == null || r.length > best.length)) best = r;
        }
        if (best == null) break;
        out.add(best);
        for (final t in best) {
          left.remove(t);
        }
      }
    }
    return out;
  }

  List<List<_Tile>> sets(List<_Tile> from) {
    final out = <List<_Tile>>[];
    final left = List<_Tile>.of(from);
    for (var k = 13; k >= 1; k--) {
      final byC = <int, _Tile>{};
      for (final t in left) {
        if (n(t) == k) byC.putIfAbsent(c(t), () => t);
      }
      if (byC.length >= 3) {
        out.add(byC.values.toList());
        for (final t in byC.values) {
          left.remove(t);
        }
      }
    }
    return out;
  }

  List<_Tile> minus(List<_Tile> from, List<List<_Tile>> gs) {
    final used = {for (final g in gs) for (final t in g) _id(t)};
    return [for (final t in from) if (!used.contains(_id(t))) t];
  }

  if (how == RackSort.pairs) {
    final byFace = <String, List<_Tile>>{};
    for (final t in pool) {
      byFace.putIfAbsent('${c(t)}-${n(t)}', () => []).add(t);
    }
    for (final l in byFace.values) {
      while (l.length >= 2) {
        groups.add([l.removeAt(0), l.removeAt(0)]);
      }
    }
  } else {
    final a1 = runs(pool), a2 = sets(minus(pool, a1));
    final b1 = sets(pool), b2 = runs(minus(pool, b1));
    int used(List<List<_Tile>> g) => g.fold(0, (s, x) => s + x.length);
    groups.addAll(used(a1) + used(a2) >= used(b1) + used(b2) ? [...a1, ...a2] : [...b1, ...b2]);
  }
  pool = minus(pool, groups)..sort((x, y) => c(x) != c(y) ? c(x).compareTo(c(y)) : n(x).compareTo(n(y)));
  final loose = [...pool, ...wild];
  final out = <int, int>{};
  var tier = 0, col = 0;
  for (final g in groups) {
    if (col > 0) col++;
    if (col + g.length > cols) {
      tier++;
      col = 0;
    }
    if (tier >= tiers) return arrange([for (final t in hand) RackPiece.of(t, okey)], cols, how, tiers: tiers);
    for (final t in g) {
      out[_id(t)] = slotOf(tier, col++);
    }
  }
  if (col > 0 && loose.isNotEmpty) col++;
  for (final t in loose) {
    if (col >= cols) {
      tier++;
      col = 0;
    }
    if (tier >= tiers) return arrange([for (final t in hand) RackPiece.of(t, okey)], cols, how, tiers: tiers);
    out[_id(t)] = slotOf(tier, col++);
  }
  return out;
}

class _RackPainter extends CustomPainter {
  _RackPainter({required this.radius, required this.tiers, required this.tileH, required this.ledge, required this.padX});
  final double radius, tileH, ledge, padX;
  final List<double> tiers;

  @override
  void paint(Canvas canvas, Size size) {
    WoodPainter(radius: radius, seed: 23, groove: false, base: const Color(0xFF684328)).paint(canvas, size);
    for (final top in tiers) {
      final back = RRect.fromRectAndRadius(Rect.fromLTWH(padX * 0.45, top - tileH * 0.08, size.width - padX * 0.9, tileH * 1.02), Radius.circular(radius * 0.4));
      canvas.drawRRect(back, Paint()..color = Colors.black.withValues(alpha: 0.22));
      final y = top + tileH - ledge * 0.12;
      final shelf = RRect.fromRectAndRadius(Rect.fromLTWH(padX * 0.3, y, size.width - padX * 0.6, ledge), Radius.circular(ledge * 0.35));
      canvas.drawRRect(shelf.shift(Offset(0, ledge * 0.25)), Paint()
        ..color = Colors.black.withValues(alpha: 0.45)
        ..maskFilter = MaskFilter.blur(BlurStyle.normal, ledge * 0.3));
      canvas.drawRRect(
        shelf,
        Paint()..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFF9A6A43), Color(0xFF7A5132), Color(0xFF51341F)], stops: [0, 0.45, 1]).createShader(shelf.outerRect),
      );
    }
  }

  @override
  bool shouldRepaint(_RackPainter o) => o.radius != radius || o.tileH != tileH || o.padX != padX || o.tiers.first != tiers.first;
}

class _Btn extends StatelessWidget {
  const _Btn({required this.label, this.icon, this.onTap, this.primary = false, this.compact = false});
  final String label;
  final IconData? icon;
  final VoidCallback? onTap;
  final bool primary, compact;

  @override
  Widget build(BuildContext context) {
    final on = onTap != null;
    final gold = primary && on;
    final fg = gold ? const Color(0xFF2A1D0C) : (on ? GameMat.textOnRoom : GameMat.mutedOnRoom.withValues(alpha: 0.6));
    return Semantics(
      button: true,
      enabled: on,
      label: label,
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          borderRadius: BorderRadius.circular(10),
          onTap: onTap,
          child: Container(
            height: 40,
            padding: EdgeInsets.symmetric(horizontal: compact ? 10 : 16),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(10),
              gradient: gold ? const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFFF7CF6A), Color(0xFFD9A62E)]) : null,
              color: gold ? null : const Color(0x66000000),
              border: Border.all(color: gold ? const Color(0xFFFFE6A3) : (on ? GameMat.gold.withValues(alpha: 0.45) : GameMat.glassBorder)),
            ),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              if (icon != null) ...[Icon(icon, size: compact ? 15 : 17, color: fg), const SizedBox(width: 5)],
              Text(label, style: TextStyle(color: fg, fontWeight: FontWeight.w800, fontSize: compact ? 12.5 : 14)),
            ]),
          ),
        ),
      ),
    );
  }
}

class _SortBar extends StatelessWidget {
  const _SortBar({required this.onSort, required this.compact});
  final void Function(RackSort) onSort;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final items = [
      (RackSort.series, l10n.o101Run, Icons.view_week_rounded, l10n.okeySortSeriesSub),
      (RackSort.pairs, l10n.o101Pair, Icons.copy_all_rounded, l10n.okeySortPairsSub),
    ];
    return Container(
      height: 40,
      decoration: BoxDecoration(color: const Color(0x66000000), borderRadius: BorderRadius.circular(10), border: Border.all(color: GameMat.gold.withValues(alpha: 0.3))),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        for (final (i, it) in items.indexed) ...[
          if (i > 0) Container(width: 1, height: 18, color: GameMat.glassBorder),
          Tooltip(
            message: it.$4,
            child: InkWell(
              borderRadius: BorderRadius.circular(10),
              onTap: () => onSort(it.$1),
              child: Padding(
                padding: EdgeInsets.symmetric(horizontal: compact ? 9 : 13),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  Icon(it.$3, size: 16, color: GameMat.cream),
                  if (!compact) ...[const SizedBox(width: 6), Text(it.$2, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w700, fontSize: 13.5))],
                ]),
              ),
            ),
          ),
        ],
      ]),
    );
  }
}

/// The lobby card's picture: a run laid on the cloth and a rack corner.
class Okey101Preview extends StatelessWidget {
  const Okey101Preview({super.key});

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
        child: LayoutBuilder(builder: (context, c) {
          final w = c.maxWidth.isFinite ? c.maxWidth : 300.0;
          final tw = (w / 13).clamp(14.0, 30.0);
          Widget row(List<(int, int)> ts) => Row(mainAxisSize: MainAxisSize.min, children: [
                for (final (k, t) in ts.indexed) Padding(padding: const EdgeInsets.only(right: 1.5), child: OkeyTile(tile: {'id': k, 'c': t.$1, 'n': t.$2}, width: tw, shadow: 0.6)),
              ]);
          return FittedBox(
            fit: BoxFit.scaleDown,
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              Row(mainAxisSize: MainAxisSize.min, children: [
                row(const [(3, 9), (3, 10), (3, 11), (3, 12)]),
                SizedBox(width: tw * 0.6),
                row(const [(1, 7), (2, 7), (0, 7)]),
              ]),
              SizedBox(height: tw * 0.4),
              Row(mainAxisSize: MainAxisSize.min, children: [
                row(const [(2, 4), (2, 5), (2, 6)]),
                SizedBox(width: tw * 0.6),
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                  decoration: BoxDecoration(color: GameMat.gold, borderRadius: BorderRadius.circular(8)),
                  child: Text('101', style: TextStyle(color: const Color(0xFF2A1D0C), fontWeight: FontWeight.w900, fontSize: tw * 0.6)),
                ),
              ]),
            ]),
          );
        }),
      );
}
