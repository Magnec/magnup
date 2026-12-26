// The support centre page (5.0, karar 0062, docs/OMNICHANNEL.md §9.1): the workspace's
// conversations with customers, one conversation with its reply box, and the customer.
// Wide windows show all three side by side; a phone shows the list, then a conversation.

import 'dart:async';
import 'dart:convert';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:file_selector/file_selector.dart';
import 'package:flutter/foundation.dart' show setEquals;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:url_launcher/url_launcher.dart';

import '../core/app_state.dart';
import '../core/bridge_model.dart';
import '../core/links.dart' show openWebUrl;
import '../core/plat/plat.dart' as plat;
import '../core/models.dart';
import '../core/support_model.dart';
import '../l10n/l10n.dart';
import 'magnup_pages.dart' show EmptyPage;
import 'messages.dart' show AttachmentList, showEmojiPicker;
import 'scope.dart';
import 'theme.dart';
import 'voice_ui.dart' show VoiceRoomPanel;
import 'widgets.dart' show MinHeightScroll, networkName, WithText;

part 'support_ask_ui.dart';
part 'bridges_ui.dart';
part 'support_customers_ui.dart';
part 'support_keys_ui.dart';
part 'support_manage_ui.dart';
part 'support_more_ui.dart';
part 'support_ai_ui.dart';
part 'support_api_ui.dart';
part 'support_channels_ui.dart';
part 'support_rules_ui.dart';
part 'support_report_ui.dart';

String supportStatusName(String s) => l10n.supportStatusName(s);

class SupportView extends StatelessWidget {
  const SupportView({super.key, required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final sp = session.support;
    final ws = sp.ws;
    if (ws == null) return _NoWorkspace(session: session);
    // A call over the conversation, or someone who wants one, needs more room than a low
    // screen has: the page scrolls then.
    final scale = MediaQuery.textScalerOf(context).scale(1).clamp(1.0, 1.5);
    final calling = app.call?.guest != null && app.call?.state == 'active';
    final low = calling ? 470.0 * scale : (sp.asks.isNotEmpty ? 330.0 * scale : 0.0);
    return _Keys(session: session, child: MinHeightScroll(minHeight: low, child: LayoutBuilder(builder: (context, c) {
      // Side by side from a laptop's window on (1280 px less the app's own columns); large text
      // needs more room for the same words.
      final wide = c.maxWidth >= 760 * MediaQuery.textScalerOf(context).scale(1).clamp(1.0, 1.4);
      final open = sp.openConv == null ? null : sp.conv(sp.openConv!);
      final list = _ConvList(session: session);
      if (!wide) {
        // A phone gives an open conversation the whole height; invitations wait in the list.
        return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          if (sp.asks.isNotEmpty) _Asks(session: session),
          if (sp.invites.isNotEmpty && open == null) _Invites(session: session),
          Expanded(child: open == null ? list : _Thread(key: ValueKey(open.id), session: session, conv: open, details: true, onBack: () => app.supportOpen(session, null))),
        ]);
      }
      return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        if (sp.asks.isNotEmpty) _Asks(session: session),
        if (sp.invites.isNotEmpty) _Invites(session: session),
        Expanded(
          child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            SizedBox(width: c.maxWidth < 960 ? 300 : 348, child: list),
            VerticalDivider(width: 1, color: MagnupColors.border),
            Expanded(
              child: open == null
                  ? EmptyPage(icon: Icons.forum_outlined, title: l10n.supportSelectConv, text: l10n.supportNotEncrypted)
                  : _Thread(key: ValueKey(open.id), session: session, conv: open, details: c.maxWidth < 1240),
            ),
            if (open != null && c.maxWidth >= 1240) ...[
              VerticalDivider(width: 1, color: MagnupColors.border),
              SizedBox(width: 300, child: ColoredBox(color: MagnupColors.panel, child: _ContactPane(session: session, conv: open))),
            ],
          ]),
        ),
      ]);
    })));
  }
}

/// Calls the visitor of a conversation; the call is shown in it.
Future<void> _callVisitor(BuildContext context, AccountSession s, CallGuest g, {required bool video}) async =>
    _toast(context, await AppScope.read(context).startCall(s.info.id, g.name, video: video, guest: g));

/// Visitors who are waiting on the site to be called, above everything else: they wait a minute.
class _Asks extends StatelessWidget {
  const _Asks({required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        for (final a in session.support.asks.take(3))
          Container(
            color: MagnupColors.online.withValues(alpha: 0.14),
            padding: const EdgeInsets.fromLTRB(16, 8, 10, 8),
            child: Builder(builder: (context) {
              final text = Text(a.video ? l10n.supportAskVideo(a.name) : l10n.supportAskVoice(a.name), maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 14, height: 1.3, fontWeight: FontWeight.w600));
              final icon = Icon(a.video ? Icons.videocam_outlined : Icons.call_outlined, size: 20, color: MagnupColors.online);
              final answer = FilledButton.icon(
                style: FilledButton.styleFrom(backgroundColor: MagnupColors.online, foregroundColor: Colors.white),
                icon: const Icon(Icons.call, size: 18),
                label: Text(l10n.callAnswer),
                onPressed: () => _callVisitor(context, session, CallGuest(a.name, a.ws, a.conversation), video: a.video),
              );
              // Large text on a narrow phone: the button under the words.
              if (MediaQuery.sizeOf(context).width < 340 * MediaQuery.textScalerOf(context).scale(1)) {
                return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [Row(children: [icon, const SizedBox(width: 12), Expanded(child: text)]), const SizedBox(height: 6), answer]);
              }
              return Row(children: [icon, const SizedBox(width: 12), Expanded(child: text), const SizedBox(width: 10), answer]);
            }),
          ),
      ]);
}

/// Not in any workspace yet: invitations, or opening one.
class _NoWorkspace extends StatelessWidget {
  const _NoWorkspace({required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      if (session.support.invites.isNotEmpty) _Invites(session: session),
      Expanded(
        child: EmptyPage(
          icon: Icons.support_agent,
          title: l10n.supportNoWsTitle,
          text: session.isAdmin ? l10n.supportNoWsAdmin : l10n.supportNoWsText,
          action: session.isAdmin
              ? FilledButton.icon(
                  icon: const Icon(Icons.add),
                  label: Text(l10n.supportCreateWs),
                  onPressed: () async {
                    final name = await _askText(context, l10n.supportCreateWs, l10n.supportWsName);
                    if (name == null || name.trim().isEmpty || !context.mounted) return;
                    _toast(context, await app.supportCreateWs(session, name.trim()));
                  },
                )
              : null,
        ),
      ),
    ]);
  }
}

class _Invites extends StatelessWidget {
  const _Invites({required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final narrow = MediaQuery.sizeOf(context).width < 600;
    Widget buttons(SupportInvite i) => Wrap(alignment: WrapAlignment.end, spacing: 4, runSpacing: 4, children: [
          TextButton(onPressed: () async => _toast(context, await app.supportAnswerInvite(session, i.ws, false)), child: Text(l10n.supportDecline)),
          FilledButton(onPressed: () async => _toast(context, await app.supportAnswerInvite(session, i.ws, true)), child: Text(l10n.supportAccept)),
        ]);
    // At most a third of the height; more invitations scroll.
    return ConstrainedBox(
      constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height / 3),
      child: Container(
        color: MagnupColors.accent.withValues(alpha: 0.08),
        child: SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(16, 8, 8, 8),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            for (final i in session.support.invites)
              narrow
                  ? Padding(
                      padding: const EdgeInsets.only(bottom: 6),
                      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                        Text(l10n.supportInviteLine(i.name, l10n.supportRoleName(i.role), i.by)),
                        SizedBox(width: double.infinity, child: buttons(i)),
                      ]),
                    )
                  : Row(children: [
                      const Icon(Icons.mail_outline, size: 20),
                      const SizedBox(width: 10),
                      Expanded(child: Text(l10n.supportInviteLine(i.name, l10n.supportRoleName(i.role), i.by))),
                      buttons(i),
                    ]),
          ]),
        ),
      ),
    );
  }
}

// ------------------------------------------------------------------ the list

class _ConvList extends StatefulWidget {
  const _ConvList({required this.session});
  final AccountSession session;

  @override
  State<_ConvList> createState() => _ConvListState();
}

class _ConvListState extends State<_ConvList> {
  AccountSession get session => widget.session;
  late final _q = TextEditingController(text: widget.session.support.query);
  final _qFocus = FocusNode();
  Timer? _wait;
  late bool _searching = widget.session.support.query.isNotEmpty;

  @override
  void initState() {
    super.initState();
    _KeysState.search.addListener(_open);
  }

  @override
  void dispose() {
    _KeysState.search.removeListener(_open);
    _wait?.cancel();
    _q.dispose();
    _qFocus.dispose();
    super.dispose();
  }

  void _open() {
    if (!mounted) return;
    setState(() => _searching = true);
    WidgetsBinding.instance.addPostFrameCallback((_) => _qFocus.requestFocus());
  }

  void _close() {
    _wait?.cancel();
    _q.clear();
    setState(() => _searching = false);
    _search('');
  }

  void _search(String v) {
    final sp = session.support;
    if (v.trim() == sp.query) return;
    sp.query = v.trim();
    AppScope.read(context).supportSetFilter(session);
  }

  /// Whether new conversations may be given to me; away: they go to others.
  Future<void> _available(BuildContext context, String a) async {
    final (_, err) = await AppScope.read(context).supportApiCall(session, 'support.member.availability', {'availability': a});
    if (context.mounted) _toast(context, err);
  }

  /// Everything the list can be narrowed by, and a way to put it back.
  Future<void> _narrow(BuildContext context) async {
    final app = AppScope.read(context);
    if (await showDialog<bool>(context: context, builder: (_) => _FilterDialog(session: session)) == true) app.supportSetFilter(session);
  }

