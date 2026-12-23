// Renders mIRC-formatted spans.

import 'package:flutter/material.dart';

import '../core/models.dart';
import 'theme.dart';

List<InlineSpan> ircSpans(List<StyledSpan> spans, TextStyle base) {
  return spans.map((s) {
    final decorations = <TextDecoration>[
      if (s.underline) TextDecoration.underline,
      if (s.strike) TextDecoration.lineThrough,
    ];
    return TextSpan(
      text: s.text,
      style: base.copyWith(
        fontWeight: s.bold ? FontWeight.w700 : base.fontWeight,
        fontStyle: s.italic ? FontStyle.italic : base.fontStyle,
        decoration: decorations.isEmpty ? null : TextDecoration.combine(decorations),
        decorationThickness: s.strike ? 2 : null,
        fontFamily: s.mono ? 'JetBrainsMono' : base.fontFamily,
        fontSize: s.mono && base.fontSize != null ? base.fontSize! * 0.92 : base.fontSize,
        color: s.fg ?? base.color,
        // Inline code gets a soft background, like code in other chat apps.
        backgroundColor: s.bg ?? (s.mono ? MagnupColors.text.withValues(alpha: 0.10) : null),
      ),
    );
  }).toList();
}

/// Removes mIRC formatting codes (used for topics in single-line headers).
String stripIrc(String text) {
  return text
      .replaceAll(RegExp(r'\x03(\d{1,2}(,\d{1,2})?)?'), '')
      .replaceAll(RegExp(r'\x04([0-9a-fA-F]{6}(,[0-9a-fA-F]{6})?)?'), '')
      .replaceAll(RegExp(r'[\x02\x0F\x11\x16\x1D\x1E\x1F]'), '');
}
