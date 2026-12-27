import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/l10n/l10n.dart';
import 'package:magnup/ui/command_menu.dart';

void main() {
  tearDown(() => L10n.set(const Locale('tr')));

  test('the app commands have English names only (docs/COK-DIL.md §3)', () {
    final names = clientCommands.map((c) => c.name).toSet();
    expect(names, {'join', 'leave', 'msg', 'away', 'back', 'list', 'whois', 'theme', 'np', 'vip', 'devip'});
    for (final old in ['katıl', 'ayrıl', 'mesaj', 'uzakta', 'döndüm', 'kanallar', 'kim', 'tema']) {
      expect(names.contains(old), isFalse, reason: old);
    }
    // /leave runs IRC's PART.
    expect(clientCommands.firstWhere((c) => c.name == 'leave').irc, 'part');
  });

  test('descriptions follow the language, names do not', () {
    L10n.set(const Locale('en'));
    final en = clientCommands.firstWhere((c) => c.name == 'join');
    expect(en.description, 'Join a channel');
    L10n.set(const Locale('tr'));
    final tr = clientCommands.firstWhere((c) => c.name == 'join');
    expect(tr.description, 'Kanala katıl');
    expect(tr.usage, '/join channel');
  });

  test('the menu finds a command by its (translated) description', () {
    final dice = CommandInfo({'name': 'dice', 'description': 'Zar at', 'group': 'Genel'});
    final all = [dice, ...clientCommands];
    // "zar" is not in the name: the Turkish description finds it.
    expect(CommandMenuModel.of('/zar', all, const [])!.commands, contains(dice));
    // Names still match first.
    expect(CommandMenuModel.of('/di', all, const [])!.commands.first.name, 'dice');
    expect(CommandMenuModel.of('/lea', all, const [])!.commands.first.name, 'leave');
  });
}
