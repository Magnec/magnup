// Managing a support workspace (5.0, karar 0062): a whole page. Wide windows keep the
// sections in a menu on the left; a phone shows the menu, then a section. A part of
// support_ui.dart: it shares its helpers.

part of 'support_ui.dart';

enum _Sec { members, teams, channels, canned, macros, fields, rules, hours, csat, articles, ai, reports, privacy, api }

IconData _secIcon(_Sec s) => switch (s) {
      _Sec.members => Icons.people_outline,
      _Sec.teams => Icons.groups_outlined,
      _Sec.channels => Icons.hub_outlined,
      _Sec.canned => Icons.bolt_outlined,
      _Sec.macros => Icons.playlist_play,
      _Sec.fields => Icons.text_fields,
      _Sec.privacy => Icons.privacy_tip_outlined,
      _Sec.rules => Icons.auto_mode,
      _Sec.hours => Icons.schedule,
      _Sec.csat => Icons.sentiment_satisfied_alt_outlined,
      _Sec.articles => Icons.menu_book_outlined,
      _Sec.ai => Icons.auto_awesome_outlined,
      _Sec.reports => Icons.insights_outlined,
      _Sec.api => Icons.webhook,
    };

String _secTitle(_Sec s) => switch (s) {
      _Sec.members => l10n.supportMembers,
      _Sec.teams => l10n.supportTeams,
      _Sec.channels => l10n.supportChannels,
      _Sec.canned => l10n.supportCanned,
      _Sec.macros => l10n.supportMacros,
      _Sec.fields => l10n.supportFields,
      _Sec.privacy => l10n.supportPrivacy,
      _Sec.rules => l10n.supportRules,
      _Sec.hours => l10n.supportHoursSla,
      _Sec.csat => l10n.supportCsatTitle,
      _Sec.articles => l10n.supportArticles,
      _Sec.ai => l10n.supportAi,
      _Sec.reports => l10n.supportReports,
      _Sec.api => l10n.supportApi,
    };

String _secHint(_Sec s) => switch (s) {
      _Sec.members => l10n.supportMembersHint,
      _Sec.teams => l10n.supportTeamsHint,
      _Sec.channels => l10n.supportChannelsHint,
      _Sec.canned => l10n.supportCannedHint,
      _Sec.macros => l10n.supportMacrosHint,
      _Sec.fields => l10n.supportFieldsHint,
      _Sec.privacy => l10n.supportPrivacyHint,
      _Sec.rules => l10n.supportRulesSubtitle,
      _Sec.hours => l10n.supportHoursSlaHint,
      _Sec.csat => l10n.supportCsatHint,
      _Sec.articles => l10n.supportArticlesHint,
      _Sec.ai => l10n.supportAiHint,
      _Sec.reports => l10n.supportReportsSubtitle,
      _Sec.api => l10n.supportApiHint,
    };

class _ManagePage extends StatefulWidget {
  const _ManagePage({required this.session, this.at});
  final AccountSession session;

  /// The section to open at; null: the usual first one.
  final _Sec? at;

  @override
  State<_ManagePage> createState() => _ManagePageState();
}

class _ManagePageState extends State<_ManagePage> {
  /// Null: the menu (a phone), or the first section (a wide window).
  late _Sec? _at = widget.at;

  /// The open section has changes not saved yet.
  bool _dirty = false;

  Future<bool> _mayLeave() async {
    if (!_dirty) return true;
    final ok = await _confirm(context, l10n.supportUnsaved, l10n.supportUnsavedLeave, action: l10n.supportDiscard);
    if (ok) _dirty = false;
    return ok;
  }

