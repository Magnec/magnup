// "Sunucu ayarları" on Magnup servers (karar 0039): roles and their permissions, the
// audit log, reports and the server's safety settings. Each tab shows only to people
// whose permissions allow it; the server checks everything again.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'messages.dart' show dayLabel, hhmm;
import 'moderation_ui.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

bool canOpenServerSettings(AccountSession s) =>
    s.isMagnup && (s.can(P.manageRoles) || s.can(P.audit) || s.can(P.reports) || s.can(P.manageServer));

Future<void> showMagnupServerSettings(BuildContext context, String accountId, {String? tab}) {
  return showDialog<void>(context: context, builder: (_) => _ServerSettings(accountId: accountId, tab: tab));
}

class _ServerSettings extends StatelessWidget {
  const _ServerSettings({required this.accountId, this.tab});
  final String accountId;
  final String? tab;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[accountId];
    if (s == null) return const SizedBox.shrink();
    final tabs = <(String, String, Widget)>[
      if (s.can(P.manageRoles)) ('roles', l10n.ssRoles, _RolesTab(accountId: accountId)),
      if (s.can(P.reports)) ('reports', l10n.ssReports, ReportsTab(accountId: accountId)),
      if (s.can(P.audit)) ('audit', l10n.ssAudit, _AuditTab(accountId: accountId)),
      if (s.can(P.manageServer)) ('safety', l10n.ssSafety, SafetyTab(accountId: accountId)),
    ];
    if (tabs.isEmpty) return const SizedBox.shrink();
    final start = tabs.indexWhere((t) => t.$1 == tab);
    return Dialog(
      backgroundColor: MagnupColors.panel,
      insetPadding: MediaQuery.sizeOf(context).width < 600 ? const EdgeInsets.all(8) : const EdgeInsets.all(24),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 980, maxHeight: 760),
        child: DefaultTabController(
          length: tabs.length,
          initialIndex: start < 0 ? 0 : start,
          child: MinHeightScroll(
            minHeight: 440,
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Padding(
              padding: const EdgeInsetsDirectional.fromSTEB(24, 18, 12, 4),
              child: Row(children: [
                Icon(Icons.tune_rounded, color: MagnupColors.muted),
                const SizedBox(width: 10),
                Expanded(child: Text(l10n.ssTitle(s.info.name), style: const TextStyle(fontSize: 19, fontWeight: FontWeight.w700))),
                IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.pop(context), icon: const Icon(Icons.close)),
              ]),
            ),
            TabBar(isScrollable: true, tabAlignment: TabAlignment.start, tabs: [for (final t in tabs) Tab(text: t.$2)]),
            Divider(height: 1, color: MagnupColors.border),
            Expanded(child: TabBarView(children: [for (final t in tabs) t.$3])),
          ]),
          ),
        ),
      ),
    );
  }
}

// ---------------------------------------------------------------- roles

const roleColors = [
  '#E74C3C', '#E67E22', '#F1C40F', '#2ECC71', '#1ABC9C', '#3498DB', //
  '#9B59B6', '#E91E63', '#95A5A6', '#607D8B', '#11806A', '#206694',
];

class _RolesTab extends StatefulWidget {
  const _RolesTab({required this.accountId});
  final String accountId;

  @override
  State<_RolesTab> createState() => _RolesTabState();
}

class _RolesTabState extends State<_RolesTab> {
  int? _selected;
  final _name = TextEditingController();
  final _icon = TextEditingController();
  String? _color;
  int _perms = 0;
  bool _hoist = false;
  bool _mentionable = false;
  bool _dirty = false;
  bool _busy = false;

  /// Phones: a role's settings are open in place of the list.
  bool _phoneEditor = false;

  @override
  void dispose() {
    _name.dispose();
    _icon.dispose();
    super.dispose();
  }

  void _pick(MRole r) {
    setState(() {
      _selected = r.id;
      _name.text = r.name;
      _icon.text = r.icon ?? '';
      _color = r.color;
      _perms = r.perms;
      _hoist = r.hoist;
      _mentionable = r.mentionable;
      _dirty = false;
    });
  }

