// Okey materials (karar 0044): the ivory tile with its engraved number, the face-down
// back, the opponents' little racks and the lobby card's picture. Everything is painted
// so the tiles stay crisp at any size.

import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'game_kit.dart';
import '../l10n/l10n.dart';

/// Ink of the four colours on ivory: 0 sarı, 1 mavi, 2 siyah, 3 kırmızı.
const okeyInk = [Color(0xFFA66A00), Color(0xFF1C5DB8), Color(0xFF1E1A17), Color(0xFFC0262D)];

/// The same colours readable on dark felt / glass (siyah becomes cream).
const okeyInkOnDark = [Color(0xFFF2B33D), Color(0xFF6EA8FF), Color(0xFFE8D5B0), Color(0xFFFF6B6B)];

List<String> get okeyColorNames => [l10n.okeyYellow, l10n.okeyBlue, l10n.okeyBlack, l10n.okeyRed];

/// Deep green of the false joker's star.
const _fakeInk = Color(0xFF17603A);

/// "Kırmızı 7", "Sahte okey".
String okeyTileName(Map<String, dynamic>? t, {Map<String, dynamic>? okey}) {
  if (t == null) return l10n.okeyFaceDown;
  if (t['fake'] == true) return l10n.okeyFakeJoker;
  final c = (t['c'] as num?)?.toInt() ?? 0, n = (t['n'] as num?)?.toInt() ?? 0;
  final name = '${okeyColorNames[c.clamp(0, 3)]} $n';
  if (okey != null && okey['c'] == t['c'] && okey['n'] == t['n']) return l10n.okeyTileIsJoker(name);
  return name;
}

/// An okey tile. [tile] is `{id, c, n}` or `{id, fake: true}`; null (or [faceDown]) shows
/// the back. [okey] marks the wild tile with a small gold star; a false joker shows which
/// face it stands for in its corner. Height is [width] × [OkeyTile.ratio].
class OkeyTile extends StatelessWidget {
  const OkeyTile({
    super.key,
    required this.tile,
    this.width = 40,
    this.okey,
    this.faceDown = false,
    this.selected = false,
    this.glow = false,
    this.dim = false,
    this.shadow = 1,
  });

  static const ratio = 1.42;

  final Map<String, dynamic>? tile;
  final double width;
  final Map<String, dynamic>? okey;
  final bool faceDown, selected, glow, dim;

  /// 0 flat on the cloth, 1 standing, 2 lifted (selected / dragged).
  final double shadow;

  double get height => width * ratio;

  @override
  Widget build(BuildContext context) {
    final down = faceDown || tile == null || tile!['unknown'] == true;
    return Semantics(
      label: down ? l10n.okeyFaceDown : okeyTileName(tile, okey: okey),
      selected: selected,
      child: SizedBox(
        width: width,
        height: height,
        child: RepaintBoundary(
          child: CustomPaint(
          painter: OkeyTilePainter(
            tile: down ? null : tile,
            okey: okey,
            selected: selected,
            glow: glow,
            dim: dim,
            shadow: shadow,
          ),
        ),
        ),
      ),
    );
  }
}

class OkeyTilePainter extends CustomPainter {
  OkeyTilePainter({this.tile, this.okey, this.selected = false, this.glow = false, this.dim = false, this.shadow = 1});
  final Map<String, dynamic>? tile;
  final Map<String, dynamic>? okey;
  final bool selected, glow, dim;
  final double shadow;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width, h = size.height;
    final depth = math.max(1.5, w * 0.075);
    final r = Radius.circular(w * 0.13);
    final body = RRect.fromRectAndRadius(Rect.fromLTWH(0, 0, w, h), r);
    final face = RRect.fromRectAndRadius(Rect.fromLTWH(0, 0, w, h - depth), r);

    // Shadow on whatever the tile stands on.
    if (shadow > 0) {
      final lift = shadow >= 2;
      canvas.drawRRect(
        body.shift(Offset(lift ? w * 0.06 : w * 0.02, lift ? w * 0.22 : w * 0.06)),
        Paint()
          ..color = Colors.black.withValues(alpha: lift ? 0.42 : 0.38)
          ..maskFilter = MaskFilter.blur(BlurStyle.normal, lift ? w * 0.2 : w * 0.07),
      );
    }
    if (glow || selected) {
      canvas.drawRRect(
        body.inflate(w * 0.05),
        Paint()
          ..color = GameMat.gold.withValues(alpha: selected ? 0.75 : 0.6)
          ..maskFilter = MaskFilter.blur(BlurStyle.normal, w * 0.12),
      );
    }

