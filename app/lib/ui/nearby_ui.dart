// Yakındakiler and Güvendeyim screens (karar 0051 §A): the Yakındakiler page (room,
// nearby people, private chats, settings), the banners in the chat (no internet; a
// running Güvendeyim poll), the Güvendeyim poll sheet and the "internetsiz iletildi" mark
// on messages that reached the server through phones.

import 'dart:async';

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import '../core/nearby.dart';
import '../core/plat/plat.dart' as plat;
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

const _okColor = Color(0xFF2FCB7B);
const _helpColor = Color(0xFFFF5A5F);

String _time(int ms) {
  final d = DateTime.fromMillisecondsSinceEpoch(ms);
  final now = DateTime.now();
  String two(int x) => x.toString().padLeft(2, '0');
  final hm = '${two(d.hour)}:${two(d.minute)}';
  if (d.year == now.year && d.month == now.month && d.day == now.day) return hm;
  return '${d.day}.${two(d.month)} $hm';
}

/// After the text of a message that travelled through phones without internet.
InlineSpan nearbyMark(Map<String, dynamic> nearby) {
  final hops = (nearby['hops'] as num?)?.toInt() ?? 0;
  return WidgetSpan(
    alignment: PlaceholderAlignment.middle,
    child: Padding(
      padding: const EdgeInsetsDirectional.only(start: 6),
      child: Tooltip(
        message: l10n.nbOfflineTip(hops > 1 ? l10n.nbCarried(hops) : ''),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Icon(Icons.cell_tower_rounded, size: 13, color: MagnupColors.muted, semanticLabel: l10n.nbOfflineSent),
          const SizedBox(width: 3),
          Text(l10n.nbOfflineSentLower, style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
        ]),
      ),
    ),
  );
}

/// Opens the Yakındakiler page (the web app explains why it cannot).
Future<void> showNearbyScreen(BuildContext context, String accountId) async {
  final app = AppScope.of(context);
  if (!app.nearby.supported) {
    await showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.blNearby),
        scrollable: true,
        content: SizedBox(
          width: 420,
          child: Text(l10n.nbWebHelp),
        ),
        actions: [FilledButton(onPressed: () => Navigator.of(ctx).pop(), child: Text(l10n.commonOk))],
      ),
    );
    return;
  }
  await Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => NearbyPage(accountId: accountId)));
}

class NearbyPage extends StatefulWidget {
  const NearbyPage({super.key, required this.accountId});
  final String accountId;

  @override
  State<NearbyPage> createState() => _NearbyPageState();
}

class _NearbyPageState extends State<NearbyPage> {
  final _text = TextEditingController();
  late final NearbyService _svc;

  @override
  void initState() {
    super.initState();
    // No dependency in initState: look the state up without subscribing.
    _svc = context.getInheritedWidgetOfExactType<AppScope>()!.notifier!.nearby;
    _svc.setActive(screen: true);
    _svc.of(widget.accountId).unseen = 0;
    _svc.refresh(widget.accountId);
    _svc.refreshStats();
  }

  @override
  void dispose() {
    _svc.setActive(screen: false);
    _text.dispose();
    super.dispose();
  }

