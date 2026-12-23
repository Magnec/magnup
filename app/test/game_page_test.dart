import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/game_page.dart';

void main() {
  test('only https pages, or http on this computer', () {
    expect(gamePageAllowed('https://oyunum.example/dort-tas/'), isTrue);
    expect(gamePageAllowed('http://oyunum.example/'), isFalse);
    expect(gamePageAllowed('http://127.0.0.1:5173/'), isTrue);
    expect(gamePageAllowed('http://localhost:8000/x'), isTrue);
    expect(gamePageAllowed('file:///etc/passwd'), isFalse);
    expect(gamePageAllowed('javascript:alert(1)'), isFalse);
    expect(gamePageAllowed('https://kim@oyunum.example/'), isFalse);
    expect(gamePageAllowed('nonsense'), isFalse);
  });

  test('the ticket goes in the fragment, an old fragment is dropped', () {
    final u = gamePageUrl('https://oyunum.example/dort-tas/#eski', {'ticket': 'a b&c', 'server': 'https://chat.magnup.com', 'ws': 'wss://chat.magnup.com/ws/game', 'id': 42});
    expect(u, startsWith('https://oyunum.example/dort-tas/#ticket=a%20b%26c&server='));
    expect(Uri.parse(u).query, isEmpty);
    expect(u, endsWith('&id=42'));
    expect('#'.allMatches(u).length, 1);
  });

  test('only the page\'s own origin loads in the view', () {
    final home = Uri.parse('https://oyunum.example/dort-tas/#ticket=x');
    expect(gameNavigation(home, 'https://oyunum.example/dort-tas/kurallar.html'), GameNav.stay);
    expect(gameNavigation(home, 'https://OYUNUM.example:443/'), GameNav.stay);
    expect(gameNavigation(home, 'https://oyunum.example:8443/'), GameNav.browser);
    expect(gameNavigation(home, 'http://oyunum.example/'), GameNav.browser);
    expect(gameNavigation(home, 'https://baska.example/'), GameNav.browser);
    expect(gameNavigation(home, 'https://oyunum.example.evil.com/'), GameNav.browser);
    expect(gameNavigation(home, 'mailto:a@b.c'), GameNav.browser);
    expect(gameNavigation(home, 'javascript:alert(1)'), GameNav.block);
    expect(gameNavigation(home, 'file:///etc/passwd'), GameNav.block);
    expect(gameNavigation(home, 'intent://scan#Intent;end'), GameNav.block);
    expect(gameNavigation(home, 'about:blank'), GameNav.stay);
    expect(gameNavigation(home, 'about:config'), GameNav.block);
    expect(gameNavigation(home, 'data:text/html,hi'), GameNav.stay);
    // Frames inside the page are its own content; local files never.
    expect(gameNavigation(home, 'https://video.example/embed', mainFrame: false), GameNav.stay);
    expect(gameNavigation(home, 'file:///etc/passwd', mainFrame: false), GameNav.block);
    expect(gameNavigation(home, 'mailto:a@b.c', mainFrame: false), GameNav.block);
  });
}
