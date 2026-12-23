// Drawn game pictures (karar 0047): taş, kağıt, makas, the quiz's lamp and the leader's
// crown, painted like the rest of the game art (soft light from the top left, a shadow
// under each object) instead of system emoji, so they look the same on every device.

import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'game_kit.dart';
import '../l10n/l10n.dart';

/// Taş, kağıt or makas ('tas', 'kagit', 'makas').
class RpsIcon extends StatelessWidget {
  const RpsIcon(this.kind, {super.key, this.size = 48});
  final String kind;
  final double size;

  @override
  Widget build(BuildContext context) => SizedBox(
        width: size,
        height: size,
        child: CustomPaint(painter: _RpsPainter(kind)),
      );
}

class _RpsPainter extends CustomPainter {
  _RpsPainter(this.kind);
  final String kind;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.width;
    // The shadow the object casts on the card.
    canvas.drawOval(
      Rect.fromCenter(center: Offset(s * 0.52, s * 0.88), width: s * 0.72, height: s * 0.12),
      Paint()
        ..color = Colors.black.withValues(alpha: 0.22)
        ..maskFilter = MaskFilter.blur(BlurStyle.normal, s * 0.03),
    );
    switch (kind) {
      case 'tas':
        _stone(canvas, s);
      case 'kagit':
        _paper(canvas, s);
      case 'makas':
        _scissors(canvas, s);
    }
  }

  void _stone(Canvas canvas, double s) {
    final p = Path()
      ..moveTo(s * 0.18, s * 0.62)
      ..cubicTo(s * 0.10, s * 0.46, s * 0.20, s * 0.28, s * 0.38, s * 0.24)
      ..cubicTo(s * 0.50, s * 0.16, s * 0.70, s * 0.20, s * 0.79, s * 0.34)
      ..cubicTo(s * 0.92, s * 0.48, s * 0.90, s * 0.70, s * 0.76, s * 0.80)
      ..cubicTo(s * 0.62, s * 0.88, s * 0.34, s * 0.88, s * 0.24, s * 0.78)
      ..cubicTo(s * 0.20, s * 0.73, s * 0.19, s * 0.68, s * 0.18, s * 0.62)
      ..close();
    final b = p.getBounds();
    canvas.drawPath(
      p,
      Paint()
        ..shader = const RadialGradient(
          center: Alignment(-0.45, -0.55),
          radius: 1.05,
          colors: [Color(0xFFC9C3B8), Color(0xFF8E887E), Color(0xFF55504A)],
          stops: [0, 0.55, 1],
        ).createShader(b),
    );
    // Speckles of the grain.
    final rnd = math.Random(7);
    canvas.save();
    canvas.clipPath(p);
    for (var i = 0; i < 26; i++) {
      final o = Offset(b.left + rnd.nextDouble() * b.width, b.top + rnd.nextDouble() * b.height);
      canvas.drawCircle(o, s * (0.006 + rnd.nextDouble() * 0.01), Paint()..color = (i.isEven ? Colors.white : Colors.black).withValues(alpha: 0.13));
    }
    // A flat facet catching the light, and a crack.
    final facet = Path()
      ..moveTo(s * 0.30, s * 0.34)
      ..quadraticBezierTo(s * 0.46, s * 0.24, s * 0.62, s * 0.29)
      ..quadraticBezierTo(s * 0.50, s * 0.36, s * 0.36, s * 0.44)
      ..close();
    canvas.drawPath(facet, Paint()..color = Colors.white.withValues(alpha: 0.22));
    canvas.restore();
    canvas.drawPath(
      Path()
        ..moveTo(s * 0.62, s * 0.50)
        ..lineTo(s * 0.68, s * 0.58)
        ..lineTo(s * 0.66, s * 0.66)
        ..lineTo(s * 0.72, s * 0.72),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = s * 0.018
        ..strokeCap = StrokeCap.round
        ..color = const Color(0xFF3E3A35).withValues(alpha: 0.6),
    );
    canvas.drawPath(
      p,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = s * 0.02
        ..color = const Color(0xFF3A3631).withValues(alpha: 0.55),
    );
  }

  void _paper(Canvas canvas, double s) {
    canvas.save();
    canvas.translate(s * 0.5, s * 0.52);
    canvas.rotate(-0.12);
    canvas.translate(-s * 0.5, -s * 0.52);
    final l = s * 0.22, t = s * 0.14, r = s * 0.78, btm = s * 0.86, fold = s * 0.16;
    final sheet = Path()
      ..moveTo(l, t)
      ..lineTo(r - fold, t)
      ..lineTo(r, t + fold)
      ..lineTo(r, btm)
      ..lineTo(l, btm)
      ..close();
    canvas.drawPath(sheet.shift(Offset(s * 0.015, s * 0.025)), Paint()..color = Colors.black.withValues(alpha: 0.18));
    canvas.drawPath(
      sheet,
      Paint()..shader = const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Color(0xFFFFFDF6), Color(0xFFF1E8D2)]).createShader(Rect.fromLTRB(l, t, r, btm)),
    );
    // Ruled lines and a red margin.
    final line = Paint()
      ..color = const Color(0xFF6C8FC7).withValues(alpha: 0.55)
      ..strokeWidth = s * 0.014;
    for (var k = 0; k < 5; k++) {
      final y = t + s * 0.22 + k * s * 0.105;
      canvas.drawLine(Offset(l + s * 0.06, y), Offset(r - s * 0.06, y), line);
    }
    canvas.drawLine(Offset(l + s * 0.13, t + s * 0.04), Offset(l + s * 0.13, btm - s * 0.04), Paint()
      ..color = const Color(0xFFC0262D).withValues(alpha: 0.5)
      ..strokeWidth = s * 0.012);
    // The dog-ear.
    final ear = Path()
      ..moveTo(r - fold, t)
      ..lineTo(r - fold, t + fold)
      ..lineTo(r, t + fold)
      ..close();
    canvas.drawPath(ear, Paint()..color = const Color(0xFFDCCFAE));
    canvas.drawPath(
      sheet,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = s * 0.016
        ..color = const Color(0xFFA89870),
    );
    canvas.restore();
  }

  void _scissors(Canvas canvas, double s) {
    final pivot = Offset(s * 0.5, s * 0.46);
    final steel = Paint()
      ..shader = const LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: [Color(0xFFF4F6F8), Color(0xFFB7BEC6), Color(0xFF7E8791)],
      ).createShader(Offset.zero & Size(s, s));
    final edge = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = s * 0.016
      ..color = const Color(0xFF4F5862);
    // Two blades, opened like a V.
    for (final dir in [-1.0, 1.0]) {
      canvas.save();
      canvas.translate(pivot.dx, pivot.dy);
      canvas.rotate(dir * 0.36);
      final blade = Path()
        ..moveTo(-s * 0.075, s * 0.05)
        ..lineTo(-s * 0.05, -s * 0.36)
        ..quadraticBezierTo(0, -s * 0.44, s * 0.045, -s * 0.34)
        ..lineTo(s * 0.07, s * 0.05)
        ..close();
      canvas.drawPath(blade, steel);
      canvas.drawPath(blade, edge);
      // Sharpened edge highlight.
      canvas.drawLine(Offset(-s * 0.01, -s * 0.33), Offset(-s * 0.02, 0), Paint()
        ..color = Colors.white.withValues(alpha: 0.7)
        ..strokeWidth = s * 0.012);
      canvas.restore();
    }
    // Handles: red rings below the pivot.
    final red = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = s * 0.075
      ..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFFE0453F), Color(0xFF9E1C1C)]).createShader(Offset.zero & Size(s, s));
    for (final dir in [-1.0, 1.0]) {
      final c = Offset(pivot.dx + dir * s * 0.17, pivot.dy + s * 0.27);
      canvas.drawLine(pivot, Offset(c.dx - dir * s * 0.05, c.dy - s * 0.09), Paint()
        ..strokeWidth = s * 0.07
        ..strokeCap = StrokeCap.round
        ..color = const Color(0xFFB72A26));
      canvas.drawOval(Rect.fromCenter(center: c, width: s * 0.26, height: s * 0.21), red);
      canvas.drawArc(Rect.fromCenter(center: c, width: s * 0.26, height: s * 0.21), math.pi * 1.1, math.pi * 0.6, false, Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = s * 0.02
        ..strokeCap = StrokeCap.round
        ..color = Colors.white.withValues(alpha: 0.45));
    }
    // The pivot screw.
    canvas.drawCircle(pivot, s * 0.045, Paint()..shader = const RadialGradient(colors: [Color(0xFFF2C14E), Color(0xFF8A6418)]).createShader(Rect.fromCircle(center: pivot, radius: s * 0.045)));
    canvas.drawCircle(pivot, s * 0.045, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = s * 0.012
      ..color = const Color(0xFF5A4010));
  }

  @override
  bool shouldRepaint(_RpsPainter o) => o.kind != kind;
}

