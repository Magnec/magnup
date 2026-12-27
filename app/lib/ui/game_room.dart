// The pieces of a game table around the board (karar 0044, docs/OYUN-TASARIM.md §3–6):
// player plates with turn timers and chess clocks, reaction balloons, the reaction bar,
// the table chat, the result curtain with confetti and rating change.

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/guest.dart';
import '../core/models.dart';
import 'game_kit.dart';
import 'scope.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

// ------------------------------------------------------------------ table data helpers

int? asInt(Object? x) => (x as num?)?.toInt();

List<String?> seatsOf(Map<String, dynamic> t) => (t['seats'] as List<dynamic>? ?? const []).cast<String?>();
List<bool> botsOf(Map<String, dynamic> t) => (t['bots'] as List<dynamic>? ?? const []).map((x) => x == true).toList();

/// Milliseconds since the table view arrived here.
int sinceRx(Map<String, dynamic> t) => DateTime.now().millisecondsSinceEpoch - (asInt(t['_rx']) ?? DateTime.now().millisecondsSinceEpoch);

/// A seat's chess clock now (ms), or null when the table has no chess clock.
int? chessLeft(Map<String, dynamic> t, int seat) {
  final c = t['clock'];
  if (c is! Map || c['kind'] != 'chess') return null;
  final left = (c['left'] as List<dynamic>? ?? const []);
  if (seat >= left.length) return null;
  final base = asInt(left[seat]) ?? 0;
  return asInt(c['running']) == seat ? math.max(0, base - sinceRx(t)) : base;
}

/// The turn timer: (ms left, ms per turn, seats it applies to), or null.
(int, int, List<int>)? turnTimer(Map<String, dynamic> t) {
  final c = t['clock'];
  if (c is! Map || c['kind'] != 'move' || t['status'] != 'playing') return null;
  final seats = (c['seats'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt()).toList();
  return (math.max(0, (asInt(c['left']) ?? 0) - sinceRx(t)), asInt(c['per']) ?? 1, seats);
}

String clockText(int ms) {
  if (ms < 10000) {
    final s = ms / 1000;
    return s.toStringAsFixed(1);
  }
  final s = (ms / 1000).ceil();
  final h = s ~/ 3600, m = (s % 3600) ~/ 60, r = s % 60;
  return h > 0 ? '$h:${m.toString().padLeft(2, '0')}:${r.toString().padLeft(2, '0')}' : '$m:${r.toString().padLeft(2, '0')}';
}

const rankColors = {
  'rookie': Color(0xFF9AA3AF),
  'bronze': Color(0xFFC48A5A),
  'silver': Color(0xFFC9D1DA),
  'gold': Color(0xFFF2C14E),
  'platinum': Color(0xFF7FD6D0),
  'diamond': Color(0xFF8AB4FF),
  'master': Color(0xFFE48CFF),
};

/// The rank of a rating (a key of [rankColors]); [rankName] is its shown name.
String rankOf(int rating) => switch (rating) {
      >= 1800 => 'master',
      >= 1600 => 'diamond',
      >= 1450 => 'platinum',
      >= 1300 => 'gold',
      >= 1150 => 'silver',
      >= 1000 => 'bronze',
      _ => 'rookie',
    };

String rankName(int rating) => l10n.gameRank(rankOf(rating));

/// The words of the phrase reactions (a getter: they follow the language).
Map<String, String> get phraseText => {
  'nice': l10n.phraseNice,
  'hurry': l10n.phraseHurry,
  'oops': l10n.phraseOops,
  'wow': l10n.phraseWow,
  'gg': l10n.phraseGg,
  'rematch': l10n.phraseRematch,
  'thanks': l10n.phraseThanks,
  'think': l10n.phraseThink,
};
const emojiReactions = ['😀', '👏', '😂', '😮', '😡', '🤝', '🔥', '😢'];

// ------------------------------------------------------------------ ticking

/// Rebuilds its child about ten times a second while `active` (clocks, timers).
class Ticking extends StatefulWidget {
  const Ticking({super.key, required this.builder, this.active = true, this.every = const Duration(milliseconds: 100)});
  final WidgetBuilder builder;
  final bool active;
  final Duration every;

  @override
  State<Ticking> createState() => _TickingState();
}

class _TickingState extends State<Ticking> {
  Timer? _t;

  void _arm() {
    _t?.cancel();
    if (widget.active) _t = Timer.periodic(widget.every, (_) => mounted ? setState(() {}) : null);
  }

  @override
  void initState() {
    super.initState();
    _arm();
  }

  @override
  void didUpdateWidget(Ticking old) {
    super.didUpdateWidget(old);
    if (old.active != widget.active || old.every != widget.every) _arm();
  }

  @override
  void dispose() {
    _t?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.builder(context);
}

// ------------------------------------------------------------------ rank badge

class RankBadge extends StatelessWidget {
  const RankBadge({super.key, required this.rating, this.compact = false});
  final int rating;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final rank = rankOf(rating);
    final c = rankColors[rank]!;
    return Row(mainAxisSize: MainAxisSize.min, children: [
      Container(
        width: compact ? 9 : 11,
        height: compact ? 9 : 11,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          gradient: RadialGradient(colors: [Color.lerp(c, Colors.white, 0.45)!, c, Color.lerp(c, Colors.black, 0.35)!], stops: const [0, 0.55, 1]),
          boxShadow: [BoxShadow(color: c.withValues(alpha: 0.5), blurRadius: 4)],
        ),
      ),
      const SizedBox(width: 5),
      Text(
        compact ? '$rating' : '${rankName(rating)} · $rating',
        style: TextStyle(color: compact ? GameMat.mutedOnRoom : c.withValues(alpha: 0.95), fontSize: compact ? 11 : 12, fontWeight: FontWeight.w600, fontFeatures: tabular),
      ),
    ]);
  }
}

