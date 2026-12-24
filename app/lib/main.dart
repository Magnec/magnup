import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter/services.dart';
import 'package:media_kit/media_kit.dart';

import 'core/app_state.dart';
import 'core/mobile.dart' if (dart.library.js_interop) 'core/mobile_web.dart';
import 'core/plat/plat.dart' as plat;
import 'l10n/l10n.dart';
import 'ui/effects.dart';
import 'ui/game_alert_ui.dart';
import 'ui/game_screen.dart' show openGame;
import 'ui/home_page.dart';
import 'ui/onboarding.dart';
import 'ui/notifications_ui.dart';
import 'ui/voice_ui.dart';
import 'ui/scope.dart';
import 'ui/theme.dart';

void main(List<String> args) {
  // Started by the UnifiedPush service with the app closed: answer the wake-up, no window.
  if (args.contains('--unifiedpush-bg')) {
    unifiedPushBackground();
    return;
  }
  WidgetsFlutterBinding.ensureInitialized();
  registerFirebaseBackground();
  MediaKit.ensureInitialized();
  // Magnup itself (karar 0049), the bundled fonts (SIL OFL), the glyph font and the chess
  // pieces: all on the licenses page next to the packages.
  LicenseRegistry.addLicense(() async* {
    yield const LicenseEntryWithLineBreaks(['Magnup'], magnupLicenseNotice);
    yield LicenseEntryWithLineBreaks(['MagnupGlyphs (DejaVu Sans)'], await rootBundle.loadString('assets/fonts/MagnupGlyphs-LICENSE.txt'));
    yield LicenseEntryWithLineBreaks([l10n.licenseChessPieces], await rootBundle.loadString('assets/chess/LICENSE.txt'));
  });
  LicenseRegistry.addLicense(() async* {
    for (final (name, file) in const [
      ('Manrope', 'Manrope-OFL.txt'),
      ('Inter', 'Inter-OFL.txt'),
      ('JetBrains Mono', 'JetBrainsMono-OFL.txt'),
    ]) {
      yield LicenseEntryWithLineBreaks([name], await rootBundle.loadString('assets/fonts/$file'));
    }
  });
  final state = AppState();
  state.openTableHook = (accountId, id) {
    final ctx = appNavigatorKey.currentContext;
    if (ctx != null) openGame(ctx, accountId, id);
  };
  state.start();
  runApp(MagnupApp(state: state));
  WidgetsBinding.instance.addPostFrameCallback((_) => plat.removeSplash());
}

class MagnupApp extends StatefulWidget {
  const MagnupApp({super.key, required this.state});

  final AppState state;

  @override
  State<MagnupApp> createState() => _MagnupAppState();
}

class _MagnupAppState extends State<MagnupApp> with WidgetsBindingObserver {
  AppState get state => widget.state;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  /// Notifications only appear when the window is not in front.
  @override
  void didChangeAppLifecycleState(AppLifecycleState s) {
    state.setActive(s == AppLifecycleState.resumed);
    // "inactive" is also a pulled-down notification shade or a system dialog: only a
    // really hidden app counts as gone for the call's pictures.
    if (s != AppLifecycleState.inactive) state.setVisible(s == AppLifecycleState.resumed);
  }

  /// 4.2: the theme may follow the system's light/dark mode.
  @override
  void didChangePlatformBrightness() {
    state.setSystemBrightness(WidgetsBinding.instance.platformDispatcher.platformBrightness);
  }

  int _themeSeen = 0;

  /// Repaints every widget (including const ones) after a theme change, keeping their state.
  void _rebuildAll(BuildContext context) {
    void visit(Element e) {
      e.markNeedsBuild();
      e.visitChildren(visit);
    }

    (context as Element).visitChildren(visit);
  }

