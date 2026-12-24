// "Kanal ayarları": topic and modes, ban list, ChanServ access lists, channel info.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'irc_text.dart';
import 'magnup_people.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

Future<void> showChannelSettings(BuildContext context, String accountId, String channel, {int tab = 0}) {
  if (AppScope.of(context).sessions[accountId]?.isMagnup ?? false) {
    // Magnup tabs: Genel, Yöneticiler, Yasaklılar.
    return showMagnupChannelSettings(context, accountId, channel, tab: tab == 1 ? 2 : 0);
  }
  return showDialog<void>(
    context: context,
    builder: (_) => _ChannelSettings(accountId: accountId, channel: channel, initialTab: tab),
  );
}

class _ChannelSettings extends StatefulWidget {
  const _ChannelSettings({required this.accountId, required this.channel, required this.initialTab});
  final String accountId;
  final String channel;
  final int initialTab;

  @override
  State<_ChannelSettings> createState() => _ChannelSettingsState();
}

class _ChannelSettingsState extends State<_ChannelSettings> {
  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    final b = s?.find(widget.channel);
    if (s == null || b == null) return const SizedBox.shrink();
    final manage = app.canManage(widget.accountId, widget.channel);

    return Dialog(
      backgroundColor: MagnupColors.panel,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 720, maxHeight: 760),
        child: DefaultTabController(
          length: 4,
          initialIndex: widget.initialTab,
          child: MinHeightScroll(minHeight: 440, child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Padding(
              padding: const EdgeInsetsDirectional.fromSTEB(24, 18, 12, 0),
              child: Row(children: [
                Text('#', style: TextStyle(fontSize: 26, color: MagnupColors.muted)),
                const SizedBox(width: 8),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(l10n.chsTitle(b.name.substring(1)),
                        style: const TextStyle(fontSize: 19, fontWeight: FontWeight.w700)),
                    Text(
                      manage
                          ? l10n.chsYouManage(app.myPrefixes(widget.accountId, widget.channel))
                          : l10n.chsViewOnly,
                      style: TextStyle(fontSize: 12.5, color: manage ? MagnupColors.online : MagnupColors.muted),
                    ),
                  ]),
                ),
                IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.of(context).pop(), icon: const Icon(Icons.close)),
              ]),
            ),
            TabBar(
              isScrollable: true,
              tabAlignment: TabAlignment.start,
              tabs: [Tab(text: l10n.cmdGroupGeneral), Tab(text: l10n.chsTabBans), Tab(text: l10n.chsTabAccess), Tab(text: l10n.chsTabInfo)],
            ),
            Expanded(
              child: TabBarView(children: [
                _GeneralTab(app: app, accountId: widget.accountId, buffer: b, manage: manage),
                _BansTab(app: app, accountId: widget.accountId, buffer: b, manage: manage),
                _ServiceTab.access(app: app, accountId: widget.accountId, channel: b.name),
                _ServiceTab.info(app: app, accountId: widget.accountId, channel: b.name),
              ]),
            ),
          ])),
        ),
      ),
    );
  }
}

// ---------------------------------------------------------------- Genel

class _GeneralTab extends StatefulWidget {
  const _GeneralTab({required this.app, required this.accountId, required this.buffer, required this.manage});
  final AppState app;
  final String accountId;
  final Buffer buffer;
  final bool manage;

  @override
  State<_GeneralTab> createState() => _GeneralTabState();
}

class _GeneralTabState extends State<_GeneralTab> {
  late final TextEditingController _topic;
  late final TextEditingController _key;
  late final TextEditingController _limit;
  late Map<String, bool> _flags;

  static List<(String, String, String)> get _simple => <(String, String, String)>[
    ('n', l10n.chsModeN, l10n.chsModeNSub),
    ('t', l10n.chsModeT, ''),
    ('m', l10n.chsModeM, l10n.chsModeMSub),
    ('i', l10n.chsModeI, l10n.chsModeISub),
    ('s', l10n.chsModeS, l10n.chsModeSSub),
    ('p', l10n.chsModeP, ''),
  ];

  @override
  void initState() {
    super.initState();
    final m = widget.buffer.modes;
    _topic = TextEditingController(text: stripIrc(widget.buffer.topic ?? ''));
    _key = TextEditingController(text: m['k'] ?? '');
    _limit = TextEditingController(text: m['l'] ?? '');
    _flags = {for (final f in _simple) f.$1: m.containsKey(f.$1)};
  }

