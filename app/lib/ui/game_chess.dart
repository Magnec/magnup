// Satranç tahtası (karar 0044, docs/OYUN-TASARIM.md): a walnut tournament board with the
// cburnett vector pieces (Colin M.L. Burnett, BSD; assets/chess/LICENSE.txt).
//
// The server referees and sends the legal moves of the side to move. This widget shows the
// position, lets the player pick a piece up (drag) or tap it and tap a target, animates
// every move (also the opponent's, found by diffing the boards), and plays the sounds.
// Player plates, clocks and the result curtain belong to the shell (game_screen.dart).

import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_svg/flutter_svg.dart';

import 'game_kit.dart';
import 'game_screen.dart';
import '../l10n/l10n.dart';

// ------------------------------------------------------------------ helpers

const _value = {'P': 1, 'N': 3, 'B': 3, 'R': 5, 'Q': 9, 'K': 0};
const _order = {'P': 0, 'N': 1, 'B': 2, 'R': 3, 'Q': 4, 'K': 5};
Map<String, String> get _pieceName => {for (final p in const ['K', 'Q', 'R', 'B', 'N', 'P']) p: l10n.chessPiece(p)};
const _figurine = {'K': '♚', 'Q': '♛', 'R': '♜', 'B': '♝', 'N': '♞'};
const _allPieces = ['wK', 'wQ', 'wR', 'wB', 'wN', 'wP', 'bK', 'bQ', 'bR', 'bB', 'bN', 'bP'];

String _sq(int i) => '${String.fromCharCode(97 + i % 8)}${i ~/ 8 + 1}';
int? _parse(String? s) {
  if (s == null || s.length < 2) return null;
  final f = s.codeUnitAt(0) - 97, r = s.codeUnitAt(1) - 49;
  if (f < 0 || f > 7 || r < 0 || r > 7) return null;
  return r * 8 + f;
}

String _asset(String piece) => 'assets/chess/$piece.svg';

/// Warms the SVG cache so the first frame of a board does not pop in.
bool _warmed = false;
void _warmPieces() {
  if (_warmed) return;
  _warmed = true;
  for (final p in _allPieces) {
    final loader = SvgAssetLoader(_asset(p));
    svg.cache.putIfAbsent(loader.cacheKey(null), () => loader.loadBytes(null));
  }
}

/// The board with a move played on it (for the optimistic display of my own move).
List<String?> _apply(List<String?> b, int from, int to, String? promo) {
  final n = [...b];
  final p = n[from];
  if (p == null) return n;
  if (p[1] == 'P' && from % 8 != to % 8 && n[to] == null) n[(from ~/ 8) * 8 + to % 8] = null; // en passant
  if (p[1] == 'K' && (to - from).abs() == 2) {
    final rf = to > from ? from + 3 : from - 4, rt = to > from ? from + 1 : from - 1;
    n[rt] = n[rf];
    n[rf] = null;
  }
  n[to] = p[1] == 'P' && (to ~/ 8 == 7 || to ~/ 8 == 0) ? '${p[0]}${(promo ?? 'q').toUpperCase()}' : p;
  n[from] = null;
  return n;
}

/// Squares a piece could go to on an empty board (and a pawn's diagonals): the targets of
/// a premove, which is checked against the real legal moves when the turn comes.
Set<int> _premoveTargets(List<String?> b, int from) {
  final p = b[from];
  if (p == null) return const {};
  final white = p[0] == 'w';
  final f = from % 8, r = from ~/ 8;
  final out = <int>{};
  void add(int df, int dr) {
    final nf = f + df, nr = r + dr;
    if (nf >= 0 && nf < 8 && nr >= 0 && nr < 8) out.add(nr * 8 + nf);
  }

  void ray(int df, int dr) {
    for (var k = 1; k < 8; k++) {
      add(df * k, dr * k);
    }
  }

  switch (p[1]) {
    case 'P':
      final dir = white ? 1 : -1;
      add(0, dir);
      if (r == (white ? 1 : 6)) add(0, 2 * dir);
      add(-1, dir);
      add(1, dir);
    case 'N':
      for (final (a, c) in const [(1, 2), (2, 1), (-1, 2), (-2, 1), (1, -2), (2, -1), (-1, -2), (-2, -1)]) {
        add(a, c);
      }
    case 'B':
      for (final (a, c) in const [(1, 1), (1, -1), (-1, 1), (-1, -1)]) {
        ray(a, c);
      }
    case 'R':
      for (final (a, c) in const [(1, 0), (-1, 0), (0, 1), (0, -1)]) {
        ray(a, c);
      }
    case 'Q':
      for (final (a, c) in const [(1, 1), (1, -1), (-1, 1), (-1, -1), (1, 0), (-1, 0), (0, 1), (0, -1)]) {
        ray(a, c);
      }
    case 'K':
      for (var a = -1; a <= 1; a++) {
        for (var c = -1; c <= 1; c++) {
          if (a != 0 || c != 0) add(a, c);
        }
      }
      // Castling, if king and rook still stand at home.
      final home = white ? 4 : 60;
      if (from == home) {
        if (b[home + 3] == '${p[0]}R') out.add(home + 2);
        if (b[home - 4] == '${p[0]}R') out.add(home - 2);
      }
  }
  // Never onto my own piece.
  out.removeWhere((t) => b[t] != null && b[t]![0] == p[0]);
  return out;
}

/// The colours of drawn marks: green, red (Shift), blue (Alt / Ctrl), yellow (both).
const _markColors = [Color(0xFF15A34A), Color(0xFFDC2626), Color(0xFF2563EB), Color(0xFFE8A317)];
const _premoveColor = Color(0xFF3B82C4);

