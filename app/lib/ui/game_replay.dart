// Watching a finished game again (karar 0044): the recording is the spectator's view after
// every change; the board of that game draws each frame. Play / pause, step, scrub, speed.

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/app_state.dart';
import 'game_boards.dart';
import 'game_card_table.dart';
import 'game_chess.dart';
import 'game_kit.dart';
import 'game_dama.dart';
import 'game_okey.dart';
import 'game_okey101.dart';
import 'game_replay_moves.dart';
import 'game_room.dart';
import 'game_screen.dart';
import 'game_tavla.dart';
import 'scope.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

Future<void> openReplay(BuildContext context, String accountId, int resultId) async {
  final app = AppScope.of(context);
  final r = await app.mreq(accountId, 'game.replay', {'id': resultId});
  if (!context.mounted) return;
  if (!r.ok) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.message)));
    return;
  }
  await Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => ReplayScreen(data: r.r)));
}

class ReplayScreen extends StatefulWidget {
  const ReplayScreen({super.key, required this.data});
  final Map<String, dynamic> data;

  @override
  State<ReplayScreen> createState() => _ReplayScreenState();
}

class _ReplayScreenState extends State<ReplayScreen> {
  int _i = 0;
  bool _playing = false;
  double _speed = 1;
  Timer? _timer;

