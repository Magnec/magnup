import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/markdown.dart';

void main() {
  test('basic markers', () {
    expect(markdownToIrc('**kalın** yazı'), '\x02kalın\x02 yazı');
    expect(markdownToIrc('bu *italik* bu'), 'bu \x1Ditalik\x1D bu');
    expect(markdownToIrc('bu _italik_ bu'), 'bu \x1Ditalik\x1D bu');
    expect(markdownToIrc('~~eski~~'), '\x1Eeski\x1E');
    expect(markdownToIrc('`ls -la`'), '\x11ls -la\x11');
    expect(markdownToIrc('||sır||'), '\x0301,01sır\x03');
  });

  test('code content is not formatted', () {
    expect(markdownToIrc('`a*b*c`'), '\x11a*b*c\x11');
  });

  test('links and nicks with underscores stay', () {
    expect(markdownToIrc('bak https://ornek.com/a_b_c ve'), 'bak https://ornek.com/a_b_c ve');
    expect(markdownToIrc('selam ali_ ve veli_'), 'selam ali_ ve veli_');
    expect(markdownToIrc('2*3*4 = 24'), '2*3*4 = 24');
    expect(markdownToIrc('snake_case_name'), 'snake_case_name');
  });

  test('escapes', () {
    expect(markdownToIrc(r'\*yıldız\*'), '*yıldız*');
  });
}