  void _manage(BuildContext context, _Sec? at) =>
      Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => _ManagePage(session: session, at: at)));

  /// Nothing in this list: a new workspace is sent to its first channel, not left waiting.
  Widget _empty(BuildContext context, SupportWs ws) => session.support.inboxes.isEmpty && ws.isAdmin
      ? EmptyPage(
          icon: Icons.hub_outlined,
          title: l10n.supportFirstChannel,
          text: l10n.supportFirstChannelText,
          action: FilledButton.icon(icon: const Icon(Icons.add), label: Text(l10n.supportAddChannel), onPressed: () => _manage(context, _Sec.channels)),
        )
      : session.support.query.isNotEmpty || session.support.narrowed > 0
      ? EmptyPage(
          icon: Icons.search_off,
          title: l10n.supportNothingFound,
          text: session.support.status == 'all' && session.support.filter == SupportFilter.all ? l10n.supportNothingFoundText : l10n.supportNothingFoundHere,
          action: session.support.status == 'all' && session.support.filter == SupportFilter.all
              ? null
              : OutlinedButton(onPressed: () => AppScope.read(context).supportSetFilter(session, filter: SupportFilter.all, status: 'all'), child: Text(l10n.supportSearchAll)),
        )
      : EmptyPage(icon: Icons.inbox_outlined, title: l10n.supportEmptyTitle, text: session.support.filter == SupportFilter.mine ? l10n.supportEmptyMine : l10n.supportEmptyText);

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final sp = session.support;
    final ws = sp.ws!;
    final fresh = sp.waitingCount(mine: false);
    // A dot on the part whose conversations have something unread.
    Widget seg(String text, bool dot) => Stack(clipBehavior: Clip.none, children: [
          Text(text, maxLines: 1, overflow: TextOverflow.ellipsis),
          if (dot)
            PositionedDirectional(
              end: -8,
              top: 0,
              child: Container(width: 6, height: 6, decoration: BoxDecoration(color: MagnupColors.accent, shape: BoxShape.circle)),
            ),
        ]);
    final chosen = sp.chosen;
    final mine = sp.members.where((m) => m.user == session.nick).firstOrNull?.availability ?? 'online';
    // Above the first conversation, scrolling with them: a low window has room for little.
    final strips = [
      // Someone wrote and nobody has them: said on "Mine" too, where it would not show.
      if (fresh > 0 && sp.filter == SupportFilter.mine)
        Material(
          color: MagnupColors.accent.withValues(alpha: 0.10),
          child: InkWell(
            onTap: () => app.supportSetFilter(session, filter: SupportFilter.unassigned, status: 'open'),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(16, 10, 8, 10),
              child: Row(children: [
                Icon(Icons.mark_chat_unread_outlined, size: 18, color: MagnupColors.accent),
                const SizedBox(width: 10),
                Expanded(child: Text(l10n.supportFresh(fresh), style: const TextStyle(fontSize: 13.5, height: 1.3, fontWeight: FontWeight.w600))),
                Icon(Icons.chevron_right, size: 20, color: MagnupColors.muted),
              ]),
            ),
          ),
        ),
      if (ws.suspended) _Strip(icon: Icons.pause_circle_outline, text: l10n.supportSuspended, color: MagnupColors.danger),
      if (ws.over && ws.isAdmin) _Strip(icon: Icons.trending_up, text: l10n.supportOver, color: MagnupColors.warning),
    ];
    final name = Text(ws.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w800, fontSize: 17));
    return Material(
      color: MagnupColors.panel,
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        if (chosen != null)
          _BulkBar(session: session)
        else if (_searching)
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 8, 6, 4),
            child: Row(children: [
              Expanded(
                child: TextField(
                  controller: _q,
                  focusNode: _qFocus,
                  textInputAction: TextInputAction.search,
                  decoration: InputDecoration(isDense: true, hintText: l10n.supportSearchHint, prefixIcon: const Icon(Icons.search, size: 20)),
                  onChanged: (v) {
                    _wait?.cancel();
                    _wait = Timer(const Duration(milliseconds: 350), () => _search(v));
                  },
                  onSubmitted: _search,
                ),
              ),
              IconButton(tooltip: l10n.supportSearchClose, icon: const Icon(Icons.close, size: 20), onPressed: _close),
            ]),
          )
        else
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 6, 2),
          child: Row(children: [
            Expanded(
              child: sp.workspaces.length < 2
                  ? name
                  : _Menu<int>(
                      tooltip: l10n.supportSwitchWs,
                      value: ws.id,
                      items: [for (final w in sp.workspaces) (w.id, w.name)],
                      onSelected: (id) => app.supportOpenWs(session, id),
                      child: Row(children: [Flexible(child: name), const SizedBox(width: 4), Icon(Icons.unfold_more, size: 18, color: MagnupColors.muted)]),
                    ),
            ),
            IconButton(tooltip: l10n.supportSearch, icon: Icon(Icons.search, size: 20, color: MagnupColors.muted), onPressed: _open),
            PopupMenuButton<VoidCallback>(
              tooltip: l10n.supportListMenu,
              // My own state is on the button: whoever is away sees why nothing comes.
              icon: Badge(
                isLabelVisible: ws.canWrite && mine != 'online',
                smallSize: 9,
                backgroundColor: _presenceColor(mine),
                child: Icon(Icons.more_vert, size: 20, color: MagnupColors.muted),
              ),
              onSelected: (f) => f(),
              itemBuilder: (_) => [
                if (ws.canWrite) ...[
                  for (final a in const ['online', 'busy', 'away'])
                    PopupMenuItem(
                      value: () => _available(context, a),
                      child: Row(children: [
                        SizedBox(width: 19, child: Center(child: Container(width: 10, height: 10, decoration: BoxDecoration(color: _presenceColor(a), shape: BoxShape.circle)))),
                        const SizedBox(width: 12),
                        Expanded(child: Text(l10n.supportAvailability(a))),
                        if (a == mine) Icon(Icons.check, size: 18, color: MagnupColors.accent),
                      ]),
                    ),
                  const PopupMenuDivider(),
                ],
                _ThreadHeader._mi(Icons.people_alt_outlined, l10n.supportCustomers, () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => _CustomersPage(session: session)))),
                if (ws.canWrite && sp.convs.isNotEmpty) _ThreadHeader._mi(Icons.checklist, l10n.supportSelectMany, () => app.supportChoose(session, {})),
                _ThreadHeader._mi(Icons.notifications_outlined, l10n.supportNotices, () => showDialog<void>(context: context, builder: (_) => _NoticesDialog(session: session))),
                if (!plat.isAndroid && !plat.isMobileWeb) _ThreadHeader._mi(Icons.keyboard_outlined, l10n.supportShortcuts, () => showDialog<void>(context: context, builder: (_) => const _KeysDialog())),
                _ThreadHeader._mi(Icons.refresh, l10n.supportRefresh, () => app.supportReload(session)),
              ],
            ),
            if (ws.isAdmin)
              IconButton(
                tooltip: l10n.supportManage,
                icon: Icon(Icons.settings_outlined, size: 20, color: MagnupColors.muted),
                onPressed: () => _manage(context, null),
              ),
          ]),
        ),
        // Whose conversations: one segmented control, as wide as the list.
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 2, 12, 6),
          child: SegmentedButton<SupportFilter>(
            showSelectedIcon: false,
            style: ButtonStyle(
              visualDensity: VisualDensity.compact,
              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              // Three equal parts of a narrow list: the words need the room, not the edges.
              padding: const WidgetStatePropertyAll(EdgeInsets.symmetric(horizontal: 6)),
              textStyle: WidgetStatePropertyAll(Theme.of(context).textTheme.bodyMedium?.copyWith(fontSize: 13.5, fontWeight: FontWeight.w600)),
            ),
            segments: [
              ButtonSegment(value: SupportFilter.mine, label: seg(l10n.supportFilterMine, sp.waitingCount(mine: true) > 0)),
              ButtonSegment(value: SupportFilter.unassigned, label: seg(l10n.supportFilterUnassigned, fresh > 0)),
              ButtonSegment(value: SupportFilter.all, label: Text(l10n.supportFilterAll, maxLines: 1, overflow: TextOverflow.ellipsis)),
            ],
            selected: {sp.filter},
            onSelectionChanged: (v) => app.supportSetFilter(session, filter: v.first),
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 0, 8, 2),
          child: Row(children: [
            Expanded(
              child: Align(
                alignment: AlignmentDirectional.centerStart,
                child: _Menu<String>(
                tooltip: l10n.supportStatusLabel,
                value: sp.status,
                items: [for (final st in const ['open', 'pending', 'snoozed', 'resolved', 'all']) (st, st == 'all' ? l10n.supportStatusAll : supportStatusName(st))],
                onSelected: (st) => app.supportSetFilter(session, status: st),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  Icon(_statusIcon(sp.status), size: 15, color: _statusColor(sp.status)),
                  const SizedBox(width: 6),
                  Flexible(
                    child: Text(sp.status == 'all' ? l10n.supportStatusAll : supportStatusName(sp.status),
                        maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)),
                  ),
                  Icon(Icons.arrow_drop_down, size: 18, color: MagnupColors.muted),
                ]),
              ),
              ),
            ),
            if (sp.convs.isNotEmpty) Text('${sp.convs.length}${sp.more ? '+' : ''}', style: TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600, color: MagnupColors.muted)),
            const SizedBox(width: 4),
            Badge(
              isLabelVisible: sp.narrowed > 0,
              label: Text('${sp.narrowed}'),
              offset: const Offset(-2, 2),
              backgroundColor: MagnupColors.accent,
              textColor: MagnupColors.onAccent,
              child: IconButton(
                tooltip: l10n.supportNarrow,
                icon: Icon(Icons.filter_list, size: 20, color: sp.narrowed > 0 ? MagnupColors.accent : MagnupColors.muted),
                onPressed: () => _narrow(context),
              ),
            ),
          ]),
        ),
        if (sp.views.isNotEmpty && chosen == null)
          SizedBox(
            height: 40 * MediaQuery.textScalerOf(context).scale(1).clamp(1.0, 2.0),
            child: ListView(
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.fromLTRB(12, 0, 12, 6),
              children: [
                for (final v in sp.views)
                  Padding(
                    padding: const EdgeInsets.only(right: 6),
                    child: ChoiceChip(
                      visualDensity: VisualDensity.compact,
                      showCheckmark: false,
                      label: Text('${v['name']}'),
                      selected: sp.shows(v),
                      onSelected: (_) {
                        _q.clear();
                        app.supportView(session, sp.shows(v) ? const {'filter': 'mine', 'status': 'open'} : v);
                      },
                    ),
                  ),
              ],
            ),
          ),
        Divider(height: 1, color: MagnupColors.border),
        if (sp.error != null) Padding(padding: const EdgeInsets.all(12), child: Text(sp.error!, style: TextStyle(color: MagnupColors.danger))),
        Expanded(
          child: sp.convs.isEmpty
              ? (sp.loading ? const Center(child: CircularProgressIndicator()) : (strips.isEmpty ? _empty(context, ws) : ListView(children: [...strips, SizedBox(height: 340 * MediaQuery.textScalerOf(context).scale(1), child: _empty(context, ws))])))
              : ListView.builder(
                  padding: const EdgeInsets.symmetric(vertical: 6),
                  itemCount: strips.length + sp.convs.length + (sp.more ? 1 : 0),
                  itemBuilder: (context, n) {
                    if (n < strips.length) return strips[n];
                    final i = n - strips.length;
                    if (i == sp.convs.length) {
                      return TextButton(onPressed: () => app.supportMore(session), child: Text(l10n.supportLoadMore));
                    }
                    final c = sp.convs[i];
                    void pick() => app.supportChoose(session, chosen!.contains(c.id) ? {for (final x in chosen) if (x != c.id) x} : {...chosen, c.id});
                    return _ConvTile(
                      conv: c,
                      selected: chosen?.contains(c.id) ?? sp.openConv == c.id,
                      chosen: chosen?.contains(c.id),
                      typing: sp.typing[c.id],
                      channel: sp.inbox(c.inbox)?.kind,
                      onTap: chosen != null ? pick : () => app.supportOpen(session, c.id),
                      onHold: chosen == null && ws.canWrite ? () => app.supportChoose(session, {c.id}) : null,
                    );
                  },
                ),
        ),
      ]),
    );
  }
}

