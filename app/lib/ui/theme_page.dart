// "Görünüm" page: layout (Modern / Klasik), text size, theme gallery, theme editor,
// share and import (karar 0026).

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/app_state.dart';
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

class AppearancePage extends StatelessWidget {
  const AppearancePage({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(l10n.tpTitle)),
      body: ListView(padding: const EdgeInsets.fromLTRB(24, 16, 24, 32), children: const [AppearanceSection()]),
    );
  }
}

/// Everything about looks: layout, font, text size, themes, "Yakında" items.
class AppearanceSection extends StatelessWidget {
  const AppearanceSection({super.key});

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      _Heading(l10n.tpLayout),
      LayoutPicker(app: app),
      const SizedBox(height: 28),
      _Heading(l10n.tpFont),
      Wrap(spacing: 12, runSpacing: 12, children: [
        for (final (name, family) in fontChoices)
          _FontCard(
            name: name,
            family: family,
            selected: app.fontName == name,
            onTap: () => app.setFont(name),
          ),
      ]),
      const SizedBox(height: 12),
      Card(
        child: Column(children: [
          ListTile(
            leading: const Icon(Icons.format_size),
            title: Text(l10n.tpTextSize),
            subtitle: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Slider(
                value: app.textScale,
                min: AppState.minTextScale,
                max: AppState.maxTextScale,
                divisions: 15,
                label: '%${(app.textScale * 100).round()}',
                semanticFormatterCallback: (v) => l10n.tpTextSizeValue((v * 100).round()),
                onChanged: app.setTextScale,
              ),
              Text(l10n.tpTextSizeHelp, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
            ]),
            trailing: Text('%${(app.textScale * 100).round()}', style: const TextStyle(fontWeight: FontWeight.w600)),
          ),
          Divider(height: 1, color: MagnupColors.border),
          SwitchListTile(
            secondary: const Icon(Icons.text_fields),
            title: Text(l10n.tpMono),
            subtitle: Text(l10n.tpMonoSub),
            value: app.monoFont,
            onChanged: app.setMonoFont,
          ),
        ]),
      ),
      const SizedBox(height: 28),
      // The buttons go under the heading when there is no room (phones, longer languages).
      Wrap(alignment: WrapAlignment.spaceBetween, crossAxisAlignment: WrapCrossAlignment.center, runSpacing: 4, children: [
        _Heading(l10n.tpThemes),
        Wrap(spacing: 8, runSpacing: 4, children: [
        TextButton.icon(
          onPressed: () => showImportThemeDialog(context),
          icon: const Icon(Icons.download_outlined),
          label: Text(l10n.tpImport),
        ),
        FilledButton.icon(
          onPressed: () => Navigator.of(context).push(
            MaterialPageRoute<void>(builder: (_) => ThemeEditorPage(base: app.currentTheme)),
          ),
          icon: const Icon(Icons.palette_outlined, size: 18),
          label: Text(l10n.tpNewTheme),
        ),
        ]),
      ]),
      const SizedBox(height: 12),
      // 4.2: light or dark with the system.
      Card(
        child: SwitchListTile(
          secondary: const Icon(Icons.brightness_auto_outlined),
          title: Text(l10n.tpSystem),
          subtitle: Text(
            app.themeSystem ? l10n.tpSystemOn(_themeName(app, app.themeLightId), _themeName(app, app.themeDarkId)) : l10n.tpSystemSub,
            style: TextStyle(color: MagnupColors.muted, fontSize: 12.5),
          ),
          value: app.themeSystem,
          onChanged: app.setThemeSystem,
        ),
      ),
      const SizedBox(height: 12),
      ThemeGallery(app: app),
      const SizedBox(height: 28),
      _Heading(l10n.tpOther),
      Card(
        child: SwitchListTile(
          secondary: const Icon(Icons.upcoming_outlined),
          title: Text(l10n.tpComingSoon),
          subtitle: Text(l10n.tpComingSoonSub),
          value: app.showComingSoon,
          onChanged: app.setShowComingSoon,
        ),
      ),
    ]);
  }
}

String _themeName(AppState app, String id) => app.allThemes.where((t) => t.id == id).firstOrNull?.name ?? id;

