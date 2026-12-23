import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/core/plat/plat.dart' as plat;

/// "Delete everything" leaves nothing about the person for the next save to write back.
void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final tmp = Directory.systemTemp.createTempSync('magnup-wipe');
  TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
      .setMockMethodCallHandler(const MethodChannel('plugins.flutter.io/path_provider'), (_) async => tmp.path);
  tearDownAll(() => tmp.deleteSync(recursive: true));

  test('wipeAll resets every personal field that ui_prefs.json keeps', () async {
    final app = AppState()..soundEnabled = false;
    app.debugCore = (_) => {'ok': true};
    app.sessions['a'] = AccountSession(AccountInfo(
      id: 'a',
      name: 'one.example',
      autoconnect: false,
      settings: ServerSettings(host: 'one.example', nick: 'deniz'),
      magnup: MagnupSettings(server: 'https://one.example', username: 'deniz'),
    ));
    app.profileNick = 'deniz';
    app.profileAltNick = 'deniz_';
    app.profileRealName = 'Deniz Yılmaz';
    app.profileAbout = 'about me';
    app.toured.add('one.example|deniz');
    app.highlightWords = ['deniz'];
    app.userVolumes['a|ecezz'] = 0.5;
    app.localMutes.add('a|canxx');
    app.e2eeSkipped.add('a');
    app.ptt.savedFloors['a|#telsiz'] = 3;
    await app.wipeAll();
    final j = jsonEncode(app.debugPrefsJson());
    for (final w in ['deniz', 'Yılmaz', 'about me', 'one.example', 'ecezz', 'canxx', '#telsiz']) {
      expect(j.contains(w), isFalse, reason: w);
    }
  });

  test('short-lived files go to a folder only this user can open (Linux)', () async {
    if (!Platform.isLinux) return;
    final d = await plat.tempDir();
    expect(d, isNot(tmp.path));
    expect(FileStat.statSync(d).mode & 0x3f, 0); // no group or other permissions
  });
}
