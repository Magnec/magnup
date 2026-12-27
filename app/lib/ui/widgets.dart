// Small shared pieces: avatars, role icons, "Yakında" badge.

import 'package:flutter/material.dart';

import '../core/models.dart';
import '../core/plat/plat.dart' as plat;
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

/// Shows a short "coming soon" message for features that are not built yet.
void comingSoon(BuildContext context, String feature) {
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(
      content: Text(l10n.comingSoonSnack(feature)),
      behavior: SnackBarBehavior.floating,
      width: snackWidth(context, 360),
      duration: const Duration(seconds: 2),
    ));
}

/// The width of a floating snack bar: [w] where it fits, else the whole screen width
/// (a fixed width wider than a small phone is an error in Flutter).
double? snackWidth(BuildContext context, [double w = 380]) => MediaQuery.sizeOf(context).width < w + 32 ? null : w;

/// Lays [child] out at least [minHeight] tall and lets it scroll when the space is
/// shorter (a phone on its side, the keyboard open, very large text), instead of
/// overflowing. A focused text field inside is still scrolled into view.
class MinHeightScroll extends StatelessWidget {
  const MinHeightScroll({super.key, required this.minHeight, required this.child});

  final double minHeight;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(builder: (context, c) {
      if (!c.hasBoundedHeight || c.maxHeight >= minHeight) return child;
      return SingleChildScrollView(child: SizedBox(height: minHeight, child: child));
    });
  }
}

/// [MinHeightScroll]'s usual minimum for a screen with a header, a list and a message
/// box: grows with the text size.
double screenMinHeight(BuildContext context) => 240 + 150 * MediaQuery.textScalerOf(context).scale(1).clamp(1.0, 2.0);

/// Gives a dialog a text to edit and lets go of it when the dialog is really gone (not when
/// it is told to close: it still draws the text while it fades out).
class WithText extends StatefulWidget {
  const WithText({super.key, this.text = '', required this.builder});
  final String text;
  final Widget Function(BuildContext context, TextEditingController text) builder;

  @override
  State<WithText> createState() => _WithTextState();
}

class _WithTextState extends State<WithText> {
  late final _text = TextEditingController(text: widget.text);

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.builder(context, _text);
}

/// A filled button whose action runs once at a time: while it runs the button is
/// disabled and shows a small spinner, so a double tap cannot send a request twice.
class AsyncFilledButton extends StatefulWidget {
  const AsyncFilledButton({super.key, required this.onPressed, required this.child, this.style});
  final Future<void> Function()? onPressed;
  final Widget child;
  final ButtonStyle? style;

  @override
  State<AsyncFilledButton> createState() => _AsyncFilledButtonState();
}

class _AsyncFilledButtonState extends State<AsyncFilledButton> {
  bool _busy = false;

  Future<void> _run() async {
    setState(() => _busy = true);
    try {
      await widget.onPressed!();
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) => FilledButton(
        style: widget.style,
        onPressed: widget.onPressed == null || _busy ? null : _run,
        child: _busy ? const SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2)) : widget.child,
      );
}

class SoonBadge extends StatelessWidget {
  const SoonBadge({super.key});

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
      decoration: BoxDecoration(
        color: MagnupColors.border,
        borderRadius: BorderRadius.circular(10),
      ),
      child: Text(l10n.comingSoonBadge, style: TextStyle(fontSize: 10.5, color: MagnupColors.muted)),
    );
  }
}

/// A colored circle with the first letter of the nick (IRC has no profile photos).
class NickAvatar extends StatelessWidget {
  const NickAvatar({
    super.key,
    required this.nick,
    this.size = 40,
    this.online,
    this.away = false,
    this.dnd = false,
    this.imagePath,
    this.accountId,
    this.stranger = false,
  });

  /// Somebody on another network: whoever has the same name here is not them, so no picture.
  final bool stranger;

  /// The account (server) the nick belongs to; its picture comes from that server. Null:
  /// the selected server, where most lists live.
  final String? accountId;