// ------------------------------------------------------------------ player plate

/// One seat around the table: avatar with the turn ring, name, rank and rating, the
/// chess clock if any, a speaking wave, reaction balloons. `extra` adds game details
/// (tile count, pips, colour).
class PlayerPlate extends StatelessWidget {
  const PlayerPlate({
    super.key,
    required this.session,
    required this.t,
    required this.seat,
    this.compact = false,
    this.vertical = false,
    this.extra,
    this.colorDot,
    this.mine = false,
  });
  final AccountSession session;
  final Map<String, dynamic> t;
  final int seat;
  final bool compact, vertical, mine;
  final Widget? extra;

  /// The player's colour in the game (white / black, X / O…).
  final Color? colorDot;

  @override
  Widget build(BuildContext context) {
    final seats = seatsOf(t);
    final name = seat < seats.length ? seats[seat] : null;
    final bot = seat < botsOf(t).length && botsOf(t)[seat];
    final playing = t['status'] == 'playing';
    final waiting = (t['waiting'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt());
    final turn = asInt(t['turn']);
    final active = playing && (turn == seat || (turn == null && waiting.contains(seat)));
    final elo = (t['elo'] as List<dynamic>? ?? const []);
    final rating = seat < elo.length ? asInt(elo[seat]) : null;
    final voice = AppScope.of(context).voice.participants(session.info.id, t['voice'] as String? ?? '');
    final user = seat < usersOf(t).length ? usersOf(t)[seat]?.toLowerCase() : null;
    final speaking = user != null && voice.any((p) => (p['user'] as String?)?.toLowerCase() == user && p['speaking'] == true && p['muted'] != true);
    final inVoice = user != null && voice.any((p) => (p['user'] as String?)?.toLowerCase() == user);
    final avatar = compact ? 36.0 : 46.0;
    final hasChess = chessLeft(t, seat) != null;

    final avatarStack = SizedBox(
      width: avatar + 10,
      height: avatar + 10,
      child: Stack(alignment: Alignment.center, children: [
        // The turn ring (turn timers) or a plain gold ring.
        Ticking(
          active: active && turnTimer(t) != null,
          builder: (_) {
            final tt = turnTimer(t);
            final frac = (tt != null && tt.$3.contains(seat)) ? tt.$1 / tt.$2 : (active ? 1.0 : 0.0);
            final low = tt != null && tt.$3.contains(seat) && tt.$1 < 10000;
            return CustomPaint(size: Size(avatar + 10, avatar + 10), painter: _RingPainter(frac: frac.clamp(0, 1), color: low ? GameMat.danger : GameMat.gold, on: active));
          },
        ),
        if (speaking) _SpeakingWave(size: avatar + 10),
        Container(
          decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: Colors.black.withValues(alpha: 0.5), width: 2)),
          child: name == null
              ? CircleAvatar(radius: avatar / 2, backgroundColor: Colors.white10, child: const Icon(Icons.event_seat_outlined, color: GameMat.mutedOnRoom, size: 18))
              : bot
                  ? CircleAvatar(radius: avatar / 2, backgroundColor: const Color(0xFF2B3544), child: Icon(Icons.smart_toy_outlined, color: const Color(0xFF9CC3FF), size: avatar * 0.5))
                  : NickAvatar(nick: name, size: avatar),
        ),
        if (colorDot != null)
          Positioned(
            right: 2,
            bottom: 2,
            child: Container(
              width: 14,
              height: 14,
              decoration: BoxDecoration(shape: BoxShape.circle, color: colorDot, border: Border.all(color: Colors.black54, width: 1.5), boxShadow: const [BoxShadow(color: Colors.black45, blurRadius: 3)]),
            ),
          ),
        if (inVoice && !speaking)
          Positioned(
            left: 0,
            bottom: 0,
            child: Container(
              padding: const EdgeInsets.all(2),
              decoration: const BoxDecoration(color: Color(0xFF1B1B1B), shape: BoxShape.circle),
              child: const Icon(Icons.mic_rounded, size: 11, color: GameMat.mutedOnRoom),
            ),
          ),
      ]),
    );