bool _same(List<String?> a, List<String?> b) {
  for (var i = 0; i < 64; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

class _Game {
  _Game(this.t)
      : g = (t['game'] as Map?)?.cast<String, dynamic>() ?? const {},
        you = (t['you'] as num?)?.toInt();
  final Map<String, dynamic> t;
  final Map<String, dynamic> g;
  final int? you;

  List<String?> get board {
    final b = g['board'] as List<dynamic>?;
    if (b == null || b.length != 64) return List<String?>.filled(64, null);
    return b.cast<String?>();
  }

  bool get whiteToMove => g['white'] != false;
  bool get check => g['check'] == true;
  List<String> get moves => (g['moves'] as List<dynamic>? ?? const []).cast<String>();
  List<String> get history => (g['history'] as List<dynamic>? ?? const []).cast<String>();
  (int, int)? get last {
    final l = (g['last'] as List<dynamic>?)?.cast<String>();
    if (l == null || l.length < 2) return null;
    final a = _parse(l[0]), b = _parse(l[1]);
    return a == null || b == null ? null : (a, b);
  }

  List<String> captured(int seat) => ((g['captured'] as List<dynamic>?)?.elementAtOrNull(seat) as List<dynamic>? ?? const []).cast<String>();
  int? get drawOffer => (g['draw_offer'] as num?)?.toInt();
  String get status => t['status'] as String? ?? 'waiting';
  bool get playing => status == 'playing';
  bool get done => status == 'done';
  Map? get outcome => t['outcome'] as Map?;
  bool get flip => you == 1;
  bool get myTurn => playing && you != null && (whiteToMove ? you == 0 : you == 1) && moves.isNotEmpty;
}

// ------------------------------------------------------------------ the board

class ChessBoard extends StatefulWidget {
  const ChessBoard({super.key, required this.t, required this.move});
  final Map<String, dynamic> t;
  final MoveFn move;

  @override
  State<ChessBoard> createState() => _ChessBoardState();
}

class _Ghost {
  _Ghost(this.id, this.piece, this.sq);
  final int id;
  final String piece;
  final int sq;
}

class _ChessBoardState extends State<ChessBoard> with TickerProviderStateMixin {
  // What is drawn: the server's board, or it with my move applied while the server thinks.
  List<String?> _shown = List.filled(64, null);
  List<int?> _ids = List.filled(64, null);
  int _nextId = 1;
  final List<_Ghost> _ghosts = [];
  final Set<int> _instant = {};
  int? _movedId;
  (int, int, String?)? _pending;
  int _histLen = -1;

  // Selection and dragging.
  int? _sel;
  int? _press; // square the pointer went down on (my piece)
  bool _wasSelected = false;
  bool _dragging = false;
  Offset? _downPos, _dragPos;
  bool _touch = false;
  int? _hover; // square under the dragged piece
  int? _mouseSq;
  late final AnimationController _spring = AnimationController(vsync: this, duration: const Duration(milliseconds: 220));
  Offset _springFrom = Offset.zero, _springTo = Offset.zero;
  int? _springSq;

  // Premove: my move queued while the opponent thinks (karar 0047).
  (int, int)? _premove;

  // Arrows and circles drawn with the right mouse button or a long press.
  final List<(int, int, int)> _arrows = [];
  final Map<int, int> _circles = {};
  int? _markFrom, _markTo, _markPointer;
  int _markColor = 0;
  Timer? _longPress;
  bool _longPressed = false;
  bool _menuOff = false;

  // Promotion picker and draw offer.
  (int, int)? _promo;
  int? _declinedAt;

  double _q = 40; // square size of the last layout

  _Game get _g => _Game(widget.t);

  @override
  void initState() {
    super.initState();
    _warmPieces();
    final g = _g;
    _reset(g.board);
    _histLen = g.history.length;
    _spring.addStatusListener((s) {
      if (s == AnimationStatus.completed && mounted) {
        setState(() {
          _springSq = null;
        });
      }
    });
  }

  @override
  void dispose() {
    _spring.dispose();
    _longPress?.cancel();
    if (_menuOff && kIsWeb) BrowserContextMenu.enableContextMenu();
    super.dispose();
  }

  void _reset(List<String?> b) {
    _shown = [...b];
    _ids = [for (final p in b) p == null ? null : _nextId++];
    _ghosts.clear();
    _instant.clear();
    _movedId = null;
  }

  List<String?> _display(_Game g) {
    final p = _pending;
    final b = g.board;
    return p == null ? b : _apply(b, p.$1, p.$2, p.$3);
  }

  /// Gives every piece on the new board an identity, so a piece that moved slides from its
  /// old square and a piece that vanished fades.
  void _sync(List<String?> nb, (int, int)? hint, {int? instantTo}) {
    if (_same(nb, _shown)) return;
    _instant.clear();
    _movedId = null;
    final ids = List<int?>.filled(64, null);
    final used = <int>{};
    if (hint != null) {
      final (f, to) = hint;
      final op = _shown[f], np = nb[to];
      if (op != null && nb[f] == null && np != null && op[0] == np[0]) {
        ids[to] = _ids[f];
        used.add(f);
        _movedId = _ids[f];
      }
    }
    for (var i = 0; i < 64; i++) {
      if (ids[i] == null && nb[i] != null && nb[i] == _shown[i] && !used.contains(i)) {
        ids[i] = _ids[i];
        used.add(i);
      }
    }
    for (var i = 0; i < 64; i++) {
      if (ids[i] != null || nb[i] == null) continue;
      int? best;
      var bestD = 1 << 30;
      for (var j = 0; j < 64; j++) {
        if (used.contains(j) || _shown[j] != nb[i]) continue;
        final d = (j % 8 - i % 8).abs() + (j ~/ 8 - i ~/ 8).abs();
        if (d < bestD) {
          bestD = d;
          best = j;
        }
      }
      if (best != null) {
        ids[i] = _ids[best];
        used.add(best);
      } else {
        ids[i] = _nextId++;
      }
    }
    for (var j = 0; j < 64; j++) {
      final p = _shown[j];
      if (p != null && !used.contains(j) && _ids[j] != null) _ghosts.add(_Ghost(_ids[j]!, p, j));
    }
    if (instantTo != null && ids[instantTo] != null) _instant.add(ids[instantTo]!);
    _shown = nb;
    _ids = ids;
  }

  @override
  void didUpdateWidget(ChessBoard old) {
    super.didUpdateWidget(old);
    final g = _g, o = _Game(old.t);
    final hist = g.history;
    if (hist.length < _histLen || (o.history.isNotEmpty && hist.isEmpty)) {
      // A new game (rematch): no slides from the old position.
      _pending = null;
      _promo = null;
      _sel = null;
      _premove = null;
      _arrows.clear();
      _circles.clear();
      _reset(g.board);
      _histLen = hist.length;
      return;
    }
    final serverChanged = !_same(g.board, o.board);
    if (serverChanged) _pending = null;
    if (hist.length > _histLen && _histLen >= 0) {
      final san = hist.last;
      GameSounds.instance.play(san.endsWith('+') || san.endsWith('#')
          ? 'check'
          : san.contains('x')
              ? 'capture'
              : 'move');
      _promo = null;
      _arrows.clear();
      _circles.clear();
      // A premove in the making keeps its piece; a real selection ends with the move.
      if (_sel != null && !_movable(g, _sel!)) _sel = null;
    }
    _histLen = hist.length;
    _sync(_display(g), g.last);
    if (!g.playing) {
      _premove = null;
    }
    if (!g.myTurn && !_premoveAllowed(g)) {
      _sel = null;
      _promo = null;
      if (_press != null && _springSq == null) {
        _press = null;
        _dragging = false;
        _dragPos = null;
      }
    }
    // My turn came: play the premove if it is still legal, otherwise drop it quietly.
    final pm = _premove;
    if (pm != null && g.myTurn && _pending == null) {
      _premove = null;
      final name = '${_sq(pm.$1)}${_sq(pm.$2)}';
      final ok = g.moves.where((m) => m.startsWith(name)).toList();
      if (ok.isNotEmpty) {
        final promo = ok.any((m) => m.length == 5) ? 'q' : null;
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted && _g.myTurn && _pending == null) _send(pm.$1, pm.$2, promo, dragged: false);
        });
      }
    }
  }

  // ---------------------------------------------------------------- geometry

  int _col(int i, bool flip) => flip ? 7 - i % 8 : i % 8;
  int _row(int i, bool flip) => flip ? i ~/ 8 : 7 - i ~/ 8;
  Offset _topLeft(int i, bool flip) => Offset(_col(i, flip) * _q, _row(i, flip) * _q);
  Offset _center(int i, bool flip) => _topLeft(i, flip) + Offset(_q / 2, _q / 2);
  int? _at(Offset p, bool flip) {
    if (p.dx < 0 || p.dy < 0 || p.dx >= _q * 8 || p.dy >= _q * 8) return null;
    final c = (p.dx / _q).floor(), r = (p.dy / _q).floor();
    final file = flip ? 7 - c : c, rank = flip ? r : 7 - r;
    return rank * 8 + file;
  }

  Offset get _liftOffset => _touch ? Offset(0, -_q * 0.32) : Offset.zero;

  // ---------------------------------------------------------------- rules from the server

  /// The opponent is to move (or my move is on its way): a premove may be queued.
  bool _premoveAllowed(_Game g) => g.playing && g.you != null && g.t['replay'] != true && (!g.myTurn || _pending != null) && !g.done;

  bool _premoving(_Game g) => _premoveAllowed(g);

  bool _movable(_Game g, int sq) {
    if (_premoving(g)) {
      final p = _shown[sq];
      return p != null && p[0] == (g.you == 0 ? 'w' : 'b');
    }
    if (!g.myTurn || _pending != null) return false;
    final name = _sq(sq);
    return g.moves.any((m) => m.startsWith(name));
  }

  Set<int> _targets(_Game g, int? from) {
    if (from == null) return const {};
    if (_premoving(g)) return _movable(g, from) ? _premoveTargets(_shown, from) : const {};
    if (_pending != null) return const {};
    final name = _sq(from);
    return {for (final m in g.moves) if (m.startsWith(name)) _parse(m.substring(2, 4))!};
  }

  // ---------------------------------------------------------------- drawn marks

  int _colorFromKeys() {
    final k = HardwareKeyboard.instance;
    final red = k.isShiftPressed, blue = k.isAltPressed || k.isControlPressed;
    return red && blue ? 3 : (red ? 1 : (blue ? 2 : 0));
  }

  void _startMark(int sq, int pointer, int color) {
    setState(() {
      _premove = null;
      _sel = null;
      _endDrag();
      _markFrom = sq;
      _markTo = sq;
      _markPointer = pointer;
      _markColor = color;
    });
  }

  void _commitMark() {
    final a = _markFrom, b = _markTo, c = _markColor;
    setState(() {
      _markFrom = null;
      _markTo = null;
      _markPointer = null;
      if (a == null || b == null) return;
      if (a == b) {
        if (_circles[a] == c) {
          _circles.remove(a);
        } else {
          _circles[a] = c;
        }
        return;
      }
      final i = _arrows.indexWhere((x) => x.$1 == a && x.$2 == b);
      if (i >= 0) {
        final same = _arrows[i].$3 == c;
        _arrows.removeAt(i);
        if (same) return;
      }
      _arrows.add((a, b, c));
    });
  }

  void _clearMarks() {
    if (_arrows.isEmpty && _circles.isEmpty) return;
    setState(() {
      _arrows.clear();
      _circles.clear();
    });
  }

  // ---------------------------------------------------------------- input

  void _tapSquare(int sq) {
    final g = _g;
    if (_promo != null) return;
    if (_premove != null) {
      setState(() => _premove = null);
      return;
    }
    if (_sel != null && _targets(g, _sel).contains(sq)) {
      _play(g, _sel!, sq, dragged: false);
      return;
    }
    setState(() => _sel = _movable(g, sq) && _sel != sq ? sq : null);
  }

  void _onDown(PointerDownEvent e) {
    final g = _g;
    if (_promo != null || _springSq != null) return;
    final flip = g.flip;
    final sq = _at(e.localPosition, flip);
    if (sq == null) return;
    // Right button: draw an arrow or a circle; it also drops a premove.
    if (e.kind == PointerDeviceKind.mouse && e.buttons & kSecondaryMouseButton != 0) {
      _startMark(sq, e.pointer, _colorFromKeys());
      return;
    }
    if (_markPointer != null) return;
    _touch = e.kind == PointerDeviceKind.touch;
    _longPressed = false;
    if (_touch) {
      // Held still for a moment: draw instead of moving.
      _longPress?.cancel();
      final pointer = e.pointer;
      _longPress = Timer(const Duration(milliseconds: 450), () {
        if (!mounted || _dragging) return;
        _longPressed = true;
        HapticFeedback.selectionClick();
        _startMark(sq, pointer, 0);
      });
    } else {
      _clearMarks();
    }
    // A queued premove: a click elsewhere cancels it.
    if (_premove != null) {
      setState(() {
        _premove = null;
        _sel = null;
      });
      return;
    }
    if (_sel != null && _sel != sq && _targets(g, _sel).contains(sq)) {
      _play(g, _sel!, sq, dragged: false);
      return;
    }
    if (_movable(g, sq)) {
      setState(() {
        _wasSelected = _sel == sq;
        _sel = sq;
        _press = sq;
        _downPos = e.localPosition;
        _dragging = false;
        _dragPos = null;
      });
    } else if (_sel != null) {
      setState(() => _sel = null);
    }
  }

  void _onMove(PointerMoveEvent e) {
    if (_markPointer == e.pointer) {
      final to = _at(e.localPosition, _g.flip);
      if (to != null && to != _markTo) setState(() => _markTo = to);
      return;
    }
    if (_press == null || _springSq != null) return;
    final flip = _g.flip;
    if (!_dragging && (e.localPosition - _downPos!).distance > (_touch ? 8 : 4)) {
      _dragging = true;
      _longPress?.cancel();
    }
    if (_dragging) {
      setState(() {
        _dragPos = e.localPosition;
        _hover = _at(e.localPosition + _liftOffset, flip);
      });
    }
  }

  void _onUp(PointerUpEvent e) {
    _longPress?.cancel();
    if (_markPointer == e.pointer) {
      _commitMark();
      return;
    }
    // A short tap on a phone clears the drawn marks (a mouse does it on press).
    if (_touch && !_longPressed && !_dragging) _clearMarks();
    final from = _press;
    if (from == null || _springSq != null) return;
    final g = _g;
    if (_dragging) {
      final to = _at(e.localPosition + _liftOffset, g.flip);
      if (to != null && to != from && _targets(g, from).contains(to)) {
        _play(g, from, to, dragged: true);
      } else if (to == from) {
        setState(_endDrag);
      } else {
        _springBack(from, e.localPosition + _liftOffset);
      }
    } else {
      setState(() {
        if (_wasSelected) _sel = null;
        _press = null;
      });
    }
  }

  void _onCancel(PointerCancelEvent e) {
    _longPress?.cancel();
    if (_markPointer == e.pointer) {
      setState(() {
        _markFrom = null;
        _markTo = null;
        _markPointer = null;
      });
      return;
    }
    final from = _press;
    if (from == null || _springSq != null) return;
    if (_dragging && _dragPos != null) {
      _springBack(from, _dragPos! + _liftOffset);
    } else {
      setState(_endDrag);
    }
  }

  void _endDrag() {
    _press = null;
    _dragging = false;
    _dragPos = null;
    _hover = null;
  }

  void _springBack(int from, Offset at) {
    setState(() {
      _springFrom = at;
      _springTo = _center(from, _g.flip);
      _springSq = from;
      _endDrag();
    });
    _spring.duration = GameMotion.of(context, const Duration(milliseconds: 240));
    _spring.forward(from: 0);
  }

  void _play(_Game g, int from, int to, {required bool dragged}) {
    _longPress?.cancel();
    if (_premoving(g)) {
      setState(() {
        _endDrag();
        _sel = null;
        _premove = (from, to);
      });
      return;
    }
    final name = '${_sq(from)}${_sq(to)}';
    if (g.moves.any((m) => m.length == 5 && m.startsWith(name))) {
      setState(() {
        _endDrag();
        _sel = null;
        _promo = (from, to);
      });
      return;
    }
    _send(from, to, null, dragged: dragged);
  }

  Future<void> _send(int from, int to, String? promo, {required bool dragged}) async {
    final g = _g;
    final mv = (from, to, promo);
    setState(() {
      _endDrag();
      _sel = null;
      _promo = null;
      _pending = mv;
      _sync(_display(g), (from, to), instantTo: dragged ? to : null);
    });
    final err = await widget.move({'from': _sq(from), 'to': _sq(to), if (promo != null) 'promo': promo});
    if (!mounted) return;
    if (err != null) {
      if (_pending == mv) {
        setState(() {
          _pending = null;
          _sync(_display(_g), (to, from));
        });
      }
      showBoardNotice(context, err);
    }
  }

  Future<void> _draw(String what) async {
    final err = await widget.move({'draw': what});
    if (err != null && mounted) showBoardNotice(context, err);
  }

  // ---------------------------------------------------------------- build

  @override
  Widget build(BuildContext context) {
    final g = _g;
    final flip = g.flip;
    final bottomSeat = flip ? 1 : 0, topSeat = 1 - bottomSeat;
    final board = _shown;

    // Material on the board (counts promotions too).
    var mat = 0;
    for (final p in board) {
      if (p != null) mat += (p[0] == 'w' ? 1 : -1) * (_value[p[1]] ?? 0);
    }
    int lead(int seat) => seat == 0 ? mat : -mat;
    List<String> taken(int seat) {
      final color = seat == 0 ? 'b' : 'w';
      final l = [for (final k in g.captured(seat)) '$color$k'];
      l.sort((a, b) => (_order[a[1]] ?? 0).compareTo(_order[b[1]] ?? 0));
      return l;
    }

    return LayoutBuilder(builder: (context, c) {
      final w = c.maxWidth.isFinite ? c.maxWidth : 560.0;
      final h = c.maxHeight.isFinite ? c.maxHeight : double.infinity;
      double stripFor(double s) => (s * 0.052).clamp(18.0, 28.0);
      const gap = 6.0;
      var s = w;
      if (h.isFinite) s = math.min(w, h - 2 * (stripFor(math.min(w, h)) + gap));
      s = math.max(s, 160.0);
      final strip = stripFor(s);
      final frame0 = (s * 0.042).clamp(13.0, 30.0);
      final q = ((s - 2 * frame0) / 8).floorToDouble();
      final inner = q * 8;
      final frame = (s - inner) / 2;
      _q = q;

      // "Beraberlik teklif edildi" sits quietly beside the offering player's captures.
      final offer = g.drawOffer;
      final sentBy = g.playing && offer != null && (g.you == null || offer == g.you) ? offer : null;
      Widget stripFor2(int seat) => SizedBox(
            width: s,
            height: strip,
            child: Padding(
              padding: EdgeInsets.symmetric(horizontal: frame * 0.6),
              child: Row(children: [
                Expanded(child: _TakenStrip(pieces: taken(seat), lead: lead(seat), size: strip)),
                // A queued premove says so beside my own captures (karar 0048).
                if (seat != topSeat && _premove != null)
                  Tooltip(
                    message: l10n.chessPremoveHelp,
                    child: Container(
                      height: strip * 0.82,
                      padding: EdgeInsets.symmetric(horizontal: strip * 0.4),
                      alignment: Alignment.center,
                      decoration: BoxDecoration(color: _premoveColor.withValues(alpha: 0.85), borderRadius: BorderRadius.circular(strip)),
                      child: Text(l10n.gamePremove, style: TextStyle(color: Colors.white, fontWeight: FontWeight.w800, fontSize: strip * 0.48)),
                    ),
                  ),
                AnimatedSwitcher(
                  duration: GameMotion.of(context, GameMotion.turn),
                  child: sentBy == seat ? _DrawSent(key: const ValueKey('sent'), height: strip) : const SizedBox.shrink(),
                ),
              ]),
            ),
          );

      return Center(
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          stripFor2(topSeat),
          const SizedBox(height: gap),
          SizedBox(
            width: s,
            height: s,
            child: Semantics(
              label: l10n.chessBoard,
              explicitChildNodes: true,
              child: Stack(clipBehavior: Clip.none, children: [
                Positioned.fill(
                  child: RepaintBoundary(
                    child: DecoratedBox(
                      decoration: BoxDecoration(borderRadius: BorderRadius.circular(frame * 0.45), boxShadow: tableShadow),
                      child: CustomPaint(painter: _FramePainter(frame: frame, q: q, flip: flip), isComplex: true, willChange: false),
                    ),
                  ),
                ),
                Positioned(left: frame, top: frame, width: inner, height: inner, child: _squares(g, q, flip)),
              ]),
            ),
          ),
          const SizedBox(height: gap),
          stripFor2(bottomSeat),
        ]),
      );
    });
  }

  Widget _squares(_Game g, double q, bool flip) {
    final slide = GameMotion.of(context, GameMotion.slide);
    final board = _shown;
    final last = _pending != null ? (_pending!.$1, _pending!.$2) : g.last;
    final focus = _press ?? _sel;
    final targets = _targets(g, focus);
    final kingSq = g.check && _pending == null ? board.indexWhere((p) => p == (g.whiteToMove ? 'wK' : 'bK')) : -1;
    final hidden = _dragging ? _press : _springSq;
    final interactive = (g.myTurn && _pending == null) || _premoving(g);

    // Pieces: ghosts (fading captures) under, the piece that moved last on top.
    final pieces = <Widget>[];
    Widget? moved;
    for (final gh in _ghosts) {
      final tl = _topLeft(gh.sq, flip);
      pieces.add(Positioned(
        key: ValueKey('g${gh.id}'),
        left: tl.dx,
        top: tl.dy,
        width: q,
        height: q,
        child: _FadeOut(
          duration: slide * 1.1,
          onDone: () => mounted ? setState(() => _ghosts.remove(gh)) : null,
          child: _PieceView(piece: gh.piece),
        ),
      ));
    }
    for (var i = 0; i < 64; i++) {
      final p = board[i], id = _ids[i];
      if (p == null || id == null) continue;
      final tl = _topLeft(i, flip);
      final wdg = AnimatedPositioned(
        key: ValueKey('p$id'),
        duration: _instant.contains(id) ? const Duration(milliseconds: 1) : slide,
        curve: GameMotion.curve,
        left: tl.dx,
        top: tl.dy,
        width: q,
        height: q,
        child: Opacity(opacity: i == hidden ? 0.3 : 1, child: _PieceView(piece: p)),
      );
      if (id == _movedId) {
        moved = wdg;
      } else {
        pieces.add(wdg);
      }
    }
    if (moved != null) pieces.add(moved);

    // Game over: the kings tell the story.
    final over = <Widget>[];
    if (g.done) {
      over.add(Positioned.fill(child: IgnorePointer(child: ColoredBox(color: Colors.black.withValues(alpha: 0.22)))));
      final o = g.outcome;
      if (o != null && o['reason'] != 'Masa kapandı') { // i18n-ignore: a 3.x server's reason text
        final winners = (o['winners'] as List? ?? const []).map((x) => (x as num).toInt()).toList();
        final draw = o['draw'] == true;
        for (final color in const ['w', 'b']) {
          final k = board.indexWhere((p) => p == '${color}K');
          if (k < 0) continue;
          final seat = color == 'w' ? 0 : 1;
          final won = winners.contains(seat) && !draw;
          final lost = !draw && winners.isNotEmpty && !won;
          final mated = lost && g.check;
          final tl = _topLeft(k, flip);
          if (mated) {
            over.add(Positioned(left: tl.dx, top: tl.dy, width: q, height: q, child: const IgnorePointer(child: _CheckGlow(strong: true))));
          }
          over.add(Positioned(left: tl.dx, top: tl.dy, width: q, height: q, child: IgnorePointer(child: _PieceView(piece: '${color}K'))));
          if (draw || won || lost) {
            final d = q * 0.4;
            over.add(Positioned(
              left: tl.dx + q - d * 0.8,
              top: tl.dy - d * 0.2,
              width: d,
              height: d,
              child: IgnorePointer(
                child: _Badge(
                  size: d,
                  kind: draw
                      ? _BadgeKind.draw
                      : won
                          ? _BadgeKind.win
                          : mated
                              ? _BadgeKind.mate
                              : _BadgeKind.lost,
                ),
              ),
            ));
          }
        }
      }
    }

    // The piece in my hand (dragging, or springing back after an illegal drop).
    Widget? hand;
    if (_dragging && _press != null && _dragPos != null) {
      final c = _dragPos! + _liftOffset;
      hand = Positioned(
        left: c.dx - q / 2,
        top: c.dy - q / 2,
        width: q,
        height: q,
        child: IgnorePointer(child: Transform.scale(scale: 1.08, child: _PieceView(piece: board[_press!] ?? 'wP', lifted: true))),
      );
    } else if (_springSq != null && board[_springSq!] != null) {
      hand = AnimatedBuilder(
        animation: _spring,
        builder: (_, child) {
          final tt = Curves.easeOutBack.transform(_spring.value);
          final c = Offset.lerp(_springFrom, _springTo, tt)!;
          final scale = 1.08 - 0.08 * _spring.value;
          return Positioned(
            left: c.dx - q / 2,
            top: c.dy - q / 2,
            width: q,
            height: q,
            child: IgnorePointer(child: Transform.scale(scale: scale, child: child)),
          );
        },
        child: _PieceView(piece: board[_springSq!]!, lifted: true),
      );
    }

    // Screen readers: one node per square; taps go through the same logic as the pointer.
    final semantics = <Widget>[
      for (var i = 0; i < 64; i++)
        Positioned(
          left: _topLeft(i, flip).dx,
          top: _topLeft(i, flip).dy,
          width: q,
          height: q,
          child: Semantics(
            container: true,
            button: interactive && (_movable(g, i) || targets.contains(i)),
            selected: _sel == i,
            label: _semLabel(board[i], i, targets.contains(i), i == kingSq),
            onTap: interactive ? () => _tapSquare(i) : null,
            child: const SizedBox.expand(),
          ),
        ),
    ];

    final hoverTarget = _dragging && _hover != null && targets.contains(_hover) ? _hover : null;
    final movableUnderMouse = _mouseSq != null && _movable(g, _mouseSq!);

    Widget layers = Stack(clipBehavior: Clip.none, children: [
      Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: _SquaresPainter(q: q, flip: flip), isComplex: true, willChange: false))),
      Positioned.fill(
        child: CustomPaint(
          painter: _MarksPainter(
            q: q,
            flip: flip,
            last: last,
            sel: focus,
            targets: targets,
            board: board,
            hover: hoverTarget,
            premove: _premove,
            premoving: _premoving(g),
          ),
        ),
      ),
      if (kingSq >= 0)
        Positioned(
          left: _topLeft(kingSq, flip).dx,
          top: _topLeft(kingSq, flip).dy,
          width: q,
          height: q,
          child: const IgnorePointer(child: GoldPulse(min: 0.65, child: _CheckGlow())),
        ),
      ...pieces,
      ...over,
      if (_arrows.isNotEmpty || _circles.isNotEmpty || _markFrom != null)
        Positioned.fill(
          child: IgnorePointer(
            child: CustomPaint(
              painter: _ShapesPainter(
                q: q,
                flip: flip,
                arrows: [..._arrows, if (_markFrom != null && _markTo != null && _markFrom != _markTo) (_markFrom!, _markTo!, _markColor)],
                circles: {..._circles, if (_markFrom != null && _markFrom == _markTo) _markFrom!: _markColor},
              ),
            ),
          ),
        ),
      ...semantics,
      if (hand != null) hand,
    ]);

    // The same wrappers every time (only their callbacks change), so the pieces keep their
    // elements across turns and AnimatedPositioned can slide them.
    layers = MouseRegion(
      cursor: _dragging ? SystemMouseCursors.grabbing : (interactive && (movableUnderMouse || (_sel != null && _mouseSq != null && targets.contains(_mouseSq))) ? SystemMouseCursors.click : MouseCursor.defer),
      onHover: (e) {
        if (!interactive) return;
        final sq = _at(e.localPosition, flip);
        if (sq != _mouseSq) setState(() => _mouseSq = sq);
      },
      onEnter: (_) {
        if (kIsWeb && !_menuOff) {
          _menuOff = true;
          BrowserContextMenu.disableContextMenu();
        }
      },
      onExit: (_) {
        if (kIsWeb && _menuOff) {
          _menuOff = false;
          BrowserContextMenu.enableContextMenu();
        }
        if (_mouseSq != null) setState(() => _mouseSq = null);
      },
      child: Listener(
        behavior: HitTestBehavior.opaque,
        onPointerDown: _onDown,
        onPointerMove: _onMove,
        onPointerUp: _onUp,
        onPointerCancel: _onCancel,
        // Claims the drag on my turn so a scrolling parent does not steal it.
        child: GestureDetector(onPanStart: g.t['replay'] != true ? (_) {} : null, behavior: HitTestBehavior.opaque, child: layers),
      ),
    );

    // Draw offer.
    final offer = g.drawOffer;
    Widget? banner;
    if (g.playing && offer != null) {
      if (g.you != null && offer != g.you && _declinedAt != g.history.length) {
        banner = _DrawBanner(
          key: const ValueKey('offer'),
          maxWidth: q * 8 - 24,
          onAccept: () => _draw('accept'),
          onDecline: () => setState(() => _declinedAt = g.history.length),
        );
      }
    }

    return Stack(clipBehavior: Clip.none, children: [
      Positioned.fill(child: layers),
      Positioned(
        left: 0,
        right: 0,
        top: q * 0.28,
        child: Center(
          child: AnimatedSwitcher(
            duration: GameMotion.of(context, GameMotion.turn),
            switchInCurve: GameMotion.curve,
            transitionBuilder: (child, a) => FadeTransition(
              opacity: a,
              child: SlideTransition(position: Tween(begin: const Offset(0, -0.25), end: Offset.zero).animate(a), child: child),
            ),
            child: banner ?? const SizedBox.shrink(key: ValueKey('none')),
          ),
        ),
      ),
      if (_promo != null)
        Positioned.fill(
          child: _PromoPicker(
            q: q,
            col: _col(_promo!.$2, flip),
            down: _row(_promo!.$2, flip) == 0,
            color: _shown[_promo!.$1]?[0] ?? (g.whiteToMove ? 'w' : 'b'),
            onPick: (k) => _send(_promo!.$1, _promo!.$2, k, dragged: false),
            onCancel: () => setState(() => _promo = null),
          ),
        ),
    ]);
  }

  String _semLabel(String? p, int i, bool target, bool inCheck) {
    final b = StringBuffer(_sq(i));
    if (p == null) {
      b.write(', ${l10n.chessSqEmpty}');
    } else {
      b.write(', ${l10n.chessSqPiece(p[0], _pieceName[p[1]])}');
    }
    if (_sel == i) b.write(', ${l10n.chessSqSelected}');
    if (_premove != null && (_premove!.$1 == i || _premove!.$2 == i)) b.write(', ${l10n.chessSqPremove}');
    if (target) b.write(', ${p == null ? l10n.chessSqMove : l10n.chessSqCapture}');
    if (inCheck) b.write(', ${l10n.chessSqCheck}');
    return b.toString();
  }
}

