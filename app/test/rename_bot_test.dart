// 5.1: a bot renamed on the panel follows everywhere it is on screen.

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';

void main() {
  test('its lines, member lists, tag and private chat go by the new name', () {
    final app = AppState()..soundEnabled = false;
    final s = AccountSession(AccountInfo(id: 'a', name: 'A', autoconnect: false, settings: ServerSettings(host: 'a.example', nick: 'deniz'), magnup: MagnupSettings(server: 'https://a.example', username: 'deniz')))..nick = 'deniz';
    app.sessions['a'] = s;
    final ch = s.buffer('#genel')
      ..members = const [Member(nick: 'Duyuru', role: 'Member', prefixes: '', offline: true), Member(nick: 'ece', role: 'Member', prefixes: '')]
      ..lines.addAll([ChatLine.plain(LineKind.message, 'bir', from: 'Duyuru'), ChatLine.plain(LineKind.message, 'iki', from: 'ece')]);
    final pm = s.buffer('Duyuru')..lines.add(ChatLine.plain(LineKind.message, 'özel', from: 'Duyuru'));
    s.bots.add('duyuru');
    s.displayNames['duyuru'] = 'Duyuru Botu';
    app.select('a', 'Duyuru');
    app.debugMagnupEvent(s, 'user.renamed', {'old': 'Duyuru', 'name': 'haber-botu'});
    expect([for (final l in ch.lines) l.from], ['haber-botu', 'ece']);
    expect([for (final m in ch.members) (m.nick, m.offline)], [('haber-botu', true), ('ece', false)]);
    expect((s.bots.contains('haber-botu'), s.bots.contains('duyuru'), s.displayNames['haber-botu']), (true, false, 'Duyuru Botu'));
    expect((s.find('haber-botu') == pm, s.find('Duyuru'), pm.lines.single.from, app.selectedBuffer), (true, null, 'haber-botu', 'haber-botu'));
    // Only its case: nothing is lost.
    app.debugMagnupEvent(s, 'user.renamed', {'old': 'haber-botu', 'name': 'Haber-Botu'});
    expect((s.find('Haber-Botu') == pm, s.bots.single, s.displayNames['haber-botu']), (true, 'haber-botu', 'Duyuru Botu'));
  });
}
