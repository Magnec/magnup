// A game table (karar 0043, 0044): a full-screen game room. Players sit around the board
// on plates with their turn timer or chess clock; the side panel (a sheet on phones) holds
// the table chat, the move list and the table's details; the bottom bar has reactions
// and the table's voice. The server referees; this screen shows and proposes.

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/guest.dart';
import '../core/models.dart';
import 'game_boards.dart';
import 'game_card_table.dart';
import 'game_cards.dart' show CardFanIcon;
import 'game_chess.dart';
import 'game_dama.dart';
import 'game_external.dart';
import 'game_kit.dart';
import 'game_okey.dart';
import 'game_okey101.dart';
import 'game_replay.dart';
import 'game_room.dart';
import 'game_tavla.dart';
import 'games_ui.dart' show gameArt, gameBackdrop, showCreateTable;
import 'scope.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';
import 'guest_ui.dart';
import 'table_link.dart';

/// Opens the table full screen. Joins as a spectator when not seated.
Future<void> openGame(BuildContext context, String accountId, int id) async {
  final app = AppScope.of(context);
  final s = app.sessions[accountId];
  if (s == null) return;
  final (t, err) = await app.gameCall(accountId, 'game.get', {'id': id});
  if (!context.mounted) return;
  if (t == null) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.gTableClosedWas)));
    return;
  }
  if (t['you'] == null) await app.gameCall(accountId, 'game.watch', {'id': id, 'on': true});
  // Coming to my tournament table says I am ready (karar 0048 §E).
  if (t['you'] != null && t['tourney'] != null && t['status'] == 'waiting') await app.gameCall(accountId, 'game.join', {'id': id});
  if (!context.mounted) return;
  await Navigator.of(context).push(PageRouteBuilder<void>(
    transitionDuration: const Duration(milliseconds: 320),
    reverseTransitionDuration: const Duration(milliseconds: 220),
    pageBuilder: (_, __, ___) => GameScreen(accountId: accountId, id: id),
    transitionsBuilder: (_, a, __, child) => FadeTransition(
      opacity: CurvedAnimation(parent: a, curve: Curves.easeOut),
      child: ScaleTransition(scale: Tween(begin: 0.98, end: 1.0).animate(CurvedAnimation(parent: a, curve: Curves.easeOutCubic)), child: child),
    ),
  ));
  final now = s.tables[id];
  if (now != null && now['you'] == null) await app.gameCall(accountId, 'game.watch', {'id': id, 'on': false});
}

String gameName(Map<String, dynamic> t) => t['name'] as String? ?? t['kind'] as String? ?? l10n.gameFallback;

IconData gameIcon(String kind) => switch (kind) {
      'tavla' => Icons.casino_outlined,
      'chess' => Icons.castle_outlined,
      'okey' => Icons.view_module_outlined,
      'okey101' => Icons.view_comfy_alt_outlined,
      'dama' => Icons.blur_circular_rounded,
      'xox' => Icons.grid_on_rounded,
      'rps' => Icons.back_hand_outlined,
      'dice' => Icons.casino,
      'quiz' => Icons.quiz_outlined,
      'pisti' => Icons.style_outlined,
      'batak' => Icons.style_rounded,
      'king' => Icons.workspace_premium_outlined,
      _ => Icons.extension_outlined,
    };

/// The game's mark: the drawn card fan for the card games (karar 0048), else its icon.
Widget gameIconWidget(String kind, {double size = 24, Color? color}) =>
    cardKinds.contains(kind) ? CardFanIcon(size: size * 1.1, kind: kind) : Icon(gameIcon(kind), size: size, color: color);

/// Short rules for the table's menu.
Map<String, String> get gameRules => {
  'tavla': l10n.rulesTavla,
  'chess': l10n.rulesChess,
  'okey': l10n.rulesOkey,
  'okey101': l10n.rulesOkey101,
  'dama': l10n.rulesDama,
  'xox': l10n.rulesXox,
  'rps': l10n.rulesRps,
  'dice': l10n.rulesDice,
  'quiz': l10n.rulesQuiz,
  'pisti': l10n.rulesPisti,
  'batak': l10n.rulesBatak,
  'king': l10n.rulesKing,
};

/// The card games share one board (karar 0048).
const cardKinds = {'pisti', 'batak', 'king'};

class GameScreen extends StatefulWidget {
  const GameScreen({super.key, required this.accountId, required this.id});
  final String accountId;
  final int id;

  @override
  State<GameScreen> createState() => _GameScreenState();
}

class _GameScreenState extends State<GameScreen> {
  String? _status;
  bool _wasMyTurn = false;
  int _chatSeen = -1, _reactSeen = -1, _chatUnread = 0, _lastTick = -1;

  /// The table's voice room as the bottom bar uses it (`voice` of the table).
  String? _voiceRoom;
  bool _curtainHidden = false;
  String? _curtainKey;
  bool _panelOpen = true;
  int _panelTab = 0;
  Timer? _tick;

  @override
  void initState() {
    super.initState();
    // Clock ticks in the last seconds, and the reaction balloons expiring.
    _tick = Timer.periodic(const Duration(milliseconds: 250), (_) => _onTick());
  }

