// Finding links in messages and recognizing images, videos and YouTube.

import 'dart:convert';

import 'package:url_launcher/url_launcher.dart';

import 'plat/plat.dart' as plat;

/// A web address (http or https, with a host) from text a server or a member chose; null
/// for anything else. Every address the app hands to the system's opener or to the media
/// player goes through this: other schemes (`intent:`, `file:`, `magnup:`, another app's
/// deep link) must not be reachable with one tap on server data.
Uri? webUri(String? url) {
  if (url == null) return null;
  final u = Uri.tryParse(url.trim());
  if (u == null || !(u.scheme == 'http' || u.scheme == 'https') || u.host.isEmpty) return null;
  return u;
}

bool isWebUrl(String? url) => webUri(url) != null;

/// Opens a web address in the browser; anything that is not http(s) is ignored. Returns
/// whether it was opened.
Future<bool> openWebUrl(String? url) async {
  final u = webUri(url);
  if (u == null) return false;
  try {
    return await launchUrl(u, mode: LaunchMode.externalApplication);
  } catch (_) {
    return false;
  }
}

final RegExp urlPattern = RegExp(r'''(https?://[^\s<>"']+|www\.[^\s<>"']+)''', caseSensitive: false);

/// Trims punctuation that usually ends a sentence, not the URL.
String cleanUrl(String raw) {
  var u = raw;
  while (u.isNotEmpty && '.,;:!?)]}'.contains(u[u.length - 1])) {
    // Keep a closing parenthesis if the URL has an opening one (Wikipedia links).
    if (u.endsWith(')') && u.contains('(')) break;
    u = u.substring(0, u.length - 1);
  }
  return u.startsWith('www.') ? 'https://$u' : u;
}

enum PreviewKind { image, video, youtube }

class PreviewTarget {
  const PreviewTarget(this.kind, this.url, {this.youtubeId});
  final PreviewKind kind;
  final String url;
  final String? youtubeId;
}

/// Is this address on the viewer's own machine or local network (loopback, private and
/// link-local IP ranges, single-label and `.local`-style names)? Previews of such
/// addresses are not loaded by themselves: a member could otherwise make every viewer's
/// device send requests into its home network.
bool isLocalNetworkHost(String host) {
  var h = host.toLowerCase();
  while (h.endsWith('.')) {
    h = h.substring(0, h.length - 1);
  }
  if (h.startsWith('[') && h.endsWith(']')) h = h.substring(1, h.length - 1);
  if (h.isEmpty) return true;
  if (h.contains(':')) {
    // IPv6: loopback, unspecified, unique local (fc00::/7), link-local (fe80::/10),
    // and IPv4-mapped addresses.
    if (h == '::1' || h == '::') return true;
    if (h.startsWith('fc') || h.startsWith('fd') || RegExp(r'^fe[89ab]').hasMatch(h)) return true;
    final mapped = RegExp(r'^::ffff:(\d+\.\d+\.\d+\.\d+)$').firstMatch(h);
    return mapped != null && isLocalNetworkHost(mapped.group(1)!);
  }
  final ip = RegExp(r'^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$').firstMatch(h);
  if (ip != null) {
    final a = int.parse(ip.group(1)!), b = int.parse(ip.group(2)!);
    return a == 0 ||
        a == 10 ||
        a == 127 ||
        (a == 100 && b >= 64 && b < 128) ||
        (a == 169 && b == 254) ||
        (a == 172 && b >= 16 && b < 32) ||
        (a == 192 && b == 168) ||
        a >= 224;
  }
  // Only digits and dots but not four parts (`http://2130706433/`): an IP in disguise.
  if (RegExp(r'^[\d.]+$').hasMatch(h) || RegExp(r'^0x', caseSensitive: false).hasMatch(h)) return true;
  if (!h.contains('.')) return true;
  for (final end in const ['.local', '.lan', '.home', '.internal', '.localhost', '.home.arpa', '.intranet', '.corp']) {
    if (h.endsWith(end)) return true;
  }
  return false;
}

PreviewTarget? previewFor(String url) {
  final uri = Uri.tryParse(url);
  if (uri == null || !(uri.scheme == 'http' || uri.scheme == 'https')) return null;
  final path = uri.path.toLowerCase();
  if (RegExp(r'\.(png|jpe?g|gif|webp|bmp)$').hasMatch(path)) return PreviewTarget(PreviewKind.image, url);
  if (RegExp(r'\.(mp4|webm|mov|m4v|mkv)$').hasMatch(path)) return PreviewTarget(PreviewKind.video, url);
  final host = uri.host.toLowerCase().replaceFirst('www.', '').replaceFirst('m.', '');
  String? id;
  if (host == 'youtu.be' && uri.pathSegments.isNotEmpty) {
    id = uri.pathSegments.first;
  } else if (host == 'youtube.com' || host == 'music.youtube.com') {
    if (uri.path == '/watch') id = uri.queryParameters['v'];
    if (uri.pathSegments.length >= 2 && (uri.pathSegments.first == 'shorts' || uri.pathSegments.first == 'live')) {
      id = uri.pathSegments[1];
    }
  }
  if (id != null && RegExp(r'^[A-Za-z0-9_-]{6,20}$').hasMatch(id)) {
    return PreviewTarget(PreviewKind.youtube, url, youtubeId: id);
  }
  return null;
}

class YoutubeInfo {
  const YoutubeInfo(this.title, this.author);
  final String title;
  final String author;
}

final Map<String, Future<YoutubeInfo?>> _ytCache = {};

/// Title and channel name from YouTube's public oEmbed endpoint (cached).
Future<YoutubeInfo?> youtubeInfo(String url) {
  return _ytCache.putIfAbsent(url, () async {
    try {
      final body = await plat.httpGetText(Uri.https('www.youtube.com', '/oembed', {'url': url, 'format': 'json'}));
      if (body == null) return null;
      final j = jsonDecode(body) as Map<String, dynamic>;
      return YoutubeInfo(j['title'] as String? ?? '', j['author_name'] as String? ?? '');
    } catch (_) {
      return null;
    }
  });
}