  Future<void> _go(_Sec? s) async {
    if (s == _at || !await _mayLeave() || !mounted) return;
    setState(() => _at = s);
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final s = widget.session;
    final ws = s.support.ws;
    if (ws == null || !ws.isAdmin) return Scaffold(appBar: AppBar(title: Text(l10n.supportManage)));
    return LayoutBuilder(builder: (context, box) {
      final wide = box.maxWidth >= 860;
      final at = _at ?? (wide ? _Sec.members : null);
      return PopScope(
        canPop: !_dirty && (wide || at == null),
        onPopInvokedWithResult: (did, _) async {
          if (did) return;
          if (!await _mayLeave() || !context.mounted) return;
          if (!wide && _at != null) {
            setState(() => _at = null);
          } else {
            Navigator.of(context).pop();
          }
        },
        child: Scaffold(
          appBar: AppBar(
            title: Text(!wide && at != null ? _secTitle(at) : l10n.supportManage),
            backgroundColor: MagnupColors.panel,
            shape: Border(bottom: BorderSide(color: MagnupColors.border)),
          ),
          body: SafeArea(
            top: false,
            child: at == null
                ? _menu(ws, null)
                : wide
                    ? Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                        Container(width: 264, color: MagnupColors.panel, child: _menu(ws, at)),
                        VerticalDivider(width: 1, color: MagnupColors.border),
                        Expanded(child: _section(at, wide)),
                      ])
                    : _section(at, wide),
          ),
        ),
      );
    });
  }

  Widget _menu(SupportWs ws, _Sec? at) {
    final sp = widget.session.support;
    final broken = sp.inboxes.where((i) => i.enabled && i.statusOk == false).length;
    final rail = at != null;
    Widget item(_Sec x) {
      final on = x == at;
      final count = switch (x) { _Sec.members => sp.members.length, _Sec.teams => sp.teams.length, _Sec.channels => sp.inboxes.length, _Sec.canned => sp.canned.length, _Sec.macros => sp.macros.length, _ => 0 };
      return Padding(
        padding: EdgeInsets.symmetric(horizontal: rail ? 10 : 0, vertical: rail ? 1 : 0),
        child: Material(
          color: on ? MagnupColors.accent.withValues(alpha: 0.14) : Colors.transparent,
          borderRadius: rail ? BorderRadius.circular(10) : null,
          child: InkWell(
            borderRadius: rail ? BorderRadius.circular(10) : null,
            onTap: () => _go(x),
            child: Padding(
              padding: EdgeInsets.symmetric(horizontal: rail ? 12 : 16, vertical: rail ? 10 : 13),
              child: Row(children: [
                Icon(_secIcon(x), size: 20, color: on ? MagnupColors.accent : MagnupColors.muted),
                const SizedBox(width: 14),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(_secTitle(x), style: TextStyle(fontWeight: on ? FontWeight.w700 : FontWeight.w600, fontSize: rail ? 14 : 15)),
                    if (!rail) Text(_secHint(x), maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
                  ]),
                ),
                const SizedBox(width: 8),
                if (x == _Sec.channels && broken > 0)
                  Tooltip(message: l10n.supportChannelsBroken(broken), child: Icon(Icons.error, size: 17, color: MagnupColors.danger))
                else if (count > 0)
                  Text('$count', style: TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600, color: MagnupColors.muted)),
                if (!rail) ...[const SizedBox(width: 6), Icon(Icons.chevron_right, size: 20, color: MagnupColors.muted)],
              ]),
            ),
          ),
        ),
      );
    }

    Widget group(String title, List<_Sec> items) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: EdgeInsets.fromLTRB(rail ? 22 : 4, 18, 16, 8),
            child: Text(title, style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, letterSpacing: 0.3, color: MagnupColors.muted)),
          ),
          if (rail) for (final x in items) item(x) else _Group(children: [for (final x in items) item(x)]),
        ]);

    return SingleChildScrollView(padding: EdgeInsets.fromLTRB(rail ? 0 : 16, rail ? 18 : 16, rail ? 0 : 16, 24), child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: EdgeInsets.symmetric(horizontal: rail ? 20 : 4),
        child: Row(children: [
          _Initial(name: ws.name, size: 38, square: true),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(ws.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
              Text(l10n.supportRoleName(ws.role), style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
            ]),
          ),
        ]),
      ),
      group(l10n.supportGroupTeam, const [_Sec.members, _Sec.teams]),
      group(l10n.supportGroupContact, const [_Sec.channels, _Sec.canned, _Sec.macros, _Sec.fields]),
      group(l10n.supportGroupAuto, const [_Sec.rules, _Sec.hours, _Sec.csat]),
      group(l10n.supportGroupAi, const [_Sec.ai, _Sec.articles]),
      group(l10n.supportGroupInsight, const [_Sec.reports]),
      group(l10n.supportGroupData, const [_Sec.privacy]),
      group(l10n.supportGroupDev, const [_Sec.api]),
    ]));
  }

  Widget _section(_Sec at, bool wide) {
    final s = widget.session;
    void dirty(bool d) {
      if (d != _dirty) setState(() => _dirty = d);
    }

    return KeyedSubtree(
      key: ValueKey(at),
      child: switch (at) {
        _Sec.members => _MembersPane(session: s, wide: wide),
        _Sec.teams => _TeamsPane(session: s, wide: wide),
        _Sec.channels => _ChannelsPane(session: s, wide: wide),
        _Sec.canned => _CannedPane(session: s, wide: wide),
        _Sec.macros => _MacrosPane(session: s, wide: wide),
        _Sec.fields => _FieldsPane(session: s, wide: wide),
        _Sec.privacy => _PrivacyPane(session: s, wide: wide, onDirty: dirty),
        _Sec.rules => _RulesPane(session: s, wide: wide),
        _Sec.hours => _HoursPane(session: s, wide: wide, onDirty: dirty),
        _Sec.csat => _CsatPane(session: s, wide: wide, onDirty: dirty),
        _Sec.articles => _ArticlesPane(session: s, wide: wide),
        _Sec.ai => _AiPane(session: s, wide: wide, onDirty: dirty),
        _Sec.reports => _ReportPane(session: s, wide: wide),
        _Sec.api => _ApiPane(session: s, wide: wide),
      },
    );
  }
}

// ------------------------------------------------------------------ the building blocks

/// A section: its title (the app bar has it on a phone), what it is for, its main button,
/// then its content in a readable column. [footer] stays at the bottom (the save bar).
class _Pane extends StatelessWidget {
  const _Pane({required this.sec, required this.wide, required this.children, this.action, this.footer, this.hint, this.maxWidth = 760});
  final _Sec sec;
  final bool wide;
  final List<Widget> children;
  final Widget? action, footer;
  final String? hint;
  final double maxWidth;

  @override
  Widget build(BuildContext context) {
    final pad = wide ? 32.0 : 16.0;
    final text = Text(hint ?? _secHint(sec), style: TextStyle(color: MagnupColors.muted, fontSize: 13.5, height: 1.4));
    final head = wide
        ? Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(_secTitle(sec), style: const TextStyle(fontSize: 21, fontWeight: FontWeight.w800)),
                const SizedBox(height: 4),
                text,
              ]),
            ),
            if (action != null) ...[const SizedBox(width: 20), action!],
          ])
        : Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [text, if (action != null) ...[const SizedBox(height: 14), action!]]);
    Widget centred(Widget w) => Align(alignment: Alignment.topCenter, child: ConstrainedBox(constraints: BoxConstraints(maxWidth: maxWidth), child: w));
    return Column(children: [
      Expanded(
        // Not lazy: a section is short, and every field must exist to be saved and scrolled to.
        child: SingleChildScrollView(
          padding: EdgeInsets.fromLTRB(pad, wide ? 28 : 16, pad, 40),
          child: centred(Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [head, const SizedBox(height: 20), ...children])),
        ),
      ),
      if (footer != null)
        Container(
          width: double.infinity,
          decoration: BoxDecoration(color: MagnupColors.panel, border: Border(top: BorderSide(color: MagnupColors.border))),
          padding: EdgeInsets.symmetric(horizontal: pad, vertical: 10),
          child: Center(heightFactor: 1, child: ConstrainedBox(constraints: BoxConstraints(maxWidth: maxWidth), child: footer!)),
        ),
    ]);
  }
}

