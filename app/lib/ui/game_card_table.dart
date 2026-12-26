// The card table for pişti, batak and King (karar 0048; docs/OYUN-TASARIM.md §10). A
// green felt table in a walnut rim: my hand fanned along the bottom (sorted, the cards I
// may play lifted, the others dimmed), the others' hands as backs at the top and sides,
// the trick (or pişti's pile and deck) in the middle. Everything that happens comes from
// the server's public log; the board plays the entries one by one — cards dealt, a card
// flying from its seat, a trick swept to its winner, a bid balloon — so the computer
// players' quick moves are seen at a human pace. Panels over the felt ask for a bid, a
// trump, King's contract, and show the score of a finished hand.

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart' show Ticker;

import 'game_cards.dart';
import 'game_kit.dart';
import 'game_room.dart' show Ticking, asInt, seatsOf, botsOf;
import 'game_screen.dart' show MoveFn, showMoveError;
import '../l10n/l10n.dart';

typedef _Ev = Map<String, dynamic>;

int? _cardId(Object? x) => x is Map ? asInt(x['id']) : null;
List<int> _ids(Object? x) => [if (x is List) for (final c in x) if (_cardId(c) != null) _cardId(c)!];
List<int> _ints(Object? x) => [if (x is List) for (final v in x) v is num ? v.toInt() : 0];

/// Cards in each hand as a server sends them, bounded to a deck (0..52) and at most
/// [maxCardSeats] seats: the counts size lists, widgets and deal animations.
List<int> _cardCounts(Object? x) => [for (final c in _ints(x).take(maxCardSeats)) c.clamp(0, 52)];

/// The most seats a card table draws counts for.
const maxCardSeats = 8;

/// For tests: what [CardView.counts] makes of a server's counts.
@visibleForTesting
List<int> debugCardCounts(Object? x) => _cardCounts(x);

/// King's contracts: key → (name, what it costs).
Map<String, (String, String)> get kingContracts => {
  'el': (l10n.kingEl, l10n.kingElSub),
  'kupa': (l10n.kingKupa, l10n.kingKupaSub),
  'erkek': (l10n.kingErkek, l10n.kingErkekSub),
  'kiz': (l10n.kingKiz, l10n.kingKizSub),
  'rifki': (l10n.kingRifki, l10n.kingRifkiSub),
  'soniki': (l10n.kingSoniki, l10n.kingSonikiSub),
};

String kingContractName(String key, int? trump) => key == 'koz' ? '${l10n.kingTrump}${trump == null ? '' : ' (${suitNames[trump].toLowerCase()})'}' : (kingContracts[key]?.$1 ?? key);

/// "151 sayıya · 4 kişi, eşli", "İhaleli · tekli · 8 el", "20 el" for a table's options.
String? cardOptionsLabel(Map<String, dynamic> t) {
  final o = (t['options'] as Map?)?.cast<String, dynamic>() ?? const {};
  return switch (t['kind']) {
    'pisti' => '${l10n.optPistiTarget(o['target'] ?? 101)} · ${asInt(o['players']) == 4 ? l10n.optPisti4 : l10n.optPisti2}',
    'batak' => '${o['mode'] == 'koz' ? l10n.optKozBatak : l10n.optBidding} · ${o['pairs'] == true ? l10n.optTeams : l10n.optSolo} · ${l10n.optHands(asInt(o['hands']) ?? 8)}',
    'king' => l10n.optHands(20),
    // Okey with several hands; 101 okey's hands and table rules (karar 0050 §D).
    'okey' => (asInt(o['hands']) ?? 1) > 1 ? l10n.optHands(asInt(o['hands']) ?? 1) : null,
    'okey101' => [
        l10n.optHands(asInt(o['hands']) ?? 3),
        if (o['team'] == true) l10n.optTeams,
        if (o['swap'] == true) l10n.optSwap,
        if (o['katlama'] == true) l10n.optDouble,
        if (o['indicator'] == true) l10n.optIndicator,
      ].join(' · '),
    _ => null,
  };
}

/// The line under a player's name on the plate: cards taken, tricks, bid, points.
String? cardPlateText(Map<String, dynamic> t, int seat) {
  final v = CardView(t);
  final g = v.g;
  if (g.isEmpty) return null;
  // Partners (batak and pişti for four) are told apart on the plate.
  final mate = v.teams && v.you != null && seat == (v.me + 2) % 4 ? '${l10n.plPartner} · ' : '';
  switch (v.kind) {
    case 'pisti':
      final sd = v.side(seat);
      final taken = _ints(g['taken']).elementAtOrNull(sd) ?? 0;
      final p = _ints(g['pisti_count']).elementAtOrNull(sd) ?? 0;
      return '$mate${l10n.plCards(taken)}${p > 0 ? ' · ${l10n.plPisti(p)}' : ''}';
    case 'batak':
      final tricks = _ints(g['tricks']).elementAtOrNull(seat) ?? 0;
      final parts = [l10n.plTricks(tricks)];
      if (g['mode'] == 'koz') {
        final say = (g['says'] as List<dynamic>? ?? const []).elementAtOrNull(seat);
        if (say != null) parts.add(l10n.plSays(say));
      } else {
        final call = (g['calls'] as List<dynamic>? ?? const []).elementAtOrNull(seat);
        if (asInt(g['declarer']) == seat) {
          parts.add(l10n.plBid(g['contract']));
        } else if (v.phase == 'bid' && call != null) {
          parts.add(call == 'pass' ? l10n.batakPassLower : l10n.plBid(call));
        }
      }
      final total = _ints(g['scores']).elementAtOrNull(v.side(seat));
      if (total != null) parts.add(l10n.gPoints(total));
      return mate + parts.join(' · ');
    case 'king':
      final tricks = _ints(g['tricks']).elementAtOrNull(seat) ?? 0;
      final pts = _ints(g['hand_points']).elementAtOrNull(seat) ?? 0;
      final total = _ints(g['scores']).elementAtOrNull(seat) ?? 0;
      String num(int x) => x < 0 ? '−${-x}' : '$x';
      return l10n.plKingLine(l10n.plTricks(tricks), pts != 0 ? ' · ${pts > 0 ? '+' : ''}${num(pts)}' : '', num(total));
  }
  return null;
}

/// The view of a card table, read once per build.
class CardView {
  CardView(this.t) : g = (t['game'] as Map?)?.cast<String, dynamic>() ?? const <String, dynamic>{};
  final Map<String, dynamic> t;
  final Map<String, dynamic> g;

  String get kind => t['kind'] as String? ?? '';
  List<String?> get seats => seatsOf(t);
  List<bool> get bots => botsOf(t);
  int get n => seats.length;
  int? get you => asInt(t['you']);
  int get me => you ?? 0;
  bool get replay => t['replay'] == true;
  bool get playing => t['status'] == 'playing';
  String get phase => g['phase'] as String? ?? 'play';
  int? get turn => asInt(g['turn']);
  bool get myTurn => playing && you != null && asInt(t['turn']) == you && phase != 'scored';
  List<int> get hand => _ids(g['hand']);
  List<List<int>>? get hands => (g['hands'] as List<dynamic>?)?.map(_ids).toList();
  List<int> get counts => _cardCounts(g['counts']);
  Set<int> get legal => {..._ints(g['legal'])};
  bool get teams => g['teams'] == true;
  int side(int s) => teams ? s % 2 : s;
  int get seq => asInt(g['seq']) ?? 0;
  List<_Ev> get log => [for (final e in (g['log'] as List<dynamic>? ?? const [])) (e as Map).cast<String, dynamic>()];
  int? get trump => asInt(g['trump']);
  String name(int? s) => s == null ? '' : (seats.elementAtOrNull(s) ?? l10n.replayPlayerN(s + 1));

  /// "Deniz ve Kerem" for a partnership, the name alone otherwise.
  String sideName(int sd) {
    if (!teams) return name(sd);
    return l10n.inboxWhoTwo(name(sd), name(sd + 2));
  }

  /// The trick (batak, King) or pişti's pile as (seat, card or null when face down).
  List<(int, int?)> get center {
    if (kind == 'pisti') {
      return [for (final c in (g['pile'] as List<dynamic>? ?? const [])) (-1, _cardId(c))];
    }
    return [for (final x in (g['trick'] as List<dynamic>? ?? const [])) (asInt((x as Map)['seat']) ?? 0, _cardId(x['card']))];
  }
}

// ------------------------------------------------------------------ geometry

enum _Pos { bottom, right, top, left }

