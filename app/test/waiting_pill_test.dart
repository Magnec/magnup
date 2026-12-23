import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/ui/game_alert_ui.dart';
import 'package:magnup/ui/scope.dart';

/// "Masan bekliyor" stays on the main page and goes under dialogs, sheets and other pages
/// (karar 0052 §B2).
/// The pill pulses for ever: let routes and fades finish instead of waiting for quiet.
Future<void> settle(WidgetTester tester) async {
  for (var i = 0; i < 10; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

void main() {
  testWidgets('the waiting pill steps aside for dialogs, sheets and pages', (tester) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final app = AppState()..soundEnabled = false;
    final s = AccountSession(AccountInfo(
      id: 'm',
      name: 'Bahçe',
      autoconnect: false,
      settings: ServerSettings(host: 'm.example', nick: 'deniz'),
      magnup: MagnupSettings(server: 'https://m.example', username: 'deniz'),
    ))
      ..nick = 'deniz'
      ..state = ConnState.connected;
    s.tables[3] = {'id': 3, 'kind': 'okey', 'status': 'waiting', 'seats': ['deniz', null, null, null], 'created': 1};
    app.sessions['m'] = s;
    await tester.pumpWidget(AppScope(
      state: app,
      child: MaterialApp(
        navigatorKey: appNavigatorKey,
        navigatorObservers: [appRoutes],
        builder: (context, child) => Overlay(initialEntries: [
          OverlayEntry(builder: (_) => Stack(children: [child!, const GameAlertLayer()])),
        ]),
        home: Builder(
          builder: (context) => Scaffold(
            body: Center(
              child: Column(mainAxisSize: MainAxisSize.min, children: [
                TextButton(onPressed: () => showDialog<void>(context: context, builder: (_) => const AlertDialog(title: Text('Pencere'))), child: const Text('pencere')),
                TextButton(onPressed: () => showModalBottomSheet<void>(context: context, builder: (_) => const SizedBox(height: 300, child: Text('Sayfa altı'))), child: const Text('alt')),
                TextButton(onPressed: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const Scaffold(body: Text('Ayarlar')))), child: const Text('sayfa')),
              ]),
            ),
          ),
        ),
      ),
    ));
    await settle(tester);
    double opacity() => tester.widget<AnimatedOpacity>(find.byKey(const ValueKey('waiting-pill'))).opacity;
    expect(find.textContaining('Masan bekliyor'), findsOneWidget);
    expect(opacity(), 1);

    for (final open in ['pencere', 'alt', 'sayfa']) {
      await tester.tap(find.text(open));
      await settle(tester);
      expect(opacity(), 0, reason: '$open covers the pill');
      // Taps go to what is open, not to the hidden pill.
      expect(tester.widget<IgnorePointer>(find.ancestor(of: find.byKey(const ValueKey('waiting-pill')), matching: find.byType(IgnorePointer)).first).ignoring, isTrue);
      appNavigatorKey.currentState!.pop();
      await settle(tester);
      expect(opacity(), 1, reason: 'back on the main page after $open');
    }
  });
}