/// Rows or fields in one bordered card.
class _Group extends StatelessWidget {
  const _Group({required this.children, this.title, this.hint, this.padding = EdgeInsets.zero, this.divided = true, this.trailing});
  final List<Widget> children;
  final String? title, hint;
  final EdgeInsets padding;
  final bool divided;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Material(
          color: MagnupColors.panel,
          clipBehavior: Clip.antiAlias,
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14), side: BorderSide(color: MagnupColors.border)),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            if (title != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 14, 12, 0),
                child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Expanded(
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      Text(title!, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
                      if (hint != null) Padding(padding: const EdgeInsets.only(top: 3), child: Text(hint!, style: TextStyle(fontSize: 13, height: 1.35, color: MagnupColors.muted))),
                    ]),
                  ),
                  if (trailing != null) ...[const SizedBox(width: 8), trailing!],
                ]),
              ),
            Padding(
              padding: padding,
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                for (final (i, c) in children.indexed) ...[if (i > 0 && divided) Divider(height: 1, color: MagnupColors.border), c],
              ]),
            ),
          ]),
        ),
        const SizedBox(height: 16),
      ]);
}

/// One line of a [_Group]: something on the left, two lines of text, actions on the right.
class _Line extends StatelessWidget {
  const _Line({required this.title, this.subtitle, this.subtitleWidget, this.leading, this.trailing = const [], this.onTap});
  final String title;
  final String? subtitle;

  /// In place of [subtitle], when it is more than words.
  final Widget? subtitleWidget, leading;
  final List<Widget> trailing;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => InkWell(
        onTap: onTap,
        child: Padding(
          padding: EdgeInsets.fromLTRB(16, 10, trailing.isEmpty ? 16 : 6, 10),
          child: Row(children: [
            if (leading != null) ...[leading!, const SizedBox(width: 14)],
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 14.5)),
                if (subtitleWidget != null) Padding(padding: const EdgeInsets.only(top: 2), child: subtitleWidget!),
                if (subtitle != null && subtitle!.isNotEmpty)
                  Padding(
                    padding: const EdgeInsets.only(top: 2),
                    child: Text(subtitle!, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13, height: 1.3, color: MagnupColors.muted)),
                  ),
              ]),
            ),
            if (trailing.isNotEmpty) const SizedBox(width: 8),
            ...trailing,
          ]),
        ),
      );
}

/// An icon in a soft square (a channel, a team).
class _IconTile extends StatelessWidget {
  const _IconTile(this.icon, {this.color});
  final IconData icon;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final c = color ?? MagnupColors.muted;
    return Container(
      width: 38,
      height: 38,
      decoration: BoxDecoration(color: c.withValues(alpha: 0.13), borderRadius: BorderRadius.circular(10)),
      child: Icon(icon, size: 19, color: c),
    );
  }
}

/// Nothing here yet: what this is for, inside the card its rows would be in.
class _Nothing extends StatelessWidget {
  const _Nothing({required this.icon, required this.text});
  final IconData icon;
  final String text;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 36),
        child: Column(children: [
          Icon(icon, size: 30, color: MagnupColors.muted),
          const SizedBox(height: 12),
          ConstrainedBox(constraints: const BoxConstraints(maxWidth: 420), child: Text(text, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted, height: 1.45))),
        ]),
      );
}

/// Fields one under another with even gaps.
class _Fields extends StatelessWidget {
  const _Fields(this.children);
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        for (final (i, c) in children.indexed) ...[if (i > 0) const SizedBox(height: 16), c],
      ]);
}

/// Two (or more) fields side by side where they fit, else one per line.
class _Side extends StatelessWidget {
  const _Side(this.children);
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, box) => box.maxWidth < 190.0 * children.length * MediaQuery.textScalerOf(context).scale(1)
            ? _Fields(children)
            : Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                for (final (i, c) in children.indexed) ...[if (i > 0) const SizedBox(width: 12), Expanded(child: c)],
              ]),
      );
}

/// A form in a window: help on top, fields with even gaps, and a save button that waits
/// until [ready] (so a press never does nothing).
class _FormDialog extends StatelessWidget {
  const _FormDialog({required this.title, required this.children, required this.watch, required this.ready, required this.onSave, this.help, this.saveLabel, this.icon, this.iconColor});
  final String title;
  final String? help, saveLabel;
  final IconData? icon;
  final Color? iconColor;
  final List<Widget> children;
  final List<Listenable> watch;
  final bool Function() ready;
  final VoidCallback onSave;

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Row(children: [
          if (icon != null) ...[_IconTile(icon!, color: iconColor), const SizedBox(width: 12)],
          Expanded(child: Text(title)),
        ]),
        scrollable: true,
        content: SizedBox(
          width: 460,
          child: _Fields([
            if (help != null) Text(help!, style: TextStyle(fontSize: 13.5, height: 1.45, color: MagnupColors.muted)),
            ...children,
          ]),
        ),
        actionsPadding: const EdgeInsets.fromLTRB(24, 4, 24, 20),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonCancel)),
          ListenableBuilder(
            listenable: Listenable.merge(watch),
            builder: (_, __) => FilledButton(onPressed: ready() ? onSave : null, child: Text(saveLabel ?? l10n.commonSave)),
          ),
        ],
      );
}

/// "Unsaved changes" with undo and save, at the bottom of a settings section.
class _SaveBar extends StatelessWidget {
  const _SaveBar({required this.onUndo, required this.onSave, this.problem});
  final VoidCallback onUndo;
  final Future<void> Function()? onSave;
  final String? problem;