  /// Kept for dispose, where the context may no longer look things up.
  AppState? _app;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // This table is on screen: no alerts for it (karar 0046).
    final app = AppScope.of(context);
    _app = app;
    if (app.openTable != (widget.accountId, widget.id)) {
      app.openTable = (widget.accountId, widget.id);
      if (app.gameAlert?.id == widget.id) WidgetsBinding.instance.addPostFrameCallback((_) => app.dismissGameAlert());
    }
  }

  @override
  void dispose() {
    _tick?.cancel();
    // Leave the table's own voice room with the table.
    final app = _app;
    if (app == null) return super.dispose();
    if (app.openTable == (widget.accountId, widget.id)) app.openTable = null;
    // The room the bottom bar joined (the server may name it), or the default one.
    final rooms = {'game:${widget.id}', if (_voiceRoom != null) _voiceRoom!};
    if (app.voice.active && rooms.contains(app.voice.room) && (app.voice.accountId == null || app.voice.accountId == widget.accountId)) {
      unawaited(app.voice.leave());
    }
    super.dispose();
  }

  AccountSession? get _s => AppScope.of(context).sessions[widget.accountId];
  Map<String, dynamic>? get _t => _s?.tables[widget.id];

  void _onTick() {
    if (!mounted) return;
    final t = _t;
    if (t == null) return;
    final you = asInt(t['you']);
    if (you != null && t['status'] == 'playing') {
      final left = chessLeft(t, you) ?? (turnTimer(t)?.$3.contains(you) == true ? turnTimer(t)!.$1 : null);
      final mine = asInt((t['clock'] as Map?)?['running']) == you || turnTimer(t)?.$3.contains(you) == true;
      if (left != null && mine && left < 10000 && left > 0) {
        final sec = left ~/ 1000;
        if (sec != _lastTick) {
          _lastTick = sec;
          GameSounds.instance.play('tick', volume: 55);
        }
      }
    }
    final rs = _s?.gameReactions[widget.id];
    if (rs != null && rs.isNotEmpty) setState(() {});
  }

  /// Sounds and counters from what changed since the last build.
  void _diff(AccountSession s, Map<String, dynamic> t) {
    final you = asInt(t['you']);
    final status = t['status'] as String?;
    final turn = asInt(t['turn']);
    final waiting = (t['waiting'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt());
    final myTurn = status == 'playing' && you != null && (turn == you || (turn == null && waiting.contains(you)));
    if (_status != null) {
      if (status == 'playing' && _status != 'playing') GameSounds.instance.play('start');
      if (status == 'done' && _status == 'playing' && you != null) {
        final o = t['outcome'] as Map?;
        final won = (o?['winners'] as List?)?.contains(you) == true && o?['draw'] != true;
        GameSounds.instance.play(won ? 'win' : 'lose');
      }
      if (myTurn && !_wasMyTurn && t['kind'] != 'quiz' && t['kind'] != 'rps') GameSounds.instance.play('turn', volume: 60);
    }
    if (status != 'done') {
      _curtainHidden = false;
    }
    _status = status;
    _wasMyTurn = myTurn;
    final chat = (t['chat'] as List<dynamic>? ?? const []);
    if (_chatSeen >= 0 && chat.length > _chatSeen) {
      final last = (chat.last as Map)['from'] as String?;
      if (last?.toLowerCase() != s.nick?.toLowerCase()) {
        GameSounds.instance.play('chat', volume: 50);
        if (!(_panelOpen && _panelTab == 0)) _chatUnread += chat.length - _chatSeen;
      }
    }
    _chatSeen = chat.length;
    final rs = s.gameReactions[widget.id]?.length ?? 0;
    if (_reactSeen >= 0 && rs > _reactSeen) GameSounds.instance.play('react', volume: 55);
    _reactSeen = rs;
  }

  Future<String?> _call(String m, [Map<String, dynamic> extra = const {}]) async {
    final (_, err) = await AppScope.of(context).gameCall(widget.accountId, m, {'id': widget.id, ...extra});
    if (err != null && mounted) showBoardNotice(context, err);
    return err;
  }

  Future<String?> _move(Map<String, dynamic> mv) async {
    final (_, err) = await AppScope.of(context).gameCall(widget.accountId, 'game.move', {'id': widget.id, 'move': mv});
    return err;
  }

  Future<String?> _say(String text) async {
    final r = await AppScope.of(context).mreq(widget.accountId, 'game.chat', {'id': widget.id, 'text': text});
    return r.ok ? null : r.message;
  }

  Future<void> _react(String key) async {
    final r = await AppScope.of(context).mreq(widget.accountId, 'game.react', {'id': widget.id, 'key': key});
    if (!r.ok && mounted) showBoardNotice(context, r.message);
  }

  Future<bool> _confirm(String title, String body, String yes, {bool danger = false}) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: const Color(0xFF241A14),
        title: Text(title, style: const TextStyle(color: GameMat.textOnRoom)),
        scrollable: true,
        content: Text(body, style: const TextStyle(color: GameMat.mutedOnRoom, height: 1.4)),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(
            onPressed: () => Navigator.pop(ctx, true),
            style: FilledButton.styleFrom(backgroundColor: danger ? GameMat.danger : GameMat.gold, foregroundColor: danger ? Colors.white : const Color(0xFF2A1D14)),
            child: Text(yes),
          ),
        ],
      ),
    );
    return ok == true;
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    final t = s?.tables[widget.id];
    if (s == null || t == null) {
      return Scaffold(
        backgroundColor: GameMat.roomEdge,
        appBar: AppBar(backgroundColor: Colors.transparent, foregroundColor: GameMat.textOnRoom),
        body: Center(child: Text(l10n.gameTableClosed, style: const TextStyle(color: GameMat.textOnRoom))),
      );
    }
    _voiceRoom = t['voice'] as String? ?? 'game:${widget.id}';
    _diff(s, t);
    final size = MediaQuery.sizeOf(context);
    final phone = size.width < 700;
    final wide = size.width >= 1100;
    // A phone on its side: the bottom bar's buttons move into the top bar, so the table
    // gets the height of one more row (karar 0052 §B3).
    final short = size.height < 500 && size.width > size.height;
    final status = t['status'] as String? ?? 'waiting';
    final you = asInt(t['you']);
    final done = status == 'done';
    final curtainKey = '${t['id']}-${t['outcome']}-${(t['rematch'] as List?)?.length}';
    if (curtainKey != _curtainKey && done) {
      _curtainKey = curtainKey;
    }

    final table = _TableArea(
      session: s,
      t: t,
      phone: phone,
      move: _move,
      call: _call,
      board: _board(s, t),
    );

    final panel = _SidePanel(
      session: s,
      t: t,
      tab: _panelTab,
      onTab: (i) => setState(() {
        _panelTab = i;
        if (i == 0) _chatUnread = 0;
      }),
      onSend: _say,
      onClose: wide ? () => setState(() => _panelOpen = false) : () => Navigator.of(context).maybePop(),
    );

    final bottom = _BottomBar(
      session: s,
      t: t,
      phone: phone || short,
      inline: short,
      onReact: _react,
      onChat: wide ? () => setState(() => _panelOpen = true) : () => _openSheet(context, s, t),
      chatUnread: _chatUnread,
    );

    // The table is a picture: its labels grow with the text size only as far as the board
    // keeps its room (chat, rules and dialogs follow the full size).
    final outer = MediaQuery.of(context);
    return Scaffold(
      backgroundColor: GameMat.roomEdge,
      // The keyboard (table chat) covers the table instead of squeezing it.
      resizeToAvoidBottomInset: false,
      body: GameRoom(
        child: MediaQuery.withClampedTextScaling(
          maxScaleFactor: short ? 1.1 : (phone ? 1.2 : 1.3),
          child: SafeArea(
          child: Stack(children: [
            Column(children: [
              _TopBar(
                session: s,
                t: t,
                phone: phone || short,
                middle: short ? bottom : null,
                panelOpen: _panelOpen && wide,
                onPanel: wide
                    ? () => setState(() => _panelOpen = !_panelOpen)
                    : () => _openSheet(context, s, t),
                chatUnread: _chatUnread,
                onMenu: (k) => _menu(k, s, t),
              ),
              Expanded(
                child: Row(children: [
                  Expanded(child: table),
                  if (wide && _panelOpen)
                    Padding(
                      padding: EdgeInsets.fromLTRB(0, 4, 12, 12 + math.max(0, outer.viewInsets.bottom - 64)),
                      child: SizedBox(width: 340, child: MediaQuery(data: outer, child: GlassPanel(child: panel))),
                    ),
                ]),
              ),
              if (!short) bottom,
            ]),
            if (done && !_curtainHidden && t['outcome'] != null)
              // Over the table only, so the chat beside it stays readable.
              Positioned(
                left: 0,
                top: 0,
                bottom: 0,
                right: wide && _panelOpen ? 352 : 0,
                child: ResultCurtain(
                  key: ValueKey(curtainKey),
                  t: t,
                  onRematch: () => _call('game.rematch'),
                  onNewTable: () async {
                    final kind = t['kind'] as String?;
                    Navigator.of(context).pop();
                    await showCreateTable(context, widget.accountId, kind: kind);
                  },
                  onLeave: () => Navigator.of(context).pop(),
                  onClose: () => setState(() => _curtainHidden = true),
                  onReplay: you == null ? null : () => _openReplay(s),
                ),
              ),
          ]),
          ),
        ),
      ),
    );
  }

  Future<void> _openReplay(AccountSession s) async {
    // The game just recorded is the newest in my history.
    final r = await AppScope.of(context).mreq(widget.accountId, 'game.history', {'limit': 1});
    if (!mounted || !r.ok) return;
    final g = (r.r['games'] as List<dynamic>? ?? const []).firstOrNull as Map?;
    if (g == null) return;
    await openReplay(context, widget.accountId, (g['id'] as num).toInt());
  }

  void _openSheet(BuildContext context, AccountSession s, Map<String, dynamic> t) {
    setState(() => _chatUnread = 0);
    showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      backgroundColor: const Color(0xF21A130E),
      shape: const RoundedRectangleBorder(borderRadius: BorderRadius.vertical(top: Radius.circular(20))),
      builder: (ctx) => SizedBox(
        // The keyboard lifts the sheet instead of eating it.
        height: math.min(MediaQuery.sizeOf(ctx).height * 0.72 + MediaQuery.viewInsetsOf(ctx).bottom, MediaQuery.sizeOf(ctx).height - 40),
        child: Padding(
          padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(ctx).bottom),
          child: AnimatedBuilder(
            animation: AppScope.of(context),
            builder: (ctx, _) {
              final tt = AppScope.of(context).sessions[widget.accountId]?.tables[widget.id] ?? t;
              return StatefulBuilder(
                builder: (ctx, set) => _SidePanel(
                  session: s,
                  t: tt,
                  tab: _panelTab,
                  onTab: (i) {
                    set(() => _panelTab = i);
                    setState(() {});
                  },
                  onSend: _say,
                  onClose: () => Navigator.pop(ctx),
                ),
              );
            },
          ),
        ),
      ),
    );
  }

  Future<void> _menu(String key, AccountSession s, Map<String, dynamic> t) async {
    final app = AppScope.of(context);
    switch (key) {
      case 'rules':
        await showDialog<void>(
          context: context,
          builder: (ctx) => AlertDialog(
            backgroundColor: const Color(0xFF241A14),
            title: Row(children: [
              gameIconWidget(t['kind'] as String? ?? '', color: GameMat.gold),
              const SizedBox(width: 10),
              Text(l10n.gRulesTitle(gameName(t)), style: const TextStyle(color: GameMat.textOnRoom)),
            ]),
            scrollable: true,
            content: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 460),
              child: Text(gameRules[t['kind']] ?? l10n.gRulesOnPage, style: const TextStyle(color: GameMat.mutedOnRoom, height: 1.5, fontSize: 14.5)),
            ),
            actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonOk))],
          ),
        );
      case 'sound':
        app.setGameMuted(!GameSounds.muted);
        setState(() {});
      case 'draw':
        final err = await _move({'draw': 'offer'});
        if (mounted) showBoardNotice(context, err ?? l10n.gDrawOffered);
      case 'resign':
        if (await _confirm(l10n.gResignQ, l10n.gResignBody(t['ratings'] != null ? ' ${l10n.gResignRating}' : ''), l10n.gResign, danger: true)) {
          await _call('game.leave');
        }
      case 'stand':
        await _call('game.leave');
      case 'close':
        if (await _confirm(l10n.gCloseTableQ, l10n.gCloseTableBody, l10n.commonClose, danger: true)) {
          await _call('game.close');
          if (mounted) Navigator.of(context).maybePop();
        }
      case 'kick':
        final seats = seatsOf(t), users = usersOf(t);
        final bots = botsOf(t);
        final pick = await showDialog<String>(
          context: context,
          builder: (ctx) => SimpleDialog(
            backgroundColor: const Color(0xFF241A14),
            title: Text(l10n.gWhoToKick, style: const TextStyle(color: GameMat.textOnRoom)),
            children: [
              for (var i = 0; i < seats.length; i++)
                if (seats[i] != null && !(i < bots.length && bots[i]) && users[i]!.toLowerCase() != s.nick?.toLowerCase())
                  SimpleDialogOption(onPressed: () => Navigator.pop(ctx, users[i]), child: Text(seats[i]!, style: const TextStyle(color: GameMat.textOnRoom))),
            ],
          ),
        );
        if (pick != null) await _call('game.kick', {'user': pick});
      case 'link':
        await showTableLink(context, s, widget.id);
      case 'guest':
        // The host opens the waiting table to guests, then sends the link.
        if (t['guests'] != true) {
          final r = await app.mreq(widget.accountId, 'guest.table', {'id': widget.id, 'on': true});
          if (!mounted) return;
          if (!r.ok) {
            showBoardNotice(context, r.message);
            return;
          }
        }
        await showCallGuest(context, s, table: widget.id);
    }
  }

  /// One key per game, so the board keeps its state (an okey rack's arrangement, staged
  /// tavla steps, a WebView) when the layout around it changes, e.g. the phone turns.
  final Map<String, GlobalKey> _boardKeys = {};

  Widget _board(AccountSession s, Map<String, dynamic> t) {
    final status = t['status'];
    if (status == 'waiting') return _WaitingRoom(session: s, t: t, call: _call);
    return KeyedSubtree(key: _boardKeys.putIfAbsent('${t['kind']}', GlobalKey.new), child: _boardOf(t));
  }

  Widget _boardOf(Map<String, dynamic> t) {
    return switch (t['kind']) {
      'xox' => XoxBoard(t: t, move: _move),
      'rps' => RpsBoard(t: t, move: _move),
      'dice' => DiceBoard(t: t, move: _move),
      'quiz' => QuizBoard(t: t, move: _move),
      'chess' => ChessBoard(t: t, move: _move),
      'tavla' => TavlaBoard(t: t, move: _move),
      'okey' => OkeyBoard(t: t, move: _move),
      'okey101' => Okey101Board(t: t, move: _move),
      'dama' => DamaBoard(t: t, move: _move),
      'pisti' || 'batak' || 'king' => CardTableBoard(t: t, move: _move),
      // The result curtain lies over the table at the end; on Linux the page is a native
      // view above Flutter, so it steps aside while the curtain shows.
      _ => t['external'] != null ? ExternalGame(accountId: widget.accountId, t: t, covered: t['status'] == 'done' && !_curtainHidden && t['outcome'] != null) : Center(child: Text(l10n.gUnknownGame, style: const TextStyle(color: GameMat.textOnRoom))),
    };
  }
}

