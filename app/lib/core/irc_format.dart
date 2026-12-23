// mIRC formatting codes, the Dart twin of magnup-irc's format.rs.
//
// The desktop app gets spans from the Rust core; the web app has no Rust core, so it
// parses here. The two must agree.
import 'package:flutter/painting.dart';

import 'models.dart';

final _codes = RegExp(r'[\x02\x03\x04\x0F\x11\x16\x1D\x1E\x1F]');

bool hasIrcCodes(String s) => _codes.hasMatch(s);

List<StyledSpan> parseIrcFormatting(String input) {
  final out = <StyledSpan>[];
  var bold = false, italic = false, underline = false, strike = false, mono = false;
  Color? fg, bg;
  final text = StringBuffer();
  void flush() {
    if (text.isEmpty) return;
    final t = text.toString();
    text.clear();
    final last = out.isEmpty ? null : out.last;
    if (last != null && last.bold == bold && last.italic == italic && last.underline == underline &&
        last.strike == strike && last.mono == mono && last.fg == fg && last.bg == bg) {
      out[out.length - 1] = last.withText(last.text + t);
    } else {
      out.add(StyledSpan(t, bold: bold, italic: italic, underline: underline, strike: strike, mono: mono, fg: fg, bg: bg));
    }
  }

  Color? pal(int n) => n >= 0 && n < mircPalette.length ? mircPalette[n] : null;
  bool digit(int i) => i < input.length && input.codeUnitAt(i) >= 0x30 && input.codeUnitAt(i) <= 0x39;
  bool hex(int i) => i < input.length && RegExp(r'[0-9A-Fa-f]').hasMatch(input[i]);
  // Up to two digits at i; returns (value, used).
  (int?, int) digits(int i) {
    if (!digit(i)) return (null, 0);
    if (digit(i + 1)) return (int.parse(input.substring(i, i + 2)), 2);
    return (int.parse(input[i]), 1);
  }

  (Color?, int) hex6(int i) {
    for (var k = 0; k < 6; k++) {
      if (!hex(i + k)) return (null, 0);
    }
    return (Color(0xFF000000 | int.parse(input.substring(i, i + 6), radix: 16)), 6);
  }

  var i = 0;
  while (i < input.length) {
    final c = input.codeUnitAt(i);
    switch (c) {
      case 0x02 || 0x1D || 0x1F || 0x1E || 0x11 || 0x0F || 0x16:
        flush();
        i++;
        switch (c) {
          case 0x02: bold = !bold;
          case 0x1D: italic = !italic;
          case 0x1F: underline = !underline;
          case 0x1E: strike = !strike;
          case 0x11: mono = !mono;
          case 0x0F:
            bold = italic = underline = strike = mono = false;
            fg = bg = null;
          case 0x16:
            final t = fg;
            fg = bg;
            bg = t;
        }
      case 0x03:
        flush();
        i++;
        final (f, used) = digits(i);
        i += used;
        if (f == null) {
          fg = bg = null;
        } else {
          fg = f == 99 ? null : pal(f);
          if (i < input.length && input[i] == ',') {
            final (b, u2) = digits(i + 1);
            if (b != null) {
              bg = b == 99 ? null : pal(b);
              i += 1 + u2;
            }
          }
        }
      case 0x04:
        flush();
        i++;
        final (f, used) = hex6(i);
        i += used;
        if (f == null) {
          fg = bg = null;
        } else {
          fg = f;
          if (i < input.length && input[i] == ',') {
            final (b, u2) = hex6(i + 1);
            if (b != null) {
              bg = b;
              i += 1 + u2;
            }
          }
        }
      default:
        text.writeCharCode(c);
        i++;
    }
  }
  flush();
  return out.isEmpty ? [const StyledSpan('')] : out;
}
