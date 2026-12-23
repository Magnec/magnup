import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/core/server_layout.dart';
import 'package:magnup/ui/scope.dart';
import 'package:magnup/ui/server_rail.dart';

AppState fakeApp(List<(String, String, bool)> servers) {
  final app = AppState();
  for (final (id, name, magnup) in servers) {
    final info = AccountInfo(
      id: id,
      name: name,
      autoconnect: false,
      settings: ServerSettings(host: '$id.example', nick: 'deniz'),
      magnup: magnup ? MagnupSettings(server: 'https://$id.example', username: 'deniz') : null,
    );
    app.sessions[id] = AccountSession(info)..state = ConnState.connected;
  }
  app.railLayout.sync(app.sessions.keys);
  return app;
}

Widget host(AppState app) => AppScope(
      state: app,
      child: const MaterialApp(home: Scaffold(body: Row(children: [ServerRail(), Expanded(child: SizedBox())]))),
    );

String shape(ServerLayout l) => l.entries
    .map((e) => switch (e) {
          RailServer() => e.id,
          RailFolder() => '[${e.servers.join(' ')}]',
        })
    .join(' ');

Finder item(String id) => find.byKey(ValueKey('rail-$id'));

/// Drags [from] with the mouse to [to]'s point at fraction [fy] of its height.
Future<void> mouseDrag(WidgetTester tester, String from, String to, double fy) async {
  final start = tester.getCenter(item(from));
  final r = tester.getRect(item(to));
  final end = Offset(r.center.dx, r.top + r.height * fy);
  final g = await tester.startGesture(start, kind: PointerDeviceKind.mouse);
  await tester.pump();
  for (var i = 1; i <= 8; i++) {
    await g.moveTo(Offset.lerp(start, end, i / 8)!);
    await tester.pump(const Duration(milliseconds: 16));
  }
  await g.up();
  await tester.pumpAndSettle();
}