// ------------------------------------------------------------------ top bar

class _TopBar extends StatelessWidget {
  const _TopBar({required this.session, required this.t, required this.phone, required this.panelOpen, required this.onPanel, required this.onMenu, required this.chatUnread, this.middle});
  final AccountSession session;
  final Map<String, dynamic> t;
  final bool phone, panelOpen;

  /// The bottom bar's buttons, on a phone on its side.
  final Widget? middle;
  final VoidCallback onPanel;
  final void Function(String) onMenu;
  final int chatUnread;

  @override
  Widget build(BuildContext context) {
    final place = t['place'] as String? ?? '';
    final placeText = place.isEmpty ? l10n.gLobby : (place.startsWith('@') ? l10n.gPrivateTable : place);
    final time = t['time'] as String?;
    final watchers = asInt(t['watchers']) ?? asInt(t['spectators']) ?? 0;
    final you = asInt(t['you']);
    final status = t['status'];
    final host = you == 0 && status == 'waiting';
    final moderator = session.can(P.manageGames);
    return Padding(
      padding: EdgeInsets.fromLTRB(phone ? 4 : 10, middle != null ? 2 : 6, phone ? 4 : 10, middle != null ? 2 : 4),
      child: Row(children: [
        IconButton(
          tooltip: l10n.gameLeaveTable,
          onPressed: () => Navigator.of(context).maybePop(),
          icon: const Icon(Icons.arrow_back_rounded, color: GameMat.textOnRoom),
        ),
        Container(
          width: 34,
          height: 34,
          decoration: BoxDecoration(color: GameMat.gold.withValues(alpha: 0.14), borderRadius: BorderRadius.circular(10)),
          child: Center(child: gameIconWidget(t['kind'] as String? ?? '', color: GameMat.gold, size: 20)),
        ),
        const SizedBox(width: 10),
        // Takes the rest of the bar, so the buttons stand at its end.
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
            Text(gameName(t), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w800, fontSize: 17)),
            Text(
              [placeText, if (time != null) time, if (watchers > 0) l10n.gWatchers(watchers)].join('  ·  '),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 12),
            ),
          ]),
        ),
        if (middle != null)
          Expanded(flex: 2, child: Align(alignment: Alignment.centerRight, child: FittedBox(fit: BoxFit.scaleDown, child: middle))),
        if (!phone)
          _BarButton(
            icon: panelOpen ? Icons.view_sidebar_rounded : Icons.view_sidebar_outlined,
            label: l10n.tabChat,
            badge: chatUnread,
            onTap: onPanel,
          ),
        if (!phone && canShareTable(session, t)) _BarButton(icon: Icons.link_rounded, label: l10n.tableLinkShare, onTap: () => onMenu('link')),
        PopupMenuButton<String>(
          tooltip: l10n.gTableMenu,
          color: const Color(0xFF231A14),
          icon: const Icon(Icons.more_vert_rounded, color: GameMat.textOnRoom),
          onSelected: onMenu,
          itemBuilder: (_) => [
            if (canShareTable(session, t)) _item('link', Icons.link_rounded, l10n.tableLinkTitle),
            _item('rules', Icons.menu_book_outlined, l10n.pageRules),
            _item('sound', GameSounds.muted ? Icons.volume_up_outlined : Icons.volume_off_outlined, GameSounds.muted ? l10n.gSoundsOn : l10n.gSoundsOff),
            if ((t['kind'] == 'chess' || t['kind'] == 'dama') && status == 'playing' && you != null) _item('draw', Icons.handshake_outlined, l10n.gOfferDraw),
            if (status == 'playing' && you != null) _item('resign', Icons.flag_outlined, l10n.gResign, danger: true),
            if (status == 'waiting' && you != null && !host && t['tourney'] == null) _item('stand', Icons.event_seat_outlined, l10n.gStandUp),
            if ((host && t['tourney'] == null) || moderator) _item('close', Icons.close_rounded, l10n.gCloseTable, danger: true),
            if (host && status == 'waiting' && t['tourney'] == null && t['external'] == null && session.guest == null && session.mayCallGuests) _item('guest', Icons.person_add_alt_outlined, l10n.guestCall),
            if (moderator || (host && t['tourney'] == null)) _item('kick', Icons.person_remove_outlined, l10n.gKickPlayer, danger: true),
          ],
        ),
      ]),
    );
  }

  PopupMenuItem<String> _item(String v, IconData i, String text, {bool danger = false}) => PopupMenuItem(
        value: v,
        child: Row(children: [
          Icon(i, size: 18, color: danger ? const Color(0xFFFF8A8C) : GameMat.textOnRoom),
          const SizedBox(width: 12),
          Flexible(child: Text(text, style: TextStyle(color: danger ? const Color(0xFFFF8A8C) : GameMat.textOnRoom))),
        ]),
      );
}