// ------------------------------------------------------------------ pieces

class _PieceView extends StatelessWidget {
  const _PieceView({required this.piece, this.lifted = false});
  final String piece;
  final bool lifted;

  @override
  Widget build(BuildContext context) => CustomPaint(
        painter: _PieceShadow(kind: piece.length > 1 ? piece[1] : 'P', lifted: lifted),
        child: FractionallySizedBox(
          widthFactor: 0.92,
          heightFactor: 0.92,
          alignment: const Alignment(0, -0.4),
          child: SvgPicture.asset(_asset(piece), fit: BoxFit.contain, excludeFromSemantics: true),
        ),
      );
}

/// A soft contact shadow under the piece's base; longer and softer when it is lifted.
class _PieceShadow extends CustomPainter {
  _PieceShadow({required this.kind, required this.lifted});
  final String kind;
  final bool lifted;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final base = switch (kind) { 'P' => 0.46, 'K' || 'Q' => 0.62, _ => 0.58 };
    if (lifted) {
      canvas.drawOval(
        Rect.fromCenter(center: Offset(w / 2 + w * 0.03, size.height * 0.97), width: w * (base + 0.12), height: size.height * 0.16),
        Paint()
          ..color = Colors.black.withValues(alpha: 0.26)
          ..maskFilter = MaskFilter.blur(BlurStyle.normal, w * 0.07),
      );
    } else {
      canvas.drawOval(
        Rect.fromCenter(center: Offset(w / 2 + w * 0.01, size.height * 0.85), width: w * base, height: size.height * 0.11),
        Paint()
          ..color = Colors.black.withValues(alpha: 0.30)
          ..maskFilter = MaskFilter.blur(BlurStyle.normal, w * 0.03),
      );
    }
  }

  @override
  bool shouldRepaint(_PieceShadow o) => o.kind != kind || o.lifted != lifted;
}

