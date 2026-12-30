// Guests (5.2, karar 0064). For someone without an account: the way in on the login screen
// ([GuestDoor]) and the app around their one place ([GuestPage]). For members: calling
// guests in ([showCallGuest]), who waits at the door ([GuestDoorBanner]), who is here
// ([GuestsHereChip]).

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../core/app_state.dart';
import '../core/guest.dart';
import '../core/models.dart';
import '../l10n/l10n.dart';
import 'buffer_list.dart' show ChannelTile;
import 'chat_view.dart';
import 'game_screen.dart' show gameIconWidget, gameName, openGame;
import 'games_ui.dart' show TableTile, joinTable, openTables, showCreateTable;
import 'guest_home.dart';
import 'magnup_pages.dart' show EmptyPage;
import 'scope.dart';
import 'server_brand.dart';
import 'game_room.dart' show botsOf;
import 'table_link.dart';
import 'server_rail.dart';
import 'theme.dart';
import 'thread_panel.dart';
import 'voice_ui.dart';
import 'widgets.dart';

/// The mark next to a guest's name.
class GuestTag extends StatelessWidget {
  const GuestTag({super.key});

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
        decoration: BoxDecoration(color: MagnupColors.warning.withValues(alpha: 0.18), borderRadius: BorderRadius.circular(4)),
        child: Text(l10n.guestTag, style: TextStyle(fontSize: 10.5, fontWeight: FontWeight.w800, color: MagnupColors.warning)),
      );
}

void _say(BuildContext context, String text) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));

/// Why a visit ended, in words.
String guestEndedText(String reason) => switch (reason) {
      'refused' => l10n.guestEndRefused,
      'removed' => l10n.guestEndRemoved,
      'banned' => l10n.guestEndBanned,
      'revoked' => l10n.guestEndRevoked,
      'closed' => l10n.guestEndClosed,
      'encrypted' || 'place' => l10n.guestEndPlace,
      'table' => l10n.guestEndTable,
      'left' => l10n.guestEndLeft,
      'member' => l10n.guestEndMember,
      _ => l10n.guestEndExpired,
    };

// ------------------------------------------------------------------ coming in

/// On the login screen: the place behind a link (or the button), a name, the rules; then
/// waiting at the door.
class GuestDoor extends StatefulWidget {
  const GuestDoor({super.key, required this.session, required this.device, required this.onBack});
  final AccountSession session;
  final String device;

  /// Back to logging in with an account.
  final VoidCallback onBack;

  @override
  State<GuestDoor> createState() => _GuestDoorState();
}

class _GuestDoorState extends State<GuestDoor> {
  final _name = TextEditingController();
  Map<String, dynamic>? _info;
  String? _error, _loadError;
  bool _busy = false, _rules = false, _asked = false;

  AccountSession get s => widget.session;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final app = AppScope.of(context);
    final key = app.pendingGuest;
    final r = await app.guestInfo(s.info.id, key);
    if (!mounted) return;
    setState(() {
      if (r.ok) {
        _info = r.r;
        _loadError = null;
        final suggested = r.r['name'] as String? ?? '';
        if (_name.text.isEmpty) _name.text = suggested;
      } else if (r.code == 'offline') {
        // Asked again when the connection is back.
        _asked = false;
      } else {
        _loadError = r.message;
      }
    });
  }

  Future<void> _enter() async {
    final app = AppScope.of(context);
    if (_busy) return;
    if (_name.text.trim().length < 2) {
      setState(() => _error = l10n.guestNameShort);
      return;
    }
    if (_info?['rules'] != null && !_rules) {
      setState(() => _error = l10n.guestRulesFirst);
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    final key = app.pendingGuest;
    final r = await app.guestEnter(s.info.id, key: key, name: _name.text.trim(), device: widget.device, puzzle: (_info?['puzzle'] as Map?)?.cast<String, dynamic>());
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = r.ok ? null : r.message;
    });
    // A puzzle counts once: after a refusal (the name is taken) the next try needs a new one.
    if (!r.ok && key == null) await _load();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final connected = s.state == ConnState.connected;
    if (s.guestWait != null) return _waiting(app);
    if (connected && !_asked) {
      _asked = true;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _load();
      });
    }
    final info = _info;
    if (_loadError != null) {
      return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(l10n.guestTitle, style: const TextStyle(fontSize: 22, fontWeight: FontWeight.w800)),
        const SizedBox(height: 10),
        Text(_loadError!, style: TextStyle(color: MagnupColors.danger, height: 1.4)),
        const SizedBox(height: 6),
        Text(l10n.guestAskNew, style: TextStyle(color: MagnupColors.muted, height: 1.4)),
        const SizedBox(height: 18),
        OutlinedButton(
          onPressed: () {
            app.dropGuestLink();
            widget.onBack();
          },
          child: Text(l10n.guestHaveAccount),
        ),
      ]);
    }
    if (info == null) return const Center(child: Padding(padding: EdgeInsets.all(24), child: CircularProgressIndicator()));
    final place = (info['place'] as Map?)?.cast<String, dynamic>();
    final by = info['by'] as String? ?? '';
    final rules = info['rules'] as String?;
    final sub = place == null
        ? l10n.guestOpenSub
        : place['kind'] == 'table'
            ? l10n.guestTableSub(by, '${place['name']}')
            : l10n.guestChannelSub(by, '${place['name']}');
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Text(l10n.guestTitle, style: const TextStyle(fontSize: 22, fontWeight: FontWeight.w800)),
      const SizedBox(height: 6),
      Text(sub, style: TextStyle(color: MagnupColors.muted, height: 1.4)),
      const SizedBox(height: 18),
      TextField(
        key: const Key('guestName'),
        controller: _name,
        autofocus: true,
        enabled: !_busy,
        maxLength: 24,
        textCapitalization: TextCapitalization.words,
        onSubmitted: (_) => _enter(),
        decoration: InputDecoration(labelText: l10n.guestYourName, helperText: l10n.guestNameHelp, helperMaxLines: 3, counterText: ''),
      ),
      if (rules != null) ...[
        const SizedBox(height: 12),
        Container(
          constraints: const BoxConstraints(maxHeight: 150),
          decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border)),
          child: SingleChildScrollView(padding: const EdgeInsets.all(12), child: Text(rules, style: const TextStyle(fontSize: 13.5, height: 1.45))),
        ),
        Material(
          type: MaterialType.transparency,
          child: CheckboxListTile(
          key: const Key('guestRules'),
          contentPadding: EdgeInsets.zero,
          controlAffinity: ListTileControlAffinity.leading,
          value: _rules,
          onChanged: _busy ? null : (v) => setState(() => _rules = v ?? false),
          title: Text(l10n.guestAcceptRules, style: const TextStyle(fontSize: 14)),
          ),
        ),
      ],
      const SizedBox(height: 12),
      if (_error != null) Padding(padding: const EdgeInsets.only(bottom: 10), child: Text(_error!, style: TextStyle(color: MagnupColors.danger, fontSize: 13))),
      FilledButton(
        key: const Key('guestEnter'),
        onPressed: _busy || !connected ? null : _enter,
        style: FilledButton.styleFrom(padding: const EdgeInsets.symmetric(vertical: 14)),
        child: Text(_busy ? l10n.loginWait : l10n.guestEnter),
      ),
      const SizedBox(height: 10),
      Text([if (info['approve'] == true) l10n.guestWillWait(by), l10n.guestPrivacy].join('\n\n'), style: TextStyle(color: MagnupColors.muted, fontSize: 12.5, height: 1.4)),
      const SizedBox(height: 6),
      Align(
        alignment: AlignmentDirectional.centerStart,
        child: TextButton(
          onPressed: _busy
              ? null
              : () {
                  app.dropGuestLink();
                  widget.onBack();
                },
          child: Text(l10n.guestHaveAccount),
        ),
      ),
    ]);
  }

  Widget _waiting(AppState app) {
    final by = _info?['by'] as String? ?? '';
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Text(l10n.guestWaitTitle, style: const TextStyle(fontSize: 22, fontWeight: FontWeight.w800)),
      const SizedBox(height: 10),
      Semantics(liveRegion: true, child: Text(by.isEmpty ? l10n.guestWaitText : l10n.guestWaitBy(by), style: TextStyle(color: MagnupColors.muted, height: 1.45))),
      const SizedBox(height: 22),
      const LinearProgressIndicator(),
      const SizedBox(height: 18),
      Align(alignment: AlignmentDirectional.centerStart, child: TextButton(onPressed: () => app.guestStopWaiting(s), child: Text(l10n.guestStopWait))),
    ]);
  }
}

