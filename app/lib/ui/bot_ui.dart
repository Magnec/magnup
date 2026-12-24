// What bots put in messages (karar 0047): cards (`extra.embeds`), buttons and select
// menus (`extra.components`). Laid out like Discord's, in the app's own colours.

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../core/links.dart';
import '../core/models.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

List<Map<String, dynamic>> embedsOf(ChatLine line) => [for (final e in (line.extra?['embeds'] as List<dynamic>? ?? [])) if (e is Map<String, dynamic>) e];

/// The text the server gives a card-only message (the first card's title); the app does
/// not show it again above the card.
String embedSummary(List<Map<String, dynamic>> embeds) {
  if (embeds.isEmpty) return '';
  final e = embeds.first;
  String? pick(String k) => (e[k] is String && (e[k] as String).trim().isNotEmpty) ? (e[k] as String).trim() : null;
  var s = pick('title') ?? pick('description') ?? ((e['author'] as Map?)?['name'] as String?) ?? '📎';
  s = s.split('\n').first.trim();
  return s.runes.length > 200 ? '${String.fromCharCodes(s.runes.take(199))}…' : s;
}

Color? _hex(Object? v) {
  if (v is! String || !RegExp(r'^#[0-9A-Fa-f]{6}$').hasMatch(v)) return null;
  return Color(0xFF000000 | int.parse(v.substring(1), radix: 16));
}

void _open(String url) => openWebUrl(url);

final _mdToken = RegExp(r'\\([*_~`\\|\[\]])|\[([^\]\n]+)\]\((https?://[^)\s]+)\)|\*\*(.+?)\*\*|__(.+?)__|~~(.+?)~~|`([^`\n]+)`|\*([^*\n]+)\*|_([^_\n]+)_|(https?://[^\s<>"]+)');

/// The markdown of card texts: **bold**, *italic*, __underline__, ~~strike~~, `code`,
/// [links](https://…) and bare addresses.
TextSpan embedMarkdown(String text, TextStyle style) {
  final out = <InlineSpan>[];
  var last = 0;
  for (final m in _mdToken.allMatches(text)) {
    if (m.start > last) out.add(TextSpan(text: text.substring(last, m.start)));
    final link = TextStyle(color: MagnupColors.link);
    if (m.group(1) != null) {
      out.add(TextSpan(text: m.group(1)));
    } else if (m.group(2) != null) {
      final url = m.group(3)!;
      out.add(TextSpan(text: m.group(2), style: link, recognizer: TapGestureRecognizer()..onTap = () => _open(url), mouseCursor: SystemMouseCursors.click));
    } else if (m.group(4) != null) {
      out.add(embedMarkdown(m.group(4)!, const TextStyle(fontWeight: FontWeight.w700)));
    } else if (m.group(5) != null) {
      out.add(embedMarkdown(m.group(5)!, const TextStyle(decoration: TextDecoration.underline)));
    } else if (m.group(6) != null) {
      out.add(TextSpan(text: m.group(6), style: const TextStyle(decoration: TextDecoration.lineThrough)));
    } else if (m.group(7) != null) {
      out.add(TextSpan(text: m.group(7), style: TextStyle(fontFamily: 'monospace', backgroundColor: MagnupColors.bg.withValues(alpha: 0.6), fontSize: (style.fontSize ?? 14) - 1)));
    } else if (m.group(8) != null || m.group(9) != null) {
      out.add(TextSpan(text: m.group(8) ?? m.group(9), style: const TextStyle(fontStyle: FontStyle.italic)));
    } else {
      final url = m.group(10)!;
      out.add(TextSpan(text: url, style: link, recognizer: TapGestureRecognizer()..onTap = () => _open(url), mouseCursor: SystemMouseCursors.click));
    }
    last = m.end;
  }
  if (last < text.length) out.add(TextSpan(text: text.substring(last)));
  return TextSpan(style: style, children: out);
}

String _when(int ms) {
  final t = DateTime.fromMillisecondsSinceEpoch(ms);
  final now = DateTime.now();
  final hm = '${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}';
  if (t.year == now.year && t.month == now.month && t.day == now.day) return l10n.dateTodayAt(hm);
  final months = [for (var i = 1; i <= 12; i++) l10n.monthName('$i')];
  return '${t.day} ${months[t.month - 1]}${t.year == now.year ? '' : ' ${t.year}'} $hm';
}

