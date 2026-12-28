// Main screen, laid out like the mockup:
// top bar / icon rail | Sunucularım | chat | video room + members.
// Narrower windows move panels into drawers.

import 'package:flutter/material.dart';

import 'package:flutter/services.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'brand.dart';
import 'quick_switcher.dart';
import 'buffer_list.dart';
import 'channel_list_dialog.dart';
import 'chat_view.dart';
import 'member_list.dart';
import 'scope.dart';
import 'whats_new.dart';
import 'server_tour.dart';
import 'search_panel.dart';
import 'thread_panel.dart';
import 'magnup_ui.dart';
import 'server_dialog.dart';
import 'settings_page.dart';
import 'server_rail.dart';
import 'theme.dart';
import 'voice_ui.dart';
import 'top_bar.dart';
import '../l10n/l10n.dart';
import 'guest_ui.dart';
import 'table_link.dart';
import 'mic_permission.dart';

class HomePage extends StatefulWidget {
  const HomePage({super.key});

  @override
  State<HomePage> createState() => _HomePageState();
}

class _HomePageState extends State<HomePage> {
  static const _gap = 12.0;
  int _seenListSerial = 0;
  bool _listOpen = false;

  /// A `/list` typed in the message box opens the channel list window when its result arrives.
  void _maybeOpenChannelList(BuildContext context) {
    final app = AppScope.of(context);
    if (app.channelListSerial == _seenListSerial) return;
    _seenListSerial = app.channelListSerial;
    final id = app.channelListAccount;
    if (_listOpen || app.channelListDialogOpen || id == null) return;
    if (_busyWithCall(app)) {
      // Asked during a call: open it once the call is over.
      _seenListSerial = -1;
      return;
    }
    WidgetsBinding.instance.addPostFrameCallback((_) async {
      if (!mounted || _listOpen || app.channelListDialogOpen) return;
      _listOpen = true;
      await showChannelListDialog(this.context, id);
      _listOpen = false;
    });
  }

  bool _tourOpen = false;

  /// Ringing or talking: nothing opens on its own over the call.
  bool _busyWithCall(AppState app) => app.call != null || app.voice.inCall;

  /// The first visit to a Magnup server shows its tour (karar 0041).
  void _maybeOpenTour(AppState app) {
    final id = app.tourFor;
    if (id == null || _tourOpen || app.sessions[id]?.state != ConnState.connected) return;
    // A call comes first: the tour waits until it is over (it would cover the call).
    if (_busyWithCall(app)) return;
    _tourOpen = true;
    WidgetsBinding.instance.addPostFrameCallback((_) async {
      if (!mounted) return;
      if (app.selectedAccount != id) app.select(id, '');
      await showServerTour(context, id);
      _tourOpen = false;
    });
  }

  bool _whatsNewChecked = false;

