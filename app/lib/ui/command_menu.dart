// The `/` menu above the message box on Magnup servers (karar 0047): typing `/` lists the
// commands (filtered as you type), and once a command is chosen it shows its parameters
// in order, with the choices of the current one.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

/// One line the menu can insert.
class MenuPick {
  const MenuPick(this.label, this.insert, {this.sub = '', this.icon});
  final String label, insert, sub;
  final IconData? icon;
}

/// What the menu shows for the text in the box.
class CommandMenuModel {
  CommandMenuModel.names(this.commands)
      : command = null,
        param = -1,
        partial = '',
        picks = const [];
  CommandMenuModel.params(this.command, this.param, this.partial, this.picks) : commands = const [];

  /// Typing the name: the matching commands.
  final List<CommandInfo> commands;

  /// Typing the parameters of [command]: the current one, what is typed of it, and
  /// suggestions (choices, people, yes/no).
  final CommandInfo? command;
  final int param;
  final String partial;
  final List<MenuPick> picks;

  int get count => command == null ? commands.length : picks.length;

  /// `null`: no menu for this text.
  static CommandMenuModel? of(String text, List<CommandInfo> all, List<String> nicks) {
    if (!text.startsWith('/') || text.startsWith('//') || text.contains('\n')) return null;
    final body = text.substring(1);
    final sp = body.indexOf(' ');
    if (sp < 0) {
      final q = foldCommand(body);
      final starts = all.where((c) => foldCommand(c.display).startsWith(q)).toList();
      // After the names that start with it: names that contain it, then descriptions with a word
      // that starts with it ("an" should not find "Yaklaşan").
      bool wordStart(String t) => RegExp('(^|[^a-z0-9çğıöşü])${RegExp.escape(q)}').hasMatch(foldCommand(t)); // i18n-ignore
      final inside = q.isEmpty ? <CommandInfo>[] : all.where((c) => !starts.contains(c) && (foldCommand(c.display).contains(q) || wordStart(c.description))).toList();
      final list = [...starts, ...inside];
      return list.isEmpty ? null : CommandMenuModel.names(list);
    }
    final name = foldCommand(body.substring(0, sp));
    final cmd = all.where((c) => foldCommand(c.name) == name).firstOrNull;
    if (cmd == null || cmd.options.isEmpty) return null;
    // Which parameter is being typed: words so far ("quoted words" count as one).
    final args = body.substring(sp + 1);
    var done = 0;
    var cur = StringBuffer();
    var quote = '';
    for (final ch in args.split('')) {
      if (quote.isNotEmpty) {
        if (ch == quote) {
          quote = '';
        } else {
          cur.write(ch);
        }
      } else if (ch == '"' || ch == '“') {
        quote = ch == '"' ? '"' : '”';
      } else if (ch == ' ') {
        if (cur.isNotEmpty) {
          done++;
          cur = StringBuffer();
        }
      } else {
        cur.write(ch);
      }
    }
    final idx = done.clamp(0, cmd.options.length - 1);
    final o = cmd.options[idx];
    final partial = cur.toString();
    final p = foldCommand(partial.replaceFirst('@', ''));
    final picks = <MenuPick>[];
    // Every parameter has a value: nothing more to suggest.
    final full = done >= cmd.options.length || (done > idx);
    if (full) {
      return CommandMenuModel.params(cmd, idx, partial, picks);
    }
    if (o.choices.isNotEmpty) {
      for (final c in o.choices) {
        if (p.isEmpty || foldCommand(c.$1).contains(p) || foldCommand(c.$2).startsWith(p)) {
          picks.add(MenuPick(c.$1, c.$2.contains(' ') ? '"${c.$2}"' : c.$2, sub: c.$1 == c.$2 ? '' : c.$2, icon: Icons.label_outline_rounded));
        }
      }
    } else if (o.type == 'user') {
      for (final n in nicks) {
        if (p.isEmpty || foldCommand(n).startsWith(p)) picks.add(MenuPick(n, '@$n', icon: Icons.person_outline_rounded));
        if (picks.length >= 25) break;
      }
    } else if (o.type == 'boolean') {
      // `true` / `false`: every server version reads them.
      for (final (value, label) in [('true', l10n.commonYes), ('false', l10n.commonNo)]) {
        if (foldCommand(label).startsWith(p) || value.startsWith(p)) picks.add(MenuPick(label, value));
      }
    }
    return CommandMenuModel.params(cmd, idx, partial, picks);
  }
}

