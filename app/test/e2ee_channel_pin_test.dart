// Encrypted channels are remembered on the device (4.2, docs/SIFRELEME.md "Kanallarda uçtan
// uca şifreleme", "Sunucu şifrelemeyi bildirmeyi bırakırsa"): a server that later leaves
// `e2ee` out, or reports another encryption id or an older epoch, does not make the app
// write plain text there, and plain lines after encryption was turned on are marked.

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/e2ee.dart';
import 'package:magnup/core/models.dart';

import 'e2ee_devices_test.dart' show MemStorage;

const _enc = {'id': 'kanal-sifre-kimligi-01', 'epoch': 2, 'since': 5000, 'by': 'deniz'};

Map<String, dynamic> _channel(String name, {int id = 7, Map<String, dynamic>? e2ee}) => {
      'id': id,
      'name': name,
      'kind': 'text',
      'topic': '',
      'created': 1,
      'members_count': 3,
      'private': true,
      if (e2ee != null) 'e2ee': e2ee,
    };

(AppState, AccountSession) _app(MemStorage store) {
  final app = AppState()
    ..soundEnabled = false
    ..debugE2eeStorage = store;
  final s = AccountSession(AccountInfo(
    id: 'm',
    name: 'Bahçe',
    autoconnect: false,
    settings: ServerSettings(host: 'm.example', nick: 'deniz'),
    magnup: MagnupSettings(server: 'https://m.example', username: 'deniz'),
  ))
    ..nick = 'deniz';
  app.sessions['m'] = s;
  return (app, s);
}

void _message(AppState app, AccountSession s, int id, String target, {int ts = 9000, Map<String, dynamic>? extra, String text = 'selam'}) =>
    app.debugMagnupEvent(s, 'message.new', {
      'message': {'id': id, 'target': target, 'from': 'ece', 'text': text, 'ts': ts, if (extra != null) 'extra': extra},
    });

String _err(AccountSession s, String buffer) => s.find(buffer)!.lines.where((l) => l.kind == LineKind.error).map((l) => l.text).join('\n');

