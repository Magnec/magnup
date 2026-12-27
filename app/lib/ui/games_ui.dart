// The games tab (karar 0043, 0044): a game room lobby. The three table games as large
// cards with their own board on them, the small games beside; open tables with who sits
// and how strong they are; the weekly league, my ratings and my last games (to watch
// again). Plus the pieces used elsewhere: the "open a table" window, the invitation card
// in messages, the home page summary and the games part of a profile card.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/guest.dart';
import '../core/models.dart';
import 'game_alert_ui.dart' show waitingPillShown;
import 'game_boards.dart';
import 'game_cards.dart';
import 'game_chess.dart';
import 'game_dama.dart';
import 'game_okey.dart';
import 'game_okey101.dart';
import 'game_icons.dart';
import 'game_kit.dart';
import 'game_replay.dart';
import 'game_room.dart';
import 'game_screen.dart';
import 'game_tavla.dart';
import 'games_tourney.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

String _players(Map<String, dynamic> k) {
  if (k['key'] == 'pisti') return l10n.gPlayers2or4;
  final min = (k['min'] as num?)?.toInt() ?? 1, max = (k['max'] as num?)?.toInt() ?? 1;
  if (max == 1) return l10n.gPlayersSolo;
  return min == max ? l10n.gPlayersN(min) : l10n.gPlayersRange(min, max);
}

String placeLabel(String place) => place.isEmpty
    ? l10n.gLobby
    : place.startsWith('@')
        ? l10n.gWith(place.substring(1))
        : place;

/// Minutes a table has been waiting for players (0 when not waiting).
int waitingMinutes(Map<String, dynamic> t) {
  final created = (t['created'] as num?)?.toInt();
  if (t['status'] != 'waiting' || created == null) return 0;
  return ((DateTime.now().millisecondsSinceEpoch - created) ~/ 60000).clamp(0, 9999);
}

/// Open tables: waiting ones first, those waiting long (10 min+) at the very top
/// (karar 0046), then the newest.
List<Map<String, dynamic>> openTables(AccountSession s) {
  final v = s.tables.values.where((t) => t['status'] != 'done').toList();
  int rank(Map<String, dynamic> t) => t['status'] != 'waiting' ? 2 : (waitingMinutes(t) >= 10 ? 0 : 1);
  v.sort((a, b) {
    final w = rank(a).compareTo(rank(b));
    return w != 0 ? w : ((b['id'] as num).compareTo(a['id'] as num));
  });
  return v;
}

/// Games played with a chess clock (karar 0050 §C: dama too).
bool clockKind(String kind) => kind == 'chess' || kind == 'dama';

/// "10+0", "45 sn", "Süresiz" for an entry of a kind's `times`.
String timeLabel(String kind, Object? v) {
  if (clockKind(kind)) return v == null || v == 'none' ? l10n.pttForever : '$v';
  final n = (v as num?)?.toInt() ?? 0;
  return n == 0 ? l10n.pttForever : l10n.gSeconds(n);
}

String _chessTimeName(String v) {
  final base = int.tryParse(v.split('+').first) ?? 0;
  if (v == 'none') return l10n.gCorrespondence;
  if (base < 3) return 'Bullet';
  if (base < 10) return 'Blitz';
  if (base < 30) return 'Rapid';
  return l10n.gClassicTime;
}

String _ago(int ms) {
  final d = DateTime.now().difference(DateTime.fromMillisecondsSinceEpoch(ms));
  if (d.inMinutes < 1) return l10n.agoJustNow;
  if (d.inHours < 1) return l10n.agoMinutes(d.inMinutes);
  if (d.inDays < 1) return l10n.agoHours(d.inHours);
  if (d.inDays < 7) return l10n.agoDays(d.inDays);
  final t = DateTime.fromMillisecondsSinceEpoch(ms);
  return '${t.day}.${t.month}.${t.year}';
}

/// Joins a table (sits down) and opens it.
Future<void> joinTable(BuildContext context, String accountId, int id) async {
  final app = AppScope.of(context);
  final (t, err) = await app.gameCall(accountId, 'game.join', {'id': id});
  if (!context.mounted) return;
  if (t == null) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.gSitFailed)));
    return;
  }
  await openGame(context, accountId, id);
}

/// Quick match: sits at the oldest waiting lobby table of this game that has room, or
/// opens one in the lobby.
Future<void> quickPlay(BuildContext context, String accountId, String kind) async {
  final app = AppScope.of(context);
  final s = app.sessions[accountId];
  if (s == null) return;
  await app.loadTables(accountId);
  if (!context.mounted) return;
  final free = s.tables.values.where((t) {
    final seats = (t['seats'] as List<dynamic>? ?? const []);
    return t['kind'] == kind && t['status'] == 'waiting' && (t['place'] ?? '') == '' && seats.contains(null) && !usersOf(t).contains(s.nick);
  }).toList()
    ..sort((a, b) => (a['id'] as num).compareTo(b['id'] as num));
  if (free.isNotEmpty) return joinTable(context, accountId, (free.first['id'] as num).toInt());
  final (t, err) = await app.gameCall(accountId, 'game.create', {'kind': kind, 'place': ''});
  if (!context.mounted) return;
  if (t == null) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.gOpenFailed)));
    return;
  }
  await openGame(context, accountId, (t['id'] as num).toInt());
}

/// The "open a table" window. `place` preselects where the invitation goes: '' lobby,
/// '#kanal' a channel (or a voice room), '@kişi' a private chat.
Future<void> showCreateTable(BuildContext context, String accountId, {String? kind, String? place}) async {
  final app = AppScope.of(context);
  final s = app.sessions[accountId];
  if (s == null) return;
  await app.loadGameKinds(accountId);
  if (!context.mounted) return;
  if (s.gameKinds.isEmpty) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.gNoGames)));
    return;
  }
  final r = await showDialog<(String, String, Map<String, dynamic>, bool)>(
    context: context,
    builder: (_) => _CreateDialog(session: s, kind: kind, place: place, voiceRoom: app.voice.active && !app.voice.inCall && app.voice.accountId == accountId ? app.voice.room : null),
  );
  if (r == null || !context.mounted) return;
  final (t, err) = await app.gameCall(accountId, 'game.create', {'kind': r.$1, 'place': r.$2, 'options': r.$3, if (r.$4) 'guests': true});
  if (!context.mounted) return;
  if (t == null) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.gOpenFailed)));
    return;
  }
  await openGame(context, accountId, (t['id'] as num).toInt());
}

/// "Oyuna çağır" (karar 0048 §E), from a profile card or the member menu: pick a game and a
/// private table opens at once with the usual settings; the person gets the invitation
/// (a card in the private chat and an alert). "Ayarlarla aç" opens the full window.
Future<void> inviteToGame(BuildContext context, String accountId, String nick) async {
  final app = AppScope.of(context);
  final s = app.sessions[accountId];
  if (s == null) return;
  await app.loadGameKinds(accountId);
  if (!context.mounted) return;
  final kinds = s.gameKinds.where((k) => ((k['max'] as num?)?.toInt() ?? 2) >= 2 && k['external'] != true).toList();
  if (kinds.isEmpty) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.gNoGames)));
    return;
  }
  final pick = await showDialog<String>(
    context: context,
    builder: (ctx) => Dialog(
      backgroundColor: MagnupColors.panel,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(20)),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560, maxHeight: 640),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(20, 18, 20, 14),
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Row(children: [
              NickAvatar(nick: nick, size: 36),
              const SizedBox(width: 12),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(l10n.gPlayWith(nick), style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w900)),
                  Text(l10n.gPlayWithSub, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                ]),
              ),
              IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.pop(ctx), icon: const Icon(Icons.close_rounded)),
            ]),
            const SizedBox(height: 14),
            Flexible(
              child: SingleChildScrollView(
                child: LayoutBuilder(builder: (context, c) {
                  final cols = c.maxWidth > 420 ? 3 : 2;
                  final w = (c.maxWidth - 10 * (cols - 1)) / cols;
                  return Wrap(spacing: 10, runSpacing: 10, children: [
                    for (final k in kinds)
                      SizedBox(
                        width: w,
                        height: 110,
                        child: Material(
                          color: MagnupColors.panel2,
                          borderRadius: BorderRadius.circular(14),
                          clipBehavior: Clip.antiAlias,
                          child: InkWell(
                            onTap: () => Navigator.pop(ctx, k['key'] as String),
                            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                              Expanded(
                                child: Stack(children: [
                                  Positioned.fill(child: CustomPaint(painter: gameBackdrop(k['key'] as String))),
                                  Positioned.fill(child: Padding(padding: const EdgeInsets.all(6), child: gameArt(k['key'] as String, small: true))),
                                ]),
                              ),
                              Padding(
                                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
                                child: Text(k['name'] as String, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w800)),
                              ),
                            ]),
                          ),
                        ),
                      ),
                  ]);
                }),
              ),
            ),
            const SizedBox(height: 8),
            Align(
              alignment: AlignmentDirectional.centerEnd,
              child: TextButton.icon(onPressed: () => Navigator.pop(ctx, '*'), icon: const Icon(Icons.tune_rounded, size: 18), label: Text(l10n.gOpenWithSettings)),
            ),
          ]),
        ),
      ),
    ),
  );
  if (pick == null || !context.mounted) return;
  if (pick == '*') return showCreateTable(context, accountId, place: '@$nick');
  final (t, err) = await app.gameCall(accountId, 'game.create', {'kind': pick, 'place': '@$nick'});
  if (!context.mounted) return;
  if (t == null) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.gOpenFailed)));
    return;
  }
  await openGame(context, accountId, (t['id'] as num).toInt());
}