  @override
  Widget build(BuildContext context) => Wrap(alignment: WrapAlignment.spaceBetween, crossAxisAlignment: WrapCrossAlignment.center, spacing: 12, runSpacing: 6, children: [
        Row(mainAxisSize: MainAxisSize.min, children: [
          Icon(problem == null ? Icons.edit_outlined : Icons.error_outline, size: 18, color: problem == null ? MagnupColors.muted : MagnupColors.danger),
          const SizedBox(width: 8),
          Flexible(child: Text(problem ?? l10n.supportUnsaved, style: TextStyle(fontSize: 13.5, color: problem == null ? MagnupColors.text : MagnupColors.danger))),
        ]),
        Wrap(spacing: 8, runSpacing: 4, children: [
          TextButton(onPressed: onUndo, child: Text(l10n.commonUndo)),
          FilledButton(onPressed: onSave == null ? null : () => onSave!(), child: Text(l10n.commonSave)),
        ]),
      ]);
}

/// Calls the server for the open workspace and shows the error, if any; true when done.
Future<bool> _do(BuildContext context, AccountSession s, String m, Map<String, dynamic> p) async {
  final err = await AppScope.read(context).supportCall(s, m, p);
  if (context.mounted) _toast(context, err);
  return err == null;
}

void _say(BuildContext context, String text) {
  if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
}

// ------------------------------------------------------------------ members

class _MembersPane extends StatelessWidget {
  const _MembersPane({required this.session, required this.wide});
  final AccountSession session;
  final bool wide;

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final s = session;
    final ws = s.support.ws!;
    return _Pane(
      sec: _Sec.members,
      wide: wide,
      action: FilledButton.icon(
        icon: const Icon(Icons.person_add_alt, size: 18),
        label: Text(l10n.supportInvite),
        onPressed: () async {
          final r = await showDialog<(String, String)>(context: context, builder: (_) => _InviteDialog(owner: ws.role == 'owner'));
          if (r == null || !context.mounted) return;
          if (await _do(context, s, 'support.member.invite', {'user': r.$1, 'role': r.$2}) && context.mounted) _say(context, l10n.supportInviteSent(r.$1));
        },
      ),
      children: [
        _Group(children: [
          for (final m in s.support.members)
            _Line(
              leading: _Presence(availability: m.availability, child: _Initial(name: m.shown, size: 38)),
              title: m.shown,
              subtitle: '@${m.user}',
              trailing: [
                _Tag(l10n.supportRoleName(m.role), color: supportRank(m.role) >= supportRank('admin') ? MagnupColors.accent : null),
                if (m.user == s.nick || (ws.role != 'owner' && supportRank(m.role) >= supportRank('admin')))
                  const SizedBox(width: 10)
                else
                  PopupMenuButton<String>(
                    tooltip: l10n.supportMore,
                    onSelected: (v) async {
                      if (v != '-') {
                        await _do(context, s, 'support.member.role', {'user': m.user, 'role': v});
                      } else if (await _confirm(context, l10n.supportRemoveMember, l10n.supportRemoveMemberBody(m.shown)) && context.mounted) {
                        await _do(context, s, 'support.member.remove', {'user': m.user});
                      }
                    },
                    itemBuilder: (_) => [
                      for (final r in (ws.role == 'owner' ? supportRoles : const ['viewer', 'agent']))
                        CheckedPopupMenuItem(value: r, checked: r == m.role, enabled: r != m.role, child: Text(l10n.supportRoleName(r))),
                      const PopupMenuDivider(),
                      PopupMenuItem(value: '-', child: Text(l10n.supportRemoveMember, style: TextStyle(color: MagnupColors.danger))),
                    ],
                  ),
              ],
            ),
        ]),
        _Group(children: [
          SwitchListTile(
            contentPadding: const EdgeInsets.fromLTRB(16, 6, 12, 6),
            value: ws.settings['away_release'] == true,
            onChanged: (v) async => _toast(context, await AppScope.read(context).supportSaveSettings(s, {'away_release': v})),
            title: Text(l10n.supportAwayRelease, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 14.5)),
            subtitle: Padding(padding: const EdgeInsets.only(top: 4), child: Text(l10n.supportAwayReleaseHelp, style: const TextStyle(height: 1.4))),
          ),
        ]),
        _Group(title: l10n.supportRolesTitle, padding: const EdgeInsets.fromLTRB(16, 10, 16, 16), divided: false, children: [
          for (final r in const ['viewer', 'agent', 'admin', 'owner'])
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text.rich(TextSpan(children: [
                TextSpan(text: '${l10n.supportRoleName(r)}  ', style: const TextStyle(fontWeight: FontWeight.w700)),
                TextSpan(text: l10n.supportRoleHelp(r), style: TextStyle(color: MagnupColors.muted)),
              ]), style: const TextStyle(fontSize: 13.5, height: 1.4)),
            ),
        ]),
      ],
    );
  }
}

Color _presenceColor(String a) => switch (a) { 'online' => MagnupColors.online, 'busy' => MagnupColors.danger, _ => MagnupColors.muted };

/// A dot on an avatar: available, busy or away.
class _Presence extends StatelessWidget {
  const _Presence({required this.availability, required this.child});
  final String availability;
  final Widget child;

  @override
  Widget build(BuildContext context) => Tooltip(
        message: l10n.supportAvailability(availability),
        child: Stack(clipBehavior: Clip.none, children: [
          child,
          Positioned(
            right: -1,
            bottom: -1,
            child: Container(
              width: 12,
              height: 12,
              decoration: BoxDecoration(
                color: _presenceColor(availability),
                shape: BoxShape.circle,
                border: Border.all(color: MagnupColors.panel, width: 2),
              ),
            ),
          ),
        ]),
      );
}