  void _say(String? err) {
    if (err != null && mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final svc = app.nearby;
    final a = svc.of(widget.accountId);
    final peers = nearbyPeersFor(svc.links, a.srv, a.myId);
    final phone = MediaQuery.sizeOf(context).width < 600;
    return DefaultTabController(
      length: 2,
      child: Scaffold(
        backgroundColor: MagnupColors.bg,
        appBar: AppBar(
          backgroundColor: MagnupColors.bg,
          title: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(l10n.blNearby, style: const TextStyle(fontWeight: FontWeight.w800)),
            if (a.serverName.isNotEmpty) Text(a.serverName, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
          ]),
          actions: [
            IconButton(tooltip: l10n.nbSettings, icon: const Icon(Icons.tune_rounded), onPressed: () => _settings(context)),
          ],
          bottom: PreferredSize(
            preferredSize: const Size.fromHeight(48),
            child: Align(
              alignment: Alignment.center,
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 860),
                child: TabBar(tabs: [
                  Tab(text: l10n.nbRoom),
                  Tab(text: peers.isEmpty ? l10n.inboxPeople : l10n.nbPeopleN(peers.length)),
                ]),
              ),
            ),
          ),
        ),
        body: SafeArea(
          top: false,
          child: Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 860),
              child: Column(children: [
                _StatusCard(accountId: widget.accountId, onSettings: () => _settings(context)),
                _SafeButtons(accountId: widget.accountId, say: _say, compact: phone),
                Expanded(
                  child: TabBarView(children: [
                    _room(context, svc, a),
                    _people(context, svc, a, peers),
                  ]),
                ),
              ]),
            ),
          ),
        ),
      ),
    );
  }

  Widget _room(BuildContext context, NearbyService svc, NearbyAccount a) {
    final items = svc.roomOf(widget.accountId);
    return Column(children: [
      Expanded(
        child: items.isEmpty
            ? _Empty(
                icon: Icons.forum_outlined,
                title: l10n.nbRoomEmpty,
                text: l10n.nbRoomEmptyHelp,
              )
            : ListView.builder(
                reverse: true,
                padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
                itemCount: items.length,
                itemBuilder: (_, i) => _ItemTile(item: items[items.length - 1 - i], me: a.myId),
              ),
      ),
      _Composer(
        controller: _text,
        hint: a.ready ? l10n.nbWriteNearby : l10n.nbConnectOnce,
        enabled: a.ready,
        onSend: () {
          final err = svc.sendRoom(widget.accountId, _text.text);
          if (err == null) _text.clear();
          _say(err);
        },
      ),
    ]);
  }

  Widget _people(BuildContext context, NearbyService svc, NearbyAccount a, List<NearbyPeer> peers) {
    final chats = [for (final id in svc.chats(widget.accountId)) if (!peers.any((p) => p.id == id)) id];
    if (peers.isEmpty && chats.isEmpty) {
      return _Empty(
        icon: Icons.person_search_outlined,
        title: svc.running ? l10n.nbNobody : l10n.nbOff,
        text: svc.running
            ? l10n.nbNobodyHelp
            : l10n.nbOffHelp,
      );
    }
    return ListView(padding: const EdgeInsets.symmetric(vertical: 8), children: [
      if (peers.isNotEmpty) _Header(l10n.nbNow),
      for (final p in peers)
        ListTile(
          leading: NickAvatar(nick: p.name, size: 38),
          title: Text(a.member(p.id)?.shown ?? p.name, overflow: TextOverflow.ellipsis),
          subtitle: Row(children: [
            for (final t in p.transports) ...[_TransportIcon(t), const SizedBox(width: 6)],
            Flexible(child: Text(nearbySignal(p.rssi).isEmpty ? _transportText(p.transports) : nearbySignal(p.rssi), overflow: TextOverflow.ellipsis)),
          ]),
          trailing: const Icon(Icons.chevron_right_rounded),
          onTap: () => _openChat(context, p.id, p.name),
        ),
      if (chats.isNotEmpty) _Header(l10n.nbChats),
      for (final id in chats)
        ListTile(
          leading: NickAvatar(nick: a.member(id)?.name ?? '?', size: 38),
          title: Text(a.member(id)?.shown ?? l10n.nbUser(id)),
          subtitle: Text(l10n.nbNotNear),
          trailing: const Icon(Icons.chevron_right_rounded),
          onTap: () => _openChat(context, id, a.member(id)?.name ?? ''),
        ),
    ]);
  }

  void _openChat(BuildContext context, int peer, String name) =>
      Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => _PrivatePage(accountId: widget.accountId, peer: peer, name: name)));

  Future<void> _settings(BuildContext context) => showModalBottomSheet<void>(
        context: context,
        isScrollControlled: true,
        backgroundColor: MagnupColors.panel,
        builder: (_) => _SettingsSheet(accountId: widget.accountId),
      );
}

String _transportText(Set<String> t) => [
      if (t.contains('lan')) l10n.nbSameWifi,
      if (t.contains('wifi_direct')) 'Wi-Fi Direct',
      if (t.contains('bluetooth')) 'Bluetooth',
    ].join(' · ');

class _TransportIcon extends StatelessWidget {
  const _TransportIcon(this.t);
  final String t;

  @override
  Widget build(BuildContext context) {
    final (icon, label) = switch (t) {
      'bluetooth' => (Icons.bluetooth_rounded, 'Bluetooth'),
      'wifi_direct' => (Icons.wifi_tethering_rounded, 'Wi-Fi Direct'),
      _ => (Icons.wifi_rounded, l10n.nbSameWifiNet),
    };
    return Tooltip(message: label, child: Icon(icon, size: 16, color: MagnupColors.accent, semanticLabel: label));
  }
}

class _Header extends StatelessWidget {
  const _Header(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(16, 12, 16, 4),
        child: Text(text.toUpperCase(), style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, color: MagnupColors.muted, letterSpacing: 0.6)),
      );
}

class _Empty extends StatelessWidget {
  const _Empty({required this.icon, required this.title, required this.text});
  final IconData icon;
  final String title, text;

  @override
  Widget build(BuildContext context) => Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(28),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Icon(icon, size: 40, color: MagnupColors.muted),
            const SizedBox(height: 12),
            Text(title, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700), textAlign: TextAlign.center),
            const SizedBox(height: 6),
            ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 420),
              child: Text(text, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted, height: 1.4)),
            ),
          ]),
        ),
      );
}

/// On/off, what is missing, what this phone carries.
class _StatusCard extends StatelessWidget {
  const _StatusCard({required this.accountId, required this.onSettings});
  final String accountId;
  final VoidCallback onSettings;

