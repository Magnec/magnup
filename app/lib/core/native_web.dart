// The web app's core (karar 0039). On the desktop the Rust core (crates/magnup-core)
// carries traffic; a browser cannot load it, and cannot open the TCP connections IRC
// needs, so here a small Dart version speaks `magnup/1` over a WebSocket. It answers
// the same commands and queues the same events as the Rust core, so the rest of the app
// does not know the difference. Only Magnup servers; IRC networks need the desktop app.

import 'dart:async';
import 'dart:convert';
import 'dart:js_interop';
import 'dart:math';

import 'package:web/web.dart' as web;

import 'plat/plat.dart' as plat;
import '../l10n/l10n.dart';
import 'web_input.dart';

/// The app's version as the web build reports it (Settings → About, `hello.client`).
/// package-server.sh passes the real one (`--dart-define=MAGNUP_VERSION=…` from Cargo.toml);
/// the default must equal pubspec.yaml's version — test/version_test.dart checks it, so a
/// release can no longer ship with a stale number (4.2.x web builds said 4.1.0).
const _version = String.fromEnvironment('MAGNUP_VERSION', defaultValue: '5.2.0');

class _Account {
  _Account(this.id, this.name, this.server, this.username, this.autoconnect, this.ignore);
  final String id;
  String name;
  String server;
  String username;
  bool autoconnect;
  List<String> ignore;

  Map<String, dynamic> toJson() => {
        'id': id,
        'name': name,
        'kind': {
          'type': 'Magnup',
          'config': {'server': server, 'username': username},
        },
        'autoconnect': autoconnect,
        'ignore': ignore,
      };

  static _Account fromJson(Map<String, dynamic> j) {
    final cfg = (j['kind'] as Map<String, dynamic>)['config'] as Map<String, dynamic>;
    return _Account(j['id'] as String, j['name'] as String? ?? '', cfg['server'] as String? ?? '', cfg['username'] as String? ?? '',
        j['autoconnect'] as bool? ?? true, (j['ignore'] as List<dynamic>? ?? []).cast<String>());
  }
}

/// One server connection with reconnects, like `magnup.rs`'s `supervise`.
class _Conn {
  _Conn(this.core, this.acc, this.token);
  final NativeCore core;
  final _Account acc;
  String? token;
  web.WebSocket? _ws;
  bool _stopped = false;
  int _backoff = 2;
  int _next = 0;
  final Map<int, (int?, String)> _pending = {};
  final List<String> _queue = [];
  Timer? _idle;
  DateTime _started = DateTime.now();
  bool _opened = false;

  void start() {
    _stopped = false;
    _open();
  }

  void stop() {
    _stopped = true;
    _idle?.cancel();
    _heartbeat?.cancel();
    _ws?.close();
    _ws = null;
    _failPending();
    core._status(acc.id, {'status': 'Disconnected'});
  }

  String get _url {
    var s = acc.server.trim();
    while (s.endsWith('/')) {
      s = s.substring(0, s.length - 1);
    }
    if (s.startsWith('https://')) return 'wss://${s.substring(8)}/ws';
    if (s.startsWith('http://')) return 'ws://${s.substring(7)}/ws';
    return 'wss://$s/ws';
  }

  void _open() {
    core._status(acc.id, {'status': 'Connecting'});
    _started = DateTime.now();
    final ws = web.WebSocket(_url);
    _ws = ws;
    _opened = false;
    ws.onopen = ((web.Event _) {
      _opened = true;
      // The connection log (4.2): a browser does not tell the address it reached nor the
      // TLS version and cipher it chose, only whether the address is wss://.
      core._magnup(acc.id, {
        'type': 'Server',
        'ev': 'client.connected',
        'd': {'host': Uri.tryParse(_url)?.host ?? acc.server, 'address': _url, 'tls': null, 'web': true, 'secure': _url.startsWith('wss://')},
      });
      // The app's language: the server builds its texts in it (docs/COK-DIL.md §4).
      _send(null, 'hello', {'protocol': 'magnup/1', 'client': 'Magnup Web $_version', 'locale': L10n.tag});
      if (token != null) _send(null, 'auth.resume', {'token': token, 'locale': L10n.tag});
      for (final f in _queue) {
        ws.send(f.toJS);
      }
      _queue.clear();
      _touch();
      _startHeartbeat();
    }).toJS;
    ws.onmessage = ((web.MessageEvent e) {
      _touch();
      final data = e.data;
      if (!data.isA<JSString>()) return;
      _frame(jsonDecode((data as JSString).toDart) as Map<String, dynamic>);
    }).toJS;
    ws.onclose = ((web.CloseEvent e) {
      if (!_stopped) {
        // A socket that never opened: the browser hides why (no address, refused,
        // certificate); one that was open was closed by the server or the network.
        final reason = e.reason.isNotEmpty ? e.reason : (e.code == 1006 ? '' : '${e.code}');
        core._magnup(acc.id, {'type': 'Server', 'ev': 'client.error', 'd': {'kind': _opened ? 'closed' : 'network', 'message': reason}});
      }
      _closed();
    }).toJS;
  }