// ------------------------------------------------------------------ the guest's app

/// The app for a guest: their channels or their table, and nothing of the rest.
class GuestPage extends StatefulWidget {
  const GuestPage({super.key, required this.session});
  final AccountSession session;

  @override
  State<GuestPage> createState() => _GuestPageState();
}

class _GuestPageState extends State<GuestPage> {
  bool _asking = false;
  Timer? _again;

  AccountSession get s => widget.session;

  /// Who is around changes: the home page asks again while it is open.
  @override
  void initState() {
    super.initState();
    _again = Timer.periodic(const Duration(seconds: 60), (_) {
      if (!mounted) return;
      final app = AppScope.read(context);
      if (app.selectedAccount == s.info.id && app.selectedBuffer == '~home') unawaited(app.loadGuestHome(s.info.id));
    });
  }

  @override
  void dispose() {
    _again?.cancel();
    super.dispose();
  }

  /// Came by a table's link (5.3): straight to a seat there.
  void _sit(AppState app, GuestVisit g) {
    final t = s.tables[g.table];
    if (app.pendingTable == null || app.pendingGuest != null || t == null) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || app.pendingTable == null) return;
      app.dropTableLink();
      if (g.allows('play')) sitDown(context, s.info.id, t);
    });
  }

  /// Opened another link while a visit was still on: which one?
  void _otherLink(AppState app) {
    if (app.pendingGuest == null || _asking) return;
    _asking = true;
    WidgetsBinding.instance.addPostFrameCallback((_) async {
      if (!mounted) return;
      final go = await showDialog<bool>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Text(l10n.guestOtherTitle),
          scrollable: true,
          content: Text(l10n.guestOtherText(shownName(s.nick ?? ''))),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.guestOtherStay)),
            FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.guestOtherGo)),
          ],
        ),
      );
      if (go == true) {
        await app.magnupLogout(s.info.id);
      } else {
        app.dropGuestLink();
        if (app.pendingTable != null) app.dropTableLink();
      }
      _asking = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final g = s.guest!;
    _otherLink(app);
    _sit(app, g);
    return LayoutBuilder(builder: (context, c) {
      final phone = c.maxWidth < 600;
      final wide = c.maxWidth >= 860;
      final thread = app.openThread != null && app.openThread!.accountId == app.selectedAccount;
      final main = thread && !wide ? const ThreadPanel() : _main(context, app, g, wide);
      final list = _GuestList(session: s, onOpen: wide ? null : () => Navigator.of(context).maybePop());
      return PopScope(
        canPop: !(thread && !wide),
        onPopInvokedWithResult: (didPop, _) {
          if (!didPop) app.closeThread();
        },
        child: Scaffold(
          drawer: wide || g.table != null ? null : Drawer(width: (c.maxWidth * 0.86).clamp(260.0, 360.0), backgroundColor: MagnupColors.bg, child: SafeArea(child: Padding(padding: const EdgeInsets.all(8), child: list))),
          body: SafeArea(
            child: Column(children: [
              _GuestBar(session: s, menu: !wide && g.table == null, compact: c.maxWidth < 600 * MediaQuery.textScalerOf(context).scale(1)),
              Expanded(
                child: Row(children: [
                  // Someone who also has other servers in the app keeps their way back.
                  if (wide && app.sessions.length > 1) const ServerRail(),
                  Expanded(
                    child: Padding(
                      padding: EdgeInsets.fromLTRB(phone ? 0 : 12, 0, phone ? 0 : 12, phone ? 0 : 12),
                      child: Row(children: [
                        if (wide && g.table == null) ...[SizedBox(width: 260, child: list), const SizedBox(width: 12)],
                        Expanded(child: main),
                        if (thread && wide) ...[const SizedBox(width: 12), const SizedBox(width: 380, child: ThreadPanel())],
                      ]),
                    ),
                  ),
                ]),
              ),
              if (!wide || g.table != null) const VoiceBar(),
            ]),
          ),
        ),
      );
    });
  }

  Widget _main(BuildContext context, AppState app, GuestVisit g, bool wide) {
    if (g.table != null) return PanelCard(child: _GuestTable(session: s, id: g.table!));
    final b = app.currentBuffer;
    if (!app.selectedBuffer.startsWith('~') && b != null && b.isChannel && b.joined) return const ChatView();
    if (g.home && app.selectedBuffer != '~games') return PanelCard(child: GuestHome(session: s, beside: wide));
    if (guestPlays(s)) return PanelCard(child: _GuestTables(session: s));
    return PanelCard(child: EmptyPage(icon: Icons.meeting_room_outlined, title: l10n.guestNothing, text: l10n.guestNothingText));
  }
}