  @override
  Widget build(BuildContext context) {
    final svc = AppScope.of(context).nearby;
    final a = svc.of(accountId);
    final missing = (svc.androidState['missing'] as List<dynamic>? ?? const []).isNotEmpty;
    final btOff = svc.androidState['bluetooth_off'] == true;
    final carried = (svc.stats['carried'] as num?)?.toInt() ?? 0;
    final pending = (svc.stats['pending'] as num?)?.toInt() ?? 0;
    final retrying = (svc.stats['retrying'] as num?)?.toInt() ?? 0;
    final failed = (svc.stats['failed'] as num?)?.toInt() ?? 0;
    String? warn;
    VoidCallback? fix;
    String fixLabel = '';
    if (!a.ready) {
      warn = l10n.nbNotReady;
    } else if (svc.running && missing) {
      warn = l10n.nbNeedPerm;
      fix = svc.askPermissions;
      fixLabel = l10n.nbAllow;
    } else if (svc.running && btOff) {
      warn = l10n.nbBtOff;
    } else if (svc.problem != null) {
      warn = svc.problem;
    } else if (retrying > 0 || failed > 0) {
      warn = [
        if (retrying > 0) l10n.nbRetrying(retrying),
        if (failed > 0) l10n.nbFailed(failed),
      ].join(' ');
    }
    return Container(
      margin: const EdgeInsets.fromLTRB(12, 10, 12, 0),
      padding: const EdgeInsetsDirectional.fromSTEB(14, 10, 10, 10),
      decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(14), border: Border.all(color: MagnupColors.border)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          Icon(svc.running ? Icons.cell_tower_rounded : Icons.portable_wifi_off_rounded, color: svc.running ? MagnupColors.accent : MagnupColors.muted),
          const SizedBox(width: 10),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(svc.running ? l10n.svcNearby : l10n.nbOff, style: const TextStyle(fontWeight: FontWeight.w700)),
              Text(
                svc.running
                    ? (carried > 0 || pending > 0 ? l10n.nbCarriedPending(carried, pending) : l10n.nbSearching)
                    : l10n.nbOnHelp,
                style: TextStyle(fontSize: 12.5, color: MagnupColors.muted),
              ),
            ]),
          ),
          Tooltip(
            message: svc.settings.enabled ? l10n.nbTurnOff : l10n.nbTurnOn,
            child: Switch(value: svc.settings.enabled, onChanged: (v) => svc.setEnabled(v)),
          ),
        ]),
        if (warn != null) ...[
          const SizedBox(height: 8),
          Row(children: [
            Icon(Icons.info_outline_rounded, size: 18, color: MagnupColors.warning),
            const SizedBox(width: 8),
            Expanded(child: Text(warn, style: const TextStyle(fontSize: 12.5, height: 1.35))),
            if (fix != null) TextButton(onPressed: fix, child: Text(fixLabel)),
          ]),
        ],
      ]),
    );
  }
}

/// The big Güvendeyim / Yardım lazım buttons.
class _SafeButtons extends StatelessWidget {
  const _SafeButtons({required this.accountId, required this.say, required this.compact});
  final String accountId;
  final void Function(String?) say;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final svc = AppScope.of(context).nearby;
    final a = svc.of(accountId);
    final mine = a.mine?['status'] as String?;
    final poll = a.poll?['active'] == true ? a.poll!['title'] as String? : null;
    Widget big(String status, String label, IconData icon, Color color) => Expanded(
          child: SizedBox(
            height: compact ? 52 : 58,
            child: FilledButton.icon(
              style: FilledButton.styleFrom(
                backgroundColor: mine == status ? color : color.withValues(alpha: 0.16),
                foregroundColor: mine == status ? Colors.white : color,
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14)),
                textStyle: Theme.of(context).textTheme.labelLarge?.copyWith(fontSize: compact ? 15 : 16, fontWeight: FontWeight.w800),
              ),
              onPressed: () => showSafeAnswer(context, accountId, status),
              icon: Icon(icon),
              label: Text(label),
            ),
          ),
        );
    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 10, 12, 4),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          big('ok', l10n.blSafety, Icons.verified_user_rounded, _okColor),
          const SizedBox(width: 10),
          big('help', l10n.nbNeedHelp, Icons.sos_rounded, _helpColor),
        ]),
        const SizedBox(height: 6),
        Text(
          mine == null
              ? (poll != null ? l10n.nbPoll(poll) : l10n.nbOneTap)
              : l10n.nbYourAnswer(mine == 'ok' ? l10n.blSafety : l10n.nbNeedHelp, a.mine?['via'] == 'nearby' ? ' · ${l10n.nbWillReach}' : ''),
          textAlign: TextAlign.center,
          style: TextStyle(fontSize: 12.5, color: MagnupColors.muted),
        ),
      ]),
    );
  }
}

