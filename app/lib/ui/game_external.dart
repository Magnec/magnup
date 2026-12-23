// A game made by someone else (karar 0043, docs/OYUN-API.md). Its page comes from the
// developer's own address and talks to this server with a one-table ticket. The web app
// shows it inside the window (an iframe); the Android, Linux and Windows apps show it
// inside the game screen in a WebView (karar 0047, 0050 §E: Android's WebView, WebKitGTK
// on Linux, WebView2 on Windows (karar 0058), all through `webview_all`). "Tarayıcıda aç" is always there as a way out.

import 'package:flutter/material.dart';
import 'package:webview_all/webview_all.dart';

import '../core/links.dart';
import '../core/app_state.dart';
import '../core/game_page.dart';
import '../core/plat/plat.dart' as plat;
import 'game_kit.dart' show GameMat;
import 'game_screen.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

class ExternalGame extends StatefulWidget {
  const ExternalGame({super.key, required this.accountId, required this.t, this.covered = false});
  final String accountId;
  final Map<String, dynamic> t;

  /// Something of Flutter's lies over the game area (the result curtain).
  final bool covered;

  @override
  State<ExternalGame> createState() => _ExternalGameState();
}

class _ExternalGameState extends State<ExternalGame> {
  String? _url, _err;
  bool _loading = false;

  /// The game page shows inside the app here (the web app: in an iframe).
  static bool get _inside => plat.isWeb || plat.isAndroid || plat.isLinux || plat.isWindows;

  String? get _ui => ((widget.t['external'] as Map?)?['ui']) as String?;

  @override
  void initState() {
    super.initState();
    if (_inside && _ui != null && gamePageAllowed(_ui!)) WidgetsBinding.instance.addPostFrameCallback((_) => _ticket());
  }

  Future<String?> _ticket() async {
    final ui = _ui;
    if (ui == null || !mounted) return null;
    setState(() => _loading = true);
    final app = appOf(context);
    final rep = await app.mreq(widget.accountId, 'game.ticket', {'id': widget.t['id']});
    if (!mounted) return null;
    setState(() => _loading = false);
    if (!rep.ok) {
      setState(() => _err = rep.message);
      return null;
    }
    final url = gamePageUrl(ui, rep.r);
    setState(() => _url = url);
    return url;
  }

  Future<void> _openOutside() async {
    final url = await _ticket();
    if (url != null) await openWebUrl(url);
  }

  @override
  Widget build(BuildContext context) {
    final ui = _ui;
    if (ui == null) return Center(child: Text(l10n.extNoPage));
    if (!gamePageAllowed(ui)) {
      return Center(child: Padding(padding: const EdgeInsets.all(24), child: Text(l10n.extInsecure, textAlign: TextAlign.center)));
    }
    if (_err != null) return Center(child: Text(_err!, style: TextStyle(color: MagnupColors.danger)));
    if (plat.isWeb) {
      if (_url == null) return const Center(child: CircularProgressIndicator());
      return plat.gameFrame(_url!) ?? const SizedBox.shrink();
    }
    if (_inside) {
      if (_url == null) return const Center(child: CircularProgressIndicator());
      return _InAppGame(
        key: ValueKey(_url),
        url: _url!,
        covered: widget.covered,
        onRetry: () async {
          setState(() => _url = null);
          await _ticket();
        },
      );
    }
    final host = Uri.tryParse(ui)?.host ?? '';
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          Icon(Icons.extension_outlined, size: 56, color: MagnupColors.accent),
          const SizedBox(height: 12),
          Text(l10n.extInBrowser, style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w700)),
          const SizedBox(height: 6),
          Text(l10n.extHostNote(host),
              textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)),
          const SizedBox(height: 16),
          FilledButton.icon(
            onPressed: _loading ? null : _openOutside,
            icon: const Icon(Icons.open_in_new),
            label: Text(l10n.extOpenGame),
          ),
        ]),
      ),
    );
  }
}

/// The game page in a WebView (Android's WebView, WebKitGTK on Linux). The ticket travels
/// in the address's fragment, as in the browser, so magnup-oyun.js works unchanged. Only
/// the page's own origin loads in the view; links to other sites open in the browser.
class _InAppGame extends StatefulWidget {
  const _InAppGame({super.key, required this.url, required this.onRetry, this.covered = false});
  final String url;
  final bool covered;
  final Future<void> Function() onRetry;

  @override
  State<_InAppGame> createState() => _InAppGameState();
}

class _InAppGameState extends State<_InAppGame> {
  WebViewController? _c;
  int _progress = 0;
  String? _error;

  /// A link to another site the page asked for: shown in a bar, opened only by a tap.
  /// Never opened by itself: on Linux every frame looks like the main one, and a page that
  /// keeps redirecting must not be able to fill the browser with tabs.
  Uri? _wantsOut;
  bool _canGoBack = false;

  late final Uri _home = Uri.parse(widget.url);