/// The quiz's lamp: a glowing glass bulb on a brass screw.
class QuizLamp extends StatelessWidget {
  const QuizLamp({super.key, this.size = 44});
  final double size;

  @override
  Widget build(BuildContext context) => SizedBox(width: size, height: size, child: CustomPaint(painter: _LampPainter()));
}

class _LampPainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final s = size.width;
    final c = Offset(s * 0.5, s * 0.40);
    final r = s * 0.27;
    canvas.drawCircle(c, r * 1.7, Paint()
      ..color = GameMat.gold.withValues(alpha: 0.28)
      ..maskFilter = MaskFilter.blur(BlurStyle.normal, s * 0.12));
    final glass = Path()
      ..addArc(Rect.fromCircle(center: c, radius: r), math.pi * 0.78, math.pi * 1.44)
      ..lineTo(s * 0.61, s * 0.72)
      ..lineTo(s * 0.39, s * 0.72)
      ..close();
    canvas.drawPath(glass, Paint()..shader = const RadialGradient(center: Alignment(-0.3, -0.4), colors: [Color(0xFFFFF6CF), Color(0xFFF7CF5A), Color(0xFFD99A1E)], stops: [0, 0.5, 1]).createShader(glass.getBounds()));
    // Filament.
    canvas.drawPath(
      Path()
        ..moveTo(s * 0.43, s * 0.62)
        ..lineTo(s * 0.43, s * 0.47)
        ..quadraticBezierTo(s * 0.465, s * 0.40, s * 0.5, s * 0.47)
        ..quadraticBezierTo(s * 0.535, s * 0.40, s * 0.57, s * 0.47)
        ..lineTo(s * 0.57, s * 0.62),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = s * 0.025
        ..strokeCap = StrokeCap.round
        ..color = const Color(0xFF9A5A10),
    );
    canvas.drawCircle(c + Offset(-r * 0.42, -r * 0.42), r * 0.18, Paint()..color = Colors.white.withValues(alpha: 0.75));
    // Brass screw base.
    final base = Rect.fromLTRB(s * 0.38, s * 0.72, s * 0.62, s * 0.88);
    canvas.drawRRect(RRect.fromRectAndRadius(base, Radius.circular(s * 0.03)), Paint()..shader = const LinearGradient(colors: [Color(0xFF8A6418), Color(0xFFE9C46A), Color(0xFF7A5612)]).createShader(base));
    for (var k = 1; k < 3; k++) {
      final y = base.top + base.height * k / 3;
      canvas.drawLine(Offset(base.left, y), Offset(base.right, y), Paint()
        ..color = const Color(0xFF5A4010)
        ..strokeWidth = s * 0.015);
    }
    canvas.drawCircle(Offset(s * 0.5, s * 0.92), s * 0.04, Paint()..color = const Color(0xFF3A2A10));
  }

  @override
  bool shouldRepaint(_LampPainter o) => false;
}

