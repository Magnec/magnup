// "Sunucu keşfet" (karar 0048 §D): public Magnup servers from the central directory —
// search, categories, languages, online/member counts, logo and banner, "Katıl".

import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:intl/intl.dart' show NumberFormat;

import '../core/app_state.dart';
import '../core/community_prefs.dart';
import '../core/models.dart';
import '../core/plat/plat.dart' as plat;
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

Future<void> showDiscoverPage(BuildContext context) {
  final phone = MediaQuery.sizeOf(context).width < 700;
  return showDialog<void>(
    context: context,
    builder: (ctx) => phone
        ? const Dialog.fullscreen(child: DiscoverPage())
        : Dialog(
            insetPadding: const EdgeInsets.all(32),
            clipBehavior: Clip.antiAlias,
            child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 1180, maxHeight: 860), child: const DiscoverPage()),
          ),
  );
}

/// 1240 → "1.240" (Turkish), "1,240" (English).
String _num(int n) => NumberFormat.decimalPattern(L10n.tag).format(n);

Color? _hex(String? c) {
  if (c == null || c.length != 7 || !c.startsWith('#')) return null;
  final v = int.tryParse(c.substring(1), radix: 16);
  return v == null ? null : Color(0xFF000000 | v);
}

class DiscoverPage extends StatefulWidget {
  const DiscoverPage({super.key});

  @override
  State<DiscoverPage> createState() => _DiscoverPageState();
}

class _DiscoverPageState extends State<DiscoverPage> {
  final _q = TextEditingController();
  Timer? _debounce;
  String _category = '';
  String _lang = '';
  String _sort = 'popular';
  bool _loading = true;
  String? _error;
  List<Map<String, dynamic>> _servers = [];
  List<Map<String, dynamic>> _categories = [];
  List<Map<String, dynamic>> _languages = [];
  int _total = 0;
  int _req = 0;

  CommunityPrefs get _prefs => CommunityPrefs.instance;

  @override
  void initState() {
    super.initState();
    _prefs.load().then((_) => _load());
  }

  @override
  void dispose() {
    _debounce?.cancel();
    _q.dispose();
    super.dispose();
  }

  String get _dir => _prefs.directoryUrl.trim().replaceAll(RegExp(r'/+$'), '');