  void _repaintSoon() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _rebuildAll(context);
    });
  }

  @override
  Widget build(BuildContext context) {
    return AppScope(
      state: state,
      child: ListenableBuilder(
        listenable: state,
        builder: (context, _) {
          if (state.themeSerial != _themeSeen) {
            _themeSeen = state.themeSerial;
            _repaintSoon();
          }
          return MaterialApp(
            // On the web the tab shows the server's name (karar 0046).
            // The browser tab: the server's name, with the private messages and mentions
            // waiting in front ("(3) Server · Magnup").
            title: plat.isWeb ? webTabTitle(state) : 'Magnup',
            debugShowCheckedModeBanner: false,
            // The device's language unless one is chosen in Settings; English when the
            // app does not have it (docs/COK-DIL.md §6). Flutter's own texts (tooltips,
            // the date picker, copy/paste menus) follow.
            locale: state.localeTag == null ? null : Locale(state.localeTag!),
            supportedLocales: L10n.supported,
            localeListResolutionCallback: (wanted, _) => L10n.resolveList(wanted),
            localizationsDelegates: const [AppLocalizations.delegate, ...GlobalMaterialLocalizations.delegates],
            theme: magnupTheme(fontFamily: state.fontFamily),
            navigatorKey: appNavigatorKey,
            navigatorObservers: _observers,
            home: const _Root(),
            // Toasts float above every screen and dialog.
            builder: (context, child) {
              // The global texts follow the resolved language; a change repaints everything
              // (widgets read `l10n` without depending on the context).
              if (L10n.set(Localizations.localeOf(context))) {
                _repaintSoon();
                WidgetsBinding.instance.addPostFrameCallback((_) => state.localeApplied());
              }
              // The app's text size multiplies the system's (accessibility settings stay
              // in force), within limits the layouts were checked with.
              final mq = MediaQuery.of(context);
              final scale = (mq.textScaler.scale(16) / 16 * state.textScale).clamp(AppState.minTextScale, 2.0);
              return MediaQuery(
              data: mq.copyWith(textScaler: TextScaler.linear(scale)),
              // Toasts sit above the Navigator, so they get their own Overlay
              // (tooltips and menus inside them need one).
              child: _RootOverlay(
                // Mouse side buttons for push to talk (karar 0039).
                child: Listener(
                  behavior: HitTestBehavior.translucent,
                  onPointerDown: (e) {
                    if (e.buttons & kBackMouseButton != 0) state.voice.pttMouse('mouse4', true);
                    if (e.buttons & kForwardMouseButton != 0) state.voice.pttMouse('mouse5', true);
                  },
                  onPointerUp: (e) {
                    state.voice.pttMouse('mouse4', false);
                    state.voice.pttMouse('mouse5', false);
                  },
                  child: Stack(children: [
                  EffectsLayer(child: child ?? const SizedBox.shrink()),
                  const ToastLayer(),
                  const GameAlertLayer(),
                  const CallLayer(),
                  const PipLayer(),
                ]),
                ),
              ),
            );
            },
          );
        },
      ),
    );
  }
}

/// One list for every build (the Navigator re-attaches observers when the list changes).
final _observers = <NavigatorObserver>[appRoutes];

class _Root extends StatelessWidget {
  const _Root();

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    if (app.startupError != null) {
      return Scaffold(
        body: Center(
          child: Padding(
            padding: const EdgeInsets.all(32),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(Icons.error_outline, size: 48, color: MagnupColors.danger),
                const SizedBox(height: 16),
                Text(l10n.startupFailed, style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w600)),
                const SizedBox(height: 8),
                SelectableText(app.startupError!, style: TextStyle(color: MagnupColors.muted)),
              ],
            ),
          ),
        ),
      );
    }
    if (!app.ready) {
      return const Scaffold(body: Center(child: CircularProgressIndicator()));
    }
    if (app.showOnboarding) return const OnboardingPage();
    return const HomePage();
  }
}

/// An Overlay around the whole app, above the Navigator's own one.
class _RootOverlay extends StatefulWidget {
  const _RootOverlay({required this.child});
  final Widget child;

  @override
  State<_RootOverlay> createState() => _RootOverlayState();
}

class _RootOverlayState extends State<_RootOverlay> {
  late final OverlayEntry _entry = OverlayEntry(builder: (_) => widget.child);

  @override
  void didUpdateWidget(_RootOverlay old) {
    super.didUpdateWidget(old);
    _entry.markNeedsBuild();
  }

  @override
  Widget build(BuildContext context) => Overlay(initialEntries: [_entry]);
}

/// Shown first on the licenses page (karar 0049, LISANSLAR.md).
const magnupLicenseNotice = '''Copyright (C) 2026 Magnec ve Ümit Altun / Magnec and Ümit Altun

Magnup özgür yazılımdır: GNU Affero Genel Kamu Lisansı'nın (AGPL) 3. ya da (isterseniz) daha sonraki bir sürümünün şartlarıyla dağıtabilir ve değiştirebilirsiniz. Hiçbir garanti verilmez. Bot ve oyun SDK'ları MIT, protokol ve belgeler CC BY 4.0 lisanslıdır. "Magnup" adı ve logosu Magnec'in tescilli markasıdır; tüm hakları saklıdır. / "Magnup" and its logo are registered trademarks of Magnec; all rights reserved.

This program is free software: you can redistribute it and/or modify it under the terms of the GNU Affero General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU Affero General Public License for more details: https://www.gnu.org/licenses/agpl-3.0.html

Additional permission under GNU AGPL version 3 section 7: If you modify this Program, or any covered work, by linking or combining it with Google Play services, Firebase Cloud Messaging or Google ML Kit (or modified versions of those libraries), containing parts covered by the terms of their respective licenses, the licensors of this Program grant you additional permission to convey the resulting work. Corresponding Source for a non-source form of such a combination shall not include the source code for the parts of those libraries used as well as that of the covered work.

Kaynak kodu / Source code: https://github.com/Magnec/magnup''';

/// The tab's title on the web (4.2.3: the unread count in front).
String webTabTitle(AppState state) {
  final base = (state.current?.isMagnup ?? false) ? '${state.current!.title} · Magnup' : 'Magnup';
  final n = state.attentionCount;
  return n > 0 ? '(${n > 99 ? '99+' : n}) $base' : base;
}