  @override
  void dispose() {
    _topic.dispose();
    _key.dispose();
    _limit.dispose();
    super.dispose();
  }

  void _apply() {
    final app = widget.app;
    final ch = widget.buffer.name;
    final m = widget.buffer.modes;
    void mode(String change) => app.channelCommand(widget.accountId, ch, '/mode $change');
    for (final f in _simple) {
      final want = _flags[f.$1] ?? false;
      if (want != m.containsKey(f.$1)) mode('${want ? '+' : '-'}${f.$1}');
    }
    final key = _key.text.trim();
    if (key.isEmpty && m.containsKey('k')) mode('-k ${m['k'] ?? '*'}');
    if (key.isNotEmpty && key != m['k']) mode('+k $key');
    final limit = int.tryParse(_limit.text.trim());
    if (limit == null && m.containsKey('l')) mode('-l');
    if (limit != null && '$limit' != m['l']) mode('+l $limit');
    ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(content: Text(l10n.chsModesSent)));
  }

  @override
  Widget build(BuildContext context) {
    final b = widget.buffer;
    final topicLocked = b.modes.containsKey('t') && !widget.manage;
    final current = b.modes.entries.map((e) => e.value == null ? e.key : '${e.key} ${e.value}').join(', ');
    return ListView(padding: const EdgeInsets.all(24), children: [
      Text(l10n.chsTopic, style: const TextStyle(fontWeight: FontWeight.w700)),
      const SizedBox(height: 8),
      Row(children: [
        Expanded(
          child: TextField(
            controller: _topic,
            enabled: !topicLocked,
            maxLines: 2,
            minLines: 1,
            decoration: InputDecoration(hintText: topicLocked ? l10n.chsTopicLocked : l10n.chsTopicHint),
          ),
        ),
        const SizedBox(width: 10),
        FilledButton(
          onPressed: topicLocked
              ? null
              : () => widget.app.channelCommand(widget.accountId, b.name, '/topic ${b.name} ${_topic.text.trim()}'),
          child: Text(l10n.commonSave),
        ),
      ]),
      const SizedBox(height: 24),
      Row(children: [
        Text(l10n.chsModes, style: const TextStyle(fontWeight: FontWeight.w700)),
        const SizedBox(width: 10),
        Expanded(
          child: Text(current.isEmpty ? '' : l10n.chsCurrentModes(current),
              style: TextStyle(color: MagnupColors.muted, fontSize: 12.5), overflow: TextOverflow.ellipsis),
        ),
      ]),
      const SizedBox(height: 4),
      for (final f in _simple)
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          dense: true,
          title: Text('+${f.$1}  ${f.$2}'),
          subtitle: f.$3.isEmpty ? null : Text(f.$3, style: TextStyle(color: MagnupColors.muted)),
          value: _flags[f.$1] ?? false,
          onChanged: widget.manage ? (v) => setState(() => _flags[f.$1] = v) : null,
        ),
      const SizedBox(height: 8),
      Row(children: [
        Expanded(
          child: TextField(
            controller: _key,
            enabled: widget.manage,
            decoration: InputDecoration(labelText: l10n.chsKey, hintText: l10n.chsKeyHint),
          ),
        ),
        const SizedBox(width: 12),
        SizedBox(
          width: 180,
          child: TextField(
            controller: _limit,
            enabled: widget.manage,
            keyboardType: TextInputType.number,
            decoration: InputDecoration(labelText: l10n.chsLimit, hintText: l10n.chsLimitHint),
          ),
        ),
      ]),
      const SizedBox(height: 20),
      Align(
        alignment: AlignmentDirectional.centerEnd,
        child: FilledButton.icon(
          onPressed: widget.manage ? _apply : null,
          icon: const Icon(Icons.check),
          label: Text(l10n.chsApplyModes),
        ),
      ),
    ]);
  }
}

// ---------------------------------------------------------------- Ban listesi

class _BansTab extends StatefulWidget {
  const _BansTab({required this.app, required this.accountId, required this.buffer, required this.manage});
  final AppState app;
  final String accountId;
  final Buffer buffer;
  final bool manage;