class _Geo {
  _Geo(this.size, this.n, this.kind) {
    final w = size.width, h = size.height;
    phone = w < 600;
    short = h < 430 && w > h;
    rim = (math.min(w, h) * 0.018).clamp(6.0, 14.0);
    table = (Offset.zero & size).deflate(2);
    felt = table.deflate(rim);
    if (short) {
      cw = (h * 0.2).clamp(42.0, 78.0);
    } else if (phone) {
      // Pişti holds four cards: they can be big.
      cw = kind == 'pisti' ? math.min(w * 0.2, h * 0.145).clamp(44.0, 84.0) : (w * 0.155).clamp(44.0, 66.0);
    } else {
      cw = math.min(w / 10.5, h / 5.6).clamp(54.0, 100.0);
    }
    ch = cw * PlayingCard.ratio;
    lift = ch * 0.13;
    handTop = felt.bottom - ch - (phone || short ? 6 : 12) - (kind == 'pisti' ? 0 : ch * 0.05);
    ow = (cw * (phone ? 0.5 : 0.46)).clamp(20.0, 42.0);
    oh = ow * PlayingCard.ratio;
    ccw = cw * (phone ? 0.92 : 0.86);
    cch = ccw * PlayingCard.ratio;
    cx = felt.center.dx;
    final topBand = felt.top + (phone && !short ? topGap + 2 : 10) + oh;
    // The taken cards lie smaller where room is short; on an upright phone mine have a
    // strip of their own between the deck and my hand.
    taken0 = phone || short ? 0.6 : 0.8;
    final strip = kind == 'pisti' && phone && !short ? cch * taken0 + 26 : 0.0;
    cy = (topBand + handTop - lift - strip) / 2;
  }

  final Size size;
  final int n;
  final String kind;
  late final bool phone, short;
  late final double rim, cw, ch, lift, handTop, ow, oh, ccw, cch, cx, cy;

  /// How large the taken cards are, against the cards in the middle.
  late final double taken0;
  late final Rect table, felt;

  /// On an upright phone the top fan starts below the buttons, and in batak below the bid.
  double get topGap => kind == 'batak' ? 70 : 54;

  _Pos pos(int rel) {
    if (n == 2) return rel == 0 ? _Pos.bottom : _Pos.top;
    return _Pos.values[rel % 4];
  }

  /// Where a seat sits on the felt (its fan's middle).
  Offset anchor(_Pos p) => switch (p) {
        _Pos.bottom => Offset(cx, handTop + ch / 2),
        // On a phone the top fan stays clear of the buttons in the corners.
        _Pos.top => Offset(cx, felt.top + (phone && !short ? topGap : 8) + oh / 2),
        _Pos.right => Offset(felt.right - 8 - oh / 2, short ? cy + 12 : cy),
        _Pos.left => Offset(felt.left + 8 + oh / 2, short ? cy + 12 : cy),
      };

  /// A trick card's place in the middle (its centre).
  Offset slot(_Pos p) {
    final d = cch * 0.36, dx = ccw * 0.74;
    return switch (p) {
      _Pos.bottom => Offset(cx, cy + d),
      _Pos.top => Offset(cx, cy - d),
      _Pos.right => Offset(cx + dx, cy),
      _Pos.left => Offset(cx - dx, cy),
    };
  }

  double handStep(int k) {
    if (k <= 1) return 0;
    final avail = felt.width - (phone ? 12 : 40);
    final open = cw * (k <= 5 ? 1.08 : 0.64);
    return math.min(open, (avail - cw) / (k - 1));
  }

  /// The left edge of hand card i of k.
  double handX(int i, int k) {
    final step = handStep(k);
    final total = cw + step * (k - 1);
    return cx - total / 2 + i * step;
  }

  Offset get pile => Offset(cx + ccw * 0.15, cy);
  Offset get deck => Offset(cx - ccw * 1.35, cy);

  /// Where a side's taken cards lie in pişti: mine at the bottom left, theirs top right.
  Offset taken(bool mine) {
    final half = cch * taken0 / 2;
    if (short && !mine) return Offset(felt.right - 8 - oh - 60, felt.top + 48 + half);
    if (phone && !short) {
      return mine ? Offset(felt.left + 54, handTop - lift - 24 - half) : Offset(felt.right - 54, felt.top + 54 + half);
    }
    if (!mine) return Offset(felt.right - 14 - cch / 2, felt.top + 58 + cch * 0.4);
    // Beside my hand when there is room, else above its left end.
    final handLeft = handX(0, 4);
    return handLeft - felt.left > cch + 30 ? Offset(felt.left + 14 + cch / 2, handTop + ch / 2) : Offset(felt.left + 14 + cch / 2, handTop - lift - cch * 0.5);
  }
}

// ------------------------------------------------------------------ flights

class _Flight {
  _Flight({required this.id, required this.from, required this.to, required this.start, required this.dur, this.fromW = 0, this.toW = 0, this.fromA = 0, this.toA = 0, this.arc = 0, this.onLand, this.fade = false});
  final int? id;
  final Offset from, to;
  final int start, dur;
  final double fromW, toW, fromA, toA, arc;
  final VoidCallback? onLand;
  final bool fade;
  bool landed = false;
}

class _Placed {
  _Placed(this.seat, this.id, this.angle, this.offset);
  final int seat;
  int? id;
  final double angle;
  final Offset offset;
  bool glow = false;
}

class _Balloon {
  _Balloon(this.text, this.until, {this.suit});
  final String text;
  final int until;
  final int? suit;
}

int _now() => DateTime.now().millisecondsSinceEpoch;

/// A small stable tilt for a card on the felt.
double _tilt(int seed, [double max = 0.09]) => ((seed * 7919 % 97) / 97 - 0.5) * 2 * max;

// ------------------------------------------------------------------ the board

class CardTableBoard extends StatefulWidget {
  const CardTableBoard({super.key, required this.t, required this.move});
  final Map<String, dynamic> t;
  final MoveFn move;

  @override
  State<CardTableBoard> createState() => _CardTableBoardState();
}

class _CardTableBoardState extends State<CardTableBoard> with SingleTickerProviderStateMixin {
  late final Ticker _ticker = createTicker((_) => _onTick());
  int _seen = -1, _queuedTo = -1;
  final List<_Ev> _queue = [];
  bool _busy = false;
  Timer? _timer;
  _Geo? _geo;

  // What is on the felt now (it follows the log, a little behind the server).
  List<_Placed> _center = [];
  List<int> _hand = [];
  List<int> _counts = [];
  final List<_Flight> _flights = [];
  final Map<int, _Balloon> _balloons = {};
  (String, int)? _banner;
  int? _preflown, _selected, _hover;
  bool _sortByRank = false;
  bool _sortSet = false;
  int _scoredAt = 0;
  bool _sentNext = false;

  // The contract as far as the felt has shown it (the server is a little ahead).
  int? _shownDeclarer, _shownBid, _shownTrump;
  String? _shownContract;

  CardView get _v => CardView(widget.t);

  @override
  void initState() {
    super.initState();
    _seen = -1;
    _absorb();
  }

  @override
  void didUpdateWidget(CardTableBoard old) {
    super.didUpdateWidget(old);
    _absorb();
  }

  @override
  void dispose() {
    _timer?.cancel();
    _ticker.dispose();
    super.dispose();
  }

  // ---------------------------------------------------------------- the log

  /// Takes the new log entries of the view into the queue (or catches up at once).
  void _absorb() {
    final v = _v;
    if (!_sortSet) {
      _sortSet = true;
      _sortByRank = v.kind == 'pisti';
    }
    final seq = v.seq;
    if (_seen < 0 || seq < _seen) {
      _jump();
      return;
    }
    final fresh = v.log.where((e) => (asInt(e['n']) ?? 0) > math.max(_seen, _queuedTo)).toList();
    if (fresh.isEmpty) {
      if (!_busy && _queue.isEmpty && _flights.isEmpty) _sync();
      return;
    }
    final first = asInt(fresh.first['n']) ?? 0;
    if (first > math.max(_seen, _queuedTo) + 1 || _queue.length + fresh.length > 40) {
      // Too far behind (the app was away): show the table as it is now.
      _jump();
      return;
    }
    _queue.addAll(fresh);
    _queuedTo = asInt(fresh.last['n']) ?? _queuedTo;
    _pump();
  }

  void _jump() {
    _timer?.cancel();
    _queue.clear();
    _flights.clear();
    _busy = false;
    _preflown = null;
    _seen = _v.seq;
    _queuedTo = _seen;
    _sync();
  }

  /// The felt shows exactly what the server says.
  void _sync() {
    final v = _v;
    final c = v.center;
    final old = {for (final p in _center) p.id: p};
    _center = [
      for (var i = 0; i < c.length; i++)
        old[c[i].$2] != null && c[i].$2 != null
            ? old[c[i].$2]!
            : _Placed(c[i].$1, c[i].$2, _tilt((c[i].$2 ?? i) + i * 13, v.kind == 'pisti' ? 0.22 : 0.07), v.kind == 'pisti' ? Offset(_tilt(i * 31 + 5, 4), _tilt(i * 17 + 3, 4)) : Offset.zero),
    ];
    _hand = v.you != null ? v.hand : (v.hands?.elementAtOrNull(v.me) ?? const []);
    _counts = v.counts;
    _shownDeclarer = asInt(v.g['declarer']);
    final ct = v.g['contract'];
    _shownBid = ct is num ? ct.toInt() : null;
    _shownTrump = v.trump;
    _shownContract = ct is Map ? ct['key'] as String? : null;
    if (v.phase == 'scored' && _now() - _scoredAt > 9000) _scoredAt = _now();
  }

  void _pump() {
    if (_busy) return;
    if (_queue.isEmpty) {
      if (_flights.isEmpty) {
        _sync();
        if (mounted) setState(() {});
      }
      return;
    }
    final e = _queue.removeAt(0);
    _busy = true;
    var wait = _apply(e);
    // Far behind: hurry.
    if (_queue.length > 10) wait = wait ~/ 2;
    if (MediaQuery.maybeDisableAnimationsOf(context) == true) wait = 1;
    if (mounted) setState(() {});
    _timer = Timer(Duration(milliseconds: wait), () {
      if (!mounted) return;
      _busy = false;
      _seen = asInt(e['n']) ?? _seen;
      _pump();
    });
  }