class _FontCard extends StatelessWidget {
  const _FontCard({required this.name, required this.family, required this.selected, required this.onTap});
  final String name;
  final String? family;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: MagnupColors.panel,
      borderRadius: BorderRadius.circular(14),
      child: InkWell(
        borderRadius: BorderRadius.circular(14),
        onTap: onTap,
        child: Container(
          width: 200,
          padding: const EdgeInsets.all(14),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(14),
            border: Border.all(color: selected ? MagnupColors.accent : MagnupColors.border, width: selected ? 2 : 1),
          ),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text('Aa Ğğ Şş', // i18n-ignore: glyph sample
                 style: TextStyle(fontFamily: family, fontSize: 28, fontWeight: FontWeight.w700, height: 1.1)),
            const SizedBox(height: 6),
            Text(l10n.tpTagline, style: TextStyle(fontFamily: family, fontSize: 13.5, color: MagnupColors.muted)),
            const SizedBox(height: 10),
            Row(children: [
              Flexible(child: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w700))),
              if (name == 'Manrope') ...[
                const SizedBox(width: 6),
                Flexible(child: Text(l10n.tpLogoText, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 11.5, color: MagnupColors.muted))),
              ],
              const Spacer(),
              if (selected) Icon(Icons.check_circle, size: 18, color: MagnupColors.accent),
            ]),
          ]),
        ),
      ),
    );
  }
}

class _Heading extends StatelessWidget {
  const _Heading(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(bottom: 8),
        child: Text(text, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700)),
      );
}

/// Modern / Klasik cards with a tiny drawing of each layout.
class LayoutPicker extends StatelessWidget {
  const LayoutPicker({super.key, required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    // Two cards side by side when they fit; on a phone each takes the full width.
    return LayoutBuilder(builder: (context, c) {
      final w = c.maxWidth.isFinite && c.maxWidth < 614 ? c.maxWidth : 300.0;
      return Wrap(spacing: 14, runSpacing: 14, children: [
      _LayoutCard(
        width: w,
        title: l10n.tpModern,
        subtitle: l10n.tpModernSub,
        selected: !app.classic,
        onTap: () => app.setLayout('modern'),
        preview: const _ModernSketch(),
      ),
      _LayoutCard(
        width: w,
        title: l10n.themeNameClassic,
        subtitle: l10n.tpClassicSub,
        selected: app.classic,
        onTap: () => app.setLayout('klasik'),
        preview: const _ClassicSketch(),
      ),
    ]);
    });
  }
}

class _LayoutCard extends StatelessWidget {
  const _LayoutCard({
    this.width = 300,
    required this.title,
    required this.subtitle,
    required this.selected,
    required this.onTap,
    required this.preview,
  });
  final String title, subtitle;
  final bool selected;
  final VoidCallback onTap;
  final Widget preview;

  final double width;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: MagnupColors.panel,
      borderRadius: BorderRadius.circular(14),
      child: InkWell(
        borderRadius: BorderRadius.circular(14),
        onTap: onTap,
        child: Container(
          width: width,
          padding: const EdgeInsets.all(12),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(14),
            border: Border.all(color: selected ? MagnupColors.accent : MagnupColors.border, width: selected ? 2 : 1),
          ),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            SizedBox(height: 110, child: preview),
            const SizedBox(height: 10),
            Row(children: [
              Text(title, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
              const Spacer(),
              if (selected) Icon(Icons.check_circle, color: MagnupColors.accent, size: 20),
            ]),
            Text(subtitle, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
          ]),
        ),
      ),
    );
  }
}

class _ModernSketch extends StatelessWidget {
  const _ModernSketch();

  @override
  Widget build(BuildContext context) {
    Widget row(Color c, double w) => Padding(
          padding: const EdgeInsets.symmetric(vertical: 5),
          child: Row(children: [
            CircleAvatar(radius: 10, backgroundColor: c),
            const SizedBox(width: 8),
            Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Container(width: 50, height: 6, color: c),
              const SizedBox(height: 4),
              Container(width: w, height: 6, color: MagnupColors.muted.withValues(alpha: 0.5)),
            ]),
          ]),
        );
    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(color: MagnupColors.bg, borderRadius: BorderRadius.circular(8)),
      child: Column(children: [
        row(MagnupColors.nick('Kaptan'), 150),
        row(MagnupColors.nick('MaviLale'), 110),
        row(MagnupColors.nick('Ruzgar'), 170),
      ]),
    );
  }
}

class _ClassicSketch extends StatelessWidget {
  const _ClassicSketch();

