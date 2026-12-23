import 'dart:ui' show Brightness;

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/ics.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/ui/media_tab.dart';
import 'package:magnup/ui/server_rail.dart' show serverActivity;
import 'package:magnup/ui/theme.dart';
import 'package:magnup/ui/whats_new.dart';

/// 4.2 (docs/OZELLIKLER-4-2.md): connection log, hidden channels, saved messages on the
/// server, media of encrypted conversations, .ics, "What's new", the system theme.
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

String _log(AccountSession s) => s.buffers['']!.lines.map((l) => l.text).join('\n');

void main() {
  test('the connection log tells each step like an IRC client', () {
    final app = AppState()..soundEnabled = false;
    final s = _session(app);
    app.debugMagnupEvent(s, 'client.connected', {
      'host': 'm.example',
      'address': '203.0.113.5:443',
      'tls': {'version': 'TLSv1.3', 'group': 'X25519', 'cipher': 'TLS_AES_256_GCM_SHA384'},
    });
    app.debugMagnupEvent(s, 'hello', {
      'server': {'name': 'Bahçe', 'version': '4.2.0', 'created': DateTime(2026, 11, 22).millisecondsSinceEpoch, 'features': <String>[]},
    });
    final log = _log(s);
    expect(log, contains('203.0.113.5:443'));
    expect(log, contains('TLSv1.3/X25519/TLS_AES_256_GCM_SHA384'));
    expect(log, contains('magnupd 4.2.0'));
    expect(log, contains('2026'));
    expect(log, contains('deniz olarak giriş yapılıyor'));
  });

  test('failures are worded by their kind', () {
    final app = AppState()..soundEnabled = false;
    final s = _session(app);
    app.debugMagnupEvent(s, 'client.error', {'kind': 'dns', 'message': 'm.example'});
    expect(s.lastError, contains('Adres bulunamadı: m.example'));
    expect(s.lastError, isNot(contains('(m.example)')));
    app.debugMagnupEvent(s, 'client.error', {'kind': 'certificate', 'message': 'invalid peer certificate: Expired'});
    expect(s.lastError, contains('sertifika'));
    expect(s.lastError, contains('Expired'));
    // An older core without `kind`.
    app.debugMagnupEvent(s, 'client.error', {'message': 'bir şey oldu'});
    expect(s.lastError, contains('bir şey oldu'));
    expect(connErrorText('closed', '', 'x'), 'Sunucu bağlantıyı kapattı');
  });

  test('a hidden channel follows the server on every device', () {
    final app = AppState()..soundEnabled = false;
    final s = _session(app);
    final b = s.buffer('#sohbet');
    app.debugMagnupEvent(s, 'channel.hidden', {'name': '#sohbet', 'hidden': true});
    expect(b.hidden, isTrue);
    app.debugMagnupEvent(s, 'channel.hidden', {'name': '#sohbet', 'hidden': false});
    expect(b.hidden, isFalse);
    // A hidden channel does not light up the server's badge, unless I am mentioned there.
    b
      ..hidden = true
      ..unread = 4;
    expect(serverActivity(app, s), (unread: 0, mention: false));
    b.highlighted = true;
    expect(serverActivity(app, s), (unread: 0, mention: true));
  });

  test('saved messages: the server list replaces the account, device-only ones stay', () {
    final app = AppState()..soundEnabled = false;
    _session(app);
    DateTime t(int m) => DateTime(2026, 12, 1, 10, m);
    SavedMessage m(String id, int minute, {String acc = 'm', bool device = false}) =>
        SavedMessage(accountId: acc, network: 'n', buffer: '#genel', from: 'ece', text: 'metin $id', time: t(minute), msgid: id, savedAt: t(minute), deviceOnly: device);
    app.saved.addAll([m('1', 1), m('2', 2, device: true), m('3', 3, acc: 'irc', device: true)]);
    app.applySavedList('m', [m('7', 7), m('5', 5)]);
    expect(app.saved.map((x) => x.msgid), ['7', '5', '3', '2']);
    // Old prefs files (4.1) read fine and round-trip the new fields.
    final old = SavedMessage.fromJson({'account': 'm', 'buffer': '#genel', 'from': 'a', 'text': 'b', 'time': 5, 'msgid': '9'})!;
    expect(old.deviceOnly, isFalse);
    expect(old.savedAt, old.time);
    final back = SavedMessage.fromJson(m('4', 4, device: true).copyWith(gone: true).toJson())!;
    expect(back.deviceOnly && back.gone, isTrue);
    expect(back.serverId, 4);
  });

  test('saved message events from other devices', () {
    final app = AppState()..soundEnabled = false;
    final s = _session(app);
    app.debugMagnupEvent(s, 'saved.added', {
      'item': {
        'message_id': 12,
        'created': 1000,
        'message': {'id': 12, 'target': '#genel', 'from': 'ece', 'text': 'önemli', 'ts': 900},
      },
    });
    expect(app.saved.single.text, 'önemli');
    expect(app.saved.single.buffer, '#genel');
    app.debugMagnupEvent(s, 'saved.added', {'item': {'message_id': 13, 'created': 2000, 'gone': true}});
    expect(app.saved.first.gone, isTrue);
    app.debugMagnupEvent(s, 'saved.removed', {'message_id': 12});
    expect(app.saved.map((x) => x.serverId), [13]);
    app.debugMagnupEvent(s, 'saved.cleared', {});
    expect(app.saved, isEmpty);
  });

  test('media of an encrypted conversation come from what this device opened', () {
    final b = Buffer('ece');
    const pic = Attachment(id: 'a', url: 'https://x/a', name: 'foto.jpg', size: 10, mime: 'image/jpeg', enc: {'k': 'x'});
    const doc = Attachment(id: 'b', url: 'https://x/b', name: 'not.pdf', size: 10, mime: 'application/pdf', enc: {'k': 'y'});
    b.lines.add(ChatLine(kind: LineKind.message, time: DateTime(2026), spans: const [StyledSpan('bak https://magnup.com/blog.')], from: 'ece', msgid: '5')
      ..extra = {'e2ee': {}}
      ..attachments = [pic, doc]);
    // Plain lines are the server's to list.
    b.lines.add(ChatLine(kind: LineKind.message, time: DateTime(2026), spans: const [StyledSpan('https://a.b')], from: 'ece', msgid: '6'));
    expect(localEncryptedItems(b, 'media').single.attachment!.name, 'foto.jpg');
    expect(localEncryptedItems(b, 'files').single.attachment!.name, 'not.pdf');
    expect(localEncryptedItems(b, 'links').single.url, 'https://magnup.com/blog');
  });

  test('an event as an iCalendar file', () {
    final e = {
      'id': 42,
      'title': 'Turnuva, final; canlı',
      'about': 'Satır 1\nSatır 2 ${'çok uzun ' * 10}',
      'starts': DateTime.utc(2026, 12, 31, 20).millisecondsSinceEpoch,
      'place': '#oyun',
      'by': 'deniz',
    };
    final ics = eventIcs(e, host: 'chat.magnup.com', serverName: 'Magnup', now: DateTime.utc(2026, 12, 23));
    expect(ics, startsWith('BEGIN:VCALENDAR\r\n'));
    expect(ics, contains('UID:magnup-event-42@chat.magnup.com\r\n'));
    expect(ics, contains('DTSTART:20261231T200000Z\r\n'));
    expect(ics, contains('DTEND:20261231T220000Z\r\n'), reason: 'two hours when the end is not set');
    expect(ics, contains('SUMMARY:Turnuva\\, final\\; canlı\r\n'));
    expect(ics, contains('DESCRIPTION:Satır 1\\nSatır 2'));
    expect(ics, contains('LOCATION:#oyun · Magnup'));
    for (final line in ics.split('\r\n')) {
      expect(line.codeUnits.length <= 75 || line.runes.length <= 75, isTrue);
    }
    expect(icsFileName(e), 'Turnuva final canlı.ics');
  });

  test('"What\'s new" once per release, not on a fresh install', () {
    expect(whatsNewToShow('', '4.2.0'), isNull);
    expect(whatsNewToShow('4.1.0', '4.2.0'), '4.2');
    expect(whatsNewToShow('4.2.0', '4.2.1'), isNull);
    expect(whatsNewToShow('4.2.1', '4.9.0'), isNull, reason: 'no highlights bundled');
    expect(whatsNewBlogUrl('4.2', 'en'), 'https://magnup.com/en/blog/magnup-4-2');
    expect(whatsNewBlogUrl('4.2', 'tr'), 'https://magnup.com/blog/magnup-4-2');
  });

  test('the theme follows the system', () {
    final app = AppState()..soundEnabled = false;
    app.setSystemBrightness(Brightness.light);
    app.setTheme(themeMidnight);
    app.setThemeSystem(true);
    expect(app.themeDarkId, themeMidnight.id);
    expect(MagnupColors.palette.id, app.themeLightId);
    app.setSystemBrightness(Brightness.dark);
    expect(MagnupColors.palette.id, themeMidnight.id);
    // A light pick fills the light place and is not shown at night.
    app.setTheme(themeDay);
    expect(app.themeLightId, themeDay.id);
    expect(MagnupColors.palette.id, themeMidnight.id);
    app.setThemeSystem(false);
    expect(MagnupColors.palette.id, themeDay.id);
  });
}