  late final List<Map<String, dynamic>> _frames = (widget.data['frames'] as List<dynamic>? ?? const []).map((x) => (x as Map).cast<String, dynamic>()).toList();
  late final List<ReplayMove> _moves = replayMoves(
    widget.data['kind'] as String? ?? '',
    _frames,
    [for (final p in (widget.data['players'] as List<dynamic>? ?? const [])) '${(p as Map)['name'] ?? ''}'],
  );
  final _focus = FocusNode(debugLabel: 'replay');

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
    final k = e.logicalKey;
    if (k == LogicalKeyboardKey.arrowLeft) {
      _go(_i - 1);
    } else if (k == LogicalKeyboardKey.arrowRight) {
      _go(_i + 1);
    } else if (k == LogicalKeyboardKey.home) {
      _go(0);
    } else if (k == LogicalKeyboardKey.end) {
      _go(_frames.length - 1);
    } else if (k == LogicalKeyboardKey.space && e is KeyDownEvent) {
      _playing ? _pause() : _play();
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  void dispose() {
    _timer?.cancel();
    _focus.dispose();
    super.dispose();
  }

  void _play() {
    _timer?.cancel();
    if (_i >= _frames.length - 1) _i = 0;
    setState(() => _playing = true);
    _schedule();
  }

  void _schedule() {
    final f = _frames;
    if (_i >= f.length - 1) {
      setState(() => _playing = false);
      return;
    }
    // Real time between moves, squeezed into 0.4–2.5 s, divided by the speed.
    final gap = ((asInt(f[_i + 1]['t']) ?? 0) - (asInt(f[_i]['t']) ?? 0)).clamp(400, 2500) / _speed;
    _timer = Timer(Duration(milliseconds: gap.round()), () {
      if (!mounted || !_playing) return;
      setState(() => _i++);
      _schedule();
    });
  }

  void _pause() {
    _timer?.cancel();
    setState(() => _playing = false);
  }

  void _go(int i) {
    _pause();
    setState(() => _i = i.clamp(0, _frames.length - 1));
  }

  @override
  Widget build(BuildContext context) {
    final d = widget.data;
    final frames = _frames;
    final players = (d['players'] as List<dynamic>? ?? const []).map((x) => (x as Map).cast<String, dynamic>()).toList();
    final kind = d['kind'] as String? ?? '';
    final last = _i >= frames.length - 1;
    final frame = frames.isEmpty ? const <String, dynamic>{} : frames[_i];
    final t = <String, dynamic>{
      'id': -1,
      'kind': kind,
      'name': d['name'],
      'status': last ? 'done' : 'playing',
      'seats': players.map((p) => p['name']).toList(),
      'bots': players.map((p) => p['bot'] == true).toList(),
      'you': null,
      'game': frame['view'] ?? const {},
      'replay': true,
    };
    final board = switch (kind) {
      'chess' => ChessBoard(t: t, move: (_) async => null),
      'tavla' => TavlaBoard(t: t, move: (_) async => null),
      'okey' => OkeyBoard(t: t, move: (_) async => null),
      'okey101' => Okey101Board(t: t, move: (_) async => null),
      'dama' => DamaBoard(t: t, move: (_) async => null),
      'xox' => XoxBoard(t: t, move: (_) async => null),
      'rps' => RpsBoard(t: t, move: (_) async => null),
      'dice' => DiceBoard(t: t, move: (_) async => null),
      'quiz' => QuizBoard(t: t, move: (_) async => null),
      'pisti' || 'batak' || 'king' => CardTableBoard(t: t, move: (_) async => null),
      _ => Center(child: Text(l10n.replayUnsupported, style: const TextStyle(color: GameMat.textOnRoom))),
    };
    final size = MediaQuery.sizeOf(context);
    final phone = size.width < 700;
    // A phone on its side: the list goes to the right, the slider and plates step aside.
    final short = size.height < 500 && size.width > size.height;
    final side = size.width >= 1000 || short;
    final result = d['reason'] as String?;
    final list = side
        ? SizedBox(
            width: short ? 250 : 300,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(0, 8, 16, 12),
              child: GlassPanel(
                radius: 16,
                child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                  Padding(
                    padding: const EdgeInsets.fromLTRB(16, 12, 16, 6),
                    child: Text(l10n.gMoves, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w800, fontSize: 15)),
                  ),
                  const Divider(height: 1, color: GameMat.glassBorder),
                  Expanded(child: ReplayMoveList(kind: kind, moves: _moves, frame: _i, onPick: _go, result: result == null || result.isEmpty ? null : result)),
                  if (!short)
                    Padding(
                    padding: const EdgeInsets.fromLTRB(16, 6, 16, 10),
                    child: Text(l10n.replayKeysHelp, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 11.5)),
                  ),
                ]),
              ),
            ),
          )
        : null;
    final mover = asInt(frame['seat']);
    final dur = (asInt(d['ts']) ?? 0) - (asInt(d['started']) ?? 0);
    return Scaffold(
      backgroundColor: GameMat.roomEdge,
      body: Focus(
        focusNode: _focus,
        autofocus: true,
        onKeyEvent: _key,
        child: GameRoom(
        child: SafeArea(
          child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Expanded(
          child: Column(children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(8, 6, 12, 4),
              child: Row(children: [
                IconButton(tooltip: l10n.commonBack, onPressed: () => Navigator.pop(context), icon: const Icon(Icons.arrow_back_rounded, color: GameMat.textOnRoom)),
                gameIconWidget(kind, color: GameMat.gold),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(l10n.replayTitle(d['name']), style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w800, fontSize: 17)),
                    Text(
                      '${_date(asInt(d['ts']) ?? 0)}  ·  ${dur > 0 ? l10n.durMinutesShort((dur / 60000).ceil()) : ''}  ·  ${d['reason'] ?? ''}',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12),
                    ),
                  ]),
                ),
              ]),
            ),
            if (!short)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
              child: Wrap(alignment: WrapAlignment.center, spacing: 10, runSpacing: 8, children: [
                for (final p in players)
                  Container(
                    padding: const EdgeInsets.fromLTRB(6, 4, 12, 4),
                    decoration: BoxDecoration(
                      color: Colors.black.withValues(alpha: 0.3),
                      borderRadius: BorderRadius.circular(22),
                      border: Border.all(color: asInt(p['seat']) == mover ? GameMat.gold.withValues(alpha: 0.7) : GameMat.glassBorder),
                    ),
                    child: Row(mainAxisSize: MainAxisSize.min, children: [
                      p['bot'] == true
                          ? const CircleAvatar(radius: 14, backgroundColor: Color(0xFF2B3544), child: Icon(Icons.smart_toy_outlined, size: 15, color: Color(0xFF9CC3FF)))
                          : NickAvatar(nick: p['name'] as String? ?? '', size: 28),
                      const SizedBox(width: 8),
                      Text(p['name'] as String? ?? '', style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w700)),
                      if (p['won'] == true) const Padding(padding: EdgeInsets.only(left: 6), child: Text('🏆')),
                      if (p['after'] != null) ...[
                        const SizedBox(width: 8),
                        RankBadge(rating: asInt(p['after'])!, compact: true),
                      ],
                    ]),
                  ),
              ]),
            ),
            Expanded(child: Padding(padding: EdgeInsets.all(phone || short ? 6 : 20), child: IgnorePointer(child: board))),
            if (!side) ReplayMoveStrip(kind: kind, moves: _moves, frame: _i, onPick: _go),
            if (!side) const SizedBox(height: 4),
            GlassPanel(
              radius: 18,
              padding: const EdgeInsets.fromLTRB(10, 4, 10, 4),
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                IconButton(tooltip: l10n.replayStart, onPressed: () => _go(0), icon: const Icon(Icons.first_page_rounded, color: GameMat.textOnRoom)),
                IconButton(tooltip: l10n.commonBack, onPressed: () => _go(_i - 1), icon: const Icon(Icons.chevron_left_rounded, color: GameMat.textOnRoom)),
                IconButton.filled(
                  tooltip: _playing ? l10n.replayPause : l10n.replayPlay,
                  style: IconButton.styleFrom(backgroundColor: GameMat.gold, foregroundColor: const Color(0xFF2A1D14)),
                  onPressed: _playing ? _pause : _play,
                  icon: Icon(_playing ? Icons.pause_rounded : Icons.play_arrow_rounded),
                ),
                IconButton(tooltip: l10n.replayForward, onPressed: () => _go(_i + 1), icon: const Icon(Icons.chevron_right_rounded, color: GameMat.textOnRoom)),
                IconButton(tooltip: l10n.replayEnd, onPressed: () => _go(frames.length - 1), icon: const Icon(Icons.last_page_rounded, color: GameMat.textOnRoom)),
                const SizedBox(width: 4),
                PopupMenuButton<double>(
                  tooltip: l10n.replaySpeed,
                  color: const Color(0xFF231A14),
                  initialValue: _speed,
                  onSelected: (v) => setState(() => _speed = v),
                  itemBuilder: (_) => [for (final v in [0.5, 1.0, 2.0, 4.0]) PopupMenuItem(value: v, child: Text('${v}x', style: const TextStyle(color: GameMat.textOnRoom)))],
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 8),
                    child: Text('${_speed}x', style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w700)),
                  ),
                ),
              ]),
            ),
            if (short) const SizedBox(height: 6),
            if (!short)
            ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 760),
              child: Padding(
              padding: const EdgeInsets.fromLTRB(24, 4, 24, 12),
              child: Row(children: [
                Text(_i == 0 ? l10n.replayBeginning : l10n.replayMoveN(_i), style: const TextStyle(color: GameMat.mutedOnRoom, fontFeatures: tabular)),
                Expanded(
                  child: SliderTheme(
                    data: SliderTheme.of(context).copyWith(activeTrackColor: GameMat.gold, thumbColor: GameMat.gold, inactiveTrackColor: Colors.white12),
                    child: Slider(
                      value: _i.toDouble(),
                      min: 0,
                      max: (frames.length - 1).clamp(0, 100000).toDouble(),
                      onChanged: frames.length < 2 ? null : (v) => _go(v.round()),
                    ),
                  ),
                ),
                Text('${frames.length - 1}', style: const TextStyle(color: GameMat.mutedOnRoom, fontFeatures: tabular)),
              ]),
            ),
            ),
          ]),
          ),
          if (list != null) list,
          ]),
        ),
      ),
      ),
    );
  }

  static String _date(int ms) {
    final d = DateTime.fromMillisecondsSinceEpoch(ms);
    final months = [for (var i = 1; i <= 12; i++) l10n.monthShort('$i')];
    return '${d.day} ${months[d.month - 1]} ${d.hour.toString().padLeft(2, '0')}:${d.minute.toString().padLeft(2, '0')}';
  }
}
