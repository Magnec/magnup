// MSN-style fun: window shake (nudge) and full-screen animations (winks).
// All drawings are our own (CustomPainter), no outside artwork.

import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'scope.dart';
import '../l10n/l10n.dart';

class EffectsLayer extends StatefulWidget {
  const EffectsLayer({super.key, required this.child});
  final Widget child;

  @override
  State<EffectsLayer> createState() => _EffectsLayerState();
}

class _EffectsLayerState extends State<EffectsLayer> with TickerProviderStateMixin {
  late final AnimationController _shake = AnimationController(vsync: this, duration: const Duration(milliseconds: 700));
  late final AnimationController _wink = AnimationController(vsync: this, duration: const Duration(milliseconds: 3400));
  int _shakeSeen = 0;
  int _winkSeen = 0;
  String? _winkName;

  @override
  void dispose() {
    _shake.dispose();
    _wink.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    if (app.shakeSerial != _shakeSeen) {
      _shakeSeen = app.shakeSerial;
      _shake.forward(from: 0);
    }
    if (app.winkSerial != _winkSeen && app.activeWink != null) {
      _winkSeen = app.winkSerial;
      _winkName = app.activeWink;
      _wink.forward(from: 0);
    }
    return Stack(children: [
      AnimatedBuilder(
        animation: _shake,
        child: widget.child,
        builder: (_, child) {
          final t = _shake.value;
          final active = _shake.isAnimating;
          final dx = active ? math.sin(t * math.pi * 16) * 14 * (1 - t) : 0.0;
          final dy = active ? math.cos(t * math.pi * 12) * 5 * (1 - t) : 0.0;
          return Transform.translate(offset: Offset(dx, dy), child: child);
        },
      ),
      Positioned.fill(
        child: IgnorePointer(
          child: AnimatedBuilder(
            animation: _wink,
            builder: (_, __) {
              if (!_wink.isAnimating || _winkName == null) return const SizedBox.shrink();
              return CustomPaint(painter: _painterFor(_winkName!, _wink.value));
            },
          ),
        ),
      ),
    ]);
  }

  CustomPainter _painterFor(String name, double t) => switch (name) {
        'balloon' => BalloonPainter(t),
        'confetti' => ConfettiPainter(t),
        'hearts' => HeartsPainter(t),
        _ => ApplausePainter(t),
      };
}

double _ease(double x) => 1 - math.pow(1 - x.clamp(0.0, 1.0), 3).toDouble();

/// A kid pops in at the bottom left, throws a water balloon at the screen, it bursts.
class BalloonPainter extends CustomPainter {
  BalloonPainter(this.t);
  final double t;

  static const _throwEnd = 0.45;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width, h = size.height;
    // Kid slides in, then out at the end.
    final slideIn = _ease(t / 0.15);
    final slideOut = t > 0.8 ? _ease((t - 0.8) / 0.2) : 0.0;
    final kidX = -160 + 260 * slideIn - 260 * slideOut;
    final kidBase = Offset(kidX, h - 20);
    final armUp = t < 0.22 ? (t / 0.22) : (t < 0.3 ? 1.0 : math.max(0.0, 1 - (t - 0.3) / 0.15));
    _drawKid(canvas, kidBase, armUp);