/// The surface a game's picture sits on: wood for chess and XOX, a stage for the quiz,
/// felt for the rest.
CustomPainter gameBackdrop(String kind) => switch (kind) {
      'chess' || 'xox' => WoodPainter(radius: 0, seed: kind.hashCode),
      'dama' => WoodPainter(radius: 0, seed: 23),
      'quiz' => FeltPainter(seed: 4, color: const Color(0xFF2B2140), edge: const Color(0xFF17122A)),
      _ => FeltPainter(seed: kind.hashCode),
    };

// ------------------------------------------------------------------ art

/// The picture on a game's card: the three table games show their own board.
Widget gameArt(String kind, {bool small = false}) => switch (kind) {
      'tavla' => const TavlaPreview(),
      'chess' => const ChessPreview(),
      'okey' => const OkeyPreview(),
      'okey101' => const Okey101Preview(),
      'dama' => const DamaPreview(),
      'pisti' || 'batak' || 'king' => small ? Center(child: CardFanIcon(size: 44, kind: kind)) : CardGamePreview(kind),
      'dice' => Center(
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Transform.rotate(angle: -0.2, child: IvoryDie(face: 6, size: small ? 30 : 40)),
            const SizedBox(width: 8),
            Transform.rotate(angle: 0.15, child: IvoryDie(face: 3, size: small ? 30 : 40)),
          ]),
        ),
      'xox' => XoxArt(size: small ? 26 : 36),
      'rps' => Center(
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Transform.rotate(angle: -0.15, child: RpsIcon('tas', size: small ? 28 : 38)),
            RpsIcon('kagit', size: small ? 28 : 38),
            Transform.rotate(angle: 0.15, child: RpsIcon('makas', size: small ? 28 : 38)),
          ]),
        ),
      'quiz' => Center(child: QuizLamp(size: small ? 36 : 50)),
      _ => Center(child: Icon(gameIcon(kind), color: GameMat.cream, size: small ? 30 : 40)),
    };

// ------------------------------------------------------------------ create dialog

class _CreateDialog extends StatefulWidget {
  const _CreateDialog({required this.session, this.kind, this.place, this.voiceRoom});
  final AccountSession session;
  final String? kind, place, voiceRoom;

  @override
  State<_CreateDialog> createState() => _CreateDialogState();
}

class _CreateDialogState extends State<_CreateDialog> {
  late String _kind;
  late String _where; // lobby | channel | person | voice
  String? _channel;

  /// Open to guests (5.2): played without points.
  bool _guests = false;
  final _person = TextEditingController();
  String? _category;
  final Map<String, Object?> _time = {};

  /// The card games' choices (karar 0048), by game and option key.
  final Map<String, Map<String, Object?>> _opts = {};

  @override
  void initState() {
    super.initState();
    final kinds = widget.session.gameKinds;
    _kind = widget.kind != null && kinds.any((k) => k['key'] == widget.kind) ? widget.kind! : kinds.first['key'] as String;
    final p = widget.place ?? '';
    if (p.startsWith('@')) {
      _where = 'person';
      _person.text = p.substring(1);
    } else if (p.isNotEmpty && p == widget.voiceRoom) {
      _where = 'voice';
    } else if (p.isNotEmpty) {
      _where = 'channel';
      _channel = p;
    } else {
      _where = widget.voiceRoom != null ? 'voice' : 'lobby';
    }
  }

  @override
  void dispose() {
    _person.dispose();
    super.dispose();
  }

  List<String> get _channels => [
        for (final b in widget.session.buffers.values)
          if (b.isChannel && !b.voiceRoom) b.name
      ]..sort();