    final texts = Column(
      crossAxisAlignment: vertical ? CrossAxisAlignment.center : CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        LayoutBuilder(builder: (context, box) => Row(mainAxisSize: MainAxisSize.min, children: [
          Flexible(
            child: Text(
              name ?? l10n.gameEmptySeat,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(color: name == null ? GameMat.mutedOnRoom : GameMat.textOnRoom, fontWeight: FontWeight.w700, fontSize: compact ? 13 : 15),
            ),
          ),
          // Beside a clock on a phone the name needs the room (my plate is the lower one).
          if (mine && !(hasChess && compact) && box.maxWidth > 84) ...[
            const SizedBox(width: 6),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
              decoration: BoxDecoration(color: GameMat.gold.withValues(alpha: 0.18), borderRadius: BorderRadius.circular(6)),
              child: Text(l10n.youSubject, style: const TextStyle(color: GameMat.gold, fontSize: 10.5, fontWeight: FontWeight.w700)),
            ),
          ],
        ])),
        const SizedBox(height: 2),
        if (bot)
          Text(l10n.gComputer, style: TextStyle(color: const Color(0xFF9CC3FF).withValues(alpha: 0.9), fontSize: 11.5))
        else if (rating != null)
          // Narrow side plates with a clock (a phone on its side): shrink rather than spill.
          LayoutBuilder(
            builder: (context, box) => box.maxWidth < 52 && hasChess
                ? const SizedBox.shrink()
                : FittedBox(fit: BoxFit.scaleDown, alignment: vertical ? Alignment.center : Alignment.centerLeft, child: RankBadge(rating: rating, compact: compact)),
          ),
        if (extra != null) ...[const SizedBox(height: 3), FittedBox(fit: BoxFit.scaleDown, alignment: vertical ? Alignment.center : Alignment.centerLeft, child: extra!)],
      ],
    );

    final plate = AnimatedContainer(
      duration: GameMotion.turn,
      padding: EdgeInsets.fromLTRB(6, 4, hasChess ? 6 : 14, 4),
      decoration: BoxDecoration(
        color: Colors.black.withValues(alpha: active ? 0.42 : 0.3),
        borderRadius: BorderRadius.circular(avatar),
        border: Border.all(color: active ? GameMat.gold.withValues(alpha: 0.75) : GameMat.glassBorder, width: active ? 1.4 : 1),
        boxShadow: active ? [BoxShadow(color: GameMat.gold.withValues(alpha: 0.22), blurRadius: 18)] : null,
      ),
      child: vertical
          ? Column(mainAxisSize: MainAxisSize.min, children: [avatarStack, const SizedBox(height: 2), texts, if (hasChess) ...[const SizedBox(height: 6), ChessClock(t: t, seat: seat, compact: true)]])
          : Row(mainAxisSize: MainAxisSize.min, children: [
              avatarStack,
              const SizedBox(width: 8),
              Flexible(child: texts),
              if (hasChess) ...[const SizedBox(width: 12), ChessClock(t: t, seat: seat, compact: compact)],
            ]),
    );

    return Stack(clipBehavior: Clip.none, children: [
      plate,
      Positioned(left: 0, right: 0, bottom: (vertical ? 1 : 0.85) * (avatar + 18), child: ReactionBalloons(session: session, tableId: asInt(t['id']) ?? 0, seat: seat, nick: seatsOf(t).elementAtOrNull(seat))),
    ]);
  }
}

class _RingPainter extends CustomPainter {
  _RingPainter({required this.frac, required this.color, required this.on});
  final double frac;
  final Color color;
  final bool on;

  @override
  void paint(Canvas canvas, Size size) {
    if (!on) return;
    final r = Rect.fromLTWH(2, 2, size.width - 4, size.height - 4);
    canvas.drawArc(r, 0, math.pi * 2, false, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 3.5
      ..color = Colors.white.withValues(alpha: 0.08));
    canvas.drawArc(r, -math.pi / 2, math.pi * 2 * frac, false, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 3.5
      ..strokeCap = StrokeCap.round
      ..color = color);
  }

  @override
  bool shouldRepaint(_RingPainter o) => o.frac != frac || o.color != color || o.on != on;
}

class _SpeakingWave extends StatefulWidget {
  const _SpeakingWave({required this.size});
  final double size;

  @override
  State<_SpeakingWave> createState() => _SpeakingWaveState();
}

class _SpeakingWaveState extends State<_SpeakingWave> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 900))..repeat();

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
        animation: _c,
        builder: (_, __) => Container(
          width: widget.size * (0.92 + 0.12 * _c.value),
          height: widget.size * (0.92 + 0.12 * _c.value),
          decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: const Color(0xFF3DDC84).withValues(alpha: 1 - _c.value), width: 3)),
        ),
      );
}

// ------------------------------------------------------------------ chess clock