  Future<void> _load() async {
    final n = ++_req;
    setState(() {
      _loading = true;
      _error = null;
    });
    final uri = Uri.parse('$_dir/api/directory').replace(queryParameters: {
      if (_q.text.trim().isNotEmpty) 'q': _q.text.trim(),
      if (_category.isNotEmpty) 'category': _category,
      if (_lang.isNotEmpty) 'lang': _lang,
      'sort': _sort,
      'per': '60',
    });
    final text = await plat.httpGetText(uri);
    if (!mounted || n != _req) return;
    try {
      if (text == null) throw 'yok';
      final j = jsonDecode(text) as Map<String, dynamic>;
      setState(() {
        _servers = (j['servers'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
        _categories = (j['categories'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
        _languages = (j['languages'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
        _total = (j['total'] as num?)?.toInt() ?? _servers.length;
        _loading = false;
      });
    } catch (_) {
      setState(() {
        _loading = false;
        _error = l10n.discUnreachable;
      });
    }
  }

  String _urlOf(Map<String, dynamic> s) => '${_dir.startsWith('http://') ? 'http' : 'https'}://${s['host']}';

  bool _added(Map<String, dynamic> s) {
    final url = MagnupSettings.normalize(_urlOf(s));
    return AppScope.of(context).sessions.values.any((x) => x.isMagnup && x.info.magnup!.server == url);
  }

  Future<void> _join(Map<String, dynamic> s) async {
    final app = AppScope.of(context);
    final nav = Navigator.of(context);
    final messenger = ScaffoldMessenger.of(context);
    final err = await app.addMagnupAccount(_urlOf(s));
    if (err != null) {
      messenger.showSnackBar(SnackBar(content: Text(err)));
      return;
    }
    nav.popUntil((r) => r.isFirst);
    messenger.showSnackBar(SnackBar(
      content: Text(s['registration'] == 'invite'
          ? l10n.discAddedInvite(s['name'])
          : l10n.discAdded(s['name'])),
    ));
  }

  Future<void> _changeDirectory() async {
    final c = TextEditingController(text: _prefs.directoryUrl);
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(l10n.discDirAddr),
        scrollable: true,
        content: SizedBox(
          width: 420,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            TextField(controller: c, decoration: InputDecoration(labelText: l10n.whoisAddress, hintText: CommunityPrefs.defaultDirectory)),
            const SizedBox(height: 10),
            Text(l10n.discDirHelp,
                style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
          ]),
        ),
        actions: [
          TextButton(onPressed: () => c.text = CommunityPrefs.defaultDirectory, child: Text(l10n.discDefault)),
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonSave)),
        ],
      ),
    );
    if (ok == true) {
      final v = c.text.trim();
      _prefs.directoryUrl = v.startsWith('http://') || v.startsWith('https://') ? v : CommunityPrefs.defaultDirectory;
      _prefs.save();
      _load();
    }
    c.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final phone = MediaQuery.sizeOf(context).width < 700;
    return Material(
      color: MagnupColors.panel,
      child: SafeArea(
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: EdgeInsetsDirectional.fromSTEB(phone ? 8 : 24, phone ? 6 : 20, phone ? 8 : 16, 6),
            child: Row(children: [
              if (phone) IconButton(tooltip: l10n.commonClose, icon: const Icon(Icons.arrow_back), onPressed: () => Navigator.pop(context)),
              Icon(Icons.explore_outlined, color: MagnupColors.accent, size: phone ? 24 : 28),
              const SizedBox(width: 10),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(l10n.discTitle, style: TextStyle(fontSize: phone ? 19 : 24, fontWeight: FontWeight.w800)),
                  if (!phone) Text(l10n.discSub, style: TextStyle(color: MagnupColors.muted, fontSize: 13.5)),
                ]),
              ),
              PopupMenuButton<String>(
                tooltip: l10n.inboxMore,
                icon: Icon(Icons.more_vert, color: MagnupColors.muted),
                color: MagnupColors.panel2,
                onSelected: (v) => v == 'dir' ? _changeDirectory() : _load(),
                itemBuilder: (_) => [
                  PopupMenuItem(value: 'reload', child: Text(l10n.commonRefresh)),
                  PopupMenuItem(value: 'dir', child: Text(l10n.discDirAddrMenu)),
                ],
              ),
              if (!phone) IconButton(tooltip: l10n.commonClose, icon: const Icon(Icons.close), onPressed: () => Navigator.pop(context)),
            ]),
          ),
          Padding(
            padding: EdgeInsets.fromLTRB(phone ? 14 : 24, 6, phone ? 14 : 24, 8),
            child: Row(children: [
              Expanded(
                child: TextField(
                  controller: _q,
                  textInputAction: TextInputAction.search,
                  decoration: InputDecoration(
                    hintText: l10n.discSearch,
                    prefixIcon: const Icon(Icons.search),
                    isDense: true,
                    suffixIcon: _q.text.isEmpty
                        ? null
                        : IconButton(
                            tooltip: l10n.commonClear,
                            icon: const Icon(Icons.close, size: 18),
                            onPressed: () {
                              _q.clear();
                              _load();
                            }),
                  ),
                  onChanged: (_) {
                    setState(() {});
                    _debounce?.cancel();
                    _debounce = Timer(const Duration(milliseconds: 350), _load);
                  },
                  onSubmitted: (_) => _load(),
                ),
              ),
              const SizedBox(width: 10),
              _menu<String>(
                icon: Icons.translate,
                label: _lang.isEmpty ? (phone ? '' : l10n.discAllLanguages) : (_languages.firstWhere((l) => l['key'] == _lang, orElse: () => {'name': _lang})['name'] as String),
                tooltip: l10n.discLanguage,
                items: [('', l10n.discAllLanguages), for (final l in _languages) (l['key'] as String, l['name'] as String)],
                onPick: (v) {
                  setState(() => _lang = v);
                  _load();
                },
              ),
              const SizedBox(width: 6),
              _menu<String>(
                icon: Icons.sort,
                label: phone ? '' : l10n.discSort(_sort),
                tooltip: l10n.forumSort,
                items: [('popular', l10n.discSortPopularLong), ('members', l10n.discSort('members')), ('new', l10n.discSort('new'))],
                onPick: (v) {
                  setState(() => _sort = v);
                  _load();
                },
              ),
            ]),
          ),
          SizedBox(
            height: 44,
            child: ListView(
              scrollDirection: Axis.horizontal,
              padding: EdgeInsets.symmetric(horizontal: phone ? 14 : 24),
              children: [
                _chip('', l10n.commonSeeAll, _categories.fold<int>(0, (a, c) => a + ((c['count'] as num?)?.toInt() ?? 0))),
                for (final c in _categories) _chip(c['key'] as String, c['name'] as String, (c['count'] as num?)?.toInt() ?? 0),
              ],
            ),
          ),
          Divider(height: 1, color: MagnupColors.border),
          Expanded(child: _body(phone)),
        ]),
      ),
    );
  }

  Widget _menu<T>({required IconData icon, required String label, required String tooltip, required List<(T, String)> items, required void Function(T) onPick}) {
    return PopupMenuButton<T>(
      tooltip: tooltip,
      color: MagnupColors.panel2,
      onSelected: onPick,
      itemBuilder: (_) => [for (final (v, l) in items) PopupMenuItem(value: v, child: Text(l))],
      child: Container(
        height: 44,
        constraints: const BoxConstraints(minWidth: 44),
        padding: const EdgeInsets.symmetric(horizontal: 12),
        decoration: BoxDecoration(border: Border.all(color: MagnupColors.border), borderRadius: BorderRadius.circular(10)),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Icon(icon, size: 18, color: MagnupColors.muted),
          if (label.isNotEmpty) ...[const SizedBox(width: 8), Text(label, style: const TextStyle(fontWeight: FontWeight.w600))],
        ]),
      ),
    );
  }

  Widget _chip(String key, String name, int count) {
    final on = _category == key;
    return Padding(
      padding: const EdgeInsetsDirectional.only(end: 8, bottom: 6),
      child: ChoiceChip(
        selected: on,
        label: Text(count > 0 ? '$name  $count' : name),
        onSelected: (_) {
          setState(() => _category = key);
          _load();
        },
      ),
    );
  }

  Widget _body(bool phone) {
    if (_loading && _servers.isEmpty) return const Center(child: CircularProgressIndicator());
    if (_error != null) {
      return _empty(Icons.cloud_off_outlined, l10n.commonListFailedShort, _error!, FilledButton.icon(onPressed: _load, icon: const Icon(Icons.refresh), label: Text(l10n.commonRetry)));
    }
    if (_servers.isEmpty) {
      final filtered = _q.text.isNotEmpty || _category.isNotEmpty || _lang.isNotEmpty;
      return _empty(
        Icons.travel_explore,
        filtered ? l10n.discNoMatch : l10n.discEmpty,
        filtered ? l10n.discNoMatchHelp : l10n.discEmptyHelp,
        filtered
            ? OutlinedButton(
                onPressed: () {
                  _q.clear();
                  setState(() {
                    _category = '';
                    _lang = '';
                  });
                  _load();
                },
                child: Text(l10n.discClearFilters))
            : null,
      );
    }
    return LayoutBuilder(builder: (context, c) {
      final cols = (c.maxWidth / 340).floor().clamp(1, 4);
      return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        if (_loading) const LinearProgressIndicator(minHeight: 2),
        Padding(
          padding: EdgeInsetsDirectional.fromSTEB(phone ? 16 : 24, 12, 24, 0),
          child: Text(l10n.railServerCount(_total), style: TextStyle(color: MagnupColors.muted, fontSize: 13, fontWeight: FontWeight.w600)),
        ),
        Expanded(
          child: GridView.builder(
            padding: EdgeInsets.fromLTRB(phone ? 14 : 24, 10, phone ? 14 : 24, 24),
            gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(crossAxisCount: cols, mainAxisSpacing: 14, crossAxisSpacing: 14, mainAxisExtent: 300),
            itemCount: _servers.length,
            itemBuilder: (_, i) => _ServerCard(server: _servers[i], added: _added(_servers[i]), onJoin: () => _join(_servers[i]), onOpen: () => _details(_servers[i])),
          ),
        ),
      ]);
    });
  }

  Widget _empty(IconData icon, String title, String text, Widget? action) => Center(
        child: Padding(
          padding: const EdgeInsets.all(32),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Icon(icon, size: 48, color: MagnupColors.muted),
            const SizedBox(height: 14),
            Text(title, style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w700), textAlign: TextAlign.center),
            const SizedBox(height: 6),
            ConstrainedBox(constraints: const BoxConstraints(maxWidth: 420), child: Text(text, style: TextStyle(color: MagnupColors.muted), textAlign: TextAlign.center)),
            if (action != null) ...[const SizedBox(height: 16), action],
          ]),
        ),
      );

  Future<void> _details(Map<String, dynamic> s) async {
    final langs = [for (final l in (s['languages'] as List<dynamic>? ?? [])) _languages.firstWhere((x) => x['key'] == l, orElse: () => {'name': l})['name']];
    final reg = l10n.discReg('${s['registration']}');
    final added = _added(s);
    await showDialog<void>(
      context: context,
      builder: (ctx) => Dialog(
        clipBehavior: Clip.antiAlias,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 520),
          child: SingleChildScrollView(
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              SizedBox(height: 150, child: _Banner(server: s)),
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 0, 20, 8),
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Transform.translate(offset: const Offset(0, -30), child: _Icon(server: s, size: 68)),
                  Transform.translate(
                    offset: const Offset(0, -18),
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      Text(s['name'] as String? ?? '', style: const TextStyle(fontSize: 22, fontWeight: FontWeight.w800)),
                      SelectableText(s['host'] as String? ?? '', style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                      const SizedBox(height: 12),
                      Text((s['description'] as String? ?? '').isEmpty ? l10n.discNoDesc : s['description'] as String, style: const TextStyle(fontSize: 15, height: 1.45)),
                      const SizedBox(height: 14),
                      Wrap(spacing: 8, runSpacing: 8, children: [
                        _Tag(text: s['category_name'] as String? ?? '', accent: true),
                        for (final t in (s['tags'] as List<dynamic>? ?? [])) _Tag(text: '#$t'),
                      ]),
                      const SizedBox(height: 16),
                      _row(Icons.circle, l10n.discOnlineMembers(_num((s['online'] as num?)?.toInt() ?? 0), _num((s['members'] as num?)?.toInt() ?? 0)), color: MagnupColors.online),
                      if (langs.isNotEmpty) _row(Icons.translate, langs.join(', ')),
                      if (reg.isNotEmpty) _row(Icons.how_to_reg_outlined, reg),
                    ]),
                  ),
                ]),
              ),
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(12, 0, 16, 16),
                child: Row(children: [
                  TextButton.icon(
                    style: TextButton.styleFrom(foregroundColor: MagnupColors.muted),
                    onPressed: () {
                      Navigator.pop(ctx);
                      _report(s);
                    },
                    icon: const Icon(Icons.flag_outlined, size: 18),
                    label: Text(l10n.msgReport),
                  ),
                  const Spacer(),
                  TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonClose)),
                  const SizedBox(width: 8),
                  FilledButton(
                    onPressed: added || s['registration'] == 'closed'
                        ? null
                        : () {
                            Navigator.pop(ctx);
                            _join(s);
                          },
                    child: Text(added ? l10n.discAdded2 : l10n.commonJoin),
                  ),
                ]),
              ),
            ]),
          ),
        ),
      ),
    );
  }

  Widget _row(IconData icon, String text, {Color? color}) => Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: Row(children: [
          Icon(icon, size: icon == Icons.circle ? 10 : 18, color: color ?? MagnupColors.muted),
          const SizedBox(width: 10),
          Expanded(child: Text(text, style: TextStyle(color: MagnupColors.muted))),
        ]),
      );

  Future<void> _report(Map<String, dynamic> s) async {
    final reasons = [for (final k in const ['spam', 'illegal', 'hate', 'nsfw', 'scam', 'other']) (k, l10n.discReasons(k))];
    var reason = 'spam';
    final note = TextEditingController();
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, set) => AlertDialog(
          title: Text(l10n.discReportTitle(s['name'])),
          content: SizedBox(
            width: 440,
            child: SingleChildScrollView(
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(l10n.discReportHelp, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                const SizedBox(height: 8),
                RadioGroup<String>(
                  groupValue: reason,
                  onChanged: (v) => set(() => reason = v ?? reason),
                  child: Column(children: [for (final (k, l) in reasons) RadioListTile<String>(value: k, title: Text(l), dense: true, contentPadding: EdgeInsets.zero)]),
                ),
                TextField(controller: note, maxLength: 1000, maxLines: 3, minLines: 1, decoration: InputDecoration(labelText: l10n.discNote)),
              ]),
            ),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
            FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonSend)),
          ],
        ),
      ),
    );
    final text = note.text.trim();
    note.dispose();
    if (ok != true || !mounted) return;
    final r = await plat.httpPostText(Uri.parse('$_dir/api/directory/report'), jsonEncode({'host': s['host'], 'reason': reason, 'note': text}));
    if (!mounted) return;
    String msg = l10n.discReportSent;
    if (r == null || r.$1 != 200) {
      try {
        msg = (jsonDecode(r!.$2) as Map<String, dynamic>)['error'] as String;
      } catch (_) {
        msg = l10n.discReportFailed;
      }
    }
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(msg)));
  }
}