    final hand = kidBase + Offset(70, -170 - 30 * armUp);
    final target = Offset(w * 0.52, h * 0.42);
    if (t < 0.25) {
      _drawBalloon(canvas, hand, 1, 0);
    } else if (t < _throwEnd) {
      final p = (t - 0.25) / (_throwEnd - 0.25);
      final x = hand.dx + (target.dx - hand.dx) * p;
      final y = hand.dy + (target.dy - hand.dy) * p - math.sin(p * math.pi) * h * 0.25;
      _drawBalloon(canvas, Offset(x, y), 1 + p * 1.6, p * 5);
    } else {
      _drawSplash(canvas, size, target, (t - _throwEnd) / (1 - _throwEnd));
    }
  }

  void _drawBalloon(Canvas canvas, Offset c, double scale, double rot) {
    canvas.save();
    canvas.translate(c.dx, c.dy);
    canvas.rotate(math.sin(rot) * 0.4);
    canvas.scale(scale);
    final body = Path()
      ..moveTo(0, -26)
      ..cubicTo(20, -26, 24, 2, 14, 14)
      ..cubicTo(8, 22, -8, 22, -14, 14)
      ..cubicTo(-24, 2, -20, -26, 0, -26)
      ..close();
    canvas.drawPath(body, Paint()..color = const Color(0xFF38BDF8));
    canvas.drawPath(body, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2
      ..color = const Color(0xFF0369A1));
    canvas.drawOval(const Rect.fromLTWH(-11, -19, 8, 13), Paint()..color = Colors.white.withValues(alpha: 0.7));
    // knot
    canvas.drawPath(
      Path()
        ..moveTo(-4, 20)
        ..lineTo(4, 20)
        ..lineTo(0, 15)
        ..close(),
      Paint()..color = const Color(0xFF0369A1),
    );
    canvas.restore();
  }

  void _drawSplash(Canvas canvas, Size size, Offset c, double p) {
    final fade = (1 - p).clamp(0.0, 1.0);
    // Whole-screen wet tint.
    canvas.drawRect(Offset.zero & size, Paint()..color = const Color(0xFF38BDF8).withValues(alpha: 0.12 * fade));
    // Splat blob.
    final rnd = math.Random(7);
    final blob = Path();
    const n = 18;
    final r0 = 60 + 90 * _ease(p * 3);
    for (var i = 0; i <= n; i++) {
      final a = i / n * math.pi * 2;
      final r = r0 * (0.75 + rnd.nextDouble() * 0.5);
      final pt = c + Offset(math.cos(a) * r, math.sin(a) * r);
      if (i == 0) {
        blob.moveTo(pt.dx, pt.dy);
      } else {
        blob.lineTo(pt.dx, pt.dy);
      }
    }
    blob.close();
    canvas.drawPath(blob, Paint()..color = const Color(0xFF7DD3FC).withValues(alpha: 0.55 * fade));
    // Droplets flying out and dripping down.
    final drop = Paint()..color = const Color(0xFF0EA5E9).withValues(alpha: 0.85 * fade);
    for (var i = 0; i < 26; i++) {
      final a = rnd.nextDouble() * math.pi * 2;
      final speed = 120 + rnd.nextDouble() * 260;
      final d = speed * _ease(p * 1.4);
      final pos = c + Offset(math.cos(a) * d, math.sin(a) * d + 260 * p * p);
      final r = 4 + rnd.nextDouble() * 9;
      canvas.drawCircle(pos, r * (1 - p * 0.5), drop);
    }
    // Drips running down from the splat.
    final drip = Paint()
      ..color = const Color(0xFF38BDF8).withValues(alpha: 0.6 * fade)
      ..strokeWidth = 8
      ..strokeCap = StrokeCap.round;
    for (var i = 0; i < 6; i++) {
      final x = c.dx - 90 + i * 36.0 + rnd.nextDouble() * 10;
      final len = 40 + 220 * p * (0.5 + rnd.nextDouble());
      canvas.drawLine(Offset(x, c.dy + 40), Offset(x, c.dy + 40 + len), drip);
    }
    if (p < 0.6) {
      final tp = TextPainter(
        text: TextSpan(
          text: l10n.effectSlap,
          style: TextStyle(
            fontSize: 54 + 20 * p,
            fontWeight: FontWeight.w900,
            color: Colors.white.withValues(alpha: (1 - p / 0.6)),
            shadows: const [Shadow(color: Color(0xFF0369A1), blurRadius: 0, offset: Offset(3, 3))],
          ),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, c - Offset(tp.width / 2, tp.height / 2 + 120));
    }
  }

  /// A simple, original cartoon kid: cap, smile, striped shirt, throwing arm.
  void _drawKid(Canvas canvas, Offset base, double armUp) {
    final skin = Paint()..color = const Color(0xFFF2C29B);
    final outline = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 3
      ..color = const Color(0xFF3B2A20);
    // legs
    final legs = Paint()..color = const Color(0xFF1E3A8A);
    canvas.drawRRect(RRect.fromLTRBR(base.dx + 22, base.dy - 70, base.dx + 42, base.dy, const Radius.circular(8)), legs);
    canvas.drawRRect(RRect.fromLTRBR(base.dx + 50, base.dy - 70, base.dx + 70, base.dy, const Radius.circular(8)), legs);
    // shoes
    final shoe = Paint()..color = const Color(0xFFEF4444);
    canvas.drawOval(Rect.fromLTWH(base.dx + 14, base.dy - 12, 34, 16), shoe);
    canvas.drawOval(Rect.fromLTWH(base.dx + 46, base.dy - 12, 34, 16), shoe);
    // shirt with stripes
    final shirtRect = RRect.fromLTRBR(base.dx + 12, base.dy - 150, base.dx + 80, base.dy - 62, const Radius.circular(18));
    canvas.drawRRect(shirtRect, Paint()..color = const Color(0xFFF59E0B));
    canvas.save();
    canvas.clipRRect(shirtRect);
    final stripe = Paint()..color = const Color(0xFFFDE68A);
    for (var y = base.dy - 140; y < base.dy - 62; y += 18) {
      canvas.drawRect(Rect.fromLTWH(base.dx + 12, y, 68, 7), stripe);
    }
    canvas.restore();
    canvas.drawRRect(shirtRect, outline);
    // other arm (down)
    canvas.drawLine(Offset(base.dx + 16, base.dy - 135), Offset(base.dx - 4, base.dy - 90),
        Paint()
          ..color = const Color(0xFFF2C29B)
          ..strokeWidth = 13
          ..strokeCap = StrokeCap.round);
    // throwing arm
    final shoulder = Offset(base.dx + 74, base.dy - 135);
    final hand = Offset(base.dx + 70, base.dy - 170 - 30 * armUp);
    final elbow = Offset(base.dx + 96 - 14 * armUp, base.dy - 140 - 20 * armUp);
    final arm = Paint()
      ..color = const Color(0xFFF2C29B)
      ..strokeWidth = 13
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(shoulder, elbow, arm);
    canvas.drawLine(elbow, hand, arm);
    // head
    final head = Offset(base.dx + 46, base.dy - 180);
    canvas.drawCircle(head, 34, skin);
    canvas.drawCircle(head, 34, outline);
    // cap
    final cap = Path()
      ..moveTo(head.dx - 34, head.dy - 6)
      ..arcToPoint(Offset(head.dx + 34, head.dy - 6), radius: const Radius.circular(34))
      ..close();
    canvas.drawPath(cap, Paint()..color = const Color(0xFF2563EB));
    canvas.drawRRect(
        RRect.fromLTRBR(head.dx + 10, head.dy - 12, head.dx + 54, head.dy - 2, const Radius.circular(5)),
        Paint()..color = const Color(0xFF1D4ED8));
    // eyes and mischievous smile
    final eye = Paint()..color = const Color(0xFF1F2937);
    canvas.drawCircle(head + const Offset(-10, 6), 4, eye);
    canvas.drawCircle(head + const Offset(12, 6), 4, eye);
    canvas.drawArc(Rect.fromCenter(center: head + const Offset(2, 14), width: 26, height: 16), 0.2, math.pi - 0.4, false,
        outline..strokeWidth = 3);
    // cheeks
    final cheek = Paint()..color = const Color(0xFFF87171).withValues(alpha: 0.5);
    canvas.drawCircle(head + const Offset(-20, 16), 5, cheek);
    canvas.drawCircle(head + const Offset(24, 16), 5, cheek);
  }

  @override
  bool shouldRepaint(BalloonPainter old) => old.t != t;
}

