// Themes: every color in the app comes from the current Palette (karar 0026).
// Ready-made themes, a generator for "kolay mod", and the share code
// `magnup-tema:1:<name>:<colors>`.

import 'dart:convert';

import 'package:flutter/material.dart';

import '../l10n/l10n.dart';

class Palette {
  const Palette({
    required this.id,
    required String name,
    required this.dark,
    required this.bg,
    required this.panel,
    required this.panel2,
    required this.border,
    required this.accent,
    required this.text,
    required this.muted,
    required this.danger,
    required this.online,
    required this.warning,
    required this.link,
    required this.mention,
    required this.founder,
    required this.sop,
    required this.aop,
    required this.op,
    required this.voice,
    this.builtIn = false,
  }) : _name = name;

  final String id;
  final String _name;

  /// Ready-made themes are named in the app's language; others keep their own name.
  String get name => builtIn ? (_builtInName(id) ?? _name) : _name;
  final bool dark;
  final Color bg, panel, panel2, border, accent, text, muted, danger, online, warning, link, mention;
  final Color founder, sop, aop, op, voice;
  final bool builtIn;

  /// Text/icon color on top of the accent color (selected items, buttons).
  Color get onAccent => accent.computeLuminance() > 0.55 ? const Color(0xFF111111) : Colors.white;

  /// Editable colors in share-code order. Never reorder: old codes depend on it.
  static const keys = [
    'bg', 'panel', 'panel2', 'border', 'accent', 'text', 'muted', 'danger', 'online', 'warning', //
    'link', 'mention', 'founder', 'sop', 'aop', 'op', 'voice',
  ];

  static Map<String, String> get labels => {
    'bg': l10n.colBg,
    'panel': l10n.colPanel,
    'panel2': l10n.colPanel2,
    'border': l10n.colBorder,
    'accent': l10n.colAccent,
    'text': l10n.colText,
    'muted': l10n.colMuted,
    'danger': l10n.colDanger,
    'online': l10n.colOnline,
    'warning': l10n.colWarning,
    'link': l10n.colLink,
    'mention': l10n.colMention,
    'founder': l10n.colRoleFounder,
    'sop': l10n.colRoleSop,
    'aop': l10n.colRoleAop,
    'op': l10n.colRoleOp,
    'voice': l10n.colRoleVoice,
  };

  Color color(String key) => switch (key) {
        'bg' => bg,
        'panel' => panel,
        'panel2' => panel2,
        'border' => border,
        'accent' => accent,
        'text' => text,
        'muted' => muted,
        'danger' => danger,
        'online' => online,
        'warning' => warning,
        'link' => link,
        'mention' => mention,
        'founder' => founder,
        'sop' => sop,
        'aop' => aop,
        'op' => op,
        _ => voice,
      };

  Palette copyWith({String? id, String? name, bool? dark, Map<String, Color> colors = const {}}) {
    Color c(String k) => colors[k] ?? color(k);
    return Palette(
      id: id ?? this.id,
      name: name ?? this.name,
      dark: dark ?? this.dark,
      bg: c('bg'),
      panel: c('panel'),
      panel2: c('panel2'),
      border: c('border'),
      accent: c('accent'),
      text: c('text'),
      muted: c('muted'),
      danger: c('danger'),
      online: c('online'),
      warning: c('warning'),
      link: c('link'),
      mention: c('mention'),
      founder: c('founder'),
      sop: c('sop'),
      aop: c('aop'),
      op: c('op'),
      voice: c('voice'),
    );
  }

