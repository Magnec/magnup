// Desktop and Android: real files under the app's data folder.

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';
import 'package:path_provider/path_provider.dart';

import '../net_limits.dart';

const bool isWeb = false;

const bool isMobileWeb = false;

/// Browser only: tells the encoder whether a screen is text ("detail") or video
/// ("motion"). The desktop app does the same with encoder settings.
void setContentHint(Object track, String hint) {}
bool get isLinux => Platform.isLinux;

/// The operating system and its version, for call diagnostics (4.2.3).
String get osDescription => '${Platform.operatingSystem} ${Platform.operatingSystemVersion}';
bool get isAndroid => Platform.isAndroid;
/// The Windows app (Microsoft Store package, karar 0058).
bool get isWindows => Platform.isWindows;
bool get isDesktop => Platform.isLinux || Platform.isWindows || Platform.isMacOS;
Map<String, String> get env => Platform.environment;
String get pathSep => Platform.pathSeparator;

Future<String> appDataDir() async => (await getApplicationSupportDirectory()).path;
String? _privateTemp;

/// Where the app keeps short-lived files (recordings before they are sent). On Linux the
/// system temp folder is shared by all users, so it is a folder of our own in it, made
/// with mkdtemp (only this user can open it); elsewhere the app's own cache folder.
Future<String> tempDir() async {
  final base = (await getTemporaryDirectory()).path;
  if (!Platform.isLinux && !Platform.isMacOS) return base;
  final p = _privateTemp;
  if (p != null && Directory(p).existsSync()) return p;
  final d = await Directory(base).createTemp('magnup-');
  _privateTemp = d.path;
  return d.path;
}

/// A new folder only this user can open (mkdtemp, 0700): an update package is checked and
/// then installed as root, so nobody else may be able to swap it in between.
Future<String> privateTempDir() async => (await Directory.systemTemp.createTemp('magnup-update-')).path;

String? readText(String path) {
  final f = File(path);
  return f.existsSync() ? f.readAsStringSync() : null;
}

void writeText(String path, String text) => File(path).writeAsStringSync(text);

/// Writes through a temporary file and a rename, so a crash never leaves half a file.
void writeTextAtomic(String path, String text) {
  final tmp = File('$path.tmp');
  tmp.writeAsStringSync(text, flush: true);
  tmp.renameSync(path);
}
bool fileExists(String path) => File(path).existsSync();

void deleteFile(String path) {
  final f = File(path);
  if (f.existsSync()) f.deleteSync();
}

Future<void> writeBytes(String path, List<int> bytes) => File(path).writeAsBytes(bytes);
Future<Uint8List> readBytes(String path) => File(path).readAsBytes();

/// Files whose name starts with `prefix` in `dir`.
List<String> listFiles(String dir, String prefix) {
  final d = Directory(dir);
  if (!d.existsSync()) return const [];
  return d.listSync().whereType<File>().map((f) => f.path).where((p) => p.split(pathSep).last.startsWith(prefix)).toList();
}

ImageProvider fileImage(String path) => FileImage(File(path));

/// Is there a Secret Service (GNOME Keyring, KWallet) to keep tokens in?
Future<bool> secretServiceAvailable() async {
  if (!Platform.isLinux) return true;
  try {
    for (final method in ['ListNames', 'ListActivatableNames']) {
      final r = await Process.run('dbus-send', [
        '--session',
        '--print-reply',
        '--dest=org.freedesktop.DBus',
        '/org/freedesktop/DBus',
        'org.freedesktop.DBus.$method',
      ]).timeout(const Duration(seconds: 3));
      if (r.exitCode == 0 && (r.stdout as String).contains('"org.freedesktop.secrets"')) return true;
    }
  } catch (_) {}
  return false;
}

/// The address the web app was opened from (web only).
String? get pageOrigin => null;
String? get guestKey => null;
void forgetGuestKey() {}
String? get tableKey => null;
void forgetTableKey() {}
String? get guestWaitKept => null;
void keepGuestWait(String? token) {}

