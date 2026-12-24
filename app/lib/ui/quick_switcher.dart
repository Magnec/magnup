// Ctrl+K: jump to any channel, private chat or server window (karar 0030).

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/app_state.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

Future<void> showQuickSwitcher(BuildContext context) {
  return showDialog<void>(
    context: context,
    barrierColor: Colors.black.withValues(alpha: 0.45),
    builder: (_) => const _QuickSwitcher(),
  );
}

class _Item {
  const _Item(this.accountId, this.buffer, this.network, this.unread, this.highlighted, this.muted);
  final String accountId, buffer, network;
  final int unread;
  final bool highlighted, muted;
  bool get isChannel => buffer.startsWith('#') || buffer.startsWith('&');
  bool get isServer => buffer.isEmpty;
}

class _QuickSwitcher extends StatefulWidget {
  const _QuickSwitcher();

  @override
  State<_QuickSwitcher> createState() => _QuickSwitcherState();
}

class _QuickSwitcherState extends State<_QuickSwitcher> {
  final _c = TextEditingController();
  int _index = 0;

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  List<_Item> _items(AppState app) {
    final all = <_Item>[];
    for (final s in app.sessions.values) {
      for (final b in s.buffers.values) {
        all.add(_Item(s.info.id, b.name, s.info.name, b.unread, b.highlighted, app.notifyLevel(s.info.id, b) == 'none'));
      }
    }
    final q = _c.text.trim().toLowerCase().replaceFirst(RegExp(r'^#'), '');
    int rank(_Item i) {
      final r = app.recent.indexWhere((x) => x.$1 == i.accountId && x.$2.toLowerCase() == i.buffer.toLowerCase());
      return r < 0 ? 1000 : r;
    }

    if (q.isEmpty) {
      // Unread mentions first, then recently opened, then the rest.
      all.sort((a, b) {
        if (a.highlighted != b.highlighted) return a.highlighted ? -1 : 1;
        return rank(a).compareTo(rank(b));
      });
      return all.take(12).toList();
    }
    final matches = all.where((i) {
      final name = (i.isServer ? l10n.switcherServerSearch(i.network) : i.buffer).toLowerCase().replaceFirst(RegExp(r'^#'), '');
      return name.contains(q) || i.network.toLowerCase().contains(q);
    }).toList();
    matches.sort((a, b) {
      final an = a.buffer.toLowerCase().replaceFirst(RegExp(r'^#'), '');
      final bn = b.buffer.toLowerCase().replaceFirst(RegExp(r'^#'), '');
      final ap = an.startsWith(q), bp = bn.startsWith(q);
      if (ap != bp) return ap ? -1 : 1;
      return rank(a).compareTo(rank(b));
    });
    return matches.take(12).toList();
  }