String typeLabel(String t) => switch (t) {
      'integer' => l10n.cmdTypeInteger,
      'number' => l10n.cmdTypeNumber,
      'boolean' => l10n.cmdTypeBoolean,
      'user' => l10n.cmdTypeUser,
      'channel' => l10n.cmdTypeChannel,
      'role' => l10n.cmdTypeRole,
      'duration' => l10n.cmdTypeDuration,
      _ => l10n.cmdTypeText,
    };

/// The menu itself; [selected] is the highlighted row, [onPick] inserts a row.
class CommandMenuView extends StatelessWidget {
  const CommandMenuView({super.key, required this.model, required this.selected, required this.onPick, this.controller});
  final CommandMenuModel model;
  final int selected;
  final void Function(int index) onPick;
  final ScrollController? controller;

  static const rowHeight = 50.0;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: MagnupColors.panel,
      elevation: 8,
      shadowColor: Colors.black.withValues(alpha: 0.4),
      borderRadius: BorderRadius.circular(12),
      clipBehavior: Clip.antiAlias,
      child: Container(
        decoration: BoxDecoration(border: Border.all(color: MagnupColors.border), borderRadius: BorderRadius.circular(12)),
        child: model.command == null ? _names(context) : _params(context),
      ),
    );
  }

  Widget _header(String text, {Widget? trailing}) => Padding(
        padding: const EdgeInsetsDirectional.fromSTEB(14, 10, 12, 6),
        child: Row(children: [
          Expanded(child: Text(text.toUpperCase(), style: TextStyle(fontSize: 11, fontWeight: FontWeight.w800, letterSpacing: 0.6, color: MagnupColors.muted))),
          if (trailing != null) trailing,
        ]),
      );

  Widget _keys() {
    final s = TextStyle(fontSize: 11, color: MagnupColors.muted);
    Widget k(String t) => Container(
          margin: const EdgeInsetsDirectional.only(start: 4),
          padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
          decoration: BoxDecoration(border: Border.all(color: MagnupColors.border), borderRadius: BorderRadius.circular(4)),
          child: Text(t, style: s),
        );
    return Row(mainAxisSize: MainAxisSize.min, children: [k('↑↓'), Text(' ${l10n.cmdKeySelect}', style: s), k('Tab'), Text(' ${l10n.cmdKeyComplete}', style: s)]);
  }

  Widget _names(BuildContext context) {
    final list = model.commands;
    final wide = MediaQuery.sizeOf(context).width >= 600;
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _header(l10n.cmdMenuTitle, trailing: wide ? _keys() : null),
      ConstrainedBox(
        constraints: BoxConstraints(maxHeight: rowHeight * (wide ? 6.5 : 4.5)),
        child: ListView.builder(
          controller: controller,
          shrinkWrap: true,
          padding: const EdgeInsets.only(bottom: 6),
          itemExtent: rowHeight,
          itemCount: list.length,
          itemBuilder: (ctx, i) => _commandRow(list[i], i == selected, () => onPick(i), wide),
        ),
      ),
    ]);
  }

  Widget _commandRow(CommandInfo c, bool on, VoidCallback tap, bool wide) {
    final icon = c.isBot
        ? Icons.smart_toy_outlined
        : c.kind == 'client'
            ? Icons.devices_outlined
            : c.isModeration
                ? Icons.shield_outlined
                : Icons.bolt_rounded;
    final args = c.usage.startsWith('/${c.name}') ? c.usage.substring(c.name.length + 1).trim() : '';
    return InkWell(
      onTap: tap,
      child: Container(
        margin: const EdgeInsets.symmetric(horizontal: 6),
        padding: const EdgeInsets.symmetric(horizontal: 10),
        decoration: BoxDecoration(color: on ? MagnupColors.accent.withValues(alpha: 0.14) : null, borderRadius: BorderRadius.circular(8)),
        child: Row(children: [
          Container(
            width: 30,
            height: 30,
            decoration: BoxDecoration(color: (c.isBot ? MagnupColors.link : MagnupColors.accent).withValues(alpha: 0.14), borderRadius: BorderRadius.circular(8)),
            child: Icon(icon, size: 17, color: c.isBot ? MagnupColors.link : MagnupColors.accent),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisAlignment: MainAxisAlignment.center, children: [
              Text.rich(
                TextSpan(children: [
                  TextSpan(text: '/${c.display}', style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
                  if (args.isNotEmpty) TextSpan(text: '  $args', style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                ]),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontSize: 14.5),
              ),
              Text(c.description, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
            ]),
          ),
          if (c.isBot)
            Container(
              margin: const EdgeInsetsDirectional.only(start: 8),
              padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
              decoration: BoxDecoration(color: MagnupColors.link.withValues(alpha: 0.16), borderRadius: BorderRadius.circular(5)),
              child: Text(wide ? 'BOT · ${c.botDisplay ?? c.bot}${c.online ? '' : ' · ${l10n.cmdBotOffline}'}' : 'BOT', style: TextStyle(fontSize: 10.5, fontWeight: FontWeight.w800, color: MagnupColors.link)),
            ),
        ]),
      ),
    );
  }

  Widget _params(BuildContext context) {
    final c = model.command!;
    final o = c.options[model.param];
    const chip = TextStyle(fontSize: 13.5, fontWeight: FontWeight.w600);
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(14, 12, 14, 4),
        child: Wrap(crossAxisAlignment: WrapCrossAlignment.center, spacing: 6, runSpacing: 6, children: [
          Text('/${c.name}', style: chip.copyWith(fontWeight: FontWeight.w800)),
          for (var i = 0; i < c.options.length; i++)
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
              decoration: BoxDecoration(
                color: i == model.param ? MagnupColors.accent.withValues(alpha: 0.18) : MagnupColors.panel2,
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: i == model.param ? MagnupColors.accent.withValues(alpha: 0.6) : MagnupColors.border),
              ),
              child: Text(
                c.options[i].required ? c.options[i].name : '${c.options[i].name}?',
                style: chip.copyWith(color: i == model.param ? MagnupColors.accent : MagnupColors.muted),
              ),
            ),
        ]),
      ),
      Padding(
        padding: const EdgeInsets.fromLTRB(14, 4, 14, 10),
        child: Text.rich(
          TextSpan(children: [
            TextSpan(text: o.name, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.text)),
            TextSpan(text: '  ${[if (typeLabel(o.type) != o.name) typeLabel(o.type), if (!o.required) l10n.cmdOptional].join(', ')}', style: TextStyle(color: MagnupColors.muted)),
            if (o.description.isNotEmpty) TextSpan(text: ' — ${o.description}', style: TextStyle(color: MagnupColors.text.withValues(alpha: 0.85))),
            if (o.hint.isNotEmpty) TextSpan(text: '   ${l10n.cmdHintExample(o.hint)}', style: TextStyle(color: MagnupColors.muted, fontStyle: FontStyle.italic)),
          ]),
          style: const TextStyle(fontSize: 13.5),
        ),
      ),
      if (model.picks.isNotEmpty) ...[
        Divider(height: 1, color: MagnupColors.border),
        ConstrainedBox(
          constraints: const BoxConstraints(maxHeight: 44.0 * 5.5),
          child: ListView.builder(
            controller: controller,
            shrinkWrap: true,
            padding: const EdgeInsets.symmetric(vertical: 4),
            itemExtent: 44,
            itemCount: model.picks.length,
            itemBuilder: (ctx, i) {
              final p = model.picks[i];
              return InkWell(
                onTap: () => onPick(i),
                child: Container(
                  margin: const EdgeInsets.symmetric(horizontal: 6),
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  decoration: BoxDecoration(color: i == selected ? MagnupColors.accent.withValues(alpha: 0.14) : null, borderRadius: BorderRadius.circular(8)),
                  child: Row(children: [
                    Icon(p.icon ?? Icons.check_circle_outline_rounded, size: 17, color: MagnupColors.muted),
                    const SizedBox(width: 10),
                    Expanded(child: Text(p.label, style: const TextStyle(fontSize: 14.5))),
                    if (p.sub.isNotEmpty) Text(p.sub, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
                  ]),
                ),
              );
            },
          ),
        ),
      ],
    ]);
  }
}