class _BarButton extends StatelessWidget {
  const _BarButton({required this.icon, required this.label, required this.onTap, this.badge = 0});
  final IconData icon;
  final String label;
  final VoidCallback onTap;
  final int badge;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(horizontal: 4),
        child: Material(
          color: Colors.white.withValues(alpha: 0.07),
          borderRadius: BorderRadius.circular(20),
          child: InkWell(
            borderRadius: BorderRadius.circular(20),
            onTap: onTap,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                Icon(icon, size: 18, color: GameMat.textOnRoom),
                const SizedBox(width: 6),
                Text(label, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w600)),
                if (badge > 0) ...[
                  const SizedBox(width: 6),
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                    decoration: BoxDecoration(color: GameMat.danger, borderRadius: BorderRadius.circular(10)),
                    child: Text('$badge', style: const TextStyle(color: Colors.white, fontSize: 11, fontWeight: FontWeight.w800)),
                  ),
                ],
              ]),
            ),
          ),
        ),
      );
}

// ------------------------------------------------------------------ table area

/// The board with the plates around it: two-player games one above, one below; okey's
/// four seats around; more people in a row above.
class _TableArea extends StatelessWidget {
  const _TableArea({required this.session, required this.t, required this.phone, required this.move, required this.call, required this.board});
  final AccountSession session;
  final Map<String, dynamic> t;
  final bool phone;
  final MoveFn move;
  final Future<String?> Function(String m, [Map<String, dynamic> extra]) call;
  final Widget board;

  @override
  Widget build(BuildContext context) {
    final seats = seatsOf(t);
    final n = seats.length;
    final you = asInt(t['you']);
    final me = you ?? 0;
    final kind = t['kind'] as String? ?? '';
    final waiting = t['status'] == 'waiting';
    final compact = phone;

    Widget plate(int seat, {bool vertical = false}) => PlayerPlate(
          session: session,
          t: t,
          seat: seat,
          compact: compact,
          vertical: vertical,
          mine: seat == you,
          colorDot: _colorDot(kind, seat),
          extra: _extra(kind, seat),
        );

    final turnPill = _TurnPill(t: t);
    // My plate with the turn pill beside it (never over the board's edge).
    Widget minePlate() => LayoutBuilder(builder: (context, box) {
          final pill = math.min(150.0, box.maxWidth * 0.36);
          return Row(mainAxisSize: MainAxisSize.min, children: [
            if (!phone) SizedBox(width: pill + 12),
            Flexible(child: plate(me)),
            const SizedBox(width: 12),
            SizedBox(width: pill, child: Align(alignment: Alignment.centerLeft, child: FittedBox(fit: BoxFit.scaleDown, child: turnPill))),
          ]);
        });

    if (waiting) {
      return Padding(padding: const EdgeInsets.all(12), child: board);
    }

    // A phone on its side (karar 0047): the plates stand in a column on the left so the
    // board keeps the whole height.
    final short = MediaQuery.sizeOf(context).height < 500 && MediaQuery.sizeOf(context).width > MediaQuery.sizeOf(context).height && kind != 'quiz';
    if (short) {
      final others = [for (var k = 1; k < n; k++) (me + k) % n];
      // Okey and the card games: left, across, right, in the order they sit.
      final order = (kind == 'okey' || kind == 'okey101' || cardKinds.contains(kind)) && n == 4 ? [(me + 3) % n, (me + 2) % n, (me + 1) % n] : others;
      return Padding(
        padding: const EdgeInsets.fromLTRB(8, 2, 8, 4),
        child: Row(children: [
          SizedBox(
            width: 156,
            child: SingleChildScrollView(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                // Scaled down a little so four plates and the turn pill fit in the height.
                for (final o in [...order, me])
                  Padding(
                    padding: const EdgeInsets.only(bottom: 5),
                    child: SizedBox(
                      height: n > 2 ? 48 : 60,
                      child: FittedBox(alignment: Alignment.centerLeft, fit: BoxFit.scaleDown, child: SizedBox(width: kind == 'chess' ? 240 : 200, child: plate(o))),
                    ),
                  ),
                turnPill,
              ]),
            ),
          ),
          const SizedBox(width: 8),
          Expanded(child: board),
        ]),
      );
    }

    if (n == 2) {
      final other = 1 - me;
      return Padding(
        padding: EdgeInsets.symmetric(horizontal: phone ? 8 : 20, vertical: 6),
        child: Column(children: [
          Align(alignment: phone ? Alignment.centerLeft : Alignment.center, child: plate(other)),
          const SizedBox(height: 8),
          Expanded(child: board),
          const SizedBox(height: 8),
          Align(alignment: phone ? Alignment.centerLeft : Alignment.center, child: minePlate()),
        ]),
      );
    }

    if ((kind == 'okey' || kind == 'okey101' || cardKinds.contains(kind)) && n == 4) {
      final left = (me + n - 1) % n, top = (me + 2) % n, right = (me + 1) % n;
      if (phone) {
        return Padding(
          padding: const EdgeInsets.fromLTRB(6, 4, 6, 6),
          child: Column(children: [
            Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [
              Flexible(child: plate(left, vertical: true)),
              Flexible(child: plate(top, vertical: true)),
              Flexible(child: plate(right, vertical: true)),
            ]),
            const SizedBox(height: 6),
            Expanded(child: board),
            const SizedBox(height: 6),
            minePlate(),
          ]),
        );
      }
      return Padding(
        padding: const EdgeInsets.fromLTRB(12, 4, 12, 8),
        child: Column(children: [
          plate(top),
          const SizedBox(height: 8),
          Expanded(
            child: Row(children: [
              ConstrainedBox(constraints: const BoxConstraints(maxWidth: 170), child: plate(left, vertical: true)),
              const SizedBox(width: 10),
              Expanded(child: board),
              const SizedBox(width: 10),
              ConstrainedBox(constraints: const BoxConstraints(maxWidth: 170), child: plate(right, vertical: true)),
            ]),
          ),
          const SizedBox(height: 8),
          minePlate(),
        ]),
      );
    }

    // Quiz, dice, external games with many seats: everyone in a row above.
    return Padding(
      padding: EdgeInsets.symmetric(horizontal: phone ? 8 : 20, vertical: 6),
      child: Column(children: [
        // The quiz ranks everyone on its own score board.
        if (kind != 'quiz') ...[
          Wrap(alignment: WrapAlignment.center, spacing: 8, runSpacing: 8, children: [for (var i = 0; i < n; i++) plate(i)]),
          const SizedBox(height: 10),
        ],
        Expanded(child: board),
        const SizedBox(height: 4),
        // Everyone answers the quiz at once: the card itself says what to do.
        if (kind != 'quiz') turnPill,
      ]),
    );
  }

  Color? _colorDot(String kind, int seat) => switch (kind) {
        'chess' => seat == 0 ? const Color(0xFFF7F1E3) : const Color(0xFF1A1A1A),
        'tavla' => seat == 0 ? const Color(0xFFF7F1E3) : const Color(0xFF2A2A2A),
        'xox' => seat == 0 ? const Color(0xFFE5484D) : const Color(0xFF8AB4FF),
        'dama' => seat == 0 ? const Color(0xFFF7F1E3) : const Color(0xFF2A2A2A),
        _ => null,
      };

  Widget? _extra(String kind, int seat) {
    final g = (t['game'] as Map?)?.cast<String, dynamic>();
    if (g == null) return null;
    switch (kind) {
      case 'okey':
        final counts = (g['counts'] as List<dynamic>? ?? const []);
        if (seat >= counts.length) return null;
        final total = (g['totals'] as List<dynamic>? ?? const []).elementAtOrNull(seat);
        final multi = (asInt(g['hands']) ?? 1) > 1;
        return Text('${l10n.gTiles(counts[seat] ?? 0)}${multi && total != null ? ' · ${l10n.gPoints(total)}' : ''}', style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 11.5, fontFeatures: tabular));
      case 'okey101':
        final counts = (g['counts'] as List<dynamic>? ?? const []);
        if (seat >= counts.length) return null;
        final opened = (g['opened'] as List<dynamic>? ?? const []).elementAtOrNull(seat);
        final total = (g['totals'] as List<dynamic>? ?? const []).elementAtOrNull(seat);
        return Text(
          [
            l10n.gTiles(counts[seat] ?? 0),
            if (opened == 'runs') l10n.o101OpenedRuns,
            if (opened == 'pairs') l10n.o101OpenedPairs,
            if (total != null && (asInt(g['hands']) ?? 1) > 1) l10n.gPoints(total),
            // Eşli 101: the partner across.
            if ((g['rules'] as Map?)?['team'] == true && asInt(t['you']) != null && seat == (asInt(t['you'])! + 2) % 4) l10n.gPartner,
          ].join(' · '),
          style: TextStyle(color: opened != null ? GameMat.gold : GameMat.mutedOnRoom, fontSize: 11.5, fontFeatures: tabular),
        );
      case 'dama':
        final p = (g['pieces'] as List<dynamic>? ?? const []).elementAtOrNull(seat) as List?;
        if (p == null) return null;
        return Text('${l10n.gTiles(asInt(p[0]) ?? 0)}${(asInt(p[1]) ?? 0) > 0 ? ' · ${l10n.damaKings(asInt(p[1]) ?? 0)}' : ''}', style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 11.5, fontFeatures: tabular));
      case 'tavla':
        final pips = (g['pips'] as List<dynamic>? ?? const []);
        final off = (g['off'] as List<dynamic>? ?? const []);
        if (seat >= pips.length) return null;
        return Text(l10n.gPips(pips[seat], seat < off.length ? off[seat] : 0), style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 11.5, fontFeatures: tabular));
      case 'quiz':
        final scores = (g['scores'] as List<dynamic>? ?? const []);
        if (seat >= scores.length) return null;
        return Text(l10n.gPoints(asInt(scores[seat]) ?? 0), style: const TextStyle(color: GameMat.gold, fontSize: 12, fontWeight: FontWeight.w700, fontFeatures: tabular));
      case 'rps':
        final wins = (g['wins'] as List<dynamic>? ?? const []);
        if (seat >= wins.length) return null;
        return Text(l10n.gRounds(asInt(wins[seat]) ?? 0), style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 11.5));
      case 'pisti' || 'batak' || 'king':
        final text = cardPlateText(t, seat);
        if (text == null) return null;
        return Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: GameMat.mutedOnRoom, fontSize: 11.5, fontFeatures: tabular));
      default:
        return null;
    }
  }
}

