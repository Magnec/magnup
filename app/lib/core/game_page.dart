// The rules for a game made by someone else (karar 0043, docs/OYUN-API.md) when its page
// opens inside the app (Android, Linux; karar 0050 §E). Kept apart from the widgets so
// they can be tested.

/// Whether `ui` may be opened at all: https, or http on this computer (the server's
/// development mode accepts `http://127.0.0.1:PORT/` pages, see OYUN-API.md §5).
bool gamePageAllowed(String ui) {
  final u = Uri.tryParse(ui);
  if (u == null || u.host.isEmpty || u.userInfo.isNotEmpty) return false;
  if (u.scheme == 'https') return true;
  return u.scheme == 'http' && _loopback(u.host);
}

bool _loopback(String host) => host == '127.0.0.1' || host == 'localhost' || host == '::1' || host == '[::1]';

/// The page's address with the table's ticket in the fragment: the fragment never goes to
/// the game's server, as in the browser, so magnup-oyun.js works unchanged.
String gamePageUrl(String ui, Map<String, dynamic> r) {
  final frag = 'ticket=${Uri.encodeComponent('${r['ticket']}')}&server=${Uri.encodeComponent('${r['server']}')}'
      '&ws=${Uri.encodeComponent('${r['ws']}')}&id=${r['id']}';
  return '${ui.split('#').first}#$frag';
}

/// What the in-app view does with a navigation.
enum GameNav {
  /// Load it in the view.
  stay,

  /// Open it in the browser instead (a link to another site).
  browser,

  /// Neither (a scheme that has no business here, e.g. `javascript:` or `file:`).
  block,
}

/// `home` is the game page; `target` where the page wants to go. Only the page's own
/// origin (scheme, host and port) loads in the main frame; links to other sites open in
/// the browser. Frames inside the page (its own content, like in any browser) are left
/// alone, but never with local files.
GameNav gameNavigation(Uri home, String target, {bool mainFrame = true}) {
  final u = Uri.tryParse(target);
  if (u == null) return GameNav.block;
  switch (u.scheme) {
    case 'about':
      return target == 'about:blank' || target == 'about:srcdoc' ? GameNav.stay : GameNav.block;
    case 'data':
    case 'blob':
      // Made by the page itself (pictures, sounds, workers).
      return GameNav.stay;
    case 'http':
    case 'https':
      if (!mainFrame) return GameNav.stay;
      return sameOrigin(home, u) ? GameNav.stay : GameNav.browser;
    case 'mailto':
    case 'tel':
      return mainFrame ? GameNav.browser : GameNav.block;
    default:
      return GameNav.block;
  }
}

/// Same scheme, host and port.
bool sameOrigin(Uri a, Uri b) => a.scheme == b.scheme && a.host.toLowerCase() == b.host.toLowerCase() && _port(a) == _port(b);

int _port(Uri u) => u.hasPort ? u.port : (u.scheme == 'https' ? 443 : 80);