  _Pos _posOf(int seat) => _geo!.pos((seat - _v.me + _v.n) % _v.n);

  void _fly(_Flight f) {
    _flights.add(f);
    if (!_ticker.isActive) _ticker.start();
  }

  void _onTick() {
    if (!mounted) return;
    final now = _now();
    var changed = false;
    for (final f in List.of(_flights)) {
      if (now >= f.start + f.dur && !f.landed) {
        f.landed = true;
        f.onLand?.call();
        _flights.remove(f);
        changed = true;
      }
    }
    _balloons.removeWhere((_, b) => b.until < now);
    if (_banner != null && _banner!.$2 < now) _banner = null;
    if (_flights.isNotEmpty || changed || _balloons.isNotEmpty || _banner != null) {
      setState(() {});
    } else {
      _ticker.stop();
    }
    if (_flights.isEmpty && !_busy && _queue.isEmpty && changed) _pump();
  }

  void _say(int seat, String text, {int? suit, int ms = 1900}) {
    _balloons[seat] = _Balloon(text, _now() + ms, suit: suit);
    if (!_ticker.isActive) _ticker.start();
  }

  /// Plays one log entry on the felt; returns how long to wait before the next.
  int _apply(_Ev e) {
    final g = _geo;
    final v = _v;
    if (g == null) return 0;
    final seat = asInt(e['seat']) ?? 0;
    final bot = seat < v.bots.length && v.bots[seat];
    final mine = seat == v.you;
    final now = _now();
    switch (e['t']) {
      case 'hand':
        _center = [];
        if (v.kind == 'pisti') {
          final pile = (e['pile'] as List<dynamic>? ?? const []);
          _center = [for (var i = 0; i < pile.length; i++) _Placed(-1, _cardId(pile[i]), _tilt(i * 13 + 1, 0.22), Offset(_tilt(i * 31 + 5, 4), _tilt(i * 17 + 3, 4)))];
        }
        _hand = [];
        _counts = List.filled(v.n, 0);
        _sentNext = false;
        _shownDeclarer = null;
        _shownBid = null;
        _shownContract = null;
        _shownTrump = v.g['mode'] == 'koz' ? 0 : null;
        return 250;
      case 'deal':
        final counts = _cardCounts(e['counts']);
        // A later deal is on its way: no need to show this one.
        if (_queue.any((x) => x['t'] == 'deal' || x['t'] == 'hand')) {
          _counts = counts;
          return 0;
        }
        // My cards: the hand now plus what I play later in the queue.
        final later = [for (final x in _queue) if (x['t'] == 'play' && asInt(x['seat']) == v.you) _cardId(x['card'])].whereType<int>();
        final dealt = v.you != null ? [...v.hand, ...later] : (v.hands?.elementAtOrNull(v.me) ?? const <int>[]);
        final from = v.kind == 'pisti' ? g.deck : Offset(g.cx, g.cy);
        final per = counts.isEmpty ? 0 : counts.reduce(math.max);
        final stagger = per > 6 ? 22 : 45;
        var k = 0;
        final myCards = List.of(dealt);
        GameSounds.instance.play('deal', volume: 55);
        for (var round = 0; round < per; round++) {
          for (var s = 0; s < v.n; s++) {
            if (round >= (counts.elementAtOrNull(s) ?? 0)) continue;
            final p = _posOf(s);
            final isMe = s == v.me && (v.you != null || v.hands != null);
            final id = isMe && round < myCards.length ? myCards[round] : null;
            _fly(_Flight(
              id: id,
              from: from,
              to: g.anchor(p),
              start: now + k * stagger,
              dur: 260,
              fromW: g.ccw * 0.8,
              toW: p == _Pos.bottom ? g.cw : g.ow,
              fromA: 0,
              toA: p == _Pos.left || p == _Pos.right ? math.pi / 2 : 0,
              onLand: () {
                if (isMe && id != null) {
                  _hand = [..._hand, id];
                } else if (s < _counts.length) {
                  _counts = [for (var i = 0; i < _counts.length; i++) i == s ? _counts[i] + 1 : _counts[i]];
                } else {
                  _counts = counts;
                }
              },
            ));
            k++;
          }
        }
        return k * stagger + 320;
      case 'play':
        final id = _cardId(e['card']);
        final p = _posOf(seat);
        final pisti = v.kind == 'pisti';
        final to = pisti ? g.pile : g.slot(p);
        final angle = pisti ? _tilt((id ?? 0) + _center.length * 13, 0.22) : _tilt(id ?? 0, 0.07);
        final offset = pisti ? Offset(_tilt(_center.length * 31 + 5, 4), _tilt(_center.length * 17 + 3, 4)) : Offset.zero;
        final placed = _Placed(seat, id, angle, offset);
        final take = e['take'] as Map?;
        void land() {
          _center = [..._center, placed];
          GameSounds.instance.play('card', volume: 70);
        }

        if (_preflown != null && _preflown == id) {
          // My own card is in the air already.
          _preflown = null;
        } else {
          Offset from;
          double fromW;
          if (p == _Pos.bottom && (v.you != null || v.hands != null)) {
            final sorted = _sorted(_hand, v);
            final i = sorted.indexOf(id ?? -1);
            from = i < 0 ? g.anchor(p) : Offset(g.handX(i, sorted.length) + g.cw / 2, g.handTop + g.ch / 2);
            fromW = g.cw;
            _hand = [..._hand]..remove(id);
          } else {
            from = g.anchor(p);
            fromW = g.ow;
            if (seat < _counts.length && _counts[seat] > 0) _counts = [for (var i = 0; i < _counts.length; i++) i == seat ? _counts[i] - 1 : _counts[i]];
          }
          _fly(_Flight(id: id, from: from, to: to + offset, start: now, dur: 280, fromW: fromW, toW: g.ccw, fromA: p == _Pos.left || p == _Pos.right ? math.pi / 2 : 0, toA: angle, arc: 18, onLand: land));
        }
        if (take != null) {
          final pts = asInt(take['pisti']) ?? 0;
          final hidden = _ids(take['hidden']);
          Timer(const Duration(milliseconds: 620), () {
            if (!mounted) return;
            // The face-down cards turn up as they are taken.
            var h = 0;
            for (final c in _center) {
              if (c.id == null && h < hidden.length) c.id = hidden[h++];
            }
            if (pts > 0) {
              _banner = (pts >= 20 ? l10n.pistiBannerJack : l10n.pistiBanner, _now() + 1800);
              GameSounds.instance.play('capture', volume: 80);
            }
            _sweep(g.taken(v.side(seat) == v.side(v.me)), face: false);
          });
          return 620 + 460;
        }
        return mine ? 300 : (bot ? 520 : 420);
      case 'trick':
        final w = seat;
        Timer(const Duration(milliseconds: 700), () {
          if (!mounted) return;
          _sweep(g.anchor(_posOf(w)), face: false, small: true);
        });
        for (final c in _center) {
          c.glow = c.seat == w;
        }
        return 700 + 440;
      case 'sweep':
        Timer(const Duration(milliseconds: 300), () {
          if (!mounted) return;
          _banner = (l10n.pistiSweepTo(v.name(seat)), _now() + 1500);
          _sweep(g.taken(v.side(seat) == v.side(v.me)), face: false);
        });
        return 300 + 480;
      case 'bid':
        _say(seat, '${e['bid']}');
        return mine ? 150 : 650;
      case 'pass':
        _say(seat, l10n.batakSayPass);
        return mine ? 150 : 600;
      case 'say':
        _say(seat, l10n.batakSayBid(e['bid']));
        return mine ? 150 : 650;
      case 'won':
        _shownDeclarer = seat;
        _shownBid = asInt(e['bid']);
        _say(seat, e['forced'] == true ? l10n.batakStuck(e['bid']) : l10n.batakMine(e['bid']), ms: 2200);
        return 500;
      case 'trump':
        _shownTrump = asInt(e['suit']);
        _say(seat, l10n.kingTrump, suit: asInt(e['suit']), ms: 2200);
        return mine ? 200 : 700;
      case 'contract':
        final key = e['contract'] as String? ?? '';
        _shownContract = key;
        _shownTrump = asInt(e['trump']);
        _say(seat, key == 'koz' ? 'Koz' : kingContractName(key, null), suit: key == 'koz' ? asInt(e['trump']) : null, ms: 2400);
        return mine ? 300 : 900;
      case 'scored':
        _scoredAt = _now();
        return 200;
      default:
        return 0;
    }
  }

  /// The cards in the middle fly to `to` (a winner's seat, a taken pile) and are gone.
  void _sweep(Offset to, {required bool face, bool small = false}) {
    final g = _geo;
    if (g == null) return;
    final now = _now();
    final cards = _center;
    _center = [];
    GameSounds.instance.play('sweep', volume: 60);
    for (var i = 0; i < cards.length; i++) {
      final c = cards[i];
      final from = (_v.kind == 'pisti' ? g.pile : (c.seat >= 0 ? g.slot(_posOf(c.seat)) : g.pile)) + c.offset;
      _fly(_Flight(id: face ? c.id : null, from: from, to: to, start: now + i * 25, dur: 360, fromW: g.ccw, toW: small ? g.ow * 0.8 : g.ccw * g.taken0, fromA: c.angle, toA: 0, fade: small));
    }
    if (mounted) setState(() {});
  }