/// Confirm a Güvendeyim answer: optional note and (Android) location.
Future<void> showSafeAnswer(BuildContext context, String accountId, String status) async {
  final svc = AppScope.of(context).nearby;
  final note = TextEditingController();
  var share = false, precise = false, busy = false;
  String? error;
  await showDialog<void>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) => AlertDialog(
        title: Text(status == 'ok' ? l10n.blSafety : l10n.nbNeedHelp),
        scrollable: true,
        content: SizedBox(
          width: 420,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            TextField(
              controller: note,
              maxLength: 140,
              autofocus: true,
              decoration: InputDecoration(labelText: l10n.discNote, hintText: status == 'ok' ? l10n.nbOkHint : l10n.nbHelpHint),
            ),
            if (plat.isAndroid) ...[
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                value: share,
                onChanged: (v) => set(() => share = v ?? false),
                title: Text(l10n.nbShareLoc),
                subtitle: Text(l10n.nbShareLocSub),
              ),
              if (share)
                CheckboxListTile(
                  contentPadding: EdgeInsets.zero,
                  value: precise,
                  onChanged: (v) => set(() => precise = v ?? false),
                  title: Text(l10n.nbExactLoc),
                  subtitle: Text(l10n.nbExactLocSub),
                ),
            ],
            if (error != null) Text(error!, style: TextStyle(color: MagnupColors.danger)),
          ]),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.of(ctx).pop(), child: Text(l10n.commonCancel)),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: status == 'ok' ? _okColor : _helpColor),
            onPressed: busy
                ? null
                : () async {
                    set(() => busy = true);
                    final loc = share ? await svc.location(precise: precise) : null;
                    if (share && loc == null) {
                      set(() {
                        busy = false;
                        error = l10n.nbNoLoc;
                        share = false;
                      });
                      return;
                    }
                    final err = await svc.answerSafety(accountId, status, note: note.text, loc: loc, precise: precise);
                    if (!ctx.mounted) return;
                    if (err != null) {
                      set(() {
                        busy = false;
                        error = err;
                      });
                    } else {
                      Navigator.of(ctx).pop();
                    }
                  },
            child: Text(l10n.commonSend),
          ),
        ],
      ),
    ),
  );
  note.dispose();
}

class _ItemTile extends StatelessWidget {
  const _ItemTile({required this.item, required this.me});
  final NearbyItem item;
  final int? me;

  @override
  Widget build(BuildContext context) {
    final safe = item.kind == 'safe';
    final ok = item.safeStatus == 'ok';
    final text = safe ? '${ok ? l10n.blSafety : l10n.nbNeedHelp}${item.note.isEmpty ? '' : ': ${item.note}'}' : item.text;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 5),
      child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        NickAvatar(nick: item.name, size: 34),
        const SizedBox(width: 10),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Wrap(spacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
              Text(item.name, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.nick(item.name))),
              Text(_time(item.ts), style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
              if (!item.own && item.hops > 1) Text(nearbyHopsText(item.hops), style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
              if (item.uploaded)
                Tooltip(message: l10n.nbReached, child: Icon(Icons.cloud_done_outlined, size: 14, color: MagnupColors.muted, semanticLabel: l10n.nbReached)),
            ]),
            const SizedBox(height: 2),
            if (safe)
              Container(
                margin: const EdgeInsets.only(top: 2),
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                decoration: BoxDecoration(color: (ok ? _okColor : _helpColor).withValues(alpha: 0.14), borderRadius: BorderRadius.circular(10)),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  Icon(ok ? Icons.verified_user_rounded : Icons.sos_rounded, size: 17, color: ok ? _okColor : _helpColor),
                  const SizedBox(width: 6),
                  Flexible(child: Text(text, style: const TextStyle(fontWeight: FontWeight.w600))),
                ]),
              )
            else
              SelectableText(text, style: const TextStyle(fontSize: 14.5, height: 1.35)),
          ]),
        ),
      ]),
    );
  }
}

class _Composer extends StatelessWidget {
  const _Composer({required this.controller, required this.hint, required this.onSend, this.enabled = true});
  final TextEditingController controller;
  final String hint;
  final VoidCallback onSend;
  final bool enabled;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsetsDirectional.fromSTEB(12, 8, 8, 10),
        decoration: BoxDecoration(border: Border(top: BorderSide(color: MagnupColors.border))),
        child: Row(children: [
          Expanded(
            child: TextField(
              controller: controller,
              enabled: enabled,
              minLines: 1,
              maxLines: 4,
              maxLength: 1000,
              textInputAction: TextInputAction.send,
              onSubmitted: (_) => onSend(),
              decoration: InputDecoration(hintText: hint, counterText: '', isDense: true),
            ),
          ),
          const SizedBox(width: 6),
          IconButton.filled(tooltip: l10n.commonSend, onPressed: enabled ? onSend : null, icon: const Icon(Icons.send_rounded)),
        ]),
      );
}

class _PrivatePage extends StatefulWidget {
  const _PrivatePage({required this.accountId, required this.peer, required this.name});
  final String accountId;
  final int peer;
  final String name;

