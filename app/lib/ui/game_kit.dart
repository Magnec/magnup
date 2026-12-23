// Shared materials, sounds and motion for the game tables (karar 0044, docs/OYUN-TASARIM.md).
// Every board builds on these so the games feel like one set: walnut, felt, ivory, ebony,
// warm room light, the same gold highlight and the same timing.

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:media_kit/media_kit.dart';

// ------------------------------------------------------------------ palette

abstract final class GameMat {
  // Room
  static const roomCenter = Color(0xFF2A1D14);
  static const roomEdge = Color(0xFF0E0A07);
  // Walnut
  static const wood = Color(0xFF5B3A22);
  static const woodDark = Color(0xFF4A2E1A);
  static const woodLight = Color(0xFF6E4A2E);
  static const woodEdge = Color(0xFF3A2414);
  // Felt
  static const felt = Color(0xFF1F5E3B);
  static const feltEdge = Color(0xFF164A2E);
  // Ivory and ebony
  static const ivory = Color(0xFFF7F1E3);
  static const ivoryShade = Color(0xFFE6DCC6);
  static const ivoryEdge = Color(0xFFC9BC9E);
  static const ebony = Color(0xFF3A3A3A);
  static const ebonyDeep = Color(0xFF111111);
  // Chess squares
  static const squareLight = Color(0xFFEBD9B4);
  static const squareDark = Color(0xFFB58863);
  // Highlights
  static const gold = Color(0xFFF2C14E);
  static const danger = Color(0xFFE5484D);
  static const cream = Color(0xFFE8D5B0);
  // Glass panels over the room
  static const glass = Color(0x59000000);
  static const glassBorder = Color(0x1FFFFFFF);
  static const textOnRoom = Color(0xFFF3ECE2);
  static const mutedOnRoom = Color(0xFFB7AA98);
}

// ------------------------------------------------------------------ motion

abstract final class GameMotion {
  static const slide = Duration(milliseconds: 220);
  static const dice = Duration(milliseconds: 650);
  static const draw = Duration(milliseconds: 300);
  static const discard = Duration(milliseconds: 250);
  static const hit = Duration(milliseconds: 300);
  static const turn = Duration(milliseconds: 300);
  static const curtain = Duration(milliseconds: 400);
  static const curve = Curves.easeOutCubic;

  /// Shorter (almost none) when the system asks for reduced motion.
  static Duration of(BuildContext context, Duration d) => MediaQuery.maybeDisableAnimationsOf(context) == true ? const Duration(milliseconds: 1) : d;
}

// ------------------------------------------------------------------ sound

/// Game sounds (assets/sounds/game_*.wav, made by tools/oyun_sesleri.py): a few players
/// in turn so quick sounds can overlap.
class GameSounds {
  GameSounds._();
  static final GameSounds instance = GameSounds._();

  /// Turned off in the table's menu; kept by AppState.
  static bool muted = false;

  final List<Player> _pool = [];
  int _next = 0;
  final Map<String, DateTime> _last = {};

  /// place, dice, tile, draw, move, capture, check, tick, turn, win, lose, chat, react, start
  Future<void> play(String key, {double volume = 80}) async {
    if (muted) return;
    final now = DateTime.now();
    // The same sound twice within 40 ms is one sound.
    if (now.difference(_last[key] ?? DateTime(2000)).inMilliseconds < 40) return;
    _last[key] = now;
    try {
      if (_pool.length < 4) _pool.add(Player());
      final p = _pool[_next % _pool.length];
      _next++;
      await p.setVolume(volume);
      await p.open(Media('asset:///assets/sounds/game_$key.wav'));
    } catch (_) {
      // No audio device: stay silent.
    }
  }
}

// ------------------------------------------------------------------ room