class _InviteDialog extends StatefulWidget {
  const _InviteDialog({required this.owner});
  final bool owner;

  @override
  State<_InviteDialog> createState() => _InviteDialogState();
}

class _InviteDialogState extends State<_InviteDialog> {
  final _user = TextEditingController();
  String _role = 'agent';

  @override
  void dispose() {
    _user.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: l10n.supportInvite,
        help: l10n.supportInviteHelp,
        saveLabel: l10n.supportInvite,
        watch: [_user],
        ready: () => _user.text.trim().isNotEmpty,
        onSave: () => Navigator.pop(context, (_user.text.trim(), _role)),
        children: [
          TextField(controller: _user, autofocus: true, autocorrect: false, decoration: InputDecoration(labelText: l10n.supportInviteUser, prefixText: '@')),
          DropdownButtonFormField<String>(
            initialValue: _role,
            isExpanded: true,
            decoration: InputDecoration(labelText: l10n.supportRole, helperText: l10n.supportRoleHelp(_role), helperMaxLines: 3),
            items: [for (final r in (widget.owner ? supportRoles : const ['viewer', 'agent'])) DropdownMenuItem(value: r, child: Text(l10n.supportRoleName(r)))],
            onChanged: (v) => setState(() => _role = v ?? _role),
          ),
        ],
      );
}

// ------------------------------------------------------------------ canned replies

class _CannedPane extends StatelessWidget {
  const _CannedPane({required this.session, required this.wide});
  final AccountSession session;
  final bool wide;

  Future<void> _edit(BuildContext context, SupportCanned? q) async {
    final r = await showDialog<(String, String)>(context: context, builder: (_) => _CannedDialog(canned: q, fields: _fieldWords(session.support)));
    if (r == null || !context.mounted) return;
    await _do(context, session, q == null ? 'support.canned.create' : 'support.canned.update', {if (q != null) 'canned': q.id, 'short': r.$1, 'text': r.$2});
  }

  @override
  Widget build(BuildContext context) {
    AppScope.of(context);
    final canned = session.support.canned;
    return _Pane(
      sec: _Sec.canned,
      wide: wide,
      action: FilledButton.icon(icon: const Icon(Icons.add, size: 18), label: Text(l10n.supportAddCanned), onPressed: () => _edit(context, null)),
      children: [
        _Group(children: [
          if (canned.isEmpty) _Nothing(icon: Icons.bolt_outlined, text: l10n.supportCannedEmpty),
          for (final q in canned)
            _Line(
              title: '/${q.short}',
              subtitle: q.text,
              onTap: () => _edit(context, q),
              trailing: [
                IconButton(
                  tooltip: l10n.commonRemove,
                  icon: Icon(Icons.delete_outline, size: 19, color: MagnupColors.muted),
                  onPressed: () async {
                    if (await _confirm(context, l10n.supportDeleteCanned, l10n.supportDeleteCannedBody(q.short)) && context.mounted) {
                      await _do(context, session, 'support.canned.delete', {'canned': q.id});
                    }
                  },
                ),
              ],
            ),
        ]),
      ],
    );
  }
}

class _CannedDialog extends StatefulWidget {
  const _CannedDialog({this.canned, this.fields = const []});

  /// The workspace's own fields, to put into the text.
  final List<(String, String)> fields;
  final SupportCanned? canned;

  @override
  State<_CannedDialog> createState() => _CannedDialogState();
}

class _CannedDialogState extends State<_CannedDialog> {
  late final _short = TextEditingController(text: widget.canned?.short ?? '');
  late final _text = TextEditingController(text: widget.canned?.text ?? '');

  @override
  void dispose() {
    _short.dispose();
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _FormDialog(
        title: widget.canned == null ? l10n.supportAddCanned : l10n.supportEditCanned,
        watch: [_short, _text],
        ready: () => _short.text.trim().isNotEmpty && _text.text.trim().isNotEmpty,
        onSave: () => Navigator.pop(context, (_short.text.trim(), _text.text.trim())),
        children: [
          TextField(
            controller: _short,
            autofocus: widget.canned == null,
            maxLength: 32,
            decoration: InputDecoration(labelText: l10n.supportCannedShort, prefixText: '/', helperText: l10n.supportCannedShortHelp, counterText: ''),
          ),
          TextField(controller: _text, minLines: 4, maxLines: 10, maxLength: 4000, decoration: InputDecoration(labelText: l10n.supportCannedText, alignLabelWithHint: true)),
          _Insert(into: _text, fields: widget.fields),
        ],
      );
}

// ------------------------------------------------------------------ satisfaction survey

class _CsatPane extends StatefulWidget {
  const _CsatPane({required this.session, required this.wide, required this.onDirty});
  final AccountSession session;
  final bool wide;
  final ValueChanged<bool> onDirty;

  @override
  State<_CsatPane> createState() => _CsatPaneState();
}

class _CsatPaneState extends State<_CsatPane> {
  final _msg = TextEditingController();
  bool _on = false, _saving = false;
  (bool, String) _saved = (false, '');

  bool get _dirty => _saved != (_on, _msg.text.trim());

  @override
  void initState() {
    super.initState();
    _read();
    _msg.addListener(_changed);
  }

  void _read() {
    final c = supportMap(widget.session.support.ws?.settings['csat']) ?? const {};
    _saved = (c['enabled'] == true, c['message'] is String ? c['message'] as String : '');
    _on = _saved.$1;
    _msg.text = _saved.$2;
  }

  void _changed() {
    if (!mounted) return;
    setState(() {});
    widget.onDirty(_dirty);
  }

