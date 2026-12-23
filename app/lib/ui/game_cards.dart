// Playing cards for pişti, batak and King (karar 0048; docs/OYUN-TASARIM.md §10). Every
// card is drawn here as vector paths, so it is crisp at any size and owes nothing to
// anyone's card art: an ivory face with a thin printed frame, the usual corner indices
// (A K Q J, as on the decks sold in Turkey) with the suit under them, the classic pip
// layouts, and court cards as two-headed figures drawn from simple shapes. The back is a
// deep red with a gold eight-pointed star lattice (sekiz köşeli yıldız) and a medallion.
//
// A card on the wire is {id, s, r}: id = suit * 13 + rank - 2; suits 0 maça ♠, 1 kupa ♥,
// 2 karo ♦, 3 sinek ♣; ranks 2–14 (11 vale, 12 kız, 13 papaz, 14 as).

import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'game_kit.dart';
import '../l10n/l10n.dart';

// ------------------------------------------------------------------ names

int cardSuit(int id) => id ~/ 13;
int cardRank(int id) => id % 13 + 2;

List<String> get suitNames => [for (var i = 0; i < 4; i++) l10n.cardSuitName('$i')];
const suitGlyphs = ['♠', '♥', '♦', '♣'];

/// The rank printed in the corner: A K Q J 10 … 2.
String rankIndex(int r) => switch (r) { 14 => 'A', 13 => 'K', 12 => 'Q', 11 => 'J', _ => '$r' };

/// "Maça papazı", "King of spades" (lower case unless [capital]).
String cardName(int id, {bool capital = true}) {
  final name = l10n.cardName('${cardRank(id)}', '${cardSuit(id)}');
  return capital ? name : name.toLowerCase();
}

const cardRed1 = Color(0xFFC4202F);
const cardBlack1 = Color(0xFF1B1B1F);
Color suitColor(int suit) => suit == 1 || suit == 2 ? cardRed1 : cardBlack1;

// ------------------------------------------------------------------ suit shapes