  // ---------------------------------------------------------------- my moves

  List<int> _sorted(List<int> hand, CardView v) {
    final trump = v.trump;
    const order = [0, 1, 3, 2];
    int suitKey(int id) {
      final s = cardSuit(id);
      if (trump != null && s == trump) return -1;
      return order.indexOf(s);
    }

    final h = List.of(hand);
    if (_sortByRank) {
      h.sort((a, b) {
        final r = cardRank(a).compareTo(cardRank(b));
        return r != 0 ? r : order.indexOf(cardSuit(a)).compareTo(order.indexOf(cardSuit(b)));
      });
    } else {
      h.sort((a, b) {
        final s = suitKey(a).compareTo(suitKey(b));
        return s != 0 ? s : cardRank(b).compareTo(cardRank(a));
      });
    }
    return h;
  }

  bool get _idle => !_busy && _queue.isEmpty && _flights.isEmpty;

  Future<void> _play(int id, {required bool touch}) async {
    final v = _v;
    final g = _geo;
    if (g == null || !v.myTurn || v.phase != 'play') return;
    if (!_idle) return;
    final legal = v.legal;
    if (touch && _selected != id) {
      setState(() => _selected = id);
      return;
    }
    _selected = null;
    if (!legal.contains(id)) {
      // The server says why, in words.
      final err = await widget.move({'card': id});
      if (mounted) showMoveError(context, err);
      return;
    }
    final sorted = _sorted(_hand, v);
    final i = sorted.indexOf(id);
    final from = Offset(g.handX(math.max(0, i), sorted.length) + g.cw / 2, g.handTop + g.ch / 2 - g.lift);
    final pisti = v.kind == 'pisti';
    final to = pisti ? g.pile : g.slot(_Pos.bottom);
    final angle = pisti ? _tilt(id + _center.length * 13, 0.22) : _tilt(id, 0.07);
    final offset = pisti ? Offset(_tilt(_center.length * 31 + 5, 4), _tilt(_center.length * 17 + 3, 4)) : Offset.zero;
    final placed = _Placed(v.me, id, angle, offset);
    _preflown = id;
    setState(() => _hand = [..._hand]..remove(id));
    final flight = _Flight(
      id: id,
      from: from,
      to: to + offset,
      start: _now(),
      dur: 240,
      fromW: g.cw,
      toW: g.ccw,
      toA: angle,
      arc: 14,
      onLand: () {
        if (!_center.any((c) => c.id == id)) _center = [..._center, placed];
        GameSounds.instance.play('card', volume: 75);
      },
    );
    _fly(flight);
    final err = await widget.move({'card': id});
    if (!mounted) return;
    if (err != null) {
      _flights.remove(flight);
      _preflown = null;
      _center.removeWhere((c) => c.id == id && c.seat == v.me);
      setState(() => _sync());
      showMoveError(context, err);
    }
  }

  Future<void> _send(Map<String, dynamic> mv) async {
    final err = await widget.move(mv);
    if (mounted) showMoveError(context, err);
  }

  // ---------------------------------------------------------------- build