/// Is there a list of tables for this guest?
bool guestPlays(AccountSession s) =>
    s.guest != null && s.guest!.table == null && (s.guest!.allows('play') || s.guest!.allows('watch')) && (s.guest!.via == 'open' || openTables(s).isNotEmpty || _guestTablePlace(s) != null);

/// Where a guest may open a table: the hall for those who came by the button, else their
/// channel; null when they may not.
String? _guestTablePlace(AccountSession s) {
  final g = s.guest!;
  if (!g.allows('play') || !g.allows('tables')) return null;
  if (g.via == 'open') return '';
  return s.buffers.values.where((b) => b.isChannel && b.joined && !b.voiceRoom).firstOrNull?.name;
}

/// The bar on top: where, as whom, an account of one's own, the way out.
class _GuestBar extends StatelessWidget {
  const _GuestBar({required this.session, required this.menu, required this.compact});
  final AccountSession session;
  final bool menu, compact;

  Future<void> _leave(BuildContext context) async {
    final app = AppScope.of(context);
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.guestLeaveQ),
        scrollable: true,
        content: Text(l10n.guestLeaveText),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.guestLeave)),
        ],
      ),
    );
    if (ok == true) await app.magnupLogout(session.info.id);
  }

  @override
  Widget build(BuildContext context) {
    final registration = session.serverInfo?['registration'] as String? ?? 'closed';
    final me = shownName(session.nick ?? '');
    final account = registration == 'open';
    final left = guestTimeLeft(session.guest!);
    return Container(
      constraints: BoxConstraints(minHeight: compact ? 52 : 64),
      padding: EdgeInsets.symmetric(horizontal: compact ? 4 : 16, vertical: 4),
      child: Row(children: [
        if (menu)
          Builder(
            builder: (ctx) => IconButton(tooltip: l10n.guestPlaces, icon: const Icon(Icons.menu_rounded), onPressed: () => Scaffold.of(ctx).openDrawer()),
          )
        else if (compact)
          const SizedBox(width: 8),
        if (!compact || !menu) ...[ServerLogo(session: session, size: compact ? 30 : 38, radius: 10), const SizedBox(width: 10)],
        Expanded(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(session.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 15)),
            const SizedBox(height: 2),
            Row(children: [
              Flexible(child: Text(me, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5))),
              const SizedBox(width: 6),
              const GuestTag(),
              if (left != null && !compact) ...[const SizedBox(width: 8), Flexible(child: Text(left, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)))],
            ]),
          ]),
        ),
        if (account && !compact)
          Padding(
            padding: const EdgeInsets.only(right: 8),
            child: OutlinedButton.icon(onPressed: () => showGuestRegister(context, session), icon: const Icon(Icons.person_add_alt_1_outlined, size: 18), label: Text(l10n.guestMakeAccount)),
          ),
        if (account && compact) IconButton(tooltip: l10n.guestMakeAccount, onPressed: () => showGuestRegister(context, session), icon: const Icon(Icons.person_add_alt_1_outlined)),
        if (compact)
          IconButton(tooltip: l10n.guestLeave, onPressed: () => _leave(context), icon: const Icon(Icons.logout_rounded))
        else
          TextButton.icon(onPressed: () => _leave(context), icon: const Icon(Icons.logout_rounded, size: 18), label: Text(l10n.guestLeave)),
      ]),
    );
  }
}

/// The guest's places: channels, voice rooms, open tables.
class _GuestList extends StatelessWidget {
  const _GuestList({required this.session, this.onOpen});
  final AccountSession session;
  final VoidCallback? onOpen;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = session;
    final channels = s.buffers.values.where((b) => b.isChannel && b.joined).toList()..sort((a, b) => a.name.compareTo(b.name));
    void open(String name) {
      app.select(s.info.id, name);
      onOpen?.call();
    }

