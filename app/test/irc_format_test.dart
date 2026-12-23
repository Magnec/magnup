import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/irc_format.dart';
import 'package:magnup/core/models.dart';

void main() {
  test('bold, colors and reset match format.rs', () {
    final s = parseIrcFormatting('a \x02kalın\x02 \x0304,01kırmızı\x0F son');
    expect(s.map((e) => e.text).toList(), ['a ', 'kalın', ' ', 'kırmızı', ' son']);
    expect(s[1].bold, true);
    expect(s[3].fg, mircPalette[4]);
    expect(s[3].bg, mircPalette[1]);
    expect(s[4].fg, null);
  });
  test('plain text without codes is one span', () {
    expect(StyledSpan.listFromJson(null, 'merhaba').single.text, 'merhaba');
    expect(StyledSpan.listFromJson(null, '\x02#sesli\x02').single.bold, true);
  });
  test('hex color', () {
    final s = parseIrcFormatting('\x04FF8800turuncu');
    expect(s.single.fg!.toARGB32(), 0xFFFF8800);
  });
}