  @override
  Widget build(BuildContext context) {
    final v = _v;
    return LayoutBuilder(builder: (context, c) {
      final g = _Geo(Size(c.maxWidth, c.maxHeight), v.n, v.kind);
      _geo = g;
      final now = _now();
      final children = <Widget>[
        Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: _TablePainter(g)))),
        ..._others(g, v),
        if (v.kind == 'pisti') ..._pistiPiles(g, v),
        ..._centerCards(g, v),
        ..._handCards(g, v),
        for (final f in _flights)
          if (now >= f.start) _flight(f, now),
        ..._balloonWidgets(g, v),
        if (_banner != null) _bannerWidget(g),
        _infoBar(g, v),
        _tools(g, v),
        if (_idle && _panel(g, v) != null) _panel(g, v)!,
      ];
      return Stack(clipBehavior: Clip.none, children: children);
    });
  }

  Widget _flight(_Flight f, int now) {
    final t = Curves.easeOutCubic.transform(((now - f.start) / f.dur).clamp(0.0, 1.0));
    final w = f.fromW + (f.toW - f.fromW) * t;
    final p = Offset.lerp(f.from, f.to, t)! - Offset(0, math.sin(t * math.pi) * f.arc);
    final a = f.fromA + (f.toA - f.fromA) * t;
    final h = w * PlayingCard.ratio;
    return Positioned(
      left: p.dx - w / 2,
      top: p.dy - h / 2,
      child: IgnorePointer(
        child: Opacity(
          opacity: f.fade ? (1 - t * 0.85) : 1,
          child: Transform.rotate(angle: a, child: PlayingCard(id: f.id, width: w, shadow: 1)),
        ),
      ),
    );
  }

  List<Widget> _others(_Geo g, CardView v) {
    final out = <Widget>[];
    final hands = v.hands;
    for (var s = 0; s < v.n; s++) {
      if (s == v.me) continue;
      final p = _posOf(s);
      final count = s < _counts.length ? _counts[s] : 0;
      if (count == 0) continue;
      final a = g.anchor(p);
      final open = hands?.elementAtOrNull(s);
      final ids = open == null ? List<int?>.filled(count, null) : _sorted(open, v).cast<int?>().take(count).toList();
      final vertical = p == _Pos.left || p == _Pos.right;
      final w = open != null ? g.ow * 1.15 : g.ow;
      final h = w * PlayingCard.ratio;
      final room = vertical ? (g.short ? (g.handTop - g.felt.top) * 0.5 : g.handTop - g.felt.top - 2 * h) : g.felt.width * 0.45;
      final step = math.min(open != null ? w * 0.42 : w * 0.3, ids.length <= 1 ? 0 : (room - h) / (ids.length - 1));
      final total = w + step * (ids.length - 1);
      for (var i = 0; i < ids.length; i++) {
        final along = -total / 2 + i * step;
        final card = PlayingCard(id: ids[i], width: w, shadow: 0.5);
        if (vertical) {
          out.add(Positioned(left: a.dx - h / 2, top: a.dy + along, child: RotatedBox(quarterTurns: p == _Pos.left ? 1 : 3, child: card)));
        } else {
          out.add(Positioned(left: a.dx + along, top: a.dy - h / 2, child: card));
        }
      }
      // The count, on a dark chip at the end of the fan.
      final chip = _Chip(text: '$count', small: true);
      out.add(Positioned(
        left: vertical ? a.dx - 14 : a.dx + total / 2 + 4,
        top: vertical ? a.dy + total / 2 + 4 : a.dy - 11,
        child: chip,
      ));
    }
    return out;
  }

  List<Widget> _pistiPiles(_Geo g, CardView v) {
    final out = <Widget>[];
    final deck = asInt(v.g['deck']) ?? 0;
    if (deck > 0) {
      final layers = (deck / 8).ceil().clamp(1, 6);
      for (var k = 0; k < layers; k++) {
        out.add(Positioned(left: g.deck.dx - g.ccw / 2 - k * 1.2, top: g.deck.dy - g.cch / 2 - k * 1.2, child: PlayingCard(id: null, width: g.ccw, shadow: k == layers - 1 ? 0.7 : 0.2)));
      }
      out.add(Positioned(left: g.deck.dx - 30, width: 60, top: g.deck.dy + g.cch / 2 + 4, child: Center(child: _Chip(text: l10n.plCards(deck), small: true))));
    }
    final taken = _ints(v.g['taken']);
    final pc = _ints(v.g['pisti_count']);
    for (var sd = 0; sd < taken.length; sd++) {
      if (taken[sd] == 0) continue;
      final mine = sd == v.side(v.me);
      final at = g.taken(mine);
      final layers = (taken[sd] / 6).ceil().clamp(1, 5);
      for (var k = 0; k < layers; k++) {
        out.add(Positioned(
          left: at.dx - g.ccw * g.taken0 / 2 - k,
          top: at.dy - g.cch * g.taken0 / 2 - k,
          child: Transform.rotate(angle: 0.25 + k * 0.05, child: PlayingCard(id: null, width: g.ccw * g.taken0, shadow: 0.25)),
        ));
      }
      out.add(Positioned(
        left: at.dx - 50,
        width: 100,
        top: at.dy + g.cch * (g.taken0 / 2 + 0.02) + 2,
        child: Center(child: _Chip(text: '${l10n.plCards(taken[sd])}${(pc.elementAtOrNull(sd) ?? 0) > 0 ? ' · ${l10n.plPisti(pc[sd])}' : ''}', small: true, gold: (pc.elementAtOrNull(sd) ?? 0) > 0)),
      ));
    }
    return out;
  }

  List<Widget> _centerCards(_Geo g, CardView v) {
    final out = <Widget>[];
    final pisti = v.kind == 'pisti';
    for (var i = 0; i < _center.length; i++) {
      final c = _center[i];
      final at = (pisti ? g.pile : g.slot(_posOf(c.seat))) + c.offset;
      out.add(Positioned(
        left: at.dx - g.ccw / 2,
        top: at.dy - g.cch / 2,
        child: Transform.rotate(angle: c.angle, child: PlayingCard(id: c.id, width: g.ccw, shadow: pisti && i < _center.length - 1 ? 0.3 : 0.8, glow: c.glow)),
      ));
    }
    if (pisti && _center.isEmpty && v.playing) {
      out.add(Positioned(
        left: g.pile.dx - g.ccw / 2,
        top: g.pile.dy - g.cch / 2,
        width: g.ccw,
        height: g.cch,
        child: Container(
          decoration: BoxDecoration(borderRadius: BorderRadius.circular(g.ccw * 0.08), border: Border.all(color: Colors.white.withValues(alpha: 0.18), width: 1.5)),
          alignment: Alignment.center,
          child: Text(l10n.cardSeatEmpty, textAlign: TextAlign.center, style: TextStyle(color: Colors.white.withValues(alpha: 0.45), fontSize: 11.5, fontWeight: FontWeight.w700)),
        ),
      ));
    }
    return out;
  }

  List<Widget> _handCards(_Geo g, CardView v) {
    final showFace = v.you != null || v.hands != null;
    final ids = showFace ? _sorted(_hand, v) : <int>[];
    final k = showFace ? ids.length : (v.me < _counts.length ? _counts[v.me] : 0);
    final legal = v.legal;
    final mine = v.myTurn && v.phase == 'play' && _idle;
    final out = <Widget>[];
    final mid = (k - 1) / 2;
    for (var i = 0; i < k; i++) {
      final id = showFace ? ids[i] : null;
      final can = id != null && legal.contains(id);
      final lifted = mine && can;
      final sel = id != null && _selected == id;
      final hov = id != null && _hover == id && mine;
      final arc = k > 6 ? (i - mid) * (i - mid) * g.ch * 0.0022 : 0.0;
      final x = g.handX(i, k);
      final y = g.handTop + arc - (lifted ? g.lift * 0.45 : 0) - (sel ? g.lift * 0.6 : 0) - (hov ? g.lift * 0.35 : 0);
      final card = PlayingCard(id: id, width: g.cw, dim: mine && !can, glow: sel, shadow: lifted ? 1 : 0.6);
      out.add(AnimatedPositioned(
        key: ValueKey('h${id ?? -i - 1}'),
        duration: const Duration(milliseconds: 170),
        curve: Curves.easeOutCubic,
        left: x,
        top: y,
        child: Transform.rotate(
          angle: k > 6 ? (i - mid) * 0.018 : 0,
          child: id == null || v.you == null
              ? card
              : MouseRegion(
                  cursor: mine ? (can ? SystemMouseCursors.click : SystemMouseCursors.forbidden) : MouseCursor.defer,
                  onEnter: (_) => setState(() => _hover = id),
                  onExit: (_) => setState(() => _hover = _hover == id ? null : _hover),
                  child: Listener(
                    onPointerUp: (e) => _play(id, touch: e.kind == PointerDeviceKind.touch),
                    child: GestureDetector(
                      // Touch: drag the card up to play it at once.
                      onVerticalDragEnd: (d) {
                        if ((d.primaryVelocity ?? 0) < -250) _play(id, touch: false);
                      },
                      child: card,
                    ),
                  ),
                ),
        ),
      ));
    }
    if (mine && _selected != null && !g.short) {
      out.add(Positioned(
        left: 0,
        right: 0,
        top: g.handTop - g.lift - 30,
        child: IgnorePointer(child: Center(child: _Chip(text: l10n.cardTapAgain, small: true))),
      ));
    }
    return out;
  }

  List<Widget> _balloonWidgets(_Geo g, CardView v) {
    final out = <Widget>[];
    for (final e in _balloons.entries) {
      final p = _posOf(e.key);
      final a = g.anchor(p);
      final at = switch (p) {
        _Pos.bottom => Offset(a.dx, g.handTop - g.lift - 26),
        _Pos.top => Offset(a.dx, a.dy + g.oh / 2 + 22),
        _Pos.left => Offset(a.dx + g.oh / 2 + 56, a.dy - 40),
        _Pos.right => Offset(a.dx - g.oh / 2 - 56, a.dy - 40),
      };
      out.add(Positioned(
        left: at.dx - 90,
        width: 180,
        top: at.dy - 18,
        child: IgnorePointer(child: Center(child: _BalloonView(text: e.value.text, suit: e.value.suit))),
      ));
    }
    return out;
  }

  Widget _bannerWidget(_Geo g) => Positioned(
        left: 0,
        right: 0,
        top: g.cy - g.cch / 2 - 46,
        child: IgnorePointer(
          child: Center(
            child: TweenAnimationBuilder<double>(
              key: ValueKey(_banner!.$1),
              tween: Tween(begin: 0.6, end: 1),
              duration: const Duration(milliseconds: 380),
              curve: Curves.elasticOut,
              builder: (_, s, child) => Transform.scale(scale: s, child: child),
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 8),
                decoration: BoxDecoration(
                  color: GameMat.gold,
                  borderRadius: BorderRadius.circular(20),
                  boxShadow: [BoxShadow(color: GameMat.gold.withValues(alpha: 0.5), blurRadius: 18)],
                ),
                child: Text(_banner!.$1, style: const TextStyle(color: Color(0xFF2A1D14), fontWeight: FontWeight.w800, fontSize: 17)),
              ),
            ),
          ),
        ),
      );

  /// Top left on the felt: the hand, the contract, the trump, the scores.
  Widget _infoBar(_Geo g, CardView v) {
    final chips = <Widget>[];
    final gg = v.g;
    final hn = asInt(gg['hand_no']) ?? 1;
    switch (v.kind) {
      case 'pisti':
        chips.add(_Chip(text: l10n.chipPistiHand(hn, gg['target'] ?? 101)));
        final scores = _ints(gg['scores']);
        if (scores.isNotEmpty) {
          final mySide = v.side(v.me);
          final parts = [for (var sd = 0; sd < scores.length; sd++) '${sd == mySide && v.you != null ? (v.teams ? l10n.chipUs : l10n.youSubject) : (v.teams ? l10n.chipThem : v.name(sd))}: ${scores[sd]}'];
          chips.add(_Chip(text: parts.join('  ·  '), gold: true));
        }
      case 'batak':
        chips.add(_Chip(text: l10n.chipBatakHand(hn, gg['hands_total'] ?? 8, gg['mode'] == 'koz' ? l10n.optKozBatak : l10n.optBidding, v.teams ? ', ${l10n.optTeams}' : '')));
        final d = _shownDeclarer;
        // The trump first: it is short and shares the first line on a phone.
        if (_shownTrump != null) chips.add(_Chip(text: l10n.kingTrump, suit: _shownTrump, gold: true));
        if (d != null && gg['mode'] != 'koz') chips.add(_Chip(text: l10n.chipBid(_shownBid ?? '', v.name(d))));
      case 'king':
        chips.add(_Chip(text: l10n.chipKingHand(hn)));
        final ct = _shownContract;
        if (ct != null) {
          chips.add(_Chip(text: ct == 'koz' ? l10n.kingTrump : kingContractName(ct, null), suit: ct == 'koz' ? _shownTrump : null, gold: true));
          if (!g.phone && !g.short) chips.add(_Chip(text: l10n.chipChooser(v.name(asInt(gg['chooser'])))));
        }
    }
    return Positioned(
      left: g.felt.left + 8,
      top: g.felt.top + 8,
      // Up to the buttons on the right (about 40 px each).
      width: g.phone && !g.short ? g.felt.width - (v.kind == 'pisti' ? 100 : 142) : g.felt.width * 0.3,
      child: Wrap(spacing: 6, runSpacing: 6, children: chips),
    );
  }

  /// Top right: the score sheet, the last trick, how the hand is sorted.
  Widget _tools(_Geo g, CardView v) {
    final last = v.g['last_trick'] as Map?;
    return Positioned(
      right: g.size.width - g.felt.right + 8,
      top: g.felt.top + 6,
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        if (v.kind != 'pisti')
          _ToolButton(
            icon: Icons.history_rounded,
            tooltip: l10n.cardLastTrick,
            onTap: last == null ? null : () => showLastTrick(context, v),
          ),
        _ToolButton(icon: Icons.table_chart_outlined, tooltip: l10n.o101Scoreboard, onTap: () => showCardScores(context, v)),
        if (v.you != null || v.hands != null)
          _ToolButton(
            icon: _sortByRank ? Icons.format_list_numbered_rounded : Icons.view_week_outlined,
            tooltip: _sortByRank ? l10n.cardSortedRank : l10n.cardSortedSuit,
            onTap: () => setState(() => _sortByRank = !_sortByRank),
          ),
      ]),
    );
  }

  /// A panel over the felt when something other than a card is asked of me, or a hand ended.
  Widget? _panel(_Geo g, CardView v) {
    final phase = v.phase;
    final w = math.min(g.felt.width - 24, g.phone ? 360.0 : 440.0);
    // A phone on its side: the panel is compact, sits over the top of the felt and never
    // covers the hand (it scrolls if it must).
    Widget at(Widget child, {double? width}) => g.short
        ? Positioned(
            left: g.cx - (width ?? w) / 2,
            width: width ?? w,
            top: g.felt.top + 4,
            height: g.handTop - g.felt.top - 8,
            child: _Compact(compact: true, child: Center(child: SingleChildScrollView(child: child))),
          )
        : Positioned(
            left: g.cx - (width ?? w) / 2,
            width: width ?? w,
            bottom: g.size.height - g.handTop + g.lift + 10,
            child: _Compact(compact: false, child: Center(child: child)),
          );
    // Between two hands the felt is empty: the scores may use all of it.
    Widget whole(Widget child, double width) => Positioned(
          left: g.cx - width / 2,
          width: width,
          top: g.felt.top + 4,
          bottom: g.size.height - g.felt.bottom + 4,
          child: _Compact(compact: g.short, child: Center(child: child)),
        );
    if (phase == 'scored' && v.playing) return whole(_ScoredPanel(v: v, since: _scoredAt, sent: _sentNext || (v.g['ready'] as List? ?? const []).contains(v.you), onNext: v.you == null ? null : () {
      setState(() => _sentNext = true);
      _send({'next': true});
    }), math.min(g.felt.width - 16, 520));
    if (!v.playing) return null;
    final who = v.name(asInt(v.t['turn']));
    if (v.myTurn) {
      if (v.kind == 'batak' && phase == 'bid') return at(_BidPanel(v: v, onBid: (n) => _send(n == null ? {'pass': true} : {'bid': n})));
      if (v.kind == 'batak' && phase == 'trump') return at(_TrumpPanel(v: v, hand: _hand, title: l10n.batakPickTrump, onPick: (s) => _send({'trump': s})));
      if (v.kind == 'king' && phase == 'choose') return at(_ContractPanel(v: v, hand: _hand, onPick: (mv) => _send(mv)), width: math.min(g.felt.width - 16, 560));
      return null;
    }
    final text = switch ((v.kind, phase)) {
      ('batak', 'bid') => v.g['mode'] == 'koz' ? l10n.batakThinkSay(who) : l10n.batakThinkBid(who),
      ('batak', 'trump') => l10n.batakChoosingTrump(who),
      ('king', 'choose') => l10n.kingChoosing(who),
      _ => null,
    };
    if (text == null) return null;
    return at(_Chip(text: text));
  }
}