  /// After an update, once: "What's new" (4.2).
  void _maybeWhatsNew(AppState app) {
    if (_whatsNewChecked || app.version.isEmpty || app.showOnboarding || app.current?.guest != null || (app.current?.authRequired ?? false) || _tourOpen || _busyWithCall(app)) return;
    _whatsNewChecked = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) maybeShowWhatsNew(context, app);
    });
  }

  /// Opened with a game table's link (5.3): with an account, straight to the seat.
  void _maybeTable(AppState app) {
    final key = app.pendingTable, s = app.current;
    if (key == null || s == null || !s.isMagnup || s.authRequired || s.guest != null || s.nick == null || s.state != ConnState.connected) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || app.pendingTable != key) return;
      app.dropTableLink();
      openTableLink(context, s.info.id, key);
    });
  }

  bool _micOpen = false;

  /// Android (5.3.1): once after the first login, the microphone's permission; and whenever
  /// it was refused, how to allow it.
  void _maybeMic(AppState app) {
    if (!app.isPhone || _micOpen) return;
    final s = app.current;
    final first = !app.micAsked && s != null && s.isMagnup && !s.authRequired && s.guest == null && s.nick != null && s.state == ConnState.connected && !app.showOnboarding;
    if (!app.micRefused && !first) return;
    _micOpen = true;
    WidgetsBinding.instance.addPostFrameCallback((_) async {
      try {
        if (!mounted) return;
        if (app.micRefused) {
          app.micRefused = false;
          await showMicRefused(context, app);
          return;
        }
        // The tour, "What's new" or a call come first; asked after them.
        await Future<void>.delayed(const Duration(milliseconds: 1200));
        if (!mounted || app.micAsked || app.micRefused || _tourOpen || app.tourFor != null || _busyWithCall(app) || ModalRoute.of(context)?.isCurrent != true) return;
        final granted = await app.mobile.micGranted();
        if (!mounted) return;
        app.micQuestionAsked();
        if (!granted) await showMicQuestion(context, app);
      } finally {
        _micOpen = false;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    _maybeOpenChannelList(context);
    _maybeOpenTour(app);
    _maybeWhatsNew(app);
    _maybeTable(app);
    _maybeMic(app);
    if (app.sessions.isEmpty) return const _Welcome();
    final visiting = app.current?.guest != null;
    // Someone who came with a guest link sees the door, not an empty app around it.
    final here = app.current;
    if (here != null && here.isMagnup && here.authRequired && (app.pendingGuest != null || app.pendingTable != null || here.guestWait != null)) {
      return Scaffold(body: SafeArea(child: MagnupAuthPanel(key: ValueKey('door-${here.info.id}'), session: here)));
    }

    // Ctrl+K anywhere on the main screen opens the quick switcher.
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.keyK, control: true): () => visiting ? null : showQuickSwitcher(context),
        const SingleActivator(LogicalKeyboardKey.keyK, meta: true): () => visiting ? null : showQuickSwitcher(context),
        // Ctrl+F: server-wide message search on Magnup servers.
        const SingleActivator(LogicalKeyboardKey.keyF, control: true): () {
          if ((app.current?.isMagnup ?? false) && !visiting) app.toggleSearch(true);
        },
      },
      // A call on a phone turned on its side covers the app (its bars would leave the call a
      // strip); the page under it stays built, so nothing typed is lost.
      child: Stack(children: [
        if (visiting) GuestPage(key: ValueKey('guest-${app.current!.info.id}'), session: app.current!) else _layout(context, app),
        if (VoiceRoomPanel.fillsScreen(context, app))
          Positioned.fill(
            child: Material(
              color: const Color(0xFF090D18),
              child: SafeArea(
                child: Column(children: [
                  Expanded(
                    child: VoiceRoomPanel(
                      session: app.current!,
                      buffer: app.currentBuffer!,
                      callRoom: VoiceRoomPanel.callIn(app, app.current!, app.currentBuffer!) ? app.voice.room : null,
                    ),
                  ),
                  const SizedBox(height: 4),
                ]),
              ),
            ),
          ),
      ]),
    );
  }

  Widget _layout(BuildContext context, AppState app) {
    return LayoutBuilder(builder: (context, c) {
      final buffer = app.currentBuffer;
      final channel = buffer != null && buffer.isChannel;
      final searching = app.searchOpen && (app.current?.isMagnup ?? false) && !(app.current?.authRequired ?? false);
      final thread = app.openThread != null && app.openThread!.accountId == app.selectedAccount;
      final w = c.maxWidth;

      if (w >= 1250) {
        return Scaffold(
          // Android draws under the status bar (edge to edge): keep the top bar below it.
          body: SafeArea(bottom: false, child: Column(children: [
            const TopBar(),
            Expanded(
              child: Row(children: [
                const ServerRail(),
                Expanded(
                  child: Padding(
                    padding: const EdgeInsetsDirectional.fromSTEB(4, _gap, _gap, _gap),
                    child: Row(children: [
                      const SizedBox(width: 280, child: BufferList()),
                      const SizedBox(width: _gap),
                      const Expanded(child: ChatView()),
                      if (thread) ...[
                        const SizedBox(width: _gap),
                        const SizedBox(width: 420, child: ThreadPanel()),
                      ] else if (searching) ...[
                        const SizedBox(width: _gap),
                        const SizedBox(width: 380, child: SearchPanel()),
                      ] else if (channel) ...[
                        const SizedBox(width: _gap),
                        SizedBox(
                          width: app.classic ? 230 : 330,
                          child: const MemberList(),
                        ),
                      ],
                    ]),
                  ),
                ),
              ]),
            ),
          ])),
        );
      }

      if (w >= 800) {
        return Scaffold(
          endDrawer: channel
              ? Drawer(width: 320, backgroundColor: MagnupColors.bg, child: const Padding(padding: const EdgeInsets.all(8), child: const MemberList()))
              : null,
          body: SafeArea(bottom: false, child: Column(children: [
            TopBar(compact: w < 1100),
            Expanded(
              child: Row(children: [
                const ServerRail(),
                Expanded(
                  child: Padding(
                    padding: const EdgeInsetsDirectional.fromSTEB(4, _gap, _gap, _gap),
                    child: Row(children: [
                      // With a thread or the search open on a narrow window, the channel
                      // list makes room for them (it stays in the server rail's reach).
                      if (!((thread || searching) && w < 1100)) ...[
                        const SizedBox(width: 260, child: BufferList()),
                        const SizedBox(width: _gap),
                      ],
                      Expanded(child: ChatView(showMembersButton: channel)),
                      if (thread) ...[
                        const SizedBox(width: _gap),
                        const SizedBox(width: 380, child: ThreadPanel()),
                      ] else if (searching) ...[
                        const SizedBox(width: _gap),
                        const SizedBox(width: 340, child: SearchPanel()),
                      ],
                    ]),
                  ),
                ),
              ]),
            ),
          ])),
        );
      }

      // Phones and narrow windows (karar 0040): one pane at a time. The drawer holds the
      // server rail and the channel list, members open from the right; a thread or the
      // search takes the whole screen and the back button closes it.
      final phone = w < 600;
      final drawerW = (w * 0.88).clamp(280.0, 380.0);
      final Widget main = thread
          ? const ThreadPanel()
          : searching
              ? const SearchPanel()
              : ChatView(showMembersButton: channel);
      return PopScope(
        canPop: !thread && !searching,
        onPopInvokedWithResult: (didPop, _) {
          if (didPop) return;
          if (thread) {
            app.closeThread();
          } else if (searching) {
            app.toggleSearch(false);
          }
        },
        child: Scaffold(
          drawer: Drawer(
            width: drawerW,
            backgroundColor: MagnupColors.bg,
            shape: const RoundedRectangleBorder(),
            child: SafeArea(
              child: Column(children: [
                const Expanded(
                  child: Row(children: [
                    ServerRail(),
                    Expanded(
                      child: Padding(
                        padding: EdgeInsetsDirectional.fromSTEB(2, 8, 8, 8),
                        child: BufferList(closeDrawerOnSelect: true),
                      ),
                    ),
                  ]),
                ),
                // Phones have no top bar: you and your status live here; the bell is in the
                // header of every window (karar 0054), so it is not repeated here.
                if (phone && app.current != null)
                  Container(
                    padding: const EdgeInsetsDirectional.fromSTEB(14, 8, 8, 8),
                    decoration: BoxDecoration(border: Border(top: BorderSide(color: MagnupColors.border))),
                    child: const Row(children: [
                      Expanded(child: ProfileMenu(showName: true)),
                    ]),
                  ),
              ]),
            ),
          ),
          endDrawer: channel && !thread && !searching
              ? Drawer(
                  width: drawerW,
                  backgroundColor: MagnupColors.bg,
                  shape: const RoundedRectangleBorder(),
                  child: const SafeArea(child: Padding(padding: EdgeInsets.all(8), child: MemberList())),
                )
              : null,
          drawerEdgeDragWidth: phone ? w * 0.25 : null,
          body: SafeArea(
            child: Builder(
              builder: (ctx) => Column(children: [
                // Phones: the chat's own header carries the menu button (one bar, not two).
                if (!phone) TopBar(compact: true, onMenu: () => Scaffold.of(ctx).openDrawer()),
                Expanded(
                  child: Padding(
                    padding: EdgeInsets.all(phone ? 0 : 8),
                    child: main,
                  ),
                ),
              ]),
            ),
          ),
        ),
      );
    });
  }
}