/// A suit symbol in the square [r].
Path suitPath(int suit, Rect r) {
  final x = r.left, y = r.top, w = r.width, h = r.height;
  Offset p(double a, double b) => Offset(x + a * w, y + b * h);
  final path = Path();
  switch (suit) {
    case 1: // kupa
      path
        ..moveTo(p(0.5, 0.97).dx, p(0.5, 0.97).dy)
        ..cubicTo(p(0.36, 0.80).dx, p(0.36, 0.80).dy, p(0.02, 0.58).dx, p(0.02, 0.58).dy, p(0.02, 0.32).dx, p(0.02, 0.32).dy)
        ..cubicTo(p(0.02, 0.12).dx, p(0.02, 0.12).dy, p(0.17, 0.02).dx, p(0.17, 0.02).dy, p(0.29, 0.02).dx, p(0.29, 0.02).dy)
        ..cubicTo(p(0.41, 0.02).dx, p(0.41, 0.02).dy, p(0.48, 0.10).dx, p(0.48, 0.10).dy, p(0.5, 0.20).dx, p(0.5, 0.20).dy)
        ..cubicTo(p(0.52, 0.10).dx, p(0.52, 0.10).dy, p(0.59, 0.02).dx, p(0.59, 0.02).dy, p(0.71, 0.02).dx, p(0.71, 0.02).dy)
        ..cubicTo(p(0.83, 0.02).dx, p(0.83, 0.02).dy, p(0.98, 0.12).dx, p(0.98, 0.12).dy, p(0.98, 0.32).dx, p(0.98, 0.32).dy)
        ..cubicTo(p(0.98, 0.58).dx, p(0.98, 0.58).dy, p(0.64, 0.80).dx, p(0.64, 0.80).dy, p(0.5, 0.97).dx, p(0.5, 0.97).dy)
        ..close();
    case 2: // karo
      path
        ..moveTo(p(0.5, 0.0).dx, p(0.5, 0.0).dy)
        ..quadraticBezierTo(p(0.70, 0.30).dx, p(0.70, 0.30).dy, p(0.90, 0.5).dx, p(0.90, 0.5).dy)
        ..quadraticBezierTo(p(0.70, 0.70).dx, p(0.70, 0.70).dy, p(0.5, 1.0).dx, p(0.5, 1.0).dy)
        ..quadraticBezierTo(p(0.30, 0.70).dx, p(0.30, 0.70).dy, p(0.10, 0.5).dx, p(0.10, 0.5).dy)
        ..quadraticBezierTo(p(0.30, 0.30).dx, p(0.30, 0.30).dy, p(0.5, 0.0).dx, p(0.5, 0.0).dy)
        ..close();
    case 0: // maça
      path
        ..moveTo(p(0.5, 0.02).dx, p(0.5, 0.02).dy)
        ..cubicTo(p(0.62, 0.20).dx, p(0.62, 0.20).dy, p(0.98, 0.38).dx, p(0.98, 0.38).dy, p(0.98, 0.60).dx, p(0.98, 0.60).dy)
        ..cubicTo(p(0.98, 0.76).dx, p(0.98, 0.76).dy, p(0.86, 0.84).dx, p(0.86, 0.84).dy, p(0.74, 0.84).dx, p(0.74, 0.84).dy)
        ..cubicTo(p(0.64, 0.84).dx, p(0.64, 0.84).dy, p(0.56, 0.79).dx, p(0.56, 0.79).dy, p(0.53, 0.72).dx, p(0.53, 0.72).dy)
        ..cubicTo(p(0.55, 0.84).dx, p(0.55, 0.84).dy, p(0.60, 0.93).dx, p(0.60, 0.93).dy, p(0.70, 0.99).dx, p(0.70, 0.99).dy)
        ..lineTo(p(0.30, 0.99).dx, p(0.30, 0.99).dy)
        ..cubicTo(p(0.40, 0.93).dx, p(0.40, 0.93).dy, p(0.45, 0.84).dx, p(0.45, 0.84).dy, p(0.47, 0.72).dx, p(0.47, 0.72).dy)
        ..cubicTo(p(0.44, 0.79).dx, p(0.44, 0.79).dy, p(0.36, 0.84).dx, p(0.36, 0.84).dy, p(0.26, 0.84).dx, p(0.26, 0.84).dy)
        ..cubicTo(p(0.14, 0.84).dx, p(0.14, 0.84).dy, p(0.02, 0.76).dx, p(0.02, 0.76).dy, p(0.02, 0.60).dx, p(0.02, 0.60).dy)
        ..cubicTo(p(0.02, 0.38).dx, p(0.02, 0.38).dy, p(0.38, 0.20).dx, p(0.38, 0.20).dy, p(0.5, 0.02).dx, p(0.5, 0.02).dy)
        ..close();
    default: // sinek
      path
        ..addOval(Rect.fromCircle(center: p(0.5, 0.27), radius: w * 0.215))
        ..addOval(Rect.fromCircle(center: p(0.255, 0.58), radius: w * 0.215))
        ..addOval(Rect.fromCircle(center: p(0.745, 0.58), radius: w * 0.215))
        ..addRect(Rect.fromLTRB(p(0.42, 0.30).dx, p(0.42, 0.30).dy, p(0.58, 0.66).dx, p(0.58, 0.66).dy))
        ..moveTo(p(0.47, 0.62).dx, p(0.47, 0.62).dy)
        ..cubicTo(p(0.46, 0.80).dx, p(0.46, 0.80).dy, p(0.40, 0.92).dx, p(0.40, 0.92).dy, p(0.30, 0.99).dx, p(0.30, 0.99).dy)
        ..lineTo(p(0.70, 0.99).dx, p(0.70, 0.99).dy)
        ..cubicTo(p(0.60, 0.92).dx, p(0.60, 0.92).dy, p(0.54, 0.80).dx, p(0.54, 0.80).dy, p(0.53, 0.62).dx, p(0.53, 0.62).dy)
        ..close();
      path.fillType = PathFillType.nonZero;
  }
  return path;
}