class _ServerCard extends StatelessWidget {
  const _ServerCard({required this.server, required this.added, required this.onJoin, required this.onOpen});
  final Map<String, dynamic> server;
  final bool added;
  final VoidCallback onJoin, onOpen;

  @override
  Widget build(BuildContext context) {
    final s = server;
    final tags = (s['tags'] as List<dynamic>? ?? []).cast<String>();
    return Material(
      color: MagnupColors.panel2,
      borderRadius: BorderRadius.circular(16),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onOpen,
        child: Ink(
          decoration: BoxDecoration(borderRadius: BorderRadius.circular(16), border: Border.all(color: s['featured'] == true ? MagnupColors.accent : MagnupColors.border)),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            SizedBox(height: 92, width: double.infinity, child: _Banner(server: s)),
            Padding(
              padding: const EdgeInsets.fromLTRB(14, 0, 14, 0),
              child: Transform.translate(offset: const Offset(0, -24), child: _Icon(server: s, size: 52)),
            ),
            Expanded(
              child: Transform.translate(
                offset: const Offset(0, -18),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 14),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Row(children: [
                      Expanded(child: Text(s['name'] as String? ?? '', maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 16.5, fontWeight: FontWeight.w800))),
                      if (s['featured'] == true) Tooltip(message: l10n.discFeatured, child: Icon(Icons.star_rounded, size: 18, color: MagnupColors.accent)),
                    ]),
                    const SizedBox(height: 4),
                    Text((s['description'] as String? ?? '').isEmpty ? l10n.discNoDesc : s['description'] as String,
                        maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 13.5, height: 1.35)),
                    const SizedBox(height: 8),
                    SizedBox(
                      height: 26,
                      child: ListView(scrollDirection: Axis.horizontal, physics: const NeverScrollableScrollPhysics(), children: [
                        _Tag(text: s['category_name'] as String? ?? '', accent: true),
                        for (final t in tags.take(3)) Padding(padding: const EdgeInsetsDirectional.only(start: 6), child: _Tag(text: '#$t')),
                      ]),
                    ),
                    const Spacer(),
                    Row(children: [
                      Container(width: 8, height: 8, decoration: BoxDecoration(color: MagnupColors.online, shape: BoxShape.circle)),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Text(l10n.discOnlineMembers(_num((s['online'] as num?)?.toInt() ?? 0), _num((s['members'] as num?)?.toInt() ?? 0)),
                            maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                      ),
                      const SizedBox(width: 8),
                      FilledButton(
                        style: FilledButton.styleFrom(minimumSize: const Size(76, 40), padding: const EdgeInsets.symmetric(horizontal: 14)),
                        onPressed: added || s['registration'] == 'closed' ? null : onJoin,
                        child: Text(added ? l10n.discAdded2 : (s['registration'] == 'closed' ? l10n.discClosed : l10n.commonJoin)),
                      ),
                    ]),
                  ]),
                ),
              ),
            ),
          ]),
        ),
      ),
    );
  }
}