class _Welcome extends StatelessWidget {
  const _Welcome();

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final narrow = MediaQuery.sizeOf(context).width < 520;
    Widget quick(IconData icon, String title, String sub, VoidCallback onTap) => _Grow(
          grow: !narrow,
          child: Material(
            color: MagnupColors.panel,
            borderRadius: BorderRadius.circular(14),
            child: InkWell(
              borderRadius: BorderRadius.circular(14),
              onTap: onTap,
              child: Container(
                padding: const EdgeInsets.all(16),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(14),
                  border: Border.all(color: MagnupColors.border),
                ),
                child: Row(children: [
                  Container(
                    width: 40,
                    height: 40,
                    decoration: BoxDecoration(
                      color: MagnupColors.accent.withValues(alpha: 0.14),
                      borderRadius: BorderRadius.circular(10),
                    ),
                    child: Icon(icon, color: MagnupColors.accent, size: 22),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      Text(title, style: const TextStyle(fontWeight: FontWeight.w700)),
                      Text(sub, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
                    ]),
                  ),
                ]),
              ),
            ),
          ),
        );
    return Scaffold(
      body: SafeArea(child: Column(children: [
        const TopBar(compact: true),
        Expanded(
          child: Center(
            // Scrolls when the texts do not fit (small phones, longer languages).
            child: SingleChildScrollView(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 620),
              child: Padding(
                padding: const EdgeInsets.all(32),
                child: Column(mainAxisSize: MainAxisSize.min, children: [
                  const MagnupMascot(size: 104),
                  const SizedBox(height: 20),
                  Text(
                    app.profileNick.isEmpty ? l10n.homeWelcome : l10n.homeWelcomeNick(app.profileNick),
                    style: const TextStyle(fontSize: 28, fontWeight: FontWeight.w800, letterSpacing: -0.4),
                  ),
                  const SizedBox(height: 10),
                  Text(
                    l10n.homeStartHint,
                    textAlign: TextAlign.center,
                    style: TextStyle(color: MagnupColors.muted, height: 1.5, fontSize: 15),
                  ),
                  const SizedBox(height: 28),
                  // The main path first: the official server (sign up or sign in), then any other.
                  Wrap(alignment: WrapAlignment.center, spacing: 12, runSpacing: 12, children: [
                    FilledButton.icon(
                      onPressed: () => showMagnupAddDialog(context),
                      icon: const Icon(Icons.forum_rounded),
                      label: Text(l10n.homeJoinOfficial),
                      style: FilledButton.styleFrom(padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 18)),
                    ),
                    OutlinedButton.icon(
                      onPressed: () => showServerDialog(context),
                      icon: const Icon(Icons.add),
                      label: Text(l10n.homeAddOther),
                      style: OutlinedButton.styleFrom(padding: const EdgeInsets.symmetric(horizontal: 22, vertical: 18)),
                    ),
                  ]),
                  const SizedBox(height: 10),
                  Text(l10n.homeOfficialServer, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                  const SizedBox(height: 32),
                  // Side by side when there is room, one under the other on a phone.
                  Flex(direction: narrow ? Axis.vertical : Axis.horizontal, crossAxisAlignment: narrow ? CrossAxisAlignment.stretch : CrossAxisAlignment.center, mainAxisSize: MainAxisSize.min, children: [
                    quick(Icons.palette_outlined, l10n.homeQuickLook, l10n.homeQuickLookSub, () {
                      Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const SettingsPage(initial: 1)));
                    }),
                    const SizedBox(width: 12, height: 12),
                    quick(Icons.auto_awesome_outlined, l10n.homeQuickSetup, l10n.homeQuickSetupSub, app.openOnboarding),
                  ]),
                ]),
              ),
            ),
            ),
          ),
        ),
      ])),
    );
  }
}


/// Expanded in a row, plain in a column.
class _Grow extends StatelessWidget {
  const _Grow({required this.grow, required this.child});
  final bool grow;
  final Widget child;

  @override
  Widget build(BuildContext context) => grow ? Expanded(child: child) : child;
}