/// "Sıra sende" over my plate when it is my turn.
class _TurnPill extends StatelessWidget {
  const _TurnPill({required this.t});
  final Map<String, dynamic> t;

  @override
  Widget build(BuildContext context) {
    final you = asInt(t['you']);
    final turn = asInt(t['turn']);
    final waiting = (t['waiting'] as List<dynamic>? ?? const []).map((x) => (x as num).toInt());
    final mine = t['status'] == 'playing' && you != null && (turn == you || (turn == null && waiting.contains(you)));
    return AnimatedSwitcher(
      duration: GameMotion.turn,
      transitionBuilder: (c, a) => FadeTransition(opacity: a, child: ScaleTransition(scale: Tween(begin: 0.9, end: 1.0).animate(a), child: c)),
      child: mine
          ? GoldPulse(
              key: const ValueKey('mine'),
              min: 0.7,
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 5),
                decoration: BoxDecoration(color: GameMat.gold, borderRadius: BorderRadius.circular(14), boxShadow: [BoxShadow(color: GameMat.gold.withValues(alpha: 0.45), blurRadius: 14)]),
                // With a move clock the seconds left are part of the pill; red under 10 s.
                child: Ticking(
                  active: turnTimer(t) != null,
                  every: const Duration(milliseconds: 250),
                  builder: (_) {
                    final tt = turnTimer(t);
                    final left = tt == null ? null : (tt.$1 / 1000).ceil();
                    return Text(
                      left == null ? l10n.gaTurn : l10n.gYourTurnClock('${left ~/ 60}:${(left % 60).toString().padLeft(2, '0')}'),
                      style: TextStyle(color: left != null && left <= 10 ? const Color(0xFF8A1C1C) : const Color(0xFF2A1D14), fontWeight: FontWeight.w800, fontSize: 12.5, fontFeatures: tabular),
                    );
                  },
                ),
              ),
            )
          : const SizedBox(key: ValueKey('no'), height: 0),
    );
  }
}

// ------------------------------------------------------------------ waiting room

class _WaitingRoom extends StatelessWidget {
  const _WaitingRoom({required this.session, required this.t, required this.call});
  final AccountSession session;
  final Map<String, dynamic> t;
  final Future<String?> Function(String m, [Map<String, dynamic> extra]) call;

  @override
  Widget build(BuildContext context) {
    if (t['tourney'] is Map) return _TourneyWaiting(t: t, call: call);
    final seats = seatsOf(t);
    final you = asInt(t['you']);
    final host = you == 0;
    final filled = seats.where((x) => x != null).length;
    final min = asInt(t['min']) ?? 2;
    final kinds = {for (final k in session.gameKinds) k['key']: k};
    final canBots = kinds[t['kind']]?['bots'] == true;
    final elo = (t['elo'] as List<dynamic>? ?? const []);
    final time = t['time'] as String?;
    final cat = (t['options'] as Map?)?['category'] as String? ?? cardOptionsLabel(t);
    // Low screens (a phone on its side): no picture, smaller seats, so "start" is in sight.
    final height = MediaQuery.sizeOf(context).height;
    final low = height < 500;
    return Center(
      child: SingleChildScrollView(
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: low ? 720 : 640),
          child: Container(
            padding: EdgeInsets.all(low ? 14 : 24),
            decoration: BoxDecoration(
              gradient: const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFF2C2017), Color(0xFF1C140F)]),
              borderRadius: BorderRadius.circular(22),
              border: Border.all(color: GameMat.glassBorder),
              boxShadow: tableShadow,
            ),
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              if (!low) ClipRRect(
                borderRadius: BorderRadius.circular(14),
                child: SizedBox(
                  height: height < 700 ? 84 : 120,
                  child: Stack(children: [
                    Positioned.fill(child: CustomPaint(painter: gameBackdrop(t['kind'] as String? ?? ''))),
                    Positioned.fill(child: Padding(padding: const EdgeInsets.all(12), child: gameArt(t['kind'] as String? ?? ''))),
                  ]),
                ),
              ),
              if (!low) const SizedBox(height: 16),
              Text(l10n.gTableOf(gameName(t)), textAlign: TextAlign.center, style: TextStyle(color: GameMat.textOnRoom, fontSize: low ? 18 : 22, fontWeight: FontWeight.w800)),
              const SizedBox(height: 4),
              Text(
                [if (time != null) l10n.gTimeIs(time), if (cat != null) cat, l10n.gPlayersCount(filled, seats.length)].join('  ·  '),
                textAlign: TextAlign.center,
                style: const TextStyle(color: GameMat.mutedOnRoom),
              ),
              if (t['guests'] == true) ...[
                const SizedBox(height: 6),
                Text(l10n.guestCasual, textAlign: TextAlign.center, style: const TextStyle(color: GameMat.gold, fontSize: 13, fontWeight: FontWeight.w600)),
              ],
              SizedBox(height: low ? 12 : 22),
              Wrap(alignment: WrapAlignment.center, spacing: 14, runSpacing: 14, children: [
                for (var i = 0; i < seats.length; i++)
                  _SeatCard(
                    name: seats[i],
                    rating: i < elo.length ? asInt(elo[i]) : null,
                    host: i == 0,
                    me: i == you,
                    low: low,
                    onSit: seats[i] == null && you == null ? () => call('game.join', {'seat': i}) : null,
                  ),
              ]),
              SizedBox(height: low ? 12 : 24),
              if (host) ...[
                if (filled >= min || canBots)
                  FilledButton.icon(
                    onPressed: () => call('game.start'),
                    style: FilledButton.styleFrom(backgroundColor: GameMat.gold, foregroundColor: const Color(0xFF2A1D14), padding: const EdgeInsets.symmetric(horizontal: 26, vertical: 14)),
                    icon: const Icon(Icons.play_arrow_rounded),
                    label: Text(filled < seats.length && canBots ? l10n.gFillBotsStart : l10n.gStart, style: const TextStyle(fontWeight: FontWeight.w800)),
                  ),
                const SizedBox(height: 10),
                Text(
                  filled < min
                      ? (canBots ? l10n.gWaitingBots : l10n.gWaitingMinPlayers(min))
                      : (seats.length == 2 ? l10n.gAutoStart : l10n.gStartWhenReady),
                  textAlign: TextAlign.center,
                  style: const TextStyle(color: GameMat.mutedOnRoom),
                ),
              ] else if (you == null) ...[
                Text(l10n.gSitToJoin, style: const TextStyle(color: GameMat.mutedOnRoom)),
              ] else
                _Dots(text: l10n.gWaitingHost),
              if (canShareTable(session, t)) ...[
                const SizedBox(height: 14),
                OutlinedButton.icon(
                  key: const Key('tableShare'),
                  onPressed: () => showTableLink(context, session, (t['id'] as num).toInt()),
                  style: OutlinedButton.styleFrom(foregroundColor: GameMat.gold, side: BorderSide(color: GameMat.gold.withValues(alpha: 0.5)), padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 12)),
                  icon: const Icon(Icons.link_rounded, size: 19),
                  label: Text(l10n.tableLinkShare),
                ),
              ],
            ]),
          ),
        ),
      ),
    );
  }
}

