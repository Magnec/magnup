// Markdown-style shortcuts to IRC formatting codes, applied when sending (karar 0030).
//
//   **kalın**  -> \x02 bold      *italik* / _italik_ -> \x1D italic
//   ~~çizili~~ -> \x1E strike    `kod`               -> \x11 monospace
//   ||spoiler|| -> same foreground and background color (classic IRC spoiler)
//
// Links are left alone, and a backslash escapes a marker: \*not italic\*.

import 'links.dart';

const _bold = '\x02', _italic = '\x1D', _strike = '\x1E', _mono = '\x11';

/// Spoiler: black text on black background; Magnup shows it blurred until clicked.
const spoilerOpen = '\x0301,01';
const spoilerClose = '\x03';

final _escapes = {r'\*': '\uE001', r'\_': '\uE002', r'\~': '\uE003', r'\`': '\uE004', r'\|': '\uE005'};
final _unescape = {'\uE001': '*', '\uE002': '_', '\uE003': '~', '\uE004': '`', '\uE005': '|'};

final _code = RegExp(r'`([^`\n]+)`');
final _spoiler = RegExp(r'\|\|(.+?)\|\|');
final _boldRe = RegExp(r'\*\*(?!\s)(.+?)(?<!\s)\*\*');
final _strikeRe = RegExp(r'~~(?!\s)(.+?)(?<!\s)~~');
final _italicStar = RegExp(r'(?<![\p{L}\p{N}*])\*(?![\s*])(.+?)(?<![\s*])\*(?![\p{L}\p{N}*])', unicode: true);
final _italicUnderscore = RegExp(r'(?<![\p{L}\p{N}_])_(?![\s_])(.+?)(?<![\s_])_(?![\p{L}\p{N}_])', unicode: true);

String markdownToIrc(String input) {
  // Leave URLs untouched: convert only the text between them.
  final out = StringBuffer();
  var last = 0;
  for (final m in urlPattern.allMatches(input)) {
    out.write(_convert(input.substring(last, m.start)));
    out.write(m.group(0));
    last = m.end;
  }
  out.write(_convert(input.substring(last)));
  return out.toString();
}

String _convert(String text) {
  if (text.isEmpty) return text;
  var t = text;
  _escapes.forEach((k, v) => t = t.replaceAll(k, v));

  // Code first, and keep its content away from the other rules.
  final codes = <String>[];
  t = t.replaceAllMapped(_code, (m) {
    codes.add(m.group(1)!);
    return '\uE100${String.fromCharCode(0xE200 + codes.length - 1)}';
  });

  t = t.replaceAllMapped(_spoiler, (m) => '$spoilerOpen${m.group(1)}$spoilerClose');
  t = t.replaceAllMapped(_boldRe, (m) => '$_bold${m.group(1)}$_bold');
  t = t.replaceAllMapped(_strikeRe, (m) => '$_strike${m.group(1)}$_strike');
  t = t.replaceAllMapped(_italicStar, (m) => '$_italic${m.group(1)}$_italic');
  t = t.replaceAllMapped(_italicUnderscore, (m) => '$_italic${m.group(1)}$_italic');

  t = t.replaceAllMapped(RegExp('\uE100([\uE200-\uE2FF])'), (m) {
    final i = m.group(1)!.codeUnitAt(0) - 0xE200;
    return '$_mono${codes[i]}$_mono';
  });
  _unescape.forEach((k, v) => t = t.replaceAll(k, v));
  return t;
}