  @override
  void dispose() {
    _msg.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    setState(() => _saving = true);
    final sent = (_on, _msg.text.trim());
    final err = await AppScope.read(context).supportSaveSettings(widget.session, {
      'csat': {'enabled': sent.$1, 'message': sent.$2}
    });
    if (!mounted) return;
    setState(() {
      _saving = false;
      if (err == null) _saved = sent;
    });
    widget.onDirty(_dirty);
    err == null ? _say(context, l10n.supportSaved) : _toast(context, err);
  }

  @override
  Widget build(BuildContext context) {
    final question = _msg.text.trim().isEmpty ? l10n.supportCsatDefault : _msg.text.trim();
    return _Pane(
      sec: _Sec.csat,
      wide: widget.wide,
      footer: _dirty ? _SaveBar(onUndo: () { _read(); _changed(); }, onSave: _saving ? null : _save) : null,
      children: [
        _Group(children: [
          SwitchListTile(
            contentPadding: const EdgeInsets.fromLTRB(16, 6, 12, 6),
            value: _on,
            onChanged: (v) {
              _on = v;
              _changed();
            },
            title: Text(l10n.supportCsatAsk, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 14.5)),
            subtitle: Padding(padding: const EdgeInsets.only(top: 4), child: Text(l10n.supportCsatHelp, style: const TextStyle(height: 1.4))),
          ),
        ]),
        if (_on) ...[
          _Group(padding: const EdgeInsets.fromLTRB(16, 18, 16, 12), children: [
            TextField(
              controller: _msg,
              minLines: 2,
              maxLines: 4,
              maxLength: 500,
              decoration: InputDecoration(labelText: l10n.supportCsatQuestion, alignLabelWithHint: true, helperText: l10n.supportCsatQuestionHelp, helperMaxLines: 3),
            ),
          ]),
          // What a visitor of the site sees.
          _Group(title: l10n.supportPreview, padding: const EdgeInsets.fromLTRB(16, 12, 16, 18), children: [
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 380),
                child: Container(
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(14), border: Border.all(color: MagnupColors.border)),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(question, style: const TextStyle(height: 1.4)),
                    const SizedBox(height: 12),
                    Wrap(spacing: 8, runSpacing: 8, children: [
                      for (var i = 1; i <= 5; i++)
                        Container(
                          width: 40,
                          height: 40,
                          alignment: Alignment.center,
                          decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border)),
                          child: Text('$i', style: const TextStyle(fontWeight: FontWeight.w700)),
                        ),
                    ]),
                  ]),
                ),
              ),
            ),
          ]),
        ],
      ],
    );
  }
}

// ------------------------------------------------------------------ business hours and SLA

const _zones = ['Europe/Istanbul', 'Europe/London', 'Europe/Berlin', 'Europe/Paris', 'Europe/Moscow', 'Asia/Dubai', 'Asia/Baku', 'Asia/Tokyo', 'America/New_York', 'America/Chicago', 'America/Los_Angeles', 'UTC'];
const _dayKeys = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'];

/// Minutes, typed as a number of minutes, hours or days.
class _DurCtl {
  final text = TextEditingController();
  int unit = 1;

  set minutes(int? m) {
    unit = m == null || m == 0 ? 1 : (m % 1440 == 0 ? 1440 : (m % 60 == 0 ? 60 : 1));
    text.text = m == null ? '' : '${m ~/ unit}';
  }

  int? get minutes {
    final n = int.tryParse(text.text.trim());
    return n == null ? null : n * unit;
  }

  bool get ok => text.text.trim().isEmpty || (minutes != null && minutes! >= 1 && minutes! <= 525600);
}

class _HoursPane extends StatefulWidget {
  const _HoursPane({required this.session, required this.wide, required this.onDirty});
  final AccountSession session;
  final bool wide;
  final ValueChanged<bool> onDirty;

  @override
  State<_HoursPane> createState() => _HoursPaneState();
}

class _HoursPaneState extends State<_HoursPane> {
  String _tz = 'Europe/Istanbul';

  /// Minutes from midnight: start and end of each day (null: closed).
  final Map<String, (int, int)?> _days = {};

  /// Ranges after a day's first one (set through the API); kept as they are.
  final Map<String, List<Object?>> _extra = {};
  Map<String, dynamic> _sla0 = const {};
  List<String> _holidays = [];
  final _auto = TextEditingController();
  /// Off: always open (every day is sent empty, which the server reads that way).
  bool _use = false;
  bool _sla = false, _slaHours = false, _saving = false;
  final _first = _DurCtl(), _next = _DurCtl(), _resolve = _DurCtl(), _urgent = _DurCtl();
  String _saved = '';

  static int? _min(Object? v) {
    final p = '$v'.split(':');
    final h = p.length == 2 ? int.tryParse(p[0]) : null, m = p.length == 2 ? int.tryParse(p[1]) : null;
    return h == null || m == null || h < 0 || h > 24 || m < 0 || m > 59 ? null : h * 60 + m;
  }

  static String _fmt(int m) => '${(m ~/ 60).toString().padLeft(2, '0')}:${(m % 60).toString().padLeft(2, '0')}';

  @override
  void initState() {
    super.initState();
    _read();
    for (final c in [_auto, _first.text, _next.text, _resolve.text, _urgent.text]) {
      c.addListener(_changed);
    }
  }