  void _touch() {
    _idle?.cancel();
    // Browsers answer the server's WebSocket pings themselves and never show them to
    // the page, so a quiet room looked dead here. We send our own `ping` every 25 s
    // (any answer counts, even "unknown method" from an older server) and give up
    // after 75 s of silence.
    _idle = Timer(const Duration(seconds: 75), () => _ws?.close());
  }

  Timer? _heartbeat;
  DateTime? _pingSent;
  void _startHeartbeat() {
    _heartbeat?.cancel();
    void beat() {
      final ws = _ws;
      if (ws == null || ws.readyState != 1) return;
      _pingSent = DateTime.now();
      ws.send(jsonEncode({'id': 0, 'm': 'ping'}).toJS);
    }

    beat();
    _heartbeat = Timer.periodic(const Duration(seconds: 20), (_) => beat());
  }

  void _closed() {
    _idle?.cancel();
    _heartbeat?.cancel();
    _ws = null;
    _failPending();
    if (_stopped) return;
    if (DateTime.now().difference(_started).inSeconds > 60) _backoff = 2;
    core._status(acc.id, {'status': 'Reconnecting', 'in_secs': _backoff});
    Timer(Duration(seconds: _backoff), () {
      if (!_stopped) _open();
    });
    _backoff = min(_backoff * 2, 60);
  }

  void _failPending() {
    for (final p in _pending.values) {
      if (p.$1 != null) core._magnup(acc.id, {'type': 'Reply', 'req': p.$1, 'ok': false, 'r': null, 'err': {'code': 'offline', 'msg': l10n.connLost}});
    }
    _pending.clear();
  }

  void _send(int? req, String m, Map<String, dynamic> p) {
    _next++;
    _pending[_next] = (req, m);
    final f = jsonEncode({'id': _next, 'm': m, 'p': p});
    final ws = _ws;
    if (ws != null && ws.readyState == web.WebSocket.OPEN) {
      ws.send(f.toJS);
    } else {
      _queue.add(f);
    }
  }

  void request(int req, String m, Map<String, dynamic> p) => _send(req, m, p);

  void _frame(Map<String, dynamic> v) {
    final ev = v['ev'];
    if (ev is String) {
      core._magnup(acc.id, {'type': 'Server', 'ev': ev, 'd': v['d']});
      return;
    }
    final re = v['re'];
    if (re is! num) return;
    // Our heartbeat's answer: its round trip is the signal quality.
    if (re == 0) {
      final t = _pingSent;
      _pingSent = null;
      if (t != null) {
        core._magnup(acc.id, {'type': 'Server', 'ev': 'client.latency', 'd': {'ms': DateTime.now().difference(t).inMilliseconds}});
      }
      return;
    }
    final p = _pending.remove(re.toInt());
    if (p == null) return;
    final ok = v['ok'] == true;
    final r = v['r'];
    final err = v['err'];
    switch (p.$2) {
      case 'hello' when ok:
        core._magnup(acc.id, {'type': 'Server', 'ev': 'hello', 'd': r});
        if (token == null) core._magnup(acc.id, {'type': 'AuthRequired', 'reason': 'login'});
      case 'hello':
        core._magnup(acc.id, {'type': 'Server', 'ev': 'client.error', 'd': {'kind': 'version', 'message': (err as Map?)?['msg'] ?? ''}});
      case 'auth.resume':
        if (ok) {
          core._status(acc.id, {'status': 'Connected'});
        } else if ((err as Map?)?['code'] == 'unauthorized') {
          token = null;
          core._magnup(acc.id, {'type': 'Token', 'token': null});
          core._magnup(acc.id, {'type': 'AuthRequired', 'reason': err?['msg'] ?? ''});
        } else {
          core._magnup(acc.id, {'type': 'Server', 'ev': 'client.error', 'd': {'kind': 'auth', 'message': err?['msg'] ?? ''}});
        }
      // A guest who still waits to be let in is not logged in yet (5.2).
      case 'auth.guest' when ok && (r as Map?)?['waiting'] == true:
        break;
      case 'auth.verify' || 'auth.login' || 'auth.register' || 'auth.guest' when ok:
        final t = (r as Map?)?['token'] as String?;
        if (t != null) {
          token = t;
          final u = (r?['user'] as Map?)?['username'] as String?;
          if (u != null) {
            acc.username = u;
            core._save();
          }
          core._magnup(acc.id, {'type': 'Token', 'token': t});
          core._status(acc.id, {'status': 'Connected'});
        }
      case 'auth.logout' when ok:
        token = null;
        core._magnup(acc.id, {'type': 'Token', 'token': null});
        core._magnup(acc.id, {'type': 'AuthRequired', 'reason': 'logout'});
    }
    if (p.$1 != null) core._magnup(acc.id, {'type': 'Reply', 'req': p.$1, 'ok': ok, 'r': r, 'err': err});
  }