    final sel = app.selectedBuffer.toLowerCase();
    final by = s.guest?.by;
    return PanelCard(
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 16, 16, 6),
          child: Text(l10n.guestPlaces, style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w700)),
        ),
        Expanded(
          child: ListView(padding: const EdgeInsets.symmetric(vertical: 4), children: [
            if (s.guest!.home) _Place(icon: Icons.home_outlined, title: l10n.guestHome, selected: sel == '~home', onTap: () => open('~home')),
            for (final b in channels)
              b.voiceRoom
                  ? VoiceRoomTile(session: s, buffer: b, selected: sel == b.name.toLowerCase(), onOpen: () => open(b.name))
                  : ChannelTile(buffer: b, selected: sel == b.name.toLowerCase(), onTap: () => open(b.name)),
            if (guestPlays(s))
              _Place(
                icon: Icons.sports_esports_outlined,
                title: l10n.guestTables,
                selected: sel == '~games' || (channels.isEmpty && !s.guest!.home),
                end: openTables(s).isEmpty ? null : '${openTables(s).length}',
                onTap: () => open('~games'),
              ),
            if (guestLocked(s).isNotEmpty) ...[
              Padding(padding: const EdgeInsets.fromLTRB(20, 16, 20, 6), child: Text(l10n.guestLocked, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted))),
              for (final x in guestLocked(s)) GuestLockedTile(session: s, channel: x),
            ],
          ]),
        ),
        if (by != null) Padding(padding: const EdgeInsets.all(14), child: Text(l10n.guestCalledBy(by), style: TextStyle(color: MagnupColors.muted, fontSize: 12.5))),
        const VoiceBar(),
      ]),
    );
  }
}

/// A page in the list: home, the tables. Drawn as the channels around it are.
class _Place extends StatelessWidget {
  const _Place({required this.icon, required this.title, required this.selected, required this.onTap, this.end});
  final IconData icon;
  final String title;
  final bool selected;
  final String? end;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1),
        child: Material(
          color: selected ? MagnupColors.accent.withValues(alpha: 0.16) : Colors.transparent,
          borderRadius: BorderRadius.circular(8),
          child: InkWell(
            borderRadius: BorderRadius.circular(8),
            onTap: onTap,
            child: Semantics(
              button: true,
              selected: selected,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                child: Row(children: [
                  Icon(icon, size: 18, color: selected ? MagnupColors.accent : MagnupColors.muted),
                  const SizedBox(width: 12),
                  Expanded(child: Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 14, fontWeight: selected ? FontWeight.w700 : FontWeight.w400))),
                  if (end != null) Text(end!, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                ]),
              ),
            ),
          ),
        ),
      );
}

class _GuestTables extends StatelessWidget {
  const _GuestTables({required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final s = session;
    final tables = openTables(s);
    final place = _guestTablePlace(s);
    final make = place != null;
    // One scroll for all of it: with large text the heading alone fills a small phone.
    return ListView(padding: const EdgeInsets.fromLTRB(14, 14, 14, 20), children: [
      Wrap(alignment: WrapAlignment.spaceBetween, crossAxisAlignment: WrapCrossAlignment.center, spacing: 12, runSpacing: 8, children: [
        Padding(padding: const EdgeInsets.symmetric(horizontal: 4), child: Text(l10n.guestTables, style: const TextStyle(fontSize: 19, fontWeight: FontWeight.w800))),
        if (make) FilledButton.icon(onPressed: () => showCreateTable(context, s.info.id, place: place), icon: const Icon(Icons.add_rounded, size: 18), label: Text(l10n.gOpenTable)),
      ]),
      const SizedBox(height: 14),
      if (tables.isEmpty)
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 48, horizontal: 12),
          child: Column(children: [
            Icon(Icons.chair_alt_outlined, size: 44, color: MagnupColors.muted),
            const SizedBox(height: 12),
            Text(l10n.gNoOpenTables, textAlign: TextAlign.center, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w700)),
            const SizedBox(height: 6),
            Text(make ? l10n.guestFirstTable : l10n.guestNoTables, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted, height: 1.4)),
          ]),
        )
      else
        for (final t in tables) TableTile(accountId: s.info.id, t: t),
    ]);
  }
}

/// Called to one table: its place at the table, and the way back to it.
class _GuestTable extends StatelessWidget {
  const _GuestTable({required this.session, required this.id});
  final AccountSession session;
  final int id;

  @override
  Widget build(BuildContext context) {
    final s = session;
    final t = s.tables[id];
    if (t == null) return EmptyPage(icon: Icons.sports_esports_outlined, title: l10n.guestTableLoading, text: l10n.guestTableLoadingText);
    final seats = (t['seats'] as List<dynamic>? ?? const []).cast<String?>();
    final mine = usersOf(t).contains(s.nick);
    // While a game is on, a computer's place (5.3).
    final free = s.guest!.allows('play') && (t['status'] == 'waiting' ? seats.contains(null) : t['status'] == 'playing' && botsOf(t).contains(true));
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(24),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 420),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Container(
              width: 76,
              height: 76,
              alignment: Alignment.center,
              decoration: BoxDecoration(color: MagnupColors.accent.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(20)),
              child: gameIconWidget(t['kind'] as String? ?? '', size: 34, color: MagnupColors.accent),
            ),
            const SizedBox(height: 16),
            Text(gameName(t), textAlign: TextAlign.center, style: const TextStyle(fontSize: 21, fontWeight: FontWeight.w800)),
            const SizedBox(height: 6),
            Text(
              seats.whereType<String>().join(', '),
              textAlign: TextAlign.center,
              style: TextStyle(color: MagnupColors.muted),
            ),
            const SizedBox(height: 4),
            Text(l10n.guestCasual, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
            const SizedBox(height: 22),
            SizedBox(
              width: double.infinity,
              child: FilledButton(
                key: const Key('guestSit'),
                style: FilledButton.styleFrom(padding: const EdgeInsets.symmetric(vertical: 15)),
                onPressed: () => !mine && free ? joinTable(context, s.info.id, id) : openGame(context, s.info.id, id),
                child: Text(mine ? l10n.gBackToTable : (free ? l10n.gSit : l10n.gWatch)),
              ),
            ),
          ]),
        ),
      ),
    );
  }
}