/// The room behind a table: warm light from the middle, dark corners.
class GameRoom extends StatelessWidget {
  const GameRoom({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => DecoratedBox(
        decoration: const BoxDecoration(
          gradient: RadialGradient(center: Alignment(0, -0.1), radius: 1.15, colors: [GameMat.roomCenter, GameMat.roomEdge], stops: [0.0, 1.0]),
        ),
        child: child,
      );
}

/// Glass panel over the room (top bar, side panel, sheets).
class GlassPanel extends StatelessWidget {
  const GlassPanel({super.key, required this.child, this.radius = 14, this.padding = EdgeInsets.zero});
  final Widget child;
  final double radius;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) => Container(
        padding: padding,
        decoration: BoxDecoration(
          color: GameMat.glass,
          borderRadius: BorderRadius.circular(radius),
          border: Border.all(color: GameMat.glassBorder),
        ),
        child: child,
      );
}

/// The soft, wide shadow a heavy object (board, table) throws on the room.
const List<BoxShadow> tableShadow = [
  BoxShadow(color: Color(0x8C000000), blurRadius: 40, spreadRadius: 2, offset: Offset(0, 18)),
  BoxShadow(color: Color(0x40000000), blurRadius: 8, offset: Offset(0, 4)),
];

// ------------------------------------------------------------------ materials

/// Walnut: base colour, grain lines, a light top edge, optionally a dark groove inside.
class WoodPainter extends CustomPainter {
  WoodPainter({this.radius = 12, this.seed = 1, this.groove = false, this.base = GameMat.wood, this.vertical = false});
  final double radius;
  final int seed;
  final bool groove, vertical;
  final Color base;

  @override
  void paint(Canvas canvas, Size size) {
    final r = RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(radius));
    canvas.save();
    canvas.clipRRect(r);
    canvas.drawRect(
      Offset.zero & size,
      Paint()
        ..shader = LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: [Color.lerp(base, Colors.white, 0.06)!, base, Color.lerp(base, Colors.black, 0.18)!],
        ).createShader(Offset.zero & size),
    );
    // Grain: long gently waving lines in two tones.
    final rnd = math.Random(seed);
    final len = vertical ? size.height : size.width;
    final across = vertical ? size.width : size.height;
    final lines = (across / 3.2).clamp(8, 260).toInt();
    for (var i = 0; i < lines; i++) {
      final y0 = rnd.nextDouble() * across;
      final amp = 0.6 + rnd.nextDouble() * 2.2;
      final freq = 0.004 + rnd.nextDouble() * 0.012;
      final phase = rnd.nextDouble() * 6.28;
      final dark = rnd.nextBool();
      final p = Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.6 + rnd.nextDouble() * 1.4
        ..color = (dark ? GameMat.woodDark : GameMat.woodLight).withValues(alpha: 0.18 + rnd.nextDouble() * 0.32);
      final path = Path();
      for (double x = 0; x <= len; x += 6) {
        final y = y0 + math.sin(x * freq + phase) * amp + math.sin(x * freq * 3.1 + phase) * amp * 0.3;
        final pt = vertical ? Offset(y, x) : Offset(x, y);
        x == 0 ? path.moveTo(pt.dx, pt.dy) : path.lineTo(pt.dx, pt.dy);
      }
      canvas.drawPath(path, p);
    }
    // A few knots.
    for (var i = 0; i < 2; i++) {
      final c = Offset(rnd.nextDouble() * size.width, rnd.nextDouble() * size.height);
      for (var k = 0; k < 4; k++) {
        canvas.drawOval(
          Rect.fromCenter(center: c, width: 14.0 + k * 7, height: 5.0 + k * 3),
          Paint()
            ..style = PaintingStyle.stroke
            ..strokeWidth = 0.8
            ..color = GameMat.woodDark.withValues(alpha: 0.18),
        );
      }
    }
    canvas.restore();
    // Light top edge, dark bottom edge.
    canvas.drawRRect(
      r.deflate(0.5),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0x40FFFFFF), Color(0x00FFFFFF), Color(0x55000000)])
            .createShader(Offset.zero & size),
    );
    if (groove) {
      final g = r.deflate(math.min(size.width, size.height) * 0.035);
      canvas.drawRRect(
        g,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2.2
          ..color = GameMat.woodEdge.withValues(alpha: 0.85),
      );
      canvas.drawRRect(
        g.deflate(2),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1
          ..color = Colors.white.withValues(alpha: 0.07),
      );
    }
  }

  @override
  bool shouldRepaint(WoodPainter o) => o.radius != radius || o.seed != seed || o.groove != groove || o.base != base || o.vertical != vertical;
}