void _drawSuit(Canvas canvas, int suit, Rect r, {Color? color, bool flip = false}) {
  if (flip) {
    canvas.save();
    canvas.translate(r.center.dx, r.center.dy);
    canvas.rotate(math.pi);
    canvas.translate(-r.center.dx, -r.center.dy);
  }
  canvas.drawPath(suitPath(suit, r), Paint()..color = color ?? suitColor(suit));
  if (flip) canvas.restore();
}

/// A suit symbol as a widget (trump badges, bid buttons, score sheets).
class SuitIcon extends StatelessWidget {
  const SuitIcon(this.suit, {super.key, this.size = 18, this.color});
  final int suit;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) => Semantics(
        label: suitNames[suit],
        child: SizedBox(width: size, height: size, child: CustomPaint(painter: _SuitPainter(suit, color))),
      );
}

class _SuitPainter extends CustomPainter {
  _SuitPainter(this.suit, this.color);
  final int suit;
  final Color? color;

  @override
  void paint(Canvas canvas, Size size) => _drawSuit(canvas, suit, Offset.zero & size, color: color);

  @override
  bool shouldRepaint(_SuitPainter o) => o.suit != suit || o.color != color;
}

// ------------------------------------------------------------------ the card

/// A playing card: [id] null shows the back.
class PlayingCard extends StatelessWidget {
  const PlayingCard({super.key, required this.id, required this.width, this.dim = false, this.glow = false, this.shadow = 1});
  final int? id;
  final double width;
  final bool dim, glow;

  /// 0 (lying flat in a stack) to 1 (held, lifted).
  final double shadow;

  static const ratio = 1.4;

  @override
  Widget build(BuildContext context) {
    final h = width * ratio;
    final radius = width * 0.075;
    return Semantics(
      label: id == null ? l10n.cardFaceDown : cardName(id!),
      child: Container(
        width: width,
        height: h,
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(radius),
          boxShadow: [
            if (glow) BoxShadow(color: GameMat.gold.withValues(alpha: 0.85), blurRadius: width * 0.18, spreadRadius: width * 0.02),
            if (shadow > 0) BoxShadow(color: Colors.black.withValues(alpha: 0.22 + 0.2 * shadow), blurRadius: 2 + width * 0.08 * shadow, offset: Offset(0, 1 + width * 0.04 * shadow)),
          ],
        ),
        child: RepaintBoundary(
          child: CustomPaint(
            painter: id == null ? const CardBackPainter() : CardFacePainter(id!),
            foregroundPainter: dim ? const _DimPainter() : null,
          ),
        ),
      ),
    );
  }
}

class _DimPainter extends CustomPainter {
  const _DimPainter();

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRRect(RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(size.width * 0.075)), Paint()..color = const Color(0x6B0E0A07));
  }

  @override
  bool shouldRepaint(_DimPainter o) => false;
}