    // Thickness: the darker ivory side seen below the face.
    canvas.drawRRect(
      body,
      Paint()
        ..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFFCDBF9F), Color(0xFFA8987A)])
            .createShader(Offset.zero & size),
    );
    final down = tile == null;
    // Face.
    canvas.drawRRect(
      face,
      Paint()
        ..shader = LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: down ? const [Color(0xFFEFE6D2), Color(0xFFDCCFB3)] : const [Color(0xFFFBF6EA), GameMat.ivory, GameMat.ivoryShade],
          stops: down ? null : const [0, 0.35, 1],
        ).createShader(face.outerRect),
    );
    // Light top rim and a hairline edge.
    canvas.drawRRect(
      face.deflate(0.6),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = math.max(0.8, w * 0.025)
        ..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xCCFFFFFF), Color(0x00FFFFFF)], stops: [0, 0.4])
            .createShader(face.outerRect),
    );
    canvas.drawRRect(
      body.deflate(0.3),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.7
        ..color = const Color(0xFF9C8C6C).withValues(alpha: 0.8),
    );

    if (down) {
      // The back: a quiet inset panel with a small diamond, like a pressed mark.
      final inset = face.deflate(w * 0.14);
      canvas.drawRRect(
        inset,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = math.max(0.6, w * 0.03)
          ..color = const Color(0xFFB9A983).withValues(alpha: 0.7),
      );
      final c = face.center;
      final d = w * 0.12;
      canvas.drawPath(
        Path()
          ..moveTo(c.dx, c.dy - d * 1.4)
          ..lineTo(c.dx + d, c.dy)
          ..lineTo(c.dx, c.dy + d * 1.4)
          ..lineTo(c.dx - d, c.dy)
          ..close(),
        Paint()..color = const Color(0xFFB9A983).withValues(alpha: 0.6),
      );
    } else if (tile!['fake'] == true) {
      _fake(canvas, face.outerRect, w);
    } else {
      final c = ((tile!['c'] as num?)?.toInt() ?? 0).clamp(0, 3);
      final n = (tile!['n'] as num?)?.toInt() ?? 0;
      final isOkey = okey != null && okey!['c'] == tile!['c'] && okey!['n'] == tile!['n'];
      _number(canvas, face.outerRect, '$n', okeyInk[c], w);
      _motif(canvas, Offset(w / 2, face.outerRect.height * 0.76), w * 0.12, okeyInk[c]);
      if (isOkey) {
        // The wild tile: a thin gold inner line and a little star in the corner.
        canvas.drawRRect(
          face.deflate(w * 0.06),
          Paint()
            ..style = PaintingStyle.stroke
            ..strokeWidth = math.max(1, w * 0.035)
            ..color = const Color(0xFFD9A62E).withValues(alpha: 0.85),
        );
        _star(canvas, Offset(w * 0.8, w * 0.2), w * 0.1, const Color(0xFFD9A62E));
      }
    }
    if (selected) {
      canvas.drawRRect(
        body.deflate(0.6),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = math.max(1.4, w * 0.045)
          ..color = GameMat.gold,
      );
    }
    if (dim) canvas.drawRRect(body, Paint()..color = Colors.black.withValues(alpha: 0.35));
  }

  void _number(Canvas canvas, Rect face, String s, Color ink, double w) {
    final two = s.length > 1;
    final fs = w * (two ? 0.56 : 0.64);
    TextPainter tp(Color c) => TextPainter(
          text: TextSpan(
            text: s,
            style: TextStyle(fontFamily: 'Inter', fontWeight: FontWeight.w800, fontSize: fs, color: c, height: 1, letterSpacing: two ? -fs * 0.06 : 0),
          ),
          textDirection: TextDirection.ltr,
        )..layout();
    final main = tp(ink);
    final sx = two && main.width > w * 0.84 ? (w * 0.84) / main.width : 1.0;
    final cx = face.center.dx, cy = face.top + face.height * 0.38;
    void at(TextPainter p, Offset o) {
      canvas.save();
      canvas.translate(cx + o.dx, cy + o.dy);
      canvas.scale(sx, 1);
      p.paint(canvas, Offset(-p.width / 2, -p.height / 2));
      canvas.restore();
    }

    // Engraved: a dark lip at the top of the cut, light where the bottom edge catches light.
    final e = math.max(0.5, w * 0.022);
    at(tp(Colors.white.withValues(alpha: 0.9)), Offset(0, e));
    at(tp(Color.lerp(ink, Colors.black, 0.55)!.withValues(alpha: 0.55)), Offset(0, -e * 0.7));
    at(main, Offset.zero);
  }

  /// The small round mark under the number (a ring with a dot), as on real tiles.
  void _motif(Canvas canvas, Offset c, double r, Color ink) {
    canvas.drawCircle(c.translate(0, r * 0.12), r, Paint()..color = Colors.white.withValues(alpha: 0.85));
    canvas.drawCircle(c, r, Paint()..color = ink);
    canvas.drawCircle(c, r * 0.55, Paint()..color = GameMat.ivory);
    canvas.drawCircle(c, r * 0.28, Paint()..color = ink);
  }

  void _fake(Canvas canvas, Rect face, double w) {
    final c = Offset(face.center.dx, face.top + face.height * 0.47);
    final r = w * 0.34;
    _star(canvas, c.translate(0, w * 0.025), r, Colors.white.withValues(alpha: 0.9));
    _star(canvas, c, r, _fakeInk);
    _star(canvas, c, r * 0.48, GameMat.ivory);
    // Which face it stands for, small in the corner.
    final o = okey;
    if (o != null && w >= 22) {
      final oc = ((o['c'] as num?)?.toInt() ?? 0).clamp(0, 3);
      final tp = TextPainter(
        text: TextSpan(text: '${o['n']}', style: TextStyle(fontFamily: 'Inter', fontWeight: FontWeight.w800, fontSize: w * 0.2, color: okeyInk[oc], height: 1)),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, Offset(face.right - tp.width - w * 0.1, face.bottom - tp.height - w * 0.08));
    }
  }

  static void _star(Canvas canvas, Offset c, double r, Color color) {
    final p = Path();
    for (var i = 0; i < 10; i++) {
      final a = -math.pi / 2 + i * math.pi / 5;
      final rr = i.isEven ? r : r * 0.45;
      final pt = c + Offset(math.cos(a) * rr, math.sin(a) * rr);
      i == 0 ? p.moveTo(pt.dx, pt.dy) : p.lineTo(pt.dx, pt.dy);
    }
    p.close();
    canvas.drawPath(p, Paint()..color = color);
  }

  @override
  bool shouldRepaint(OkeyTilePainter o) =>
      o.tile?['id'] != tile?['id'] ||
      o.tile?['c'] != tile?['c'] ||
      o.tile?['n'] != tile?['n'] ||
      (o.tile == null) != (tile == null) ||
      o.okey?['c'] != okey?['c'] ||
      o.okey?['n'] != okey?['n'] ||
      o.selected != selected ||
      o.glow != glow ||
      o.dim != dim ||
      o.shadow != shadow;
}