  @override
  Widget build(BuildContext context) {
    final style = TextStyle(fontFamily: 'JetBrainsMono', fontSize: 11, color: MagnupColors.text, height: 1.5);
    TextSpan nick(String n) => TextSpan(text: '<$n> ', style: style.copyWith(color: MagnupColors.nick(n)));
    return Container(
      padding: const EdgeInsets.all(10),
      width: double.infinity,
      decoration: BoxDecoration(color: MagnupColors.bg, borderRadius: BorderRadius.circular(8)),
      child: Text.rich(
        TextSpan(style: style, children: [
          const TextSpan(text: '[21:04] '),
          nick('@Kaptan'),
          TextSpan(text: '${l10n.tpSampleEvening}\n'),
          const TextSpan(text: '[21:05] '),
          TextSpan(text: '${l10n.tpSampleJoined}\n', style: style.copyWith(color: MagnupColors.online)),
          const TextSpan(text: '[21:05] '),
          nick('+MaviLale'),
          TextSpan(text: '${l10n.tpSampleHi}\n'),
          const TextSpan(text: '[21:06] '),
          TextSpan(text: l10n.tpSampleTea, style: style.copyWith(color: MagnupColors.sop)),
        ]),
      ),
    );
  }
}

/// Grid of theme cards. Custom themes have edit / share / delete.
class ThemeGallery extends StatelessWidget {
  const ThemeGallery({super.key, required this.app, this.compact = false});
  final AppState app;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(builder: (context, c) {
      // As many columns as fit, then share the leftover width (no ragged empty space).
      final base = compact ? 150.0 : 190.0;
      final cols = ((c.maxWidth + 14) / (base + 14)).floor().clamp(1, 8);
      final cw = c.maxWidth.isFinite ? ((c.maxWidth - 14 * (cols - 1)) / cols).clamp(base * 0.85, base * 1.6) : base;
      return Wrap(spacing: 14, runSpacing: 14, children: [
      for (final t in app.allThemes)
        ThemeCard(
          palette: t,
          selected: app.themeSystem ? (t.id == app.themeLightId || t.id == app.themeDarkId) : app.themeId == t.id,
          compact: compact,
          width: cw,
          onTap: () => app.setTheme(t),
          onMenu: compact
              ? null
              : (action) {
                  switch (action) {
                    case 'share':
                      showShareThemeDialog(context, t);
                    case 'edit':
                      Navigator.of(context).push(MaterialPageRoute<void>(
                        builder: (_) => ThemeEditorPage(base: t, editing: !t.builtIn),
                      ));
                    case 'delete':
                      app.deleteCustomTheme(t.id);
                  }
                },
        ),
    ]);
    });
  }
}

class ThemeCard extends StatelessWidget {
  const ThemeCard({
    super.key,
    required this.palette,
    required this.selected,
    required this.onTap,
    this.onMenu,
    this.compact = false,
    this.width,
  });
  final double? width;
  final Palette palette;
  final bool selected;
  final VoidCallback onTap;
  final void Function(String action)? onMenu;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final w = width ?? (compact ? 150.0 : 190.0);
    return Material(
      color: MagnupColors.panel,
      borderRadius: BorderRadius.circular(14),
      child: InkWell(
        borderRadius: BorderRadius.circular(14),
        onTap: onTap,
        child: Container(
          width: w,
          padding: const EdgeInsets.all(8),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(14),
            border: Border.all(color: selected ? MagnupColors.accent : MagnupColors.border, width: selected ? 2 : 1),
          ),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            ThemeSwatch(palette: palette, height: compact ? 70 : 92),
            const SizedBox(height: 8),
            Row(children: [
              Expanded(
                child: Text(palette.name,
                    maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600)),
              ),
              if (selected) Icon(Icons.check_circle, color: MagnupColors.accent, size: 18),
              if (onMenu != null)
                PopupMenuButton<String>(
                  tooltip: l10n.tpOptions,
                  padding: EdgeInsets.zero,
                  iconSize: 18,
                  onSelected: onMenu,
                  itemBuilder: (_) => [
                    PopupMenuItem(value: 'share', child: Text(l10n.commonShare)),
                    PopupMenuItem(value: 'edit', child: Text(palette.builtIn ? l10n.tpEditCopy : l10n.commonEdit)),
                    if (!palette.builtIn) PopupMenuItem(value: 'delete', child: Text(l10n.commonDelete)),
                  ],
                ),
            ]),
          ]),
        ),
      ),
    );
  }
}