class _FadeOut extends StatefulWidget {
  const _FadeOut({required this.duration, required this.onDone, required this.child});
  final Duration duration;
  final VoidCallback onDone;
  final Widget child;

  @override
  State<_FadeOut> createState() => _FadeOutState();
}

class _FadeOutState extends State<_FadeOut> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: widget.duration);

  @override
  void initState() {
    super.initState();
    _c.forward().whenComplete(() {
      if (mounted) widget.onDone();
    });
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => IgnorePointer(
        child: FadeTransition(
          opacity: ReverseAnimation(CurvedAnimation(parent: _c, curve: const Interval(0.35, 1, curve: Curves.easeIn))),
          child: ScaleTransition(scale: Tween(begin: 1.0, end: 0.9).animate(CurvedAnimation(parent: _c, curve: const Interval(0.35, 1))), child: widget.child),
        ),
      );
}

/// Red radial glow on a king in check (stronger on a mated king).
class _CheckGlow extends StatelessWidget {
  const _CheckGlow({this.strong = false});
  final bool strong;

  @override
  Widget build(BuildContext context) => DecoratedBox(
        decoration: BoxDecoration(
          gradient: RadialGradient(
            radius: 0.75,
            colors: [
              GameMat.danger,
              GameMat.danger.withValues(alpha: strong ? 0.85 : 0.7),
              GameMat.danger.withValues(alpha: 0),
            ],
            stops: const [0, 0.5, 1],
          ),
        ),
      );
}