IconData _statusIcon(String s) => switch (s) {
      'open' => Icons.radio_button_unchecked,
      'pending' => Icons.hourglass_empty,
      'snoozed' => Icons.bedtime_outlined,
      'resolved' => Icons.check_circle_outline,
      _ => Icons.filter_list,
    };

Color _statusColor(String s) => switch (s) {
      'open' => MagnupColors.link,
      'pending' => MagnupColors.warning,
      'resolved' => MagnupColors.online,
      _ => MagnupColors.muted,
    };

/// A label that opens a list with the current choice ticked.
class _Menu<T> extends StatelessWidget {
  const _Menu({required this.value, required this.items, required this.onSelected, required this.child, required this.tooltip});
  final T value;
  final List<(T, String)> items;
  final ValueChanged<T> onSelected;
  final Widget child;
  final String tooltip;

  @override
  Widget build(BuildContext context) => PopupMenuButton<T>(
        tooltip: tooltip,
        position: PopupMenuPosition.under,
        borderRadius: BorderRadius.circular(8),
        onSelected: onSelected,
        itemBuilder: (_) => [for (final (v, t) in items) CheckedPopupMenuItem(value: v, checked: v == value, child: Text(t))],
        child: Padding(padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 5), child: child),
      );
}

class _ConvTile extends StatelessWidget {
  const _ConvTile({required this.conv, required this.selected, required this.onTap, this.channel, this.chosen, this.typing, this.onHold});
  final SupportConv conv;

  /// While choosing several: whether this one is.
  final bool? chosen;
  final SupportTyping? typing;
  final VoidCallback? onHold;
  final String? channel;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final c = conv;
    final unread = c.unread > 0;
    final sla = _SlaTag.of(c);
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
      child: Material(
        color: selected ? MagnupColors.accent.withValues(alpha: MagnupColors.palette.dark ? 0.16 : 0.10) : Colors.transparent,
        borderRadius: BorderRadius.circular(12),
        child: InkWell(
          borderRadius: BorderRadius.circular(12),
          onTap: onTap,
          onLongPress: onHold,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(10, 10, 10, 10),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              if (chosen case final on?)
                SizedBox(width: 42, height: 42, child: Checkbox(value: on, onChanged: (_) => onTap()))
              else
                _Initial(name: c.who, size: 40, channel: channel),
              const SizedBox(width: 12),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Row(children: [
                    Expanded(child: Text(c.who, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 14.5, fontWeight: unread ? FontWeight.w800 : FontWeight.w600))),
                    const SizedBox(width: 8),
                    Text(_when(c.updated), style: TextStyle(fontSize: 12, color: unread ? MagnupColors.accent : MagnupColors.muted, fontWeight: unread ? FontWeight.w700 : null)),
                  ]),
                  const SizedBox(height: 3),
                  Row(children: [
                    if (c.lastKind == 'out') Padding(padding: const EdgeInsets.only(right: 4), child: Icon(Icons.reply, size: 14, color: MagnupColors.muted)),
                    Expanded(
                      child: typing != null && typing!.user == null
                          ? Text(l10n.supportTypingShort, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13.5, height: 1.3, fontStyle: FontStyle.italic, color: MagnupColors.accent))
                          : Text((c.hit.isNotEmpty ? c.hit : c.lastText).replaceAll('\n', ' '),
                              maxLines: c.hit.isNotEmpty ? 2 : 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13.5, height: 1.3, color: unread ? MagnupColors.text : MagnupColors.muted)),
                    ),
                    if (unread)
                      Padding(
                        padding: const EdgeInsets.only(left: 8),
                        child: Badge(
                          label: Text(c.unread > 99 ? '99+' : '${c.unread}', style: const TextStyle(fontWeight: FontWeight.w700)),
                          backgroundColor: MagnupColors.accent,
                          textColor: MagnupColors.onAccent,
                        ),
                      ),
                  ]),
                  if (sla != null || c.csat != null || c.priority == 'urgent' || c.priority == 'high' || c.assignee != null || c.labels.isNotEmpty)
                    Padding(
                      padding: const EdgeInsets.only(top: 6),
                      child: Wrap(spacing: 5, runSpacing: 4, children: [
                        if (sla != null) sla,
                        if (c.csat case final r?) _Tag(l10n.supportCsatValue(r), color: _csatColor(r), icon: Icons.sentiment_satisfied_alt_outlined),
                        if (c.priority == 'urgent' || c.priority == 'high')
                          _Tag(l10n.supportPriorityName(c.priority), color: c.priority == 'urgent' ? MagnupColors.danger : MagnupColors.warning, icon: Icons.flag_outlined),
                        if (c.assignee != null) _Tag('@${c.assignee}') else if (c.bot) _Tag(l10n.supportBotOn),
                        for (final l in c.labels.take(2)) _Tag(l),
                        if (c.labels.length > 2) _Tag('+${c.labels.length - 2}'),
                      ]),
                    ),
                ]),
              ),
            ]),
          ),
        ),
      ),
    );
  }
}

/// Hues for customers' avatars: the same name always gets the same one, so a busy list can
/// be read at a glance. Chosen to read on the dark and the light themes.
const _hues = [Color(0xFF5B8DEF), Color(0xFF2BB39A), Color(0xFFE0883A), Color(0xFFC062D9), Color(0xFFE05A6E), Color(0xFF3FA7D6), Color(0xFF8C9B2E), Color(0xFFD4A72C)];

Color _hueOf(String name) {
  var h = 0;
  for (final c in name.toLowerCase().codeUnits) {
    h = (h * 31 + c) & 0x7fffffff;
  }
  return _hues[h % _hues.length];
}

IconData channelIcon(String? kind) => switch (kind) {
      'telegram' => Icons.send,
      'email' => Icons.mail_outline,
      'widget' => Icons.language,
      'whatsapp' => Icons.chat,
      'messenger' => Icons.forum_outlined,
      'instagram' => Icons.camera_alt_outlined,
      'matrix' => Icons.grid_view_rounded,
      'slack' => Icons.tag,
      'discord' => Icons.sports_esports_outlined,
      _ => Icons.api,
    };

class _Initial extends StatelessWidget {
  const _Initial({required this.name, this.size = 36, this.channel, this.square = false});
  final String name;
  final double size;

  /// The inbox kind, shown as a small badge (which channel the customer wrote on).
  final String? channel;

  /// A workspace rather than a person.
  final bool square;

  @override
  Widget build(BuildContext context) {
    final ch = name.trim().isEmpty ? '?' : upperCase(name.trim().characters.first);
    final hue = _hueOf(name);
    final avatar = Container(
      width: size,
      height: size,
      alignment: Alignment.center,
      decoration: BoxDecoration(color: hue.withValues(alpha: 0.18), borderRadius: BorderRadius.circular(square ? size * 0.28 : size)),
      child: Text(ch, style: TextStyle(fontWeight: FontWeight.w700, color: hue, fontSize: size * 0.42)),
    );
    if (channel == null) return avatar;
    final b = size * 0.46;
    return SizedBox(
      width: size + 2,
      height: size + 2,
      child: Stack(clipBehavior: Clip.none, children: [
        avatar,
        Positioned(
          right: -1,
          bottom: -1,
          child: Container(
            width: b,
            height: b,
            decoration: BoxDecoration(color: _channelHue(channel!), shape: BoxShape.circle, border: Border.all(color: MagnupColors.panel, width: 2)),
            child: Icon(channelIcon(channel), size: b * 0.5, color: Colors.white),
          ),
        ),
      ]),
    );
  }
}