class ChessClock extends StatelessWidget {
  const ChessClock({super.key, required this.t, required this.seat, this.compact = false});
  final Map<String, dynamic> t;
  final int seat;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final c = t['clock'];
    final running = c is Map && asInt(c['running']) == seat && t['status'] == 'playing';
    return Ticking(
      active: running,
      builder: (_) {
        final ms = chessLeft(t, seat) ?? 0;
        final low = ms < 20000;
        final crit = ms < 10000;
        return AnimatedContainer(
          duration: const Duration(milliseconds: 200),
          padding: EdgeInsets.symmetric(horizontal: compact ? 10 : 14, vertical: compact ? 5 : 7),
          decoration: BoxDecoration(
            color: running ? (crit ? const Color(0xFF5A1416) : const Color(0xFFF3ECE2)) : Colors.black.withValues(alpha: 0.35),
            borderRadius: BorderRadius.circular(10),
            border: Border.all(color: running ? (crit ? GameMat.danger : Colors.white) : GameMat.glassBorder),
            boxShadow: running ? [BoxShadow(color: (crit ? GameMat.danger : Colors.white).withValues(alpha: 0.25), blurRadius: 12)] : null,
          ),
          child: Text(
            clockText(ms),
            style: TextStyle(
              fontSize: compact ? 18 : 22,
              fontWeight: FontWeight.w800,
              fontFeatures: tabular,
              letterSpacing: 0.5,
              color: running ? (crit ? const Color(0xFFFFD7D8) : const Color(0xFF1A1410)) : (low ? const Color(0xFFFFB4B6) : GameMat.textOnRoom.withValues(alpha: 0.85)),
            ),
          ),
        );
      },
    );
  }
}

// ------------------------------------------------------------------ reactions

/// Balloons rising over a plate for the reactions of the last 2.5 s.
class ReactionBalloons extends StatelessWidget {
  const ReactionBalloons({super.key, required this.session, required this.tableId, required this.seat, this.nick});
  final AccountSession session;
  final int tableId, seat;

  /// Who sits there: someone the person blocked shows no reactions (like the table chat).
  final String? nick;

  @override
  Widget build(BuildContext context) {
    final who = nick?.toLowerCase();
    if (who != null && session.blocks.any((b) => b.toLowerCase() == who)) return const SizedBox.shrink();
    final now = DateTime.now().millisecondsSinceEpoch;
    final mine = (session.gameReactions[tableId] ?? const []).where((r) => asInt(r['seat']) == seat && now - (asInt(r['at']) ?? 0) < 2600).toList();
    if (mine.isEmpty) return const SizedBox.shrink();
    final r = mine.last;
    return Center(key: ValueKey('${r['at']}'), child: _Balloon(keyText: r['key'] as String? ?? ''));
  }
}

class _Balloon extends StatefulWidget {
  const _Balloon({required this.keyText});
  final String keyText;

  @override
  State<_Balloon> createState() => _BalloonState();
}

class _BalloonState extends State<_Balloon> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 2500))..forward();

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final phrase = phraseText[widget.keyText];
    return AnimatedBuilder(
      animation: _c,
      builder: (_, child) {
        final v = _c.value;
        final appear = Curves.easeOutBack.transform((v / 0.15).clamp(0, 1));
        final fade = v < 0.8 ? 1.0 : 1 - (v - 0.8) / 0.2;
        return Opacity(
          opacity: fade.clamp(0, 1),
          child: Transform.translate(offset: Offset(0, -18 * v), child: Transform.scale(scale: 0.6 + 0.4 * appear, child: child)),
        );
      },
      child: Container(
        padding: EdgeInsets.symmetric(horizontal: phrase == null ? 8 : 12, vertical: phrase == null ? 2 : 7),
        decoration: BoxDecoration(
          color: const Color(0xFFFFFBF3),
          borderRadius: BorderRadius.circular(18),
          boxShadow: const [BoxShadow(color: Color(0x80000000), blurRadius: 10, offset: Offset(0, 4))],
        ),
        child: Text(phrase ?? widget.keyText, style: TextStyle(fontSize: phrase == null ? 30 : 14, fontWeight: FontWeight.w700, color: const Color(0xFF2A1D14), decoration: TextDecoration.none)),
      ),
    );
  }
}

/// Emoji in a row and the phrases in a menu, for players.
class ReactionBar extends StatelessWidget {
  const ReactionBar({super.key, required this.onReact, this.compact = false});
  final void Function(String key) onReact;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final phrases = PopupMenuButton<String>(
      tooltip: l10n.gamePhrases,
      color: const Color(0xFF231A14),
      position: PopupMenuPosition.over,
      onSelected: onReact,
      itemBuilder: (_) => [
        for (final e in phraseText.entries) PopupMenuItem(value: e.key, child: Text(e.value, style: const TextStyle(color: GameMat.textOnRoom))),
      ],
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
        decoration: BoxDecoration(color: Colors.white.withValues(alpha: 0.08), borderRadius: BorderRadius.circular(20)),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          const Icon(Icons.chat_bubble_outline_rounded, size: 16, color: GameMat.textOnRoom),
          const SizedBox(width: 6),
          Text(l10n.gamePhrase, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w600)),
        ]),
      ),
    );
    if (compact) {
      return Row(mainAxisSize: MainAxisSize.min, children: [
        PopupMenuButton<String>(
          tooltip: l10n.gameReaction,
          color: const Color(0xFF231A14),
          position: PopupMenuPosition.over,
          onSelected: onReact,
          itemBuilder: (_) => [
            PopupMenuItem(
              enabled: false,
              child: Wrap(spacing: 4, children: [
                for (final e in emojiReactions)
                  InkWell(
                    borderRadius: BorderRadius.circular(18),
                    onTap: () {
                      Navigator.pop(context);
                      onReact(e);
                    },
                    child: Padding(padding: const EdgeInsets.all(4), child: Text(e, style: const TextStyle(fontSize: 26))),
                  ),
              ]),
            ),
          ],
          child: Container(
            padding: const EdgeInsets.all(8),
            decoration: BoxDecoration(color: Colors.white.withValues(alpha: 0.08), shape: BoxShape.circle),
            child: const Text('😀', style: TextStyle(fontSize: 20)),
          ),
        ),
        const SizedBox(width: 6),
        phrases,
      ]);
    }
    return Row(mainAxisSize: MainAxisSize.min, children: [
      for (final e in emojiReactions)
        _EmojiButton(emoji: e, onTap: () => onReact(e)),
      const SizedBox(width: 8),
      phrases,
    ]);
  }
}