enum _BadgeKind { win, lost, mate, draw }

class _Badge extends StatelessWidget {
  const _Badge({required this.size, required this.kind});
  final double size;
  final _BadgeKind kind;

  @override
  Widget build(BuildContext context) {
    final (bg, fg) = switch (kind) {
      _BadgeKind.win => (GameMat.gold, const Color(0xFF3A2414)),
      _BadgeKind.draw => (GameMat.mutedOnRoom, const Color(0xFF1E1712)),
      _ => (GameMat.danger, Colors.white),
    };
    final child = switch (kind) {
      _BadgeKind.win => Icon(Icons.emoji_events_rounded, size: size * 0.62, color: fg),
      _BadgeKind.lost => Icon(Icons.flag_rounded, size: size * 0.6, color: fg),
      _BadgeKind.mate => Text('#', style: TextStyle(color: fg, fontSize: size * 0.62, fontWeight: FontWeight.w900, height: 1)),
      _BadgeKind.draw => Text('½', style: TextStyle(color: fg, fontSize: size * 0.6, fontWeight: FontWeight.w800, height: 1)),
    };
    return TweenAnimationBuilder<double>(
      tween: Tween(begin: 0, end: 1),
      duration: GameMotion.of(context, GameMotion.curtain),
      curve: Curves.easeOutBack,
      builder: (_, v, c) => Transform.scale(scale: v, child: c),
      child: Container(
        alignment: Alignment.center,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          color: bg,
          border: Border.all(color: Colors.white.withValues(alpha: 0.85), width: math.max(1.2, size * 0.06)),
          boxShadow: const [BoxShadow(color: Color(0x80000000), blurRadius: 6, offset: Offset(0, 2))],
        ),
        child: child,
      ),
    );
  }
}

// ------------------------------------------------------------------ board painters

/// Walnut frame with the coordinates on it in cream, painted once per size.
class _FramePainter extends CustomPainter {
  _FramePainter({required this.frame, required this.q, required this.flip});
  final double frame, q;
  final bool flip;

  @override
  void paint(Canvas canvas, Size size) {
    final radius = frame * 0.45;
    WoodPainter(radius: radius, seed: 7, base: GameMat.wood).paint(canvas, size);
    final inner = Rect.fromLTWH(frame, frame, q * 8, q * 8);
    // A fine inlay line half-way out, then the dark groove the squares sit in.
    final inlay = inner.inflate(frame * 0.5);
    canvas.drawRRect(
      RRect.fromRectAndRadius(inlay, Radius.circular(frame * 0.12)),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = GameMat.cream.withValues(alpha: 0.10),
    );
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

    // Coordinates on the near and left edges, read from the player's seat.
    final fs = (frame * 0.46).clamp(8.5, 14.0);
    void label(String s, Offset c) {
      final tp = TextPainter(
        text: TextSpan(
          text: s,
          style: TextStyle(fontFamily: 'Inter', fontSize: fs, fontWeight: FontWeight.w600, color: GameMat.cream.withValues(alpha: 0.88), height: 1, shadows: const [Shadow(color: Color(0x99000000), offset: Offset(0, 1), blurRadius: 1)]),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, c - Offset(tp.width / 2, tp.height / 2));
    }

    for (var i = 0; i < 8; i++) {
      final file = String.fromCharCode(97 + (flip ? 7 - i : i));
      final rank = '${flip ? i + 1 : 8 - i}';
      final x = frame + q * i + q / 2, y = frame + q * i + q / 2;
      label(file, Offset(x, size.height - frame / 2 + 0.5));
      label(rank, Offset(frame / 2, y));
    }
  }

  @override
  bool shouldRepaint(_FramePainter o) => o.frame != frame || o.q != q || o.flip != flip;
}

/// The squares with a very light wood texture, and the shade where they meet the frame.
class _SquaresPainter extends CustomPainter {
  _SquaresPainter({required this.q, required this.flip, this.file0 = 0, this.rank0 = 0, this.cols = 8, this.rows = 8});
  final double q;
  final bool flip;
  final int file0, rank0, cols, rows;