// ------------------------------------------------------------------ the felt

class _TablePainter extends CustomPainter {
  _TablePainter(this.g);
  final _Geo g;

  @override
  void paint(Canvas canvas, Size size) {
    final r = RRect.fromRectAndRadius(g.table, Radius.circular(g.rim * 2.2));
    canvas.drawRRect(r.shift(const Offset(0, 10)), Paint()
      ..color = Colors.black.withValues(alpha: 0.45)
      ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 18));
    canvas.save();
    canvas.translate(g.table.left, g.table.top);
    WoodPainter(radius: g.rim * 2.2, seed: 11).paint(canvas, g.table.size);
    canvas.restore();
    canvas.save();
    canvas.translate(g.felt.left, g.felt.top);
    FeltPainter(radius: g.rim * 1.4, seed: 21).paint(canvas, g.felt.size);
    canvas.restore();
    // A faint ring where the cards are played.
    canvas.drawOval(
      Rect.fromCenter(center: Offset(g.cx, g.cy), width: g.ccw * 3.4, height: g.cch * 1.9),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.2
        ..color = Colors.white.withValues(alpha: 0.06),
    );
  }

  @override
  bool shouldRepaint(_TablePainter o) => o.g.size != g.size;
}

// ------------------------------------------------------------------ small pieces

class _Chip extends StatelessWidget {
  const _Chip({required this.text, this.small = false, this.gold = false, this.suit});
  final String text;
  final bool small, gold;
  final int? suit;

  @override
  Widget build(BuildContext context) => Container(
        padding: EdgeInsets.symmetric(horizontal: small ? 7 : 10, vertical: small ? 2 : 4),
        decoration: BoxDecoration(
          color: const Color(0xC8120D09),
          borderRadius: BorderRadius.circular(12),
          border: Border.all(color: gold ? GameMat.gold.withValues(alpha: 0.6) : GameMat.glassBorder),
        ),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Flexible(
            child: Text(text, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: gold ? GameMat.gold : GameMat.textOnRoom, fontSize: small ? 11 : 12.5, fontWeight: FontWeight.w700, fontFeatures: tabular)),
          ),
          if (suit != null) ...[
            const SizedBox(width: 5),
            Container(
              padding: const EdgeInsets.all(2),
              decoration: BoxDecoration(color: GameMat.ivory, borderRadius: BorderRadius.circular(4)),
              child: SuitIcon(suit!, size: small ? 11 : 13),
            ),
          ],
        ]),
      );
}

class _ToolButton extends StatelessWidget {
  const _ToolButton({required this.icon, required this.tooltip, required this.onTap});
  final IconData icon;
  final String tooltip;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(left: 4),
        child: Tooltip(
          message: tooltip,
          child: Material(
            color: const Color(0xC8120D09),
            shape: const CircleBorder(side: BorderSide(color: GameMat.glassBorder)),
            child: InkWell(
              customBorder: const CircleBorder(),
              onTap: onTap,
              child: SizedBox(width: 40, height: 40, child: Icon(icon, size: 19, color: onTap == null ? GameMat.mutedOnRoom.withValues(alpha: 0.4) : GameMat.textOnRoom)),
            ),
          ),
        ),
      );
}

class _BalloonView extends StatelessWidget {
  const _BalloonView({required this.text, this.suit});
  final String text;
  final int? suit;

  @override
  Widget build(BuildContext context) => TweenAnimationBuilder<double>(
        tween: Tween(begin: 0, end: 1),
        duration: const Duration(milliseconds: 220),
        curve: Curves.easeOutBack,
        builder: (_, s, child) => Transform.scale(scale: 0.7 + 0.3 * s, child: Opacity(opacity: s.clamp(0, 1), child: child)),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
          decoration: BoxDecoration(
            color: GameMat.ivory,
            borderRadius: BorderRadius.circular(14),
            boxShadow: const [BoxShadow(color: Color(0x66000000), blurRadius: 10, offset: Offset(0, 3))],
          ),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Text(text, style: const TextStyle(color: Color(0xFF2A1D14), fontWeight: FontWeight.w800, fontSize: 14)),
            if (suit != null) ...[const SizedBox(width: 6), SuitIcon(suit!, size: 16)],
          ]),
        ),
      );
}

/// Panels and their buttons shrink on a phone on its side.
class _Compact extends InheritedWidget {
  const _Compact({required this.compact, required super.child});
  final bool compact;

  static bool of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<_Compact>()?.compact ?? false;

  @override
  bool updateShouldNotify(_Compact old) => old.compact != compact;
}

/// A glass panel in the middle of the felt.
class _Panel extends StatelessWidget {
  const _Panel({required this.title, this.sub, required this.child, this.fill = false});

  /// The child gives way when the height is short (it scrolls inside).
  final bool fill;
  final String title;
  final String? sub;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final compact = _Compact.of(context);
    return TweenAnimationBuilder<double>(
        tween: Tween(begin: 0, end: 1),
        duration: const Duration(milliseconds: 240),
        curve: Curves.easeOutCubic,
        builder: (_, s, c) => Opacity(opacity: s, child: Transform.translate(offset: Offset(0, 12 * (1 - s)), child: c)),
        child: Container(
          padding: compact ? const EdgeInsets.fromLTRB(10, 6, 10, 8) : const EdgeInsets.fromLTRB(16, 12, 16, 14),
          decoration: BoxDecoration(
            color: const Color(0xEE1A130E),
            borderRadius: BorderRadius.circular(18),
            border: Border.all(color: GameMat.gold.withValues(alpha: 0.35)),
            boxShadow: const [BoxShadow(color: Color(0x99000000), blurRadius: 24, offset: Offset(0, 10))],
          ),
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Text(title, textAlign: TextAlign.center, style: TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w800, fontSize: compact ? 14 : 16)),
            if (sub != null && !compact) ...[
              const SizedBox(height: 3),
              Text(sub!, textAlign: TextAlign.center, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12.5, height: 1.3)),
            ],
            SizedBox(height: compact ? 6 : 10),
            fill ? Flexible(child: child) : child,
          ]),
        ),
      );
  }
}

class _PanelButton extends StatelessWidget {
  const _PanelButton({required this.child, required this.onTap, this.primary = false, this.width = 48});
  final Widget child;
  final VoidCallback? onTap;
  final bool primary;
  final double width;

  @override
  Widget build(BuildContext context) => SizedBox(
        width: width,
        height: _Compact.of(context) ? 36 : 44,
        child: Material(
          color: onTap == null ? Colors.white.withValues(alpha: 0.04) : (primary ? GameMat.gold : Colors.white.withValues(alpha: 0.1)),
          borderRadius: BorderRadius.circular(12),
          child: InkWell(
            borderRadius: BorderRadius.circular(12),
            onTap: onTap,
            child: DefaultTextStyle.merge(
              style: TextStyle(color: onTap == null ? GameMat.mutedOnRoom.withValues(alpha: 0.5) : (primary ? const Color(0xFF2A1D14) : GameMat.textOnRoom), fontWeight: FontWeight.w800, fontSize: 15, fontFeatures: tabular),
              child: Center(child: child),
            ),
          ),
        ),
      );
}

class _BidPanel extends StatelessWidget {
  const _BidPanel({required this.v, required this.onBid});
  final CardView v;
  final void Function(int?) onBid;

