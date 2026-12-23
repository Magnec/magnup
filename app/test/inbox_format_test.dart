import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/inbox_format.dart';
import 'package:magnup/ui/inbox_ui.dart';
import 'package:magnup/ui/scope.dart';

String title(List<TitlePart> parts) => parts.map((p) => p.$1).join();

void main() {
  final now = DateTime(2026, 12, 23, 15, 30); // a Wednesday
  // The Turkish wording (with its suffixes); English has its own group below.
  setUp(() => L10n.set(const Locale('tr')));

  test('day headers', () {
    expect(inboxDay(DateTime(2026, 12, 23, 0, 5), now), 'Bugün');
    expect(inboxDay(DateTime(2026, 12, 22, 23, 59), now), 'Dün');
    expect(inboxDay(DateTime(2026, 12, 18, 12), now), 'Bu hafta');
    expect(inboxDay(DateTime(2026, 12, 16, 12), now), 'Daha eski');
    expect(inboxDay(DateTime(2025, 1, 1), now), 'Daha eski');
  });

  test('relative times', () {
    expect(inboxAgo(now.subtract(const Duration(seconds: 20)), now), 'şimdi');
    expect(inboxAgo(now.subtract(const Duration(minutes: 5)), now), '5 dk');
    expect(inboxAgo(now.subtract(const Duration(hours: 3)), now), '3 sa');
    expect(inboxAgo(DateTime(2026, 12, 22, 20), now), 'dün');
    expect(inboxAgo(DateTime(2026, 12, 21, 9), now), 'Pzt');
    expect(inboxAgo(DateTime(2026, 3, 12), now), '12 Mar');
    expect(inboxAgo(DateTime(2025, 3, 2), now), '02.03.2025');
  });

  test('day headers go before the first item of each day', () {
    final times = [
      now.subtract(const Duration(minutes: 1)),
      now.subtract(const Duration(hours: 2)),
      DateTime(2026, 12, 22, 10),
      DateTime(2026, 12, 19, 10),
      DateTime(2026, 12, 18, 10),
      DateTime(2026, 11, 1),
    ];
    final rows = withDayHeaders(times, (t) => t, now);
    expect(rows.whereType<String>().toList(), ['Bugün', 'Dün', 'Bu hafta', 'Daha eski']);
    expect(rows.length, times.length + 4);
    expect(rows.first, 'Bugün');
    expect(rows[3], 'Dün');
    expect(rows.indexOf('Daha eski'), rows.length - 2);
  });

  test('Turkish locative endings', () {
    expect(turkishLocative('#genel'), 'de');
    expect(turkishLocative('#oyun'), 'da');
    expect(turkishLocative('#sohbet'), 'te');
    expect(turkishLocative('#kitap'), 'ta');
    expect(turkishLocative('#oda3'), 'te');
    expect(turkishLocative('#oda6'), 'da');
    expect(turkishLocative('#müzik'), 'te');
    expect(turkishLocative('#xyz'), 'de');
  });

  test('group titles', () {
    expect(title(inboxGroupTitle(kind: 'mention', people: ['Ece', 'Kerem', 'Ali'], peopleCount: 4, count: 6, channel: '#genel')), "Ece ve 3 kişi seni #genel'de andı");
    expect(title(inboxGroupTitle(kind: 'mention', people: ['Ece', 'Kerem'], peopleCount: 2, count: 2, channel: '#oyun')), "Ece ve Kerem seni #oyun'da andı");
    expect(title(inboxGroupTitle(kind: 'mention', people: ['Ece'], peopleCount: 1, count: 3, channel: '#genel')), "Ece seni #genel'de 3 kez andı");
    expect(title(inboxGroupTitle(kind: 'reply', people: ['Kerem'], peopleCount: 1, count: 1, channel: '#genel')), 'Kerem mesajına yanıt verdi');
    expect(title(inboxGroupTitle(kind: 'reply', people: ['Kerem', 'Ece'], peopleCount: 5, count: 7, channel: '#genel')), 'Kerem ve 4 kişi mesajına yanıt verdi');
    expect(title(inboxGroupTitle(kind: 'thread', people: ['Ece'], peopleCount: 1, count: 2, channel: '#genel')), 'Ece dizine 2 kez yanıt yazdı');
    // Names are the bold parts.
    final parts = inboxGroupTitle(kind: 'mention', people: ['Ece'], peopleCount: 1, count: 1, channel: '#genel');
    expect([for (final p in parts) if (p.$2) p.$1], ['Ece', '#genel']);
  });

  testWidgets('a group row shows who, where and the newest message', (tester) async {
    final app = AppState();
    final info = AccountInfo(
      id: 'a',
      name: 'Test',
      autoconnect: false,
      settings: ServerSettings(host: 'a.example', nick: 'deniz'),
      magnup: MagnupSettings(server: 'https://a.example', username: 'deniz'),
    );
    final s = AccountSession(info);
    s.displayNames['ece'] = 'Ece Yılmaz';
    app.sessions['a'] = s;
    final line = ChatLine(time: DateTime.now().subtract(const Duration(minutes: 5)), kind: LineKind.message, from: 'kerem', spans: const [StyledSpan('@deniz akşam geliyor musun?')], msgid: '9');
    final g = InboxGroup(id: 9, kind: 'mention', buffer: '#genel', line: line, people: ['kerem', 'ece'], peopleCount: 2, count: 2, unread: 1);
    var tapped = false;
    await tester.pumpWidget(AppScope(
      state: app,
      child: MaterialApp(home: Scaffold(body: InboxGroupTile(session: s, group: g, onTap: () => tapped = true))),
    ));
    expect(find.textContaining("kerem ve Ece Yılmaz seni #genel'de andı", findRichText: true), findsOneWidget);
    expect(find.textContaining('akşam geliyor musun?', findRichText: true), findsOneWidget);
    expect(find.text('5 dk'), findsOneWidget);
    await tester.tap(find.byType(InboxGroupTile));
    expect(tapped, isTrue);
  });

  group('English', () {
    setUp(() => L10n.set(const Locale('en')));
    tearDown(() => L10n.set(const Locale('tr')));

    test('day headers and relative times', () {
      expect(inboxDay(DateTime(2026, 12, 23, 0, 5), now), 'Today');
      expect(inboxDay(DateTime(2026, 12, 16, 12), now), 'Older');
      expect(inboxAgo(now.subtract(const Duration(seconds: 20)), now), 'now');
      expect(inboxAgo(now.subtract(const Duration(minutes: 5)), now), '5m');
      expect(inboxAgo(DateTime(2026, 12, 21, 9), now), 'Mon');
      expect(inboxAgo(DateTime(2026, 3, 12), now), 'Mar 12');
      expect(inboxAgo(DateTime(2025, 3, 2), now), '2025-03-02');
    });

    test('group titles have no Turkish suffixes', () {
      expect(title(inboxGroupTitle(kind: 'mention', people: ['Ece', 'Kerem', 'Ali'], peopleCount: 4, count: 6, channel: '#genel')), 'Ece and 3 others mentioned you in #genel');
      expect(title(inboxGroupTitle(kind: 'mention', people: ['Ece'], peopleCount: 1, count: 3, channel: '#oyun')), 'Ece mentioned you in #oyun 3 times');
      expect(title(inboxGroupTitle(kind: 'reply', people: ['Kerem', 'Ece'], peopleCount: 2, count: 2, channel: '#genel')), 'Kerem and Ece replied to your message');
      expect(title(inboxGroupTitle(kind: 'thread', people: [], peopleCount: 0, count: 1, channel: '#genel')), 'Someone replied in your thread');
      final parts = inboxGroupTitle(kind: 'mention', people: ['Ece'], peopleCount: 1, count: 1, channel: '#genel');
      expect([for (final p in parts) if (p.$2) p.$1], ['Ece', '#genel']);
    });
  });
}