/// The nearest SLA deadline: shown when it is within an hour (orange) or missed (red).
class _SlaTag {
  static Widget? of(SupportConv c, {int? now}) {
    if (c.status == 'resolved') return null;
    final due = c.dueNext;
    if (due == null) return null;
    final left = due - (now ?? DateTime.now().millisecondsSinceEpoch);
    if (left > 3600 * 1000) return null;
    if (left <= 0) return _Tag(l10n.supportSlaMissed, color: MagnupColors.danger, icon: Icons.timer_off_outlined);
    final m = (left / 60000).ceil();
    return _Tag(l10n.supportSlaLeft(m), color: MagnupColors.warning, icon: Icons.timer_outlined);
  }
}

class _Tag extends StatelessWidget {
  const _Tag(this.text, {this.color, this.icon});
  final String text;
  final Color? color;
  final IconData? icon;

  @override
  Widget build(BuildContext context) {
    final c = color ?? MagnupColors.muted;
    final label = Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 11.5, color: c, fontWeight: FontWeight.w600));
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
      decoration: BoxDecoration(color: c.withValues(alpha: 0.13), borderRadius: BorderRadius.circular(6)),
      child: icon == null
          ? label
          : Row(mainAxisSize: MainAxisSize.min, children: [Icon(icon, size: 12, color: c), const SizedBox(width: 3), Flexible(child: label)]),
    );
  }
}

String _when(int ms) {
  final t = DateTime.fromMillisecondsSinceEpoch(ms);
  final now = DateTime.now();
  String two(int n) => n.toString().padLeft(2, '0');
  if (t.year == now.year && t.month == now.month && t.day == now.day) return '${two(t.hour)}:${two(t.minute)}';
  return '${two(t.day)}.${two(t.month)}';
}

/// The time of day (a conversation shows its days as lines).
String _clock(int ms) {
  final t = DateTime.fromMillisecondsSinceEpoch(ms);
  return '${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}';
}

bool _sameDay(int a, int b) {
  final x = DateTime.fromMillisecondsSinceEpoch(a), y = DateTime.fromMillisecondsSinceEpoch(b);
  return x.year == y.year && x.month == y.month && x.day == y.day;
}

class _DayLine extends StatelessWidget {
  const _DayLine({required this.ms});
  final int ms;

  @override
  Widget build(BuildContext context) {
    final now = DateTime.now();
    final t = DateTime.fromMillisecondsSinceEpoch(ms);
    final today = DateTime(now.year, now.month, now.day);
    final day = DateTime(t.year, t.month, t.day);
    final label = day == today
        ? l10n.supportToday
        : day == today.subtract(const Duration(days: 1))
            ? l10n.supportYesterday
            : MaterialLocalizations.of(context).formatMediumDate(t);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 10),
      child: Center(
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
          decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border)),
          child: Text(label, style: TextStyle(fontSize: 11.5, color: MagnupColors.muted, fontWeight: FontWeight.w600)),
        ),
      ),
    );
  }
}

// ------------------------------------------------------------------ one conversation

class _Thread extends StatefulWidget {
  const _Thread({super.key, required this.session, required this.conv, this.onBack, this.details = false});
  final AccountSession session;
  final SupportConv conv;
  final VoidCallback? onBack;

  /// The customer's details have no column of their own here: the header opens them.
  final bool details;

  @override
  State<_Thread> createState() => _ThreadState();
}

class _ThreadState extends State<_Thread> {
  // Each conversation keeps what was being written in it: a reply never ends up with the
  // wrong customer.
  late final _text = TextEditingController(text: widget.session.support.drafts[widget.conv.id]);
  final _focus = FocusNode();
  bool _note = false;
  bool _sending = false;

  /// Photos and files that go with what is being written.
  final List<_Upload> _files = [];

  Future<void> _attach() async {
    final picked = await openFiles();
    if (!mounted) return;
    for (final f in picked.take(10 - _files.length)) {
      var path = f.path;
      // In the browser a picked file has no path: its bytes are kept until they are up.
      if (plat.isWeb) {
        path = 'upload/${DateTime.now().microsecondsSinceEpoch}/${f.name}';
        await plat.writeBytes(path, await f.readAsBytes());
      }
      if (!mounted) return;
      final u = _Upload(f.name);
      setState(() => _files.add(u));
      unawaited(AppScope.read(context).supportUpload(widget.session, path).then((r) {
        if (!mounted) return;
        setState(() {
          u.id = r.$1;
          if (r.$1 == null) _files.remove(u);
        });
        if (r.$2 != null) _toast(context, r.$2);
      }));
    }
  }

  bool get _ready => (_text.text.trim().isNotEmpty || _files.isNotEmpty) && _files.every((f) => f.id != null) && !_sending;

  void _key() {
    final k = _KeysState.compose.value;
    if (k == null || !mounted || !(widget.session.support.ws?.canWrite ?? false)) return;
    setState(() => _note = k == 'note');
    _focus.requestFocus();
  }

  /// The assistant is at work.
  bool _asking = false;

  /// Customers' messages translated for the reader, by message.
  final Map<int, String> _translated = {};