/// GET a small text document (YouTube's oEmbed); null on any failure.
Future<String?> httpGetText(Uri uri) async {
  final client = HttpClient()..connectionTimeout = const Duration(seconds: 6);
  try {
    final req = await client.getUrl(uri);
    final res = await req.close().timeout(const Duration(seconds: 8));
    if (res.statusCode != 200) return null;
    return await res.transform(const Utf8Decoder()).join();
  } catch (_) {
    return null;
  } finally {
    client.close();
  }
}

/// Downloads a file (an encrypted attachment) as bytes; null on failure, and null when
/// it is longer than `maxBytes` (never more than [downloadMax]) or takes longer than
/// `within` (the server could send an endless body).
Future<Uint8List?> httpGetBytes(Uri uri, {required int maxBytes, Duration within = downloadDeadline}) async {
  final cap = maxBytes < downloadMax ? maxBytes : downloadMax;
  final client = HttpClient()..connectionTimeout = const Duration(seconds: 10);
  try {
    final req = await client.getUrl(uri).timeout(within);
    final res = await req.close().timeout(const Duration(seconds: 60));
    if (res.statusCode != 200) return null;
    if (res.contentLength > cap) return null;
    return await readCapped(res, max: cap, timeout: within);
  } catch (_) {
    return null;
  } finally {
    client.close(force: true);
  }
}

/// A decrypted file somewhere a player or another app can open it: a private temporary
/// file, deleted when the app next starts. The folder is new for every run and made with
/// mkdtemp (0700), because on Linux the temporary folder is the shared /tmp: other users
/// must not read decrypted attachments or take the folder's name first.
Future<String> localFileFor(List<int> bytes, String name) async {
  var dir = await (_openDir ??= _newOpenDir());
  if (!dir.existsSync()) dir = await (_openDir = _newOpenDir());
  final safe = name.replaceAll(RegExp(r'[^\w.\- ]'), '_');
  final f = File('${dir.path}${Platform.pathSeparator}${DateTime.now().microsecondsSinceEpoch}-$safe');
  await f.writeAsBytes(bytes, flush: true);
  return f.path;
}

Future<Directory>? _openDir;

Future<Directory> _newOpenDir() async => openFilesDir(Directory((await getTemporaryDirectory()).path));

/// This run's folder for decrypted files under `base` (exposed for tests).
Future<Directory> openFilesDir(Directory base) => base.createTemp('magnup-acik-');

/// Removes the decrypted temporary files of an earlier run (folders of other users in a
/// shared temporary folder cannot be removed and are left alone).
Future<void> clearLocalFiles() async {
  try {
    final base = Directory((await getTemporaryDirectory()).path);
    final mine = _openDir == null ? null : (await _openDir!).path;
    for (final e in base.listSync(followLinks: false)) {
      final n = e.path.split(Platform.pathSeparator).last;
      if (e is! Directory || e.path == mine || !(n == 'magnup-acik' || n.startsWith('magnup-acik-'))) continue;
      try {
        e.deleteSync(recursive: true);
      } catch (_) {}
    }
  } catch (_) {}
}

/// Saves a decrypted file where the person keeps downloads; returns its path.
Future<String?> saveDownload(List<int> bytes, String name, String mime) async {
  try {
    final dir = await getDownloadsDirectory() ?? await getApplicationDocumentsDirectory();
    final safe = name.replaceAll(RegExp(r'[\/\\:*?"<>|]'), '_');
    var f = File('${dir.path}${Platform.pathSeparator}$safe');
    var i = 1;
    while (f.existsSync()) {
      final dot = safe.lastIndexOf('.');
      final stem = dot > 0 ? safe.substring(0, dot) : safe, ext = dot > 0 ? safe.substring(dot) : '';
      f = File('${dir.path}${Platform.pathSeparator}$stem ($i)$ext');
      i++;
    }
    await f.writeAsBytes(bytes, flush: true);
    return f.path;
  } catch (_) {
    return null;
  }
}