  @override
  State<_PrivatePage> createState() => _PrivatePageState();
}

class _PrivatePageState extends State<_PrivatePage> {
  final _text = TextEditingController();

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final svc = app.nearby;
    final a = svc.of(widget.accountId);
    final m = a.member(widget.peer);
    final can = svc.canWriteTo(widget.accountId, widget.peer, app.e2ee.nearbyMyKey(widget.accountId));
    final items = svc.chatWith(widget.accountId, widget.peer);
    return Scaffold(
      backgroundColor: MagnupColors.bg,
      appBar: AppBar(
        backgroundColor: MagnupColors.bg,
        title: Row(children: [
          Flexible(child: Text(m?.shown ?? widget.name, overflow: TextOverflow.ellipsis)),
          const SizedBox(width: 8),
          Tooltip(
            message: can ? l10n.nbE2ee : l10n.nbNoE2ee,
            child: Icon(can ? Icons.lock_rounded : Icons.lock_open_rounded, size: 18, color: can ? _okColor : MagnupColors.muted),
          ),
        ]),
      ),
      body: SafeArea(
        top: false,
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 760),
            child: Column(children: [
              if (!can)
                Container(
                  margin: const EdgeInsets.all(12),
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(color: MagnupColors.warning.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(12)),
                  child: Text(
                    app.e2ee.nearbyMyKey(widget.accountId) == null
                        ? l10n.nbNeedE2eeHere
                        : l10n.nbPeerNoE2ee(m?.shown ?? widget.name),
                    style: const TextStyle(fontSize: 13, height: 1.35),
                  ),
                ),
              Expanded(
                child: items.isEmpty
                    ? _Empty(icon: Icons.lock_outline_rounded, title: l10n.nbPrivate, text: l10n.nbPrivateHelp)
                    : ListView.builder(
                        reverse: true,
                        padding: const EdgeInsets.all(12),
                        itemCount: items.length,
                        itemBuilder: (_, i) {
                          final it = items[items.length - 1 - i];
                          final t = a.opened[it.id];
                          final shown = t == null || t.isEmpty ? l10n.e2eeOpening : (t == '\u0000' ? l10n.nbCantOpen : t);
                          final mine = it.from == a.myId;
                          return Align(
                            alignment: mine ? AlignmentDirectional.centerEnd : AlignmentDirectional.centerStart,
                            child: Container(
                              constraints: const BoxConstraints(maxWidth: 520),
                              margin: const EdgeInsets.symmetric(vertical: 4),
                              padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
                              decoration: BoxDecoration(
                                color: mine ? MagnupColors.accent.withValues(alpha: 0.18) : MagnupColors.panel2,
                                borderRadius: BorderRadius.circular(14),
                              ),
                              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                                SelectableText(shown, style: const TextStyle(fontSize: 14.5, height: 1.35)),
                                const SizedBox(height: 3),
                                Text('${_time(it.ts)}${it.uploaded ? ' · ${l10n.nbReachedLower}' : ''}', style: TextStyle(fontSize: 11, color: MagnupColors.muted)),
                              ]),
                            ),
                          );
                        },
                      ),
              ),
              _Composer(
                controller: _text,
                hint: can ? l10n.nbWriteEnc : l10n.nbCantDm,
                enabled: can,
                onSend: () async {
                  final err = await svc.sendPrivate(widget.accountId, widget.peer, _text.text);
                  if (!context.mounted) return;
                  if (err == null) {
                    _text.clear();
                  } else {
                    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
                  }
                },
              ),
            ]),
          ),
        ),
      ),
    );
  }
}

class _SettingsSheet extends StatelessWidget {
  const _SettingsSheet({required this.accountId});
  final String accountId;