void main() {
  final servers = [('a', 'Ayna', false), ('b', 'Bahçe', true), ('c', 'Çarşı', true), ('d', 'Libera', false)];

  testWidgets('servers and IRC networks share one list in the layout order', (tester) async {
    final app = fakeApp(servers);
    app.railLayout.move('d', 'a', after: false);
    await tester.pumpWidget(host(app));
    final ys = [for (final id in ['d', 'a', 'b', 'c']) tester.getCenter(item(id)).dy];
    expect(ys, orderedEquals([...ys]..sort()));
  });

  testWidgets('dragging onto a server makes a folder; between items reorders', (tester) async {
    final app = fakeApp(servers);
    await tester.pumpWidget(host(app));
    await mouseDrag(tester, 'a', 'c', 0.5);
    expect(shape(app.railLayout), 'b [c a] d');
    final f = app.railLayout.folders.single;
    expect(item(f.id), findsOneWidget);
    // Out of the folder: before the first server.
    await mouseDrag(tester, 'a', 'b', 0.1);
    expect(shape(app.railLayout), 'a b [c] d');
    // Into the open folder by dropping next to its server.
    await mouseDrag(tester, 'd', 'c', 0.9);
    expect(shape(app.railLayout), 'a b [c d]');
    // To the end of the list.
    await mouseDrag(tester, 'b', 'd', 0.9);
    expect(shape(app.railLayout), 'a [c d b]');
  });

  testWidgets('the drop line shows while hovering between items', (tester) async {
    final app = fakeApp(servers);
    await tester.pumpWidget(host(app));
    final start = tester.getCenter(item('a'));
    final r = tester.getRect(item('c'));
    final g = await tester.startGesture(start, kind: PointerDeviceKind.mouse);
    await tester.pump();
    for (var i = 1; i <= 6; i++) {
      await g.moveTo(Offset.lerp(start, Offset(r.center.dx, r.top + 4), i / 6)!);
      await tester.pump(const Duration(milliseconds: 16));
    }
    await tester.pump(const Duration(milliseconds: 200));
    final lines = tester.widgetList<AnimatedOpacity>(find.descendant(of: item('c'), matching: find.byType(AnimatedOpacity)));
    expect(lines.where((o) => o.opacity == 1), hasLength(1));
    await g.up();
    await tester.pumpAndSettle();
    expect(shape(app.railLayout), 'b a c d');
  });

  testWidgets('a collapsed folder shows the total unread count', (tester) async {
    final app = fakeApp(servers);
    final f = app.railLayout.combine('b', 'a')!;
    app.sessions['a']!.buffers['#x'] = Buffer('#x')..unread = 3;
    app.sessions['b']!.buffers['#y'] = Buffer('#y')..unread = 4;
    await tester.pumpWidget(host(app));
    expect(item('a'), findsOneWidget);
    await tester.tap(item(f));
    await tester.pumpAndSettle();
    expect(app.railLayout.folder(f)!.collapsed, isTrue);
    expect(item('a'), findsNothing);
    expect(find.descendant(of: item(f), matching: find.text('7')), findsOneWidget);
  });

  testWidgets('right click opens the menu; "Aşağı taşı" moves', (tester) async {
    final app = fakeApp(servers);
    await tester.pumpWidget(host(app));
    await tester.tapAt(tester.getCenter(item('a')), buttons: kSecondaryMouseButton, kind: PointerDeviceKind.mouse);
    await tester.pumpAndSettle();
    expect(find.text('Klasöre ekle…'), findsOneWidget);
    await tester.tap(find.text('Aşağı taşı'));
    await tester.pumpAndSettle();
    expect(shape(app.railLayout), 'b a c d');
  });

  testWidgets('a long press that does not move opens the menu on touch', (tester) async {
    final app = fakeApp(servers);
    await tester.pumpWidget(host(app));
    final g = await tester.startGesture(tester.getCenter(item('b')), kind: PointerDeviceKind.touch);
    await tester.pump(const Duration(milliseconds: 700));
    await g.up();
    await tester.pumpAndSettle();
    expect(find.text('Yukarı taşı'), findsOneWidget);
  });

  testWidgets('"Klasöre ekle…" → "Yeni klasör" asks for a name and colour', (tester) async {
    final app = fakeApp(servers);
    await tester.pumpWidget(host(app));
    await tester.tapAt(tester.getCenter(item('c')), buttons: kSecondaryMouseButton, kind: PointerDeviceKind.mouse);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Klasöre ekle…'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Yeni klasör'));
    await tester.pumpAndSettle();
    expect(find.text('Klasörü adlandır'), findsOneWidget);
    await tester.enterText(find.byType(TextField), 'Oyun');
    await tester.tap(find.bySemanticsLabel('Mor'));
    await tester.tap(find.text('Kaydet'));
    await tester.pumpAndSettle();
    final f = app.railLayout.folderOf('c')!;
    expect(f.name, 'Oyun');
    expect(f.color, 0xFF9B59B6);
    expect(shape(app.railLayout), 'a b [c] d');
  });

  testWidgets('keyboard: Alt+Down moves the focused server, Enter selects', (tester) async {
    final app = fakeApp(servers);
    await tester.pumpWidget(host(app));
    final focus = tester.widget<Focus>(find.descendant(of: item('a'), matching: find.byType(Focus)).first).focusNode!;
    focus.requestFocus();
    await tester.pump();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.altLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.altLeft);
    await tester.pumpAndSettle();
    expect(shape(app.railLayout), 'b a c d');
    expect(focus.hasFocus, isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(app.selectedAccount, 'a');
  });

  testWidgets('screen readers get the move actions', (tester) async {
    final handle = tester.ensureSemantics();
    final app = fakeApp(servers);
    await tester.pumpWidget(host(app));
    final node = tester.getSemantics(find.bySemanticsLabel(RegExp('^Bahçe')));
    final data = node.getSemanticsData();
    expect(data.label, contains('Bahçe'));
    final labels = [for (final id in data.customSemanticsActionIds ?? <int>[]) CustomSemanticsAction.getAction(id)!.label];
    expect(labels, containsAll(['Yukarı taşı', 'Aşağı taşı', 'Klasöre ekle']));
    handle.dispose();
  });
}