  void _snack(MagnupReply r, String done) {
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(r.ok ? done : r.message)));
  }

  Future<void> _create() async {
    final app = AppScope.of(context);
    setState(() => _busy = true);
    final r = await app.mreq(widget.accountId, 'role.create', {'name': l10n.ssNewRole, 'color': roleColors[DateTime.now().second % roleColors.length]});
    setState(() => _busy = false);
    _snack(r, l10n.ssRoleCreated);
    if (r.ok) {
      final role = MRole.fromJson(r.r['role'] as Map<String, dynamic>);
      _pick(role);
    }
  }

  Future<void> _save(MRole r) async {
    final app = AppScope.of(context);
    setState(() => _busy = true);
    final res = await app.mreq(widget.accountId, 'role.update', {
      'id': r.id,
      if (!r.everyone) 'name': _name.text.trim(),
      if (!r.everyone) 'color': _color ?? '',
      if (!r.everyone) 'icon': _icon.text.trim(),
      'perms': _perms,
      if (!r.everyone) 'hoist': _hoist,
      if (!r.everyone) 'mentionable': _mentionable,
    });
    setState(() {
      _busy = false;
      if (res.ok) _dirty = false;
    });
    _snack(res, l10n.commonSaved);
  }

  Future<void> _delete(MRole r) async {
    final app = AppScope.of(context);
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.ssDeleteRoleQ(r.name)),
        scrollable: true,
        content: Text(l10n.ssRoleDeleteBody),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger), onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonDelete)),
        ],
      ),
    );
    if (ok != true) return;
    final res = await app.mreq(widget.accountId, 'role.delete', {'id': r.id});
    _snack(res, l10n.ssRoleDeleted);
    if (res.ok) setState(() => _selected = null);
  }

  Future<void> _reorder(AccountSession s, List<MRole> movable, int from, int to) async {
    final app = AppScope.of(context);
    final list = [...movable];
    if (to > from) to--;
    final item = list.removeAt(from);
    list.insert(to, item);
    final fixed = s.roles.where((r) => !r.everyone && !movable.contains(r)).toList();
    final ids = [for (final r in [...fixed, ...list]) r.id];
    final res = await app.mreq(widget.accountId, 'role.reorder', {'ids': ids});
    if (!res.ok) _snack(res, '');
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.sessions[widget.accountId];
    if (s == null) return const SizedBox.shrink();
    final myRank = s.rankOf(s.nick ?? '');
    final owner = s.isOwnerName(s.nick ?? '');
    final roles = s.roles.where((r) => !r.everyone).toList();
    final everyone = s.roles.where((r) => r.everyone).firstOrNull;
    final movable = roles.where((r) => owner || r.position < myRank).toList();
    final sel = s.roles.where((r) => r.id == _selected).firstOrNull;
    if (sel == null && everyone != null && _selected == null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && _selected == null) _pick(roles.isNotEmpty ? roles.first : everyone);
      });
    }
    final holders = sel == null ? <String>[] : [for (final e in s.userRoles.entries) if (e.value.contains(sel.id)) e.key];

    // Phones: the list, and a role's settings in its place with a back button.
    final narrow = MediaQuery.sizeOf(context).width < 700;
    void open(MRole r) {
      _pick(r);
      if (narrow) setState(() => _phoneEditor = true);
    }
    final list = MinHeightScroll(
        minHeight: 360,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 14, 16, 6),
            child: Text(l10n.ssRoleOrderHelp, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
          ),
          Expanded(
            child: ReorderableListView(
              buildDefaultDragHandles: false,
              padding: const EdgeInsets.symmetric(horizontal: 8),
              onReorder: (a, b) {
                final r = roles[a];
                if (!movable.contains(r) || (b < roles.length && !movable.contains(roles[b.clamp(0, roles.length - 1)]) && b <= roles.indexOf(movable.first))) return;
                final from = movable.indexOf(r);
                final target = b >= roles.length ? movable.length : movable.indexOf(roles[b]).clamp(0, movable.length);
                _reorder(s, movable, from, target < 0 ? 0 : target);
              },
              children: [
                for (var i = 0; i < roles.length; i++)
                  _RoleRow(
                    key: ValueKey(roles[i].id),
                    index: i,
                    role: roles[i],
                    selected: roles[i].id == _selected,
                    locked: !movable.contains(roles[i]),
                    count: s.userRoles.values.where((v) => v.contains(roles[i].id)).length,
                    onTap: () => open(roles[i]),
                  ),
              ],
            ),
          ),
          if (everyone != null)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 8),
              child: _RoleRow(index: -1, role: everyone, selected: everyone.id == _selected, locked: true, count: null, onTap: () => open(everyone)),
            ),
          Padding(
            padding: const EdgeInsets.all(12),
            child: FilledButton.icon(onPressed: _busy ? null : _create, icon: const Icon(Icons.add, size: 18), label: Text(l10n.ssCreateRole)),
          ),
        ]),
      );
    if (narrow) {
      if (!_phoneEditor || sel == null) return list;
      return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: TextButton.icon(onPressed: () => setState(() => _phoneEditor = false), icon: const BackButtonIcon(), label: Text(l10n.ssRoles)),
        ),
        Expanded(child: _editor(app, s, sel, owner || sel.everyone || sel.position < myRank, holders)),
      ]);
    }
    return Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      SizedBox(width: 260, child: list),
      VerticalDivider(width: 1, color: MagnupColors.border),
      Expanded(
        child: sel == null
            ? const SizedBox.shrink()
            : _editor(app, s, sel, owner || sel.everyone || sel.position < myRank, holders),
      ),
    ]);
  }

  Widget _editor(AppState app, AccountSession s, MRole r, bool editable, List<String> holders) {
    final mine = s.perms;
    final groups = <String, List<PermDef>>{};
    for (final d in s.permList) {
      groups.putIfAbsent(d.group, () => []).add(d);
    }
    void dirty(VoidCallback f) => setState(() {
          f();
          _dirty = true;
        });
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Expanded(
        child: ListView(padding: const EdgeInsets.fromLTRB(24, 16, 24, 24), children: [
          if (!editable)
            Container(
              padding: const EdgeInsets.all(12),
              margin: const EdgeInsets.only(bottom: 12),
              decoration: BoxDecoration(color: MagnupColors.warning.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(10)),
              child: Text(l10n.ssRoleAbove),
            ),
          if (r.everyone)
            Text(l10n.ssEveryoneHelp, style: TextStyle(color: MagnupColors.muted))
          else ...[
            Row(children: [
              Expanded(
                child: TextField(
                  controller: _name,
                  enabled: editable,
                  maxLength: 32,
                  decoration: InputDecoration(labelText: l10n.ssRoleName),
                  onChanged: (_) => setState(() => _dirty = true),
                ),
              ),
              const SizedBox(width: 12),
              SizedBox(
                width: 90,
                child: TextField(
                  controller: _icon,
                  enabled: editable,
                  maxLength: 4,
                  textAlign: TextAlign.center,
                  decoration: InputDecoration(labelText: l10n.ssIcon, hintText: '🛡️'),
                  onChanged: (_) => setState(() => _dirty = true),
                ),
              ),
            ]),
            const SizedBox(height: 4),
            Text(l10n.folderColor, style: TextStyle(fontWeight: FontWeight.w600, color: MagnupColors.text)),
            const SizedBox(height: 8),
            Wrap(spacing: 8, runSpacing: 8, children: [
              _Swatch(color: null, selected: _color == null, onTap: editable ? () => dirty(() => _color = null) : null),
              for (final c in roleColors) _Swatch(color: c, selected: _color?.toUpperCase() == c, onTap: editable ? () => dirty(() => _color = c) : null),
            ]),
            const SizedBox(height: 8),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              value: _hoist,
              onChanged: editable ? (v) => dirty(() => _hoist = v) : null,
              title: Text(l10n.ssHoist),
              subtitle: Text(l10n.ssHoistSub, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
            ),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              value: _mentionable,
              onChanged: editable ? (v) => dirty(() => _mentionable = v) : null,
              title: Text(l10n.ssMentionable(_name.text.isEmpty ? l10n.ssRolePlaceholder : _name.text)),
            ),
          ],
          for (final g in groups.entries) ...[
            const SizedBox(height: 16),
            Text(upperCase(g.key), style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted)),
            for (final d in g.value)
              Builder(builder: (_) {
                // Yönetici gives everything: the other switches show that and stay put.
                final viaAdmin = d.bit != P.admin && _perms & P.admin != 0;
                return SwitchListTile(
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                  value: viaAdmin || _perms & d.bit != 0,
                  // Nobody hands out permissions they do not have.
                  onChanged: editable && !viaAdmin && (mine & d.bit != 0) ? (v) => dirty(() => _perms = v ? (_perms | d.bit) : (_perms & ~d.bit)) : null,
                  title: Text(d.label),
                  subtitle: d.key == 'admin'
                      ? Text(l10n.ssAdminWarn, style: TextStyle(color: MagnupColors.danger, fontSize: 12))
                      : null,
                );
              }),
          ],
          if (!r.everyone) ...[
            const SizedBox(height: 18),
            Text(l10n.ssHolders(holders.length), style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted)),
            const SizedBox(height: 6),
            Wrap(spacing: 6, runSpacing: 6, children: [
              for (final h in holders)
                InputChip(
                  avatar: NickAvatar(nick: h, size: 20),
                  label: Text(s.userIds.keys.firstWhere((k) => k.toLowerCase() == h, orElse: () => h)),
                  onDeleted: editable
                      ? () async {
                          final res = await app.mreq(widget.accountId, 'role.assign', {'role': r.id, 'user': h, 'on': false});
                          _snack(res, l10n.ssRoleTaken);
                        }
                      : null,
                ),
              if (editable)
                ActionChip(
                  avatar: const Icon(Icons.person_add_alt, size: 18),
                  label: Text(l10n.ssAddPerson),
                  onPressed: () => _addPerson(s, r, holders),
                ),
            ]),
          ],
        ]),
      ),
      Divider(height: 1, color: MagnupColors.border),
      Padding(
        padding: const EdgeInsets.fromLTRB(24, 10, 24, 12),
        child: Row(children: [
          if (!r.everyone && editable && r.builtin == null)
            TextButton.icon(
              onPressed: () => _delete(r),
              icon: Icon(Icons.delete_outline, color: MagnupColors.danger),
              label: Text(l10n.ssDeleteRole, style: TextStyle(color: MagnupColors.danger)),
            ),
          const Spacer(),
          if (_dirty) Text(l10n.ssUnsaved, style: TextStyle(color: MagnupColors.warning, fontSize: 13)),
          const SizedBox(width: 12),
          OutlinedButton(onPressed: _dirty ? () => _pick(r) : null, child: Text(l10n.commonUndo)),
          const SizedBox(width: 8),
          FilledButton(onPressed: editable && _dirty && !_busy ? () => _save(r) : null, child: Text(l10n.commonSave)),
        ]),
      ),
    ]);
  }

  Future<void> _addPerson(AccountSession s, MRole r, List<String> holders) async {
    final app = AppScope.of(context);
    final people = s.userIds.keys.where((k) => !holders.contains(k.toLowerCase())).toList()..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
    final pick = await showDialog<String>(
      context: context,
      builder: (ctx) => SimpleDialog(
        title: Text(l10n.ssGiveRole(r.name)),
        children: [
          if (people.isEmpty) Padding(padding: const EdgeInsets.all(24), child: Text(l10n.ssNobodyToAdd)),
          for (final p in people.take(300))
            SimpleDialogOption(
              onPressed: () => Navigator.pop(ctx, p),
              child: Row(children: [NickAvatar(nick: p, size: 22), const SizedBox(width: 10), Text(p)]),
            ),
        ],
      ),
    );
    if (pick == null) return;
    final res = await app.mreq(widget.accountId, 'role.assign', {'role': r.id, 'user': pick, 'on': true});
    _snack(res, l10n.ssNowHasRole(pick, r.name));
  }
}