void main() {
  group('the store', () {
    test('a channel seen encrypted stays so, also for a new run of the app', () async {
      final store = MemStorage();
      final e = E2ee((_, __, ___) async => (false, <String, dynamic>{}), storage: store);
      await e.loadChannelPins('m');
      expect(e.checkChannel('m', serverId: 7, name: '#Gizli', reported: _enc).downgraded, isFalse);
      await e.of('m').chPinsSave;
      // Another run: the server no longer sends `e2ee`.
      final again = E2ee((_, __, ___) async => (false, <String, dynamic>{}), storage: store);
      await again.loadChannelPins('m');
      final r = again.checkChannel('m', serverId: 7, name: '#gizli');
      expect(r.downgraded, isTrue);
      expect(r.e2ee?['id'], _enc['id'], reason: 'the window keeps the encryption it had');
      // Another encryption id, or an older epoch.
      expect(again.checkChannel('m', serverId: 7, name: '#gizli', reported: {..._enc, 'id': 'baska-kimlik-000000001'}).downgraded, isTrue);
      expect(again.checkChannel('m', serverId: 7, name: '#gizli', reported: {..._enc, 'epoch': 1}).downgraded, isTrue);
      // As before, or a newer epoch: fine.
      expect(again.checkChannel('m', serverId: 7, name: '#gizli', reported: {..._enc, 'epoch': 3}).downgraded, isFalse);
      expect(again.checkChannel('m', serverId: 7, name: '#gizli', reported: {..._enc, 'epoch': 2}).downgraded, isTrue, reason: 'the epoch only goes up');
    });

    test('pins seen before the store was read are kept with the stored ones', () async {
      final store = MemStorage();
      final first = E2ee((_, __, ___) async => (false, <String, dynamic>{}), storage: store);
      await first.loadChannelPins('m');
      first.checkChannel('m', serverId: 7, name: '#gizli', reported: _enc);
      await first.of('m').chPinsSave;
      final e = E2ee((_, __, ___) async => (false, <String, dynamic>{}), storage: store);
      e.checkChannel('m', serverId: 8, name: '#ikinci', reported: {..._enc, 'id': 'ikinci-kanal-kimligi-1'});
      await e.loadChannelPins('m');
      await e.of('m').chPinsSave;
      expect(e.of('m').chPins.map((p) => p.serverId), unorderedEquals([7, 8]));
      final third = E2ee((_, __, ___) async => (false, <String, dynamic>{}), storage: store);
      await third.loadChannelPins('m');
      expect(third.of('m').chPins, hasLength(2));
    });

    test('another channel by the same name (another id) is not taken for it; without an id the name counts', () async {
      final e = E2ee((_, __, ___) async => (false, <String, dynamic>{}), storage: MemStorage());
      await e.loadChannelPins('m');
      e.checkChannel('m', serverId: 7, name: '#gizli', reported: _enc);
      expect(e.checkChannel('m', serverId: 9, name: '#gizli').downgraded, isFalse);
      expect(e.checkChannel('m', name: '#gizli').downgraded, isTrue, reason: 'a server that leaves the id out too');
    });
  });

  group('in the app', () {
    test('the server leaves e2ee out: warned, nothing sent, plain lines marked', () async {
      final (app, s) = _app(MemStorage());
      await app.e2ee.loadChannelPins('m');
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#gizli', e2ee: _enc)});
      final b = s.find('#gizli')!;
      expect(b.e2eeChannel?['id'], _enc['id']);
      expect(b.e2eeDowngraded, isFalse);
      // A later update without it.
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#gizli')});
      expect(b.e2eeChannel?['id'], _enc['id'], reason: 'still encrypted here');
      expect(b.e2eeDowngraded, isTrue);
      expect(app.isEncryptedChannel('m', '#gizli'), isTrue);
      expect(_err(s, '#gizli'), contains('artık şifreli olarak bildirmiyor'));
      // Only one warning for the same state.
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#gizli')});
      expect(b.lines.where((l) => l.kind == LineKind.error), hasLength(1));
      // Sending is refused before anything goes to the server.
      final errors = b.lines.length;
      await app.sendText('m', '#gizli', 'gizli bir şey');
      expect(b.lines.length, errors + 1);
      expect(b.lines.last.kind, LineKind.error);
      expect(b.lines.last.text, contains('mesajlar gönderilmiyor'));
      expect(b.lines.any((l) => l.text.contains('gizli bir şey')), isFalse);
      expect(await app.sendSpecial('m', '#gizli', {'poll': {'question': 'x'}}), contains('mesajlar gönderilmiyor'));
      // A plain line that comes now is marked.
      _message(app, s, 21, '#gizli', text: 'sunucudan düz');
      expect(b.byMsgid('21')!.text, startsWith('⚠ Şifresiz:'));
      // The server reports it again as it was: no longer a warning.
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#gizli', e2ee: _enc)});
      expect(b.e2eeDowngraded, isFalse);
    });

    test('a rename keeps the pin, by id and by the rename event', () async {
      final (app, s) = _app(MemStorage());
      await app.e2ee.loadChannelPins('m');
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#gizli', e2ee: _enc)});
      app.debugMagnupEvent(s, 'channel.renamed', {'old': '#gizli', 'name': '#yeni-ad', 'by': 'deniz'});
      expect(app.e2ee.of('m').chPins.single.name, '#yeni-ad');
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#yeni-ad')});
      expect(s.find('#yeni-ad')!.e2eeDowngraded, isTrue);
      // Renamed while this device was away (no event): the id still finds it.
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#ucuncu', id: 7)});
      expect(s.find('#ucuncu')!.e2eeDowngraded, isTrue);
      expect(s.find('#ucuncu')!.e2eeChannel?['id'], _enc['id']);
      // And with its encryption, the pin moves to the new name.
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#dorduncu', e2ee: _enc)});
      expect(s.find('#dorduncu')!.e2eeDowngraded, isFalse);
      expect(app.e2ee.of('m').chPins.single.name, '#dorduncu');
      expect(app.e2ee.of('m').chPins, hasLength(1));
    });

    test('plain lines after encryption was turned on are marked; earlier ones, system lines and other channels are not', () async {
      final (app, s) = _app(MemStorage());
      await app.e2ee.loadChannelPins('m');
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#gizli', e2ee: _enc)});
      _message(app, s, 1, '#gizli', ts: 4000, text: 'önceden');
      _message(app, s, 2, '#gizli', ts: 6000, text: 'sonradan düz');
      _message(app, s, 3, '#gizli', ts: 6001, text: '', extra: {'system': {'kind': 'e2ee', 'by': 'deniz'}});
      final b = s.find('#gizli')!;
      expect(b.byMsgid('1')!.text, 'önceden');
      expect(b.byMsgid('2')!.text, '⚠ Şifresiz: sonradan düz');
      expect(b.byMsgid('3')!.text, isNot(contains('Şifresiz')));
      expect(b.e2eeDowngraded, isFalse);
      // An edit to plain text is marked again.
      app.debugMagnupEvent(s, 'message.edited', {'id': 2, 'target': '#gizli', 'text': 'düzeltildi', 'edited': 7000});
      expect(b.byMsgid('2')!.text, '⚠ Şifresiz: düzeltildi');
      // An unencrypted channel is not touched.
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#genel', id: 3)..['private'] = false});
      _message(app, s, 4, '#genel', ts: 9000, text: 'merhaba');
      expect(s.find('#genel')!.byMsgid('4')!.text, 'merhaba');
      expect(s.find('#genel')!.e2eeChannel, isNull);
      expect(s.find('#genel')!.e2eeDowngraded, isFalse);
      expect(_err(s, '#genel'), isEmpty);
    });

    test('a channel the store had is found once it is read, after ready', () async {
      final store = MemStorage();
      final first = E2ee((_, __, ___) async => (false, <String, dynamic>{}), storage: store);
      await first.loadChannelPins('m');
      first.checkChannel('m', serverId: 7, name: '#gizli', reported: _enc);
      await first.of('m').chPinsSave;
      final (app, s) = _app(store);
      // The server says nothing about encryption; the store is read meanwhile.
      app.debugMagnupEvent(s, 'channel.updated', {'channel': _channel('#gizli')});
      _message(app, s, 5, '#gizli', ts: 9000, text: 'düz');
      await app.e2ee.loadChannelPins('m');
      await app.sendText('m', '#gizli', 'gitmemeli');
      final b = s.find('#gizli')!;
      expect(b.e2eeDowngraded, isTrue);
      expect(b.byMsgid('5')!.text, startsWith('⚠ Şifresiz:'));
      expect(b.lines.any((l) => l.text.contains('gitmemeli')), isFalse);
    });
  });
}