  /// "Rahatsız etme": red dot with a dash.
  final bool dnd;

  /// Show this picture instead of the letter (otherwise our own avatar for our nick).
  final String? imagePath;

  final String nick;
  final double size;

  /// Shows a yellow moon instead of the green dot.
  final bool away;

  /// Draws a green status dot when true, gray when false, nothing when null.
  final bool? online;

  @override
  Widget build(BuildContext context) {
    final color = MagnupColors.nick(nick);
    final fg = color.computeLuminance() > 0.35 ? const Color(0xFF0A0F1E) : Colors.white;
    final letter = nick.isEmpty ? '?' : upperCase(nick.characters.first);
    // Our own picture (local only for now, karar 0027).
    final app = context.dependOnInheritedWidgetOfExactType<AppScope>()?.notifier;
    final avatar = imagePath ?? (!stranger && app != null && app.avatarPath != null && app.isMyNick(nick) ? app.avatarPath : null);
    // On a Magnup server everyone's picture comes from the server.
    final owner = accountId != null ? app?.sessions[accountId] : app?.current;
    final remote = imagePath == null && !stranger ? owner?.avatars[nick.toLowerCase()] : null;
    final ImageProvider? picture =
        remote != null ? NetworkImage(remote) : (avatar != null ? plat.fileImage(avatar) : null);
    return SizedBox(
      width: size,
      height: size,
      child: Stack(clipBehavior: Clip.none, children: [
        Container(
          width: size,
          height: size,
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            gradient: LinearGradient(
              begin: AlignmentDirectional.topStart,
              end: AlignmentDirectional.bottomEnd,
              colors: [color.withValues(alpha: 0.95), color.withValues(alpha: 0.55)],
            ),
          ),
          alignment: Alignment.center,
          foregroundDecoration: picture == null
              ? null
              : BoxDecoration(
                  shape: BoxShape.circle,
                  image: DecorationImage(image: picture, fit: BoxFit.cover, onError: (_, __) {}),
                ),
          child: Text(letter,
              style: TextStyle(
                  fontSize: size * 0.42, fontWeight: FontWeight.w700, color: fg)),
        ),
        if (online != null)
          PositionedDirectional(
            end: -1,
            bottom: -1,
            child: Container(
              width: size * 0.34,
              height: size * 0.34,
              decoration: BoxDecoration(
                color: dnd ? MagnupColors.danger : (away ? MagnupColors.panel : (online! ? MagnupColors.online : MagnupColors.muted)),
                shape: BoxShape.circle,
                border: Border.all(color: MagnupColors.panel, width: 2),
              ),
              child: dnd
                  ? Center(
                      child: Container(
                        width: size * 0.16,
                        height: size * 0.045 + 1,
                        decoration: BoxDecoration(color: Colors.white, borderRadius: BorderRadius.circular(2)),
                      ),
                    )
                  : away
                  ? FittedBox(child: Icon(Icons.nightlight_round, color: MagnupColors.warning, size: size * 0.3))
                  : null,
            ),
          ),
      ]),
    );
  }
}

/// A Magnup role (karar 0039): its emoji if it has one, otherwise a shield in its colour.
class MagnupRoleBadge extends StatelessWidget {
  const MagnupRoleBadge({super.key, required this.role, this.size = 16});

  final MRole? role;
  final double size;

  @override
  Widget build(BuildContext context) {
    final r = role;
    if (r == null) return SizedBox(width: size, height: size);
    if (r.icon != null && r.icon!.isNotEmpty) return Text(r.icon!, style: TextStyle(fontSize: size - 2, height: 1));
    return Icon(Icons.shield_rounded, size: size, color: r.colorValue ?? MagnupColors.muted);
  }
}

/// Role icon as in the mockup: crown, shield, star, diamond, mic.
class RoleIcon extends StatelessWidget {
  const RoleIcon({super.key, required this.role, this.size = 16});

