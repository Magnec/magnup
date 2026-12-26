// The formatting tools over the message box start where the text starts, in channels and in
// private chats; they were in the middle of the box from 4.2.1 to 5.1.0.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/chat_view.dart';
import 'package:magnup/ui/scope.dart';

import 'ui_sweep/harness.dart';

void main() {
  tearDown(() => setLang(Lang.tr));
  for (final buffer in ['#genel', 'zeynep_uzun_bir_kullanici_adi']) {
    for (final dir in TextDirection.values) {
      testWidgets('$buffer, ${dir.name}: the tools start with the text', (tester) async {
        setLang(Lang.tr);
        tester.view.physicalSize = const Size(1280, 800);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.reset);
        await tester.pumpWidget(AppScope(
          state: fakeAt(buffer),
          child: MaterialApp(
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: AppLocalizations.supportedLocales,
            locale: const Locale('tr'),
            home: Directionality(textDirection: dir, child: const Scaffold(body: ChatView())),
          ),
        ));
        await tester.pump(const Duration(milliseconds: 300));
        final bold = tester.getRect(find.byTooltip(l10n.chvBold));
        final text = tester.getRect(find.byType(EditableText).last);
        final off = dir == TextDirection.ltr ? bold.center.dx - text.left : text.right - bold.center.dx;
        expect(off, inInclusiveRange(0, 20), reason: 'bold $bold, text $text');
        await tester.pumpWidget(const SizedBox());
        await tester.pump(const Duration(seconds: 40));
      });
    }
  }
}
