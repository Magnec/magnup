// "Kimler yazabilir?" (karar 0042): everyone, read-only (only those who manage the
// channel) or chosen roles. Used when opening a channel and in its settings.

import 'package:flutter/material.dart';

import '../core/models.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

class WritePicker extends StatelessWidget {
  const WritePicker({super.key, required this.session, required this.mode, required this.roles, required this.onChanged});
  final AccountSession session;
  final String mode;
  final List<int> roles;
  final void Function(String mode, List<int> roles) onChanged;

  @override
  Widget build(BuildContext context) {
    final choosable = session.roles.where((r) => !r.everyone).toList()..sort((a, b) => b.position.compareTo(a.position));
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      SegmentedButton<String>(
        showSelectedIcon: false,
        segments: [
          ButtonSegment(value: 'everyone', icon: const Icon(Icons.edit_outlined, size: 17), label: Text(l10n.writeEveryone)),
          ButtonSegment(value: 'managers', icon: const Icon(Icons.campaign_outlined, size: 17), label: Text(l10n.writeReadOnly)),
          ButtonSegment(value: 'roles', icon: const Icon(Icons.badge_outlined, size: 17), label: Text(l10n.writeRoles)),
        ],
        selected: {mode},
        onSelectionChanged: (v) => onChanged(v.first, roles),
      ),
      const SizedBox(height: 6),
      Text(
        switch (mode) {
          'managers' => l10n.writeManagersHelp,
          'roles' => l10n.writeRolesHelp,
          _ => l10n.writeEveryoneHelp,
        },
        style: TextStyle(color: MagnupColors.muted, fontSize: 12.5),
      ),
      if (mode == 'roles') ...[
        const SizedBox(height: 8),
        if (choosable.isEmpty)
          Text(l10n.writeNoRoles, style: TextStyle(color: MagnupColors.warning, fontSize: 12.5))
        else
          Wrap(spacing: 6, runSpacing: 6, children: [
            for (final r in choosable)
              FilterChip(
                label: Text(r.name),
                selected: roles.contains(r.id),
                avatar: r.colorValue == null ? null : CircleAvatar(radius: 5, backgroundColor: r.colorValue),
                onSelected: (on) => onChanged(mode, on ? [...roles, r.id] : roles.where((x) => x != r.id).toList()),
              ),
          ]),
      ],
    ]);
  }
}

/// The line shown instead of the composer to someone who may not write here.
String cannotWriteText(AccountSession s, Buffer b) {
  switch (b.writeMode) {
    case 'managers':
      return l10n.writeBlockedReadOnly;
    case 'roles':
      final names = [for (final r in s.roles) if (b.writeRoles.contains(r.id)) r.name];
      return names.isEmpty ? l10n.writeBlockedSomeRoles : l10n.writeBlockedRoles(names.join(', '));
    default:
      return l10n.writeBlockedNoPerm;
  }
}