/// A tournament table before its game (karar 0048 §E): both players are seated by the
/// tournament; each says "Hazırım"; whoever is not ready when the time is up loses.
class _TourneyWaiting extends StatelessWidget {
  const _TourneyWaiting({required this.t, required this.call});
  final Map<String, dynamic> t;
  final Future<String?> Function(String m, [Map<String, dynamic> extra]) call;

  @override
  Widget build(BuildContext context) {
    final l = (t['tourney'] as Map).cast<String, dynamic>();
    final seats = seatsOf(t);
    final ready = (l['ready'] as List? ?? const [false, false]).map((x) => x == true).toList();
    final you = asInt(t['you']);
    final deadline = asInt(l['deadline']) ?? 0;
    final elo = (t['elo'] as List<dynamic>? ?? const []);
    // A table of four (okey, 101 okey; karar 0050 §B): computer seats count as ready, and
    // whoever does not come is replaced by a computer instead of losing outright.
    final four = seats.length > 2;
    final bots = botsOf(t);
    final phone = MediaQuery.sizeOf(context).width < 600;
    return Center(
      child: SingleChildScrollView(
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: four ? 760 : 600),
          child: Container(
            padding: const EdgeInsets.all(24),
            decoration: BoxDecoration(
              gradient: const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFF2C2017), Color(0xFF1C140F)]),
              borderRadius: BorderRadius.circular(22),
              border: Border.all(color: GameMat.gold.withValues(alpha: 0.35)),
              boxShadow: tableShadow,
            ),
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              const Icon(Icons.emoji_events_rounded, color: GameMat.gold, size: 38),
              const SizedBox(height: 8),
              Text(gameName(t), textAlign: TextAlign.center, style: const TextStyle(color: GameMat.textOnRoom, fontSize: 21, fontWeight: FontWeight.w800)),
              const SizedBox(height: 4),
              Text([if (t['time'] != null) l10n.gTimeIs(t['time']), four ? l10n.gTourneyTable : l10n.gTourneyMatch].join('  ·  '), style: const TextStyle(color: GameMat.mutedOnRoom)),
              const SizedBox(height: 20),
              Wrap(alignment: WrapAlignment.center, spacing: four ? (phone ? 10 : 14) : 0, runSpacing: 12, crossAxisAlignment: WrapCrossAlignment.center, children: [
                for (var i = 0; i < seats.length; i++) ...[
                  if (i > 0 && !four) const Padding(padding: EdgeInsets.symmetric(horizontal: 14), child: Text('–', style: TextStyle(color: GameMat.mutedOnRoom, fontSize: 22))),
                  Column(mainAxisSize: MainAxisSize.min, children: [
                    _SeatCard(name: seats[i], rating: i < elo.length ? asInt(elo[i]) : null, host: false, me: i == you),
                    const SizedBox(height: 6),
                    Row(mainAxisSize: MainAxisSize.min, children: [
                      Icon(bots.elementAtOrNull(i) == true ? Icons.smart_toy_outlined : (ready.elementAtOrNull(i) == true ? Icons.check_circle_rounded : Icons.hourglass_top_rounded), size: 16, color: ready.elementAtOrNull(i) == true ? const Color(0xFF3DDC84) : GameMat.mutedOnRoom),
                      const SizedBox(width: 4),
                      Text(bots.elementAtOrNull(i) == true ? l10n.gComputer : (ready.elementAtOrNull(i) == true ? l10n.gReady : l10n.gWaiting), style: TextStyle(color: ready.elementAtOrNull(i) == true ? const Color(0xFF3DDC84) : GameMat.mutedOnRoom, fontWeight: FontWeight.w700, fontSize: 12.5)),
                    ]),
                  ]),
                ],
              ]),
              const SizedBox(height: 20),
              Ticking(
                every: const Duration(seconds: 1),
                builder: (_) {
                  final left = ((deadline - DateTime.now().millisecondsSinceEpoch) / 1000).ceil().clamp(0, 99999);
                  return Text(
                    left > 0
                        ? (four
                            ? l10n.gNoShowBot('${left ~/ 60}:${(left % 60).toString().padLeft(2, '0')}')
                            : l10n.gNoShowForfeit('${left ~/ 60}:${(left % 60).toString().padLeft(2, '0')}'))
                        : l10n.gTimeUp,
                    textAlign: TextAlign.center,
                    style: const TextStyle(color: GameMat.mutedOnRoom, fontFeatures: tabular),
                  );
                },
              ),
              const SizedBox(height: 14),
              if (you != null && ready.elementAtOrNull(you) != true)
                FilledButton.icon(
                  onPressed: () => call('game.join'),
                  style: FilledButton.styleFrom(backgroundColor: GameMat.gold, foregroundColor: const Color(0xFF2A1D14), padding: const EdgeInsets.symmetric(horizontal: 26, vertical: 14)),
                  icon: const Icon(Icons.check_rounded),
                  label: Text(l10n.gImReady, style: const TextStyle(fontWeight: FontWeight.w800)),
                )
              else if (you != null)
                _Dots(text: four ? l10n.gWaitingTable : l10n.gWaitingOpp)
              else
                Text(four ? l10n.gWatchingTable : l10n.gWatchingMatch, textAlign: TextAlign.center, style: const TextStyle(color: GameMat.mutedOnRoom)),
            ]),
          ),
        ),
      ),
    );
  }
}

class _SeatCard extends StatelessWidget {
  const _SeatCard({required this.name, required this.rating, required this.host, required this.me, this.onSit, this.low = false});

  /// Smaller, on a low screen.
  final bool low;
  final String? name;
  final int? rating;
  final bool host, me;
  final VoidCallback? onSit;

  @override
  Widget build(BuildContext context) {
    final empty = name == null;
    return AnimatedContainer(
      duration: const Duration(milliseconds: 200),
      width: 132,
      // Every seat as tall as a taken one, so the row is even.
      constraints: BoxConstraints(minHeight: low ? 116 : 154),
      padding: EdgeInsets.symmetric(vertical: low ? 9 : 16, horizontal: 10),
      decoration: BoxDecoration(
        color: empty ? Colors.white.withValues(alpha: 0.03) : Colors.white.withValues(alpha: 0.07),
        borderRadius: BorderRadius.circular(16),
        border: Border.all(color: me ? GameMat.gold.withValues(alpha: 0.7) : GameMat.glassBorder, width: me ? 1.5 : 1),
      ),
      child: Column(children: [
        empty
            ? Container(
                width: low ? 40 : 52,
                height: low ? 40 : 52,
                decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: GameMat.mutedOnRoom.withValues(alpha: 0.5), width: 1.5)),
                child: const Icon(Icons.add_rounded, color: GameMat.mutedOnRoom),
              )
            : NickAvatar(nick: name!, size: low ? 40 : 52),
        SizedBox(height: low ? 6 : 10),
        Text(empty ? l10n.gameEmptySeat : name!, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: empty ? GameMat.mutedOnRoom : GameMat.textOnRoom, fontWeight: FontWeight.w700)),
        const SizedBox(height: 4),
        if (!empty && rating != null) RankBadge(rating: rating!, compact: true),
        if (host && !empty) Padding(padding: const EdgeInsets.only(top: 4), child: Text(l10n.gHost, style: const TextStyle(color: GameMat.gold, fontSize: 11))),
        if (onSit != null) ...[
          const SizedBox(height: 8),
          FilledButton(
            onPressed: onSit,
            style: FilledButton.styleFrom(backgroundColor: GameMat.gold, foregroundColor: const Color(0xFF2A1D14), visualDensity: VisualDensity.compact),
            child: Text(l10n.gSit, style: const TextStyle(fontWeight: FontWeight.w800)),
          ),
        ],
      ]),
    );
  }
}