  @override
  Widget build(BuildContext context) {
    final svc = AppScope.of(context).nearby;
    final st = svc.settings;
    final bytes = (svc.stats['bytes'] as num?)?.toInt() ?? 0;
    final count = (svc.stats['items'] as num?)?.toInt() ?? 0;
    final carried = (svc.stats['carried'] as num?)?.toInt() ?? 0;
    Future<void> apply() async {
      await svc.saveSettings();
      if (svc.running) await svc.start();
    }

    return SafeArea(
      child: SingleChildScrollView(
        padding: const EdgeInsets.fromLTRB(8, 12, 8, 12),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(padding: const EdgeInsets.fromLTRB(16, 0, 16, 8), child: Text(l10n.nbSettings, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w800))),
          SwitchListTile(
            value: st.lan,
            onChanged: (v) {
              st.lan = v;
              unawaited(apply());
            },
            secondary: const Icon(Icons.wifi_rounded),
            title: Text(l10n.nbSameWifiNet),
            subtitle: Text(l10n.nbWifiSub),
          ),
          if (plat.isAndroid) ...[
            SwitchListTile(
              value: st.bluetooth,
              onChanged: (v) {
                st.bluetooth = v;
                unawaited(apply());
              },
              secondary: const Icon(Icons.bluetooth_rounded),
              title: const Text('Bluetooth'),
              subtitle: Text(l10n.nbBtSub),
            ),
            SwitchListTile(
              value: st.wifiDirect,
              onChanged: (v) {
                st.wifiDirect = v;
                unawaited(apply());
              },
              secondary: const Icon(Icons.wifi_tethering_rounded),
              title: const Text('Wi-Fi Direct'),
              subtitle: Text(l10n.nbWdSub),
            ),
          ] else
            ListTile(
              leading: const Icon(Icons.info_outline_rounded),
              title: Text(l10n.nbAndroidOnly),
              subtitle: Text(l10n.nbDesktopLan),
            ),
          const Divider(),
          ListTile(
            leading: const Icon(Icons.inventory_2_outlined),
            title: Text(l10n.nbStored(count, _size(bytes))),
            subtitle: Text(l10n.nbStoredSub(carried)),
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16),
            child: OutlinedButton.icon(
              onPressed: carried == 0
                  ? null
                  : () async {
                      final ok = await showDialog<bool>(
                        context: context,
                        builder: (ctx) => AlertDialog(
                          title: Text(l10n.nbDeleteCarried),
                          scrollable: true,
                          content: Text(l10n.nbDeleteCarriedBody),
                          actions: [
                            TextButton(onPressed: () => Navigator.of(ctx).pop(false), child: Text(l10n.commonCancel)),
                            FilledButton(onPressed: () => Navigator.of(ctx).pop(true), child: Text(l10n.commonDelete)),
                          ],
                        ),
                      );
                      if (ok == true) svc.clear();
                    },
              icon: const Icon(Icons.delete_outline_rounded),
              label: Text(l10n.nbDeleteCarried),
            ),
          ),
          const SizedBox(height: 12),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16),
            child: Text(
              l10n.nbPrivacy,
              style: TextStyle(fontSize: 12.5, color: MagnupColors.muted, height: 1.4),
            ),
          ),
        ]),
      ),
    );
  }
}

String _size(int b) {
  if (b < 1024) return '$b B';
  if (b < 1024 * 1024) return '${(b / 1024).toStringAsFixed(0)} KB';
  return '${(b / 1024 / 1024).toStringAsFixed(1)} MB';
}

/// In the chat: a running Güvendeyim poll not yet answered; no internet for a while.
class NearbyBanners extends StatelessWidget {
  const NearbyBanners({super.key, required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final svc = app.nearby;
    final id = session.info.id;
    final a = svc.accounts[id];
    final poll = a?.poll;
    final pollOpen = poll != null && poll['active'] == true && a!.mine == null;
    final offline = svc.suggest(id);
    if (!pollOpen && !offline) return const SizedBox.shrink();
    return Column(children: [
      if (pollOpen)
        _Banner(
          color: _helpColor,
          icon: Icons.health_and_safety_rounded,
          text: l10n.nbPoll(poll['title']),
          actions: [
            TextButton(onPressed: () => showSafetySheet(context, id), child: Text(l10n.nbDetails)),
            FilledButton(style: FilledButton.styleFrom(backgroundColor: _okColor), onPressed: () => showSafeAnswer(context, id, 'ok'), child: Text(l10n.blSafety)),
            FilledButton(style: FilledButton.styleFrom(backgroundColor: _helpColor), onPressed: () => showSafeAnswer(context, id, 'help'), child: Text(l10n.nbNeedHelp)),
          ],
        ),
      if (offline)
        _Banner(
          color: MagnupColors.accent,
          icon: Icons.cell_tower_rounded,
          text: l10n.nbNoInternet,
          actions: [FilledButton(onPressed: () => showNearbyScreen(context, id), child: Text(l10n.nbTurnOn))],
        ),
    ]);
  }
}

class _Banner extends StatelessWidget {
  const _Banner({required this.color, required this.icon, required this.text, required this.actions});
  final Color color;
  final IconData icon;
  final String text;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) => Container(
        margin: const EdgeInsets.fromLTRB(12, 8, 12, 0),
        padding: const EdgeInsetsDirectional.fromSTEB(14, 8, 8, 8),
        decoration: BoxDecoration(
          color: color.withValues(alpha: 0.1),
          borderRadius: BorderRadius.circular(12),
          border: Border.all(color: color.withValues(alpha: 0.35)),
        ),
        child: Wrap(
          alignment: WrapAlignment.spaceBetween,
          crossAxisAlignment: WrapCrossAlignment.center,
          runSpacing: 6,
          spacing: 8,
          children: [
            Row(mainAxisSize: MainAxisSize.min, children: [
              Icon(icon, size: 20, color: color),
              const SizedBox(width: 10),
              Flexible(child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 520), child: Text(text, style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)))),
            ]),
            Wrap(spacing: 6, runSpacing: 6, children: actions),
          ],
        ),
      );
}