  /// Asks the assistant; its text replaces what is in the box, with a way back.
  Future<void> _assist(String what, [Map<String, dynamic> params = const {}]) async {
    if (_asking) return;
    setState(() => _asking = true);
    final (r, err) = await AppScope.read(context).supportAsk(widget.session, what, {'conversation': widget.conv.id, ...params});
    if (!mounted) return;
    setState(() => _asking = false);
    final t = r?['text'];
    if (t is! String) return _toast(context, err);
    if (what == 'summary') {
      await showDialog<void>(context: context, builder: (_) => _SummaryDialog(text: t));
      return;
    }
    final before = _text.text;
    void put(String t) {
      _text.value = TextEditingValue(text: t, selection: TextSelection.collapsed(offset: t.length));
      _focus.requestFocus();
    }

    put(t);
    if (before.trim().isEmpty) return;
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(
      content: Text(l10n.supportAiReplaced),
      action: SnackBarAction(label: l10n.commonUndo, onPressed: () { if (mounted) put(before); }),
    ));
  }

  Future<void> _translate(SupportMsg m) async {
    if (_translated.containsKey(m.id)) {
      setState(() => _translated.remove(m.id));
      return;
    }
    setState(() => _translated[m.id] = '…');
    final (r, err) = await AppScope.read(context).supportAsk(widget.session, 'rewrite', {'text': m.text, 'how': 'translate', 'to': L10n.isTurkish ? 'tr' : 'en'});
    if (!mounted) return;
    final t = r?['text'];
    setState(() => t is String ? _translated[m.id] = t : _translated.remove(m.id));
    if (t is! String) _toast(context, err);
  }

  @override
  void initState() {
    super.initState();
    _text.addListener(() {
      final d = widget.session.support.drafts;
      final before = d[widget.conv.id] ?? '';
      _text.text.isEmpty ? d.remove(widget.conv.id) : d[widget.conv.id] = _text.text;
      if (_text.text.isNotEmpty && _text.text != before && _focus.hasFocus && !_text.text.startsWith('/')) AppScope.read(context).supportTyping(widget.session, widget.conv.id, note: _note);
      setState(() {});
    });
    _focus.addListener(() => setState(() {}));
    _KeysState.compose.addListener(_key);
  }

  @override
  void dispose() {
    _KeysState.compose.removeListener(_key);
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  Future<void> _send() async {
    if (!_ready) return;
    final app = AppScope.read(context);
    final t = _text.text.trim(), files = [for (final f in _files) f.id!];
    final seen = widget.session.support.messages[widget.conv.id]?.lastOrNull?.id;
    setState(() => _sending = true);
    var (err, taken) = await app.supportSend(widget.session, widget.conv.id, t, note: _note, files: files, seen: _note ? null : seen);
    if (!mounted) return;
    // Somebody answered while this was being written: the customer need not hear it twice.
    if (taken) {
      setState(() => _sending = false);
      if (!await _confirm(context, l10n.supportAnsweredTitle, '$err. ${l10n.supportAnsweredText}', action: l10n.supportSendAnyway) || !mounted) return;
      setState(() => _sending = true);
      (err, _) = await app.supportSend(widget.session, widget.conv.id, t, note: _note, files: files);
      if (!mounted) return;
    }
    setState(() => _sending = false);
    if (err != null) {
      _toast(context, err);
    } else {
      _files.clear();
      _text.clear();
      _focus.requestFocus();
    }
  }

  Future<void> _pickTemplate(BuildContext context) async {
    final s = widget.session;
    final list = s.support.inbox(widget.conv.inbox)?.templates ?? const <SupportTemplate>[];
    final r = await showDialog<(SupportTemplate, List<String>)>(context: context, builder: (_) => _TemplateDialog(templates: list));
    if (r == null || !mounted) return;
    final err = await AppScope.read(this.context).supportSendTemplate(s, widget.conv.id, r.$1, r.$2);
    if (mounted) _toast(this.context, err);
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = widget.session;
    final c = widget.conv;
    final ws = s.support.ws!;
    final msgs = s.support.messages[c.id];
    final suggestions = _note ? const <SupportCanned>[] : s.support.cannedFor(_text.text);
    final named = _note ? _naming() : const <SupportMember>[];
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _ThreadHeader(session: s, conv: c, onBack: widget.onBack, details: widget.details),
      Divider(height: 1, color: MagnupColors.border),
      // What is under the messages never pushes itself off a small screen (a keyboard, a phone on
      // its side, large text): it takes what room there is, and scrolls.
      Expanded(
        child: LayoutBuilder(
          builder: (context, room) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            // The call with this customer, over the conversation.
            if (app.call case final k? when k.accountId == s.info.id && k.guest?.conversation == c.id && k.state == 'active')
              Expanded(flex: app.voiceFocus ? 20 : 2, child: VoiceRoomPanel(session: s, buffer: Buffer(k.peer), callRoom: k.room)),
            Expanded(
              child: msgs == null
                  ? const Center(child: CircularProgressIndicator())
                  : ListView.builder(
                      reverse: true,
                      padding: EdgeInsets.symmetric(horizontal: widget.onBack == null ? 24 : 12, vertical: 14),
                      itemCount: msgs.length + ((s.support.moreMessages[c.id] ?? false) ? 1 : 0),
                      itemBuilder: (context, i) {
                        if (i == msgs.length) {
                          return Center(child: TextButton(onPressed: () => app.supportOlder(s, c.id), child: Text(l10n.supportOlder)));
                        }
                        final m = msgs[msgs.length - 1 - i];
                        final older = msgs.length - 2 - i >= 0 ? msgs[msgs.length - 2 - i] : null;
                        // The same person going on within a few minutes: no name again, a smaller gap.
                        final goesOn = older != null && older.ask == null && m.ask == null && older.kind == m.kind && older.author == m.author && older.auto == m.auto && older.bot == m.bot && m.created - older.created < 5 * 60000 && _sameDay(older.created, m.created);
                        final bubble = _Bubble(msg: m, onChannel: m.ask?.root == null ? null : () => _toChannel(context, s, m.ask!), server: s.info.magnup?.server ?? '', goesOn: goesOn, translation: _translated[m.id], onTranslate: ws.ai && ws.canWrite && m.kind == 'in' && m.text.isNotEmpty ? () => _translate(m) : null);
                        // A new day: its date above its first message.
                        if (older != null && _sameDay(older.created, m.created)) return bubble;
                        return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [_DayLine(ms: m.created), bubble]);
                      },
                    ),
            ),
            ConstrainedBox(
              constraints: BoxConstraints(maxHeight: room.maxHeight),
              child: SingleChildScrollView(
                reverse: true,
                child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
                  if (s.support.typing[c.id] case final t?)
                    Padding(
                      padding: EdgeInsets.fromLTRB(widget.onBack == null ? 26 : 16, 0, 16, 6),
                      child: Text(
                        t.user == null ? l10n.supportTyping(c.who) : (t.note ? l10n.supportTypingNote('@${t.user}') : l10n.supportTypingReply('@${t.user}')),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 12.5, fontStyle: FontStyle.italic, color: t.user == null || t.note ? MagnupColors.muted : MagnupColors.warning),
                      ),
                    ),
                  // "@" in a note: colleagues to call.
                  if (named.isNotEmpty)
                    Container(
                      constraints: const BoxConstraints(maxHeight: 200),
                      decoration: BoxDecoration(border: Border(top: BorderSide(color: MagnupColors.border))),
                      child: ListView(shrinkWrap: true, padding: EdgeInsets.zero, children: [
                        for (final m in named) ListTile(dense: true, leading: _Initial(name: m.shown, size: 28), title: Text(m.shown, style: const TextStyle(fontWeight: FontWeight.w600)), subtitle: Text('@${m.user}'), onTap: () => _call(m.user)),
                      ]),
                    ),
                  if (suggestions.isNotEmpty)
                    Container(
                      constraints: const BoxConstraints(maxHeight: 200),
                      decoration: BoxDecoration(border: Border(top: BorderSide(color: MagnupColors.border))),
                      child: ListView(shrinkWrap: true, children: [
                        for (final q in suggestions)
                          ListTile(
                            dense: true,
                            title: Text('/${q.short}', style: const TextStyle(fontWeight: FontWeight.w700)),
                            subtitle: Text(q.text, maxLines: 2, overflow: TextOverflow.ellipsis),
                            onTap: () => _useCanned(q),
                          ),
                      ]),
                    ),
                  // WhatsApp after 24 hours: only an approved template (a note is still fine).
                  if (ws.canWrite && s.support.windowClosed(c))
                    Container(
                      color: MagnupColors.accent.withValues(alpha: 0.08),
                      padding: const EdgeInsets.fromLTRB(12, 8, 8, 8),
                      child: Wrap(spacing: 8, runSpacing: 6, crossAxisAlignment: WrapCrossAlignment.center, alignment: WrapAlignment.spaceBetween, children: [
                        Row(mainAxisSize: MainAxisSize.min, children: [
                          Icon(Icons.schedule, size: 18, color: MagnupColors.accent),
                          const SizedBox(width: 8),
                          Flexible(child: Text(l10n.supportWindowBanner, style: const TextStyle(fontSize: 13))),
                        ]),
                        FilledButton.tonalIcon(
                          icon: const Icon(Icons.description_outlined, size: 18),
                          label: Text(l10n.supportChooseTemplate),
                          onPressed: () => _pickTemplate(context),
                        ),
                      ]),
                    ),
                  if (ws.canWrite) _composer(context),
                ]),
              ),
            ),
          ]),
        ),
      ),
    ]);
  }

  /// Colleagues whose name starts with the "@…" at the cursor.
  List<SupportMember> _naming() {
    final m = RegExp(r'(^|\s)@([\w.\-]*)$').firstMatch(_text.text.substring(0, _text.selection.isValid ? _text.selection.start : _text.text.length));
    if (m == null) return const [];
    final q = m.group(2)!.toLowerCase();
    return [for (final x in widget.session.support.members) if (x.user != widget.session.nick && (x.user.toLowerCase().startsWith(q) || x.displayName.toLowerCase().startsWith(q))) x].take(6).toList();
  }

  void _call(String user) {
    final at = _text.selection.isValid ? _text.selection.start : _text.text.length;
    final before = _text.text.substring(0, at).replaceFirst(RegExp(r'@[\w.\-]*$'), '@$user ');
    _text.value = TextEditingValue(text: before + _text.text.substring(at), selection: TextSelection.collapsed(offset: before.length));
    _focus.requestFocus();
  }

  /// A canned reply, its `{{…}}` filled in: the agent sees what will go out.
  Future<void> _useCanned(SupportCanned q) async {
    final app = AppScope.read(context);
    final sp = widget.session.support;
    if (q.text.contains('{{') && sp.contacts[widget.conv.contactId] == null) await app.supportContact(widget.session, widget.conv.contactId);
    if (!mounted) return;
    final t = sp.fill(q.text, widget.conv, sp.members.where((m) => m.user == widget.session.nick).firstOrNull?.shown ?? widget.session.nick ?? '');
    _text.value = TextEditingValue(text: t, selection: TextSelection.collapsed(offset: t.length));
    _focus.requestFocus();
  }

  Future<void> _emoji(BuildContext at) async {
    final box = at.findRenderObject() as RenderBox;
    final e = await showEmojiPicker(context, box.localToGlobal(Offset.zero), full: true);
    if (e == null || !mounted) return;
    final s = _text.selection.isValid ? _text.selection : TextSelection.collapsed(offset: _text.text.length);
    _text.value = TextEditingValue(text: _text.text.replaceRange(s.start, s.end, e), selection: TextSelection.collapsed(offset: s.start + e.length));
    _focus.requestFocus();
  }

  Future<void> _macro() async {
    final sp = widget.session.support;
    final m = await _choose<SupportMacro>(context, l10n.supportMacros, null, [for (final x in sp.macros) (x, x.name, _IconTile(Icons.playlist_play, color: MagnupColors.accent))]);
    if (m == null || !mounted) return;
    final err = await AppScope.read(context).supportAct(widget.session, 'support.macro.run', {'macro': m.id, 'conversation': widget.conv.id});
    // What it did is in the conversation.
    if (mounted) _toast(context, err);
  }

  /// The reply box: a card with reply / private note on top, the text, then what can be done.
  Widget _composer(BuildContext context) {
    final wide = widget.onBack == null;
    final empty = _text.text.trim().isEmpty;
    final edge = _note ? MagnupColors.warning.withValues(alpha: 0.6) : (_focus.hasFocus ? MagnupColors.accent.withValues(alpha: 0.7) : MagnupColors.border);
    const none = OutlineInputBorder(borderSide: BorderSide.none);
    final mode = SegmentedButton<bool>(
      showSelectedIcon: false,
      style: ButtonStyle(
        visualDensity: VisualDensity.compact,
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        textStyle: WidgetStatePropertyAll(Theme.of(context).textTheme.bodyMedium?.copyWith(fontSize: 13, fontWeight: FontWeight.w600)),
      ),
      segments: [
        ButtonSegment(value: false, label: Text(l10n.supportReply), icon: const Icon(Icons.reply, size: 16)),
        ButtonSegment(value: true, label: Text(l10n.supportNote), icon: const Icon(Icons.lock_outline, size: 16)),
      ],
      selected: {_note},
      onSelectionChanged: (v) => setState(() => _note = v.first),
    );
    final canned = _note || widget.session.support.canned.isEmpty
        ? null
        : IconButton(
            tooltip: l10n.supportCanned,
            visualDensity: VisualDensity.compact,
            icon: Icon(Icons.bolt_outlined, size: 20, color: MagnupColors.muted),
            onPressed: () {
              // "/" lists them all; typing narrows them.
              if (empty) _text.text = '/';
              _text.selection = TextSelection.collapsed(offset: _text.text.length);
              _focus.requestFocus();
            },
          );
    final clip = IconButton(
      tooltip: l10n.supportAttach,
      visualDensity: VisualDensity.compact,
      icon: Icon(Icons.attach_file, size: 20, color: MagnupColors.muted),
      onPressed: _files.length >= 10 ? null : _attach,
    );
    final macros = widget.session.support.macros.isEmpty
        ? null
        : IconButton(tooltip: l10n.supportMacros, visualDensity: VisualDensity.compact, icon: Icon(Icons.playlist_play, size: 22, color: MagnupColors.muted), onPressed: _macro);
    final assist = widget.session.support.ws!.ai ? _AssistButton(busy: _asking, hasText: !empty, note: _note, onAsk: _assist) : null;
    final field = CallbackShortcuts(
      bindings: {const SingleActivator(LogicalKeyboardKey.enter, control: true): _send},
      child: TextField(
        controller: _text,
        focusNode: _focus,
        minLines: wide ? 2 : 1,
        maxLines: wide ? 8 : 5,
        maxLength: 20000,
        buildCounter: (_, {required currentLength, required isFocused, maxLength}) => null,
        decoration: InputDecoration(
          hintText: _note ? l10n.supportNoteHint : (wide ? l10n.supportReplyHint : l10n.supportReplyHintShort),
          hintMaxLines: 1,
          filled: false,
          border: none,
          enabledBorder: none,
          focusedBorder: none,
          contentPadding: const EdgeInsets.fromLTRB(14, 12, 14, 10),
        ),
      ),
    );
    final send = IconButton.filled(
      tooltip: l10n.supportSend,
      style: IconButton.styleFrom(
        backgroundColor: _note ? MagnupColors.warning : MagnupColors.accent,
        foregroundColor: _note ? const Color(0xFF111111) : MagnupColors.onAccent,
        disabledBackgroundColor: MagnupColors.panel2,
        disabledForegroundColor: MagnupColors.muted,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
      ),
      onPressed: _ready ? _send : null,
      icon: _sending ? const SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2)) : const Icon(Icons.send, size: 19),
    );
    return Padding(
      padding: EdgeInsets.fromLTRB(wide ? 20 : 10, 4, wide ? 20 : 10, wide ? 18 : 10),
      child: AnimatedContainer(
        duration: const Duration(milliseconds: 120),
        decoration: BoxDecoration(
          color: _note ? Color.alphaBlend(MagnupColors.warning.withValues(alpha: 0.10), MagnupColors.panel) : MagnupColors.panel,
          borderRadius: BorderRadius.circular(14),
          border: Border.all(color: edge, width: 1.2),
        ),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(8, 8, 6, 0),
            child: Row(children: [
              // Scales down rather than overflowing on a narrow phone with large text.
              Expanded(child: Align(alignment: AlignmentDirectional.centerStart, child: FittedBox(fit: BoxFit.scaleDown, child: mode))),
              if (!wide) clip,
              if (!wide && macros != null) macros,
              if (!wide && assist != null) assist,
              if (!wide && canned != null) canned,
            ]),
          ),
          if (_files.isNotEmpty)
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 8, 12, 0),
              child: Wrap(spacing: 6, runSpacing: 6, children: [
                for (final f in _files)
                  InputChip(
                    avatar: f.id == null ? const SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2)) : const Icon(Icons.attach_file, size: 16),
                    label: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 180), child: Text(f.name, maxLines: 1, overflow: TextOverflow.ellipsis)),
                    deleteButtonTooltipMessage: l10n.commonRemove,
                    onDeleted: () => setState(() => _files.remove(f)),
                  ),
              ]),
            ),
          if (wide) ...[
            field,
            Padding(
              padding: const EdgeInsets.fromLTRB(6, 0, 8, 8),
              child: Row(children: [
                clip,
                Builder(
                  builder: (context) => IconButton(
                    tooltip: l10n.supportEmoji,
                    visualDensity: VisualDensity.compact,
                    icon: Icon(Icons.emoji_emotions_outlined, size: 20, color: MagnupColors.muted),
                    onPressed: () => _emoji(context),
                  ),
                ),
                if (assist != null) assist,
                if (canned != null) canned,
                if (macros != null) macros,
                IconButton(
                  tooltip: l10n.supportAskTeam,
                  visualDensity: VisualDensity.compact,
                  icon: Icon(Icons.forum_outlined, size: 20, color: MagnupColors.muted),
                  onPressed: () => _askTeam(context, widget.session, widget.conv),
                ),
                Expanded(
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 12),
                    child: Text(l10n.supportSendKeys, textAlign: TextAlign.end, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
                  ),
                ),
                send,
              ]),
            ),
          ] else
            // A phone: the button next to the text, so more of the conversation stays in view.
            Row(crossAxisAlignment: CrossAxisAlignment.end, children: [Expanded(child: field), Padding(padding: const EdgeInsets.fromLTRB(0, 4, 8, 8), child: send)]),
        ]),
      ),
    );
  }
}

