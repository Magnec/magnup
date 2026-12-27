// Message search on a Magnup server: a panel on the right with results from every
// channel and private chat the account can see, or from the open window only.

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/app_state.dart';

import '../core/guest.dart';
import '../core/models.dart';
import 'irc_text.dart';
import 'messages.dart' show dayLabel, hhmm;
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class SearchPanel extends StatefulWidget {
  const SearchPanel({super.key});

  @override
  State<SearchPanel> createState() => _SearchPanelState();
}

class _SearchPanelState extends State<SearchPanel> {
  final _controller = TextEditingController();
  final _focus = FocusNode();
  Timer? _debounce;
  bool _here = false;
  bool _loading = false;
  bool _failed = false;
  bool _more = false;
  String _shown = '';
  List<SearchHit> _hits = [];
  int _generation = 0;
  int _focusTick = -1;

  @override
  void dispose() {
    _debounce?.cancel();
    _controller.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _changed(String _) {
    _debounce?.cancel();
    _debounce = Timer(const Duration(milliseconds: 280), () => _run());
  }

  Future<void> _run({bool append = false}) async {
    final app = AppScope.of(context);
    final s = app.current;
    final b = app.currentBuffer;
    final q = _controller.text.trim();
    if (s == null) return;
    if (q.isEmpty) {
      setState(() {
        _hits = [];
        _shown = '';
        _more = false;
        _failed = false;
      });
      return;
    }
    final gen = ++_generation;
    setState(() => _loading = true);
    final before = append && _hits.isNotEmpty ? int.tryParse(_hits.last.line.msgid ?? '') : null;
    final r = await app.searchMessages(
      s.info.id,
      q,
      target: _here && b != null && !b.isServer ? b.name : null,
      before: before,
    );
    if (!mounted || gen != _generation) return;
    setState(() {
      _loading = false;
      _failed = r == null;
      final got = r ?? const <SearchHit>[];
      _hits = append ? [..._hits, ...got] : got;
      _more = got.length >= 30;
      _shown = q;
    });
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = app.current;
    final b = app.currentBuffer;
    final canHere = b != null && !b.isServer;
    if (_focusTick != app.searchFocusTick) {
      _focusTick = app.searchFocusTick;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        _focus.requestFocus();
        _controller.selection = TextSelection(baseOffset: 0, extentOffset: _controller.text.length);
      });
    }
    final hereLabel = canHere ? (b.isChannel ? b.name : '@${b.name}') : l10n.searchThisWindow;

    return PanelCard(
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(18, 14, 8, 6),
          child: Row(children: [
            Icon(Icons.search, size: 20, color: MagnupColors.muted),
            const SizedBox(width: 10),
            Expanded(child: Text(l10n.searchTitle, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700))),
            IconButton(
              tooltip: l10n.imageCloseEsc,
              icon: const Icon(Icons.close, size: 19),
              color: MagnupColors.muted,
              onPressed: () => app.toggleSearch(false),
            ),
          ]),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(14, 4, 14, 10),
          child: CallbackShortcuts(
            bindings: {const SingleActivator(LogicalKeyboardKey.escape): () => app.toggleSearch(false)},
            child: TextField(
              controller: _controller,
              focusNode: _focus,
              autofocus: true,
              onChanged: _changed,
              onSubmitted: (_) => _run(),
              decoration: InputDecoration(
                isDense: true,
                hintText: l10n.searchHint,
                prefixIcon: const Icon(Icons.search, size: 19),
                suffixIcon: _controller.text.isEmpty
                    ? null
                    : IconButton(tooltip: l10n.commonClose, 
                        icon: const Icon(Icons.close, size: 17),
                        onPressed: () {
                          _controller.clear();
                          _run();
                          _focus.requestFocus();
                        },
                      ),
              ),
            ),
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(14, 0, 14, 10),
          child: Row(children: [
            _ScopeChip(label: l10n.searchWholeServer, selected: !_here, onTap: () {
              setState(() => _here = false);
              _run();
            }),
            const SizedBox(width: 8),
            if (canHere)
              Flexible(
                child: _ScopeChip(label: hereLabel, selected: _here, onTap: () {
                  setState(() => _here = true);
                  _run();
                }),
              ),
          ]),
        ),
        Divider(height: 1, color: MagnupColors.border),
        if (_loading) LinearProgressIndicator(minHeight: 2, color: MagnupColors.accent, backgroundColor: Colors.transparent),
        Expanded(child: _results(app, s)),
      ]),
    );
  }

  Widget _results(AppState app, AccountSession? s) {
    if (_failed) return _empty(Icons.error_outline, l10n.searchFailed, l10n.searchUnsupported);
    if (_shown.isEmpty) {
      return _empty(Icons.manage_search, l10n.searchIntro,
          l10n.searchIntroHelp);
    }
    if (_hits.isEmpty && !_loading) return _empty(Icons.search_off, l10n.commonNoResults, l10n.searchNoMatch(_shown));
    final words = _shown.split(RegExp(r'\s+')).where((w) => w.isNotEmpty).toList();
    return ListView.builder(
      padding: const EdgeInsets.symmetric(vertical: 6),
      itemCount: _hits.length + 1,
      itemBuilder: (context, i) {
        if (i == _hits.length) {
          if (!_more) {
            return Padding(
              padding: const EdgeInsets.all(16),
              child: Text(l10n.searchResultCount(_hits.length), textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
            );
          }
          return Padding(
            padding: const EdgeInsets.all(12),
            child: OutlinedButton(onPressed: _loading ? null : () => _run(append: true), child: Text(l10n.searchOlder)),
          );
        }
        final h = _hits[i];
        return _HitTile(
          hit: h,
          words: words,
          onTap: () async {
            if (s == null) return;
            final ok = await app.openMessage(s.info.id, h.buffer, h.line.msgid!);
            if (!ok && context.mounted) {
              ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.searchOpenFailed)));
            }
          },
        );
      },
    );
  }

  Widget _empty(IconData icon, String title, String body) {
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(28, 40, 28, 20),
      child: Column(children: [
        Icon(icon, size: 38, color: MagnupColors.muted.withValues(alpha: 0.7)),
        const SizedBox(height: 14),
        Text(title, textAlign: TextAlign.center, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
        const SizedBox(height: 6),
        Text(body, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted, fontSize: 13.5, height: 1.45)),
      ]),
    );
  }
}

