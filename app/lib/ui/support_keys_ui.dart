// The keyboard on the Support page (5.0, karar 0062): single letters while nothing is being
// typed. A part of support_ui.dart.

part of 'support_ui.dart';

class _Keys extends StatefulWidget {
  const _Keys({required this.session, required this.child});
  final AccountSession session;
  final Widget child;

  @override
  State<_Keys> createState() => _KeysState();
}

/// Tells its listeners every time, also for the same word again.
class _Signal extends ChangeNotifier {
  String? value;
  void send([String? v]) {
    value = v;
    notifyListeners();
    value = null;
  }
}

class _KeysState extends State<_Keys> {
  /// "reply" or "note": the open conversation's box is wanted.
  static final compose = _Signal();

  /// The search box is wanted.
  static final search = _Signal();

  final _node = FocusNode(debugLabel: 'support');

  @override
  void dispose() {
    _node.dispose();
    super.dispose();
  }

  KeyEventResult _key(FocusNode node, KeyEvent e) {
    if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
    final hw = HardwareKeyboard.instance;
    if (hw.isControlPressed || hw.isAltPressed || hw.isMetaPressed) return KeyEventResult.ignored;
    final typing = FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<EditableText>() != null;
    final k = e.logicalKey;
    if (typing) {
      // Out of the box, back to the letters.
      if (k != LogicalKeyboardKey.escape) return KeyEventResult.ignored;
      _node.requestFocus();
      return KeyEventResult.handled;
    }
    final app = AppScope.read(context);
    final s = widget.session, sp = s.support;
    final at = sp.convs.indexWhere((c) => c.id == sp.openConv);
    final c = at < 0 ? null : sp.convs[at];
    final can = sp.ws?.canWrite ?? false;
    void go(int i) {
      if (sp.convs.isEmpty) return;
      app.supportOpen(s, sp.convs[i.clamp(0, sp.convs.length - 1)].id);
    }

    Future<void> act(String m, Map<String, dynamic> p) async {
      final err = await app.supportAct(s, m, {'conversation': c!.id, ...p});
      if (mounted) _toast(context, err);
    }

    final f = switch (e.character?.toLowerCase()) {
      'j' => () => go(at + 1),
      'k' => () => go(at < 0 ? 0 : at - 1),
      'r' when c != null && can => () => compose.send('reply'),
      'n' when c != null && can => () => compose.send('note'),
      'e' when c != null && can => () => act('support.conv.status', {'status': c.status == 'resolved' ? 'open' : 'resolved'}),
      'a' when c != null && can => () => _pickAssignee(context, s, c),
      'm' when c != null && can => () => act('support.conv.assign', {'user': s.nick}),
      'l' when c != null && can => () => _editLabels(context, s, c),
      '/' => () => search.send(),
      '?' => () => showDialog<void>(context: context, builder: (_) => const _KeysDialog()),
      _ => null,
    };
    if (f == null) {
      if (k == LogicalKeyboardKey.escape && (sp.openConv != null || sp.chosen != null)) {
        sp.chosen != null ? app.supportChoose(s, null) : app.supportOpen(s, null);
        return KeyEventResult.handled;
      }
      return KeyEventResult.ignored;
    }
    f();
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) => Focus(focusNode: _node, autofocus: true, skipTraversal: true, onKeyEvent: _key, child: widget.child);
}

class _KeysDialog extends StatelessWidget {
  const _KeysDialog();

  @override
  Widget build(BuildContext context) {
    Widget row(String key, String what) => Padding(
          padding: const EdgeInsets.symmetric(vertical: 5),
          child: Row(children: [
            Container(
              constraints: const BoxConstraints(minWidth: 40),
              padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 4),
              decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(7), border: Border.all(color: MagnupColors.border)),
              child: Text(key, textAlign: TextAlign.center, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 13)),
            ),
            const SizedBox(width: 14),
            Expanded(child: Text(what)),
          ]),
        );
    return AlertDialog(
      title: Text(l10n.supportShortcuts),
      scrollable: true,
      content: SizedBox(
        width: 380,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          row('J / K', l10n.supportKeyMove),
          row('R', l10n.supportKeyReply),
          row('N', l10n.supportKeyNote),
          row('E', l10n.supportKeyResolve),
          row('M', l10n.supportKeyTake),
          row('A', l10n.supportKeyAssign),
          row('L', l10n.supportLabels),
          row('/', l10n.supportSearch),
          row('Ctrl + Enter', l10n.supportSend),
          row('Esc', l10n.supportKeyEsc),
          row('?', l10n.supportShortcuts),
        ]),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(l10n.commonClose))],
    );
  }
}