/// A file on its way to the server ([id]: it is there).
class _Upload {
  _Upload(this.name);
  final String name;
  String? id;
}

class _ThreadHeader extends StatelessWidget {
  const _ThreadHeader({required this.session, required this.conv, this.onBack, this.details = false});
  final AccountSession session;
  final SupportConv conv;
  final VoidCallback? onBack;
  final bool details;

  /// The customer's details where they have no column: a sheet on a phone, else a window.
  void _details(BuildContext context) {
    Widget pane(BuildContext ctx) {
      AppScope.of(ctx);
      return _ContactPane(session: session, conv: session.support.conv(conv.id) ?? conv);
    }

    if (MediaQuery.sizeOf(context).width < 600) {
      showModalBottomSheet<void>(
        context: context,
        isScrollControlled: true,
        showDragHandle: true,
        useSafeArea: true,
        backgroundColor: MagnupColors.panel,
        builder: (ctx) => SizedBox(height: MediaQuery.sizeOf(ctx).height * 0.75, child: Builder(builder: pane)),
      );
    } else {
      showDialog<void>(
        context: context,
        builder: (ctx) => Dialog(
          clipBehavior: Clip.antiAlias,
          child: SizedBox(width: 380, height: min(640, MediaQuery.sizeOf(ctx).height * 0.85), child: Builder(builder: pane)),
        ),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final c = conv;
    final sp = session.support;
    final ws = sp.ws!;
    Future<void> act(String m, Map<String, dynamic> p) async => _toast(context, await app.supportAct(session, m, {'conversation': c.id, ...p}));
    final now = DateTime.now();
    final tomorrow = DateTime(now.year, now.month, now.day + 1, 9);
    final narrow = MediaQuery.sizeOf(context).width < 600;
    final resolve = c.status != 'resolved';
    final inbox = sp.inbox(c.inbox);
    final canCall = inbox?.kind == 'widget' && inbox!.enabled && inbox.calls && app.call == null;
    final guest = CallGuest(c.who, ws.id, c.id);
    // The customer's name comes first: what does not fit beside it is in the menu.
    final scale = MediaQuery.textScalerOf(context).scale(1);
    bool videoShown(double w) => w >= (c.assignee == null ? 640 : 540) * scale;
    bool voiceShown(double w) => videoShown(w) || c.assignee != null && w >= 350 * scale;
    void take() => act('support.conv.assign', {'user': session.nick});
    void toggle() => act('support.conv.status', {'status': resolve ? 'resolved' : 'open'});
    return Container(
      color: MagnupColors.panel,
      padding: EdgeInsets.fromLTRB(onBack != null ? 4 : 14, 8, 8, 8),
      child: LayoutBuilder(builder: (context, room) => Row(children: [
        if (onBack != null) IconButton(tooltip: MaterialLocalizations.of(context).backButtonTooltip, icon: const Icon(Icons.arrow_back), onPressed: onBack),
        Expanded(
          child: InkWell(
            borderRadius: BorderRadius.circular(10),
            onTap: details ? () => _details(context) : null,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
              child: Row(children: [
                _Initial(name: c.who, size: 38, channel: sp.inbox(c.inbox)?.kind),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                    Text(c.who, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 16)),
                    const SizedBox(height: 2),
                    LayoutBuilder(builder: (context, box) => Row(children: [
                      if (_SlaTag.of(c) case final t?) ...[ConstrainedBox(constraints: BoxConstraints(maxWidth: box.maxWidth * 0.6), child: t), const SizedBox(width: 6)],
                      Expanded(
                        child: Text(
                          [supportStatusName(c.status), c.bot ? l10n.supportBotOn : (c.assignee == null ? l10n.supportFilterUnassigned : '@${c.assignee}'), if (sp.inbox(c.inbox) case final i?) i.name].join(' · '),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(fontSize: 12.5, color: MagnupColors.muted),
                        ),
                      ),
                    ])),
                  ]),
                ),
              ]),
            ),
          ),
        ),
        if (ws.canWrite) ...[
          const SizedBox(width: 6),
          // The visitor of a site can be called, without an account.
          if (canCall && voiceShown(room.maxWidth)) IconButton(tooltip: l10n.supportCallVoice, icon: const Icon(Icons.call_outlined), onPressed: () => _callVisitor(context, session, guest, video: false)),
          if (canCall && videoShown(room.maxWidth)) IconButton(tooltip: l10n.supportCallVideo, icon: const Icon(Icons.videocam_outlined), onPressed: () => _callVisitor(context, session, guest, video: true)),
          // Nobody has it: taking it is the first thing to do.
          if (c.assignee == null && resolve)
            if (room.maxWidth < 480 * MediaQuery.textScalerOf(context).scale(1))
              IconButton(tooltip: l10n.supportTake, icon: Icon(Icons.how_to_reg_outlined, color: MagnupColors.accent), onPressed: take)
            else
              Padding(
                padding: const EdgeInsets.only(right: 8),
                child: FilledButton.icon(
                  style: FilledButton.styleFrom(padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12)),
                  icon: const Icon(Icons.how_to_reg_outlined, size: 18),
                  label: Text(l10n.supportTake),
                  onPressed: take,
                ),
              ),
          if (narrow)
            IconButton(
              tooltip: resolve ? l10n.supportResolve : l10n.supportReopen,
              icon: Icon(resolve ? Icons.check_circle_outline : Icons.undo, color: resolve ? MagnupColors.online : null),
              onPressed: toggle,
            )
          else
            OutlinedButton.icon(
              style: OutlinedButton.styleFrom(padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12)),
              icon: Icon(resolve ? Icons.check_circle_outline : Icons.undo, size: 18, color: resolve ? MagnupColors.online : null),
              label: Text(resolve ? l10n.supportResolve : l10n.supportReopen),
              onPressed: toggle,
            ),
          PopupMenuButton<void Function()>(
            tooltip: l10n.supportMore,
            icon: const Icon(Icons.more_vert),
            onSelected: (f) => f(),
            itemBuilder: (_) => [
              if (canCall && !voiceShown(room.maxWidth)) _mi(Icons.call_outlined, l10n.supportCallVoice, () => _callVisitor(context, session, guest, video: false)),
              if (canCall && !videoShown(room.maxWidth)) _mi(Icons.videocam_outlined, l10n.supportCallVideo, () => _callVisitor(context, session, guest, video: true)),
              if (details) ...[_mi(Icons.person_outline, l10n.supportDetails, () => _details(context)), const PopupMenuDivider()],
              if (c.assignee != session.nick) _mi(Icons.how_to_reg_outlined, l10n.supportAssignMe, take),
              _mi(Icons.forum_outlined, l10n.supportAskTeam, () => _askTeam(context, session, c)),
              _mi(Icons.person_add_alt, l10n.supportAssign, () => _pickAssignee(context, session, c)),
              if (c.assignee != null) _mi(Icons.person_off_outlined, l10n.supportAssignNobody, () => act('support.conv.assign', {'user': null})),
              const PopupMenuDivider(),
              if (c.status != 'pending') _mi(Icons.hourglass_empty, l10n.supportMarkPending, () => act('support.conv.status', {'status': 'pending'})),
              _mi(Icons.schedule, l10n.supportSnooze1h, () => act('support.conv.status', {'status': 'snoozed', 'snooze_until': now.add(const Duration(hours: 1)).millisecondsSinceEpoch})),
              _mi(Icons.bedtime_outlined, l10n.supportSnoozeTomorrow, () => act('support.conv.status', {'status': 'snoozed', 'snooze_until': tomorrow.millisecondsSinceEpoch})),
              const PopupMenuDivider(),
              _mi(Icons.flag_outlined, l10n.supportPriority, () => _pickPriority(context, session, c)),
              _mi(Icons.label_outline, l10n.supportLabels, () => _editLabels(context, session, c)),
            ],
          ),
        ],
      ])),
    );
  }

  static PopupMenuItem<void Function()> _mi(IconData icon, String text, void Function() f) =>
      PopupMenuItem(value: f, child: Row(children: [Icon(icon, size: 19, color: MagnupColors.muted), const SizedBox(width: 12), Flexible(child: Text(text))]));
}