class _EmojiButton extends StatefulWidget {
  const _EmojiButton({required this.emoji, required this.onTap});
  final String emoji;
  final VoidCallback onTap;

  @override
  State<_EmojiButton> createState() => _EmojiButtonState();
}

class _EmojiButtonState extends State<_EmojiButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) => MouseRegion(
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedScale(
            scale: _hover ? 1.28 : 1,
            duration: const Duration(milliseconds: 120),
            child: Padding(padding: const EdgeInsets.symmetric(horizontal: 3), child: Text(widget.emoji, style: const TextStyle(fontSize: 22))),
          ),
        ),
      );
}

// ------------------------------------------------------------------ chat

class GameChat extends StatefulWidget {
  const GameChat({super.key, required this.session, required this.t, required this.onSend});
  final AccountSession session;
  final Map<String, dynamic> t;
  final Future<String?> Function(String text) onSend;

  @override
  State<GameChat> createState() => _GameChatState();
}

class _GameChatState extends State<GameChat> {
  final _ctrl = TextEditingController();
  final _scroll = ScrollController();

  /// 0: the table's chat (players write, everyone reads); 1: the spectators' chat.
  int? _tab;
  int _seen = 0;
  bool _switching = false;

  @override
  void dispose() {
    _ctrl.dispose();
    _scroll.dispose();
    super.dispose();
  }

  Future<void> _send() async {
    final text = _ctrl.text.trim();
    if (text.isEmpty) return;
    _ctrl.clear();
    final err = await widget.onSend(text);
    if (err != null && mounted) showBoardNotice(context, err);
  }

  Future<void> _showSpectators(bool on) async {
    setState(() => _switching = true);
    final (_, err) = await AppScope.of(context).gameCall(widget.session.info.id, 'game.spectator_chat', {'id': widget.t['id'], 'on': on});
    if (!mounted) return;
    setState(() => _switching = false);
    if (err != null) showBoardNotice(context, err);
  }

  List<Map<String, dynamic>> _lines(String key) {
    final blocked = widget.session.blocks.map((x) => x.toLowerCase()).toSet();
    return [
      for (final x in (widget.t[key] as List<dynamic>? ?? const []))
        if (!blocked.contains(((x as Map)['from'] as String? ?? '').toLowerCase())) x.cast<String, dynamic>()
    ];
  }