/// A tiny drawing of the app in the given colors (does not depend on the current theme).
class ThemeSwatch extends StatelessWidget {
  const ThemeSwatch({super.key, required this.palette, this.height = 92});
  final Palette palette;
  final double height;

  @override
  Widget build(BuildContext context) {
    final p = palette;
    Widget line(Color c, double w) => Container(
          width: w,
          height: 5,
          margin: const EdgeInsets.only(bottom: 5),
          decoration: BoxDecoration(color: c, borderRadius: BorderRadius.circular(3)),
        );
    return ClipRRect(
      borderRadius: BorderRadius.circular(8),
      child: Container(
        height: height,
        color: p.bg,
        padding: const EdgeInsets.all(6),
        child: Row(children: [
          Container(
            width: 34,
            decoration: BoxDecoration(color: p.panel, borderRadius: BorderRadius.circular(5)),
            padding: const EdgeInsets.all(4),
            child: Column(children: [
              Container(height: 7, decoration: BoxDecoration(color: p.accent, borderRadius: BorderRadius.circular(3))),
              const SizedBox(height: 4),
              line(p.muted, 24),
              line(p.muted, 20),
            ]),
          ),
          const SizedBox(width: 5),
          Expanded(
            child: Container(
              decoration: BoxDecoration(color: p.panel, borderRadius: BorderRadius.circular(5)),
              padding: const EdgeInsets.all(6),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                line(p.founder, 26),
                line(p.text, 70),
                Container(
                  padding: const EdgeInsetsDirectional.only(start: 3, top: 3),
                  decoration: BoxDecoration(
                    color: p.mention.withValues(alpha: 0.15),
                    border: Border(left: BorderSide(color: p.mention, width: 2)),
                  ),
                  child: line(p.text, 55),
                ),
                line(p.link, 40),
                const Spacer(),
                Container(
                  height: 9,
                  decoration: BoxDecoration(
                    color: p.panel2,
                    borderRadius: BorderRadius.circular(3),
                    border: Border.all(color: p.border),
                  ),
                ),
              ]),
            ),
          ),
        ]),
      ),
    );
  }
}

// ------------------------------------------------------------------ editor

class ThemeEditorPage extends StatefulWidget {
  const ThemeEditorPage({super.key, required this.base, this.editing = false});

  /// Theme to start from.
  final Palette base;

  /// True when changing an existing custom theme (same id), false for a new one.
  final bool editing;

  @override
  State<ThemeEditorPage> createState() => _ThemeEditorPageState();
}

class _ThemeEditorPageState extends State<ThemeEditorPage> {
  late Palette _p;
  late final TextEditingController _name;
  bool _advanced = false;
  String _base = 'koyu';
  Color _accent = const Color(0xFF2F7BF6);
  bool _saved = false;
  late AppState _app;

  static const _accents = [
    Color(0xFF2F7BF6), Color(0xFF7C5CFF), Color(0xFFEC4899), Color(0xFFEF4444), Color(0xFFF2643B), Color(0xFFF59E0B), //
    Color(0xFF84CC16), Color(0xFF22C55E), Color(0xFF14B8A6), Color(0xFF06B6D4), Color(0xFF0EA5E9), Color(0xFF64748B),
  ];

  @override
  void initState() {
    super.initState();
    final b = widget.base;
    _p = widget.editing ? b : b.copyWith(id: 'ozel-${DateTime.now().millisecondsSinceEpoch}', name: l10n.tpMine(b.name));
    _name = TextEditingController(text: _p.name);
    _accent = b.accent;
    _base = b.dark ? (b.bg.computeLuminance() < 0.002 ? 'siyah' : 'koyu') : 'acik';
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _app = AppScope.of(context);
  }

  @override
  void dispose() {
    if (!_saved) _app.restoreTheme();
    _name.dispose();
    super.dispose();
  }

  void _apply(Palette p) {
    setState(() => _p = p);
    _app.setTheme(p, persist: false);
  }

  void _easy() {
    final g = generatePalette(name: _name.text.trim(), accent: _accent, base: _base);
    _apply(g.copyWith(id: _p.id, name: _name.text.trim()));
  }