  @override
  void paint(Canvas canvas, Size size) {
    final all = Rect.fromLTWH(0, 0, q * cols, q * rows);
    canvas.save();
    canvas.clipRect(all);
    for (var r = 0; r < rows; r++) {
      for (var c = 0; c < cols; c++) {
        final file = flip ? file0 + cols - 1 - c : file0 + c;
        final rank = flip ? rank0 + r : rank0 + rows - 1 - r;
        final light = (file + rank) % 2 == 1;
        final rect = Rect.fromLTWH(c * q, r * q, q, q);
        final rnd = math.Random(rank * 8 + file + 11);
        final tone = (rnd.nextDouble() - 0.5) * 0.05;
        final base = light ? GameMat.squareLight : GameMat.squareDark;
        canvas.drawRect(rect.inflate(0.3), Paint()..color = Color.lerp(base, tone > 0 ? Colors.white : Colors.black, tone.abs())!);
        // Grain: a few long, faint waves, each square cut from its own plank.
        final grain = Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = math.max(0.6, q * 0.012);
        final vertical = rnd.nextBool();
        final n = 5 + rnd.nextInt(4);
        for (var k = 0; k < n; k++) {
          final off = rnd.nextDouble() * q;
          final amp = q * (0.01 + rnd.nextDouble() * 0.03);
          final ph = rnd.nextDouble() * 6.28;
          grain.color = (light ? const Color(0xFFB5946A) : const Color(0xFF6E4A2E)).withValues(alpha: 0.05 + rnd.nextDouble() * 0.07);
          final path = Path();
          for (var x = 0.0; x <= q + 0.1; x += q / 10) {
            final y = off + math.sin(x / q * 4 + ph) * amp;
            final pt = vertical ? Offset(rect.left + y, rect.top + x) : Offset(rect.left + x, rect.top + y);
            x == 0 ? path.moveTo(pt.dx, pt.dy) : path.lineTo(pt.dx, pt.dy);
          }
          canvas.drawPath(path, grain);
        }
      }
    }
    // Light from the room's lamp: a touch brighter at the top left.
    canvas.drawRect(
      all,
      Paint()
        ..shader = const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Color(0x14FFFFFF), Color(0x00FFFFFF), Color(0x14000000)]).createShader(all),
    );
    // Shade where the squares meet the frame.
    canvas.drawRect(
      all.inflate(q * 0.05),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = q * 0.16
        ..color = Colors.black.withValues(alpha: 0.28)
        ..maskFilter = MaskFilter.blur(BlurStyle.normal, q * 0.07),
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(_SquaresPainter o) => o.q != q || o.flip != flip || o.file0 != file0 || o.rank0 != rank0;
}

/// Last move, selection, legal targets (dots on empty squares, rings around captures).
class _MarksPainter extends CustomPainter {
  _MarksPainter({required this.q, required this.flip, required this.last, required this.sel, required this.targets, required this.board, required this.hover, this.premove, this.premoving = false});
  final double q;
  final bool flip;
  final (int, int)? last, premove;
  final bool premoving;
  final int? sel, hover;
  final Set<int> targets;
  final List<String?> board;

  Rect _rect(int i) {
    final c = flip ? 7 - i % 8 : i % 8, r = flip ? i ~/ 8 : 7 - i ~/ 8;
    return Rect.fromLTWH(c * q, r * q, q, q);
  }

  @override
  void paint(Canvas canvas, Size size) {
    final lastPaint = Paint()..color = GameMat.gold.withValues(alpha: 0.35);
    if (last != null) {
      canvas.drawRect(_rect(last!.$1), lastPaint);
      canvas.drawRect(_rect(last!.$2), lastPaint);
    }
    if (premove != null) {
      // The queued premove: both squares in blue, the target with a ring too.
      final pm = Paint()..color = _premoveColor.withValues(alpha: 0.5);
      canvas.drawRect(_rect(premove!.$1), pm);
      canvas.drawRect(_rect(premove!.$2), Paint()..color = _premoveColor.withValues(alpha: 0.62));
      canvas.drawRect(
        _rect(premove!.$2).deflate(q * 0.04),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = q * 0.06
          ..color = Colors.white.withValues(alpha: 0.6),
      );
    }
    if (sel != null) {
      canvas.drawRect(_rect(sel!), Paint()..color = premoving ? _premoveColor.withValues(alpha: 0.5) : GameMat.gold.withValues(alpha: 0.5));
    }
    if (hover != null) {
      final r = _rect(hover!);
      canvas.drawRect(r, Paint()..color = GameMat.gold.withValues(alpha: 0.28));
      canvas.drawRect(
        r.deflate(q * 0.03),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = q * 0.06
          ..color = Colors.white.withValues(alpha: 0.55),
      );
    }
    const hint = Color.fromARGB(56, 20, 12, 6);
    for (final t in targets) {
      final r = _rect(t);
      if (board[t] == null && t != hover) {
        canvas.drawCircle(r.center, q * 0.15, Paint()..color = hint);
      } else if (board[t] != null) {
        canvas.drawCircle(
          r.center,
          q * 0.455,
          Paint()
            ..style = PaintingStyle.stroke
            ..strokeWidth = q * 0.075
            ..color = hint,
        );
      }
    }
  }

  @override
  bool shouldRepaint(_MarksPainter o) =>
      o.q != q || o.flip != flip || o.last != last || o.sel != sel || o.hover != hover || o.board != board || o.premove != premove || o.premoving != premoving || !_setEq(o.targets, targets);

  static bool _setEq(Set<int> a, Set<int> b) => a.length == b.length && a.containsAll(b);
}

/// Arrows and circles the player drew (right button or a long press).
class _ShapesPainter extends CustomPainter {
  _ShapesPainter({required this.q, required this.flip, required this.arrows, required this.circles});
  final double q;
  final bool flip;
  final List<(int, int, int)> arrows;
  final Map<int, int> circles;

  Offset _c(int i) {
    final c = flip ? 7 - i % 8 : i % 8, r = flip ? i ~/ 8 : 7 - i ~/ 8;
    return Offset(c * q + q / 2, r * q + q / 2);
  }

  @override
  void paint(Canvas canvas, Size size) {
    for (final e in circles.entries) {
      canvas.drawCircle(
        _c(e.key),
        q * 0.44,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = q * 0.075
          ..color = _markColors[e.value].withValues(alpha: 0.82),
      );
    }
    for (final (a, b, color) in arrows) {
      final from = _c(a), to = _c(b);
      final d = to - from;
      final len = d.distance;
      if (len < 1) continue;
      final u = d / len, n = Offset(-u.dy, u.dx);
      final shaft = q * 0.2, headW = q * 0.5, headL = q * 0.46;
      final start = from + u * q * 0.28;
      final tip = to - u * q * 0.08;
      final neck = tip - u * headL;
      final path = Path()
        ..moveTo((start + n * shaft / 2).dx, (start + n * shaft / 2).dy)
        ..lineTo((neck + n * shaft / 2).dx, (neck + n * shaft / 2).dy)
        ..lineTo((neck + n * headW / 2).dx, (neck + n * headW / 2).dy)
        ..lineTo(tip.dx, tip.dy)
        ..lineTo((neck - n * headW / 2).dx, (neck - n * headW / 2).dy)
        ..lineTo((neck - n * shaft / 2).dx, (neck - n * shaft / 2).dy)
        ..lineTo((start - n * shaft / 2).dx, (start - n * shaft / 2).dy)
        ..close();
      canvas.drawPath(path, Paint()..color = _markColors[color].withValues(alpha: 0.78));
    }
  }

  @override
  bool shouldRepaint(_ShapesPainter o) => true;
}

// ------------------------------------------------------------------ captured pieces

class _TakenStrip extends StatelessWidget {
  const _TakenStrip({required this.pieces, required this.lead, required this.size});
  final List<String> pieces;
  final int lead;
  final double size;

  @override
  Widget build(BuildContext context) {
    // Same kinds overlap like a little stack; a small gap between kinds. They sit in a
    // small walnut tray so black pieces read on the dark room as well as white ones.
    final icon = size * 1.02;
    final children = <Widget>[];
    String? prev;
    for (final p in pieces) {
      final pic = SizedBox(width: icon, height: icon, child: SvgPicture.asset(_asset(p), excludeFromSemantics: true));
      if (prev == null) {
        children.add(pic);
      } else if (prev == p) {
        children.add(Align(widthFactor: 0.5, alignment: Alignment.centerRight, child: pic));
      } else {
        children.add(Padding(padding: EdgeInsets.only(left: size * 0.04), child: pic));
      }
      prev = p;
    }
    final label = pieces.isEmpty
        ? ''
        : '${l10n.chessCaptured(pieces.map((p) => _pieceName[p[1]]).join(', '))}${lead > 0 ? ', ${l10n.chessAhead(lead)}' : ''}';
    return Semantics(
      label: label,
      excludeSemantics: true,
      child: Align(
        alignment: Alignment.centerLeft,
        child: FittedBox(
          fit: BoxFit.scaleDown,
          alignment: Alignment.centerLeft,
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            if (children.isNotEmpty)
              Container(
                height: size,
                padding: EdgeInsets.symmetric(horizontal: size * 0.2),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(size / 2),
                  gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color.lerp(GameMat.woodLight, GameMat.cream, 0.12)!, GameMat.wood]),
                  border: Border.all(color: GameMat.woodEdge),
                  boxShadow: const [BoxShadow(color: Color(0x59000000), blurRadius: 4, offset: Offset(0, 2))],
                ),
                child: Row(mainAxisSize: MainAxisSize.min, children: children),
              ),
            if (lead > 0)
              Padding(
                padding: EdgeInsets.only(left: size * 0.3),
                child: Text('+$lead', style: TextStyle(color: GameMat.textOnRoom, fontSize: size * 0.58, fontWeight: FontWeight.w800, fontFeatures: tabular, height: 1)),
              ),
          ]),
        ),
      ),
    );
  }
}

// ------------------------------------------------------------------ draw offer

class _DrawBanner extends StatelessWidget {
  const _DrawBanner({super.key, required this.maxWidth, required this.onAccept, required this.onDecline});
  final double maxWidth;
  final VoidCallback onAccept, onDecline;