class _ScopeChip extends StatelessWidget {
  const _ScopeChip({required this.label, required this.selected, required this.onTap});
  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: selected ? MagnupColors.accent.withValues(alpha: 0.16) : MagnupColors.panel2,
      shape: StadiumBorder(side: BorderSide(color: selected ? MagnupColors.accent.withValues(alpha: 0.55) : MagnupColors.border)),
      child: InkWell(
        customBorder: const StadiumBorder(),
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
          child: Text(label,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 13, fontWeight: FontWeight.w600, color: selected ? MagnupColors.text : MagnupColors.muted)),
        ),
      ),
    );
  }
}

class _HitTile extends StatefulWidget {
  const _HitTile({required this.hit, required this.words, required this.onTap});
  final SearchHit hit;
  final List<String> words;
  final VoidCallback onTap;

  @override
  State<_HitTile> createState() => _HitTileState();
}

class _HitTileState extends State<_HitTile> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final line = widget.hit.line;
    final from = line.from ?? '';
    final where = widget.hit.buffer.startsWith('#') ? widget.hit.buffer : '@${widget.hit.buffer}';
    final text = stripIrc(line.text).replaceAll('\n', ' ');
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: Container(
          margin: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
          padding: const EdgeInsetsDirectional.fromSTEB(10, 10, 12, 10),
          decoration: BoxDecoration(
            color: _hover ? MagnupColors.panel2 : Colors.transparent,
            borderRadius: BorderRadius.circular(10),
          ),
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            NickAvatar(nick: from, size: 34),
            const SizedBox(width: 11),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Row(children: [
                  Flexible(
                    child: Text(shownNameTagged(from),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontWeight: FontWeight.w700, fontSize: 14, color: MagnupColors.nick(from))),
                  ),
                  const SizedBox(width: 8),
                  Flexible(
                    child: Text(where,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 12.5, color: MagnupColors.muted, fontWeight: FontWeight.w600)),
                  ),
                  const Spacer(),
                  Text('${dayLabel(line.time)} ${hhmm(line.time)}', style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
                ]),
                const SizedBox(height: 3),
                Text.rich(
                  TextSpan(children: highlightSpans(text, widget.words)),
                  maxLines: 4,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(fontSize: 14, height: 1.4, color: MagnupColors.text),
                ),
              ]),
            ),
          ]),
        ),
      ),
    );
  }
}

/// Folds a character the way the server's search index does (Turkish letters, case),
/// keeping one output character per input character so positions line up.
String _fold(String ch) {
  const map = {
    'ı': 'i', 'İ': 'i', 'I': 'i', 'ş': 's', 'Ş': 's', 'ç': 'c', 'Ç': 'c', 'ğ': 'g', 'Ğ': 'g',
    'ö': 'o', 'Ö': 'o', 'ü': 'u', 'Ü': 'u', 'â': 'a', 'Â': 'a', 'î': 'i', 'Î': 'i', 'û': 'u', 'Û': 'u',
  };
  final m = map[ch];
  if (m != null) return m;
  final l = ch.toLowerCase();
  return l.length == 1 ? l : ch;
}

/// Splits `text` into spans with the words that start with one of `words` highlighted.
List<TextSpan> highlightSpans(String text, List<String> words) {
  final chars = text.split('');
  final folded = chars.map(_fold).join();
  final needles = [for (final w in words) w.split('').map(_fold).join().replaceAll(RegExp(r'[^\p{L}\p{N}]', unicode: true), '')]
      .where((w) => w.isNotEmpty)
      .toList();
  final marks = List<bool>.filled(chars.length, false);
  for (final n in needles) {
    var from = 0;
    while (true) {
      final i = folded.indexOf(n, from);
      if (i < 0) break;
      final atWordStart = i == 0 || !RegExp(r'[\p{L}\p{N}]', unicode: true).hasMatch(folded[i - 1]);
      if (atWordStart) {
        for (var k = i; k < i + n.length && k < marks.length; k++) {
          marks[k] = true;
        }
      }
      from = i + 1;
    }
  }
  final spans = <TextSpan>[];
  final buf = StringBuffer();
  var cur = false;
  void flush() {
    if (buf.isEmpty) return;
    spans.add(TextSpan(
      text: buf.toString(),
      style: cur
          ? TextStyle(
              color: MagnupColors.text,
              fontWeight: FontWeight.w700,
              backgroundColor: MagnupColors.accent.withValues(alpha: 0.28),
            )
          : null,
    ));
    buf.clear();
  }

  for (var i = 0; i < chars.length; i++) {
    if (marks[i] != cur) {
      flush();
      cur = marks[i];
    }
    buf.write(chars[i]);
  }
  flush();
  return spans;
}