/// Pip centres of 2–10 in the pip area (0..1 both ways); a flag marks pips drawn upside down.
const List<List<(double, double)>> _pips = [
  [],
  [],
  [(0.5, 0.0), (0.5, 1.0)],
  [(0.5, 0.0), (0.5, 0.5), (0.5, 1.0)],
  [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
  [(0.0, 0.0), (1.0, 0.0), (0.5, 0.5), (0.0, 1.0), (1.0, 1.0)],
  [(0.0, 0.0), (1.0, 0.0), (0.0, 0.5), (1.0, 0.5), (0.0, 1.0), (1.0, 1.0)],
  [(0.0, 0.0), (1.0, 0.0), (0.5, 0.25), (0.0, 0.5), (1.0, 0.5), (0.0, 1.0), (1.0, 1.0)],
  [(0.0, 0.0), (1.0, 0.0), (0.5, 0.25), (0.0, 0.5), (1.0, 0.5), (0.5, 0.75), (0.0, 1.0), (1.0, 1.0)],
  [(0.0, 0.0), (1.0, 0.0), (0.0, 1 / 3), (1.0, 1 / 3), (0.5, 0.5), (0.0, 2 / 3), (1.0, 2 / 3), (0.0, 1.0), (1.0, 1.0)],
  [(0.0, 0.0), (1.0, 0.0), (0.5, 1 / 6), (0.0, 1 / 3), (1.0, 1 / 3), (0.0, 2 / 3), (1.0, 2 / 3), (0.5, 5 / 6), (0.0, 1.0), (1.0, 1.0)],
];

class CardFacePainter extends CustomPainter {
  const CardFacePainter(this.id);
  final int id;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width, h = size.height;
    final suit = cardSuit(id), rank = cardRank(id);
    final color = suitColor(suit);
    final outer = RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(w * 0.075));
    // Ivory card stock, a hair darker at the bottom, and its edge.
    canvas.drawRRect(
      outer,
      Paint()..shader = const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Color(0xFFFFFDF7), Color(0xFFF4EEE1)]).createShader(Offset.zero & size),
    );
    canvas.drawRRect(
      outer.deflate(0.4),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = math.max(0.6, w * 0.008)
        ..color = const Color(0xFFBDB29C),
    );

    // Corner indices: rank, the suit under it; the same turned at the bottom right.
    final idxW = w * 0.2;
    final fs = w * (rank == 10 ? 0.18 : 0.205);
    void index() {
      final tp = TextPainter(
        text: TextSpan(
          text: rankIndex(rank),
          style: TextStyle(color: color, fontSize: fs, fontWeight: FontWeight.w800, height: 1, letterSpacing: rank == 10 ? -fs * 0.12 : 0, fontFamilyFallback: const ['DejaVu Serif', 'Noto Serif', 'serif']),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      final cx = w * 0.035 + idxW / 2;
      tp.paint(canvas, Offset(cx - tp.width / 2, h * 0.035));
      final ps = w * 0.13;
      _drawSuit(canvas, suit, Rect.fromCenter(center: Offset(cx, h * 0.035 + tp.height + ps * 0.62), width: ps, height: ps));
    }

    index();
    canvas.save();
    canvas.translate(w, h);
    canvas.rotate(math.pi);
    index();
    canvas.restore();

    // The middle.
    final area = Rect.fromLTRB(w * 0.24, h * 0.12, w * 0.76, h * 0.88);
    if (rank == 14) {
      _ace(canvas, suit, size);
    } else if (rank >= 11) {
      _court(canvas, suit, rank, Rect.fromLTRB(w * 0.2, h * 0.095, w * 0.8, h * 0.905));
    } else {
      final ps = w * (rank >= 9 ? 0.2 : 0.22);
      final inner = area.deflate(ps * 0.5);
      for (final (px, py) in _pips[rank]) {
        final c = Offset(inner.left + px * inner.width, inner.top + py * inner.height);
        _drawSuit(canvas, suit, Rect.fromCenter(center: c, width: ps, height: ps), flip: py > 0.5);
      }
    }
  }

  void _ace(Canvas canvas, int suit, Size size) {
    final w = size.width, h = size.height;
    final big = w * (suit == 0 ? 0.52 : 0.42);
    final r = Rect.fromCenter(center: Offset(w / 2, h / 2), width: big, height: big);
    if (suit == 0) {
      // The ace of spades gets its ornament: a fine ring and a scroll under the spade.
      canvas.drawCircle(
        Offset(w / 2, h / 2),
        big * 0.68,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = math.max(0.6, w * 0.01)
          ..color = cardBlack1.withValues(alpha: 0.55),
      );
      canvas.drawCircle(
        Offset(w / 2, h / 2),
        big * 0.62,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = math.max(0.4, w * 0.005)
          ..color = cardBlack1.withValues(alpha: 0.35),
      );
    }
    _drawSuit(canvas, suit, r);
    // A soft highlight on the symbol.
    canvas.save();
    canvas.clipPath(suitPath(suit, r));
    canvas.drawCircle(r.topLeft + Offset(big * 0.3, big * 0.28), big * 0.32, Paint()..color = Colors.white.withValues(alpha: 0.14));
    canvas.restore();
  }

  /// A court card: a framed panel with a two-headed figure (top half, and the same turned).
  void _court(Canvas canvas, int suit, int rank, Rect frame) {
    final w = frame.width;
    final red = suit == 1 || suit == 2;
    // Each court of a colour has its own robe so the four kings are told apart.
    final robes = [const Color(0xFF2B4C8C), const Color(0xFFB3262F), const Color(0xFF1F7A5A), const Color(0xFF6B3D8F)];
    final robe = robes[suit];
    final trim = const Color(0xFFE0A93B);
    final ink = red ? const Color(0xFF7A1018) : const Color(0xFF161616);
    final rr = RRect.fromRectAndRadius(frame, Radius.circular(w * 0.04));
    canvas.drawRRect(rr, Paint()..color = const Color(0xFFFBF5E6));
    canvas.save();
    canvas.clipRRect(rr);
    void half() {
      final cx = frame.center.dx;
      final top = frame.top;
      final hh = frame.height / 2;
      // Robe: shoulders and body down to the middle line.
      final body = Path()
        ..moveTo(frame.left + w * 0.06, top + hh)
        ..quadraticBezierTo(frame.left + w * 0.08, top + hh * 0.62, cx - w * 0.22, top + hh * 0.56)
        ..lineTo(cx + w * 0.22, top + hh * 0.56)
        ..quadraticBezierTo(frame.right - w * 0.08, top + hh * 0.62, frame.right - w * 0.06, top + hh)
        ..close();
      canvas.drawPath(body, Paint()..color = robe);
      // Gold borders down the robe and a patterned collar.
      final trimP = Paint()
        ..color = trim
        ..style = PaintingStyle.stroke
        ..strokeWidth = w * 0.035;
      canvas.drawLine(Offset(cx - w * 0.1, top + hh * 0.6), Offset(cx - w * 0.14, top + hh), trimP);
      canvas.drawLine(Offset(cx + w * 0.1, top + hh * 0.6), Offset(cx + w * 0.14, top + hh), trimP);
      final collar = Path()
        ..moveTo(cx - w * 0.2, top + hh * 0.56)
        ..quadraticBezierTo(cx, top + hh * 0.74, cx + w * 0.2, top + hh * 0.56)
        ..quadraticBezierTo(cx, top + hh * 0.64, cx - w * 0.2, top + hh * 0.56)
        ..close();
      canvas.drawPath(collar, Paint()..color = rank == 12 ? const Color(0xFFF4E9CF) : trim);
      // Small suit symbols woven into the robe.
      for (final dx in [-0.28, 0.28]) {
        _drawSuit(canvas, suit, Rect.fromCenter(center: Offset(cx + w * dx, top + hh * 0.86), width: w * 0.09, height: w * 0.09), color: trim.withValues(alpha: 0.9));
      }
      // Head.
      final head = Offset(cx, top + hh * 0.38);
      final hr = w * 0.125;
      // Hair (or a beard for the king) behind the face.
      final hair = Paint()..color = rank == 13 ? const Color(0xFF7A5A3A) : (rank == 12 ? const Color(0xFF3B2A20) : const Color(0xFFA86B35));
      if (rank == 12) {
        canvas.drawOval(Rect.fromCenter(center: head + Offset(0, hr * 0.5), width: hr * 2.6, height: hr * 2.9), hair);
      } else {
        canvas.drawCircle(head + Offset(0, -hr * 0.1), hr * 1.15, hair);
      }
      canvas.drawCircle(head, hr, Paint()..color = const Color(0xFFF1CFA8));
      if (rank == 13) {
        // Beard.
        final beard = Path()
          ..moveTo(head.dx - hr * 0.95, head.dy + hr * 0.1)
          ..quadraticBezierTo(head.dx, head.dy + hr * 2.1, head.dx + hr * 0.95, head.dy + hr * 0.1)
          ..quadraticBezierTo(head.dx, head.dy + hr * 0.95, head.dx - hr * 0.95, head.dy + hr * 0.1)
          ..close();
        canvas.drawPath(beard, hair);
      }
      // Eyes and a mouth: a few strokes.
      final feature = Paint()
        ..color = const Color(0xFF3A2A20)
        ..strokeWidth = math.max(0.5, w * 0.012)
        ..strokeCap = StrokeCap.round;
      canvas.drawLine(head + Offset(-hr * 0.45, -hr * 0.1), head + Offset(-hr * 0.2, -hr * 0.1), feature);
      canvas.drawLine(head + Offset(hr * 0.2, -hr * 0.1), head + Offset(hr * 0.45, -hr * 0.1), feature);
      if (rank != 13) canvas.drawLine(head + Offset(-hr * 0.18, hr * 0.45), head + Offset(hr * 0.18, hr * 0.45), feature..color = const Color(0xFFB0464A));
      // Headwear: a crown (papaz), a tiara (kız), a feathered cap (vale).
      final gold = Paint()..color = trim;
      if (rank == 13) {
        final crown = Path()
          ..moveTo(head.dx - hr * 1.0, head.dy - hr * 0.7)
          ..lineTo(head.dx - hr * 1.05, head.dy - hr * 1.75)
          ..lineTo(head.dx - hr * 0.5, head.dy - hr * 1.2)
          ..lineTo(head.dx, head.dy - hr * 1.95)
          ..lineTo(head.dx + hr * 0.5, head.dy - hr * 1.2)
          ..lineTo(head.dx + hr * 1.05, head.dy - hr * 1.75)
          ..lineTo(head.dx + hr * 1.0, head.dy - hr * 0.7)
          ..close();
        canvas.drawPath(crown, gold);
        canvas.drawCircle(Offset(head.dx, head.dy - hr * 1.05), hr * 0.18, Paint()..color = red ? const Color(0xFF2B4C8C) : const Color(0xFFB3262F));
      } else if (rank == 12) {
        final tiara = Path()
          ..moveTo(head.dx - hr * 0.95, head.dy - hr * 0.75)
          ..quadraticBezierTo(head.dx, head.dy - hr * 1.9, head.dx + hr * 0.95, head.dy - hr * 0.75)
          ..quadraticBezierTo(head.dx, head.dy - hr * 1.25, head.dx - hr * 0.95, head.dy - hr * 0.75)
          ..close();
        canvas.drawPath(tiara, gold);
        canvas.drawCircle(Offset(head.dx, head.dy - hr * 1.38), hr * 0.16, Paint()..color = Colors.white);
      } else {
        final cap = Path()
          ..moveTo(head.dx - hr * 1.15, head.dy - hr * 0.55)
          ..quadraticBezierTo(head.dx - hr * 0.2, head.dy - hr * 1.9, head.dx + hr * 1.1, head.dy - hr * 0.7)
          ..close();
        canvas.drawPath(cap, Paint()..color = robe);
        final feather = Path()
          ..moveTo(head.dx + hr * 0.6, head.dy - hr * 1.0)
          ..quadraticBezierTo(head.dx + hr * 1.9, head.dy - hr * 1.9, head.dx + hr * 2.0, head.dy - hr * 0.6)
          ..quadraticBezierTo(head.dx + hr * 1.5, head.dy - hr * 1.2, head.dx + hr * 0.6, head.dy - hr * 1.0)
          ..close();
        canvas.drawPath(feather, gold);
      }
      // What each holds: a sceptre, a flower, a staff.
      final hold = Paint()
        ..color = rank == 12 ? const Color(0xFF3F8A4A) : const Color(0xFF8A6A3A)
        ..strokeWidth = w * 0.03
        ..strokeCap = StrokeCap.round;
      final hx = frame.left + w * 0.2;
      canvas.drawLine(Offset(hx, top + hh * 0.98), Offset(hx + w * 0.04, top + hh * 0.42), hold);
      if (rank == 13) {
        canvas.drawCircle(Offset(hx + w * 0.045, top + hh * 0.38), w * 0.045, gold);
      } else if (rank == 12) {
        for (var k = 0; k < 5; k++) {
          final a = k * 2 * math.pi / 5;
          canvas.drawCircle(Offset(hx + w * 0.045 + math.cos(a) * w * 0.04, top + hh * 0.38 + math.sin(a) * w * 0.04), w * 0.028, Paint()..color = red ? cardRed1 : const Color(0xFFE7B6C8));
        }
        canvas.drawCircle(Offset(hx + w * 0.045, top + hh * 0.38), w * 0.022, gold);
      } else {
        final blade = Path()
          ..moveTo(hx + w * 0.04, top + hh * 0.30)
          ..lineTo(hx + w * 0.1, top + hh * 0.42)
          ..lineTo(hx - w * 0.02, top + hh * 0.42)
          ..close();
        canvas.drawPath(blade, Paint()..color = const Color(0xFFB8C0C8));
      }
      // The suit at the top right of the panel.
      _drawSuit(canvas, suit, Rect.fromLTWH(frame.right - w * 0.2, top + w * 0.05, w * 0.14, w * 0.14));
    }

    half();
    canvas.save();
    canvas.translate(frame.center.dx, frame.center.dy);
    canvas.rotate(math.pi);
    canvas.translate(-frame.center.dx, -frame.center.dy);
    half();
    canvas.restore();
    canvas.restore();
    // The line between the halves and the printed frame.
    canvas.drawLine(Offset(frame.left, frame.center.dy), Offset(frame.right, frame.center.dy), Paint()
      ..color = ink.withValues(alpha: 0.35)
      ..strokeWidth = math.max(0.5, w * 0.008));
    canvas.drawRRect(
      rr,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = math.max(0.7, w * 0.016)
        ..color = ink.withValues(alpha: 0.8),
    );
  }

  @override
  bool shouldRepaint(CardFacePainter o) => o.id != id;
}