/// Felt: green cloth, darker at the edges, a fine speckle for the weave.
class FeltPainter extends CustomPainter {
  FeltPainter({this.radius = 0, this.color = GameMat.felt, this.edge = GameMat.feltEdge, this.seed = 3});
  final double radius;
  final Color color, edge;
  final int seed;

  @override
  void paint(Canvas canvas, Size size) {
    final rect = Offset.zero & size;
    final r = RRect.fromRectAndRadius(rect, Radius.circular(radius));
    canvas.save();
    canvas.clipRRect(r);
    canvas.drawRect(rect, Paint()..shader = RadialGradient(radius: 0.9, colors: [Color.lerp(color, Colors.white, 0.05)!, color, edge], stops: const [0, 0.55, 1]).createShader(rect));
    final rnd = math.Random(seed);
    final n = (size.width * size.height / 90).clamp(200, 9000).toInt();
    final light = Paint()..color = Colors.white.withValues(alpha: 0.035);
    final dark = Paint()..color = Colors.black.withValues(alpha: 0.05);
    for (var i = 0; i < n; i++) {
      final o = Offset(rnd.nextDouble() * size.width, rnd.nextDouble() * size.height);
      canvas.drawRect(Rect.fromLTWH(o.dx, o.dy, 1, 1), rnd.nextBool() ? light : dark);
    }
    canvas.restore();
    // Inner shadow where the cloth meets the frame.
    canvas.drawRRect(
      r.deflate(1),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 6
        ..color = Colors.black.withValues(alpha: 0.22)
        ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 5),
    );
  }

  @override
  bool shouldRepaint(FeltPainter o) => o.radius != radius || o.color != color || o.seed != seed;
}

// ------------------------------------------------------------------ highlights

/// The gold highlight that breathes slowly (selected piece, legal target, your turn).
class GoldPulse extends StatefulWidget {
  const GoldPulse({super.key, required this.child, this.active = true, this.min = 0.45});
  final Widget child;
  final bool active;
  final double min;

  @override
  State<GoldPulse> createState() => _GoldPulseState();
}

class _GoldPulseState extends State<GoldPulse> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1200));

  @override
  void initState() {
    super.initState();
    if (widget.active) _c.repeat(reverse: true);
  }

  @override
  void didUpdateWidget(GoldPulse old) {
    super.didUpdateWidget(old);
    if (widget.active && !_c.isAnimating) _c.repeat(reverse: true);
    if (!widget.active) _c.stop();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (!widget.active) return widget.child;
    return AnimatedBuilder(
      animation: _c,
      builder: (_, child) => Opacity(opacity: widget.min + (1 - widget.min) * Curves.easeInOut.transform(_c.value), child: child),
      child: widget.child,
    );
  }
}

/// A short dark balloon over the board for a refused move ("Sıra sende değil").
void showBoardNotice(BuildContext context, String text) {
  final overlay = Overlay.maybeOf(context);
  if (overlay == null) return;
  late OverlayEntry e;
  e = OverlayEntry(builder: (_) => _Notice(text: text, onDone: () => e.remove()));
  overlay.insert(e);
}

class _Notice extends StatefulWidget {
  const _Notice({required this.text, required this.onDone});
  final String text;
  final VoidCallback onDone;

  @override
  State<_Notice> createState() => _NoticeState();
}

class _NoticeState extends State<_Notice> {
  double _o = 0;
  Timer? _t;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? setState(() => _o = 1) : null);
    _t = Timer(const Duration(milliseconds: 1900), () {
      if (!mounted) return;
      setState(() => _o = 0);
      _t = Timer(const Duration(milliseconds: 250), widget.onDone);
    });
  }

  @override
  void dispose() {
    _t?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => IgnorePointer(
        child: Align(
          alignment: const Alignment(0, -0.25),
          child: AnimatedOpacity(
            opacity: _o,
            duration: const Duration(milliseconds: 200),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 10),
              decoration: BoxDecoration(color: const Color(0xE6181210), borderRadius: BorderRadius.circular(22), border: Border.all(color: GameMat.glassBorder)),
              child: Text(widget.text, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w600, fontSize: 14, decoration: TextDecoration.none)),
            ),
          ),
        ),
      );
}

/// Tabular figures for clocks and counters (no jumping digits).
const tabular = [FontFeature.tabularFigures()];
