// Magnup brand: the coral mascot and the "magnup" wordmark (Manrope), from the
// project owner's logo files in assets/brand/ (karar 0028).

import 'package:flutter/material.dart';
import 'package:flutter_svg/flutter_svg.dart';

import 'theme.dart';

/// The mascot alone (app icon, avatars of the app, welcome screen).
class MagnupMascot extends StatelessWidget {
  const MagnupMascot({super.key, this.size = 40});
  final double size;

  @override
  Widget build(BuildContext context) {
    return SvgPicture.asset('assets/brand/maskot.svg', width: size, height: size, semanticsLabel: 'Magnup');
  }
}

/// Mascot + "magnup" text; white text on dark themes, navy on light themes.
class MagnupLogo extends StatelessWidget {
  const MagnupLogo({super.key, this.height = 34});
  final double height;

  @override
  Widget build(BuildContext context) {
    final file = MagnupColors.dark ? 'assets/brand/logo-koyu.svg' : 'assets/brand/logo-acik.svg';
    // viewBox is 480 x 114.
    return SvgPicture.asset(file, height: height, width: height * 480 / 114, semanticsLabel: 'magnup');
  }
}