class _Dots extends StatelessWidget {
  const _Dots({required this.text});
  final String text;

  @override
  Widget build(BuildContext context) => Row(mainAxisSize: MainAxisSize.min, children: [
        const SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2, color: GameMat.gold)),
        const SizedBox(width: 10),
        Flexible(child: Text(text, style: const TextStyle(color: GameMat.mutedOnRoom))),
      ]);
}

// ------------------------------------------------------------------ side panel

class _SidePanel extends StatelessWidget {
  const _SidePanel({required this.session, required this.t, required this.tab, required this.onTab, required this.onSend, required this.onClose});
  final AccountSession session;
  final Map<String, dynamic> t;
  final int tab;
  final void Function(int) onTab;
  final Future<String?> Function(String) onSend;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    final moves = t['kind'] == 'chess' || t['kind'] == 'dama';
    final tabs = ['chat', if (moves) 'moves', 'table'];
    String label(String id) => switch (id) { 'moves' => l10n.gMoves, 'table' => l10n.gameTabTable, _ => l10n.tabChat };
    final index = tab.clamp(0, tabs.length - 1);
    final body = switch (tabs[index]) {
      'moves' => t['kind'] == 'dama' ? DamaMoveList(t: t) : ChessMoveList(t: t),
      'table' => _TableInfo(session: session, t: t),
      _ => GameChat(session: session, t: t, onSend: onSend),
    };
    return Column(children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(10, 8, 4, 0),
        child: Row(children: [
          // Long names and large text: the tabs slide, the close button stays.
          Expanded(child: SingleChildScrollView(scrollDirection: Axis.horizontal, child: Row(children: [
          for (var i = 0; i < tabs.length; i++)
            Padding(
              padding: const EdgeInsets.only(right: 4),
              child: InkWell(
                borderRadius: BorderRadius.circular(10),
                onTap: () => onTab(i),
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                  decoration: BoxDecoration(border: Border(bottom: BorderSide(color: i == index ? GameMat.gold : Colors.transparent, width: 2))),
                  child: Text(label(tabs[i]), style: TextStyle(color: i == index ? GameMat.textOnRoom : GameMat.mutedOnRoom, fontWeight: FontWeight.w700)),
                ),
              ),
            ),
          ]))),
          IconButton(tooltip: l10n.commonClose, onPressed: onClose, icon: const Icon(Icons.close_rounded, size: 18, color: GameMat.mutedOnRoom)),
        ]),
      ),
      const Divider(height: 1, color: GameMat.glassBorder),
      Expanded(child: body),
    ]);
  }
}

class _TableInfo extends StatelessWidget {
  const _TableInfo({required this.session, required this.t});
  final AccountSession session;
  final Map<String, dynamic> t;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final voice = app.voice.participants(session.info.id, t['voice'] as String? ?? '');
    final seats = seatsOf(t);
    final started = asInt(t['started']);
    Widget row(String k, String v) => Padding(
          padding: const EdgeInsets.symmetric(vertical: 6),
          child: Row(children: [
            SizedBox(width: 110, child: Text(k, style: const TextStyle(color: GameMat.mutedOnRoom))),
            Expanded(child: Text(v, style: const TextStyle(color: GameMat.textOnRoom, fontWeight: FontWeight.w600))),
          ]),
        );
    return ListView(padding: const EdgeInsets.all(16), children: [
      row(l10n.gameFallback, gameName(t)),
      row(l10n.gPlace, (t['place'] as String? ?? '').isEmpty ? l10n.gLobby : t['place'] as String),
      row(l10n.pollDuration, t['time'] as String? ?? l10n.pttForever),
      if (cardOptionsLabel(t) != null) row(l10n.pageRules, cardOptionsLabel(t)!),
      if (t['status'] == 'playing' && started != null)
        Ticking(
          every: const Duration(seconds: 1),
          builder: (_) {
            final m = (DateTime.now().millisecondsSinceEpoch - started) ~/ 60000;
            return row(l10n.gPlaying, m < 1 ? l10n.gJustStarted : l10n.gForMinutes(m));
          },
        ),
      row(l10n.gPlayersLabel, seats.whereType<String>().join(', ')),
      row(l10n.gameTabSpec, l10n.gPeople(asInt(t['watchers']) ?? 0)),
      const SizedBox(height: 14),
      Text(l10n.gInVoiceLabel, style: const TextStyle(color: GameMat.mutedOnRoom, fontWeight: FontWeight.w700)),
      const SizedBox(height: 6),
      if (voice.isEmpty)
        Text(l10n.gNobodyInVoice, style: const TextStyle(color: GameMat.mutedOnRoom, height: 1.4))
      else
        for (final p in voice)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Row(children: [
              Icon(p['muted'] == true ? Icons.mic_off_rounded : Icons.mic_rounded, size: 16, color: p['speaking'] == true ? const Color(0xFF3DDC84) : GameMat.mutedOnRoom),
              const SizedBox(width: 8),
              Text(shownNameTagged(p['user'] as String? ?? ''), style: const TextStyle(color: GameMat.textOnRoom)),
            ]),
          ),
    ]);
  }
}

// ------------------------------------------------------------------ bottom bar

class _BottomBar extends StatelessWidget {
  const _BottomBar({required this.session, required this.t, required this.phone, required this.onReact, required this.onChat, required this.chatUnread, this.inline = false});
  final AccountSession session;
  final Map<String, dynamic> t;
  final bool phone;

  /// In the top bar (a phone on its side): no padding, no stretch.
  final bool inline;
  final void Function(String) onReact;
  final VoidCallback onChat;
  final int chatUnread;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final you = asInt(t['you']);
    final room = t['voice'] as String? ?? 'game:${t['id']}';
    final v = app.voice;
    final inRoom = v.inRoom(session.info.id, room);
    final connecting = inRoom && v.status != 'connected';
    final people = v.participants(session.info.id, room);
    final seats = usersOf(t).map((x) => x?.toLowerCase()).toSet();
    // Spectators may listen; only players speak (karar 0044).
    final listener = you == null;
    final voice = <Widget>[
        // Who is in the table's voice, a green ring around whoever speaks (karar 0048 §E).
        if (people.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(right: 8),
            child: _VoicePeople(people: people, players: seats, max: phone ? 3 : 6),
          ),
        if (inRoom) ...[
          if (!listener)
            v.ptt
                ? _PushToTalk(onDown: () => v.pttPress(true), onUp: () => v.pttPress(false), on: v.transmitting, compact: phone)
                : _VoiceToggle(
                    icon: v.muted ? Icons.mic_off_rounded : Icons.mic_rounded,
                    label: phone ? null : (v.muted ? l10n.gMicOff : l10n.gMicOn),
                    tooltip: v.muted ? l10n.gUnmuteMic : l10n.gMuteMic,
                    on: !v.muted,
                    onTap: () => v.toggleMute(),
                  ),
          const SizedBox(width: 6),
          _VoiceToggle(
            icon: v.deafened ? Icons.headset_off_rounded : Icons.headset_rounded,
            label: phone ? null : (v.deafened ? l10n.gDeafOn : l10n.gDeafOff),
            tooltip: v.deafened ? l10n.gUndeafen : l10n.gDeafen,
            on: !v.deafened,
            onTap: () => v.toggleDeafen(),
          ),
          const SizedBox(width: 6),
          _RoundButton(icon: Icons.call_end_rounded, tooltip: l10n.gLeaveVoice, danger: true, onTap: () => v.leave()),
        ] else
          Flexible(
            child: _VoiceJoin(
            connecting: connecting,
            label: listener ? l10n.gListen : (people.isEmpty ? l10n.gJoinVoice : l10n.gJoinVoiceN(people.length)),
            onTap: () => v.join(session.info.id, room),
          ),
          ),
        if (phone) ...[
          const SizedBox(width: 6),
          Stack(clipBehavior: Clip.none, children: [
            _RoundButton(icon: Icons.forum_outlined, tooltip: l10n.tabChat, onTap: onChat),
            if (chatUnread > 0)
              Positioned(
                right: -2,
                top: -2,
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                  decoration: BoxDecoration(color: GameMat.danger, borderRadius: BorderRadius.circular(10)),
                  child: Text('$chatUnread', style: const TextStyle(color: Colors.white, fontSize: 10, fontWeight: FontWeight.w800)),
                ),
              ),
          ]),
        ],
    ];
    return Padding(
      padding: inline ? EdgeInsets.zero : EdgeInsets.fromLTRB(phone ? 8 : 16, 2, phone ? 8 : 16, phone ? 8 : 12),
      child: Row(mainAxisSize: inline ? MainAxisSize.min : MainAxisSize.max, children: [
        if (you != null) ReactionBar(onReact: onReact, compact: phone) else Flexible(child: Text(l10n.okeyWatchingShort, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: GameMat.mutedOnRoom))),
        SizedBox(width: inline ? 10 : 8),
        if (inline) ...voice else Expanded(child: Row(mainAxisAlignment: MainAxisAlignment.end, children: voice)),
      ]),
    );
  }
}