/// An opponent's rack seen across the table: a walnut strip with the backs of [count]
/// tiles standing on it. Horizontal; turn it with [RotatedBox] for the side seats.
class OkeyMiniRack extends StatelessWidget {
  const OkeyMiniRack({super.key, required this.count, required this.tileW, this.depth, this.active = false});
  final int count;
  final double tileW;

  /// Thickness of the rack; by default 1.3 × [tileW].
  final double? depth;
  final bool active;

  static Size sizeFor(double tileW, {double? depth}) => Size(tileW * 15 + tileW * 0.9, depth ?? tileW * 1.3);

  @override
  Widget build(BuildContext context) {
    final s = sizeFor(tileW, depth: depth);
    return SizedBox(width: s.width, height: s.height, child: CustomPaint(painter: _MiniRackPainter(count, tileW, active)));
  }
}

class _MiniRackPainter extends CustomPainter {
  _MiniRackPainter(this.count, this.tw, this.active);
  final int count;
  final double tw;
  final bool active;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width, h = size.height;
    // Seen from across the table: the walnut back of the rack, the tops of the tiles
    // just showing above it.
    final body = RRect.fromRectAndRadius(Rect.fromLTWH(0, h * 0.36, w, h * 0.64), Radius.circular(h * 0.2));
    if (active) {
      canvas.drawRRect(
        body.inflate(3),
        Paint()
          ..color = GameMat.gold.withValues(alpha: 0.6)
          ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 7),
      );
    }
    canvas.drawRRect(
      body.shift(Offset(0, h * 0.12)),
      Paint()
        ..color = Colors.black.withValues(alpha: 0.45)
        ..maskFilter = MaskFilter.blur(BlurStyle.normal, h * 0.18),
    );
    final n = count.clamp(0, 15);
    final x0 = (w - n * tw) / 2;
    for (var i = 0; i < n; i++) {
      final r = RRect.fromRectAndCorners(
        Rect.fromLTWH(x0 + i * tw + 0.6, h * 0.04, tw - 1.2, h * 0.5),
        topLeft: Radius.circular(tw * 0.22),
        topRight: Radius.circular(tw * 0.22),
      );
      canvas.drawRRect(
        r,
        Paint()
          ..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFFFBF5E8), Color(0xFFD9CCAE)]).createShader(r.outerRect),
      );
      canvas.drawRRect(
        r,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 0.6
          ..color = const Color(0xFF8E7E5E),
      );
    }
    canvas.drawRRect(
      body,
      Paint()
        ..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFF7A5232), GameMat.wood, GameMat.woodEdge]).createShader(body.outerRect),
    );
    // Grain hint and a bright top edge.
    final grain = Paint()
      ..color = GameMat.woodDark.withValues(alpha: 0.5)
      ..strokeWidth = 0.6;
    for (var k = 1; k <= 2; k++) {
      final y = body.top + body.height * k / 3;
      canvas.drawLine(Offset(body.left + h * 0.3, y), Offset(body.right - h * 0.3, y + 0.4), grain);
    }
    canvas.drawLine(
      Offset(body.left + h * 0.2, body.top + 0.8),
      Offset(body.right - h * 0.2, body.top + 0.8),
      Paint()
        ..color = Colors.white.withValues(alpha: 0.28)
        ..strokeWidth = 1,
    );
  }

  @override
  bool shouldRepaint(_MiniRackPainter o) => o.count != count || o.tw != tw || o.active != active;
}