  /// Uploads over HTTPS like the desktop app: `/api/upload` or `/api/avatar`.
  Future<void> upload(int req, String path, String kind) async {
    Map<String, dynamic> reply(bool ok, Object? r, Object? err) => {'type': 'Reply', 'req': req, 'ok': ok, 'r': r, 'err': err};
    try {
      final bytes = await plat.readBytes(path);
      final name = path.split('/').last;
      final url = '${acc.server.replaceAll(RegExp(r'/+$'), '')}/api/${kind.startsWith('support:') ? 'support/files/${kind.substring(8)}' : (kind == 'avatar' ? 'avatar' : 'upload')}';
      final headers = web.Headers()
        ..set('Authorization', 'Bearer ${token ?? ''}')
        ..set('Content-Type', _mime(name))
        ..set('X-Filename', Uri.encodeComponent(name));
      final resp = await web.window.fetch(url.toJS, web.RequestInit(method: 'POST', headers: headers, body: bytes.toJS)).toDart;
      final text = (await resp.text().toDart).toDart;
      final body = text.isEmpty ? <String, dynamic>{} : jsonDecode(text) as Map<String, dynamic>;
      if (resp.ok) {
        core._magnup(acc.id, reply(true, body, null));
      } else {
        core._magnup(acc.id, reply(false, null, {'code': 'upload', 'msg': (body['err'] is Map ? (body['err'] as Map)['msg'] : null) ?? body['error'] ?? l10n.uploadFailedStatus(resp.status)}));
      }
    } catch (e) {
      core._magnup(acc.id, reply(false, null, {'code': 'upload', 'msg': l10n.uploadFailedErr(e)}));
    }
  }

  static String _mime(String name) {
    final ext = name.contains('.') ? name.split('.').last.toLowerCase() : '';
    return switch (ext) {
      'png' => 'image/png',
      'jpg' || 'jpeg' => 'image/jpeg',
      'gif' => 'image/gif',
      'webp' => 'image/webp',
      'mp4' => 'video/mp4',
      'webm' => 'video/webm',
      'mp3' => 'audio/mpeg',
      'ogg' || 'opus' => 'audio/ogg',
      'wav' => 'audio/wav',
      'pdf' => 'application/pdf',
      'txt' || 'md' || 'log' => 'text/plain',
      'zip' => 'application/zip',
      _ => 'application/octet-stream',
    };
  }
}

class NativeCore {
  NativeCore._();

  static NativeCore load() => NativeCore._();

  final List<_Account> _accounts = [];
  final Map<String, _Conn> _conns = {};
  final List<Map<String, dynamic>> _events = [];

  /// Always a fresh start in a browser tab.
  bool wasRunning = false;

  bool init(String dataDir) {
    final raw = plat.readText('accounts.json');
    if (raw != null) {
      for (final a in (jsonDecode(raw) as List<dynamic>)) {
        _accounts.add(_Account.fromJson(a as Map<String, dynamic>));
      }
    }
    return true;
  }

  void _save() => plat.writeText('accounts.json', jsonEncode([for (final a in _accounts) a.toJson()]));

  /// Called when an event is queued (4.2.3). A background tab slows the app's 50 ms poll
  /// timer down to once a second, and after five minutes to once a minute (Chrome's
  /// intensive throttling): a call then rang unseen for most of its 45 s. The socket's own
  /// events are not slowed down, so the app drains the queue right after each one.
  void Function()? onEvent;

  void _push(Map<String, dynamic> e) {
    _events.add(e);
    onEvent?.call();
  }

  void _status(String id, Map<String, dynamic> s) => _push({'account': id, 'kind': {'source': 'Status', ...s}});
  void _magnup(String id, Map<String, dynamic> m) => _push({'account': id, 'kind': {'source': 'Magnup', ...m}});
  void _notice(String id, String buffer, String text) => _push({'account': id, 'kind': {'source': 'Notice', 'buffer': buffer, 'text': text, 'error': true}});