class ConfettiPainter extends CustomPainter {
  ConfettiPainter(this.t);
  final double t;

  static const _colors = [
    Color(0xFFEF4444), Color(0xFFF59E0B), Color(0xFF10B981), Color(0xFF3B82F6), Color(0xFFA855F7), Color(0xFFEC4899), //
  ];

  @override
  void paint(Canvas canvas, Size size) {
    final rnd = math.Random(3);
    final fade = t > 0.8 ? 1 - (t - 0.8) / 0.2 : 1.0;
    for (var i = 0; i < 160; i++) {
      final x0 = rnd.nextDouble() * size.width;
      final delay = rnd.nextDouble() * 0.35;
      final speed = 0.6 + rnd.nextDouble() * 0.8;
      final p = ((t - delay) * speed * 1.6).clamp(0.0, 2.0);
      if (p <= 0) continue;
      final y = -20 + p * size.height;
      final sway = math.sin(p * 8 + i) * 30;
      final paint = Paint()..color = _colors[i % _colors.length].withValues(alpha: fade);
      canvas.save();
      canvas.translate(x0 + sway, y);
      canvas.rotate(p * 10 + i);
      canvas.drawRect(Rect.fromCenter(center: Offset.zero, width: 10, height: 5 + (i % 3) * 3), paint);
      canvas.restore();
    }
  }

