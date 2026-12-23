// A Dart copy of crates/magnup-core/src/input.rs for the web app, which cannot load the
// Rust core. Same commands, same JSON shapes (`{"type": "Say", "target": …}`).
import '../l10n/l10n.dart';


Map<String, dynamic>? parseInput(String line, String buffer) {
  line = line.replaceAll(RegExp(r'[\r\n]+$'), '');
  if (line.trim().isEmpty) return null;
  if (line.startsWith('//')) return _say(buffer, '/${line.substring(2)}');
  if (!line.startsWith('/')) return _say(buffer, line);
  final cmdline = line.substring(1);
  final sp = cmdline.indexOf(' ');
  final cmd = (sp < 0 ? cmdline : cmdline.substring(0, sp)).toLowerCase();
  final args = (sp < 0 ? '' : cmdline.substring(sp + 1)).trim();
  final fs = args.indexOf(' ');
  final first = fs < 0 ? args : args.substring(0, fs);
  final rest = fs < 0 ? '' : args.substring(fs + 1).trim();
  String? opt(String s) => s.isEmpty ? null : s;
  bool isChan(String s) => s.startsWith('#') || s.startsWith('&');
  String? chanOf(String b) => isChan(b) ? b : null;
  Map<String, dynamic> usage(String u) => {'type': 'Error', 'message': l10n.webUsage(u)};
  final needChannel = {'type': 'Error', 'message': l10n.webNeedChannel};

  switch (cmd) {
    case 'me':
      if (buffer.isEmpty) return _noWindow;
      return {'type': 'Action', 'target': buffer, 'text': args};
    case 'join' || 'j':
      if (first.isEmpty) return usage(l10n.webUsageJoin);
      return {'type': 'Join', 'channel': isChan(first) ? first : '#$first', 'key': opt(rest)};
    case 'part' || 'leave':
      if (isChan(first)) return {'type': 'Part', 'channel': first, 'reason': opt(rest)};
      if (isChan(buffer)) return {'type': 'Part', 'channel': buffer, 'reason': opt(args)};
      return usage(l10n.webUsagePart);
    case 'msg' || 'privmsg':
      if (first.isEmpty || rest.isEmpty) return usage(l10n.webUsageMsg);
      return {'type': 'Say', 'target': first, 'text': rest};
    case 'notice':
      if (first.isEmpty || rest.isEmpty) return usage(l10n.webUsageNotice);
      return {'type': 'Notice', 'target': first, 'text': rest};
    case 'query' || 'q':
      if (first.isEmpty) return usage(l10n.webUsageQuery);
      return {'type': 'Query', 'nick': first, 'text': opt(rest)};
    case 'nick':
      if (first.isEmpty) return usage(l10n.webUsageNick);
      return {'type': 'Nick', 'nick': first};
    case 'topic':
      if (isChan(first)) return {'type': 'Topic', 'channel': first, 'topic': opt(rest)};
      if (isChan(buffer)) return {'type': 'Topic', 'channel': buffer, 'topic': opt(args)};
      return usage(l10n.webUsageTopic);
    case 'away':
      return {'type': 'Away', 'reason': opt(args)};
    case 'back':
      return {'type': 'Away', 'reason': null};
    case 'quit' || 'exit':
      return {'type': 'Quit', 'reason': opt(args)};
    case 'list':
      return {'type': 'List', 'mask': opt(args)};
    case 'ignore':
      return {'type': 'Ignore', 'mask': opt(first)};
    case 'unignore':
      if (first.isEmpty) return usage(l10n.webUsageUnignore);
      return {'type': 'Unignore', 'mask': first};
    case 'whois' || 'wi':
      if (first.isEmpty) return usage(l10n.webUsageWhois);
      return {'type': 'Whois', 'nick': first};
    case 'op' || 'deop' || 'hop' || 'dehop' || 'voice' || 'devoice':
      final ch = chanOf(buffer);
      if (ch == null) return needChannel;
      final nicks = args.split(RegExp(r'\s+')).where((x) => x.isNotEmpty).toList();
      if (nicks.isEmpty) return usage(l10n.webUsageRank(cmd));
      final base = cmd.startsWith('de') ? cmd.substring(2) : cmd;
      return {'type': 'Rank', 'channel': ch, 'add': !cmd.startsWith('de'), 'mode': base == 'op' ? 'o' : (base == 'hop' ? 'h' : 'v'), 'nicks': nicks};
    case 'kick' || 'k':
      final ch = chanOf(buffer);
      if (ch == null) return needChannel;
      if (first.isEmpty) return usage(l10n.webUsageKick);
      return {'type': 'Kick', 'channel': ch, 'nick': first, 'reason': opt(rest)};
    case 'ban' || 'b' || 'kb' || 'kickban':
      final ch = chanOf(buffer);
      if (ch == null) return needChannel;
      if (first.isEmpty) return usage(l10n.webUsageBan);
      return {'type': 'Ban', 'channel': ch, 'target': first, 'kick': cmd == 'kb' || cmd == 'kickban', 'reason': opt(rest)};
    case 'unban':
      final ch = chanOf(buffer);
      if (ch == null) return needChannel;
      if (first.isEmpty) return usage(l10n.webUsageUnban);
      return {'type': 'Unban', 'channel': ch, 'mask': first};
    case 'banlist':
      final ch = isChan(first) ? first : chanOf(buffer);
      if (ch == null) return needChannel;
      return {'type': 'BanList', 'channel': ch};
    case 'invite':
      final ch = isChan(rest) ? rest : chanOf(buffer);
      if (first.isEmpty || ch == null) return usage(l10n.webUsageInvite);
      return {'type': 'Invite', 'nick': first, 'channel': ch};
  }
  return {'type': 'Error', 'message': l10n.webUnknownCommand(cmd)};
}

Map<String, dynamic> get _noWindow => {'type': 'Error', 'message': l10n.webNoWindow};

Map<String, dynamic> _say(String buffer, String text) => buffer.isEmpty ? _noWindow : {'type': 'Say', 'target': buffer, 'text': text};