/// An account of one's own: what was written as a guest stays with it.
Future<void> showGuestRegister(BuildContext context, AccountSession s) => showDialog<void>(context: context, builder: (_) => _GuestRegister(session: s));

class _GuestRegister extends StatefulWidget {
  const _GuestRegister({required this.session});
  final AccountSession session;

  @override
  State<_GuestRegister> createState() => _GuestRegisterState();
}

class _GuestRegisterState extends State<_GuestRegister> {
  final _user = TextEditingController(), _email = TextEditingController(), _password = TextEditingController(), _code = TextEditingController();
  bool _busy = false, _verify = false;
  String? _error;

  @override
  void dispose() {
    for (final c in [_user, _email, _password, _code]) {
      c.dispose();
    }
    super.dispose();
  }

  Future<void> _go() async {
    final app = AppScope.of(context);
    final id = widget.session.info.id;
    setState(() {
      _busy = true;
      _error = null;
    });
    final err = _verify
        ? await app.guestVerify(id, _user.text.trim(), _code.text.trim())
        : await app.guestRegister(id, username: _user.text.trim(), email: _email.text.trim(), password: _password.text);
    if (!mounted) return;
    if (err == null && (_verify || widget.session.guest == null)) {
      Navigator.of(context).pop();
      return;
    }
    setState(() {
      _busy = false;
      _error = err;
      if (err == null) _verify = true;
    });
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(_verify ? l10n.loginVerifyTitle : l10n.guestMakeAccount),
        scrollable: true,
        content: SizedBox(
          width: 380,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Text(_verify ? l10n.loginCodeSent(_email.text.trim()) : l10n.guestAccountText, style: TextStyle(color: MagnupColors.muted, height: 1.4)),
            const SizedBox(height: 16),
            if (_verify)
              TextField(controller: _code, autofocus: true, keyboardType: TextInputType.number, enabled: !_busy, onSubmitted: (_) => _go(), decoration: InputDecoration(labelText: l10n.loginCode))
            else ...[
              TextField(controller: _user, autofocus: true, enabled: !_busy, decoration: InputDecoration(labelText: l10n.purgeUsername, hintText: l10n.loginUsernameHint)),
              const SizedBox(height: 12),
              TextField(controller: _email, enabled: !_busy, keyboardType: TextInputType.emailAddress, decoration: InputDecoration(labelText: l10n.loginEmail, hintText: l10n.loginEmailHint)),
              const SizedBox(height: 12),
              TextField(controller: _password, enabled: !_busy, obscureText: true, onSubmitted: (_) => _go(), decoration: InputDecoration(labelText: l10n.srvSaslPassword, hintText: l10n.loginPwHint)),
            ],
            if (_error != null) Padding(padding: const EdgeInsets.only(top: 12), child: Text(_error!, style: TextStyle(color: MagnupColors.danger, fontSize: 13))),
          ]),
        ),
        actions: [
          TextButton(onPressed: _busy ? null : () => Navigator.of(context).pop(), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: _busy ? null : _go, child: Text(_busy ? l10n.loginWait : (_verify ? l10n.loginVerify : l10n.loginSignUp))),
        ],
      );
}

// ------------------------------------------------------------------ for members

/// Can I call guests into this channel?
bool canCallGuest(AccountSession s, Buffer b) =>
    s.isMagnup && s.guest == null && s.mayCallGuests && b.isChannel && b.joined && b.e2eeChannel == null && b.kind != 'ptt';

/// Someone at the door of this channel, for those who may let them in.
class GuestDoorBanner extends StatelessWidget {
  const GuestDoorBanner({super.key, required this.session, required this.buffer});
  final AccountSession session;
  final Buffer buffer;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final here = session.guestsWaiting.where((g) => (g['places'] as List<dynamic>? ?? const []).any((p) => '$p'.toLowerCase() == buffer.name.toLowerCase())).toList();
    if (here.isEmpty) return const SizedBox.shrink();
    Future<void> act(String what, Map<String, dynamic> g) async {
      final err = await app.guestDecide(session.info.id, what, (g['id'] as num).toInt());
      if (err != null && context.mounted) _say(context, err);
    }

    return Column(mainAxisSize: MainAxisSize.min, children: [
      for (final g in here)
        Container(
          width: double.infinity,
          margin: const EdgeInsets.fromLTRB(12, 10, 12, 0),
          padding: const EdgeInsetsDirectional.fromSTEB(14, 8, 8, 8),
          decoration: BoxDecoration(color: MagnupColors.warning.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.warning.withValues(alpha: 0.45))),
          child: Wrap(alignment: WrapAlignment.spaceBetween, crossAxisAlignment: WrapCrossAlignment.center, spacing: 10, runSpacing: 4, children: [
            Row(mainAxisSize: MainAxisSize.min, children: [
              Icon(Icons.door_front_door_outlined, size: 19, color: MagnupColors.warning),
              const SizedBox(width: 10),
              Flexible(child: Text(l10n.guestAtDoor('${g['name']}'), style: const TextStyle(fontWeight: FontWeight.w600))),
            ]),
            Wrap(spacing: 6, children: [
              TextButton(onPressed: () => act('refuse', g), child: Text(l10n.guestRefuse)),
              FilledButton(key: Key('admit-${g['id']}'), onPressed: () => act('admit', g), child: Text(l10n.guestAdmit)),
            ]),
          ]),
        ),
    ]);
  }
}