class _RoleRow extends StatelessWidget {
  const _RoleRow({super.key, required this.index, required this.role, required this.selected, required this.locked, required this.count, required this.onTap});
  final int index;
  final MRole role;
  final bool selected;
  final bool locked;
  final int? count;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final row = Material(
      color: selected ? MagnupColors.accent.withValues(alpha: 0.16) : Colors.transparent,
      borderRadius: BorderRadius.circular(8),
      child: InkWell(
        borderRadius: BorderRadius.circular(8),
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 9),
          child: Row(children: [
            if (index >= 0 && !locked)
              ReorderableDragStartListener(index: index, child: Icon(Icons.drag_indicator, size: 18, color: MagnupColors.muted))
            else
              Icon(locked && index >= 0 ? Icons.lock_outline : Icons.groups_2_outlined, size: 16, color: MagnupColors.muted),
            const SizedBox(width: 8),
            MagnupRoleBadge(role: role, size: 16),
            const SizedBox(width: 8),
            Expanded(
              child: Text(role.name,
                  overflow: TextOverflow.ellipsis, style: TextStyle(color: role.colorValue ?? MagnupColors.text, fontWeight: FontWeight.w600)),
            ),
            if (count != null) Text('$count', style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
          ]),
        ),
      ),
    );
    return Padding(padding: const EdgeInsets.symmetric(vertical: 1), child: row);
  }
}

