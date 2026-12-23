import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/ui/irc_text.dart';

void main() {
  test('inline code gets mono font and background', () {
    final spans = ircSpans([const StyledSpan('kod', mono: true), const StyledSpan('düz')], const TextStyle(fontSize: 15));
    final code = spans[0] as TextSpan;
    final plain = spans[1] as TextSpan;
    expect(code.style!.fontFamily, 'JetBrainsMono');
    expect(code.style!.backgroundColor, isNotNull);
    expect(plain.style!.backgroundColor, isNull);
  });
}