  @override
  void initState() {
    super.initState();
    try {
      _c = WebViewController()
        ..setJavaScriptMode(JavaScriptMode.unrestricted)
        ..setBackgroundColor(const Color(0xFF0E0A07))
        ..setNavigationDelegate(NavigationDelegate(
          onProgress: (p) => mounted ? setState(() => _progress = p) : null,
          onPageStarted: (_) => mounted ? setState(() => _error = null) : null,
          onPageFinished: (_) => _updateBack(),
          onWebResourceError: (e) {
            if (e.isForMainFrame != false && mounted) setState(() => _error = e.description);
          },
          onNavigationRequest: (r) {
            switch (gameNavigation(_home, r.url, mainFrame: r.isMainFrame)) {
              case GameNav.stay:
                return NavigationDecision.navigate;
              case GameNav.browser:
                final u = Uri.tryParse(r.url);
                if (u != null && mounted && u != _wantsOut) setState(() => _wantsOut = u);
                return NavigationDecision.prevent;
              case GameNav.block:
                return NavigationDecision.prevent;
            }
          },
        ))
        ..loadRequest(_home);
    } catch (e) {
      // No WebView on this system (e.g. WebKitGTK missing): the browser stays.
      _c = null;
      _error = l10n.extNoWebview;
    }
  }

  Future<void> _updateBack() async {
    final c = _c;
    if (c == null) return;
    final b = await c.canGoBack().catchError((_) => false);
    if (mounted && b != _canGoBack) setState(() => _canGoBack = b);
  }

  void _outside() => openWebUrl(widget.url);

  @override
  Widget build(BuildContext context) {
    if (_error != null || _c == null) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Icon(Icons.wifi_off_rounded, size: 48, color: MagnupColors.muted),
            const SizedBox(height: 12),
            Text(l10n.extPageFailed, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w700)),
            const SizedBox(height: 6),
            Text(_error ?? '', textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.muted)),
            const SizedBox(height: 16),
            Wrap(spacing: 10, runSpacing: 8, alignment: WrapAlignment.center, children: [
              if (_c != null) FilledButton.icon(onPressed: widget.onRetry, icon: const Icon(Icons.refresh_rounded), label: Text(l10n.commonRetry)),
              OutlinedButton.icon(onPressed: _outside, icon: const Icon(Icons.open_in_new), label: Text(l10n.commonOpenInBrowser)),
            ]),
          ]),
        ),
      );
    }
    // On Linux the view is a native window piece drawn above Flutter: while a dialog or a
    // menu is open over the game screen it would cover it, so it steps aside meanwhile.
    final covered = plat.isLinux && (widget.covered || !(ModalRoute.of(context)?.isCurrent ?? true));
    final out = _wantsOut;
    return Column(children: [
      _bar(),
      if (out != null)
        Material(
          color: MagnupColors.panel2,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(12, 4, 4, 4),
            child: Row(children: [
              Icon(Icons.link_rounded, size: 16, color: MagnupColors.muted),
              const SizedBox(width: 8),
              Expanded(child: Text(l10n.extWantsOut(out.host), overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12.5))),
              TextButton(
                onPressed: () {
                  openWebUrl(out.toString());
                  setState(() => _wantsOut = null);
                },
                child: Text(l10n.commonOpenInBrowser),
              ),
              IconButton(tooltip: l10n.commonClose, iconSize: 18, onPressed: () => setState(() => _wantsOut = null), icon: const Icon(Icons.close_rounded)),
            ]),
          ),
        ),
      Expanded(
        child: Stack(children: [
          Positioned.fill(child: covered ? const ColoredBox(color: Color(0xFF0E0A07)) : WebViewWidget(controller: _c!)),
          if (_progress < 100) Positioned(left: 0, right: 0, top: 0, child: LinearProgressIndicator(value: _progress / 100, minHeight: 2)),
        ]),
      ),
    ]);
  }

  /// The page's own address and a few buttons: back (inside the page), reload, browser.
  Widget _bar() {
    final muted = GameMat.textOnRoom.withValues(alpha: 0.75);
    // Touch: 44 px targets; mouse: a slimmer bar.
    final density = plat.isAndroid ? VisualDensity.standard : VisualDensity.compact;
    return Container(
      height: plat.isAndroid ? 46 : 36,
      padding: const EdgeInsets.symmetric(horizontal: 4),
      color: const Color(0x33000000),
      child: Row(children: [
        IconButton(
          tooltip: l10n.extBack,
          visualDensity: density,
          iconSize: 18,
          color: muted,
          onPressed: _canGoBack ? () => _c!.goBack().then((_) => _updateBack()) : null,
          icon: const Icon(Icons.arrow_back_rounded),
        ),
        if (_home.scheme == 'https') Icon(Icons.lock_rounded, size: 13, color: muted),
        const SizedBox(width: 4),
        Expanded(child: Text(_home.host, overflow: TextOverflow.ellipsis, style: TextStyle(color: muted, fontSize: 12.5))),
        IconButton(tooltip: l10n.commonRefresh, visualDensity: density, iconSize: 18, color: muted, onPressed: () => _c!.reload(), icon: const Icon(Icons.refresh_rounded)),
        IconButton(tooltip: l10n.commonOpenInBrowser, visualDensity: density, iconSize: 18, color: muted, onPressed: _outside, icon: const Icon(Icons.open_in_new_rounded)),
      ]),
    );
  }
}