/// Lobby card art: a corner of the felt table under the walnut rim, the pile and the
/// face-up indicator on the cloth, a run, the false joker and a set on the rack.
class OkeyPreview extends StatelessWidget {
  const OkeyPreview({super.key});

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, c) {
        final w = c.maxWidth.isFinite ? c.maxWidth : 240.0;
        final h = c.maxHeight.isFinite ? c.maxHeight : w * 0.56;
        final tw = math.min(w / 8.3, h / 2.35);
        final th = tw * OkeyTile.ratio;
        const okey = {'c': 3, 'n': 8};
        final row = <Map<String, dynamic>>[
          {'id': 1, 'c': 3, 'n': 5},
          {'id': 2, 'c': 3, 'n': 6},
          {'id': 3, 'c': 3, 'n': 7},
          {'id': 4, 'fake': true},
          {'id': 5, 'c': 1, 'n': 11},
          {'id': 6, 'c': 2, 'n': 11},
          {'id': 7, 'c': 0, 'n': 11},
        ];
        final rackW = tw * (row.length + 0.55) + tw * 0.6;
        final rackH = th + tw * 0.5;
        final rackL = (w - rackW) / 2;
        final rim = math.max(5.0, h * 0.06);
        final upper = h - rackH + tw * 0.1 - rim;
        final ct = math.min(tw * 1.0, upper * 0.62 / OkeyTile.ratio);
        final cy = rim + (upper - ct * OkeyTile.ratio) / 2;
        return ClipRect(
          child: Stack(children: [
            Positioned.fill(child: CustomPaint(painter: FeltPainter(seed: 7))),
            // The table's walnut edge along the top.
            Positioned(left: -rim, right: -rim, top: -rim, height: rim * 2, child: CustomPaint(painter: WoodPainter(radius: rim, seed: 3))),
            // The pile (a few backs) and the indicator, a little turned on the cloth.
            for (var k = 2; k >= 0; k--)
              Positioned(
                left: w * 0.5 - ct * 1.35 - k * 1.6,
                top: cy - k * 1.6,
                child: Transform.rotate(angle: -0.06, child: OkeyTile(tile: null, width: ct, shadow: k == 2 ? 1 : 0.4)),
              ),
            Positioned(
              left: w * 0.5 + ct * 0.25,
              top: cy + ct * 0.05,
              child: Transform.rotate(angle: 0.08, child: OkeyTile(tile: const {'id': 0, 'c': 3, 'n': 7}, width: ct, okey: okey)),
            ),
            Positioned(
              left: rackL,
              top: h - rackH + tw * 0.1,
              width: rackW,
              height: rackH,
              child: DecoratedBox(
                decoration: BoxDecoration(borderRadius: BorderRadius.circular(tw * 0.2), boxShadow: const [BoxShadow(color: Color(0x99000000), blurRadius: 16, offset: Offset(0, 6))]),
                child: CustomPaint(painter: WoodPainter(radius: tw * 0.2, seed: 5, base: const Color(0xFF684328))),
              ),
            ),
            // The shelf the tiles stand on.
            Positioned(
              left: rackL + tw * 0.12,
              width: rackW - tw * 0.24,
              top: h - rackH + tw * 0.1 + tw * 0.14 + th - tw * 0.03,
              height: tw * 0.22,
              child: DecoratedBox(
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(tw * 0.08),
                  gradient: const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFF9A6A43), Color(0xFF51341F)]),
                ),
              ),
            ),
            for (var i = 0; i < row.length; i++)
              Positioned(
                left: rackL + tw * 0.3 + i * tw + (i >= 4 ? tw * 0.55 : 0),
                top: h - rackH + tw * 0.1 + tw * 0.14,
                child: OkeyTile(tile: row[i], width: tw * 0.94, okey: okey),
              ),
          ]),
        );
      });
}