Widget _netImage(String url, {double? w, double? h, BoxFit fit = BoxFit.cover}) => Image.network(
      url,
      width: w,
      height: h,
      fit: fit,
      errorBuilder: (c, e, st) => SizedBox(width: w, height: h ?? 0),
    );

/// One card.
class EmbedCard extends StatelessWidget {
  const EmbedCard({super.key, required this.embed});
  final Map<String, dynamic> embed;

  @override
  Widget build(BuildContext context) {
    final e = embed;
    final color = _hex(e['color']) ?? MagnupColors.border;
    final author = e['author'] as Map<String, dynamic>?;
    final footer = e['footer'] as Map<String, dynamic>?;
    final fields = [for (final f in (e['fields'] as List<dynamic>? ?? [])) f as Map<String, dynamic>];
    final title = e['title'] as String?;
    final url = e['url'] as String?;
    final desc = e['description'] as String?;
    final thumb = e['thumbnail'] as String?;
    final image = e['image'] as String?;
    final ts = (e['ts'] as num?)?.toInt();
    final base = TextStyle(fontSize: 14, height: 1.4, color: MagnupColors.text);
    final narrow = MediaQuery.sizeOf(context).width < 600;

    // Fields: inline ones side by side, three to a row (two on phones).
    final fieldRows = <Widget>[];
    var run = <Map<String, dynamic>>[];
    void flush() {
      if (run.isEmpty) return;
      final per = narrow ? 2 : 3;
      for (var i = 0; i < run.length; i += per) {
        final part = run.sublist(i, (i + per).clamp(0, run.length));
        fieldRows.add(Padding(
          padding: const EdgeInsets.only(top: 8),
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            for (final f in part) Expanded(child: _field(f, base)),
            for (var k = part.length; k < per; k++) const Expanded(child: SizedBox()),
          ]),
        ));
      }
      run = [];
    }

    for (final f in fields) {
      if (f['inline'] == true) {
        run.add(f);
      } else {
        flush();
        fieldRows.add(Padding(padding: const EdgeInsets.only(top: 8), child: _field(f, base)));
      }
    }
    flush();

    final body = Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      if (author != null)
        Padding(
          padding: const EdgeInsets.only(bottom: 6),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            if (author['icon'] is String) ...[
              ClipOval(child: _netImage(author['icon'] as String, w: 22, h: 22)),
              const SizedBox(width: 8),
            ],
            Flexible(
              child: InkWell(
                onTap: author['url'] is String ? () => _open(author['url'] as String) : null,
                child: Text(author['name'] as String? ?? '', style: TextStyle(fontSize: 13, fontWeight: FontWeight.w700, color: MagnupColors.text)),
              ),
            ),
          ]),
        ),
      if (title != null)
        Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: MouseRegion(
            cursor: url != null ? SystemMouseCursors.click : MouseCursor.defer,
            child: GestureDetector(
              onTap: url != null ? () => _open(url) : null,
              child: Text(title, style: TextStyle(fontSize: 15.5, fontWeight: FontWeight.w700, color: url != null ? MagnupColors.link : MagnupColors.text)),
            ),
          ),
        ),
      if (desc != null) SelectableText.rich(embedMarkdown(desc, base)),
      ...fieldRows,
    ]);

    return Container(
      margin: const EdgeInsets.only(top: 6),
      constraints: const BoxConstraints(maxWidth: 520),
      decoration: BoxDecoration(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(8),
        border: Border(left: BorderSide(color: color, width: 4)),
      ),
      padding: const EdgeInsets.fromLTRB(14, 12, 14, 12),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
        Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Expanded(child: body),
          if (thumb != null) ...[
            const SizedBox(width: 12),
            ClipRRect(borderRadius: BorderRadius.circular(6), child: _netImage(thumb, w: 80, h: 80)),
          ],
        ]),
        if (image != null)
          Padding(
            padding: const EdgeInsets.only(top: 10),
            child: ClipRRect(
              borderRadius: BorderRadius.circular(6),
              child: ConstrainedBox(constraints: const BoxConstraints(maxHeight: 300), child: _netImage(image, fit: BoxFit.contain)),
            ),
          ),
        if (footer != null || ts != null)
          Padding(
            padding: const EdgeInsets.only(top: 10),
            child: Row(children: [
              if (footer?['icon'] is String) ...[
                ClipOval(child: _netImage(footer!['icon'] as String, w: 18, h: 18)),
                const SizedBox(width: 7),
              ],
              Flexible(
                child: Text(
                  [if (footer?['text'] is String) footer!['text'] as String, if (ts != null) _when(ts)].join('  •  '),
                  style: TextStyle(fontSize: 12, color: MagnupColors.muted),
                ),
              ),
            ]),
          ),
      ]),
    );
  }

  Widget _field(Map<String, dynamic> f, TextStyle base) => Padding(
        padding: const EdgeInsetsDirectional.only(end: 10),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          if ((f['name'] as String? ?? '').isNotEmpty)
            Text(f['name'] as String, style: TextStyle(fontSize: 13, fontWeight: FontWeight.w700, color: MagnupColors.text)),
          if ((f['value'] as String? ?? '').isNotEmpty) Text.rich(embedMarkdown(f['value'] as String, base.copyWith(fontSize: 13.5))),
        ]),
      );
}