/// The back: deep red, a gold eight-pointed star lattice, a medallion in the middle.
class CardBackPainter extends CustomPainter {
  const CardBackPainter();

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width, h = size.height;
    final outer = RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(w * 0.075));
    canvas.drawRRect(outer, Paint()..color = const Color(0xFFF8F3E8));
    final inner = RRect.fromRectAndRadius(Rect.fromLTRB(w * 0.06, w * 0.06, w - w * 0.06, h - w * 0.06), Radius.circular(w * 0.045));
    canvas.drawRRect(
      inner,
      Paint()..shader = const RadialGradient(radius: 0.9, colors: [Color(0xFF9E2430), Color(0xFF6E1219)]).createShader(inner.outerRect),
    );
    canvas.save();
    canvas.clipRRect(inner);
    // Star lattice: two squares turned 45° make an eight-pointed star.
    final cell = math.max(6.0, w * 0.2);
    final gold = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = math.max(0.5, w * 0.012)
      ..color = const Color(0xFFE2B45A).withValues(alpha: 0.55);
    final r = cell * 0.36;
    for (var y = inner.top - cell / 2; y < inner.bottom + cell; y += cell) {
      for (var x = inner.left - cell / 2; x < inner.right + cell; x += cell) {
        final c = Offset(x, y);
        for (final a in [0.0, math.pi / 4]) {
          final p = Path();
          for (var k = 0; k < 4; k++) {
            final ang = a + k * math.pi / 2 + math.pi / 4;
            final pt = c + Offset(math.cos(ang) * r * 1.2, math.sin(ang) * r * 1.2);
            k == 0 ? p.moveTo(pt.dx, pt.dy) : p.lineTo(pt.dx, pt.dy);
          }
          p.close();
          canvas.drawPath(p, gold);
        }
        // Links between the stars.
        canvas.drawLine(c + Offset(r * 1.2, 0), c + Offset(cell - r * 1.2, 0), gold);
        canvas.drawLine(c + Offset(0, r * 1.2), c + Offset(0, cell - r * 1.2), gold);
      }
    }
    canvas.restore();
    // The medallion.
    final mc = Offset(w / 2, h / 2);
    final mr = w * 0.2;
    canvas.drawCircle(mc, mr * 1.08, Paint()..color = const Color(0xFF6E1219));
    canvas.drawCircle(
      mc,
      mr,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = math.max(0.8, w * 0.02)
        ..color = const Color(0xFFE2B45A),
    );
    final star = Path();
    for (var k = 0; k < 16; k++) {
      final rad = k.isEven ? mr * 0.78 : mr * 0.38;
      final ang = -math.pi / 2 + k * math.pi / 8;
      final pt = mc + Offset(math.cos(ang) * rad, math.sin(ang) * rad);
      k == 0 ? star.moveTo(pt.dx, pt.dy) : star.lineTo(pt.dx, pt.dy);
    }
    star.close();
    canvas.drawPath(star, Paint()..color = const Color(0xFFE2B45A));
    canvas.drawCircle(mc, mr * 0.2, Paint()..color = const Color(0xFF9E2430));
    canvas.drawRRect(
      inner,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = math.max(0.6, w * 0.012)
        ..color = const Color(0xFFE2B45A).withValues(alpha: 0.8),
    );
    canvas.drawRRect(
      outer.deflate(0.4),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = math.max(0.6, w * 0.008)
        ..color = const Color(0xFFBDB29C),
    );
  }

  @override
  bool shouldRepaint(CardBackPainter o) => false;
}