  _Account? _acc(Object? id) => _accounts.where((a) => a.id == id).firstOrNull;

  static String _uuid() {
    final r = Random.secure();
    String h(int n) => List.generate(n, (_) => r.nextInt(16).toRadixString(16)).join();
    return '${h(8)}-${h(4)}-4${h(3)}-${(8 + r.nextInt(4)).toRadixString(16)}${h(3)}-${h(12)}';
  }

  Map<String, dynamic> call(Map<String, dynamic> c) {
    final id = c['id'];
    switch (c['cmd']) {
      case 'version':
        return {'ok': true, 'version': _version};
      case 'settings':
        return {'ok': true, 'history_enabled': false};
      // The web client sends `locale` itself in `hello` (magnup_web).
      case 'set_locale':
        return {'ok': true};
      case 'set_history' || 'history_delete' || 'wipe':
        if (c['cmd'] == 'wipe') {
          _accounts.clear();
          _save();
        }
        return {'ok': true};
      case 'history' || 'history_buffers':
        return {'ok': true, 'lines': [], 'buffers': []};
      case 'list_accounts':
        return {'ok': true, 'accounts': [for (final a in _accounts) a.toJson()]};
      case 'add_magnup_account':
        final cfg = c['config'] as Map<String, dynamic>;
        final a = _Account(_uuid(), c['name'] as String? ?? '', cfg['server'] as String, cfg['username'] as String? ?? '', c['autoconnect'] as bool? ?? true, []);
        _accounts.add(a);
        _save();
        return {'ok': true, 'id': a.id};
      case 'update_magnup_account':
        final a = _acc(id);
        if (a == null) return {'ok': false, 'error': l10n.webNoAccount};
        final cfg = c['config'] as Map<String, dynamic>;
        a
          ..name = c['name'] as String? ?? a.name
          ..server = cfg['server'] as String? ?? a.server
          ..username = cfg['username'] as String? ?? a.username
          ..autoconnect = c['autoconnect'] as bool? ?? a.autoconnect;
        _save();
        return {'ok': true};
      case 'add_irc_account' || 'update_irc_account':
        return {'ok': false, 'error': l10n.webNoIrc};
      case 'remove_account':
        _conns.remove(id)?.stop();
        _accounts.removeWhere((a) => a.id == id);
        _save();
        return {'ok': true};
      case 'connect':
        final a = _acc(id);
        if (a == null) return {'ok': false, 'error': l10n.webNoAccount};
        _conns.remove(id)?.stop();
        final conn = _Conn(this, a, c['token'] as String?);
        _conns[a.id] = conn;
        conn.start();
        return {'ok': true};
      case 'disconnect':
        _conns.remove(id)?.stop();
        return {'ok': true};
      case 'magnup_request':
        final conn = _conns[id];
        final req = (c['req'] as num).toInt();
        if (conn == null) {
          _magnup('$id', {'type': 'Reply', 'req': req, 'ok': false, 'r': null, 'err': {'code': 'offline', 'msg': l10n.commonNotConnectedShort}});
        } else {
          conn.request(req, c['m'] as String, (c['p'] as Map<String, dynamic>?) ?? {});
        }
        return {'ok': true};
      case 'magnup_upload':
        final conn = _conns[id];
        final req = (c['req'] as num).toInt();
        if (conn == null) {
          _magnup('$id', {'type': 'Reply', 'req': req, 'ok': false, 'r': null, 'err': {'code': 'offline', 'msg': l10n.commonNotConnectedShort}});
        } else {
          conn.upload(req, c['path'] as String, c['kind'] as String? ?? 'file');
        }
        return {'ok': true};
      case 'parse_input':
        return {'ok': true, 'input': parseInput(c['line'] as String? ?? '', c['buffer'] as String? ?? '')};
      case 'ignore' || 'unignore':
        final a = _acc(id);
        if (a == null) return {'ok': false};
        final mask = c['mask'] as String? ?? '';
        if (c['cmd'] == 'ignore') {
          if (!a.ignore.contains(mask)) a.ignore.add(mask);
        } else {
          a.ignore.remove(mask);
        }
        _save();
        return {'ok': true};
      case 'input' || 'typing' || 'react' || 'reply' || 'nudge' || 'wink':
        // IRC-only commands; Magnup windows never send these here.
        _notice('$id', '', l10n.webIrcOnly);
        return {'ok': false};
    }
    return {'ok': false, 'error': l10n.webUnknownCmd(c['cmd'])};
  }

  List<dynamic> poll() {
    if (_events.isEmpty) return const [];
    final out = List<dynamic>.of(_events);
    _events.clear();
    return out;
  }
}
