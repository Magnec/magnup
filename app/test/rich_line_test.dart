import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/ui/messages.dart';

void main() {
  testWidgets('RichLineText keeps mono style', (t) async {
    final spans = StyledSpan.listFromJson([
      {'text': 'Komut: ', 'style': {'bold': false, 'italic': false, 'underline': false, 'strikethrough': false, 'monospace': false, 'fg': null, 'bg': null}},
      {'text': '/join #magnup', 'style': {'bold': false, 'italic': false, 'underline': false, 'strikethrough': false, 'monospace': true, 'fg': null, 'bg': null}},
    ], '');
    expect(spans[1].mono, isTrue);
    await t.pumpWidget(MaterialApp(home: Scaffold(body: RichLineText(spans: spans, style: const TextStyle(fontSize: 15), nicks: const {}, myNick: ''))));
    final rich = t.widget<RichText>(find.byType(RichText).first);
    final all = <TextSpan>[];
    rich.text.visitChildren((s) { if (s is TextSpan && s.text != null) all.add(s); return true; });
    expect(all.any((s) => s.text == '/join #magnup' && s.style?.fontFamily == 'JetBrainsMono'), isTrue);
  });
}