  @override
  Widget build(BuildContext context) {
    final koz = v.g['mode'] == 'koz';
    final high = v.g['high'] as Map?;
    final min = asInt(v.g['min_bid']) ?? 4;
    final need = koz ? 1 : (high == null ? min : (asInt(high['bid']) ?? min) + 1);
    final title = koz ? l10n.batakHowMany : (high == null ? l10n.batakOpenBid : l10n.batakHighest(high['bid'], v.name(asInt(high['seat']))));
    final sub = koz
        ? l10n.batakKozHelp
        : (high == null ? l10n.batakMinBid(min) : l10n.batakMoreOrPass);
    return _Panel(
      title: title,
      sub: sub,
      child: Wrap(alignment: WrapAlignment.center, spacing: 6, runSpacing: 6, children: [
        for (var k = need; k <= 13; k++) _PanelButton(onTap: () => onBid(k), child: Text('$k')),
        if (!koz) _PanelButton(width: 70, primary: true, onTap: () => onBid(null), child: Text(l10n.batakSayPass)),
      ]),
    );
  }
}

class _TrumpPanel extends StatelessWidget {
  const _TrumpPanel({required this.v, required this.hand, required this.title, required this.onPick});
  final CardView v;
  final List<int> hand;
  final String title;
  final void Function(int) onPick;

  @override
  Widget build(BuildContext context) => _Panel(
        title: title,
        sub: l10n.batakTrumpHelp,
        child: Wrap(alignment: WrapAlignment.center, spacing: 8, runSpacing: 8, children: [for (var s = 0; s < 4; s++) _SuitButton(suit: s, count: hand.where((c) => cardSuit(c) == s).length, onTap: () => onPick(s))]),
      );
}

class _SuitButton extends StatelessWidget {
  const _SuitButton({required this.suit, required this.onTap, this.count});
  final int suit;
  final int? count;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => Opacity(
        opacity: onTap == null ? 0.4 : 1,
        child: Material(
          color: GameMat.ivory,
          borderRadius: BorderRadius.circular(12),
          child: InkWell(
            borderRadius: BorderRadius.circular(12),
            onTap: onTap,
            child: Container(
              width: 78,
              padding: EdgeInsets.symmetric(vertical: _Compact.of(context) ? 4 : 8),
              child: Column(mainAxisSize: MainAxisSize.min, children: [
                SuitIcon(suit, size: 24),
                const SizedBox(height: 3),
                Text(suitNames[suit], style: const TextStyle(color: Color(0xFF2A1D14), fontWeight: FontWeight.w800, fontSize: 12.5)),
                if (count != null) Text(l10n.plCards(count!), style: const TextStyle(color: Color(0xFF6B5A48), fontSize: 11)),
              ]),
            ),
          ),
        ),
      );
}

class _ContractPanel extends StatefulWidget {
  const _ContractPanel({required this.v, required this.hand, required this.onPick});
  final CardView v;
  final List<int> hand;
  final void Function(Map<String, dynamic>) onPick;

  @override
  State<_ContractPanel> createState() => _ContractPanelState();
}

class _ContractPanelState extends State<_ContractPanel> {
  bool _koz = false;

  @override
  Widget build(BuildContext context) {
    final v = widget.v;
    final options = {...(v.g['options'] as List<dynamic>? ?? const []).cast<String>()};
    final used = (v.g['used'] as Map?)?.cast<String, dynamic>() ?? const {};
    final kozLeft = 2 - (_ints(v.g['koz_used']).elementAtOrNull(v.me) ?? 0);
    final cezaLeft = 3 - (_ints(v.g['ceza_used']).elementAtOrNull(v.me) ?? 0);
    if (_koz) {
      return _Panel(
        title: l10n.kingTrumpPick,
        sub: l10n.kingTrumpHelp,
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          Wrap(alignment: WrapAlignment.center, spacing: 8, runSpacing: 8, children: [
            for (var s = 0; s < 4; s++) _SuitButton(suit: s, count: widget.hand.where((c) => cardSuit(c) == s).length, onTap: () => widget.onPick({'contract': 'koz', 'trump': s})),
          ]),
          const SizedBox(height: 8),
          TextButton.icon(onPressed: () => setState(() => _koz = false), icon: const Icon(Icons.arrow_back_rounded, size: 18), label: Text(l10n.kingBackPenalty)),
        ]),
      );
    }
    return _Panel(
      title: l10n.kingPick,
      sub: l10n.kingLeft(kozLeft, cezaLeft),
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        LayoutBuilder(builder: (context, c) {
          final cols = c.maxWidth > 420 ? 3 : 2;
          final w = (c.maxWidth - 8 * (cols - 1)) / cols;
          return Wrap(spacing: 8, runSpacing: 8, children: [
            for (final e in kingContracts.entries)
              SizedBox(
                width: w,
                child: _ContractTile(
                  name: e.value.$1,
                  rule: e.value.$2,
                  left: 2 - (asInt(used[e.key]) ?? 0),
                  onTap: options.contains(e.key) ? () => widget.onPick({'contract': e.key}) : null,
                ),
              ),
          ]);
        }),
        const SizedBox(height: 8),
        _PanelButton(
          width: double.infinity,
          primary: true,
          onTap: options.contains('koz') ? () => setState(() => _koz = true) : null,
          child: Text(kozLeft > 0 ? l10n.kingPickTrump(kozLeft) : l10n.kingNoTrump),
        ),
      ]),
    );
  }
}

class _ContractTile extends StatelessWidget {
  const _ContractTile({required this.name, required this.rule, required this.left, required this.onTap});
  final String name, rule;
  final int left;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => Material(
        color: onTap == null ? Colors.white.withValues(alpha: 0.03) : Colors.white.withValues(alpha: 0.09),
        borderRadius: BorderRadius.circular(12),
        child: InkWell(
          borderRadius: BorderRadius.circular(12),
          onTap: onTap,
          child: Container(
            constraints: BoxConstraints(minHeight: _Compact.of(context) ? 40 : 58),
            padding: EdgeInsets.symmetric(horizontal: 10, vertical: _Compact.of(context) ? 4 : 7),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text(name, style: TextStyle(color: onTap == null ? GameMat.mutedOnRoom.withValues(alpha: 0.6) : GameMat.textOnRoom, fontWeight: FontWeight.w800, fontSize: 14)),
              if (!_Compact.of(context)) Text(rule, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 11.5)),
              Text(left <= 0 ? l10n.kingPlayed : l10n.kingTimesLeft(left), style: TextStyle(color: left <= 0 ? GameMat.danger : GameMat.gold, fontSize: 11, fontWeight: FontWeight.w700)),
            ]),
          ),
        ),
      );
}

/// The score of the hand just played, with "Devam".
class _ScoredPanel extends StatelessWidget {
  const _ScoredPanel({required this.v, required this.since, required this.sent, required this.onNext});
  final CardView v;
  final int since;
  final bool sent;
  final VoidCallback? onNext;