  void _read() {
    final st = widget.session.support.ws?.settings ?? const <String, dynamic>{};
    _tz = st['timezone'] is String ? st['timezone'] as String : 'Europe/Istanbul';
    final hours = supportMap(st['hours']) ?? const <String, dynamic>{};
    final days = supportMap(hours['days']);
    _extra.clear();
    _use = days != null && days.values.any((l) => l is List && l.isNotEmpty);
    for (final d in _dayKeys) {
      final list = days?[d];
      if (!_use) {
        // First time: the usual working week.
        _days[d] = d == 'sat' || d == 'sun' ? null : (540, 1080);
      } else if (list is List && list.isNotEmpty && list.first is List && (list.first as List).length == 2) {
        final a = _min((list.first as List).first), b = _min((list.first as List).last);
        _days[d] = a != null && b != null ? (a, b) : null;
        _extra[d] = list.skip(1).toList();
      } else {
        _days[d] = null;
      }
    }
    _holidays = [for (final h in (hours['holidays'] is List ? hours['holidays'] as List : const [])) '$h']..sort();
    _auto.text = hours['auto_reply'] is String ? hours['auto_reply'] as String : '';
    _sla0 = supportMap(st['sla']) ?? const <String, dynamic>{};
    _sla = _sla0['enabled'] == true;
    _slaHours = _sla0['business_hours'] == true;
    int? n(Object? m, String k) => m is Map && m[k] is num ? (m[k] as num).toInt() : null;
    final def = _sla0['default'];
    _first.minutes = def is Map ? n(def, 'first') : 60;
    _next.minutes = def is Map ? n(def, 'next') : 120;
    _resolve.minutes = def is Map ? n(def, 'resolve') : 1440;
    _urgent.minutes = n(_sla0['urgent'], 'first');
    _saved = jsonEncode(_result());
  }

  bool get _dirty => jsonEncode(_result()) != _saved;

  void _changed() {
    if (!mounted) return;
    setState(() {});
    widget.onDirty(_dirty);
  }

  @override
  void dispose() {
    for (final c in [_auto, _first.text, _next.text, _resolve.text, _urgent.text]) {
      c.dispose();
    }
    super.dispose();
  }

  String _dayName(String d) {
    final names = l10n.supportWeekdaysLong.split(',');
    return names.length == 7 ? names[_dayKeys.indexOf(d)] : d;
  }

  Future<void> _pick(String d, bool start) async {
    final cur = _days[d]!;
    final at = start ? cur.$1 : cur.$2;
    final t = await showTimePicker(context: context, initialTime: TimeOfDay(hour: (at ~/ 60) % 24, minute: at % 60));
    if (t == null) return;
    final m = t.hour * 60 + t.minute;
    // Midnight as an end is the end of the day.
    _days[d] = start ? (m, cur.$2) : (cur.$1, m == 0 ? 1440 : m);
    _changed();
  }

  Future<void> _addHoliday() async {
    final now = DateTime.now();
    final d = await showDatePicker(context: context, firstDate: DateTime(now.year, now.month, now.day), lastDate: DateTime(now.year + 3, 12, 31), helpText: l10n.supportAddHoliday);
    if (d == null) return;
    final iso = '${d.year}-${d.month.toString().padLeft(2, '0')}-${d.day.toString().padLeft(2, '0')}';
    if (!_holidays.contains(iso)) _holidays = [..._holidays, iso]..sort();
    _changed();
  }

  String? get _problem {
    if (_use && _days.values.every((r) => r == null)) return l10n.supportHoursNone;
    for (final d in _use ? _dayKeys : const <String>[]) {
      if (_days[d] case final r? when r.$2 <= r.$1) return l10n.supportHoursOrder(_dayName(d));
    }
    if (_sla && ![_first, _next, _resolve, _urgent].every((c) => c.ok)) return l10n.supportSlaRange;
    return null;
  }

  Map<String, dynamic> _result() => {
        'timezone': _tz,
        'hours': {
          'days': {
            for (final d in _dayKeys)
              d: [
                if (_use && _days[d] != null) ...[
                  [_fmt(_days[d]!.$1), _fmt(_days[d]!.$2)],
                  ...?_extra[d],
                ]
              ]
          },
          'holidays': _holidays,
          'auto_reply': _auto.text.trim(),
        },
        'sla': {
          'enabled': _sla,
          'business_hours': _slaHours,
          'default': {
            if (_first.minutes case final v?) 'first': v,
            if (_next.minutes case final v?) 'next': v,
            if (_resolve.minutes case final v?) 'resolve': v,
          },
          // Durations set through the API (high priority, urgent next and resolve) stay.
          if (_sla0['high'] is Map) 'high': _sla0['high'],
          'urgent': {...?supportMap(_sla0['urgent'])}
            ..remove('first')
            ..addAll({if (_urgent.minutes case final v?) 'first': v}),
        },
      };

  Future<void> _save() async {
    setState(() => _saving = true);
    final r = _result();
    final err = await AppScope.read(context).supportSaveSettings(widget.session, r);
    if (!mounted) return;
    setState(() {
      _saving = false;
      if (err == null) _saved = jsonEncode(r);
    });
    widget.onDirty(_dirty);
    err == null ? _say(context, l10n.supportSaved) : _toast(context, err);
  }

  Widget _time(String d, bool start) => OutlinedButton(
        style: OutlinedButton.styleFrom(padding: const EdgeInsets.symmetric(horizontal: 14), minimumSize: const Size(0, 38), backgroundColor: MagnupColors.panel2),
        onPressed: () => _pick(d, start),
        child: Text(_fmt(start ? _days[d]!.$1 : _days[d]!.$2), style: const TextStyle(fontFeatures: [FontFeature.tabularFigures()])),
      );