  @override
  State<_BansTab> createState() => _BansTabState();
}

class _BansTabState extends State<_BansTab> {
  final _mask = TextEditingController();

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => widget.app.requestBans(widget.accountId, widget.buffer.name));
  }

  @override
  void dispose() {
    _mask.dispose();
    super.dispose();
  }

  String _date(DateTime d) => '${d.day.toString().padLeft(2, '0')}.${d.month.toString().padLeft(2, '0')}.${d.year}';

  void _refreshSoon() =>
      Future.delayed(const Duration(milliseconds: 600), () => widget.app.requestBans(widget.accountId, widget.buffer.name));

  @override
  Widget build(BuildContext context) {
    final b = widget.buffer;
    final bans = b.bans;
    return Padding(
      padding: const EdgeInsets.all(20),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          Expanded(
            child: TextField(
              controller: _mask,
              enabled: widget.manage,
              decoration: InputDecoration(hintText: l10n.chsBanHint, isDense: true),
            ),
          ),
          const SizedBox(width: 8),
          FilledButton(
            onPressed: widget.manage
                ? () {
                    final m = _mask.text.trim();
                    if (m.isEmpty) return;
                    widget.app.channelCommand(widget.accountId, b.name, '/ban $m');
                    _mask.clear();
                    _refreshSoon();
                  }
                : null,
            child: Text(l10n.memberBan),
          ),
          IconButton(
            tooltip: l10n.commonRefresh,
            onPressed: () => widget.app.requestBans(widget.accountId, b.name),
            icon: const Icon(Icons.refresh),
          ),
        ]),
        const SizedBox(height: 12),
        Expanded(
          child: b.bansLoading && bans == null
              ? const Center(child: CircularProgressIndicator())
              : (bans == null || bans.isEmpty)
                  ? Center(child: Text(l10n.chsBansEmpty, style: TextStyle(color: MagnupColors.muted)))
                  : ListView.separated(
                      itemCount: bans.length,
                      separatorBuilder: (_, __) => Divider(height: 1, color: MagnupColors.border),
                      itemBuilder: (_, i) {
                        final ban = bans[i];
                        final meta = [
                          if (ban.setBy != null) 'koyan: ${ban.setBy}',
                          if (ban.setAt != null) _date(ban.setAt!),
                        ].join(' · ');
                        return ListTile(
                          leading: Icon(Icons.block, color: MagnupColors.danger),
                          title: SelectableText(ban.mask),
                          subtitle: meta.isEmpty ? null : Text(meta, style: TextStyle(color: MagnupColors.muted)),
                          trailing: widget.manage
                              ? TextButton(
                                  onPressed: () {
                                    widget.app.channelCommand(widget.accountId, b.name, '/unban ${ban.mask}');
                                    _refreshSoon();
                                  },
                                  child: Text(l10n.commonRemove),
                                )
                              : null,
                        );
                      },
                    ),
        ),
      ]),
    );
  }
}

// ---------------------------------------------------------------- Erişim and Bilgi (ChanServ)

class _ServiceTab extends StatefulWidget {
  const _ServiceTab.access({required this.app, required this.accountId, required this.channel}) : info = false;
  const _ServiceTab.info({required this.app, required this.accountId, required this.channel}) : info = true;

  final AppState app;
  final String accountId;
  final String channel;
  final bool info;

  @override
  State<_ServiceTab> createState() => _ServiceTabState();
}

class _ServiceTabState extends State<_ServiceTab> {
  DateTime _since = DateTime.now();
  final _nick = TextEditingController();
  String _level = 'AOP';

  void _send(String text) {
    setState(() => _since = DateTime.now().subtract(const Duration(milliseconds: 200)));
    widget.app.command(widget.accountId, '/cs $text');
  }

  @override
  void initState() {
    super.initState();
    if (widget.info) WidgetsBinding.instance.addPostFrameCallback((_) => _send('INFO ${widget.channel}'));
  }

