// Settings → Language applies without a restart (docs/COK-DIL.md §6).

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/main.dart';

void main() {
  testWidgets('a language change applies at once', (tester) async {
    final app = AppState()..localeTag = 'en';
    await tester.pumpWidget(MagnupApp(state: app));
    await tester.pump();
    expect(L10n.tag, 'en');
    app.setLocale('tr');
    await tester.pump();
    await tester.pump();
    expect(L10n.tag, 'tr');
    app.setLocale(null);
    await tester.pump();
    await tester.pump();
    // The test device is en-US.
    expect(L10n.tag, 'en');
    await tester.pumpWidget(const SizedBox());
  });
}