/// A window with a few choices, the current one ticked.
Future<T?> _choose<T>(BuildContext context, String title, T? current, List<(T, String, Widget)> items) => showDialog<T>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(title),
        contentPadding: const EdgeInsets.fromLTRB(12, 12, 12, 16),
        content: SizedBox(
          width: 360,
          child: SingleChildScrollView(
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              for (final (v, text, icon) in items)
                ListTile(
                  contentPadding: const EdgeInsets.symmetric(horizontal: 12),
                  leading: icon,
                  title: Text(text, style: const TextStyle(fontWeight: FontWeight.w600)),
                  trailing: v == current ? Icon(Icons.check, size: 20, color: MagnupColors.accent) : null,
                  onTap: () => Navigator.pop(ctx, v),
                ),
            ]),
          ),
        ),
      ),
    );

Future<void> _pickAssignee(BuildContext context, AccountSession session, SupportConv c) async {
  final app = AppScope.read(context);
  final people = session.support.members.where((m) => supportRank(m.role) >= supportRank('agent'));
  final who = await _choose<String>(context, l10n.supportAssign, c.assignee, [for (final m in people) (m.user, '${m.shown} (@${m.user})', _Presence(availability: m.availability, child: _Initial(name: m.shown, size: 34)))]);
  if (who == null || !context.mounted) return;
  _toast(context, await app.supportAct(session, 'support.conv.assign', {'conversation': c.id, 'user': who}));
}

Color _priorityColor(String p) => switch (p) { 'urgent' => MagnupColors.danger, 'high' => MagnupColors.warning, 'medium' => MagnupColors.link, _ => MagnupColors.muted };

Future<void> _pickPriority(BuildContext context, AccountSession session, SupportConv c) async {
  final app = AppScope.read(context);
  final p = await _choose<String>(context, l10n.supportPriority, c.priority, [
    for (final x in const ['urgent', 'high', 'medium', 'low', 'none']) (x, l10n.supportPriorityName(x), Icon(x == 'none' ? Icons.outlined_flag : Icons.flag, size: 20, color: _priorityColor(x))),
  ]);
  if (p == null || !context.mounted) return;
  _toast(context, await app.supportAct(session, 'support.conv.priority', {'conversation': c.id, 'priority': p}));
}

Future<void> _editLabels(BuildContext context, AccountSession session, SupportConv c) =>
    showDialog<void>(context: context, builder: (_) => _LabelsDialog(session: session, convId: c.id));

class _LabelsDialog extends StatefulWidget {
  const _LabelsDialog({required this.session, required this.convId});
  final AccountSession session;
  final int convId;

  @override
  State<_LabelsDialog> createState() => _LabelsDialogState();
}

class _LabelsDialogState extends State<_LabelsDialog> {
  final _add = TextEditingController();

  @override
  void dispose() {
    _add.dispose();
    super.dispose();
  }

  void _submit(String v) {
    if (v.trim().isEmpty) return;
    _add.clear();
    _change(add: v.trim());
  }

  Future<void> _change({String? add, String? remove}) async {
    final err = await AppScope.read(context).supportAct(widget.session, 'support.conv.labels', {
      'conversation': widget.convId,
      if (add != null) 'add': [add],
      if (remove != null) 'remove': [remove],
    });
    if (!mounted) return;
    if (err != null) _toast(context, err);
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final labels = widget.session.support.conv(widget.convId)?.labels ?? const <String>[];
    return AlertDialog(
      title: Text(l10n.supportLabels),
      scrollable: true,
      content: SizedBox(
        width: 360,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          if (labels.isEmpty)
            Text(l10n.supportNoLabels, style: TextStyle(color: MagnupColors.muted))
          else
            Wrap(spacing: 8, runSpacing: 8, children: [for (final l in labels) InputChip(label: Text(l), deleteButtonTooltipMessage: l10n.commonRemove, onDeleted: () => _change(remove: l))]),
          const SizedBox(height: 16),
          TextField(
            controller: _add,
            maxLength: 40,
            decoration: InputDecoration(
              labelText: l10n.supportAddLabel,
              counterText: '',
              suffixIcon: IconButton(tooltip: l10n.commonAdd, icon: Icon(Icons.add, color: MagnupColors.accent), onPressed: () => _submit(_add.text)),
            ),
            onSubmitted: _submit,
          ),
        ]),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose))],
    );
  }
}

class _Bubble extends StatelessWidget {
  const _Bubble({required this.msg, required this.server, this.goesOn = false, this.translation, this.onTranslate, this.onChannel});

  /// To where the team was asked, for a note that comes from there.
  final VoidCallback? onChannel;

  /// The customer's message in the reader's language, and what fetches or hides it.
  final String? translation;
  final VoidCallback? onTranslate;
  final SupportMsg msg;
  final bool goesOn;

  /// Where the message's files are.
  final String server;