  static String _hex(Color c) => (c.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0').toUpperCase();

  Map<String, dynamic> toJson() => {
        'id': id,
        'name': name,
        'dark': dark,
        for (final k in keys) k: _hex(color(k)),
      };

  static Palette? fromJson(Map<String, dynamic> j) {
    try {
      final colors = <String, Color>{
        for (final k in keys)
          if (j[k] is String) k: Color(0xFF000000 | int.parse(j[k] as String, radix: 16)),
      };
      return themeNight.copyWith(
        id: j['id'] as String? ?? 'ozel',
        name: j['name'] as String? ?? l10n.themeCustom,
        dark: j['dark'] as bool? ?? true,
        colors: colors,
      );
    } catch (_) {
      return null;
    }
  }

  /// Share code: magnup-tema:1:<base64url name>:<d|l><17 x 6 hex>
  String toCode() {
    final n = base64Url.encode(utf8.encode(name)).replaceAll('=', '');
    return 'magnup-tema:1:$n:${dark ? 'd' : 'l'}${keys.map((k) => _hex(color(k))).join()}';
  }

  static final codePattern = RegExp(r'magnup-tema:1:([A-Za-z0-9_-]*):([dl])([0-9A-Fa-f]{6,})');

  static Palette? fromCode(String text) {
    final m = codePattern.firstMatch(text);
    if (m == null) return null;
    try {
      var n = m.group(1)!;
      while (n.length % 4 != 0) {
        n += '=';
      }
      final name = utf8.decode(base64Url.decode(n)).trim();
      final hex = m.group(3)!;
      final colors = <String, Color>{};
      for (var i = 0; i < keys.length && (i + 1) * 6 <= hex.length; i++) {
        colors[keys[i]] = Color(0xFF000000 | int.parse(hex.substring(i * 6, i * 6 + 6), radix: 16));
      }
      final dark = m.group(2) == 'd';
      // Missing colors (shorter codes) fall back to a matching ready theme.
      return (dark ? themeNight : themeDay).copyWith(
        id: 'ozel-${DateTime.now().millisecondsSinceEpoch}',
        name: name.isEmpty ? l10n.themeShared : (name.length > 40 ? name.substring(0, 40) : name),
        dark: dark,
        colors: colors,
      );
    } catch (_) {
      return null;
    }
  }
}

// ------------------------------------------------------------------ ready-made themes

String? _builtInName(String id) => switch (id) {
      'gece' => l10n.themeNameNight,
      'gunduz' => l10n.themeNameDay,
      'geceyarisi' => l10n.themeNameMidnight,
      'orman' => l10n.themeNameForest,
      'gunbatimi' => l10n.themeNameSunset,
      'klasik' => l10n.themeNameClassic,
      _ => null,
    };

const themeNight = Palette(
  id: 'gece',
  name: 'Gece', // i18n-ignore: stored name; shown via _builtInName
  dark: true,
  builtIn: true,
  bg: Color(0xFF0A0F1E),
  panel: Color(0xFF0F1629),
  panel2: Color(0xFF151D35),
  border: Color(0xFF1F2A44),
  // Brand coral from the logo (karar 0029).
  accent: Color(0xFFFF643D),
  text: Color(0xFFE6EAF2),
  muted: Color(0xFF8A94A8),
  danger: Color(0xFFEF4444),
  online: Color(0xFF22C55E),
  warning: Color(0xFFF59E0B),
  link: Color(0xFF60A5FA),
  mention: Color(0xFFF5B942),
  founder: Color(0xFFF5B942),
  sop: Color(0xFFA78BFA),
  aop: Color(0xFFF87171),
  op: Color(0xFF34D399),
  voice: Color(0xFF60A5FA),
);

const themeDay = Palette(
  id: 'gunduz',
  name: 'Gündüz', // i18n-ignore: stored name; shown via _builtInName
  dark: false,
  builtIn: true,
  bg: Color(0xFFEEF1F6),
  panel: Color(0xFFFFFFFF),
  panel2: Color(0xFFF3F5F9),
  border: Color(0xFFDDE2EA),
  accent: Color(0xFF2563EB),
  text: Color(0xFF1A2233),
  muted: Color(0xFF667085),
  danger: Color(0xFFDC2626),
  online: Color(0xFF16A34A),
  warning: Color(0xFFD97706),
  link: Color(0xFF1D4ED8),
  mention: Color(0xFFCA8A04),
  founder: Color(0xFFCA8A04),
  sop: Color(0xFF7C3AED),
  aop: Color(0xFFDC2626),
  op: Color(0xFF059669),
  voice: Color(0xFF2563EB),
);

const themeMidnight = Palette(
  id: 'geceyarisi',
  name: 'Gece Yarısı', // i18n-ignore: stored name; shown via _builtInName
  dark: true,
  builtIn: true,
  bg: Color(0xFF000000),
  panel: Color(0xFF0A0A0A),
  panel2: Color(0xFF141414),
  border: Color(0xFF232323),
  accent: Color(0xFF7C5CFF),
  text: Color(0xFFEDEDED),
  muted: Color(0xFF8C8C8C),
  danger: Color(0xFFFF5A5A),
  online: Color(0xFF3DDC84),
  warning: Color(0xFFFFB020),
  link: Color(0xFFA594FF),
  mention: Color(0xFFFFC857),
  founder: Color(0xFFFFC857),
  sop: Color(0xFFC4B5FD),
  aop: Color(0xFFFF8A8A),
  op: Color(0xFF5EEAD4),
  voice: Color(0xFF93C5FD),
);

const themeMessenger = Palette(
  id: 'messenger',
  name: 'Messenger',
  dark: false,
  builtIn: true,
  bg: Color(0xFFD9E8F7),
  panel: Color(0xFFF7FBFF),
  panel2: Color(0xFFE8F1FB),
  border: Color(0xFFB9D0EA),
  accent: Color(0xFF1E7BD8),
  text: Color(0xFF13304F),
  muted: Color(0xFF5B7591),
  danger: Color(0xFFD64541),
  online: Color(0xFF2EA043),
  warning: Color(0xFFE08A00),
  link: Color(0xFF0B63C1),
  mention: Color(0xFFE08A00),
  founder: Color(0xFFD4A017),
  sop: Color(0xFF8E44AD),
  aop: Color(0xFFD64541),
  op: Color(0xFF16A085),
  voice: Color(0xFF1E7BD8),
);

const themeForest = Palette(
  id: 'orman',
  name: 'Orman', // i18n-ignore: stored name; shown via _builtInName
  dark: true,
  builtIn: true,
  bg: Color(0xFF0B1510),
  panel: Color(0xFF101D16),
  panel2: Color(0xFF16271E),
  border: Color(0xFF22382B),
  accent: Color(0xFF2FA866),
  text: Color(0xFFE3EFE7),
  muted: Color(0xFF86A090),
  danger: Color(0xFFF05D5E),
  online: Color(0xFF4ADE80),
  warning: Color(0xFFF2B33D),
  link: Color(0xFF6EE7B7),
  mention: Color(0xFFF2B33D),
  founder: Color(0xFFF2B33D),
  sop: Color(0xFFB79CFF),
  aop: Color(0xFFF48A8A),
  op: Color(0xFF6EE7B7),
  voice: Color(0xFF7DD3FC),
);

const themeSunset = Palette(
  id: 'gunbatimi',
  name: 'Gün Batımı', // i18n-ignore: stored name; shown via _builtInName
  dark: true,
  builtIn: true,
  bg: Color(0xFF1A0F1F),
  panel: Color(0xFF231429),
  panel2: Color(0xFF2E1A35),
  border: Color(0xFF412648),
  accent: Color(0xFFF2643B),
  text: Color(0xFFF7E9EF),
  muted: Color(0xFFB394A6),
  danger: Color(0xFFFF5470),
  online: Color(0xFF4ADE80),
  warning: Color(0xFFFFB347),
  link: Color(0xFFFF9E7A),
  mention: Color(0xFFFFC65C),
  founder: Color(0xFFFFC65C),
  sop: Color(0xFFD8A2FF),
  aop: Color(0xFFFF8FA3),
  op: Color(0xFF7EE0B8),
  voice: Color(0xFF8EC5FF),
);

/// White background, mIRC-like colors. Pairs well with the Klasik layout.
const themeClassic = Palette(
  id: 'klasik',
  name: 'Klasik', // i18n-ignore: stored name; shown via _builtInName
  dark: false,
  builtIn: true,
  bg: Color(0xFFD4D0C8),
  panel: Color(0xFFFFFFFF),
  panel2: Color(0xFFF4F4F4),
  border: Color(0xFFA0A0A0),
  accent: Color(0xFF000080),
  text: Color(0xFF000000),
  muted: Color(0xFF555555),
  danger: Color(0xFFAA0000),
  online: Color(0xFF009300),
  warning: Color(0xFFB36B00),
  link: Color(0xFF0000CC),
  mention: Color(0xFFC00000),
  founder: Color(0xFF9C6B00),
  sop: Color(0xFF7A007A),
  aop: Color(0xFFC00000),
  op: Color(0xFF007F00),
  voice: Color(0xFF00007F),
);

const builtInThemes = [themeNight, themeDay, themeMidnight, themeMessenger, themeForest, themeSunset, themeClassic];

/// "Kolay mod": a full palette from one accent color and a base tone.
Palette generatePalette({required String name, required Color accent, required String base}) {
  final h = HSLColor.fromColor(accent);
  Color tone(double s, double l) => HSLColor.fromAHSL(1, h.hue, s.clamp(0, 1), l.clamp(0, 1)).toColor();
  final dark = base != 'acik';
  final ref = dark ? themeNight : themeDay;
  if (base == 'siyah') {
    return themeMidnight.copyWith(
      id: 'ozel-${DateTime.now().millisecondsSinceEpoch}',
      name: name,
      colors: {
        'accent': accent,
        'link': tone(0.85, 0.72),
        'border': tone(0.15, 0.13),
      },
    );
  }
  return ref.copyWith(
    id: 'ozel-${DateTime.now().millisecondsSinceEpoch}',
    name: name,
    dark: dark,
    colors: dark
        ? {
            'bg': tone(0.45, 0.06),
            'panel': tone(0.40, 0.085),
            'panel2': tone(0.36, 0.12),
            'border': tone(0.30, 0.18),
            'accent': accent,
            'text': tone(0.25, 0.93),
            'muted': tone(0.14, 0.60),
            'link': tone(0.85, 0.72),
          }
        : {
            'bg': tone(0.35, 0.93),
            'panel': tone(0.40, 0.985),
            'panel2': tone(0.35, 0.955),
            'border': tone(0.25, 0.85),
            'accent': accent,
            'text': tone(0.35, 0.13),
            'muted': tone(0.12, 0.42),
            'link': tone(0.80, 0.38),
          },
  );
}

// ------------------------------------------------------------------ access

class MagnupColors {
  /// The palette in use. Changed through AppState.setTheme.
  static Palette palette = themeNight;