/// "A guest is here": everyone in the channel knows someone from outside is reading.
class GuestsHereChip extends StatelessWidget {
  const GuestsHereChip({super.key, required this.session, required this.buffer});
  final AccountSession session;
  final Buffer buffer;

  @override
  Widget build(BuildContext context) {
    final here = buffer.members.where((m) => isGuestName(m.nick)).toList();
    if (here.isEmpty) return const SizedBox.shrink();
    return Padding(
      padding: const EdgeInsetsDirectional.only(start: 8),
      child: Tooltip(
        message: '${l10n.guestHereTip}\n${here.take(10).map((m) => shownName(m.nick)).join(', ')}',
        child: InkWell(
          borderRadius: BorderRadius.circular(8),
          onTap: () => _show(context, here),
          child: Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
            decoration: BoxDecoration(color: MagnupColors.warning.withValues(alpha: 0.16), borderRadius: BorderRadius.circular(8)),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              Icon(Icons.person_pin_circle_outlined, size: 14, color: MagnupColors.warning),
              const SizedBox(width: 4),
              Flexible(child: Text(l10n.guestHere(here.length), overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.warning, fontSize: 12, fontWeight: FontWeight.w700))),
            ]),
          ),
        ),
      ),
    );
  }

  void _show(BuildContext context, List<Member> here) => showDialog<void>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Text(l10n.guestHereTitle),
          scrollable: true,
          content: SizedBox(
            width: 380,
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              Text(l10n.guestHereTip, style: TextStyle(color: MagnupColors.muted)),
              const SizedBox(height: 10),
              for (final m in here)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 4),
                  child: Row(children: [
                    NickAvatar(nick: m.nick, size: 28),
                    const SizedBox(width: 10),
                    Expanded(child: Text(shownName(m.nick), overflow: TextOverflow.ellipsis)),
                    if (guestOf(session, m.nick) != null)
                      TextButton(
                        onPressed: () async {
                          Navigator.pop(ctx);
                          await removeGuest(context, session, m.nick);
                        },
                        child: Text(l10n.guestRemove, style: TextStyle(color: MagnupColors.danger)),
                      ),
                  ]),
                ),
            ]),
          ),
          actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonClose))],
        ),
      );
}

/// The guest behind a username, when I may decide about them.
Map<String, dynamic>? guestOf(AccountSession s, String user) => s.guestsInside.where((g) => '${g['user']}'.toLowerCase() == user.toLowerCase()).firstOrNull;

/// Asks, then removes a guest; with a ban nobody comes in from their address for a day.
Future<void> removeGuest(BuildContext context, AccountSession s, String user) async {
  final app = AppScope.of(context);
  final g = guestOf(s, user);
  if (g == null) return;
  final ban = await showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(l10n.guestRemoveQ(shownName(user))),
      scrollable: true,
      content: Text(l10n.guestRemoveText),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
        TextButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.guestRemoveBan, style: TextStyle(color: MagnupColors.danger))),
        FilledButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.guestRemove)),
      ],
    ),
  );
  if (ban == null) return;
  final err = await app.guestDecide(s.info.id, 'remove', (g['id'] as num).toInt(), ban: ban);
  if (context.mounted) _say(context, err ?? l10n.guestRemoved(shownName(user)));
}

/// The menu on a guest's name: no profile, private message or call.
Future<void> showGuestMenu(BuildContext context, AccountSession s, String nick, Offset position, {required VoidCallback? onKick}) async {
  final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
  final mine = guestOf(s, nick) != null;
  final pick = await showMenu<String>(
    context: context,
    color: MagnupColors.panel2,
    position: RelativeRect.fromRect(position & const Size(1, 1), Offset.zero & overlay.size),
    items: [
      PopupMenuItem(
        enabled: false,
        height: 40,
        child: Row(children: [
          NickAvatar(nick: nick, size: 24),
          const SizedBox(width: 10),
          Flexible(child: Text(shownName(nick), overflow: TextOverflow.ellipsis, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text))),
          const SizedBox(width: 6),
          const GuestTag(),
        ]),
      ),
      PopupMenuItem(enabled: false, height: 34, child: Text(l10n.guestMenuText, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5))),
      if (mine || onKick != null)
        PopupMenuItem(
          value: 'remove',
          child: Row(children: [Icon(Icons.logout, size: 18, color: MagnupColors.danger), const SizedBox(width: 12), Flexible(child: Text(l10n.guestRemove, style: TextStyle(color: MagnupColors.danger)))]),
        ),
    ],
  );
  if (pick != 'remove' || !context.mounted) return;
  if (mine) {
    await removeGuest(context, s, nick);
  } else {
    onKick?.call();
  }
}

/// "Call a guest": an invitation for one person or a link for several, into a channel or to
/// a game table.
Future<void> showCallGuest(BuildContext context, AccountSession s, {String? channel, int? table}) =>
    showDialog<void>(context: context, builder: (_) => _CallGuest(session: s, channel: channel, table: table));

class _CallGuest extends StatefulWidget {
  const _CallGuest({required this.session, this.channel, this.table});
  final AccountSession session;
  final String? channel;
  final int? table;

  @override
  State<_CallGuest> createState() => _CallGuestState();
}

class _CallGuestState extends State<_CallGuest> {
  final _name = TextEditingController(), _email = TextEditingController();
  Map<String, dynamic>? _o;
  List<Map<String, dynamic>> _links = [];
  String _kind = 'link';
  int _hours = 24, _uses = 20;
  bool _approve = true, _busy = false, _more = false;
  final Map<String, bool> _can = {};
  String? _error, _url;
  bool? _mailed;

  AccountSession get s => widget.session;
  bool get _table => widget.table != null;