/// The Güvendeyim poll of a server, online: answer, see who is safe, start or end one.
Future<void> showSafetySheet(BuildContext context, String accountId) => showDialog<void>(
      context: context,
      builder: (_) => Dialog(
        backgroundColor: MagnupColors.panel,
        insetPadding: const EdgeInsets.all(16),
        child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 620, maxHeight: 760), child: _SafetyView(accountId: accountId)),
      ),
    );

class _SafetyView extends StatefulWidget {
  const _SafetyView({required this.accountId});
  final String accountId;

  @override
  State<_SafetyView> createState() => _SafetyViewState();
}

class _SafetyViewState extends State<_SafetyView> {
  Map<String, dynamic>? _d;
  bool _loading = true;
  String? _error;
  final _title = TextEditingController(), _note = TextEditingController();
  int? _minutes;
  Timer? _timer;
  Object? _lastCounts;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _load());
    // Live: reload when the counts change (at most every 3 seconds).
    _timer = Timer.periodic(const Duration(seconds: 3), (_) {
      if (!mounted) return;
      final c = AppScope.of(context).nearby.of(widget.accountId).poll?['counts'];
      if (c != null && c.toString() != _lastCounts.toString()) _load();
    });
  }

  @override
  void dispose() {
    _timer?.cancel();
    _title.dispose();
    _note.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final app = AppScope.of(context);
    await app.nearby.refreshPoll(widget.accountId);
    final p = app.nearby.of(widget.accountId).poll;
    Map<String, dynamic>? d;
    if (p != null && p['active'] == true) {
      final r = await app.mreq(widget.accountId, 'safety.get', {'id': p['id']});
      if (r.ok) d = r.r;
    }
    if (!mounted) return;
    setState(() {
      _loading = false;
      _d = d;
      _lastCounts = p?['counts'];
    });
  }

  Future<void> _start() async {
    final app = AppScope.of(context);
    final r = await app.mreq(widget.accountId, 'safety.start', {'title': _title.text.trim(), 'note': _note.text.trim(), if (_minutes != null) 'minutes': _minutes});
    if (!mounted) return;
    if (!r.ok) {
      setState(() => _error = r.code == 'conflict' ? l10n.nbPollRunning : r.message);
      return;
    }
    await _load();
  }

  Future<void> _end() async {
    final app = AppScope.of(context);
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.nbEndPoll),
        scrollable: true,
        content: Text(l10n.nbEndPollBody),
        actions: [
          TextButton(onPressed: () => Navigator.of(ctx).pop(false), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.of(ctx).pop(true), child: Text(l10n.commonFinish)),
        ],
      ),
    );
    if (ok != true || !mounted) return;
    await app.mreq(widget.accountId, 'safety.end', {'id': _d!['poll']['id']});
    await _load();
  }

  @override
  Widget build(BuildContext context) {
    final svc = AppScope.of(context).nearby;
    final a = svc.of(widget.accountId);
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsetsDirectional.fromSTEB(20, 16, 8, 4),
        child: Row(children: [
          const Icon(Icons.health_and_safety_rounded, color: _helpColor),
          const SizedBox(width: 10),
          Expanded(child: Text(l10n.blSafety, style: const TextStyle(fontSize: 19, fontWeight: FontWeight.w800))),
          IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.of(context).pop(), icon: const Icon(Icons.close_rounded)),
        ]),
      ),
      Flexible(
        child: _loading
            ? const Padding(padding: EdgeInsets.all(40), child: Center(child: CircularProgressIndicator()))
            : SingleChildScrollView(padding: const EdgeInsets.fromLTRB(20, 4, 20, 20), child: _d == null ? _noPoll(a) : _poll(a)),
      ),
    ]);
  }

  Widget _noPoll(NearbyAccount a) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(l10n.nbNoPoll, style: TextStyle(color: MagnupColors.muted)),
        const SizedBox(height: 8),
        Text(l10n.nbPollAbout, style: const TextStyle(height: 1.4)),
        if (a.canStart) ...[
          const SizedBox(height: 18),
          Text(l10n.nbStartPoll, style: const TextStyle(fontWeight: FontWeight.w800)),
          const SizedBox(height: 8),
          TextField(controller: _title, maxLength: 100, decoration: InputDecoration(labelText: l10n.forumPostTitle, hintText: l10n.nbPollTitleHint), onChanged: (_) => setState(() {})),
          TextField(controller: _note, maxLength: 300, maxLines: 2, decoration: InputDecoration(labelText: l10n.discNote, hintText: l10n.nbPollNoteHint)),
          DropdownButtonFormField<int?>(
            initialValue: _minutes,
            decoration: InputDecoration(labelText: l10n.pollDuration),
            items: [
              DropdownMenuItem(value: null, child: Text(l10n.nbUntilEnd)),
              DropdownMenuItem(value: 60, child: Text(l10n.durHours(1))),
              DropdownMenuItem(value: 360, child: Text(l10n.durHours(6))),
              DropdownMenuItem(value: 1440, child: Text(l10n.durDays(1))),
              DropdownMenuItem(value: 4320, child: Text(l10n.durDays(3))),
            ],
            onChanged: (v) => setState(() => _minutes = v),
          ),
          if (_error != null) Padding(padding: const EdgeInsets.only(top: 8), child: Text(_error!, style: TextStyle(color: MagnupColors.danger))),
          const SizedBox(height: 12),
          Align(alignment: AlignmentDirectional.centerEnd, child: FilledButton(onPressed: _title.text.trim().isEmpty ? null : _start, child: Text(l10n.nbStart))),
        ],
      ]);

  Widget _poll(NearbyAccount a) {
    final d = _d!;
    final p = (d['poll'] as Map).cast<String, dynamic>();
    final c = (p['counts'] as Map).cast<String, dynamic>();
    final answers = [for (final x in (d['answers'] as List<dynamic>)) (x as Map).cast<String, dynamic>()];
    final unanswered = [for (final x in (d['unanswered'] as List<dynamic>)) '$x'];
    final mine = (d['mine'] as Map?)?.cast<String, dynamic>();
    Widget count(String label, Object? n, Color color) => Expanded(
          child: Container(
            padding: const EdgeInsets.symmetric(vertical: 10),
            decoration: BoxDecoration(color: color.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(12)),
            child: Column(children: [
              Text('${n ?? 0}', style: TextStyle(fontSize: 22, fontWeight: FontWeight.w800, color: color)),
              Text(label, style: const TextStyle(fontSize: 12.5)),
            ]),
          ),
        );
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Text(p['title'] as String? ?? '', style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w800)),
      if ((p['note'] as String? ?? '').isNotEmpty) Padding(padding: const EdgeInsets.only(top: 4), child: Text(p['note'] as String)),
      Padding(
        padding: const EdgeInsets.only(top: 4),
        child: Text(l10n.nbStartedBy(p['by'] ?? '', _time((p['created'] as num).toInt())), style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
      ),
      const SizedBox(height: 12),
      Row(children: [
        count(l10n.nbSafe, c['ok'], _okColor),
        const SizedBox(width: 8),
        count(l10n.nbNeedHelp, c['help'], _helpColor),
        const SizedBox(width: 8),
        count(l10n.nbNoAnswer, c['none'], MagnupColors.warning),
      ]),
      const SizedBox(height: 14),
      Row(children: [
        Expanded(
          child: FilledButton.icon(
            style: FilledButton.styleFrom(backgroundColor: mine?['status'] == 'ok' ? _okColor : _okColor.withValues(alpha: 0.18), foregroundColor: mine?['status'] == 'ok' ? Colors.white : _okColor),
            onPressed: () async {
              await showSafeAnswer(context, widget.accountId, 'ok');
              await _load();
            },
            icon: const Icon(Icons.verified_user_rounded),
            label: Text(l10n.blSafety),
          ),
        ),
        const SizedBox(width: 8),
        Expanded(
          child: FilledButton.icon(
            style: FilledButton.styleFrom(backgroundColor: mine?['status'] == 'help' ? _helpColor : _helpColor.withValues(alpha: 0.18), foregroundColor: mine?['status'] == 'help' ? Colors.white : _helpColor),
            onPressed: () async {
              await showSafeAnswer(context, widget.accountId, 'help');
              await _load();
            },
            icon: const Icon(Icons.sos_rounded),
            label: Text(l10n.nbNeedHelp),
          ),
        ),
      ]),
      const SizedBox(height: 14),
      for (final x in answers)
        ListTile(
          contentPadding: EdgeInsets.zero,
          dense: true,
          leading: Icon(x['status'] == 'ok' ? Icons.verified_user_rounded : Icons.sos_rounded, color: x['status'] == 'ok' ? _okColor : _helpColor, semanticLabel: x['status'] == 'ok' ? l10n.nbSafe : l10n.nbNeedHelp),
          title: Text('${x['user']}${(x['note'] as String? ?? '').isEmpty ? '' : ' · ${x['note']}'}'),
          subtitle: Text([
            _time((x['ts'] as num).toInt()),
            if (x['via'] == 'nearby') l10n.nbViaNearby,
            if (x['loc'] is Map) l10n.nbLocation(x['loc']['lat'], x['loc']['lon']),
          ].join(' · ')),
        ),
      if (unanswered.isNotEmpty)
        ExpansionTile(
          tilePadding: EdgeInsets.zero,
          title: Text(l10n.nbUnanswered(d['unanswered_count']), style: const TextStyle(fontSize: 14)),
          children: [Align(alignment: AlignmentDirectional.centerStart, child: Text(unanswered.join(', '), style: const TextStyle(height: 1.4)))],
        ),
      if (a.canStart || p['by'] == a.myName) ...[
        const SizedBox(height: 10),
        Align(alignment: AlignmentDirectional.centerEnd, child: OutlinedButton(onPressed: _end, child: Text(l10n.nbEndPoll))),
      ],
    ]);
  }
}