  void _save() {
    final name = _name.text.trim().isEmpty ? l10n.themeCustom : _name.text.trim();
    _saved = true;
    _app.saveCustomTheme(_p.copyWith(name: name));
    Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) {
    // Phones: the controls and the preview one under the other; the back button cancels
    // and a check button saves.
    final narrow = MediaQuery.sizeOf(context).width < 700;
    final controls = <Widget>[
            TextField(
              controller: _name,
              decoration: InputDecoration(labelText: l10n.tpThemeName, prefixIcon: const Icon(Icons.label_outline)),
              onChanged: (_) => setState(() {}),
            ),
            const SizedBox(height: 18),
            SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: SegmentedButton<bool>(
              segments: [
                ButtonSegment(value: false, label: Text(l10n.tpEasy), icon: const Icon(Icons.auto_awesome)),
                ButtonSegment(value: true, label: Text(l10n.tpAdvanced), icon: const Icon(Icons.tune)),
              ],
              selected: {_advanced},
              onSelectionChanged: (v) => setState(() => _advanced = v.first),
              ),
            ),
            const SizedBox(height: 18),
            if (!_advanced) ..._easyControls() else ..._advancedControls(),
    ];
    final preview = <Widget>[
            Text(l10n.tpPreview, style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.muted)),
            const SizedBox(height: 10),
            _ChatPreview(palette: _p),
            const SizedBox(height: 16),
            Text(
              l10n.tpLiveNote,
              style: TextStyle(color: MagnupColors.muted, fontSize: 12.5),
            ),
    ];
    return Scaffold(
      appBar: AppBar(
        title: Text(widget.editing ? l10n.tpEditTheme : l10n.tpNewThemeTitle),
        actions: narrow
            ? [IconButton(tooltip: l10n.tpSaveApply, onPressed: _save, icon: const Icon(Icons.check)), const SizedBox(width: 4)]
            : [
                TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(l10n.commonCancel)),
                const SizedBox(width: 8),
                FilledButton.icon(onPressed: _save, icon: const Icon(Icons.check), label: Text(l10n.tpSaveApply)),
                const SizedBox(width: 16),
              ],
      ),
      body: narrow
          ? ListView(padding: const EdgeInsets.all(16), children: [...controls, const SizedBox(height: 24), ...preview])
          : Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Expanded(
          flex: 5,
          child: ListView(padding: const EdgeInsets.all(24), children: controls),
        ),
        Container(width: 1, color: MagnupColors.border),
        Expanded(
          flex: 4,
          child: ListView(padding: const EdgeInsets.all(24), children: preview),
        ),
      ]),
    );
  }

  List<Widget> _easyControls() => [
        Text(l10n.tpBase, style: const TextStyle(fontWeight: FontWeight.w600)),
        const SizedBox(height: 8),
        // Sideways scrolling when the three do not fit (phones, large text).
        SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: SegmentedButton<String>(
          segments: [
            ButtonSegment(value: 'koyu', label: Text(l10n.tpDark), icon: const Icon(Icons.dark_mode_outlined)),
            ButtonSegment(value: 'acik', label: Text(l10n.tpLight), icon: const Icon(Icons.light_mode_outlined)),
            ButtonSegment(value: 'siyah', label: Text(l10n.colorBlack), icon: const Icon(Icons.contrast)),
          ],
          selected: {_base},
          onSelectionChanged: (v) {
            _base = v.first;
            _easy();
          },
          ),
        ),
        const SizedBox(height: 20),
        Text(l10n.tpMainColor, style: const TextStyle(fontWeight: FontWeight.w600)),
        const SizedBox(height: 10),
        Wrap(spacing: 10, runSpacing: 10, children: [
          for (final c in _accents)
            _ColorDot(
              color: c,
              selected: c.toARGB32() == _accent.toARGB32(),
              onTap: () {
                _accent = c;
                _easy();
              },
            ),
          _ColorDot(
            color: _accent,
            icon: Icons.colorize,
            selected: false,
            onTap: () async {
              final c = await showColorPicker(context, _accent, l10n.tpMainColor);
              if (c != null) {
                _accent = c;
                _easy();
              }
            },
          ),
        ]),
        const SizedBox(height: 20),
        Text(
          l10n.tpEasyNote,
          style: TextStyle(color: MagnupColors.muted, fontSize: 12.5),
        ),
      ];

  List<Widget> _advancedControls() => [
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          title: Text(l10n.tpDarkTheme),
          subtitle: Text(l10n.tpDarkThemeSub),
          value: _p.dark,
          onChanged: (v) => _apply(_p.copyWith(dark: v)),
        ),
        for (final k in Palette.keys)
          ListTile(
            contentPadding: EdgeInsets.zero,
            leading: _ColorDot(color: _p.color(k), selected: false, onTap: () {}),
            title: Text(Palette.labels[k]!),
            subtitle: Text('#${(_p.color(k).toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0').toUpperCase()}'),
            trailing: const Icon(Icons.edit_outlined, size: 18),
            onTap: () async {
              final c = await showColorPicker(context, _p.color(k), Palette.labels[k]!);
              if (c != null) _apply(_p.copyWith(colors: {k: c}));
            },
          ),
      ];
}