/// Buttons and select menus under a bot's message. `onClick` returns an error to show.
class ComponentRows extends StatefulWidget {
  const ComponentRows({super.key, required this.rows, required this.onClick});
  final List<dynamic> rows;
  final Future<String?> Function(String id, List<String>? values)? onClick;

  @override
  State<ComponentRows> createState() => _ComponentRowsState();
}

class _ComponentRowsState extends State<ComponentRows> {
  String? _busy;

  Future<void> _press(String id, [List<String>? values]) async {
    final click = widget.onClick;
    if (click == null || _busy != null) return;
    setState(() => _busy = id);
    final err = await click(id, values);
    // The bot answers within moments; keep the spinner a little so the change is seen.
    await Future<void>.delayed(const Duration(milliseconds: 500));
    if (!mounted) return;
    setState(() => _busy = null);
    if (err != null) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
  }

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(top: 8),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
        for (final r in widget.rows)
          if (r is Map && r['items'] is List)
            Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: Wrap(spacing: 8, runSpacing: 6, children: [
                for (final c in (r['items'] as List<dynamic>))
                  if (c is Map<String, dynamic>) c['type'] == 'select' ? _select(c) : _button(c),
              ]),
            ),
      ]),
    );
  }

  Widget _button(Map<String, dynamic> c) {
    final style = c['style'] as String? ?? 'secondary';
    final disabled = c['disabled'] == true || (style != 'link' && widget.onClick == null);
    final (bg, fg) = switch (style) {
      'primary' => (MagnupColors.accent, MagnupColors.onAccent),
      'success' => (const Color(0xFF248A4F), Colors.white),
      'danger' => (MagnupColors.danger, Colors.white),
      _ => (MagnupColors.text.withValues(alpha: 0.10), MagnupColors.text),
    };
    final id = c['id'] as String? ?? '';
    final busy = _busy == id && id.isNotEmpty;
    final label = c['label'] as String?;
    final emoji = c['emoji'] as String?;
    return Opacity(
      opacity: disabled ? 0.45 : 1,
      child: Material(
        color: bg,
        borderRadius: BorderRadius.circular(6),
        child: InkWell(
          borderRadius: BorderRadius.circular(6),
          onTap: disabled || busy ? null : () => style == 'link' ? _open(c['url'] as String) : _press(id),
          child: ConstrainedBox(
            // Touch screens get a full 44 px target.
            constraints: BoxConstraints(minHeight: MediaQuery.sizeOf(context).width < 640 ? 44 : 34, minWidth: 60),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 7),
              child: Row(mainAxisSize: MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.center, children: [
                if (busy)
                  SizedBox(width: 15, height: 15, child: CircularProgressIndicator(strokeWidth: 2, color: fg))
                else if (emoji != null)
                  Text(emoji, style: const TextStyle(fontSize: 15)),
                if ((busy || emoji != null) && label != null) const SizedBox(width: 7),
                if (label != null) Text(label, style: TextStyle(fontSize: 14, fontWeight: FontWeight.w600, color: fg)),
                if (style == 'link') ...[const SizedBox(width: 6), Icon(Icons.open_in_new_rounded, size: 14, color: fg)],
              ]),
            ),
          ),
        ),
      ),
    );
  }

  Widget _select(Map<String, dynamic> c) {
    final options = [for (final o in (c['options'] as List<dynamic>? ?? [])) o as Map<String, dynamic>];
    final id = c['id'] as String? ?? '';
    final max = (c['max'] as num?)?.toInt() ?? 1;
    final disabled = c['disabled'] == true || widget.onClick == null;
    final busy = _busy == id;
    return ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 420, minWidth: 260),
      child: Opacity(
        opacity: disabled ? 0.45 : 1,
        child: Builder(builder: (ctx) {
          return InkWell(
            borderRadius: BorderRadius.circular(6),
            onTap: disabled || busy
                ? null
                : () async {
                    final picked = await _pick(ctx, c, options, max);
                    if (picked != null) _press(id, picked);
                  },
            child: Container(
              height: 40,
              padding: const EdgeInsets.symmetric(horizontal: 12),
              decoration: BoxDecoration(
                color: MagnupColors.bg.withValues(alpha: 0.5),
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: MagnupColors.border),
              ),
              child: Row(children: [
                Expanded(child: Text(c['placeholder'] as String? ?? l10n.botPickOption, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 14, color: MagnupColors.muted))),
                if (busy) const SizedBox(width: 15, height: 15, child: CircularProgressIndicator(strokeWidth: 2)) else Icon(Icons.expand_more_rounded, color: MagnupColors.muted),
              ]),
            ),
          );
        }),
      ),
    );
  }

  Future<List<String>?> _pick(BuildContext ctx, Map<String, dynamic> c, List<Map<String, dynamic>> options, int max) async {
    final min = (c['min'] as num?)?.toInt() ?? 1;
    if (max <= 1) {
      final box = ctx.findRenderObject() as RenderBox;
      final at = box.localToGlobal(Offset(0, box.size.height + 4));
      final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
      final v = await showMenu<String>(
        context: context,
        color: MagnupColors.panel2,
        constraints: BoxConstraints(minWidth: box.size.width, maxWidth: box.size.width),
        position: RelativeRect.fromRect(Rect.fromLTWH(at.dx, at.dy, box.size.width, 1), Offset.zero & overlay.size),
        items: [
          for (final o in options)
            PopupMenuItem(
              value: o['value'] as String,
              child: Row(children: [
                if (o['emoji'] is String) ...[Text(o['emoji'] as String, style: const TextStyle(fontSize: 17)), const SizedBox(width: 10)],
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                    Text(o['label'] as String? ?? ''),
                    if (o['description'] is String) Text(o['description'] as String, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
                  ]),
                ),
              ]),
            ),
        ],
      );
      return v == null ? null : [v];
    }
    final chosen = <String>{for (final o in options) if (o['default'] == true) o['value'] as String};
    return showDialog<List<String>>(
      context: context,
      builder: (dctx) => StatefulBuilder(
        builder: (dctx, set) => AlertDialog(
          title: Text(c['placeholder'] as String? ?? l10n.botPick),
          scrollable: true,
          content: SizedBox(
            width: 360,
            child: ListView(shrinkWrap: true, children: [
              for (final o in options)
                CheckboxListTile(
                  value: chosen.contains(o['value']),
                  title: Text('${o['emoji'] is String ? '${o['emoji']}  ' : ''}${o['label']}'),
                  subtitle: o['description'] is String ? Text(o['description'] as String) : null,
                  onChanged: (on) => set(() {
                    if (on == true && chosen.length < max) {
                      chosen.add(o['value'] as String);
                    } else {
                      chosen.remove(o['value']);
                    }
                  }),
                ),
            ]),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(dctx), child: Text(l10n.commonCancel)),
            FilledButton(onPressed: chosen.length < min ? null : () => Navigator.pop(dctx, chosen.toList()), child: Text(l10n.botPickCount(chosen.length, max))),
          ],
        ),
      ),
    );
  }
}