  @override
  bool shouldRepaint(ConfettiPainter old) => old.t != t;
}

Path _heart(Offset c, double s) {
  return Path()
    ..moveTo(c.dx, c.dy + s * 0.35)
    ..cubicTo(c.dx - s, c.dy - s * 0.3, c.dx - s * 0.45, c.dy - s, c.dx, c.dy - s * 0.45)
    ..cubicTo(c.dx + s * 0.45, c.dy - s, c.dx + s, c.dy - s * 0.3, c.dx, c.dy + s * 0.35)
    ..close();
}

class HeartsPainter extends CustomPainter {
  HeartsPainter(this.t);
  final double t;

  @override
  void paint(Canvas canvas, Size size) {
    final rnd = math.Random(11);
    for (var i = 0; i < 40; i++) {
      final x = rnd.nextDouble() * size.width;
      final delay = rnd.nextDouble() * 0.4;
      final p = ((t - delay) / 0.6).clamp(0.0, 1.0);
      if (p <= 0 || p >= 1) continue;
      final y = size.height + 40 - p * (size.height * (0.6 + rnd.nextDouble() * 0.5));
      final s = 18 + rnd.nextDouble() * 30;
      final alpha = p < 0.8 ? 0.9 : 0.9 * (1 - (p - 0.8) / 0.2);
      final color = [const Color(0xFFEC4899), const Color(0xFFEF4444), const Color(0xFFF472B6)][i % 3];
      canvas.drawPath(_heart(Offset(x + math.sin(p * 6 + i) * 25, y), s), Paint()..color = color.withValues(alpha: alpha));
    }
    // Big pulsing heart in the middle.
    final pulse = 1 + 0.12 * math.sin(t * math.pi * 8);
    final a = t < 0.15 ? t / 0.15 : (t > 0.75 ? (1 - t) / 0.25 : 1.0);
    canvas.drawPath(_heart(size.center(Offset.zero), 110 * pulse * _ease(t / 0.2)),
        Paint()..color = const Color(0xFFEC4899).withValues(alpha: 0.85 * a));
  }

  @override
  bool shouldRepaint(HeartsPainter old) => old.t != t;
}

class ApplausePainter extends CustomPainter {
  ApplausePainter(this.t);
  final double t;

  @override
  void paint(Canvas canvas, Size size) {
    final rnd = math.Random(5);
    final fade = t > 0.75 ? (1 - t) / 0.25 : 1.0;
    // Hands popping up all over, bouncing.
    for (var i = 0; i < 22; i++) {
      final pos = Offset(rnd.nextDouble() * size.width, size.height * (0.25 + rnd.nextDouble() * 0.7));
      final delay = rnd.nextDouble() * 0.4;
      final p = (t - delay).clamp(0.0, 1.0);
      if (p <= 0) continue;
      final bounce = math.sin(p * math.pi * 6).abs();
      final tp = TextPainter(
        text: TextSpan(text: '👏', style: TextStyle(fontSize: 34 + 18 * bounce, color: Colors.white.withValues(alpha: fade))),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, pos - Offset(tp.width / 2, tp.height / 2 + bounce * 20));
    }
    final tp = TextPainter(
      text: TextSpan(
        text: l10n.effectClap,
        style: TextStyle(
          fontSize: 72 * (0.8 + 0.2 * math.sin(t * math.pi * 10).abs()),
          fontWeight: FontWeight.w900,
          color: const Color(0xFFFBBF24).withValues(alpha: fade),
          shadows: const [Shadow(color: Color(0xFF92400E), offset: Offset(4, 4))],
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    tp.paint(canvas, size.center(Offset.zero) - Offset(tp.width / 2, tp.height / 2));
  }

  @override
  bool shouldRepaint(ApplausePainter old) => old.t != t;
}