class _ColorDot extends StatelessWidget {
  const _ColorDot({required this.color, required this.selected, required this.onTap, this.icon});
  final Color color;
  final bool selected;
  final VoidCallback onTap;
  final IconData? icon;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      customBorder: const CircleBorder(),
      onTap: onTap,
      child: Container(
        width: 38,
        height: 38,
        decoration: BoxDecoration(
          color: color,
          shape: BoxShape.circle,
          border: Border.all(color: selected ? MagnupColors.text : MagnupColors.border, width: selected ? 3 : 1),
        ),
        child: icon == null
            ? null
            : Icon(icon, size: 18, color: color.computeLuminance() > 0.5 ? Colors.black : Colors.white),
      ),
    );
  }
}

/// A sample chat drawn in the palette being edited.
class _ChatPreview extends StatelessWidget {
  const _ChatPreview({required this.palette});
  final Palette palette;

  @override
  Widget build(BuildContext context) {
    final p = palette;
    TextStyle t(Color c, {FontWeight w = FontWeight.w400}) => TextStyle(color: c, fontSize: 14, fontWeight: w);
    Widget msg(String nick, Color nc, String text, {bool mention = false, bool link = false}) => Container(
          padding: const EdgeInsets.fromLTRB(10, 6, 10, 6),
          decoration: BoxDecoration(
            color: mention ? p.mention.withValues(alpha: 0.12) : null,
            border: mention ? Border(left: BorderSide(color: p.mention, width: 3)) : null,
          ),
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            CircleAvatar(radius: 14, backgroundColor: nc, child: Text(nick[0], style: const TextStyle(fontSize: 12))),
            const SizedBox(width: 10),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Row(children: [
                  Flexible(child: Text(nick, overflow: TextOverflow.ellipsis, style: t(nc, w: FontWeight.w700))),
                  const SizedBox(width: 8),
                  Text('21:04', style: t(p.muted).copyWith(fontSize: 11)),
                ]),
                link
                    ? Text(text, style: t(p.link).copyWith(decoration: TextDecoration.underline, decorationColor: p.link))
                    : Text(text, style: t(p.text)),
              ]),
            ),
          ]),
        );
    return Container(
      decoration: BoxDecoration(
        color: p.bg,
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: p.border),
      ),
      padding: const EdgeInsets.all(12),
      child: Container(
        decoration: BoxDecoration(color: p.panel, borderRadius: BorderRadius.circular(10)),
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 0, 12, 8),
            child: Text(l10n.tpSampleChannel, style: t(p.text, w: FontWeight.w700).copyWith(fontSize: 16)),
          ),
          Divider(height: 1, color: p.border),
          msg('Kaptan', p.founder, l10n.tpSampleMsg1),
          msg('MaviLale', p.sop, l10n.tpSampleMsg2, mention: true),
          msg('Ruzgar', p.op, 'https://magnup.com', link: true),
          Container(
            margin: const EdgeInsets.fromLTRB(12, 6, 12, 4),
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
            decoration: BoxDecoration(
              color: p.online.withValues(alpha: 0.1),
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: p.online.withValues(alpha: 0.45)),
            ),
            child: Text(l10n.tpSampleJoin2, style: t(p.online).copyWith(fontSize: 13)),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 8, 12, 4),
            child: Row(children: [
              Expanded(
                child: Container(
                  height: 36,
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  alignment: AlignmentDirectional.centerStart,
                  decoration: BoxDecoration(
                    color: p.panel2,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: p.border),
                  ),
                  child: Text(l10n.tpSampleInput, style: t(p.muted).copyWith(fontSize: 13)),
                ),
              ),
              const SizedBox(width: 8),
              Container(
                width: 40,
                height: 36,
                decoration: BoxDecoration(color: p.accent, borderRadius: BorderRadius.circular(8)),
                child: Icon(Icons.send_rounded, size: 18, color: p.onAccent),
              ),
            ]),
          ),
        ]),
      ),
    );
  }
}