/// A small gold crown (the quiz's leader).
class CrownIcon extends StatelessWidget {
  const CrownIcon({super.key, this.size = 18});
  final double size;

  @override
  Widget build(BuildContext context) => Semantics(
        label: l10n.gameLeading,
        child: SizedBox(width: size, height: size, child: CustomPaint(painter: _CrownPainter())),
      );
}

class _CrownPainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final s = size.width;
    final p = Path()
      ..moveTo(s * 0.12, s * 0.78)
      ..lineTo(s * 0.06, s * 0.30)
      ..lineTo(s * 0.32, s * 0.52)
      ..lineTo(s * 0.5, s * 0.18)
      ..lineTo(s * 0.68, s * 0.52)
      ..lineTo(s * 0.94, s * 0.30)
      ..lineTo(s * 0.88, s * 0.78)
      ..close();
    canvas.drawPath(p, Paint()..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFFFFE08A), Color(0xFFE0A52A), Color(0xFFA8741A)]).createShader(p.getBounds()));
    canvas.drawPath(p, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = s * 0.05
      ..strokeJoin = StrokeJoin.round
      ..color = const Color(0xFF7A5210));
    canvas.drawRect(Rect.fromLTRB(s * 0.12, s * 0.80, s * 0.88, s * 0.9), Paint()..color = const Color(0xFFB8821E));
    for (final x in [0.06, 0.5, 0.94]) {
      canvas.drawCircle(Offset(s * x, x == 0.5 ? s * 0.16 : s * 0.28), s * 0.075, Paint()..color = const Color(0xFFFFF1C2));
    }
    canvas.drawCircle(Offset(s * 0.5, s * 0.62), s * 0.07, Paint()..color = const Color(0xFFC0262D));
  }

  @override
  bool shouldRepaint(_CrownPainter o) => false;
}