  @override
  Widget build(BuildContext context) {
    final m = msg;
    if (m.kind == 'system') {
      final rated = supportSystem(m.text)?['event'] == 'csat';
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 8, horizontal: 12),
        child: Text.rich(
          TextSpan(children: [
            WidgetSpan(alignment: PlaceholderAlignment.middle, child: Padding(padding: const EdgeInsets.only(right: 6), child: Icon(rated ? Icons.sentiment_satisfied_alt_outlined : Icons.info_outline, size: 14, color: MagnupColors.muted))),
            TextSpan(text: '${_systemText(m)} · ${_when(m.created)}'),
          ]),
          textAlign: TextAlign.center,
          style: TextStyle(fontSize: 12.5, height: 1.35, color: MagnupColors.muted),
        ),
      );
    }
    final out = m.kind == 'out' || m.kind == 'note';
    final note = m.kind == 'note';
    final dark = MagnupColors.palette.dark;
    final tint = note ? MagnupColors.warning : MagnupColors.accent;
    final bg = out ? Color.alphaBlend(tint.withValues(alpha: note ? 0.14 : (dark ? 0.17 : 0.11)), MagnupColors.panel) : MagnupColors.panel;
    const big = Radius.circular(16), small = Radius.circular(5);
    return Align(
      alignment: out ? Alignment.centerRight : Alignment.centerLeft,
      child: LayoutBuilder(builder: (context, box) => ConstrainedBox(
        // Never the whole width: which side it is on says who wrote it.
        constraints: BoxConstraints(maxWidth: min(560, box.maxWidth * 0.84)),
        child: Container(
          margin: EdgeInsets.only(top: goesOn ? 2 : 8, bottom: 1),
          padding: const EdgeInsets.fromLTRB(13, 9, 13, 8),
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.only(topLeft: big, topRight: big, bottomLeft: out ? big : small, bottomRight: out ? small : big),
            border: Border.all(color: note ? MagnupColors.warning.withValues(alpha: 0.45) : (out ? MagnupColors.accent.withValues(alpha: 0.18) : MagnupColors.border)),
          ),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            if (!goesOn && (note || m.auto || m.template != null || (out && m.author != null)))
              Padding(
                padding: const EdgeInsets.only(bottom: 3),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  if (note || m.auto) Icon(m.ask != null ? Icons.forum_outlined : note ? Icons.lock_outline : (m.bot ? Icons.smart_toy_outlined : Icons.auto_mode), size: 13, color: note ? MagnupColors.warning : MagnupColors.muted),
                  if (note || m.auto) const SizedBox(width: 5),
                  Flexible(
                    child: Text([if (m.ask case final a?) a.answer ? l10n.supportAskAnswer(a.channel) : l10n.supportAskAsked(a.channel) else if (note) l10n.supportNote, if (m.bot) l10n.supportBotReply else if (m.auto) l10n.supportAutoReply, if (m.template != null) l10n.supportTemplateLabel(m.template!), if (m.author != null) '@${m.author}', if (m.via != null) 'API: ${m.via}'].join(' · '),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, color: note ? MagnupColors.warning : MagnupColors.muted)),
                  ),
                ]),
              ),
            if (m.text.isNotEmpty) SelectableText(m.text, style: const TextStyle(fontSize: 14.5, height: 1.4)),
            if (m.ask?.gone ?? false) Text(l10n.supportAskGone, style: TextStyle(fontSize: 13.5, fontStyle: FontStyle.italic, color: MagnupColors.muted)),
            if (m.files.isNotEmpty) AttachmentList(attachments: [for (final f in m.files) Attachment(id: f.id, url: f.address(server), name: f.name, size: f.size, mime: f.mime, width: f.width, height: f.height)]),
            if ((m.ask?.filesLeft ?? 0) > 0) Padding(padding: const EdgeInsets.only(top: 4), child: Text(l10n.supportAskFilesLeft(m.ask!.filesLeft), style: TextStyle(fontSize: 12.5, color: MagnupColors.muted))),
            if (translation != null)
              Container(
                margin: const EdgeInsets.only(top: 8),
                padding: const EdgeInsets.only(top: 8),
                decoration: BoxDecoration(border: Border(top: BorderSide(color: MagnupColors.border))),
                child: SelectableText(translation!, style: TextStyle(fontSize: 14, height: 1.4, color: MagnupColors.muted)),
              ),
            const SizedBox(height: 4),
            Row(mainAxisSize: MainAxisSize.min, children: [
              Text(_clock(m.created), style: TextStyle(fontSize: 11, color: MagnupColors.muted)),
              if (onChannel != null)
                Flexible(
                  child: InkWell(
                    borderRadius: BorderRadius.circular(6),
                    onTap: onChannel,
                    child: Padding(padding: const EdgeInsets.fromLTRB(10, 3, 4, 3), child: Text(l10n.supportAskOpen, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12, fontWeight: FontWeight.w600, color: MagnupColors.accent))),
                  ),
                ),
              if (onTranslate != null)
                Padding(
                  padding: const EdgeInsetsDirectional.only(start: 6),
                  child: Tooltip(
                    message: translation == null ? l10n.supportTranslate : l10n.supportTranslateHide,
                    child: InkResponse(
                      radius: 18,
                      onTap: onTranslate,
                      child: Padding(padding: const EdgeInsets.all(4), child: Icon(Icons.translate, size: 14, color: translation == null ? MagnupColors.muted : MagnupColors.accent)),
                    ),
                  ),
                ),
              if (m.kind == 'out') ...[
                const SizedBox(width: 4),
                Tooltip(
                  message: switch (m.delivery) {
                    'failed' => m.error == null
                        ? l10n.supportDeliveryFailed
                        : '${l10n.supportDeliveryFailed}: ${m.error == 'window_closed' ? l10n.supportWindowClosed : m.error}',
                    'queued' || 'sending' => l10n.supportDeliveryQueued,
                    'read' => l10n.supportDeliveryRead,
                    _ => l10n.supportDeliverySent,
                  },
                  child: Icon(
                    switch (m.delivery) {
                      'failed' => Icons.error_outline,
                      'queued' || 'sending' => Icons.schedule,
                      'read' => Icons.done_all,
                      'delivered' => Icons.done_all,
                      _ => Icons.done,
                    },
                    size: 14,
                    color: m.delivery == 'failed' ? MagnupColors.danger : (m.delivery == 'read' ? MagnupColors.accent : MagnupColors.muted),
                  ),
                ),
              ],
              if (m.delivery == 'failed') ...[
                const SizedBox(width: 4),
                Flexible(child: Text(l10n.supportDeliveryFailed, style: TextStyle(fontSize: 11, fontWeight: FontWeight.w600, color: MagnupColors.danger))),
              ],
            ]),
          ]),
        ),
      )),
    );
  }
}

int _int(Object? v) => v is int ? v : (v is num ? v.toInt() : 0);

/// A rating's colour: red for 1–2, amber for 3, green for 4–5.
Color _csatColor(int r) => r <= 2 ? MagnupColors.danger : (r == 3 ? MagnupColors.warning : MagnupColors.online);

/// A system line in the reader's language.
String _systemText(SupportMsg m) {
  final j = supportSystem(m.text);
  if (j == null) return m.text;
  final by = j['by'] != null ? '${j['by']}' : (j['rule'] != null ? l10n.supportRuleBy('${j['rule']}') : '');
  return switch (j['event']) {
    'assigned' when j['user'] != null && j['user'] == j['by'] => l10n.supportSysTook(by),
    'assigned' when j['user'] != null => l10n.supportSysAssigned(by, '${j['user']}'),
    'assigned' when j['team'] != null => l10n.supportSysTeam(by),
    'assigned' => l10n.supportSysUnassigned(by),
    'status' when j['bot'] == true => l10n.supportSysBotDone,
    'bot_handoff' => l10n.supportSysHandoff('${j['why']}'),
    'call_asked' => j['nobody'] == true ? l10n.supportSysAskedNobody : l10n.supportSysAsked,
    'call' when j['state'] == 'ended' => l10n.supportSysCall(by, '${_int(j['secs']) ~/ 60}:${(_int(j['secs']) % 60).toString().padLeft(2, '0')}'),
    'call' => l10n.supportSysCallMissed(by, '${j['state']}'),
    'status' => l10n.supportSysStatus(by, supportStatusName('${j['status']}')),
    'csat' when '${j['comment'] ?? ''}'.isNotEmpty => l10n.supportSysCsatComment(_int(j['rating']), '${j['comment']}'),
    'csat' => l10n.supportSysCsat(_int(j['rating'])),
    _ => '',
  };
}

class _TemplateDialog extends StatefulWidget {
  const _TemplateDialog({required this.templates});
  final List<SupportTemplate> templates;

  @override
  State<_TemplateDialog> createState() => _TemplateDialogState();
}

class _TemplateDialogState extends State<_TemplateDialog> {
  SupportTemplate? _t;
  List<TextEditingController> _params = [];

  @override
  void dispose() {
    for (final c in _params) {
      c.dispose();
    }
    super.dispose();
  }

  void _choose(SupportTemplate t) {
    for (final c in _params) {
      c.dispose();
    }
    setState(() {
      _t = t;
      _params = [for (var i = 0; i < t.params; i++) TextEditingController()..addListener(() => setState(() {}))];
    });
  }

  bool get _ready => _t != null && _params.every((c) => c.text.trim().isNotEmpty && !c.text.contains('\n'));

  @override
  Widget build(BuildContext context) {
    final t = _t;
    return AlertDialog(
      title: Text(l10n.supportChooseTemplate),
      scrollable: true,
      content: SizedBox(
        width: 460,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          if (widget.templates.isEmpty) Text(l10n.supportNoTemplates, style: TextStyle(color: MagnupColors.muted)),
          for (final x in widget.templates)
            RadioListTile<SupportTemplate>(
              value: x,
              groupValue: t,
              onChanged: (v) => v == null ? null : _choose(v),
              contentPadding: EdgeInsets.zero,
              title: Text('${x.name} · ${x.language}', style: const TextStyle(fontWeight: FontWeight.w600)),
              subtitle: Text(x.body, maxLines: 3, overflow: TextOverflow.ellipsis),
            ),
          if (t != null) ...[
            const Divider(),
            for (var i = 0; i < _params.length; i++)
              TextField(controller: _params[i], maxLength: 1024, decoration: InputDecoration(labelText: '{{${i + 1}}}')),
            const SizedBox(height: 8),
            Text(l10n.supportPreview, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
            Container(
              margin: const EdgeInsets.only(top: 4),
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(color: MagnupColors.accent.withValues(alpha: 0.10), borderRadius: BorderRadius.circular(10)),
              child: Text(t.render([for (final c in _params) c.text])),
            ),
          ],
        ]),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
        FilledButton(onPressed: _ready ? () => Navigator.pop(context, (t!, [for (final c in _params) c.text.trim()])) : null, child: Text(l10n.supportSend)),
      ],
    );
  }
}

// ------------------------------------------------------------------ small helpers

void _toast(BuildContext context, String? err) {
  if (err == null || !context.mounted) return;
  ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
}

Future<String?> _askText(BuildContext context, String title, String label, {String text = ''}) {
  return showDialog<String>(
    context: context,
    builder: (_) => WithText(text: text, builder: (ctx, c) => AlertDialog(
      title: Text(title),
      scrollable: true,
      content: TextField(controller: c, autofocus: true, maxLength: 80, decoration: InputDecoration(labelText: label), onSubmitted: (v) => Navigator.pop(ctx, v)),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
        FilledButton(onPressed: () => Navigator.pop(ctx, c.text), child: Text(l10n.commonSave)),
      ],
    )),
  );
}