// ------------------------------------------------------------------ color picker

Future<Color?> showColorPicker(BuildContext context, Color initial, String title) {
  return showDialog<Color>(context: context, builder: (_) => _ColorPickerDialog(initial: initial, title: title));
}

class _ColorPickerDialog extends StatefulWidget {
  const _ColorPickerDialog({required this.initial, required this.title});
  final Color initial;
  final String title;

  @override
  State<_ColorPickerDialog> createState() => _ColorPickerDialogState();
}

class _ColorPickerDialogState extends State<_ColorPickerDialog> {
  late HSVColor _hsv;
  late final TextEditingController _hex;

  @override
  void initState() {
    super.initState();
    _hsv = HSVColor.fromColor(widget.initial);
    _hex = TextEditingController(text: _hexOf(widget.initial));
  }

  @override
  void dispose() {
    _hex.dispose();
    super.dispose();
  }

  static String _hexOf(Color c) => (c.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0').toUpperCase();

  void _set(HSVColor h) {
    setState(() => _hsv = h);
    _hex.text = _hexOf(h.toColor());
  }

  Widget _slider(String label, double value, double max, List<Color> colors, ValueChanged<double> onChanged) {
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Text(label, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
      const SizedBox(height: 4),
      Stack(alignment: Alignment.center, children: [
        Container(
          height: 14,
          margin: const EdgeInsets.symmetric(horizontal: 24),
          decoration: BoxDecoration(borderRadius: BorderRadius.circular(7), gradient: LinearGradient(colors: colors)),
        ),
        SliderTheme(
          data: SliderTheme.of(context).copyWith(
            activeTrackColor: Colors.transparent,
            inactiveTrackColor: Colors.transparent,
            thumbColor: Colors.white,
          ),
          child: Slider(value: value, max: max, onChanged: onChanged),
        ),
      ]),
    ]);
  }

  @override
  Widget build(BuildContext context) {
    final c = _hsv.toColor();
    return AlertDialog(
      title: Text(widget.title),
      scrollable: true,
      content: SizedBox(
        width: 360,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Container(
            height: 64,
            decoration: BoxDecoration(
              color: c,
              borderRadius: BorderRadius.circular(10),
              border: Border.all(color: MagnupColors.border),
            ),
          ),
          const SizedBox(height: 14),
          _slider(l10n.tpHue, _hsv.hue, 360, [
            for (var h = 0; h <= 360; h += 60) HSVColor.fromAHSV(1, h.toDouble(), 1, 1).toColor(),
          ], (v) => _set(_hsv.withHue(v))),
          _slider(l10n.tpSaturation, _hsv.saturation, 1, [
            _hsv.withSaturation(0).toColor(),
            _hsv.withSaturation(1).toColor(),
          ], (v) => _set(_hsv.withSaturation(v))),
          _slider(l10n.tpBrightness, _hsv.value, 1, [Colors.black, _hsv.withValue(1).toColor()], (v) => _set(_hsv.withValue(v))),
          const SizedBox(height: 8),
          TextField(
            controller: _hex,
            decoration: InputDecoration(prefixText: '#  ', labelText: l10n.tpHex),
            inputFormatters: [
              FilteringTextInputFormatter.allow(RegExp('[0-9a-fA-F]')),
              LengthLimitingTextInputFormatter(6),
            ],
            onChanged: (v) {
              if (v.length == 6) setState(() => _hsv = HSVColor.fromColor(Color(0xFF000000 | int.parse(v, radix: 16))));
            },
          ),
        ]),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(l10n.commonCancel)),
        FilledButton(onPressed: () => Navigator.of(context).pop(c), child: Text(l10n.botPick)),
      ],
    );
  }
}

// ------------------------------------------------------------------ share / import