class _Swatch extends StatelessWidget {
  const _Swatch({required this.color, required this.selected, this.onTap});
  final String? color;
  final bool selected;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final c = color == null ? null : Color(0xFF000000 | int.parse(color!.substring(1), radix: 16));
    return InkWell(
      onTap: onTap,
      customBorder: const CircleBorder(),
      child: Container(
        width: 30,
        height: 30,
        decoration: BoxDecoration(
          color: c ?? MagnupColors.panel2,
          shape: BoxShape.circle,
          border: Border.all(color: selected ? MagnupColors.text : MagnupColors.border, width: selected ? 3 : 1),
        ),
        child: c == null ? Icon(Icons.block, size: 16, color: MagnupColors.muted) : null,
      ),
    );
  }
}

// ---------------------------------------------------------------- audit log

Map<String, String> get auditLabels => {
  'role.create': l10n.auditRoleCreate,
  'role.update': l10n.auditRoleUpdate,
  'role.delete': l10n.auditRoleDelete,
  'role.reorder': l10n.auditRoleReorder,
  'role.give': l10n.auditRoleGive,
  'role.take': l10n.auditRoleTake,
  'perms.set': l10n.auditPermsSet,
  'category.create': l10n.auditCategoryCreate,
  'category.update': l10n.auditCategoryUpdate,
  'category.delete': l10n.auditCategoryDelete,
  'channel.create': l10n.auditChannelCreate,
  'channel.update': l10n.auditChannelUpdate,
  'channel.delete': l10n.auditChannelDelete,
  'bot.token': l10n.auditBotToken,
  'bot.delete': l10n.auditBotDelete,
  'bot.rename': l10n.auditBotRename,
  'webhook.rename': l10n.auditWebhookRename,
  'channel.reorder': l10n.auditChannelReorder,
  'manager.give': l10n.auditManagerGive,
  'manager.take': l10n.auditManagerTake,
  'kick': l10n.auditKick,
  'ban': l10n.auditBan,
  'unban': l10n.auditUnban,
  'mute': l10n.auditMute,
  'unmute': l10n.auditUnmute,
  'message.delete': l10n.auditMessageDelete,
  'owner.give': l10n.auditOwnerGive,
  'owner.take': l10n.auditOwnerTake,
  'user.delete': l10n.auditUserDelete,
  'report.resolve': l10n.auditReportResolve,
  'server.rules': l10n.auditServerRules,
  'server.safety': l10n.auditServerSafety,
  'voice.kick': l10n.auditVoiceKick,
  'voice.mute': l10n.auditVoiceMute,
  'stage.speaker': l10n.auditStageSpeaker,
  'stage.audience': l10n.auditStageAudience,
};