  Widget _label(String text) => Padding(
        padding: const EdgeInsets.only(bottom: 8),
        child: Text(upperCase(text), style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w800, letterSpacing: 0.8, color: MagnupColors.muted)),
      );

  @override
  Widget build(BuildContext context) {
    final s = widget.session;
    final k = s.gameKinds.firstWhere((x) => x['key'] == _kind);
    final solo = (k['max'] as num?)?.toInt() == 1;
    final chans = _channels;
    final times = (k['times'] as List<dynamic>?) ?? const [];
    final time = _time.containsKey(_kind) ? _time[_kind] : k['default_time'];
    final place = switch (_where) {
      'channel' => _channel ?? '',
      'person' => _person.text.trim().isEmpty ? '' : '@${_person.text.trim().replaceFirst('@', '')}',
      'voice' => widget.voiceRoom ?? '',
      _ => '',
    };
    final ok = switch (_where) { 'channel' => _channel != null, 'person' => _person.text.trim().isNotEmpty, _ => true };
    final canGuests = s.guest == null && s.mayCallGuests && k['external'] == null && _where != 'person';
    // A phone held either way; a short window gets a lower header.
    final phone = MediaQuery.sizeOf(context).shortestSide < 600;
    final short = MediaQuery.sizeOf(context).height < 520;
    final spec = [for (final o in (k['options'] as List<dynamic>? ?? const [])) (o as Map).cast<String, dynamic>()];
    Object? optOf(Map<String, dynamic> o) => (_opts[_kind] ?? const {}).containsKey(o['key']) ? _opts[_kind]![o['key']] : o['default'];
    final options = <String, dynamic>{
      for (final o in spec) o['key'] as String: optOf(o),
      if (_category != null && _kind == 'quiz') 'category': _category,
      if (times.isNotEmpty && clockKind(_kind)) 'time': time ?? 'none',
      if (times.isNotEmpty && !clockKind(_kind)) 'move_time': time ?? 0,
    };

    Widget whereTile(String value, IconData icon, String title, String sub) {
      final sel = _where == value;
      return Padding(
        padding: const EdgeInsets.only(bottom: 8),
        child: Material(
          color: sel ? MagnupColors.accent.withValues(alpha: 0.12) : MagnupColors.panel2,
          borderRadius: BorderRadius.circular(12),
          child: InkWell(
            borderRadius: BorderRadius.circular(12),
            onTap: () => setState(() => _where = value),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
              decoration: BoxDecoration(borderRadius: BorderRadius.circular(12), border: Border.all(color: sel ? MagnupColors.accent : MagnupColors.border, width: sel ? 1.5 : 1)),
              child: Row(children: [
                Icon(icon, size: 20, color: sel ? MagnupColors.accent : MagnupColors.muted),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(title, style: const TextStyle(fontWeight: FontWeight.w700)),
                    Text(sub, style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
                  ]),
                ),
                if (sel) Icon(Icons.check_circle_rounded, size: 20, color: MagnupColors.accent),
              ]),
            ),
          ),
        ),
      );
    }

    return Dialog(
      backgroundColor: MagnupColors.panel,
      insetPadding: EdgeInsets.all(phone ? 12 : 40),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(20)),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 620, maxHeight: 760),
        child: MinHeightScroll(minHeight: 200 + 120 * MediaQuery.textScalerOf(context).scale(1), child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          // Header with the chosen game's art.
          ClipRRect(
            borderRadius: const BorderRadius.vertical(top: Radius.circular(20)),
            child: SizedBox(
              height: short ? 72 : 118,
              child: Stack(children: [
                Positioned.fill(child: CustomPaint(painter: gameBackdrop(_kind))),
                PositionedDirectional(end: 0, top: 0, bottom: 0, width: 260, child: Padding(padding: const EdgeInsets.all(14), child: AnimatedSwitcher(duration: GameMotion.turn, child: KeyedSubtree(key: ValueKey(_kind), child: gameArt(_kind))))),
                Positioned.fill(
                  child: DecoratedBox(
                    decoration: BoxDecoration(gradient: LinearGradient(colors: [Colors.black.withValues(alpha: 0.65), Colors.black.withValues(alpha: 0.05)], stops: const [0.35, 1])),
                  ),
                ),
                PositionedDirectional(
                  start: 22,
                  top: 18,
                  end: 200,
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(l10n.gOpenTable, style: const TextStyle(color: Colors.white70, fontWeight: FontWeight.w600)),
                    const SizedBox(height: 2),
                    Text(k['name'] as String, style: const TextStyle(color: Colors.white, fontSize: 24, fontWeight: FontWeight.w900)),
                    const SizedBox(height: 2),
                    Text(
                      [_players(k), if (k['bots'] == true) l10n.gBotsMaySit].join(' · '),
                      maxLines: 2,
                      style: const TextStyle(color: Colors.white70, fontSize: 12.5),
                    ),
                  ]),
                ),
                PositionedDirectional(top: 6, end: 6, child: IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.pop(context), icon: const Icon(Icons.close_rounded, color: Colors.white))),
              ]),
            ),
          ),
          Flexible(
            child: SingleChildScrollView(
              padding: const EdgeInsets.fromLTRB(22, 18, 22, 8),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                _label(l10n.gameFallback),
                Wrap(spacing: 8, runSpacing: 8, children: [
                  for (final g in s.gameKinds)
                    ChoiceChip(
                      avatar: Icon(gameIcon(g['key'] as String), size: 16),
                      label: Text(g['name'] as String),
                      selected: _kind == g['key'],
                      onSelected: (_) => setState(() => _kind = g['key'] as String),
                    ),
                ]),
                if ((k['about'] as String?)?.isNotEmpty ?? false) ...[
                  const SizedBox(height: 8),
                  Text(k['about'] as String, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                ],
                if (times.isNotEmpty) ...[
                  const SizedBox(height: 18),
                  _label(clockKind(_kind) ? l10n.gTimeClock : l10n.gTimeMove),
                  Wrap(spacing: 8, runSpacing: 8, children: [
                    for (final v in times)
                      _TimeChip(
                        title: timeLabel(_kind, v),
                        sub: clockKind(_kind) ? _chessTimeName('$v') : ((v as num) == 0 ? 'beklemeden' : l10n.gPerMove),
                        selected: '$time' == '$v',
                        onTap: () => setState(() => _time[_kind] = v),
                      ),
                  ]),
                  const SizedBox(height: 6),
                  Text(
                    clockKind(_kind) ? l10n.gTimeClockHelp : l10n.gTimeMoveHelp,
                    style: TextStyle(color: MagnupColors.muted, fontSize: 12),
                  ),
                ],
                for (final o in spec) ...[
                  const SizedBox(height: 18),
                  _label(o['label'] as String? ?? ''),
                  Wrap(spacing: 8, runSpacing: 8, children: [
                    for (final c in (o['choices'] as List<dynamic>? ?? const []).map((x) => (x as Map).cast<String, dynamic>()))
                      _TimeChip(
                        title: c['label'] as String? ?? '${c['v']}',
                        sub: c['sub'] as String? ?? '',
                        wide: true,
                        selected: '${optOf(o)}' == '${c['v']}',
                        onTap: () => setState(() => (_opts[_kind] ??= {})[o['key'] as String] = c['v']),
                      ),
                  ]),
                ],
                if (_kind == 'quiz' && s.quizCategories.isNotEmpty) ...[
                  const SizedBox(height: 18),
                  _label(l10n.sideCategory),
                  Wrap(spacing: 8, runSpacing: 8, children: [
                    ChoiceChip(label: Text(l10n.gMixed), selected: _category == null, onSelected: (_) => setState(() => _category = null)),
                    for (final c in s.quizCategories) ChoiceChip(label: Text(c), selected: _category == c, onSelected: (_) => setState(() => _category = c)),
                  ]),
                ],
                // A guest's table is in the hall, for whoever may sit there.
                if (s.guest != null)
                  Padding(padding: const EdgeInsets.only(top: 16), child: Text(l10n.guestCasual, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)))
                else ...[
                const SizedBox(height: 18),
                _label(l10n.gWhere),
                if (widget.voiceRoom != null) whereTile('voice', Icons.graphic_eq_rounded, l10n.gInVoice(widget.voiceRoom), l10n.gInVoiceSub),
                whereTile('lobby', Icons.public_rounded, solo ? l10n.gSoloLobby : l10n.gInLobby, l10n.gInLobbySub),
                if (chans.isNotEmpty) whereTile('channel', Icons.tag_rounded, l10n.gInChannel, l10n.gInChannelSub),
                if (_where == 'channel')
                  Padding(
                    padding: const EdgeInsets.only(bottom: 10),
                    child: DropdownButtonFormField<String>(
                      initialValue: chans.contains(_channel) ? _channel : null,
                      decoration: InputDecoration(labelText: l10n.operFieldChannel, isDense: true),
                      items: [for (final c in chans) DropdownMenuItem(value: c, child: Text(c))],
                      onChanged: (v) => setState(() => _channel = v),
                    ),
                  ),
                whereTile('person', Icons.person_add_alt_rounded, l10n.gWithPerson, l10n.gWithPersonSub),
                if (_where == 'person')
                  Padding(
                    padding: const EdgeInsets.only(bottom: 10),
                    child: Autocomplete<String>(
                      initialValue: _person.value,
                      optionsBuilder: (v) {
                        final q = v.text.toLowerCase();
                        if (q.isEmpty) return const [];
                        final names = {...s.presence.keys, for (final b in s.buffers.values) if (!b.isChannel && b.name.isNotEmpty && !b.name.startsWith('~')) b.name};
                        return names.where((n) => n.toLowerCase().contains(q) && n != s.nick).take(8);
                      },
                      onSelected: (v) => setState(() => _person.text = v),
                      fieldViewBuilder: (ctx, ctrl, focus, submit) => TextField(
                        controller: ctrl,
                        focusNode: focus,
                        decoration: InputDecoration(labelText: l10n.purgeUsername, isDense: true, prefixIcon: const Icon(Icons.alternate_email_rounded, size: 18)),
                        onChanged: (v) => setState(() => _person.text = v),
                      ),
                    ),
                  ),
                if (canGuests)
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    value: _guests,
                    onChanged: (v) => setState(() => _guests = v),
                    title: Text(l10n.guestTableOpen, style: const TextStyle(fontSize: 14.5, fontWeight: FontWeight.w600)),
                    subtitle: Text(l10n.guestCasualHost, style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
                  ),
                ],
              ]),
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(22, 8, 22, 18),
            child: Row(children: [
              Expanded(
                child: Text(
                  [if (times.isNotEmpty) timeLabel(_kind, time), placeLabel(place)].join(' · '),
                  style: TextStyle(color: MagnupColors.muted, fontSize: 12.5),
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              const SizedBox(width: 8),
              // The buttons stack when they do not fit beside the summary.
              Flexible(
                flex: 2,
                child: OverflowBar(alignment: MainAxisAlignment.end, overflowAlignment: OverflowBarAlignment.end, spacing: 8, overflowSpacing: 4, children: [
                  TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
                  FilledButton.icon(
                    onPressed: ok ? () => Navigator.pop(context, (_kind, place, options, canGuests && _guests)) : null,
                    icon: const Icon(Icons.table_restaurant_rounded, size: 18),
                    label: Text(l10n.gOpenTheTable),
                  ),
                ]),
              ),
            ]),
          ),
        ])),
      ),
    );
  }
}

class _TimeChip extends StatelessWidget {
  const _TimeChip({required this.title, required this.sub, required this.selected, required this.onTap, this.wide = false});
  final String title, sub;
  final bool selected, wide;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Material(
        color: selected ? MagnupColors.accent.withValues(alpha: 0.14) : MagnupColors.panel2,
        borderRadius: BorderRadius.circular(12),
        child: InkWell(
          borderRadius: BorderRadius.circular(12),
          onTap: onTap,
          child: Container(
            width: wide ? 150 : 92,
            padding: const EdgeInsets.symmetric(vertical: 8, horizontal: 6),
            decoration: BoxDecoration(borderRadius: BorderRadius.circular(12), border: Border.all(color: selected ? MagnupColors.accent : MagnupColors.border, width: selected ? 1.5 : 1)),
            child: Column(children: [
              Text(title, style: TextStyle(fontWeight: FontWeight.w800, fontSize: 15, color: selected ? MagnupColors.accent : null, fontFeatures: tabular)),
              Text(sub, textAlign: TextAlign.center, maxLines: 2, style: TextStyle(fontSize: 11, color: MagnupColors.muted)),
            ]),
          ),
        ),
      );
}

// ------------------------------------------------------------------ lobby

class GamesView extends StatefulWidget {
  const GamesView({super.key, required this.session});
  final AccountSession session;

  @override
  State<GamesView> createState() => _GamesViewState();
}

class _GamesViewState extends State<GamesView> {
  String? _boardKind;
  bool _weekly = true;
  List<Map<String, dynamic>> _top = [], _week = [], _mine = [], _recent = [];
  int _weekStart = 0;
  bool _loaded = false;
  String _tableFilter = '';