  static Color get bg => palette.bg;
  static Color get panel => palette.panel;
  static Color get panel2 => palette.panel2;
  static Color get border => palette.border;
  static Color get accent => palette.accent;
  static Color get onAccent => palette.onAccent;
  static Color get text => palette.text;
  static Color get muted => palette.muted;
  static Color get danger => palette.danger;
  static Color get online => palette.online;
  static Color get warning => palette.warning;
  static Color get link => palette.link;
  static Color get mention => palette.mention;
  static Color get founder => palette.founder;
  static Color get sop => palette.sop;
  static Color get aop => palette.aop;
  static Color get op => palette.op;
  static Color get voice => palette.voice;
  static bool get dark => palette.dark;

  static Color role(String role) => switch (role) {
        'Owner' => founder,
        'Admin' => sop,
        'Moderator' => online,
        'Manager' => aop,
        'Founder' => founder,
        'Sop' => sop,
        'Aop' => aop,
        'Op' => op,
        'Voice' || 'Vip' => voice,
        _ => muted,
      };

  static String roleLabel(String role) => switch (role) {
        'Owner' => l10n.roleOwner,
        'Admin' => l10n.roleAdmin,
        'Moderator' => l10n.roleModerator,
        'Manager' => l10n.roleManager,
        'Online' => l10n.roleOnline,
        'Offline' => l10n.roleOffline,
        'Founder' => 'Founder',
        'Sop' => 'SOP',
        'Aop' => 'AOP',
        'Op' => 'OP',
        'Voice' => 'Voice',
        'Vip' => 'VIP',
        _ => l10n.roleUsers,
      };