  @override
  Widget build(BuildContext context) {
    final player = widget.t['you'] != null;
    final tab = _tab ?? (player ? 0 : 1);
    final sees = widget.t['see_spectators'] == true || !player;
    final table = _lines('chat'), spec = _lines('spectator_chat');
    final lines = tab == 0 ? table : spec;
    if (lines.length != _seen) {
      _seen = lines.length;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (_scroll.hasClients) _scroll.animateTo(_scroll.position.maxScrollExtent, duration: const Duration(milliseconds: 200), curve: Curves.easeOut);
      });
    }
    final me = widget.session.nick?.toLowerCase();
    // Players write to the table, spectators to their own chat.
    final canWrite = tab == 0 ? player : !player;
    Widget empty(String text, {Widget? action}) => Center(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              Icon(Icons.forum_outlined, size: 34, color: GameMat.mutedOnRoom.withValues(alpha: 0.6)),
              const SizedBox(height: 8),
              Text(text, textAlign: TextAlign.center, style: const TextStyle(color: GameMat.mutedOnRoom, height: 1.4)),
              if (action != null) ...[const SizedBox(height: 12), action],
            ]),
          ),
        );
    Widget body;
    if (tab == 1 && player && !sees) {
      body = empty(
        l10n.gameSpecHidden,
        action: OutlinedButton.icon(
          onPressed: _switching ? null : () => _showSpectators(true),
          style: OutlinedButton.styleFrom(foregroundColor: GameMat.gold, side: BorderSide(color: GameMat.gold.withValues(alpha: 0.6))),
          icon: const Icon(Icons.visibility_outlined, size: 18),
          label: Text(l10n.gameSpecShow),
        ),
      );
    } else if (lines.isEmpty) {
      body = empty(tab == 0 ? l10n.gameChatEmptyTable : l10n.gameChatEmptySpec);
    } else {
      body = ListView.builder(
        controller: _scroll,
        padding: const EdgeInsets.fromLTRB(10, 4, 10, 8),
        itemCount: lines.length,
        itemBuilder: (_, i) {
          final l = lines[i];
          final from = l['from'] as String? ?? '';
          final mine = from.toLowerCase() == me;
          final prevSame = i > 0 && lines[i - 1]['from'] == from;
          return Padding(
            padding: EdgeInsets.only(top: prevSame ? 2 : 10),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              SizedBox(width: 28, child: prevSame ? null : NickAvatar(nick: from, size: 26)),
              const SizedBox(width: 8),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  if (!prevSame)
                    Row(children: [
                      Flexible(child: Text(shownNameTagged(from), maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: mine ? GameMat.gold : GameMat.textOnRoom, fontWeight: FontWeight.w700, fontSize: 13))),
                      const Spacer(),
                      Text(_hm(asInt(l['ts']) ?? 0), style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 10.5, fontFeatures: tabular)),
                    ]),
                  Text(l['text'] as String? ?? '', style: const TextStyle(color: GameMat.textOnRoom, fontSize: 13.5, height: 1.35)),
                ]),
              ),
            ]),
          );
        },
      );
    }
    return Column(children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(12, 8, 8, 4),
        child: Row(children: [
          Expanded(child: SingleChildScrollView(scrollDirection: Axis.horizontal, child: Row(children: [
          _Seg(label: l10n.gameTabTable, on: tab == 0, onTap: () => setState(() => _tab = 0)),
          const SizedBox(width: 6),
          _Seg(label: spec.isNotEmpty && sees && tab != 1 ? l10n.gameTabSpecN(spec.length) : l10n.gameTabSpec, on: tab == 1, onTap: () => setState(() => _tab = 1)),
          ]))),
          if (tab == 1 && player && sees)
            TextButton(
              onPressed: _switching ? null : () => _showSpectators(false),
              style: TextButton.styleFrom(foregroundColor: GameMat.mutedOnRoom, visualDensity: VisualDensity.compact),
              child: Text(l10n.inboxHide),
            ),
        ]),
      ),
      Expanded(child: body),
      if (canWrite)
        Padding(
          padding: const EdgeInsets.fromLTRB(10, 4, 10, 10),
          child: Row(children: [
            Expanded(
              child: TextField(
                controller: _ctrl,
                onSubmitted: (_) => _send(),
                maxLength: 300,
                style: const TextStyle(color: GameMat.textOnRoom, fontSize: 14),
                cursorColor: GameMat.gold,
                decoration: InputDecoration(
                  counterText: '',
                  isDense: true,
                  hintText: player ? l10n.gameWriteTable : l10n.gameWriteSpec,
                  hintStyle: const TextStyle(color: GameMat.mutedOnRoom),
                  filled: true,
                  fillColor: Colors.white.withValues(alpha: 0.07),
                  contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 11),
                  border: OutlineInputBorder(borderRadius: BorderRadius.circular(22), borderSide: BorderSide.none),
                ),
              ),
            ),
            const SizedBox(width: 6),
            IconButton.filled(
              tooltip: l10n.commonSend,
              onPressed: _send,
              style: IconButton.styleFrom(backgroundColor: GameMat.gold, foregroundColor: const Color(0xFF2A1D14)),
              icon: const Icon(Icons.send_rounded, size: 18),
            ),
          ]),
        )
      else
        Padding(
          padding: const EdgeInsets.fromLTRB(14, 2, 14, 12),
          child: Text(
            player ? l10n.gameSpecChatOnly : l10n.gameTableChatOnly,
            textAlign: TextAlign.center,
            style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12),
          ),
        ),
    ]);
  }

  static String _hm(int ms) {
    final d = DateTime.fromMillisecondsSinceEpoch(ms);
    return '${d.hour.toString().padLeft(2, '0')}:${d.minute.toString().padLeft(2, '0')}';
  }
}

class _Seg extends StatelessWidget {
  const _Seg({required this.label, required this.on, required this.onTap});
  final String label;
  final bool on;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => InkWell(
        borderRadius: BorderRadius.circular(14),
        onTap: onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 150),
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 5),
          decoration: BoxDecoration(color: on ? Colors.white.withValues(alpha: 0.14) : Colors.transparent, borderRadius: BorderRadius.circular(14)),
          child: Text(label, style: TextStyle(color: on ? GameMat.textOnRoom : GameMat.mutedOnRoom, fontWeight: FontWeight.w600, fontSize: 12.5)),
        ),
      );
}

// ------------------------------------------------------------------ result curtain

/// The end of a game: who won and how, rating change, rematch / new table / leave.
class ResultCurtain extends StatefulWidget {
  const ResultCurtain({super.key, required this.t, required this.onRematch, required this.onNewTable, required this.onLeave, required this.onClose, this.onReplay});
  final Map<String, dynamic> t;
  final VoidCallback onRematch, onNewTable, onLeave, onClose;
  final VoidCallback? onReplay;

  @override
  State<ResultCurtain> createState() => _ResultCurtainState();
}

class _ResultCurtainState extends State<ResultCurtain> with TickerProviderStateMixin {
  late final AnimationController _in = AnimationController(vsync: this, duration: GameMotion.curtain);
  late final AnimationController _count = AnimationController(vsync: this, duration: const Duration(milliseconds: 1200));

  @override
  void initState() {
    super.initState();
    // The last move (a winning line, a mate) shows for a moment before the curtain falls.
    Future.delayed(const Duration(milliseconds: 900), () => mounted ? _in.forward() : null);
    Future.delayed(const Duration(milliseconds: 1250), () => mounted ? _count.forward() : null);
  }