// ------------------------------------------------------------------ lobby pictures

/// The picture on a card game's lobby card: a few cards on felt, the game's own way.
class CardGamePreview extends StatelessWidget {
  const CardGamePreview(this.kind, {super.key});
  final String kind;

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, c) {
        final w = c.maxWidth.isFinite ? c.maxWidth : 240.0;
        final h = c.maxHeight.isFinite ? c.maxHeight : w * 0.56;
        final cw = math.min(w / 4.6, h / 1.6);
        final ch = cw * PlayingCard.ratio;
        final cx = w / 2, cy = h / 2;
        Widget at(int? id, double dx, double dy, double angle, {double shadow = 1}) => Positioned(
              left: cx + dx - cw / 2,
              top: cy + dy - ch / 2,
              child: Transform.rotate(angle: angle, child: PlayingCard(id: id, width: cw, shadow: shadow)),
            );
        final cards = switch (kind) {
          // A pişti: a lone seven on the pile and its twin coming down on it.
          'pisti' => [
              at(null, -cw * 1.25, cw * 0.05, -0.1, shadow: 0.4),
              at(null, -cw * 1.22, cw * 0.02, -0.08, shadow: 0.4),
              at(18, cw * 0.1, cw * 0.05, -0.12),
              at(5, cw * 0.38, -cw * 0.08, 0.16),
              at(9 + 26 + 13, cw * 1.45, cw * 0.12, 0.08),
            ],
          // A batak trick: four cards in a cross, the trump on top.
          'batak' => [
              at(11, 0, -cw * 0.42, 0.04),
              at(26 + 10, -cw * 0.62, 0, -0.18),
              at(26 + 6, cw * 0.62, 0, 0.16),
              at(13 + 12, 0, cw * 0.42, -0.05),
            ],
          // King: the rıfkı (kupa papazı) and the four queens fanned.
          _ => [
              for (var k = 0; k < 4; k++) at(k * 13 + 10, (k - 1.5) * cw * 0.52, cw * 0.1 + (k - 1.5).abs() * cw * 0.08, (k - 1.5) * 0.14),
              at(13 + 11, cw * 1.55, -cw * 0.1, 0.12),
            ],
        };
        return ClipRect(child: Stack(clipBehavior: Clip.none, children: cards));
      });
}

/// A small fan of cards: the drawn icon of the card games (lists, the replay title).
class CardFanIcon extends StatelessWidget {
  const CardFanIcon({super.key, this.size = 22, this.kind = 'batak'});
  final double size;
  final String kind;

  @override
  Widget build(BuildContext context) {
    final cw = size * 0.52;
    final ids = switch (kind) { 'pisti' => [9, 13 + 9], 'king' => [13 + 11, 10], _ => [12, 13 + 12] };
    return SizedBox(
      width: size,
      height: size,
      child: Stack(clipBehavior: Clip.none, children: [
        Positioned(left: size * 0.08, top: size * 0.12, child: Transform.rotate(angle: -0.25, child: PlayingCard(id: ids[0], width: cw, shadow: 0.3))),
        Positioned(left: size * 0.4, top: size * 0.1, child: Transform.rotate(angle: 0.2, child: PlayingCard(id: ids[1], width: cw, shadow: 0.5))),
      ]),
    );
  }
}