  String get _acc => widget.session.info.id;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _refresh());
  }

  Future<void> _refresh() async {
    final app = AppScope.of(context);
    await app.loadGameKinds(_acc);
    await app.loadTables(_acc);
    // The page may have been left while those loaded.
    if (!mounted) return;
    await Future.wait([_stats(), _history()]);
    if (mounted) setState(() => _loaded = true);
  }

  List<Map<String, dynamic>> _list(Object? v) => [for (final x in (v as List<dynamic>? ?? const [])) (x as Map).cast<String, dynamic>()];

  Future<void> _stats() async {
    if (!mounted) return;
    final r = await AppScope.of(context).mreq(_acc, 'game.stats', {if (_boardKind != null) 'kind': _boardKind});
    if (!mounted || !r.ok) return;
    setState(() {
      _top = _list(r.r['top']);
      _week = _list(r.r['week']);
      _mine = _list(r.r['mine']);
      _weekStart = (r.r['week_start'] as num?)?.toInt() ?? 0;
    });
  }

  Future<void> _history() async {
    if (!mounted) return;
    final r = await AppScope.of(context).mreq(_acc, 'game.history', {'limit': 8});
    if (!mounted || !r.ok) return;
    setState(() => _recent = _list(r.r['games']));
  }

  int _doneSeen = -1;

  /// 0: the game room (tables, league), 1: tournaments (karar 0048 §E).
  int _section = 0;

  @override
  Widget build(BuildContext context) {
    final phone = MediaQuery.sizeOf(context).width < 600;
    // On narrow screens the "Masan bekliyor" pill floats under the top bar: keep the tabs
    // below it.
    final pill = MediaQuery.sizeOf(context).width < 1100 && waitingPillShown(AppScope.of(context));
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: EdgeInsets.fromLTRB(phone ? 12 : 24, (phone ? 10 : 14) + (pill ? 40 : 0), phone ? 12 : 24, 0),
        child: Align(
          alignment: AlignmentDirectional.centerStart,
          child: SegmentedButton<int>(
            showSelectedIcon: false,
            segments: [
              ButtonSegment(value: 0, icon: const Icon(Icons.table_restaurant_rounded, size: 18), label: Text(l10n.gHallTab)),
              ButtonSegment(value: 1, icon: const Icon(Icons.emoji_events_rounded, size: 18), label: Text(l10n.trTitle)),
            ],
            selected: {_section},
            onSelectionChanged: (v) => setState(() => _section = v.first),
          ),
        ),
      ),
      Expanded(child: _section == 0 ? _salon(context) : TourneyView(session: widget.session)),
    ]);
  }

  Widget _salon(BuildContext context) {
    AppScope.of(context);
    final s = widget.session;
    // A game just finished somewhere I sit: ratings, league and history changed.
    final done = s.tables.values.where((t) => t['status'] == 'done').length;
    if (_doneSeen >= 0 && done != _doneSeen) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        _stats();
        _history();
      });
    }
    _doneSeen = done;
    final builtIn = s.gameKinds.where((k) => k['external'] != true).toList();
    final big = builtIn.where((k) => const {'tavla', 'chess', 'okey', 'okey101', 'dama'}.contains(k['key'])).toList();
    final cards = builtIn.where((k) => cardKinds.contains(k['key'])).toList();
    final small = builtIn.where((k) => !const {'tavla', 'chess', 'okey', 'okey101', 'dama'}.contains(k['key']) && !cardKinds.contains(k['key'])).toList();
    final external = s.gameKinds.where((k) => k['external'] == true).toList();
    final allTables = openTables(s);
    final tables = _tableFilter.isEmpty ? allTables : allTables.where((t) => t['kind'] == _tableFilter).toList();
    final kindName = {for (final k in s.gameKinds) k['key'] as String: k['name'] as String};
    final countByKind = <String, int>{};
    for (final t in allTables) {
      countByKind[t['kind'] as String? ?? ''] = (countByKind[t['kind']] ?? 0) + 1;
    }
    final ratingByKind = {for (final m in _mine) m['kind'] as String: (m['rating'] as num?)?.toInt()};
    final playing = allTables.where((t) => t['status'] == 'playing').length;

    return LayoutBuilder(builder: (context, c) {
      final wide = c.maxWidth >= 1080;
      final phone = c.maxWidth < 600;
      final main = <Widget>[
        _Hero(
          phone: phone,
          tables: allTables.length,
          playing: playing,
          best: _mine.isEmpty ? null : _mine.map((m) => (m['rating'] as num?)?.toInt() ?? 0).reduce((a, b) => a > b ? a : b),
          onCreate: () => showCreateTable(context, _acc),
        ),
        const SizedBox(height: 22),
        if (!_loaded && s.gameKinds.isEmpty) const Center(child: Padding(padding: EdgeInsets.all(30), child: CircularProgressIndicator())),
        if (big.isNotEmpty) ...[
          _Heading(icon: Icons.table_restaurant_rounded, text: l10n.gTableGames),
          LayoutBuilder(builder: (context, cc) {
            // Three table games side by side whenever they fit (no lone card on a second row).
            final cols = cc.maxWidth > 720 ? 3 : (cc.maxWidth > 460 ? 2 : 1);
            final w = (cc.maxWidth - 14 * (cols - 1)) / cols;
            return Wrap(spacing: 14, runSpacing: 14, children: [
              for (final k in big)
                SizedBox(
                  width: w,
                  height: w < 330 ? 262 : 230,
                  child: _BigKindCard(
                    k: k,
                    open: countByKind[k['key']] ?? 0,
                    rating: ratingByKind[k['key']],
                    onOpen: () => showCreateTable(context, _acc, kind: k['key'] as String),
                    onQuick: () => quickPlay(context, _acc, k['key'] as String),
                  ),
                ),
            ]);
          }),
        ],
        if (cards.isNotEmpty) ...[
          const SizedBox(height: 24),
          _Heading(icon: Icons.style_rounded, text: l10n.gCardGames),
          LayoutBuilder(builder: (context, cc) {
            final cols = cc.maxWidth > 720 ? 3 : (cc.maxWidth > 460 ? 2 : 1);
            final w = (cc.maxWidth - 14 * (cols - 1)) / cols;
            return Wrap(spacing: 14, runSpacing: 14, children: [
              for (final k in cards)
                SizedBox(
                  width: w,
                  height: w < 330 ? 262 : 230,
                  child: _BigKindCard(
                    k: k,
                    open: countByKind[k['key']] ?? 0,
                    rating: ratingByKind[k['key']],
                    onOpen: () => showCreateTable(context, _acc, kind: k['key'] as String),
                    onQuick: () => quickPlay(context, _acc, k['key'] as String),
                  ),
                ),
            ]);
          }),
        ],
        if (small.isNotEmpty) ...[
          const SizedBox(height: 24),
          _Heading(icon: Icons.bolt_rounded, text: l10n.gQuickGames),
          _smallGrid(small, countByKind, ratingByKind),
        ],
        if (external.isNotEmpty) ...[
          const SizedBox(height: 24),
          _Heading(icon: Icons.extension_rounded, text: l10n.gCommunityGames),
          _smallGrid(external, countByKind, ratingByKind),
        ],
        const SizedBox(height: 26),
        _Heading(icon: Icons.chair_alt_rounded, text: l10n.gOpenTables, trailing: '${allTables.length}'),
        if (allTables.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(bottom: 10),
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(children: [
                ChoiceChip(label: Text(l10n.commonSeeAll), selected: _tableFilter.isEmpty, onSelected: (_) => setState(() => _tableFilter = '')),
                for (final e in countByKind.entries)
                  Padding(
                    padding: const EdgeInsetsDirectional.only(start: 6),
                    child: ChoiceChip(label: Text('${kindName[e.key] ?? e.key} ${e.value}'), selected: _tableFilter == e.key, onSelected: (_) => setState(() => _tableFilter = e.key)),
                  ),
              ]),
            ),
          ),
        if (tables.isEmpty)
          _Empty(
            icon: Icons.chair_alt_outlined,
            title: l10n.gNoOpenTables,
            text: l10n.gFirstTable,
            action: FilledButton.tonalIcon(onPressed: () => showCreateTable(context, _acc), icon: const Icon(Icons.add_rounded), label: Text(l10n.gOpenTable)),
          )
        else
          for (final t in tables) TableTile(accountId: _acc, t: t),
      ];

      final side = <Widget>[
        _LeagueCard(
          weekly: _weekly,
          onWeekly: (v) => setState(() => _weekly = v),
          kind: _boardKind,
          kinds: s.gameKinds,
          onKind: (k) {
            setState(() => _boardKind = k);
            _stats();
          },
          rows: _weekly ? _week : _top,
          me: s.nick ?? '',
          weekStart: _weekStart,
        ),
        const SizedBox(height: 16),
        _MyRatings(mine: _mine, kindName: kindName),
        const SizedBox(height: 16),
        _RecentGames(accountId: _acc, games: _recent, me: s.nick ?? '', kindName: kindName),
      ];

      final pad = EdgeInsets.fromLTRB(phone ? 12 : 24, phone ? 12 : 22, phone ? 12 : 24, 40);
      return RefreshIndicator(
        onRefresh: _refresh,
        child: wide
            ? SingleChildScrollView(
                physics: const AlwaysScrollableScrollPhysics(),
                padding: pad,
                child: Center(
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 1440),
                    child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      Expanded(child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: main)),
                      const SizedBox(width: 22),
                      SizedBox(width: 360, child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: side)),
                    ]),
                  ),
                ),
              )
            : ListView(padding: pad, children: [
                ...main,
                const SizedBox(height: 26),
                if (c.maxWidth >= 760)
                  Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Expanded(child: side[0]),
                    const SizedBox(width: 16),
                    Expanded(child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: side.sublist(2))),
                  ])
                else
                  ...side,
              ]),
      );
    });
  }

  Widget _smallGrid(List<Map<String, dynamic>> kinds, Map<String, int> counts, Map<String, int?> ratings) => LayoutBuilder(builder: (context, cc) {
        final cols = (cc.maxWidth / 195).floor().clamp(1, 4);
        final w = (cc.maxWidth - 12 * (cols - 1)) / cols;
        return Wrap(spacing: 12, runSpacing: 12, children: [
          for (final k in kinds)
            SizedBox(
              width: w,
              height: 96,
              child: _SmallKindCard(
                k: k,
                open: counts[k['key']] ?? 0,
                rating: ratings[k['key']],
                onOpen: () => showCreateTable(context, _acc, kind: k['key'] as String),
                onQuick: () => quickPlay(context, _acc, k['key'] as String),
              ),
            ),
        ]);
      });
}