  @override
  void dispose() {
    _in.dispose();
    _count.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = widget.t;
    final o = (t['outcome'] as Map?)?.cast<String, dynamic>() ?? const {};
    final you = asInt(t['you']);
    final winners = (o['winners'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt()).toList();
    final draw = o['draw'] == true;
    // The server's reason is in the connection's language (3.x: Turkish).
    final closed = o['closed'] == true || RegExp(r'^(Masa|Table)').hasMatch(o['reason'] as String? ?? ''); // i18n-ignore
    final won = you != null && winners.contains(you) && !draw;
    final lost = you != null && !won && !draw && !closed;
    final seats = seatsOf(t);
    final ratings = (t['ratings'] as List<dynamic>? ?? const []);
    final myRating = you != null && you < ratings.length ? (ratings[you] as Map?) : null;
    final rematch = (t['rematch'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt()).toList();
    final asked = you != null && rematch.contains(you);
    final others = rematch.where((x) => x != you).toList();
    final title = closed
        ? l10n.gameTableClosed
        : draw
            ? l10n.gameDraw
            : won
                ? l10n.gameYouWon
                : you == null
                    ? l10n.gameWon(winners.map((w) => w < seats.length ? seats[w] : '').join(', '))
                    : l10n.gameYouLost;
    final accent = won ? GameMat.gold : (lost ? const Color(0xFFB7AA98) : const Color(0xFF9CC3FF));
    final scores = (o['scores'] as List<dynamic>? ?? const []);

    final screen = MediaQuery.sizeOf(context);
    final low = screen.height < 480 && screen.width > 560;
    final result = Column(mainAxisSize: MainAxisSize.min, children: [
      Icon(won ? Icons.emoji_events_rounded : (draw ? Icons.handshake_outlined : Icons.flag_outlined), size: 54, color: accent),
      const SizedBox(height: 10),
      Text(title, textAlign: TextAlign.center, style: TextStyle(color: accent, fontSize: 28, fontWeight: FontWeight.w800, letterSpacing: 0.3)),
      const SizedBox(height: 6),
      Text(o['reason'] as String? ?? '', textAlign: TextAlign.center, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 15)),
      if (myRating != null) ...[
        const SizedBox(height: 18),
        AnimatedBuilder(
          animation: _count,
          builder: (_, __) {
            final b = asInt(myRating['before']) ?? 0, a = asInt(myRating['after']) ?? 0;
            final v = (b + (a - b) * Curves.easeOut.transform(_count.value)).round();
            final d = a - b;
            return Row(mainAxisAlignment: MainAxisAlignment.center, children: [
              RankBadge(rating: v),
              const SizedBox(width: 10),
              Text(d >= 0 ? '+$d' : '$d', style: TextStyle(color: d >= 0 ? const Color(0xFF63D58E) : const Color(0xFFFF8A8C), fontWeight: FontWeight.w800, fontSize: 16, fontFeatures: tabular)),
            ]);
          },
        ),
        if (rankOf(asInt(myRating['after']) ?? 0) != rankOf(asInt(myRating['before']) ?? 0))
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Text(
              (asInt(myRating['after']) ?? 0) > (asInt(myRating['before']) ?? 0) ? l10n.gameRankUp(rankName(asInt(myRating['after']) ?? 0)) : l10n.gameRankDown(rankName(asInt(myRating['after']) ?? 0)),
              style: TextStyle(color: rankColors[rankOf(asInt(myRating['after']) ?? 0)], fontWeight: FontWeight.w700),
            ),
          ),
      ],
      if (scores.isNotEmpty && scores.length == seats.length) ...[
        const SizedBox(height: 16),
        for (final i in (List<int>.generate(seats.length, (i) => i)..sort((a, b) => (asInt(scores[b]) ?? 0).compareTo(asInt(scores[a]) ?? 0))))
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Row(children: [
              SizedBox(width: 22, child: Text(winners.contains(i) ? '🏆' : '', style: const TextStyle(fontSize: 14))),
              Expanded(child: Text(seats[i] ?? '', style: TextStyle(color: i == you ? GameMat.gold : GameMat.textOnRoom, fontWeight: FontWeight.w600))),
              Text('${scores[i]}', style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w700, fontFeatures: tabular)),
            ]),
          ),
      ],
    ]);
    final next = Column(mainAxisSize: MainAxisSize.min, children: [
      if (you != null && !closed) ...[
        SizedBox(
          width: double.infinity,
          child: FilledButton.icon(
            onPressed: asked ? null : widget.onRematch,
            style: FilledButton.styleFrom(backgroundColor: GameMat.gold, foregroundColor: const Color(0xFF2A1D14), padding: const EdgeInsets.symmetric(vertical: 14), disabledBackgroundColor: GameMat.gold.withValues(alpha: 0.35)),
            icon: const Icon(Icons.replay_rounded),
            label: Text(asked ? l10n.gameWaitingOpponent : (others.isNotEmpty ? l10n.gameAcceptRematch : l10n.gameRematch), style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 15)),
          ),
        ),
        if (others.isNotEmpty && !asked)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Text(l10n.gameWantsRematch(others.map((x) => x < seats.length ? seats[x] : '').join(', ')), style: const TextStyle(color: GameMat.gold, fontSize: 12.5)),
          ),
        const SizedBox(height: 8),
      ],
      Row(children: [
        if (widget.onReplay != null)
          Expanded(
            child: OutlinedButton.icon(
              onPressed: widget.onReplay,
              style: OutlinedButton.styleFrom(foregroundColor: GameMat.textOnRoom, side: const BorderSide(color: GameMat.glassBorder), padding: const EdgeInsets.symmetric(vertical: 12)),
              icon: const Icon(Icons.slow_motion_video_rounded, size: 18),
              label: Text(l10n.gameWatchReplay),
            ),
          ),
        if (widget.onReplay != null) const SizedBox(width: 8),
        Expanded(
          child: OutlinedButton.icon(
            onPressed: widget.onNewTable,
            style: OutlinedButton.styleFrom(foregroundColor: GameMat.textOnRoom, side: const BorderSide(color: GameMat.glassBorder), padding: const EdgeInsets.symmetric(vertical: 12)),
            icon: const Icon(Icons.add_rounded, size: 18),
            label: Text(l10n.gameNewTable),
          ),
        ),
      ]),
      const SizedBox(height: 4),
      TextButton(onPressed: widget.onLeave, child: Text(l10n.gameLeaveTable, style: const TextStyle(color: GameMat.mutedOnRoom))),
    ]);
    return Stack(children: [
      FadeTransition(opacity: _in, child: GestureDetector(onTap: widget.onClose, child: Container(color: Colors.black.withValues(alpha: 0.55)))),
      if (won) const Positioned.fill(child: IgnorePointer(child: Confetti())),
      Center(
        child: SlideTransition(
          position: Tween(begin: const Offset(0, 0.25), end: Offset.zero).animate(CurvedAnimation(parent: _in, curve: Curves.easeOutCubic)),
          child: FadeTransition(
            opacity: _in,
            child: ConstrainedBox(
              constraints: BoxConstraints(maxWidth: low ? 700 : 420),
              child: Container(
                margin: EdgeInsets.all(low ? 10 : 20),
                padding: low ? const EdgeInsets.all(18) : const EdgeInsets.fromLTRB(26, 26, 26, 20),
                decoration: BoxDecoration(
                  gradient: const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFF2E2118), Color(0xFF1A120D)]),
                  borderRadius: BorderRadius.circular(22),
                  border: Border.all(color: accent.withValues(alpha: 0.45)),
                  boxShadow: [BoxShadow(color: accent.withValues(alpha: 0.18), blurRadius: 40), ...tableShadow],
                ),
                child: low
                    // A phone on its side: the result on the left, what to do next on the right.
                    ? Row(mainAxisSize: MainAxisSize.min, children: [
                        Expanded(child: SingleChildScrollView(child: result)),
                        const SizedBox(width: 20),
                        SizedBox(width: 250, child: SingleChildScrollView(child: next)),
                      ])
                    // The scores scroll when they must; the buttons always show.
                    : Column(mainAxisSize: MainAxisSize.min, children: [
                        Flexible(child: SingleChildScrollView(child: result)),
                        const SizedBox(height: 22),
                        next,
                      ]),
              ),
            ),
          ),
        ),
      ),
    ]);
  }
}