  @override
  void dispose() {
    _nick.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = AppScope.of(context).sessions[widget.accountId];
    final lines = (s?.serviceLines ?? const <ServiceLine>[])
        .where((l) => l.from.toLowerCase() == 'chanserv' && !l.time.isBefore(_since))
        .toList();
    String? founder;
    String? registered;
    for (final l in lines) {
      final t = stripIrc(l.text);
      founder ??= RegExp(r'Founder\s*:\s*(\S+)', caseSensitive: false).firstMatch(t)?.group(1);
      registered ??= RegExp(r'Registered\s*:\s*(.+)', caseSensitive: false).firstMatch(t)?.group(1);
    }

    return Padding(
      padding: const EdgeInsets.all(20),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        if (widget.info) ...[
          Container(
            padding: const EdgeInsets.all(16),
            decoration: BoxDecoration(
              color: MagnupColors.panel2,
              borderRadius: BorderRadius.circular(12),
              border: Border.all(color: MagnupColors.border),
            ),
            child: Row(children: [
              Icon(Icons.workspace_premium, color: MagnupColors.founder, size: 32),
              const SizedBox(width: 14),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(l10n.chsFounder, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                  Text(founder ?? (lines.isEmpty ? l10n.chsWaitingChanServ : l10n.chsFounderUnknown),
                      style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w700)),
                  if (registered != null)
                    Text(l10n.chsRegistered(registered), style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                ]),
              ),
            ]),
          ),
          const SizedBox(height: 12),
          Wrap(spacing: 8, runSpacing: 8, children: [
            OutlinedButton.icon(
              onPressed: () => _send('INFO ${widget.channel}'),
              icon: const Icon(Icons.refresh, size: 18),
              label: Text(l10n.chsRefreshInfo),
            ),
            OutlinedButton.icon(
              onPressed: () => _send('OP ${widget.channel}'),
              icon: const Icon(Icons.add_moderator_outlined, size: 18),
              label: Text(l10n.chsOpViaChanServ),
            ),
            OutlinedButton.icon(
              onPressed: () => _send('VOICE ${widget.channel}'),
              icon: const Icon(Icons.mic_none, size: 18),
              label: Text(l10n.chsVoiceViaChanServ),
            ),
          ]),
        ] else ...[
          Text(
            l10n.chsAccessHelp,
            style: TextStyle(color: MagnupColors.muted, fontSize: 13),
          ),
          const SizedBox(height: 12),
          Wrap(spacing: 8, runSpacing: 8, children: [
            for (final lvl in ['SOP', 'AOP', 'VOP'])
              OutlinedButton(onPressed: () => _send('$lvl ${widget.channel} LIST'), child: Text(l10n.chsLevelList(lvl))),
          ]),
          const SizedBox(height: 12),
          Row(children: [
            Expanded(child: TextField(controller: _nick, decoration: const InputDecoration(hintText: 'Nick', isDense: true))),
            const SizedBox(width: 8),
            DropdownButton<String>(
              value: _level,
              items: const [
                DropdownMenuItem(value: 'SOP', child: Text('SOP')),
                DropdownMenuItem(value: 'AOP', child: Text('AOP')),
                DropdownMenuItem(value: 'VOP', child: Text('VOP')),
              ],
              onChanged: (v) => setState(() => _level = v ?? 'AOP'),
            ),
            const SizedBox(width: 8),
            FilledButton(
              onPressed: () {
                final n = _nick.text.trim();
                if (n.isNotEmpty) _send('$_level ${widget.channel} ADD $n');
              },
              child: Text(l10n.commonAdd),
            ),
            const SizedBox(width: 6),
            OutlinedButton(
              onPressed: () {
                final n = _nick.text.trim();
                if (n.isNotEmpty) _send('$_level ${widget.channel} DEL $n');
              },
              child: Text(l10n.commonDelete),
            ),
          ]),
        ],
        const SizedBox(height: 14),
        Text(l10n.chsChanServReplies, style: const TextStyle(fontWeight: FontWeight.w700)),
        const SizedBox(height: 6),
        Expanded(
          child: Container(
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: MagnupColors.bg,
              borderRadius: BorderRadius.circular(10),
              border: Border.all(color: MagnupColors.border),
            ),
            child: lines.isEmpty
                ? Center(child: Text(l10n.threadNoReplies, style: TextStyle(color: MagnupColors.muted)))
                : SelectionArea(
                    child: ListView(children: [
                      for (final l in lines)
                        Padding(
                          padding: const EdgeInsets.symmetric(vertical: 2),
                          child: Text(stripIrc(l.text), style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 13)),
                        ),
                    ]),
                  ),
          ),
        ),
      ]),
    );
  }
}