Future<void> showShareThemeDialog(BuildContext context, Palette p) {
  final app = AppScope.of(context);
  final code = p.toCode();
  final canSend = app.current != null && app.selectedBuffer.isNotEmpty;
  return showDialog<void>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(l10n.tpShareTitle(p.name)),
      scrollable: true,
      content: SizedBox(
        width: 460,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          ThemeSwatch(palette: p, height: 110),
          const SizedBox(height: 14),
          Text(l10n.tpShareHelp),
          const SizedBox(height: 10),
          Container(
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(8)),
            child: SelectableText(code, style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 12.5)),
          ),
        ]),
      ),
      actions: [
        TextButton.icon(
          onPressed: () {
            Clipboard.setData(ClipboardData(text: code));
            Navigator.of(ctx).pop();
            ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.tpCodeCopied)));
          },
          icon: const Icon(Icons.copy, size: 18),
          label: Text(l10n.commonCopy),
        ),
        FilledButton.icon(
          onPressed: canSend
              ? () {
                  app.shareTheme(p);
                  Navigator.of(ctx).pop();
                }
              : null,
          icon: const Icon(Icons.send, size: 18),
          label: Text(canSend ? l10n.tpSendTo(app.selectedBuffer) : l10n.tpOpenWindowFirst),
        ),
      ],
    ),
  );
}

Future<void> showImportThemeDialog(BuildContext context, [String initial = '']) {
  return showDialog<void>(context: context, builder: (_) => _ImportDialog(initial: initial));
}

class _ImportDialog extends StatefulWidget {
  const _ImportDialog({required this.initial});
  final String initial;

  @override
  State<_ImportDialog> createState() => _ImportDialogState();
}

class _ImportDialogState extends State<_ImportDialog> {
  late final TextEditingController _c = TextEditingController(text: widget.initial);
  Palette? _p;

  @override
  void initState() {
    super.initState();
    _p = Palette.fromCode(widget.initial);
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    return AlertDialog(
      title: Text(l10n.tpImportTitle),
      scrollable: true,
      content: SizedBox(
        width: 460,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          TextField(
            controller: _c,
            autofocus: true,
            maxLines: 3,
            decoration: InputDecoration(hintText: l10n.tpImportHint),
            onChanged: (v) => setState(() => _p = Palette.fromCode(v)),
          ),
          const SizedBox(height: 14),
          if (_p != null) ...[
            Text(_p!.name, style: const TextStyle(fontWeight: FontWeight.w700)),
            const SizedBox(height: 8),
            ThemeSwatch(palette: _p!, height: 110),
          ] else if (_c.text.trim().isNotEmpty)
            Text(l10n.tpInvalidCode, style: TextStyle(color: MagnupColors.danger)),
        ]),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(l10n.commonCancel)),
        FilledButton(
          onPressed: _p == null
              ? null
              : () {
                  app.saveCustomTheme(_p!);
                  Navigator.of(context).pop();
                },
          child: Text(l10n.tpSaveApply),
        ),
      ],
    );
  }
}

/// Card under a chat message that contains a theme code.
class ThemeShareCard extends StatelessWidget {
  const ThemeShareCard({super.key, required this.palette});
  final Palette palette;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final saved = app.customThemes.any((t) => t.toCode().split(':').last == palette.toCode().split(':').last);
    return Container(
      width: 360,
      margin: const EdgeInsets.only(top: 8),
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(10),
        border: Border(left: BorderSide(color: palette.accent, width: 4)),
      ),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Icon(Icons.palette_outlined, size: 18, color: MagnupColors.muted),
          const SizedBox(width: 6),
          Text(l10n.tpMagnupTheme, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
        ]),
        const SizedBox(height: 4),
        Text(palette.name, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
        const SizedBox(height: 8),
        ThemeSwatch(palette: palette, height: 90),
        const SizedBox(height: 8),
        Row(children: [
          OutlinedButton.icon(
            onPressed: () {
              app.setTheme(palette, persist: false);
              ScaffoldMessenger.of(context).showSnackBar(SnackBar(
                duration: const Duration(seconds: 8),
                content: Text(l10n.tpTrying(palette.name)),
                action: SnackBarAction(label: l10n.commonUndo, onPressed: app.restoreTheme),
              ));
            },
            icon: const Icon(Icons.visibility_outlined, size: 18),
            label: Text(l10n.tpTry),
          ),
          const SizedBox(width: 8),
          FilledButton.icon(
            onPressed: saved ? null : () => app.saveCustomTheme(palette),
            icon: Icon(saved ? Icons.check : Icons.bookmark_add_outlined, size: 18),
            label: Text(saved ? l10n.tpSaved : l10n.tpSaveApply),
          ),
        ]),
      ]),
    );
  }
}