  @override
  Widget build(BuildContext context) => ConstrainedBox(
        constraints: BoxConstraints(maxWidth: math.min(maxWidth, 380)),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(16),
          child: BackdropFilter(
            filter: ui.ImageFilter.blur(sigmaX: 10, sigmaY: 10),
            child: Container(
              padding: const EdgeInsets.fromLTRB(14, 12, 12, 10),
              decoration: BoxDecoration(
                color: const Color(0xD9171009),
                borderRadius: BorderRadius.circular(16),
                border: Border.all(color: GameMat.gold.withValues(alpha: 0.35)),
                boxShadow: const [BoxShadow(color: Color(0x66000000), blurRadius: 18, offset: Offset(0, 6))],
              ),
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                Row(children: [
                  Container(
                    width: 36,
                    height: 36,
                    decoration: BoxDecoration(shape: BoxShape.circle, color: GameMat.gold.withValues(alpha: 0.16), border: Border.all(color: GameMat.gold.withValues(alpha: 0.5))),
                    child: const Icon(Icons.handshake_outlined, size: 19, color: GameMat.gold),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                      Text(l10n.chessDrawOffer2, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w800, fontSize: 15)),
                      const SizedBox(height: 2),
                      Text(l10n.chessDrawOffer, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12.5)),
                    ]),
                  ),
                ]),
                const SizedBox(height: 10),
                Row(mainAxisAlignment: MainAxisAlignment.end, children: [
                  TextButton(
                    onPressed: onDecline,
                    style: TextButton.styleFrom(foregroundColor: GameMat.textOnRoom, padding: const EdgeInsets.symmetric(horizontal: 14), visualDensity: VisualDensity.compact),
                    child: Text(l10n.commonDecline, style: const TextStyle(fontWeight: FontWeight.w600)),
                  ),
                  const SizedBox(width: 6),
                  FilledButton.icon(
                    onPressed: onAccept,
                    style: FilledButton.styleFrom(
                      backgroundColor: GameMat.gold,
                      foregroundColor: const Color(0xFF2A1D14),
                      padding: const EdgeInsets.symmetric(horizontal: 16),
                      visualDensity: VisualDensity.compact,
                      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
                    ),
                    icon: const Icon(Icons.check_rounded, size: 18),
                    label: Text(l10n.commonAccept, style: const TextStyle(fontWeight: FontWeight.w800)),
                  ),
                ]),
              ]),
            ),
          ),
        ),
      );
}

class _DrawSent extends StatelessWidget {
  const _DrawSent({super.key, required this.height});
  final double height;

  @override
  Widget build(BuildContext context) => IgnorePointer(
        child: Container(
          height: height,
          padding: const EdgeInsets.symmetric(horizontal: 12),
          decoration: BoxDecoration(
            color: const Color(0xB3171009),
            borderRadius: BorderRadius.circular(20),
            border: Border.all(color: GameMat.glassBorder),
          ),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            const Icon(Icons.handshake_outlined, size: 15, color: GameMat.mutedOnRoom),
            const SizedBox(width: 6),
            Text(l10n.gDrawOffered, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12.5, fontWeight: FontWeight.w600)),
          ]),
        ),
      );
}

// ------------------------------------------------------------------ promotion

class _PromoPicker extends StatelessWidget {
  const _PromoPicker({required this.q, required this.col, required this.down, required this.color, required this.onPick, required this.onCancel});
  final double q;
  final int col;
  final bool down;
  final String color;
  final ValueChanged<String> onPick;
  final VoidCallback onCancel;

  @override
  Widget build(BuildContext context) {
    final kinds = [for (final (k, p) in const [('q', 'Q'), ('n', 'N'), ('r', 'R'), ('b', 'B')]) (k, p, l10n.chessPromo(k))];
    return Focus(
      autofocus: true,
      onKeyEvent: (_, e) {
        if (e is KeyDownEvent && e.logicalKey == LogicalKeyboardKey.escape) {
          onCancel();
          return KeyEventResult.handled;
        }
        return KeyEventResult.ignored;
      },
      child: Stack(children: [
        Positioned.fill(
          child: Semantics(
            label: l10n.chessPromoCancel,
            button: true,
            onTap: onCancel,
            child: GestureDetector(
              onTap: onCancel,
              child: TweenAnimationBuilder<double>(
                tween: Tween(begin: 0, end: 1),
                duration: GameMotion.of(context, const Duration(milliseconds: 160)),
                builder: (_, v, __) => ColoredBox(color: Colors.black.withValues(alpha: 0.5 * v)),
              ),
            ),
          ),
        ),
        Positioned(
          left: col * q,
          top: down ? 0 : q * 4,
          width: q,
          height: q * 4,
          child: Container(
            decoration: BoxDecoration(
              color: const Color(0xF0231811),
              borderRadius: BorderRadius.circular(q * 0.12),
              border: Border.all(color: GameMat.gold.withValues(alpha: 0.45)),
              boxShadow: const [BoxShadow(color: Color(0x99000000), blurRadius: 20, offset: Offset(0, 8))],
            ),
            child: Column(children: [
              for (var i = 0; i < 4; i++)
                () {
                  final k = kinds[down ? i : 3 - i];
                  return _PromoOption(
                    q: q,
                    piece: '$color${k.$2}',
                    label: k.$3,
                    delay: (down ? i : 3 - i) * 35,
                    onTap: () => onPick(k.$1),
                  );
                }(),
            ]),
          ),
        ),
      ]),
    );
  }
}

class _PromoOption extends StatefulWidget {
  const _PromoOption({required this.q, required this.piece, required this.label, required this.delay, required this.onTap});
  final double q;
  final String piece, label;
  final int delay;
  final VoidCallback onTap;

  @override
  State<_PromoOption> createState() => _PromoOptionState();
}

class _PromoOptionState extends State<_PromoOption> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final q = widget.q;
    return Semantics(
      button: true,
      label: l10n.chessPick(widget.label),
      onTap: widget.onTap,
      excludeSemantics: true,
      child: MouseRegion(
          cursor: SystemMouseCursors.click,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: GestureDetector(
            onTap: widget.onTap,
            child: SizedBox(
              width: q,
              height: q,
              child: TweenAnimationBuilder<double>(
                tween: Tween(begin: 0, end: 1),
                duration: GameMotion.of(context, Duration(milliseconds: 180 + widget.delay)),
                curve: Curves.easeOutBack,
                builder: (_, v, c) => Transform.scale(scale: 0.6 + 0.4 * v, child: Opacity(opacity: v.clamp(0, 1), child: c)),
                child: Center(
                  child: AnimatedContainer(
                    duration: const Duration(milliseconds: 140),
                    curve: Curves.easeOut,
                    width: q * (_hover ? 0.9 : 0.8),
                    height: q * (_hover ? 0.9 : 0.8),
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(q * (_hover ? 0.2 : 0.4)),
                      gradient: const RadialGradient(center: Alignment(-0.3, -0.4), radius: 1, colors: [GameMat.ivory, GameMat.ivoryShade]),
                      border: Border.all(color: _hover ? GameMat.gold : GameMat.ivoryEdge, width: _hover ? 2 : 1),
                      boxShadow: const [BoxShadow(color: Color(0x66000000), blurRadius: 6, offset: Offset(0, 2))],
                    ),
                    child: Padding(padding: EdgeInsets.all(q * 0.06), child: SvgPicture.asset(_asset(widget.piece), excludeFromSemantics: true)),
                  ),
                ),
              ),
            ),
          ),
        ),
    );
  }
}

// ------------------------------------------------------------------ move list

/// The moves in two columns (1. e4 e5) with figurines, the newest marked; scrolls along.
class ChessMoveList extends StatelessWidget {
  const ChessMoveList({super.key, required this.t});
  final Map<String, dynamic> t;

  @override
  Widget build(BuildContext context) {
    final g = _Game(t);
    final o = g.outcome;
    String? result;
    String? reason;
    if (g.done && o != null && o['reason'] != 'Masa kapandı') { // i18n-ignore: a 3.x server's reason text
      final winners = (o['winners'] as List? ?? const []).map((x) => (x as num).toInt()).toList();
      result = o['draw'] == true
          ? '½–½'
          : winners.contains(0)
              ? '1–0'
              : winners.contains(1)
                  ? '0–1'
                  : null;
      reason = o['reason'] as String?;
    }
    return _MoveListView(history: g.history, result: result, reason: reason);
  }
}

class _MoveListView extends StatefulWidget {
  const _MoveListView({required this.history, this.result, this.reason});
  final List<String> history;
  final String? result, reason;

  @override
  State<_MoveListView> createState() => _MoveListViewState();
}

class _MoveListViewState extends State<_MoveListView> {
  final _scroll = ScrollController();

  @override
  void initState() {
    super.initState();
    _toEnd(animate: false);
  }

  @override
  void didUpdateWidget(_MoveListView old) {
    super.didUpdateWidget(old);
    if (widget.history.length != old.history.length || widget.result != old.result) _toEnd(animate: true);
  }

