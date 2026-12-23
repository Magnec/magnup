// Masaüstü güncellemeleri (karar 0048): the Linux app reads magnup.com/download/versions.json
// once a day; when a newer version is out it offers it, downloads the .deb, checks its
// SHA-256 and its Ed25519 release signature (`FILE.sig`, docs/SURUM-IMZA.md) and installs it
// with the system's password dialog (pkexec), then starts again. The SHA-256 comes from the
// same host as the file, so only the signature proves who made it: without a release key
// built in (`--dart-define=MAGNUP_RELEASE_PUBKEY=...`) nothing is installed by itself and the
// download page is opened instead.

import 'dart:convert';

import 'package:cryptography/cryptography.dart';

import 'plat/plat.dart' as plat;
import '../l10n/l10n.dart';

const versionsUrl = 'https://magnup.com/download/versions.json';
const downloadBase = 'https://magnup.com/download/';
const downloadPage = 'https://magnup.com/#download';

/// The release-signing public key (raw 32-byte Ed25519, base64), set by the release build:
/// `flutter build linux --dart-define=MAGNUP_RELEASE_PUBKEY=...` (build.sh does this).
const releasePubKeyB64 = String.fromEnvironment('MAGNUP_RELEASE_PUBKEY');

/// The decoded release key, or null when absent or malformed.
List<int>? releasePublicKey([String b64 = releasePubKeyB64]) {
  final t = b64.trim();
  if (t.isEmpty) return null;
  try {
    final k = base64.decode(t);
    return k.length == 32 ? k : null;
  } catch (_) {
    return null;
  }
}

/// Whether this build may install updates by itself (it has a release key).
bool get canAutoInstall => releasePublicKey() != null;

/// A `.sig` file: the raw 64-byte Ed25519 signature (what `openssl pkeyutl -sign -rawin`
/// writes), or the same as base64 text. Null when it is neither.
List<int>? parseSignature(List<int> sig) {
  if (sig.length == 64) return sig;
  if (sig.length > 200) return null;
  try {
    final d = base64.decode(ascii.decode(sig).trim());
    return d.length == 64 ? d : null;
  } catch (_) {
    return null;
  }
}

/// Checks [sig] (a `.sig` file's bytes) over [data] with the release key [pubKey].
Future<bool> verifyReleaseSignature(List<int> data, List<int> sig, List<int>? pubKey) async {
  final s = parseSignature(sig);
  if (s == null || pubKey == null || pubKey.length != 32) return false;
  try {
    return await Ed25519().verify(data, signature: Signature(s, publicKey: SimplePublicKey(pubKey, type: KeyPairType.ed25519)));
  } catch (_) {
    return false;
  }
}

/// A version offered by magnup.com.
class UpdateInfo {
  UpdateInfo({required this.version, required this.file, required this.size, required this.sha256, required this.notes});
  final String version;
  final String file;
  final int size;
  final String sha256;
  final String notes;

  Uri get url => Uri.parse('$downloadBase${Uri.encodeComponent(file)}');
  Uri get sigUrl => Uri.parse('$downloadBase${Uri.encodeComponent(file)}.sig');
}

enum UpdateStep { idle, downloading, verifying, installing, failed, manual }

/// "1.10.0" > "1.9.2"; anything after a dash is ignored.
int compareVersions(String a, String b) {
  List<int> p(String v) => v.split('-').first.split('.').map((x) => int.tryParse(x) ?? 0).toList();
  final x = p(a), y = p(b);
  for (var i = 0; i < 3; i++) {
    final d = (i < x.length ? x[i] : 0) - (i < y.length ? y[i] : 0);
    if (d != 0) return d;
  }
  return 0;
}

/// Reads versions.json; returns the newer version for this computer, or null.
Future<UpdateInfo?> fetchUpdate(String current) async {
  final text = await plat.httpGetText(Uri.parse(versionsUrl));
  if (text == null) throw StateError(l10n.updaterListFailed);
  return parseVersions(text, current);
}

/// The pure part of [fetchUpdate] (tested).
UpdateInfo? parseVersions(String text, String current) {
  final j = jsonDecode(text) as Map<String, dynamic>;
  final version = j['version'] as String? ?? '';
  if (version.isEmpty || current.isEmpty || compareVersions(version, current) <= 0) return null;
  final files = (j['files'] as List<dynamic>? ?? const []).cast<Map<String, dynamic>>();
  final deb = files.where((f) {
    final n = f['name'] as String? ?? '';
    // A plain file name: it becomes a path on disk.
    return n.endsWith('-linux-amd64.deb') && n.contains(version) && !n.contains('/') && !n.contains('\\') && !n.startsWith('.');
  }).firstOrNull;
  if (deb == null || (deb['sha256'] as String? ?? '').length != 64) return null;
  return UpdateInfo(
    version: version,
    file: deb['name'] as String,
    size: (deb['size'] as num?)?.toInt() ?? 0,
    sha256: (deb['sha256'] as String).toLowerCase(),
    notes: j['notes'] as String? ?? 'https://magnup.com/changelog',
  );
}

/// SHA-256 of bytes as lower-case hex.
Future<String> sha256Hex(List<int> bytes) async {
  final h = await Sha256().hash(bytes);
  return h.bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join();
}