  void _open(AppState app, _Item i) {
    app.select(i.accountId, i.buffer);
    Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final items = _items(app);
    if (_index >= items.length) _index = items.isEmpty ? 0 : items.length - 1;
    final multi = app.sessions.length > 1;
    // Kept clear of the screen edges and of the keyboard; the list shrinks to fit.
    return Padding(
      padding: MediaQuery.viewInsetsOf(context) + MediaQuery.paddingOf(context) + const EdgeInsets.all(12),
      child: Align(
      alignment: const Alignment(0, -0.45),
      child: Material(
        color: MagnupColors.panel,
        elevation: 24,
        borderRadius: BorderRadius.circular(18),
        clipBehavior: Clip.antiAlias,
        child: Container(
          width: 580,
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(18),
            border: Border.all(color: MagnupColors.border),
          ),
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(18, 18, 18, 6),
              child: Text(l10n.switcherWhere, style: TextStyle(fontSize: 13, color: MagnupColors.muted)),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(14, 4, 14, 10),
              child: Focus(
                onKeyEvent: (_, e) {
                  if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
                  if (e.logicalKey == LogicalKeyboardKey.arrowDown) {
                    setState(() => _index = (_index + 1).clamp(0, items.isEmpty ? 0 : items.length - 1));
                    return KeyEventResult.handled;
                  }
                  if (e.logicalKey == LogicalKeyboardKey.arrowUp) {
                    setState(() => _index = (_index - 1).clamp(0, items.isEmpty ? 0 : items.length - 1));
                    return KeyEventResult.handled;
                  }
                  return KeyEventResult.ignored;
                },
                child: TextField(
                  controller: _c,
                  autofocus: true,
                  style: const TextStyle(fontSize: 17),
                  decoration: InputDecoration(
                    prefixIcon: const Icon(Icons.search),
                    hintText: l10n.switcherHint,
                  ),
                  onChanged: (_) => setState(() => _index = 0),
                  onSubmitted: (_) {
                    if (items.isNotEmpty) _open(app, items[_index]);
                  },
                ),
              ),
            ),
            if (items.isEmpty)
              Padding(
                padding: const EdgeInsets.all(24),
                child: Center(child: Text(l10n.switcherNoMatch, style: TextStyle(color: MagnupColors.muted))),
              ),
            Flexible(
              child: ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 420),
              child: ListView(shrinkWrap: true, padding: const EdgeInsets.fromLTRB(8, 0, 8, 8), children: [
                if (_c.text.trim().isEmpty && items.isNotEmpty)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(10, 4, 10, 6),
                    child: Text(l10n.switcherRecent, style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, color: MagnupColors.muted, letterSpacing: 0.6)),
                  ),
                for (var i = 0; i < items.length; i++) _row(app, items[i], i == _index, multi),
              ]),
            ),
            ),
            // Keyboard hints: only where there is a keyboard to press them.
            if (MediaQuery.sizeOf(context).width >= 600)
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 10),
              decoration: BoxDecoration(color: MagnupColors.panel2, border: Border(top: BorderSide(color: MagnupColors.border))),
              child: Wrap(crossAxisAlignment: WrapCrossAlignment.center, runSpacing: 4, children: [
                const _Key('↑↓'),
                Text(' ${l10n.keySelect}   ', style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
                const _Key('Enter'),
                Text(' ${l10n.keyOpen}   ', style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
                const _Key('Esc'),
                Text(' ${l10n.keyClose}', style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
              ]),
            ),
          ]),
        ),
      ),
      ),
    );
  }

  Widget _row(AppState app, _Item i, bool selected, bool multi) {
    final title = i.isServer ? l10n.switcherServerInfo : i.buffer;
    return Material(
      color: selected ? MagnupColors.accent.withValues(alpha: 0.16) : Colors.transparent,
      borderRadius: BorderRadius.circular(10),
      child: InkWell(
        borderRadius: BorderRadius.circular(10),
        onTap: () => _open(app, i),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
          child: Row(children: [
            SizedBox(
              width: 30,
              child: i.isChannel
                  ? Text('#', textAlign: TextAlign.center, style: TextStyle(fontSize: 20, color: MagnupColors.muted))
                  : (i.isServer
                      ? Icon(Icons.dns_outlined, size: 20, color: MagnupColors.muted)
                      : NickAvatar(nick: i.buffer, size: 26)),
            ),
            const SizedBox(width: 10),
            Expanded(
              child: Text(
                i.isChannel ? title.substring(1) : title,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 15,
                  fontWeight: i.unread > 0 && !i.muted ? FontWeight.w700 : FontWeight.w500,
                  color: i.muted ? MagnupColors.muted : MagnupColors.text,
                ),
              ),
            ),
            if (i.muted) Icon(Icons.notifications_off_outlined, size: 16, color: MagnupColors.muted),
            if (i.unread > 0)
              Container(
                margin: const EdgeInsetsDirectional.only(start: 8),
                padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
                decoration: BoxDecoration(
                  color: i.highlighted ? MagnupColors.danger : MagnupColors.border,
                  borderRadius: BorderRadius.circular(10),
                ),
                child: Text('${i.unread}', style: const TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, color: Colors.white)),
              ),
            if (multi) ...[
              const SizedBox(width: 10),
              Text(i.network, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
            ],
            if (selected) ...[
              const SizedBox(width: 8),
              Icon(Icons.keyboard_return, size: 16, color: MagnupColors.muted),
            ],
          ]),
        ),
      ),
    );
  }
}

class _Key extends StatelessWidget {
  const _Key(this.label);
  final String label;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
        decoration: BoxDecoration(
          color: MagnupColors.panel,
          borderRadius: BorderRadius.circular(5),
          border: Border.all(color: MagnupColors.border),
        ),
        child: Text(label, style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, color: MagnupColors.text)),
      );
}
