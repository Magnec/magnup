// Web: settings and small files in the browser's localStorage; no environment, no files.

import 'dart:convert';
import 'dart:js_interop';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';
import 'package:web/web.dart' as web;

import '../net_limits.dart';

const bool isWeb = true;

/// A phone or tablet browser: no screen sharing there (browsers do not offer it).
final bool isMobileWeb = RegExp(r'Android|iPhone|iPad|iPod|Mobile', caseSensitive: false).hasMatch(web.window.navigator.userAgent);

/// Tells the browser's encoder whether a screen is text ("detail") or video ("motion"),
/// like Google Meet does (karar 0042).
void setContentHint(Object track, String hint) {
  try {
    // flutter_webrtc's web track keeps the browser's own track in `jsTrack`.
    final js = (track as dynamic).jsTrack as web.MediaStreamTrack;
    js.contentHint = hint;
  } catch (_) {}
}
bool get isLinux => false;

/// The browser and system, for call diagnostics (4.2.3).
String get osDescription => web.window.navigator.userAgent;
bool get isAndroid => false;
bool get isWindows => false;
bool get isDesktop => false;
Map<String, String> get env => const {};
String get pathSep => '/';

Future<String> appDataDir() async => 'magnup';
Future<String> tempDir() async => 'magnup-tmp';
Future<String> privateTempDir() async => 'magnup-tmp';

String _key(String path) => 'magnup:$path';

String? readText(String path) => web.window.localStorage.getItem(_key(path));
void writeText(String path, String text) => web.window.localStorage.setItem(_key(path), text);

/// localStorage writes are atomic already.
void writeTextAtomic(String path, String text) => writeText(path, text);
bool fileExists(String path) => web.window.localStorage.getItem(_key(path)) != null || _mem.containsKey(path);

void deleteFile(String path) {
  web.window.localStorage.removeItem(_key(path));
  _mem.remove(path);
}

/// Recordings and picked files live in memory until uploaded.
final Map<String, Uint8List> _mem = {};

Future<void> writeBytes(String path, List<int> bytes) async {
  final b = Uint8List.fromList(bytes);
  _mem[path] = b;
  // Small things (the avatar) survive a reload.
  if (b.length < 400 * 1024) web.window.localStorage.setItem(_key(path), base64Encode(b));
}

Future<Uint8List> readBytes(String path) async {
  final m = _mem[path];
  if (m != null) return m;
  final s = web.window.localStorage.getItem(_key(path));
  if (s != null) return base64Decode(s);
  throw StateError('no file $path');
}

List<String> listFiles(String dir, String prefix) {
  final out = <String>[];
  final ls = web.window.localStorage;
  for (var i = 0; i < ls.length; i++) {
    final k = ls.key(i);
    if (k != null && k.startsWith(_key('$dir/$prefix'))) out.add(k.substring(7));
  }
  return out;
}

ImageProvider fileImage(String path) {
  final s = web.window.localStorage.getItem(_key(path));
  final m = _mem[path];
  return MemoryImage(m ?? (s != null ? base64Decode(s) : Uint8List(0)));
}

Future<bool> secretServiceAvailable() async => true;

String? get pageOrigin => web.window.location.origin;

/// The key of the guest link this tab was opened with (web/index.html); kept until used, so
/// that reloading the page does not lose it.
String? get guestKey => web.window.sessionStorage.getItem('magnup.guest');
void forgetGuestKey() => web.window.sessionStorage.removeItem('magnup.guest');

/// The key of the game table's link this page was opened with (5.3).
String? get tableKey => web.window.sessionStorage.getItem('magnup.table');
void forgetTableKey() => web.window.sessionStorage.removeItem('magnup.table');

/// The token of a guest waiting at the door in this tab.
String? get guestWaitKept => web.window.sessionStorage.getItem('magnup.guest.wait');
void keepGuestWait(String? token) => token == null ? web.window.sessionStorage.removeItem('magnup.guest.wait') : web.window.sessionStorage.setItem('magnup.guest.wait', token);

Future<String?> httpGetText(Uri uri) async {
  try {
    final r = await web.window.fetch(uri.toString().toJS).toDart;
    if (!r.ok) return null;
    return (await r.text().toDart).toDart;
  } catch (_) {
    return null;
  }
}

/// Downloads a file (an encrypted attachment) as bytes; null on failure, and null when
/// the server says it is longer than `maxBytes` (or it turns out longer).
Future<Uint8List?> httpGetBytes(Uri uri, {required int maxBytes, Duration within = downloadDeadline}) async {
  try {
    final r = await web.window.fetch(uri.toString().toJS).toDart.timeout(within);
    if (!r.ok) return null;
    // A file larger than any upload (or than the caller expects) is refused before it
    // fills the page's memory.
    final cap = maxBytes < downloadMax ? maxBytes : downloadMax;
    final len = int.tryParse(r.headers.get('content-length') ?? '');
    if (len != null && len > cap) return null;
    final out = (await r.arrayBuffer().toDart.timeout(within)).toDart.asUint8List();
    return out.length > cap ? null : out;
  } catch (_) {
    return null;
  }
}

/// A decrypted file as an address a player can open: a blob URL in this page only.
Future<String> localFileFor(List<int> bytes, String name) async {
  final blob = web.Blob([Uint8List.fromList(bytes).toJS].toJS);
  return web.URL.createObjectURL(blob);
}

Future<void> clearLocalFiles() async {}

/// Hands a decrypted file to the browser's download.
Future<String?> saveDownload(List<int> bytes, String name, String mime) async {
  final blob = web.Blob([Uint8List.fromList(bytes).toJS].toJS, web.BlobPropertyBag(type: mime));
  final url = web.URL.createObjectURL(blob);
  final a = web.HTMLAnchorElement()
    ..href = url
    ..download = name;
  web.document.body?.append(a);
  a.click();
  a.remove();
  Future.delayed(const Duration(minutes: 1), () => web.URL.revokeObjectURL(url));
  return name;
}

void removeSplash() => web.document.getElementById('splash')?.remove();

/// An external game's page inside the app, in a sandboxed iframe (karar 0043).
Widget? gameFrame(String url) => HtmlElementView.fromTagName(
      key: ValueKey(url),
      tagName: 'iframe',
      onElementCreated: (e) {
        final f = e as web.HTMLIFrameElement;
        f.src = url;
        f.style.border = 'none';
        f.style.width = '100%';
        f.style.height = '100%';
        f.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-popups');
        f.setAttribute('allow', 'autoplay; fullscreen');
      },
    );

/// Not needed on the web (no IRC there).
Future<String?> httpPostBytes(Uri uri, List<int> body) async => null;

/// Desktop updates are not a web thing (karar 0048).
Future<bool> downloadToFile(Uri uri, String path, void Function(int got, int total) onProgress) async => false;
Future<(bool?, String)> installDeb(String path) async => (null, '');
Future<void> restartApp() async {}
Future<String> downloadsDir() async => '';
Future<String> moveFile(String from, String toDir) async => from;
/// POST a small text body (no preflight: text/plain); returns (status, body) or null.
Future<(int, String)?> httpPostText(Uri uri, String body) async {
  try {
    final r = await web.window.fetch(uri.toString().toJS, web.RequestInit(method: 'POST', body: body.toJS)).toDart;
    return (r.status, (await r.text().toDart).toDart);
  } catch (_) {
    return null;
  }
}