  static const _nickDark = [
    Color(0xFFF5B942), Color(0xFFC084FC), Color(0xFF5EEAD4), Color(0xFFF472B6),
    Color(0xFF60A5FA), Color(0xFFFB923C), Color(0xFFA3E635), Color(0xFF38BDF8),
  ];

  // Darker tones that stay readable on light backgrounds.
  static const _nickLight = [
    Color(0xFFB45309), Color(0xFF7E22CE), Color(0xFF0F766E), Color(0xFFBE185D),
    Color(0xFF1D4ED8), Color(0xFFC2410C), Color(0xFF4D7C0F), Color(0xFF0369A1),
  ];

  /// A stable color per nick, readable on the current background.
  static Color nick(String nick) {
    var h = 0;
    for (final c in nick.toLowerCase().codeUnits) {
      h = (h * 31 + c) & 0x7fffffff;
    }
    final p = dark ? _nickDark : _nickLight;
    return p[h % p.length];
  }
}

/// Fonts the user can pick (karar 0029). null family = Flutter's default (Roboto).
const fontChoices = <(String, String?)>[('Manrope', 'Manrope'), ('Inter', 'Inter'), ('Roboto', null)];

ThemeData magnupTheme({String? fontFamily = 'Manrope'}) {
  final p = MagnupColors.palette;
  final brightness = p.dark ? Brightness.dark : Brightness.light;
  final radius = BorderRadius.circular(10);
  // A selected chip, a tonal button: the accent laid thinly over the panel.
  final tint = Color.alphaBlend(p.accent.withValues(alpha: p.dark ? 0.20 : 0.13), p.panel);
  final base = ThemeData(
    brightness: brightness,
    useMaterial3: true,
    fontFamily: fontFamily,
    colorScheme: ColorScheme.fromSeed(
      seedColor: p.accent,
      brightness: brightness,
      surface: p.panel,
      primary: p.accent,
      onPrimary: p.onAccent,
      secondary: p.accent,
      onSurface: p.text,
      outline: p.border,
      // The rest from the palette too: what Material derives from the seed (brownish from a
      // coral accent) would show in chips, helper texts, tables and tonal buttons.
      onSurfaceVariant: p.muted,
      outlineVariant: p.border,
      secondaryContainer: tint,
      onSecondaryContainer: p.text,
      primaryContainer: tint,
      onPrimaryContainer: p.text,
      surfaceContainerLowest: p.bg,
      surfaceContainerLow: p.panel,
      surfaceContainer: p.panel2,
      surfaceContainerHigh: p.panel2,
      surfaceContainerHighest: p.panel2,
      error: p.danger,
    ),
  );
  return base.copyWith(
    scaffoldBackgroundColor: p.bg,
    dividerColor: p.border,
    canvasColor: p.panel,
    hoverColor: p.text.withValues(alpha: 0.05),
    splashFactory: InkSparkle.splashFactory,
    dividerTheme: DividerThemeData(color: p.border, space: 1, thickness: 1),
    dialogTheme: DialogThemeData(
      // Flutter's 40 px side margins leave a small phone a 240 px wide dialog.
      insetPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 24),
      backgroundColor: p.panel,
      surfaceTintColor: Colors.transparent,
      // A page inside a dialog would paint over its round corners.
      clipBehavior: Clip.antiAlias,
      elevation: 16,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(18), side: BorderSide(color: p.border)),
      titleTextStyle: TextStyle(fontFamily: fontFamily, fontSize: 20, fontWeight: FontWeight.w700, color: p.text),
    ),
    popupMenuTheme: PopupMenuThemeData(
      color: p.panel2,
      surfaceTintColor: Colors.transparent,
      elevation: 8,
      textStyle: TextStyle(fontFamily: fontFamily, color: p.text, fontSize: 14),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12), side: BorderSide(color: p.border)),
    ),
    menuTheme: MenuThemeData(
      style: MenuStyle(
        backgroundColor: WidgetStatePropertyAll(p.panel2),
        shape: WidgetStatePropertyAll(
          RoundedRectangleBorder(borderRadius: BorderRadius.circular(12), side: BorderSide(color: p.border)),
        ),
      ),
    ),
    cardTheme: CardThemeData(
      color: p.panel,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      margin: EdgeInsets.zero,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14), side: BorderSide(color: p.border)),
    ),
    appBarTheme: AppBarTheme(
      backgroundColor: p.bg,
      foregroundColor: p.text,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      scrolledUnderElevation: 0,
      titleTextStyle: TextStyle(fontFamily: fontFamily, fontSize: 18, fontWeight: FontWeight.w700, color: p.text),
    ),
    textTheme: base.textTheme.apply(bodyColor: p.text, displayColor: p.text),
    iconTheme: IconThemeData(color: p.text),
    listTileTheme: ListTileThemeData(
      iconColor: p.muted,
      shape: RoundedRectangleBorder(borderRadius: radius),
      subtitleTextStyle: TextStyle(fontFamily: fontFamily, color: p.muted, fontSize: 13),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        backgroundColor: p.accent,
        foregroundColor: p.onAccent,
        shape: RoundedRectangleBorder(borderRadius: radius),
        padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 14),
        textStyle: TextStyle(fontFamily: fontFamily, fontWeight: FontWeight.w700, fontSize: 14),
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        foregroundColor: p.text,
        side: BorderSide(color: p.border),
        shape: RoundedRectangleBorder(borderRadius: radius),
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 14),
        textStyle: TextStyle(fontFamily: fontFamily, fontWeight: FontWeight.w600, fontSize: 14),
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        foregroundColor: p.accent,
        shape: RoundedRectangleBorder(borderRadius: radius),
        textStyle: TextStyle(fontFamily: fontFamily, fontWeight: FontWeight.w600, fontSize: 14),
      ),
    ),
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: SegmentedButton.styleFrom(
        selectedBackgroundColor: p.accent.withValues(alpha: 0.18),
        selectedForegroundColor: p.text,
        foregroundColor: p.muted,
        side: BorderSide(color: p.border),
        shape: RoundedRectangleBorder(borderRadius: radius),
      ),
    ),
    switchTheme: SwitchThemeData(
      thumbColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.selected) ? p.onAccent : p.muted),
      trackColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.selected) ? p.accent : p.panel2),
      trackOutlineColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.selected) ? p.accent : p.border),
    ),
    chipTheme: ChipThemeData(
      backgroundColor: p.panel2,
      selectedColor: tint,
      disabledColor: p.panel2,
      checkmarkColor: p.accent,
      deleteIconColor: p.muted,
      iconTheme: IconThemeData(color: p.muted, size: 16),
      labelStyle: TextStyle(fontFamily: fontFamily, fontSize: 13, fontWeight: FontWeight.w600, color: p.text),
      side: WidgetStateBorderSide.resolveWith((s) => BorderSide(color: s.contains(WidgetState.selected) ? p.accent.withValues(alpha: 0.55) : p.border)),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(9)),
    ),
    checkboxTheme: CheckboxThemeData(
      side: BorderSide(color: p.muted, width: 1.6),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(5)),
      checkColor: WidgetStatePropertyAll(p.onAccent),
    ),
    dataTableTheme: DataTableThemeData(
      headingTextStyle: TextStyle(fontFamily: fontFamily, fontSize: 12.5, fontWeight: FontWeight.w600, color: p.muted),
      dataTextStyle: TextStyle(fontFamily: fontFamily, fontSize: 13.5, color: p.text),
    ),
    sliderTheme: SliderThemeData(activeTrackColor: p.accent, thumbColor: p.accent, inactiveTrackColor: p.border),
    progressIndicatorTheme: ProgressIndicatorThemeData(color: p.accent),
    snackBarTheme: SnackBarThemeData(
      behavior: SnackBarBehavior.floating,
      backgroundColor: p.panel2,
      contentTextStyle: TextStyle(fontFamily: fontFamily, color: p.text, fontSize: 14),
      actionTextColor: p.accent,
      width: 440,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12), side: BorderSide(color: p.border)),
    ),
    scrollbarTheme: ScrollbarThemeData(
      thickness: const WidgetStatePropertyAll(6),
      radius: const Radius.circular(3),
      thumbColor: WidgetStatePropertyAll(p.text.withValues(alpha: 0.18)),
    ),
    tooltipTheme: TooltipThemeData(
      waitDuration: const Duration(milliseconds: 400),
      decoration: BoxDecoration(
        color: p.dark ? const Color(0xFF1B2238) : const Color(0xFF1F2937),
        borderRadius: BorderRadius.circular(8),
      ),
      textStyle: TextStyle(fontFamily: fontFamily, color: Colors.white, fontSize: 12.5),
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: p.panel2,
      hintStyle: TextStyle(color: p.muted),
      labelStyle: TextStyle(color: p.muted),
      floatingLabelStyle: WidgetStateTextStyle.resolveWith(
          (s) => TextStyle(color: s.contains(WidgetState.error) ? p.danger : (s.contains(WidgetState.focused) ? p.accent : p.muted), fontWeight: FontWeight.w600)),
      helperStyle: TextStyle(color: p.muted, fontSize: 12.5, height: 1.35),
      border: OutlineInputBorder(borderRadius: radius, borderSide: BorderSide(color: p.border)),
      enabledBorder: OutlineInputBorder(borderRadius: radius, borderSide: BorderSide(color: p.border)),
      focusedBorder: OutlineInputBorder(borderRadius: radius, borderSide: BorderSide(color: p.accent, width: 1.6)),
      errorBorder: OutlineInputBorder(borderRadius: radius, borderSide: BorderSide(color: p.danger)),
      contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 14),
    ),
  );
}