/// Small avatars of the people in the table's voice: a green ring while one speaks, a
/// struck mic when muted, "+n" beyond `max`.
class _VoicePeople extends StatelessWidget {
  const _VoicePeople({required this.people, required this.players, required this.max});
  final List<Map<String, dynamic>> people;
  final Set<String?> players;
  final int max;

  @override
  Widget build(BuildContext context) {
    final shown = people.take(max).toList();
    final names = people.map((p) => '${shownNameTagged('${p['user']}')}${p['speaking'] == true && p['muted'] != true ? ' (${l10n.gSpeakingTag})' : ''}${p['muted'] == true ? ' (${l10n.gMutedTag})' : ''}').join(', ');
    return Tooltip(
      message: l10n.gInVoiceNames(names),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        for (final p in shown)
          Padding(
            padding: const EdgeInsets.only(right: 3),
            child: Stack(clipBehavior: Clip.none, children: [
              AnimatedContainer(
                duration: const Duration(milliseconds: 150),
                padding: const EdgeInsets.all(2),
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  border: Border.all(color: p['speaking'] == true && p['muted'] != true ? const Color(0xFF3DDC84) : Colors.transparent, width: 2),
                  boxShadow: p['speaking'] == true && p['muted'] != true ? [BoxShadow(color: const Color(0xFF3DDC84).withValues(alpha: 0.5), blurRadius: 8)] : null,
                ),
                child: Opacity(opacity: players.contains((p['user'] as String?)?.toLowerCase()) ? 1 : 0.7, child: NickAvatar(nick: p['user'] as String? ?? '?', size: 26)),
              ),
              if (p['muted'] == true)
                Positioned(
                  right: -2,
                  bottom: -2,
                  child: Container(
                    padding: const EdgeInsets.all(1.5),
                    decoration: const BoxDecoration(color: Color(0xFF1C140F), shape: BoxShape.circle),
                    child: const Icon(Icons.mic_off_rounded, size: 11, color: Color(0xFFFF8A8C)),
                  ),
                ),
            ]),
          ),
        if (people.length > max) Text('+${people.length - max}', style: const TextStyle(color: GameMat.mutedOnRoom, fontWeight: FontWeight.w700)),
      ]),
    );
  }
}

/// A voice switch with its state written next to the icon (wide screens).
class _VoiceToggle extends StatelessWidget {
  const _VoiceToggle({required this.icon, required this.tooltip, required this.on, required this.onTap, this.label});
  final IconData icon;
  final String tooltip;
  final String? label;
  final bool on;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    if (label == null) return _RoundButton(icon: icon, tooltip: tooltip, active: on, onTap: onTap);
    return Tooltip(
      message: tooltip,
      child: Material(
        color: on ? const Color(0xFF1F6B45) : Colors.white.withValues(alpha: 0.09),
        borderRadius: BorderRadius.circular(22),
        child: InkWell(
          borderRadius: BorderRadius.circular(22),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              Icon(icon, size: 18, color: on ? Colors.white : const Color(0xFFFF8A8C)),
              const SizedBox(width: 6),
              ConstrainedBox(constraints: const BoxConstraints(maxWidth: 96), child: Text(label!, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: Colors.white, fontWeight: FontWeight.w700, fontSize: 13))),
            ]),
          ),
        ),
      ),
    );
  }
}

/// Bas-konuş at the table: held down, the microphone is open.
class _PushToTalk extends StatelessWidget {
  const _PushToTalk({required this.onDown, required this.onUp, required this.on, required this.compact});
  final VoidCallback onDown, onUp;
  final bool on, compact;

  @override
  Widget build(BuildContext context) => Tooltip(
        message: l10n.gHoldTalk,
        child: Listener(
          onPointerDown: (_) => onDown(),
          onPointerUp: (_) => onUp(),
          onPointerCancel: (_) => onUp(),
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 120),
            padding: EdgeInsets.symmetric(horizontal: compact ? 12 : 16, vertical: 10),
            decoration: BoxDecoration(color: on ? const Color(0xFF2E9D63) : Colors.white.withValues(alpha: 0.09), borderRadius: BorderRadius.circular(22), border: Border.all(color: on ? const Color(0xFF3DDC84) : GameMat.glassBorder)),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              Icon(Icons.mic_rounded, size: 18, color: on ? Colors.white : GameMat.textOnRoom),
              if (!compact) ...[const SizedBox(width: 6), ConstrainedBox(constraints: const BoxConstraints(maxWidth: 110), child: Text(on ? l10n.pttYouTalking : l10n.gPushTalk, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: Colors.white, fontWeight: FontWeight.w700, fontSize: 13)))],
            ]),
          ),
        ),
      );
}

class _VoiceJoin extends StatelessWidget {
  const _VoiceJoin({required this.connecting, required this.label, required this.onTap});
  final bool connecting;
  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Material(
        color: const Color(0xFF1F6B45),
        borderRadius: BorderRadius.circular(22),
        child: InkWell(
          borderRadius: BorderRadius.circular(22),
          onTap: connecting ? null : onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 9),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              connecting
                  ? const SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2, color: Colors.white))
                  : const Icon(Icons.headset_mic_rounded, size: 18, color: Colors.white),
              const SizedBox(width: 8),
              Flexible(child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 130), child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: Colors.white, fontWeight: FontWeight.w700)))),
            ]),
          ),
        ),
      );
}

class _RoundButton extends StatelessWidget {
  const _RoundButton({required this.icon, required this.tooltip, required this.onTap, this.active = false, this.danger = false});
  final IconData icon;
  final String tooltip;
  final VoidCallback onTap;
  final bool active, danger;

  @override
  Widget build(BuildContext context) => Tooltip(
        message: tooltip,
        child: Material(
          color: danger ? GameMat.danger : (active ? const Color(0xFF1F6B45) : Colors.white.withValues(alpha: 0.09)),
          shape: const CircleBorder(),
          child: InkWell(customBorder: const CircleBorder(), onTap: onTap, child: Padding(padding: const EdgeInsets.all(10), child: Icon(icon, size: 20, color: Colors.white))),
        ),
      );
}

// ------------------------------------------------------------------ for the boards

/// Keeps a board at its aspect ratio, centred, as large as fits.
class BoardBox extends StatelessWidget {
  const BoardBox({super.key, required this.child, this.aspect = 1, this.max = 900});
  final Widget child;
  final double aspect, max;

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, c) {
        var w = c.maxWidth;
        var h = w / aspect;
        if (h > c.maxHeight) {
          h = c.maxHeight;
          w = h * aspect;
        }
        if (w > max) {
          w = max;
          h = w / aspect;
        }
        return Center(child: SizedBox(width: w, height: h, child: child));
      });
}

typedef MoveFn = Future<String?> Function(Map<String, dynamic> move);

/// A refused move, shown over the board.
void showMoveError(BuildContext context, String? err) {
  if (err != null) showBoardNotice(context, err);
}

AppState appOf(BuildContext context) => AppScope.of(context);