  Widget _day(String d) => LayoutBuilder(builder: (context, box) {
        final r = _days[d];
        final tight = box.maxWidth < 315 * MediaQuery.textScalerOf(context).scale(1);
        final name = Text(_dayName(d), style: TextStyle(fontWeight: FontWeight.w600, color: r == null ? MagnupColors.muted : null));
        // A tick, not a switch: seven big switches would shout.
        final toggle = Checkbox(
          value: r != null,
          semanticLabel: _dayName(d),
          onChanged: (v) {
            _days[d] = v == true ? (540, 1080) : null;
            _changed();
          },
        );
        final times = r == null
            ? Text(l10n.supportClosed, style: TextStyle(color: MagnupColors.muted))
            : FittedBox(
                fit: BoxFit.scaleDown,
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  _time(d, true),
                  Padding(padding: const EdgeInsets.symmetric(horizontal: 8), child: Text('–', style: TextStyle(color: MagnupColors.muted))),
                  _time(d, false),
                ]),
              );
        return Padding(
          padding: const EdgeInsets.fromLTRB(8, 3, 16, 3),
          child: tight
              // On a phone the times go under the day.
              ? Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Row(children: [toggle, const SizedBox(width: 6), Expanded(child: name), if (r == null) Flexible(child: times)]),
                  if (r != null) Padding(padding: const EdgeInsets.only(left: 46, bottom: 8), child: times),
                ])
              : Row(children: [toggle, const SizedBox(width: 6), Expanded(child: name), const SizedBox(width: 8), times]),
        );
      });

  Widget _dur(_DurCtl c, String label) => TextField(
        controller: c.text,
        keyboardType: TextInputType.number,
        inputFormatters: [FilteringTextInputFormatter.digitsOnly, LengthLimitingTextInputFormatter(6)],
        decoration: InputDecoration(
          labelText: label,
          errorText: c.ok ? null : l10n.supportSlaRange,
          errorMaxLines: 2,
          suffixIcon: Padding(
            padding: const EdgeInsets.only(right: 6),
            child: DropdownButtonHideUnderline(
              child: DropdownButton<int>(
                value: c.unit,
                isDense: true,
                borderRadius: BorderRadius.circular(10),
                style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: MagnupColors.muted, fontWeight: FontWeight.w600),
                items: [
                  DropdownMenuItem(value: 1, child: Text(l10n.supportUnitMinutes)),
                  DropdownMenuItem(value: 60, child: Text(l10n.supportUnitHours)),
                  DropdownMenuItem(value: 1440, child: Text(l10n.supportUnitDays)),
                ],
                onChanged: (v) {
                  c.unit = v ?? 1;
                  _changed();
                },
              ),
            ),
          ),
        ),
      );

  @override
  Widget build(BuildContext context) {
    final problem = _problem;
    return _Pane(
      sec: _Sec.hours,
      wide: widget.wide,
      footer: _dirty ? _SaveBar(onUndo: () { _read(); _changed(); }, onSave: _saving || problem != null ? null : _save, problem: problem) : null,
      children: [
        _Group(padding: const EdgeInsets.fromLTRB(16, 18, 16, 16), children: [
          DropdownButtonFormField<String>(
            // Rebuilt when "undo" brings the saved one back.
            key: ValueKey(_tz),
            initialValue: _zones.contains(_tz) ? _tz : null,
            isExpanded: true,
            decoration: InputDecoration(labelText: l10n.supportTimezone, helperText: l10n.supportTimezoneHelp, helperMaxLines: 2),
            hint: Text(_tz),
            items: [for (final z in _zones) DropdownMenuItem(value: z, child: Text(z.replaceAll('_', ' ')))],
            onChanged: (v) {
              _tz = v ?? _tz;
              _changed();
            },
          ),
        ]),
        _Group(
          title: l10n.supportHours,
          hint: _use ? l10n.supportHoursHelp : l10n.supportHoursAlways,
          trailing: Switch(
            value: _use,
            onChanged: (v) {
              _use = v;
              _changed();
            },
          ),
          padding: EdgeInsets.only(top: _use ? 10 : 14, bottom: _use ? 6 : 0),
          divided: false,
          children: [if (_use) for (final d in _dayKeys) _day(d)],
        ),
        if (_use) _Group(title: l10n.supportHolidays, hint: l10n.supportHolidaysHint, padding: const EdgeInsets.fromLTRB(16, 12, 16, 16), children: [
          Wrap(spacing: 8, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
            for (final h in _holidays)
              InputChip(
                label: Text(DateTime.tryParse(h) == null ? h : MaterialLocalizations.of(context).formatShortDate(DateTime.parse(h))),
                deleteButtonTooltipMessage: l10n.commonRemove,
                onDeleted: () {
                  _holidays = [for (final x in _holidays) if (x != h) x];
                  _changed();
                },
              ),
            ActionChip(avatar: const Icon(Icons.add), label: Text(l10n.supportAddHoliday), onPressed: _addHoliday),
          ]),
        ]),
        if (_use) _Group(title: l10n.supportAutoReplyText, hint: l10n.supportAutoReplyHelp, padding: const EdgeInsets.fromLTRB(16, 14, 16, 10), children: [
          TextField(controller: _auto, minLines: 2, maxLines: 5, maxLength: 1000, decoration: InputDecoration(hintText: l10n.supportAutoReplyHint, hintMaxLines: 3)),
        ]),
        _Group(
          title: l10n.supportSla,
          hint: l10n.supportSlaHelp,
          trailing: Switch(
            value: _sla,
            onChanged: (v) {
              _sla = v;
              _changed();
            },
          ),
          padding: EdgeInsets.fromLTRB(16, _sla ? 18 : 14, 16, _sla ? 10 : 0),
          divided: false,
          children: [
            if (_sla)
              _Fields([
                _Side([_dur(_first, l10n.supportSlaFirst), _dur(_next, l10n.supportSlaNext)]),
                _Side([_dur(_resolve, l10n.supportSlaResolve), _dur(_urgent, l10n.supportSlaUrgentFirst)]),
                CheckboxListTile(
                  contentPadding: EdgeInsets.zero,
                  controlAffinity: ListTileControlAffinity.leading,
                  value: _slaHours,
                  onChanged: (v) {
                    _slaHours = v ?? false;
                    _changed();
                  },
                  title: Text(l10n.supportSlaBusinessHours, style: const TextStyle(fontSize: 14.5)),
                ),
              ]),
          ],
        ),
      ],
    );
  }
}
