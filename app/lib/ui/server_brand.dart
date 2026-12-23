// Sunucu kimliği (karar 0046): a Magnup server's logo, banner, colour, description and
// welcome text, as `hello`/`ready`/`server.updated` carry them in the server info. Used by
// the server rail, the channel list's server card, the home page and the login screen.

import 'package:flutter/material.dart';

import '../core/models.dart';
import 'theme.dart';

extension ServerBrand on AccountSession {
  String? _s(String k) {
    final v = serverInfo?[k];
    return v is String && v.trim().isNotEmpty ? v.trim() : null;
  }

  String? get brandIcon => isMagnup ? _s('icon') : null;
  String? get brandBanner => isMagnup ? _s('banner') : null;
  String? get brandDescription => isMagnup ? _s('description') : null;
  String? get brandWelcome => isMagnup ? _s('welcome') : null;

  /// The server's colour, or null when it has none (#RRGGBB).
  Color? get brandColor {
    final c = isMagnup ? _s('color') : null;
    if (c == null || c.length != 7 || !c.startsWith('#')) return null;
    final v = int.tryParse(c.substring(1), radix: 16);
    return v == null ? null : Color(0xFF000000 | v);
  }
}

String serverInitials(String name) {
  final words = name.replaceAll(RegExp(r'[^A-Za-z0-9ÇĞİÖŞÜçğıöşü]'), ' ') // i18n-ignore
        .trim().split(RegExp(r'\s+')).where((w) => w.isNotEmpty).toList();
  if (words.isEmpty) return '?';
  if (words.length == 1) return words[0].substring(0, words[0].length.clamp(1, 2)).toUpperCase();
  return '${words[0][0]}${words[1][0]}'.toUpperCase();
}

/// The server's logo, or its initials on its colour when it has none.
class ServerLogo extends StatelessWidget {
  const ServerLogo({super.key, required this.session, this.size = 40, this.radius = 11, this.border});
  final AccountSession session;
  final double size;
  final double radius;
  final Color? border;

  @override
  Widget build(BuildContext context) {
    final color = session.brandColor ?? MagnupColors.accent;
    final fallback = Container(
      width: size,
      height: size,
      alignment: Alignment.center,
      decoration: BoxDecoration(color: color.withValues(alpha: 0.16), borderRadius: BorderRadius.circular(radius)),
      child: Text(serverInitials(session.title), style: TextStyle(fontWeight: FontWeight.w800, fontSize: size * 0.36, color: color)),
    );
    final icon = session.brandIcon;
    final child = icon == null
        ? fallback
        : ClipRRect(
            borderRadius: BorderRadius.circular(radius),
            child: Image.network(icon, width: size, height: size, fit: BoxFit.cover, filterQuality: FilterQuality.medium, errorBuilder: (_, __, ___) => fallback),
          );
    if (border == null) return child;
    return Container(
      padding: const EdgeInsets.all(3),
      decoration: BoxDecoration(color: border, borderRadius: BorderRadius.circular(radius + 3)),
      child: child,
    );
  }
}

/// The banner picture (cover), darkened towards the bottom so text on it reads; the
/// server's colour as a gradient when there is no picture.
class ServerBanner extends StatelessWidget {
  const ServerBanner({super.key, required this.session, this.height = 110, this.radius = 12, this.child, this.shade = true});
  final AccountSession session;
  final double height;
  final double radius;
  final Widget? child;
  final bool shade;

  @override
  Widget build(BuildContext context) {
    final color = session.brandColor ?? MagnupColors.accent;
    final gradient = DecoratedBox(
      decoration: BoxDecoration(
        gradient: LinearGradient(colors: [color.withValues(alpha: 0.85), Color.lerp(color, MagnupColors.bg, 0.65)!], begin: AlignmentDirectional.topStart, end: AlignmentDirectional.bottomEnd),
      ),
    );
    final banner = session.brandBanner;
    return ClipRRect(
      borderRadius: BorderRadius.circular(radius),
      child: SizedBox(
        height: height,
        child: Stack(fit: StackFit.expand, children: [
          if (banner == null) gradient else Image.network(banner, fit: BoxFit.cover, filterQuality: FilterQuality.medium, errorBuilder: (_, __, ___) => gradient),
          if (shade)
            const DecoratedBox(
              decoration: BoxDecoration(
                gradient: LinearGradient(colors: [Color(0x00000000), Color(0xB0000000)], begin: Alignment.topCenter, end: Alignment.bottomCenter, stops: [0.35, 1]),
              ),
            ),
          if (child != null) child!,
        ]),
      ),
    );
  }
}