class _Hero extends StatelessWidget {
  const _Hero({required this.phone, required this.tables, required this.playing, required this.best, required this.onCreate});
  final bool phone;
  final int tables, playing;
  final int? best;
  final VoidCallback onCreate;

  @override
  Widget build(BuildContext context) => ClipRRect(
        borderRadius: BorderRadius.circular(22),
        // At least this tall; large text makes it taller instead of overflowing.
        child: ConstrainedBox(
          constraints: BoxConstraints(minHeight: phone ? 150 : 168),
          child: Stack(children: [
            Positioned.fill(child: CustomPaint(painter: WoodPainter(radius: 0, seed: 31))),
            Positioned.fill(
              child: DecoratedBox(
                decoration: BoxDecoration(
                  gradient: RadialGradient(center: const Alignment(0.7, -0.3), radius: 1.2, colors: [GameMat.gold.withValues(alpha: 0.18), Colors.black.withValues(alpha: 0.55)]),
                ),
              ),
            ),
            if (!phone) const PositionedDirectional(end: 24, top: 18, bottom: 18, width: 300, child: Opacity(opacity: 0.9, child: TavlaPreview())),
            Padding(
              padding: EdgeInsetsDirectional.fromSTEB(phone ? 18 : 28, phone ? 16 : 22, phone ? 18 : 340, phone ? 16 : 22),
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(l10n.gHall, style: TextStyle(color: Colors.white, fontSize: phone ? 22 : 28, fontWeight: FontWeight.w900, letterSpacing: -0.3)),
                const SizedBox(height: 4),
                Text(
                  l10n.gHallSub,
                  maxLines: 2,
                  style: TextStyle(color: Colors.white.withValues(alpha: 0.75), fontSize: 13.5),
                ),
                SizedBox(height: phone ? 18 : 30),
                Wrap(spacing: 14, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
                  FilledButton.icon(
                    style: FilledButton.styleFrom(backgroundColor: GameMat.gold, foregroundColor: const Color(0xFF2A1D14), padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 14)),
                    onPressed: onCreate,
                    icon: const Icon(Icons.add_rounded),
                    label: Text(l10n.gOpenTable, style: const TextStyle(fontWeight: FontWeight.w800)),
                  ),
                  _HeroStat(icon: Icons.chair_alt_rounded, text: l10n.gOpenTablesN(tables)),
                  if (playing > 0) _HeroStat(icon: Icons.play_circle_outline_rounded, text: l10n.gPlayingN(playing)),
                  if (best != null && !phone) _HeroStat(icon: Icons.military_tech_rounded, text: '${rankName(best!)} · $best'),
                ]),
              ]),
            ),
          ]),
        ),
      );
}

class _HeroStat extends StatelessWidget {
  const _HeroStat({required this.icon, required this.text});
  final IconData icon;
  final String text;

  @override
  Widget build(BuildContext context) => Row(mainAxisSize: MainAxisSize.min, children: [
        Icon(icon, size: 16, color: GameMat.cream),
        const SizedBox(width: 5),
        Flexible(child: Text(text, style: const TextStyle(color: GameMat.cream, fontWeight: FontWeight.w600, fontSize: 13))),
      ]);
}

class _Heading extends StatelessWidget {
  const _Heading({required this.icon, required this.text, this.trailing});
  final IconData icon;
  final String text;
  final String? trailing;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(bottom: 12),
        child: Row(children: [
          Icon(icon, size: 19, color: MagnupColors.accent),
          const SizedBox(width: 8),
          Flexible(child: Text(text, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w800))),
          if (trailing != null) ...[
            const SizedBox(width: 8),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1),
              decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(10)),
              child: Text(trailing!, style: TextStyle(color: MagnupColors.muted, fontWeight: FontWeight.w700, fontSize: 12)),
            ),
          ],
        ]),
      );
}

class _Empty extends StatelessWidget {
  const _Empty({required this.icon, required this.title, required this.text, this.action});
  final IconData icon;
  final String title, text;
  final Widget? action;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(vertical: 26, horizontal: 20),
        decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(16), border: Border.all(color: MagnupColors.border)),
        child: Column(children: [
          Icon(icon, size: 34, color: MagnupColors.muted),
          const SizedBox(height: 10),
          Text(title, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 15)),
          const SizedBox(height: 4),
          Text(text, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)),
          if (action != null) ...[const SizedBox(height: 14), action!],
        ]),
      );
}

/// A large card for a table game: its board on felt, name, players, my rank, buttons.
class _BigKindCard extends StatefulWidget {
  const _BigKindCard({required this.k, required this.open, required this.rating, required this.onOpen, required this.onQuick});
  final Map<String, dynamic> k;
  final int open;
  final int? rating;
  final VoidCallback onOpen, onQuick;

  @override
  State<_BigKindCard> createState() => _BigKindCardState();
}

class _BigKindCardState extends State<_BigKindCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final k = widget.k;
    final key = k['key'] as String;
    return MouseRegion(
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: AnimatedContainer(
        duration: const Duration(milliseconds: 180),
        transform: Matrix4.translationValues(0, _hover ? -3 : 0, 0),
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(20),
          boxShadow: [BoxShadow(color: Colors.black.withValues(alpha: _hover ? 0.4 : 0.22), blurRadius: _hover ? 24 : 12, offset: Offset(0, _hover ? 12 : 6))],
        ),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(20),
          child: Material(
            color: MagnupColors.panel,
            child: InkWell(
              onTap: widget.onOpen,
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                Expanded(
                  child: Stack(children: [
                    Positioned.fill(child: CustomPaint(painter: gameBackdrop(key))),
                    Positioned.fill(child: Padding(padding: const EdgeInsets.fromLTRB(14, 14, 14, 10), child: gameArt(key))),
                    Positioned.fill(
                      child: DecoratedBox(
                        decoration: BoxDecoration(gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Colors.transparent, Colors.black.withValues(alpha: 0.45)], stops: const [0.55, 1])),
                      ),
                    ),
                    if (widget.open > 0)
                      PositionedDirectional(
                        top: 10,
                        start: 10,
                        child: Container(
                          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                          decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.6), borderRadius: BorderRadius.circular(10)),
                          child: Row(mainAxisSize: MainAxisSize.min, children: [
                            Container(width: 7, height: 7, decoration: const BoxDecoration(shape: BoxShape.circle, color: Color(0xFF3DDC97))),
                            const SizedBox(width: 5),
                            Text(l10n.gTablesN(widget.open), style: const TextStyle(color: Colors.white, fontSize: 11.5, fontWeight: FontWeight.w700)),
                          ]),
                        ),
                      ),
                    if (widget.rating != null)
                      PositionedDirectional(
                        top: 10,
                        end: 10,
                        child: Container(
                          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                          decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.6), borderRadius: BorderRadius.circular(10)),
                          child: Tooltip(message: l10n.gYourRating, child: RankBadge(rating: widget.rating!)),
                        ),
                      ),
                  ]),
                ),
                LayoutBuilder(builder: (context, c) {
                  final title = Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(k['name'] as String, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w900)),
                    Text(
                      [_players(k), if (k['times'] != null) timeLabel(key, k['default_time'])].join(' · '),
                      style: TextStyle(fontSize: 12, color: MagnupColors.muted),
                    ),
                  ]);
                  final open = TextButton(onPressed: widget.onOpen, child: Text(l10n.gOpenTable));
                  final quick = FilledButton.icon(
                    onPressed: widget.onQuick,
                    style: FilledButton.styleFrom(visualDensity: VisualDensity.compact),
                    icon: const Icon(Icons.bolt_rounded, size: 18),
                    label: Text(l10n.gPlay),
                  );
                  // A narrow card puts its buttons under the name instead of squeezing them.
                  if (c.maxWidth < 330) {
                    return Padding(
                      padding: const EdgeInsetsDirectional.fromSTEB(14, 10, 12, 12),
                      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                        title,
                        const SizedBox(height: 8),
                        Row(children: [Expanded(child: open), const SizedBox(width: 6), Expanded(child: quick)]),
                      ]),
                    );
                  }
                  return Padding(
                    padding: const EdgeInsetsDirectional.fromSTEB(16, 10, 10, 10),
                    child: Row(children: [Expanded(child: title), open, const SizedBox(width: 4), quick]),
                  );
                }),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

class _SmallKindCard extends StatelessWidget {
  const _SmallKindCard({required this.k, required this.open, required this.rating, required this.onOpen, required this.onQuick});
  final Map<String, dynamic> k;
  final int open;
  final int? rating;
  final VoidCallback onOpen, onQuick;