class _AuditTab extends StatefulWidget {
  const _AuditTab({required this.accountId});
  final String accountId;

  @override
  State<_AuditTab> createState() => _AuditTabState();
}

class _AuditTabState extends State<_AuditTab> {
  final List<Map<String, dynamic>> _entries = [];
  bool _loading = false;
  bool _end = false;
  String? _action;
  final _actor = TextEditingController();

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_entries.isEmpty && !_loading && !_end) _load();
  }

  @override
  void dispose() {
    _actor.dispose();
    super.dispose();
  }

  Future<void> _load({bool reset = false}) async {
    if (reset) {
      _entries.clear();
      _end = false;
    }
    setState(() => _loading = true);
    final r = await AppScope.of(context).mreq(widget.accountId, 'audit.list', {
      if (_entries.isNotEmpty) 'before': _entries.last['id'],
      if (_action != null) 'action': _action,
      if (_actor.text.trim().isNotEmpty) 'actor': _actor.text.trim(),
      'limit': 50,
    });
    if (!mounted) return;
    setState(() {
      _loading = false;
      final list = (r.r['entries'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
      _entries.addAll(list);
      if (list.length < 50) _end = true;
    });
  }

  String _detail(Map<String, dynamic> e) {
    final d = e['data'];
    if (d is! Map) return '';
    final parts = <String>[];
    if (d['channel'] != null) parts.add('${d['channel']}');
    if (d['role'] != null) parts.add('${d['role']}');
    if (d['reason'] != null && '${d['reason']}'.isNotEmpty) parts.add(l10n.ssReason(d['reason']));
    if (d['minutes'] != null && d['minutes'] != 0) parts.add(l10n.durMinutesShort(d['minutes']));
    if (d['text'] != null) parts.add('“${d['text']}”');
    if (d['slowmode'] != null) parts.add(l10n.ssSlowmode(d['slowmode']));
    if (d['private'] != null) parts.add(d['private'] == true ? l10n.ssPrivate : l10n.ssPublic);
    return parts.join(' · ');
  }

  @override
  Widget build(BuildContext context) {
    final filters = {for (final k in const [null, 'role.', 'perms.', 'channel.', 'ban', 'kick', 'mute', 'message.', 'report.']) k: l10n.ssFilter((k ?? 'all').replaceAll('.', ''))};
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(20, 14, 20, 6),
        child: Row(children: [
          SizedBox(
            width: 220,
            child: TextField(
              controller: _actor,
              decoration: InputDecoration(isDense: true, hintText: l10n.ssActor, prefixIcon: const Icon(Icons.person_search_outlined, size: 19)),
              onSubmitted: (_) => _load(reset: true),
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Wrap(spacing: 6, runSpacing: 6, children: [
              for (final f in filters.entries)
                ChoiceChip(
                  label: Text(f.value),
                  selected: _action == f.key,
                  onSelected: (_) {
                    _action = f.key;
                    _load(reset: true);
                  },
                ),
            ]),
          ),
        ]),
      ),
      Expanded(
        child: _entries.isEmpty && !_loading
            ? Center(child: Text(l10n.repNone, style: TextStyle(color: MagnupColors.muted)))
            : ListView.builder(
                padding: const EdgeInsets.fromLTRB(12, 4, 12, 16),
                itemCount: _entries.length + (_end ? 0 : 1),
                itemBuilder: (ctx, i) {
                  if (i >= _entries.length) {
                    if (!_loading) WidgetsBinding.instance.addPostFrameCallback((_) => _load());
                    return const Padding(padding: EdgeInsets.all(16), child: Center(child: CircularProgressIndicator(strokeWidth: 2)));
                  }
                  final e = _entries[i];
                  final ts = DateTime.fromMillisecondsSinceEpoch((e['ts'] as num).toInt());
                  final action = e['action'] as String;
                  final detail = _detail(e);
                  return ListTile(
                    dense: true,
                    leading: NickAvatar(nick: e['actor'] as String? ?? '?', size: 30),
                    title: Text.rich(TextSpan(children: [
                      TextSpan(text: '${e['actor']} ', style: const TextStyle(fontWeight: FontWeight.w700)),
                      TextSpan(text: auditLabels[action] ?? action),
                      if (e['target'] != null) TextSpan(text: ' · ${e['target']}', style: const TextStyle(fontWeight: FontWeight.w600)),
                    ])),
                    subtitle: detail.isEmpty ? null : Text(detail, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted)),
                    trailing: Text('${dayLabel(ts)} ${hhmm(ts)}', style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
                  );
                },
              ),
      ),
    ]);
  }
}