  void _toEnd({required bool animate}) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_scroll.hasClients) return;
      final end = _scroll.position.maxScrollExtent;
      if (animate) {
        _scroll.animateTo(end, duration: GameMotion.of(context, GameMotion.slide), curve: GameMotion.curve);
      } else {
        _scroll.jumpTo(end);
      }
    });
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final h = widget.history;
    if (h.isEmpty) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            const Text('♞', style: const TextStyle(fontFamily: 'MagnupGlyphs', fontSize: 34, color: GameMat.mutedOnRoom, height: 1)),
            const SizedBox(height: 10),
            Text(l10n.chessNoMoves, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 13.5)),
          ]),
        ),
      );
    }
    final rows = (h.length + 1) ~/ 2;
    return Semantics(
      label: l10n.replayMoveList,
      child: ListView.builder(
        controller: _scroll,
        padding: const EdgeInsets.fromLTRB(8, 8, 8, 12),
        itemCount: rows + (widget.result != null ? 1 : 0),
        itemBuilder: (context, r) {
          if (r == rows) return _ResultRow(result: widget.result!, reason: widget.reason);
          final wi = r * 2, bi = r * 2 + 1;
          return Container(
            height: 32,
            decoration: BoxDecoration(color: r.isOdd ? Colors.white.withValues(alpha: 0.03) : null, borderRadius: BorderRadius.circular(6)),
            child: Row(children: [
              SizedBox(
                width: 38,
                child: Text('${r + 1}.', textAlign: TextAlign.right, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 13, fontFeatures: tabular)),
              ),
              const SizedBox(width: 8),
              Expanded(child: _SanCell(san: h[wi], latest: wi == h.length - 1)),
              const SizedBox(width: 4),
              Expanded(child: bi < h.length ? _SanCell(san: h[bi], latest: bi == h.length - 1) : const SizedBox()),
            ]),
          );
        },
      ),
    );
  }
}

class _SanCell extends StatelessWidget {
  const _SanCell({required this.san, required this.latest});
  final String san;
  final bool latest;

  static List<InlineSpan> spans(String san, TextStyle base) {
    final glyph = base.copyWith(fontFamily: 'MagnupGlyphs', fontSize: (base.fontSize ?? 14) * 1.28, height: 1);
    final out = <InlineSpan>[];
    final buf = StringBuffer();
    for (var i = 0; i < san.length; i++) {
      final ch = san[i];
      final f = _figurine[ch];
      // Piece letters are upper case; files (a–h) never are. "O-O" stays.
      if (f != null && (i == 0 || san[i - 1] == '=')) {
        if (buf.isNotEmpty) {
          out.add(TextSpan(text: buf.toString()));
          buf.clear();
        }
        out.add(TextSpan(text: f, style: glyph));
      } else {
        buf.write(ch);
      }
    }
    if (buf.isNotEmpty) out.add(TextSpan(text: buf.toString()));
    return out;
  }

  @override
  Widget build(BuildContext context) {
    final style = TextStyle(
      color: latest ? GameMat.textOnRoom : GameMat.textOnRoom.withValues(alpha: 0.86),
      fontSize: 14,
      fontWeight: latest ? FontWeight.w800 : FontWeight.w600,
      fontFeatures: tabular,
    );
    return Align(
      alignment: Alignment.centerLeft,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
        decoration: latest
            ? BoxDecoration(
                color: GameMat.gold.withValues(alpha: 0.20),
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: GameMat.gold.withValues(alpha: 0.45)),
              )
            : null,
        child: Text.rich(TextSpan(style: style, children: spans(san, style)), maxLines: 1, overflow: TextOverflow.fade, softWrap: false),
      ),
    );
  }
}

class _ResultRow extends StatelessWidget {
  const _ResultRow({required this.result, this.reason});
  final String result;
  final String? reason;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(top: 12),
        child: Column(children: [
          Container(height: 1, color: GameMat.glassBorder),
          const SizedBox(height: 10),
          Text(result, style: const TextStyle(color: GameMat.gold, fontSize: 18, fontWeight: FontWeight.w800, fontFeatures: tabular)),
          if (reason != null && reason!.isNotEmpty) ...[
            const SizedBox(height: 2),
            Text(reason!, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12.5)),
          ],
        ]),
      );
}

// ------------------------------------------------------------------ lobby card art

/// The near-right corner of a walnut board in a lively middlegame (white has castled, the
/// knight on f3 is picked up and shows where it can go), for the lobby card. Fills its
/// constraints at any aspect: the squares grow so about four ranks show; not interactive.
class ChessPreview extends StatelessWidget {
  const ChessPreview({super.key});

  static const _pieces = {
    'g1': 'wK', 'f1': 'wR', 'd1': 'wQ', 'f2': 'wP', 'g2': 'wP', 'h3': 'wP', 'f3': 'wN', 'e4': 'wP', 'c4': 'wB', 'd3': 'wP', //
    'c3': 'wN', 'b2': 'wP', 'a2': 'wP', 'a1': 'wR', 'c1': 'wB',
    'd4': 'bN', 'e5': 'bP', 'g4': 'bB', 'd5': 'bP', 'b4': 'bB', 'h5': 'bP',
  };
  static const _dots = ['g5', 'h4', 'h2', 'e1', 'd2'];
  static const _rings = ['d4', 'e5'];

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
        child: LayoutBuilder(builder: (context, c) {
          final w = c.maxWidth.isFinite ? c.maxWidth : 320.0;
          final h = c.maxHeight.isFinite ? c.maxHeight : w * 0.6;
          // Whole ranks from the card's top edge down to the frame; about seven files wide.
          final f = (math.min(h / 4.5, w / 7) * 0.36).clamp(8.0, 20.0);
          final ranks = ((h - f) / ((w - f) / 7)).round().clamp(3, 5);
          final q = math.max((h - f) / ranks, (w - f) / 8);
          final cols = math.min(8, ((w - f) / q).ceil());
          final rows = math.min(8, ((h - f) / q).ceil());
          final file0 = 8 - cols;
          final left = w - f - cols * q, top = h - f - rows * q;
          Offset at(String s) {
            final i = _parse(s)!;
            return Offset((i % 8 - file0) * q, (rows - 1 - i ~/ 8) * q);
          }

          bool visible(String s) {
            final i = _parse(s)!;
            return i % 8 >= file0 && i ~/ 8 < rows;
          }

          const ink = Color.fromARGB(56, 20, 12, 6);
          return ClipRect(
            child: Stack(children: [
              Positioned.fill(child: CustomPaint(painter: _PreviewFramePainter(q: q, f: f, cols: cols, rows: rows))),
              Positioned(
                left: left,
                top: top,
                width: cols * q,
                height: rows * q,
                child: Stack(clipBehavior: Clip.none, children: [
                  Positioned.fill(child: CustomPaint(painter: _SquaresPainter(q: q, flip: false, file0: file0, rank0: 0, cols: cols, rows: rows))),
                  for (final s in const ['c8', 'g4'])
                    if (visible(s)) Positioned(left: at(s).dx, top: at(s).dy, width: q, height: q, child: ColoredBox(color: GameMat.gold.withValues(alpha: 0.35))),
                  if (visible('f3')) Positioned(left: at('f3').dx, top: at('f3').dy, width: q, height: q, child: ColoredBox(color: GameMat.gold.withValues(alpha: 0.5))),
                  for (final s in _rings)
                    if (visible(s))
                      Positioned(
                        left: at(s).dx,
                        top: at(s).dy,
                        width: q,
                        height: q,
                        child: Padding(
                          padding: EdgeInsets.all(q * 0.045),
                          child: DecoratedBox(decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: ink, width: q * 0.075))),
                        ),
                      ),
                  for (final s in _dots)
                    if (visible(s))
                      Positioned(
                        left: at(s).dx + q * 0.35,
                        top: at(s).dy + q * 0.35,
                        width: q * 0.3,
                        height: q * 0.3,
                        child: const DecoratedBox(decoration: BoxDecoration(shape: BoxShape.circle, color: ink)),
                      ),
                  for (final e in _pieces.entries)
                    if (visible(e.key)) Positioned(left: at(e.key).dx, top: at(e.key).dy, width: q, height: q, child: _PieceView(piece: e.value)),
                ]),
              ),
            ]),
          );
        }),
      );
}

class _PreviewFramePainter extends CustomPainter {
  _PreviewFramePainter({required this.q, required this.f, required this.cols, required this.rows});
  final double q, f;
  final int cols, rows;

  @override
  void paint(Canvas canvas, Size size) {
    WoodPainter(radius: 0, seed: 7).paint(canvas, size);
    final inner = Rect.fromLTRB(size.width - f - cols * q, size.height - f - rows * q, size.width - f, size.height - f);
    canvas.drawRect(
      inner.inflate(1.5),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2.5
        ..color = GameMat.woodEdge,
    );
    canvas.drawRect(
      inner.inflate(3.5),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = Colors.white.withValues(alpha: 0.10),
    );
    final fs = (f * 0.5).clamp(7.0, 12.0);
    void label(String s, Offset c) {
      final tp = TextPainter(
        text: TextSpan(text: s, style: TextStyle(fontFamily: 'Inter', fontSize: fs, fontWeight: FontWeight.w600, color: GameMat.cream.withValues(alpha: 0.85), height: 1)),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, c - Offset(tp.width / 2, tp.height / 2));
    }

    for (var i = 0; i < cols; i++) {
      label(String.fromCharCode(97 + 8 - cols + i), Offset(inner.left + q * i + q / 2, size.height - f / 2 + 0.5));
    }
    for (var r = 0; r < rows; r++) {
      label('${rows - r}', Offset(size.width - f / 2, inner.top + q * r + q / 2));
    }
  }

  @override
  bool shouldRepaint(_PreviewFramePainter o) => o.q != q || o.f != f || o.cols != cols || o.rows != rows;
}

/// SAN with figurines for the pieces (the replay's move list uses it too).
List<InlineSpan> chessSanSpans(String san, TextStyle base) => _SanCell.spans(san, base);