  final String role;
  final double size;

  @override
  Widget build(BuildContext context) {
    final color = MagnupColors.role(role);
    return switch (role) {
      'Owner' => CustomPaint(size: Size(size, size), painter: _CrownPainter(color)),
      'Admin' => Icon(Icons.shield, size: size, color: color),
      'Moderator' => Icon(Icons.verified_user_rounded, size: size, color: color),
      'Manager' => Icon(Icons.star_rounded, size: size + 2, color: color),
      'Founder' => CustomPaint(size: Size(size, size), painter: _CrownPainter(color)),
      'Sop' => Icon(Icons.shield, size: size, color: color),
      'Aop' => Icon(Icons.star_rounded, size: size + 2, color: color),
      'Op' => Icon(Icons.diamond, size: size, color: color),
      'Voice' => Icon(Icons.mic, size: size, color: color),
      'Vip' => Icon(Icons.add_circle_rounded, size: size, color: color, semanticLabel: 'VIP'),
      _ => SizedBox(width: size, height: size),
    };
  }
}

class _CrownPainter extends CustomPainter {
  _CrownPainter(this.color);
  final Color color;

  @override
  void paint(Canvas canvas, Size s) {
    final w = s.width, h = s.height;
    final path = Path()
      ..moveTo(w * 0.08, h * 0.30)
      ..lineTo(w * 0.30, h * 0.55)
      ..lineTo(w * 0.50, h * 0.18)
      ..lineTo(w * 0.70, h * 0.55)
      ..lineTo(w * 0.92, h * 0.30)
      ..lineTo(w * 0.82, h * 0.78)
      ..lineTo(w * 0.18, h * 0.78)
      ..close();
    canvas.drawPath(path, Paint()..color = color);
    canvas.drawRRect(
      RRect.fromLTRBR(w * 0.18, h * 0.82, w * 0.82, h * 0.94, Radius.circular(h * 0.04)),
      Paint()..color = color,
    );
  }

  @override
  bool shouldRepaint(_CrownPainter old) => old.color != color;
}

/// A rounded dark card, the building block of the mockup's layout.
class PanelCard extends StatelessWidget {
  const PanelCard({super.key, required this.child, this.padding = EdgeInsets.zero});

  final Widget child;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    // Phones: full-bleed, no card edges eating the narrow screen.
    final phone = MediaQuery.sizeOf(context).width < 600;
    return Container(
      padding: padding,
      decoration: BoxDecoration(
        color: MagnupColors.panel,
        borderRadius: phone ? null : BorderRadius.circular(16),
        border: phone ? null : Border.all(color: MagnupColors.border),
      ),
      clipBehavior: phone ? Clip.none : Clip.antiAlias,
      child: child,
    );
  }
}

/// Brand names are the same in every language.
String networkName(String n) => const {'telegram': 'Telegram', 'whatsapp': 'WhatsApp', 'matrix': 'Matrix', 'slack': 'Slack', 'discord': 'Discord'}[n] ?? n;

/// Small tag with the network's name, where [BotTag] would be.
class BridgeTag extends StatelessWidget {
  const BridgeTag({super.key, required this.network});
  final String network;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
        decoration: BoxDecoration(color: MagnupColors.muted.withValues(alpha: 0.18), borderRadius: BorderRadius.circular(4)),
        child: Text(networkName(network), style: TextStyle(fontSize: 10.5, fontWeight: FontWeight.w700, color: MagnupColors.muted)),
      );
}

/// Small "BOT" tag next to the names of bot and webhook accounts.
class BotTag extends StatelessWidget {
  const BotTag({super.key});

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
      decoration: BoxDecoration(color: MagnupColors.link.withValues(alpha: 0.2), borderRadius: BorderRadius.circular(4)),
      child: Text('BOT', style: TextStyle(fontSize: 10, fontWeight: FontWeight.w800, letterSpacing: 0.4, color: MagnupColors.link)),
    );
  }
}
