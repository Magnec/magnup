import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';

/// A private conversation read on another device (`read.updated`) changes its row in the
/// Mesaj Kutusu: an open inbox reloads (karar 0052 §A, every device agrees).
AccountSession _session(AppState app) {
  final s = AccountSession(AccountInfo(
    id: 'm',
    name: 'Bahçe',
    autoconnect: false,
    settings: ServerSettings(host: 'm.example', nick: 'deniz'),
    magnup: MagnupSettings(server: 'https://m.example', username: 'deniz'),
  ))
    ..nick = 'deniz';
  app.sessions['m'] = s;
  return s;
}

void main() {
  /// A 3.0/3.1 server has no `inbox.unread` request: the badge moves by one per item, as
  /// those apps did (and does not wait for an answer that never comes).
  test('the badge moves on servers older than 3.2', () {
    final app = AppState()..soundEnabled = false;
    final s = _session(app)
      ..inboxLegacy = true
      ..inboxUnread = 4;
    app.debugMagnupEvent(s, 'inbox.new', {'id': 7});
    expect(s.inboxUnread, 5);
  });

  /// `ready` carries only the badge: the Mesajlar and Etkinlik tabs' counts are asked for
  /// right after it (they stayed 0 until the next inbox event, and the inbox always opened
  /// on Mesajlar). An older server is recognised by the missing muted list.
  test('ready asks for the tab counts on 3.2 servers only', () {
    final app = AppState()..soundEnabled = false;
    final s = _session(app);
    app.debugInboxReady(s, {'inbox_unread': 3});
    expect(s.inboxLegacy, isTrue);
    expect(s.inboxUnread, 3);
    expect(app.debugInboxCountsAsked('m'), isFalse);
    app.debugInboxReady(s, {'inbox_unread': 3, 'inbox_muted': ['#genel']});
    expect(s.inboxLegacy, isFalse);
    expect(s.inboxMuted, {'#genel'});
    expect(app.debugInboxCountsAsked('m'), isTrue);
  });

  test('reading a private conversation elsewhere reloads the inbox', () {
    final app = AppState()..soundEnabled = false;
    final s = _session(app);
    final b = s.buffer('ece')..unread = 3;
    final tick = app.inboxTick;
    app.debugMagnupEvent(s, 'read.updated', {'target': '@ece', 'last_read': 9});
    expect(b.unread, 0);
    expect(app.inboxTick, tick + 1);
    // A channel read elsewhere is not an inbox row.
    app.debugMagnupEvent(s, 'read.updated', {'target': '#genel', 'last_read': 9});
    expect(app.inboxTick, tick + 1);
  });
}