  @override
  Widget build(BuildContext context) {
    final key = k['key'] as String;
    return Material(
      color: MagnupColors.panel,
      borderRadius: BorderRadius.circular(16),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onOpen,
        child: Container(
          decoration: BoxDecoration(borderRadius: BorderRadius.circular(16), border: Border.all(color: MagnupColors.border)),
          child: Row(children: [
            SizedBox(
              width: 80,
              child: Stack(children: [
                Positioned.fill(child: CustomPaint(painter: gameBackdrop(key))),
                Positioned.fill(child: gameArt(key, small: true)),
              ]),
            ),
            Expanded(
              child: Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(12, 10, 6, 10),
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisAlignment: MainAxisAlignment.center, children: [
                  Text(k['name'] as String, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 15, height: 1.15)),
                  const SizedBox(height: 2),
                  Text(
                    [_players(k), if (open > 0) l10n.gTablesN(open), if (k['by'] != null) l10n.gMadeBy(k['by'])].join(' · '),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(fontSize: 12, color: MagnupColors.muted),
                  ),
                  if (rating != null) Padding(padding: const EdgeInsets.only(top: 4), child: Tooltip(message: l10n.gYourRating, child: RankBadge(rating: rating!))),
                ]),
              ),
            ),
            IconButton(
              tooltip: l10n.gQuickPlay,
              onPressed: onQuick,
              visualDensity: VisualDensity.compact,
              icon: Icon(Icons.play_circle_fill_rounded, color: MagnupColors.accent, size: 30),
            ),
          ]),
        ),
      ),
    );
  }
}

/// Weekly league (3 for a win, 1 for a draw, since Monday) or the all-time board.
class _LeagueCard extends StatelessWidget {
  const _LeagueCard({
    required this.weekly,
    required this.onWeekly,
    required this.kind,
    required this.kinds,
    required this.onKind,
    required this.rows,
    required this.me,
    required this.weekStart,
  });
  final bool weekly;
  final ValueChanged<bool> onWeekly;
  final String? kind;
  final List<Map<String, dynamic>> kinds;
  final ValueChanged<String?> onKind;
  final List<Map<String, dynamic>> rows;
  final String me;
  final int weekStart;

  @override
  Widget build(BuildContext context) {
    final ends = weekStart == 0 ? null : DateTime.fromMillisecondsSinceEpoch(weekStart).add(const Duration(days: 7)).difference(DateTime.now());
    final myIndex = rows.indexWhere((r) => r['user'] == me);
    return _Panel(
      title: weekly ? l10n.gWeekly : l10n.gOverall,
      icon: Icons.emoji_events_rounded,
      trailing: SegmentedButton<bool>(
        showSelectedIcon: false,
        style: const ButtonStyle(visualDensity: VisualDensity.compact, tapTargetSize: MaterialTapTargetSize.shrinkWrap),
        segments: [ButtonSegment(value: true, label: Text(l10n.gWeek)), ButtonSegment(value: false, label: Text(l10n.gOverallShort))],
        selected: {weekly},
        onSelectionChanged: (v) => onWeekly(v.first),
      ),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        SizedBox(
          height: 34,
          child: ListView(scrollDirection: Axis.horizontal, children: [
            ChoiceChip(label: Text(l10n.commonSeeAll), visualDensity: VisualDensity.compact, selected: kind == null, onSelected: (_) => onKind(null)),
            for (final k in kinds)
              Padding(
                padding: const EdgeInsetsDirectional.only(start: 6),
                child: ChoiceChip(label: Text(k['name'] as String), visualDensity: VisualDensity.compact, selected: kind == k['key'], onSelected: (_) => onKind(k['key'] as String)),
              ),
          ]),
        ),
        if (weekly && ends != null) ...[
          const SizedBox(height: 8),
          Text(
            l10n.gLeagueRules('${ends.inDays > 0 ? '${l10n.durDays(ends.inDays)} ' : ''}${l10n.durHours(ends.inHours % 24)}'),
            style: TextStyle(color: MagnupColors.muted, fontSize: 12),
          ),
        ],
        const SizedBox(height: 10),
        if (rows.isEmpty)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 18),
            child: Text(weekly ? l10n.gWeeklyEmpty : l10n.gNoFinished, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)),
          )
        else ...[
          if (rows.length >= 3) _Podium(rows: rows.take(3).toList(), weekly: weekly, me: me),
          for (final (i, r) in rows.indexed.skip(rows.length >= 3 ? 3 : 0).take(7)) _LeagueRow(place: i + 1, r: r, weekly: weekly, me: r['user'] == me),
          if (myIndex >= 10) ...[
            Padding(padding: const EdgeInsets.symmetric(vertical: 4), child: Center(child: Text('···', style: TextStyle(color: MagnupColors.muted)))),
            _LeagueRow(place: myIndex + 1, r: rows[myIndex], weekly: weekly, me: true),
          ],
        ],
      ]),
    );
  }
}

class _Podium extends StatelessWidget {
  const _Podium({required this.rows, required this.weekly, required this.me});
  final List<Map<String, dynamic>> rows;
  final bool weekly;
  final String me;

  @override
  Widget build(BuildContext context) {
    Widget step(int i, double h) {
      final r = rows[i];
      const medals = [Color(0xFFF2C14E), Color(0xFFC9D1DA), Color(0xFFC48A5A)];
      return Expanded(
        child: Column(mainAxisAlignment: MainAxisAlignment.end, children: [
          Stack(clipBehavior: Clip.none, alignment: Alignment.center, children: [
            Container(
              padding: const EdgeInsets.all(2.5),
              decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: medals[i], width: 2.5)),
              child: NickAvatar(nick: r['user'] as String, size: i == 0 ? 50 : 42),
            ),
            if (i == 0) const Positioned(top: -16, child: Text('👑', style: TextStyle(fontSize: 18))),
          ]),
          const SizedBox(height: 6),
          Text(r['user'] as String, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontWeight: r['user'] == me ? FontWeight.w900 : FontWeight.w700, fontSize: 13)),
          Text(weekly ? l10n.gPoints((r['points'] as num?)?.toInt() ?? 0) : '${r['rating']}', style: TextStyle(color: MagnupColors.muted, fontSize: 12, fontFeatures: tabular)),
          const SizedBox(height: 6),
          Container(
            height: h,
            margin: const EdgeInsets.symmetric(horizontal: 6),
            alignment: Alignment.center,
            decoration: BoxDecoration(
              borderRadius: const BorderRadius.vertical(top: Radius.circular(10)),
              gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [medals[i].withValues(alpha: 0.45), medals[i].withValues(alpha: 0.1)]),
            ),
            child: Text('${i + 1}', style: TextStyle(fontWeight: FontWeight.w900, fontSize: 20, color: medals[i])),
          ),
        ]),
      );
    }

    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: SizedBox(
        height: 172,
        child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [step(1, 46), step(0, 66), step(2, 32)]),
      ),
    );
  }
}

class _LeagueRow extends StatelessWidget {
  const _LeagueRow({required this.place, required this.r, required this.weekly, required this.me});
  final int place;
  final Map<String, dynamic> r;
  final bool weekly, me;

  @override
  Widget build(BuildContext context) {
    final rating = (r['rating'] as num?)?.toInt();
    return Container(
      margin: const EdgeInsets.only(bottom: 4),
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
      decoration: BoxDecoration(color: me ? MagnupColors.accent.withValues(alpha: 0.12) : Colors.transparent, borderRadius: BorderRadius.circular(10)),
      child: Row(children: [
        SizedBox(width: 26, child: Text('$place', style: TextStyle(color: MagnupColors.muted, fontWeight: FontWeight.w800, fontFeatures: tabular))),
        NickAvatar(nick: r['user'] as String, size: 26),
        const SizedBox(width: 10),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(r['user'] as String, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontWeight: me ? FontWeight.w900 : FontWeight.w600)),
            Text(l10n.gPlayedWon(r['played'], r['won']), style: TextStyle(color: MagnupColors.muted, fontSize: 11.5)),
          ]),
        ),
        if (weekly)
          Text('${r['points']}', style: TextStyle(fontWeight: FontWeight.w900, color: MagnupColors.accent, fontFeatures: tabular))
        else if (rating != null)
          RankBadge(rating: rating, compact: true),
      ]),
    );
  }
}

class _Panel extends StatelessWidget {
  const _Panel({required this.title, required this.icon, required this.child, this.trailing});
  final String title;
  final IconData icon;
  final Widget child;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.all(16),
        decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(18), border: Border.all(color: MagnupColors.border)),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Row(children: [
            Icon(icon, size: 19, color: MagnupColors.accent),
            const SizedBox(width: 8),
            Expanded(child: Text(title, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 15.5))),
            if (trailing != null) trailing!,
          ]),
          const SizedBox(height: 12),
          child,
        ]),
      );
}

class _MyRatings extends StatelessWidget {
  const _MyRatings({required this.mine, required this.kindName});
  final List<Map<String, dynamic>> mine;
  final Map<String, String> kindName;

