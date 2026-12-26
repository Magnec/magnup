// The app's texts (docs/COK-DIL.md). Widgets and core classes alike read them through
// the global [l10n]; it follows the language the MaterialApp resolved, and a language
// change repaints the whole tree (main.dart), so no BuildContext is needed.

import 'dart:ui' show PlatformDispatcher;

import 'package:flutter/widgets.dart';

import 'app_localizations.dart';

export 'app_localizations.dart';

/// The texts in the current language.
AppLocalizations get l10n => L10n.current;

class L10n {
  L10n._();

  /// The device's language until the MaterialApp resolves one (background isolates such
  /// as push handling keep this; tests set it directly).
  static AppLocalizations current = lookupAppLocalizations(resolveList(PlatformDispatcher.instance.locales));

  /// Languages the app offers, each with its own name (the list in Settings → Language).
  static List<Locale> get supported => AppLocalizations.supportedLocales;

  /// Right-to-left scripts among the languages planned (karar 0053): Arabic, Persian.
  static const rtl = {'ar', 'fa', 'he', 'ur'};

  /// The current language's code (`tr`, `en`, …), as sent to Magnup servers.
  static String get tag => current.localeName;

  static bool get isTurkish => current.localeName == 'tr';

  /// Sets the current texts; returns true when the language changed.
  static bool set(Locale locale) {
    final code = resolve(locale).languageCode;
    if (code == current.localeName) return false;
    current = lookupAppLocalizations(Locale(code));
    return true;
  }

  /// The supported language for a wanted one: the same language, else English.
  static Locale resolve(Locale? wanted) {
    if (wanted != null) {
      for (final l in supported) {
        if (l.languageCode == wanted.languageCode) return l;
      }
    }
    return const Locale('en');
  }

  /// First match of the device's preferred languages, else English (docs/COK-DIL.md §6).
  static Locale resolveList(List<Locale>? wanted) {
    for (final w in wanted ?? const <Locale>[]) {
      for (final l in supported) {
        if (l.languageCode == w.languageCode) return l;
      }
    }
    return const Locale('en');
  }

  /// A language's name in that language ("Türkçe", "English").
  static String nameOf(Locale l) => lookupAppLocalizations(l).languageName;
}

/// [text] in capitals, as the app's language writes them: in Turkish "i" becomes "İ" and "ı"
/// becomes "I" (Dart's own toUpperCase turns "bilim" into "BILIM").
String upperCase(String text) => (L10n.isTurkish ? text.replaceAll('i', 'İ').replaceAll('ı', 'I') : text).toUpperCase();