  @override
  Widget build(BuildContext context) {
    final hist = (v.g['history'] as List<dynamic>? ?? const []);
    final last = hist.isEmpty ? const <String, dynamic>{} : (hist.last as Map).cast<String, dynamic>();
    final pts = _ints(last['points']);
    final scores = _ints(v.g['scores']);
    final rows = <TableRow>[];
    TextStyle st({bool bold = false, Color? color}) => TextStyle(color: color ?? GameMat.textOnRoom, fontWeight: bold ? FontWeight.w800 : FontWeight.w500, fontSize: 13, fontFeatures: tabular);
    final compact = _Compact.of(context);
    Widget cell(String s, {bool bold = false, Color? color, TextAlign align = TextAlign.right}) => Padding(padding: EdgeInsets.symmetric(vertical: compact ? 1 : 4, horizontal: 4), child: Text(s, textAlign: align, style: st(bold: bold, color: color)));
    String signed(int x) => x > 0 ? '+$x' : '$x';
    Color sc(int x) => x > 0 ? const Color(0xFF7BD88F) : (x < 0 ? const Color(0xFFFF8A8C) : GameMat.mutedOnRoom);
    final sides = scores.length;
    String label(int sd) => v.kind == 'king' || !v.teams ? v.name(sd) : v.sideName(sd);
    if (v.kind == 'pisti') {
      final detail = (last['rows'] as List<dynamic>? ?? const []).map((x) => (x as Map).cast<String, dynamic>()).toList();
      rows.add(TableRow(children: [cell('', align: TextAlign.left), for (var sd = 0; sd < sides; sd++) cell(label(sd), bold: true)]));
      for (final (k, name) in [('cards', l10n.pistiRowCards), ('aces', l10n.pistiRowAces), ('jacks', l10n.pistiRowJacks), ('two_clubs', l10n.pistiRowTwoClubs), ('ten_diamonds', l10n.pistiRowTenDiamonds), ('most', l10n.pistiRowMost), ('pisti', l10n.pistiRowPisti)]) {
        rows.add(TableRow(children: [cell(name, align: TextAlign.left, color: GameMat.mutedOnRoom), for (var sd = 0; sd < sides; sd++) cell('${detail.elementAtOrNull(sd)?[k] ?? 0}')]));
      }
    } else {
      final tricks = _ints(last['tricks']);
      rows.add(TableRow(children: [cell('', align: TextAlign.left), if (v.kind != 'king') cell(l10n.o101ColHand, bold: true), cell(l10n.cardThisHand, bold: true), cell(l10n.cardTotal, bold: true)]));
      for (var sd = 0; sd < sides; sd++) {
        final t = v.kind == 'batak' && v.teams ? (tricks.elementAtOrNull(sd) ?? 0) + (tricks.elementAtOrNull(sd + 2) ?? 0) : (tricks.elementAtOrNull(sd) ?? 0);
        rows.add(TableRow(children: [
          cell(label(sd), align: TextAlign.left),
          if (v.kind != 'king') cell('$t'),
          cell(signed(pts.elementAtOrNull(sd) ?? 0), bold: true, color: sc(pts.elementAtOrNull(sd) ?? 0)),
          cell('${scores.elementAtOrNull(sd) ?? 0}', bold: true),
        ]));
      }
    }
    if (v.kind == 'pisti') {
      rows.add(TableRow(children: [cell(l10n.cardThisHand, align: TextAlign.left, bold: true), for (var sd = 0; sd < sides; sd++) cell(signed(pts.elementAtOrNull(sd) ?? 0), bold: true, color: sc(pts.elementAtOrNull(sd) ?? 0))]));
      rows.add(TableRow(children: [cell(l10n.cardTotal, align: TextAlign.left, bold: true), for (var sd = 0; sd < sides; sd++) cell('${scores.elementAtOrNull(sd) ?? 0}', bold: true, color: GameMat.gold)]));
    }
    final title = switch (v.kind) {
      'king' => '${l10n.replayHandOver2(last['hand'] ?? '')} · ${kingContractName(last['contract'] as String? ?? '', asInt(last['trump']))}',
      'batak' => _batakTitle(v, last),
      _ => l10n.replayHandOver2(last['hand'] ?? ''),
    };
    return _Panel(
      title: title,
      fill: true,
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        // The table scrolls when it must; "go on" below it always shows.
        Flexible(child: SingleChildScrollView(child: Table(
          columnWidths: {0: const FlexColumnWidth(1.6), for (var i = 1; i <= (v.kind == 'pisti' ? sides : (v.kind == 'king' ? 2 : 3)); i++) i: const FlexColumnWidth(1)},
          defaultVerticalAlignment: TableCellVerticalAlignment.middle,
          children: rows,
        ))),
        SizedBox(height: compact ? 6 : 10),
        Ticking(
          every: const Duration(milliseconds: 200),
          builder: (_) {
            final left = (1 - (DateTime.now().millisecondsSinceEpoch - since) / 8000).clamp(0.0, 1.0);
            return ClipRRect(
              borderRadius: BorderRadius.circular(3),
              child: LinearProgressIndicator(value: left, minHeight: 4, color: GameMat.gold, backgroundColor: Colors.white.withValues(alpha: 0.08)),
            );
          },
        ),
        const SizedBox(height: 10),
        if (onNext != null)
          _PanelButton(
            width: double.infinity,
            primary: !sent,
            onTap: sent ? null : onNext,
            child: Text(sent ? l10n.cardOthersWaiting : l10n.sideContinue),
          )
        else
          Text(l10n.cardNextHand, textAlign: TextAlign.center, style: const TextStyle(color: GameMat.mutedOnRoom)),
      ]),
    );
  }

  String _batakTitle(CardView v, Map<String, dynamic> last) {
    final hn = last['hand'] ?? '';
    if (v.g['mode'] == 'koz') return l10n.replayHandOver2(hn);
    final d = asInt(last['declarer']);
    final c = asInt(last['contract']) ?? 0;
    final tricks = _ints(last['tricks']);
    if (d == null) return l10n.replayHandOver2(hn);
    final made = v.teams ? (tricks.elementAtOrNull(d % 2) ?? 0) + (tricks.elementAtOrNull(d % 2 + 2) ?? 0) : (tricks.elementAtOrNull(d) ?? 0);
    return made >= c ? l10n.batakMade(v.name(d), c) : l10n.batakBust(v.name(d), c, made);
  }
}

// ------------------------------------------------------------------ dialogs

Future<void> showLastTrick(BuildContext context, CardView v) async {
  final last = (v.g['last_trick'] as Map?)?.cast<String, dynamic>();
  if (last == null) return;
  final cards = [for (final x in (last['cards'] as List<dynamic>? ?? const [])) (asInt((x as Map)['seat']) ?? 0, _cardId(x['card']) ?? 0)];
  final w = asInt(last['winner']);
  await showDialog<void>(
    context: context,
    builder: (ctx) => AlertDialog(
      backgroundColor: const Color(0xFF241A14),
      title: Text(l10n.cardLastTrick, style: const TextStyle(color: GameMat.textOnRoom)),
      scrollable: true,
      content: SizedBox(
        width: 360,
        child: Row(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.start, children: [
          for (final (s, id) in cards)
            Expanded(
              child: Column(mainAxisSize: MainAxisSize.min, children: [
                PlayingCard(id: id, width: 64, glow: s == w),
                const SizedBox(height: 6),
                Text(v.name(s), maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: s == w ? GameMat.gold : GameMat.textOnRoom, fontWeight: FontWeight.w700, fontSize: 12.5)),
                Text(s == w ? l10n.cardTook : '', style: const TextStyle(color: GameMat.gold, fontSize: 11)),
              ]),
            ),
        ]),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonOk))],
    ),
  );
}

/// The whole game's scores, hand by hand.
Future<void> showCardScores(BuildContext context, CardView v) async {
  final hist = [for (final h in (v.g['history'] as List<dynamic>? ?? const [])) (h as Map).cast<String, dynamic>()];
  final scores = _ints(v.g['scores']);
  final sides = scores.length;
  String label(int sd) => v.kind == 'king' || !v.teams ? v.name(sd) : v.sideName(sd);
  String signed(int x) => x > 0 ? '+$x' : '$x';
  const head = TextStyle(color: GameMat.gold, fontWeight: FontWeight.w800, fontSize: 12.5);
  const body = TextStyle(color: GameMat.textOnRoom, fontSize: 12.5, fontFeatures: tabular);
  Widget c(String s, {TextStyle style = body, TextAlign align = TextAlign.right}) =>
      Padding(padding: const EdgeInsets.symmetric(vertical: 5, horizontal: 6), child: Text(s, textAlign: align, maxLines: 1, overflow: TextOverflow.ellipsis, style: style));
  String what(Map<String, dynamic> h) {
    switch (v.kind) {
      case 'king':
        return '${v.name(asInt(h['chooser']))}: ${kingContractName(h['contract'] as String? ?? '', asInt(h['trump']))}';
      case 'batak':
        if (v.g['mode'] == 'koz') return l10n.cardSays(_ints(h['says']).join('-'));
        final d = asInt(h['declarer']);
        final t = asInt(h['trump']);
        return '${v.name(d)} ${h['contract']}${t == null ? '' : ' · ${suitNames[t]}'}';
      default:
        return '';
    }
  }

  final rows = <TableRow>[
    TableRow(children: [c(l10n.o101ColHand, style: head, align: TextAlign.left), if (v.kind != 'pisti') c(l10n.gameFallback, style: head, align: TextAlign.left), for (var sd = 0; sd < sides; sd++) c(label(sd), style: head)]),
    for (final h in hist)
      TableRow(children: [
        c('${h['hand']}', align: TextAlign.left),
        if (v.kind != 'pisti') c(what(h), align: TextAlign.left),
        for (var sd = 0; sd < sides; sd++) c(signed(_ints(h['points']).elementAtOrNull(sd) ?? 0)),
      ]),
    TableRow(
      decoration: const BoxDecoration(border: Border(top: BorderSide(color: GameMat.glassBorder))),
      children: [c(l10n.cardTotal, style: head, align: TextAlign.left), if (v.kind != 'pisti') c(''), for (var sd = 0; sd < sides; sd++) c('${scores[sd]}', style: head)],
    ),
  ];
  String? left;
  if (v.kind == 'king') {
    final used = (v.g['used'] as Map?)?.cast<String, dynamic>() ?? const {};
    final parts = [for (final e in kingContracts.entries) '${e.value.$1} ${2 - (asInt(used[e.key]) ?? 0)}'];
    left = l10n.kingPenaltyLeft(parts.join(' · '));
  }
  await showDialog<void>(
    context: context,
    builder: (ctx) => AlertDialog(
      backgroundColor: const Color(0xFF241A14),
      title: Text(switch (v.kind) { 'pisti' => l10n.cardScoresPisti(v.g['target'] ?? 101), 'batak' => l10n.cardScoresBatak, _ => l10n.cardScoresKing }, style: const TextStyle(color: GameMat.textOnRoom)),
      content: SizedBox(
        width: 560,
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            if (hist.isEmpty) Padding(padding: const EdgeInsets.only(bottom: 12), child: Text(l10n.cardNoHands, style: const TextStyle(color: GameMat.mutedOnRoom))),
            Table(
              columnWidths: {0: const FixedColumnWidth(66), if (v.kind != 'pisti') 1: const FlexColumnWidth(2.2)},
              defaultColumnWidth: const FlexColumnWidth(1),
              children: rows,
            ),
            if (left != null) Padding(padding: const EdgeInsets.only(top: 12), child: Text(left, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12, height: 1.4))),
          ]),
        ),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonClose))],
    ),
  );
}