/// Paper confetti falling for a couple of seconds.
class Confetti extends StatefulWidget {
  const Confetti({super.key});

  @override
  State<Confetti> createState() => _ConfettiState();
}

class _ConfettiState extends State<Confetti> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 3200))..forward();
  final _bits = List.generate(140, (i) {
    final r = math.Random(i * 7919);
    return (r.nextDouble(), r.nextDouble() * 0.35, 0.6 + r.nextDouble() * 0.8, r.nextDouble() * 6.28, r.nextInt(6), 5 + r.nextDouble() * 6);
  });

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(animation: _c, builder: (_, __) => CustomPaint(painter: _ConfettiPainter(_c.value, _bits)));
}

class _ConfettiPainter extends CustomPainter {
  _ConfettiPainter(this.v, this.bits);
  final double v;
  final List<(double, double, double, double, int, double)> bits;
  static const colors = [Color(0xFFF2C14E), Color(0xFFE5484D), Color(0xFF3DDC84), Color(0xFF8AB4FF), Color(0xFFE48CFF), Color(0xFFFFFBF3)];

  @override
  void paint(Canvas canvas, Size size) {
    for (final (x, delay, speed, spin, c, s) in bits) {
      final p = ((v - delay) / (1 - delay)).clamp(0.0, 1.0);
      if (p <= 0) continue;
      final y = -20 + (size.height + 40) * p * speed;
      final dx = x * size.width + math.sin(p * 9 + spin) * 22;
      canvas.save();
      canvas.translate(dx, y);
      canvas.rotate(spin + p * 12);
      canvas.drawRect(Rect.fromCenter(center: Offset.zero, width: s, height: s * 0.45 * (0.4 + (math.sin(p * 20 + spin)).abs())), Paint()..color = colors[c].withValues(alpha: (1 - p * 0.6)));
      canvas.restore();
    }
  }

  @override
  bool shouldRepaint(_ConfettiPainter o) => o.v != v;
}