class _Banner extends StatelessWidget {
  const _Banner({required this.server});
  final Map<String, dynamic> server;

  @override
  Widget build(BuildContext context) {
    final color = _hex(server['color'] as String?) ?? MagnupColors.accent;
    final fallback = DecoratedBox(
      decoration: BoxDecoration(gradient: LinearGradient(colors: [color, Color.lerp(color, Colors.black, 0.55)!], begin: AlignmentDirectional.topStart, end: AlignmentDirectional.bottomEnd)),
    );
    final url = server['banner'] as String?;
    if (url == null || url.isEmpty) return fallback;
    return Image.network(url, fit: BoxFit.cover, errorBuilder: (_, __, ___) => fallback);
  }
}

class _Icon extends StatelessWidget {
  const _Icon({required this.server, required this.size});
  final Map<String, dynamic> server;
  final double size;

  @override
  Widget build(BuildContext context) {
    final name = (server['name'] as String? ?? '?').trim();
    final color = _hex(server['color'] as String?) ?? MagnupColors.accent;
    final letter = Center(child: Text(name.isEmpty ? '?' : name.characters.first.toUpperCase(), style: TextStyle(color: Colors.white, fontWeight: FontWeight.w800, fontSize: size * 0.42)));
    final url = server['icon'] as String?;
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(size * 0.28), border: Border.all(color: MagnupColors.panel2, width: 3)),
      clipBehavior: Clip.antiAlias,
      child: url == null || url.isEmpty ? letter : Image.network(url, fit: BoxFit.cover, errorBuilder: (_, __, ___) => letter),
    );
  }
}

class _Tag extends StatelessWidget {
  const _Tag({required this.text, this.accent = false});
  final String text;
  final bool accent;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
        decoration: BoxDecoration(
          color: accent ? MagnupColors.accent.withValues(alpha: 0.14) : MagnupColors.panel,
          borderRadius: BorderRadius.circular(20),
          border: Border.all(color: accent ? MagnupColors.accent.withValues(alpha: 0.5) : MagnupColors.border),
        ),
        child: Text(text, style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, color: accent ? MagnupColors.accent : null)),
      );
}