  @override
  Widget build(BuildContext context) => _Panel(
        title: l10n.gMyRating,
        icon: Icons.military_tech_rounded,
        child: mine.isEmpty
            ? Text(l10n.gMyRatingEmpty, style: TextStyle(color: MagnupColors.muted, fontSize: 13))
            : Column(children: [
                for (final m in mine)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 10),
                    child: Row(children: [
                      Container(
                        width: 36,
                        height: 36,
                        decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(10)),
                        child: Center(child: gameIconWidget(m['kind'] as String, size: 19, color: MagnupColors.accent)),
                      ),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                          Text(kindName[m['kind']] ?? m['kind'] as String, style: const TextStyle(fontWeight: FontWeight.w700)),
                          Text(
                            '${l10n.gWdl(m['won'], m['drawn'], (m['played'] as num) - (m['won'] as num) - (m['drawn'] as num))}'
                            '${(m['streak'] as num? ?? 0) >= 2 ? ' · ${l10n.gStreak(m['streak'])}' : ''}',
                            style: TextStyle(color: MagnupColors.muted, fontSize: 12, fontFeatures: tabular),
                          ),
                        ]),
                      ),
                      Column(crossAxisAlignment: CrossAxisAlignment.end, children: [
                        RankBadge(rating: (m['rating'] as num?)?.toInt() ?? 1000, compact: true),
                        Text(l10n.gBest(m['best']), style: TextStyle(color: MagnupColors.muted, fontSize: 11, fontFeatures: tabular)),
                      ]),
                    ]),
                  ),
              ]),
      );
}

class _RecentGames extends StatelessWidget {
  const _RecentGames({required this.accountId, required this.games, required this.me, required this.kindName});
  final String accountId;
  final List<Map<String, dynamic>> games;
  final String me;
  final Map<String, String> kindName;

  @override
  Widget build(BuildContext context) => _Panel(
        title: l10n.gMyRecent,
        icon: Icons.history_rounded,
        child: games.isEmpty
            ? Text(l10n.gMyRecentEmpty, style: TextStyle(color: MagnupColors.muted, fontSize: 13))
            : Column(children: [for (final g in games) GameHistoryRow(accountId: accountId, g: g, me: me, kindName: kindName)]),
      );
}

/// One finished game: result for `me`, rivals, rating change, watch again.
class GameHistoryRow extends StatelessWidget {
  const GameHistoryRow({super.key, required this.accountId, required this.g, required this.me, this.kindName = const {}});
  final String accountId;
  final Map<String, dynamic> g;
  final String me;
  final Map<String, String> kindName;

  @override
  Widget build(BuildContext context) {
    final players = [for (final p in (g['players'] as List<dynamic>? ?? const [])) (p as Map).cast<String, dynamic>()];
    final mine = players.where((p) => (p['name'] as String).toLowerCase() == me.toLowerCase()).firstOrNull;
    final others = players.where((p) => p != mine).map((p) => p['name'] as String).toList();
    final (label, color) = mine == null
        ? ('—', MagnupColors.muted)
        : mine['won'] == true
            ? ('G', const Color(0xFF2EB67D))
            : mine['drawn'] == true
                ? ('B', MagnupColors.muted)
                : ('M', MagnupColors.danger);
    final before = (mine?['before'] as num?)?.toInt(), after = (mine?['after'] as num?)?.toInt();
    final delta = before != null && after != null ? after - before : null;
    return InkWell(
      borderRadius: BorderRadius.circular(10),
      onTap: () => openReplay(context, accountId, (g['id'] as num).toInt()),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 6, horizontal: 4),
        child: Row(children: [
          Container(
            width: 30,
            height: 30,
            alignment: Alignment.center,
            decoration: BoxDecoration(color: color.withValues(alpha: 0.15), borderRadius: BorderRadius.circular(9)),
            child: Text(label, style: TextStyle(color: color, fontWeight: FontWeight.w900)),
          ),
          const SizedBox(width: 10),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(
                '${kindName[g['kind']] ?? g['name']}${others.isEmpty ? '' : ' · ${others.join(', ')}'}',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13.5),
              ),
              Text('${_ago((g['ts'] as num).toInt())} · ${g['reason'] ?? ''}', maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 11.5)),
            ]),
          ),
          if (delta != null)
            Padding(
              padding: const EdgeInsetsDirectional.only(start: 6),
              child: Text(
                delta >= 0 ? '+$delta' : '$delta',
                style: TextStyle(fontWeight: FontWeight.w800, fontSize: 12.5, color: delta >= 0 ? const Color(0xFF2EB67D) : MagnupColors.danger, fontFeatures: tabular),
              ),
            ),
          Tooltip(message: l10n.gameWatchReplay, child: Icon(Icons.play_circle_outline_rounded, color: MagnupColors.muted, size: 22)),
        ]),
      ),
    );
  }
}

/// One table in a list: the game, where, who sits (with ranks), the time rule, and join /
/// watch / open.
class TableTile extends StatelessWidget {
  const TableTile({super.key, required this.accountId, required this.t, this.dense = false});
  final String accountId;
  final Map<String, dynamic> t;
  final bool dense;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[accountId];
    final id = (t['id'] as num).toInt();
    final seats = (t['seats'] as List<dynamic>? ?? const []).cast<String?>();
    final elo = (t['elo'] as List<dynamic>? ?? const []);
    final waiting = t['status'] == 'waiting';
    final mine = s != null && usersOf(t).contains(s.nick);
    final free = seats.where((x) => x == null).length;
    final watchers = (t['spectators'] as num? ?? 0).toInt();
    final time = t['time'] as String?;
    final kind = t['kind'] as String? ?? '';
    final action = mine
        ? FilledButton.tonal(onPressed: () => openGame(context, accountId, id), child: Text(l10n.gBackToTable))
        : waiting && free > 0
            ? FilledButton(onPressed: () => joinTable(context, accountId, id), child: Text(l10n.gSit))
            : OutlinedButton.icon(onPressed: () => openGame(context, accountId, id), icon: const Icon(Icons.visibility_outlined, size: 17), label: Text(l10n.gWatch));
    return Padding(
      padding: EdgeInsets.only(bottom: dense ? 6 : 10),
      child: Material(
        color: dense ? MagnupColors.panel2 : MagnupColors.panel,
        borderRadius: BorderRadius.circular(14),
        child: InkWell(
          borderRadius: BorderRadius.circular(14),
          onTap: () => openGame(context, accountId, id),
          child: Container(
            padding: EdgeInsets.symmetric(horizontal: 12, vertical: dense ? 8 : 12),
            decoration: BoxDecoration(borderRadius: BorderRadius.circular(14), border: Border.all(color: mine ? MagnupColors.accent.withValues(alpha: 0.6) : MagnupColors.border)),
            // On a phone the button goes under the names instead of squeezing them.
            child: LayoutBuilder(builder: (context, c) {
              final narrow = c.maxWidth < 400 * MediaQuery.textScalerOf(context).scale(1);
              final info = Row(children: [
              ClipRRect(
                borderRadius: BorderRadius.circular(11),
                child: SizedBox(
                  width: dense ? 40 : 52,
                  height: dense ? 40 : 52,
                  child: Stack(children: [
                    Positioned.fill(child: CustomPaint(painter: gameBackdrop(kind))),
                    Center(child: gameIconWidget(kind, color: GameMat.cream, size: dense ? 20 : 24)),
                  ]),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Wrap(spacing: 8, runSpacing: 3, crossAxisAlignment: WrapCrossAlignment.center, children: [
                    Text(gameName(t), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w800)),
                    _StatusPill(waiting: waiting, free: free),
                    if (waiting && free > 0 && waitingMinutes(t) >= 10)
                      Tooltip(
                        message: l10n.gLongWait,
                        child: Container(
                          padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
                          decoration: BoxDecoration(color: MagnupColors.warning.withValues(alpha: 0.16), borderRadius: BorderRadius.circular(99)),
                          child: Text(l10n.gWaitingMin(waitingMinutes(t)), style: TextStyle(color: MagnupColors.warning, fontSize: 11, fontWeight: FontWeight.w700)),
                        ),
                      ),
                  ]),
                  const SizedBox(height: 4),
                  Row(children: [
                    // Who sits: avatars with an empty ring for a free seat.
                    for (final (i, n) in seats.indexed.take(4))
                      Padding(
                        padding: const EdgeInsetsDirectional.only(end: 4),
                        child: n == null
                            ? Container(
                                width: 22,
                                height: 22,
                                decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: MagnupColors.muted.withValues(alpha: 0.5), width: 1.5)),
                                child: Icon(Icons.add, size: 13, color: MagnupColors.muted),
                              )
                            : Tooltip(
                                message: i < elo.length && elo[i] != null ? '$n · ${elo[i]}' : n,
                                child: NickAvatar(nick: n, size: 22),
                              ),
                      ),
                    const SizedBox(width: 4),
                    Flexible(
                      child: Text(
                        [
                          seats.whereType<String>().join(', '),
                          placeLabel(t['place'] as String? ?? ''),
                          if (time != null && time.isNotEmpty) time,
                          if (watchers > 0) l10n.gWatchers(watchers),
                          if (t['guests'] == true) l10n.guestCasualShort,
                        ].where((x) => x.isNotEmpty).join(' · '),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(color: MagnupColors.muted, fontSize: 12),
                      ),
                    ),
                  ]),
                ]),
              ),
              if (!narrow) ...[const SizedBox(width: 8), action],
              ]);
              if (!narrow) return info;
              return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [info, const SizedBox(height: 10), action]);
            }),
          ),
        ),
      ),
    );
  }
}