  static const _things = ['write', 'voice', 'speak', 'video', 'screen', 'files', 'links', 'play', 'watch', 'tables', 'home', 'shop', 'events', 'people', 'read', 'cards', 'history'];

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _load());
  }

  @override
  void dispose() {
    _name.dispose();
    _email.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final app = AppScope.of(context);
    final r = await app.mreq(s.info.id, 'guest.options');
    if (!mounted) return;
    if (!r.ok || r.r['may'] != true) {
      setState(() => _error = r.ok ? l10n.guestMayNot : r.message);
      return;
    }
    setState(() {
      _o = r.r;
      _kind = r.r['links'] == true ? 'link' : 'invite';
      _hours = (r.r['hours'] as num).toInt().clamp(1, 24);
      _uses = (r.r['uses'] as num).toInt().clamp(1, 20);
      _approve = r.r['approve'] == true;
    });
    await _reload();
  }

  Future<void> _reload() async {
    final r = await AppScope.of(context).mreq(s.info.id, 'guest.links');
    if (!mounted || !r.ok) return;
    setState(() => _links = [
          for (final l in (r.r['links'] as List<dynamic>? ?? const []))
            if ((l as Map)['live'] == true && (_table ? l['table'] == widget.table : '${l['channel']}'.toLowerCase() == widget.channel?.toLowerCase())) l.cast<String, dynamic>(),
        ]);
  }

  Future<void> _create() async {
    final app = AppScope.of(context);
    setState(() {
      _busy = true;
      _error = null;
    });
    final r = await app.mreq(s.info.id, 'guest.link.create', {
      'kind': _kind,
      if (_table) 'table': widget.table else 'channel': widget.channel,
      if (_kind == 'invite') ...{'name': _name.text.trim(), if (_email.text.trim().isNotEmpty) 'email': _email.text.trim()},
      'hours': _hours,
      if (_kind == 'link') 'uses': _uses,
      'approve': _approve,
      if (_can.isNotEmpty) 'can': _can,
    });
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = r.ok ? null : r.message;
      _url = r.ok ? r.r['url'] as String? : null;
      _mailed = r.r['mailed'] as bool?;
    });
    if (r.ok) await _reload();
  }

  Future<void> _revoke(Map<String, dynamic> l) async {
    final app = AppScope.of(context);
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.guestRevokeQ),
        scrollable: true,
        content: Text(l10n.guestRevokeText),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger, foregroundColor: Colors.white), onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.guestRevoke)),
        ],
      ),
    );
    if (ok != true) return;
    final r = await app.mreq(s.info.id, 'guest.link.revoke', {'id': l['id']});
    if (!mounted) return;
    if (!r.ok) _say(context, r.message);
    await _reload();
  }

  String _hoursText(int h) => h < 24 ? l10n.guestHours(h) : l10n.guestDays(h ~/ 24);

  @override
  Widget build(BuildContext context) {
    final o = _o;
    final place = _table ? l10n.guestAtTable : (widget.channel ?? '');
    return AlertDialog(
      title: Text(l10n.guestCall),
      scrollable: true,
      content: SizedBox(
        width: 440,
        child: o == null
            ? (_error == null ? const Center(heightFactor: 2, child: CircularProgressIndicator()) : Text(_error!, style: TextStyle(color: MagnupColors.danger)))
            : _url != null
                ? _done(context)
                : _form(o, place),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(l10n.commonClose)),
        if (o != null && _url == null) FilledButton(key: const Key('guestCreate'), onPressed: _busy ? null : _create, child: Text(_busy ? l10n.loginWait : (_kind == 'invite' ? l10n.guestMakeInvite : l10n.guestMakeLink))),
        if (_url != null) FilledButton(onPressed: () => setState(() => _url = null), child: Text(l10n.guestAnother)),
      ],
    );
  }

  Widget _form(Map<String, dynamic> o, String place) {
    final muted = TextStyle(color: MagnupColors.muted, fontSize: 12.5, height: 1.4);
    final top = (o['hours'] as num).toInt(), most = (o['uses'] as num).toInt();
    final hours = ({1, 4, 24, 72, 168, 720}.where((h) => h <= top).toSet()..add(top)).toList()..sort();
    if (!hours.contains(_hours)) _hours = hours.last;
    final uses = ({5, 10, 20, 50, 100}.where((n) => n <= most).toSet()..add(most)).toList()..sort();
    if (!uses.contains(_uses)) _uses = uses.last;
    final ceiling = (o['can'] as Map).cast<String, dynamic>();
    // At a table only what is done there; in a channel all of it.
    final things = _things.where((k) => ceiling[k] == true && (!_table || const {'voice', 'speak', 'watch'}.contains(k))).toList();
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Text(_table ? l10n.guestTableIntro : l10n.guestIntro(place), style: TextStyle(color: MagnupColors.muted, height: 1.45)),
      const SizedBox(height: 16),
      if (o['invites'] == true && o['links'] == true)
        SegmentedButton<String>(
          showSelectedIcon: false,
          segments: [
            ButtonSegment(value: 'link', icon: const Icon(Icons.link_rounded, size: 18), label: Text(l10n.guestKindLink)),
            ButtonSegment(value: 'invite', icon: const Icon(Icons.person_outline_rounded, size: 18), label: Text(l10n.guestKindInvite)),
          ],
          selected: {_kind},
          onSelectionChanged: (v) => setState(() => _kind = v.first),
        ),
      const SizedBox(height: 8),
      Text(_kind == 'invite' ? l10n.guestInviteHelp : l10n.guestLinkHelp, style: muted),
      const SizedBox(height: 14),
      if (_kind == 'invite') ...[
        TextField(controller: _name, maxLength: 24, decoration: InputDecoration(labelText: l10n.guestTheirName, counterText: '')),
        if (o['mail'] == true) ...[
          const SizedBox(height: 12),
          TextField(controller: _email, keyboardType: TextInputType.emailAddress, decoration: InputDecoration(labelText: l10n.guestTheirMail, helperText: l10n.guestMailHelp, helperMaxLines: 2)),
        ],
        const SizedBox(height: 14),
      ],
      Row(children: [
        Expanded(
          child: DropdownButtonFormField<int>(
            isExpanded: true,
            initialValue: _hours,
            decoration: InputDecoration(labelText: l10n.guestValid),
            items: [for (final h in hours) DropdownMenuItem(value: h, child: Text(_hoursText(h)))],
            onChanged: (v) => setState(() => _hours = v ?? _hours),
          ),
        ),
        if (_kind == 'link') ...[
          const SizedBox(width: 12),
          Expanded(
            child: DropdownButtonFormField<int>(
              isExpanded: true,
              initialValue: _uses,
              decoration: InputDecoration(labelText: l10n.guestMost),
              items: [for (final n in uses) DropdownMenuItem(value: n, child: Text(l10n.guestPeople(n)))],
              onChanged: (v) => setState(() => _uses = v ?? _uses),
            ),
          ),
        ],
      ]),
      if (!_table)
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          title: Text(l10n.guestApprove, style: const TextStyle(fontSize: 14.5)),
          subtitle: Text(o['approve'] == true ? l10n.guestApproveFixed : l10n.guestApproveHelp, style: muted),
          value: _approve,
          onChanged: o['approve'] == true ? null : (v) => setState(() => _approve = v),
        )
      else
        Padding(padding: const EdgeInsets.only(top: 12), child: Text(l10n.guestCasualHost, style: muted)),
      if (things.isNotEmpty) ...[
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: TextButton.icon(onPressed: () => setState(() => _more = !_more), icon: Icon(_more ? Icons.expand_less : Icons.expand_more, size: 20), label: Text(l10n.guestWhat)),
        ),
        if (_more)
          for (final k in things)
            CheckboxListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              controlAffinity: ListTileControlAffinity.leading,
              title: Text(guestCanText(k), style: const TextStyle(fontSize: 14)),
              value: _can[k] ?? true,
              onChanged: (v) => setState(() => v == true ? _can.remove(k) : _can[k] = false),
            ),
      ],
      if (_error != null) Padding(padding: const EdgeInsets.only(top: 10), child: Text(_error!, style: TextStyle(color: MagnupColors.danger, fontSize: 13))),
      if (_links.isNotEmpty) ...[
        const Divider(height: 28),
        Text(l10n.guestMyLinks, style: const TextStyle(fontWeight: FontWeight.w700)),
        for (final l in _links)
          ListTile(
            dense: true,
            contentPadding: EdgeInsets.zero,
            title: Text(l['kind'] == 'invite' ? (('${l['name']}').isEmpty ? l10n.guestKindInvite : '${l['name']}') : l10n.guestKindLink),
            subtitle: Text(l10n.guestLinkState((l['uses'] as num).toInt(), (l['max_uses'] as num).toInt(), _until((l['expires'] as num).toInt())), style: muted),
            trailing: TextButton(onPressed: () => _revoke(l), child: Text(l10n.guestRevoke, style: TextStyle(color: MagnupColors.danger))),
          ),
      ],
    ]);
  }

  static String _until(int ms) {
    final d = DateTime.fromMillisecondsSinceEpoch(ms);
    String two(int n) => n.toString().padLeft(2, '0');
    return '${two(d.day)}.${two(d.month)} ${two(d.hour)}:${two(d.minute)}';
  }

  Widget _done(BuildContext context) => Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(_kind == 'invite' ? l10n.guestInviteReady : l10n.guestLinkReady, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15.5)),
        const SizedBox(height: 6),
        Text(_mailed == true ? l10n.guestMailed(_email.text.trim()) : (_mailed == false ? l10n.guestNotMailed : l10n.guestCopyNow), style: TextStyle(color: MagnupColors.muted, height: 1.4)),
        const SizedBox(height: 14),
        Container(
          padding: const EdgeInsetsDirectional.fromSTEB(12, 6, 4, 6),
          decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border)),
          child: Row(children: [
            Expanded(child: SelectableText(_url!, maxLines: 2, style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 12.5))),
            IconButton(
              tooltip: l10n.commonCopy,
              icon: const Icon(Icons.copy_rounded, size: 19),
              onPressed: () async {
                await Clipboard.setData(ClipboardData(text: _url!));
                if (context.mounted) _say(context, l10n.guestCopied);
              },
            ),
          ]),
        ),
        const SizedBox(height: 16),
        Center(
          child: Container(
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(color: Colors.white, borderRadius: BorderRadius.circular(12)),
            child: Semantics(
              label: l10n.guestQr,
              image: true,
              child: CustomPaint(size: const Size.square(168), painter: QrPainter(data: _url!, version: QrVersions.auto, errorCorrectionLevel: QrErrorCorrectLevel.L, gapless: true)),
            ),
          ),
        ),
      ]);
}

String guestCanText(String k) => switch (k) {
      'write' => l10n.guestCanWrite,
      'voice' => l10n.guestCanVoice,
      'speak' => l10n.guestCanSpeak,
      'video' => l10n.guestCanVideo,
      'screen' => l10n.guestCanScreen,
      'files' => l10n.guestCanFiles,
      'links' => l10n.guestCanLinks,
      'play' => l10n.guestCanPlay,
      'watch' => l10n.guestCanWatch,
      'tables' => l10n.guestCanTables,
      'home' => l10n.guestCanHome,
      'shop' => l10n.guestCanShop,
      'read' => l10n.guestCanRead,
      'people' => l10n.guestCanPeople,
      'cards' => l10n.guestCanCards,
      'events' => l10n.guestCanEvents,
      _ => l10n.guestCanHistory,
    };