/// Web only: hides the loading screen once the app draws.
void removeSplash() {}

/// An external game's page inside the app; only the web app can (karar 0043).
Widget? gameFrame(String url) => null;

/// POST bytes, read a small JSON answer; null on any failure (karar 0043, IRC avatars).
Future<String?> httpPostBytes(Uri uri, List<int> body) async {
  final client = HttpClient()..connectionTimeout = const Duration(seconds: 8);
  try {
    final req = await client.postUrl(uri);
    req.headers.contentType = ContentType('application', 'octet-stream');
    req.add(body);
    final res = await req.close().timeout(const Duration(seconds: 20));
    final text = await res.transform(const Utf8Decoder()).join();
    return res.statusCode == 200 ? text : null;
  } catch (_) {
    return null;
  } finally {
    client.close();
  }
}

// ---------------------------------------------------------------- desktop updates (karar 0048)

/// Downloads [uri] to [path], reporting progress. False on any failure.
Future<bool> downloadToFile(Uri uri, String path, void Function(int got, int total) onProgress) async {
  final client = HttpClient()..connectionTimeout = const Duration(seconds: 15);
  final part = File('$path.part');
  try {
    final req = await client.getUrl(uri);
    final res = await req.close();
    if (res.statusCode != 200) return false;
    final total = res.contentLength;
    var got = 0;
    final sink = part.openWrite();
    await for (final chunk in res) {
      sink.add(chunk);
      got += chunk.length;
      onProgress(got, total);
    }
    await sink.close();
    await part.rename(path);
    return true;
  } catch (_) {
    try {
      if (part.existsSync()) part.deleteSync();
    } catch (_) {}
    return false;
  } finally {
    client.close();
  }
}

/// POST a small text/JSON body; returns (status, body) or null on a network failure
/// (karar 0048, directory reports).
Future<(int, String)?> httpPostText(Uri uri, String body) async {
  final client = HttpClient()..connectionTimeout = const Duration(seconds: 8);
  try {
    final req = await client.postUrl(uri);
    req.headers.contentType = ContentType('text', 'plain', charset: 'utf-8');
    req.write(body);
    final res = await req.close().timeout(const Duration(seconds: 15));
    return (res.statusCode, await res.transform(const Utf8Decoder()).join());
  } catch (_) {
    return null;
  } finally {
    client.close();
  }
}

/// Installs a .deb with the system's password dialog (pkexec). Returns (ok, output);
/// `ok == null` when pkexec is not there.
Future<(bool?, String)> installDeb(String path) async {
  final which = await Process.run('sh', ['-c', 'command -v pkexec']);
  if (which.exitCode != 0) return (null, '');
  final r = await Process.run('pkexec', ['apt-get', 'install', '-y', path]);
  return (r.exitCode == 0, '${r.stdout}\n${r.stderr}'.trim());
}

/// Starts the (just updated) app again and leaves this one.
Future<void> restartApp() async {
  await Process.start(Platform.resolvedExecutable, const [], mode: ProcessStartMode.detached);
  exit(0);
}

/// The user's download folder (XDG), else the home folder.
Future<String> downloadsDir() async {
  if (Platform.isWindows) {
    final d = await getDownloadsDirectory();
    return d?.path ?? Platform.environment['USERPROFILE'] ?? (await getTemporaryDirectory()).path;
  }
  try {
    final r = await Process.run('xdg-user-dir', ['DOWNLOAD']);
    final p = (r.stdout as String).trim();
    if (r.exitCode == 0 && p.isNotEmpty && Directory(p).existsSync()) return p;
  } catch (_) {}
  return Platform.environment['HOME'] ?? (await getTemporaryDirectory()).path;
}

/// Moves a file (fallback when it cannot be installed here).
Future<String> moveFile(String from, String toDir) async {
  final name = from.split('/').last;
  final dest = '$toDir/$name';
  try {
    await File(from).rename(dest);
  } catch (_) {
    await File(from).copy(dest);
  }
  return dest;
}