class _StatusPill extends StatelessWidget {
  const _StatusPill({required this.waiting, required this.free});
  final bool waiting;
  final int free;

  @override
  Widget build(BuildContext context) {
    final (text, color) = waiting ? (free > 0 ? (l10n.gFreeSeats(free), const Color(0xFF2EB67D)) : (l10n.gStarting, MagnupColors.warning)) : (l10n.gPlaying, MagnupColors.accent);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 1.5),
      decoration: BoxDecoration(color: color.withValues(alpha: 0.14), borderRadius: BorderRadius.circular(8)),
      child: Text(text, style: TextStyle(color: color, fontSize: 11, fontWeight: FontWeight.w800)),
    );
  }
}

/// The home page card: a few open tables.
class OpenTablesSummary extends StatefulWidget {
  const OpenTablesSummary({super.key, required this.session});
  final AccountSession session;

  @override
  State<OpenTablesSummary> createState() => _OpenTablesSummaryState();
}

class _OpenTablesSummaryState extends State<OpenTablesSummary> {
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) AppScope.of(context).loadTables(widget.session.info.id);
    });
  }

  @override
  Widget build(BuildContext context) {
    final tables = openTables(widget.session).take(3).toList();
    if (tables.isEmpty) {
      return Row(children: [
        Expanded(child: Text(l10n.gNoOpen, style: TextStyle(color: MagnupColors.muted))),
        TextButton.icon(onPressed: () => showCreateTable(context, widget.session.info.id), icon: const Icon(Icons.add, size: 18), label: Text(l10n.gOpenTable)),
      ]);
    }
    return Column(children: [for (final t in tables) TableTile(accountId: widget.session.info.id, t: t, dense: true)]);
  }
}

/// The games part of a profile card: ratings per game, last games, an invitation.
class ProfileGames extends StatefulWidget {
  const ProfileGames({super.key, required this.accountId, required this.user, required this.isMe, this.onInvite});
  final String accountId, user;
  final bool isMe;
  final VoidCallback? onInvite;

  @override
  State<ProfileGames> createState() => _ProfileGamesState();
}

class _ProfileGamesState extends State<ProfileGames> {
  List<Map<String, dynamic>>? _games, _recent;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_games == null) _load();
  }

  Future<void> _load() async {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    if (s == null || !s.isMagnup) return;
    _games = const [];
    final r = await app.mreq(widget.accountId, 'game.profile', {'user': widget.user});
    final h = await app.mreq(widget.accountId, 'game.history', {'user': widget.user, 'limit': 3});
    if (!mounted) return;
    setState(() {
      _games = r.ok ? [for (final x in (r.r['games'] as List<dynamic>? ?? const [])) (x as Map).cast<String, dynamic>()] : const [];
      _recent = h.ok ? [for (final x in (h.r['games'] as List<dynamic>? ?? const [])) (x as Map).cast<String, dynamic>()] : const [];
    });
  }

  @override
  Widget build(BuildContext context) {
    final games = _games ?? const [];
    final s = AppScope.of(context).sessions[widget.accountId];
    final kindName = {for (final k in s?.gameKinds ?? const <Map<String, dynamic>>[]) k['key'] as String: k['name'] as String};
    if (games.isEmpty && (_recent ?? const []).isEmpty && widget.isMe) return const SizedBox.shrink();
    return Padding(
      padding: const EdgeInsets.only(top: 16),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Expanded(child: Text(l10n.gamesHeader, style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted))),
          if (!widget.isMe && widget.onInvite != null)
            Expanded(
              child: Align(
                alignment: AlignmentDirectional.centerEnd,
                child: TextButton.icon(
                  style: TextButton.styleFrom(visualDensity: VisualDensity.compact),
                  onPressed: widget.onInvite,
                  icon: const Icon(Icons.sports_esports_outlined, size: 17),
                  label: Text(l10n.gInvite, overflow: TextOverflow.ellipsis),
                ),
              ),
            ),
        ]),
        const SizedBox(height: 4),
        if (games.isEmpty)
          Text(l10n.gNoRated, style: TextStyle(color: MagnupColors.muted, fontSize: 13))
        else
          Wrap(spacing: 8, runSpacing: 8, children: [
            for (final g in games)
              Tooltip(
                message: l10n.gStats(g['played'], g['won'], g['best']),
                child: Container(
                  padding: const EdgeInsetsDirectional.fromSTEB(8, 5, 10, 5),
                  decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border)),
                  child: Row(mainAxisSize: MainAxisSize.min, children: [
                    Icon(gameIcon(g['kind'] as String), size: 16, color: MagnupColors.accent),
                    const SizedBox(width: 6),
                    Text(kindName[g['kind']] ?? g['kind'] as String, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 12.5)),
                    const SizedBox(width: 8),
                    RankBadge(rating: (g['rating'] as num?)?.toInt() ?? 1000, compact: true),
                  ]),
                ),
              ),
          ]),
        for (final g in _recent ?? const <Map<String, dynamic>>[]) GameHistoryRow(accountId: widget.accountId, g: g, me: widget.user, kindName: kindName),
      ]),
    );
  }
}

/// The invitation card under a "🎮 … masası açtım" message.
class GameInviteCard extends StatelessWidget {
  const GameInviteCard({super.key, required this.game});
  final Map<String, dynamic> game;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final acc = app.selectedAccount;
    final s = app.current;
    if (acc == null || s == null) return const SizedBox.shrink();
    final id = (game['id'] as num).toInt();
    final t = s.tables[id];
    final status = t?['status'] as String?;
    final seats = (t?['seats'] as List<dynamic>? ?? const []).cast<String?>();
    final mine = t != null && usersOf(t).contains(s.nick);
    final free = seats.where((x) => x == null).length;
    final kind = game['kind'] as String? ?? t?['kind'] as String? ?? '';
    final (label, sub) = switch (status) {
      'waiting' => (mine ? l10n.gBackToTable : (free > 0 ? l10n.gSit : l10n.gWatch), l10n.gPlayersOf(seats.where((x) => x != null).length, seats.length, free > 0 ? l10n.gWaitingPlayers : l10n.gStartingLower)),
      'playing' => (mine ? l10n.gBackToTable : l10n.gWatch, '${l10n.gPlaying}${(t?['spectators'] as num? ?? 0) > 0 ? ' · ${l10n.gSpectators((t?['spectators'] as num).toInt())}' : ''}'),
      'done' => (l10n.gResult, l10n.okeyGameOverShort),
      _ => (l10n.commonOpen, l10n.gTapTable),
    };
    return Padding(
      padding: const EdgeInsets.only(top: 6),
      child: Container(
        constraints: const BoxConstraints(maxWidth: 380),
        clipBehavior: Clip.antiAlias,
        decoration: BoxDecoration(
          color: MagnupColors.panel2,
          borderRadius: BorderRadius.circular(14),
          border: Border.all(color: MagnupColors.border),
          boxShadow: const [BoxShadow(color: Color(0x33000000), blurRadius: 8, offset: Offset(0, 3))],
        ),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          SizedBox(
            height: 74,
            child: Stack(children: [
              Positioned.fill(child: CustomPaint(painter: gameBackdrop(kind))),
              Positioned.fill(child: Padding(padding: const EdgeInsets.symmetric(vertical: 8), child: gameArt(kind, small: true))),
              if (status != null)
                PositionedDirectional(
                  top: 8,
                  start: 8,
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
                    decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.6), borderRadius: BorderRadius.circular(8)),
                    child: Text(status == 'waiting' ? l10n.gBadgeInvite : (status == 'playing' ? l10n.gBadgeLive : l10n.gBadgeDone), style: const TextStyle(color: Colors.white, fontSize: 11, fontWeight: FontWeight.w800)),
                  ),
                ),
            ]),
          ),
          Padding(
            padding: const EdgeInsetsDirectional.fromSTEB(12, 10, 10, 10),
            child: Row(children: [
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(game['name'] as String? ?? l10n.gameFallback, style: const TextStyle(fontWeight: FontWeight.w800)),
                  Text(sub, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
                ]),
              ),
              FilledButton(
                onPressed: () => status == 'waiting' && !mine && free > 0 || (status == null) ? _joinOrOpen(context, acc, id, status == 'waiting') : openGame(context, acc, id),
                child: Text(label),
              ),
            ]),
          ),
        ]),
      ),
    );
  }

  Future<void> _joinOrOpen(BuildContext context, String acc, int id, bool join) async {
    if (join) return joinTable(context, acc, id);
    // Not known yet: look at it first; a waiting table with room means sit down.
    final (t, _) = await AppScope.of(context).gameCall(acc, 'game.get', {'id': id});
    if (!context.mounted) return;
    final s = AppScope.of(context).current;
    final seats = (t?['seats'] as List<dynamic>? ?? const []).cast<String?>();
    if (t != null && t['status'] == 'waiting' && !usersOf(t).contains(s?.nick) && seats.contains(null)) {
      await joinTable(context, acc, id);
    } else {
      await openGame(context, acc, id);
    }
  }
}

