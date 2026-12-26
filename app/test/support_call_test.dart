// Calls with a site's visitor (5.0 K3e): the app calls the conversation, shows the visitor by
// name and never as an account.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/support_model.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/home_page.dart';
import 'package:magnup/ui/scope.dart';

import 'support_fixture.dart';

void main() {
  testWidgets('answering a visitor who asks', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final app = supportAt(conv: 1);
    final s = app.sessions['a']!;
    final sent = <Map<String, dynamic>>[];
    app.debugCore = (cmd) {
      if (cmd['cmd'] == 'magnup_request') {
        final m = cmd['m'] as String;
        sent.add({'m': m, ...?(cmd['p'] as Map?)?.cast<String, dynamic>()});
        final r = m == 'call.start'
            ? {'id': 4, 'room': 'call:4', 'from': 'deniz', 'to': 'visitor~4', 'video': true, 'online': true, 'push': false, 'guest': {'name': 'Selin Arslan', 'ws': 7, 'conversation': 3}}
            : <String, dynamic>{};
        Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, cmd['req'] as int, r));
      }
      return {'ok': true};
    };
    s.support.asks.add(SupportAsk(7, 3, 'Selin Arslan', true));
    await tester.pumpWidget(AppScope(state: app, child: const MaterialApp(localizationsDelegates: AppLocalizations.localizationsDelegates, supportedLocales: AppLocalizations.supportedLocales, home: HomePage())));
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tap(find.text(l10n.callAnswer));
    await tester.pump(const Duration(milliseconds: 50));
    await tester.pump(const Duration(milliseconds: 50));
    expect(sent.firstWhere((m) => m['m'] == 'call.start'), {'m': 'call.start', 'ws': 7, 'conversation': 3, 'video': true});
    expect((app.call?.peer, app.call?.shown, app.personName('visitor~4'), app.personName('ece')), ('visitor~4', 'Selin Arslan', 'Selin Arslan', 'ece'));
    expect((app.selectedBuffer, s.support.openConv), ('~support', 3));
    expect(s.find('visitor~4'), isNull, reason: 'no private window for a visitor');
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 60));
  });
}
