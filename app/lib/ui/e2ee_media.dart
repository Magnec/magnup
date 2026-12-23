// Encrypted attachments in private chats (karar 0047 §7): the server keeps only
// ciphertext, so the app makes the thumbnail before sending, and downloads and decrypts
// a file before showing, playing or saving it.

import 'dart:async';
import 'dart:collection';
import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../core/e2ee_protocol.dart';
import '../core/models.dart';
import '../core/plat/plat.dart' as plat;
import 'theme.dart';
import '../l10n/l10n.dart';

/// A small thumbnail (at most 32 px on the long side) as an uncompressed BMP, plus the
/// picture's size. The BMP is tiny enough to travel inside the encrypted message.
Future<(String?, int?, int?)> makeThumbnail(Uint8List bytes) async {
  try {
    final codec = await ui.instantiateImageCodec(bytes);
    final full = (await codec.getNextFrame()).image;
    final w = full.width, h = full.height;
    full.dispose();
    final s = 32 / max(w, h);
    final tw = max(1, (w * min(1.0, s)).round()), th = max(1, (h * min(1.0, s)).round());
    final small = (await (await ui.instantiateImageCodec(bytes, targetWidth: tw, targetHeight: th)).getNextFrame()).image;
    final rgba = (await small.toByteData(format: ui.ImageByteFormat.rawRgba))!.buffer.asUint8List();
    small.dispose();
    return (base64.encode(_bmp(rgba, tw, th)), w, h);
  } catch (_) {
    return (null, null, null);
  }
}

/// 24-bit BMP, bottom-up rows padded to 4 bytes.
Uint8List _bmp(Uint8List rgba, int w, int h) {
  final row = (w * 3 + 3) & ~3;
  final size = 54 + row * h;
  final b = ByteData(size);
  b
    ..setUint8(0, 0x42)
    ..setUint8(1, 0x4d)
    ..setUint32(2, size, Endian.little)
    ..setUint32(10, 54, Endian.little)
    ..setUint32(14, 40, Endian.little)
    ..setInt32(18, w, Endian.little)
    ..setInt32(22, h, Endian.little)
    ..setUint16(26, 1, Endian.little)
    ..setUint16(28, 24, Endian.little)
    ..setUint32(34, row * h, Endian.little);
  for (var y = 0; y < h; y++) {
    final o = 54 + (h - 1 - y) * row;
    for (var x = 0; x < w; x++) {
      final i = (y * w + x) * 4;
      b
        ..setUint8(o + x * 3, rgba[i + 2])
        ..setUint8(o + x * 3 + 1, rgba[i + 1])
        ..setUint8(o + x * 3 + 2, rgba[i]);
    }
  }
  return b.buffer.asUint8List();
}

/// The type of a file from its name, for the encrypted details (the server only sees
/// `application/octet-stream`).
String mimeOf(String name) {
  final ext = name.contains('.') ? name.split('.').last.toLowerCase() : '';
  return switch (ext) {
    'png' => 'image/png',
    'jpg' || 'jpeg' => 'image/jpeg',
    'gif' => 'image/gif',
    'webp' => 'image/webp',
    'mp4' => 'video/mp4',
    'webm' => 'video/webm',
    'mp3' => 'audio/mpeg',
    'ogg' || 'oga' || 'opus' => 'audio/ogg',
    'wav' => 'audio/wav',
    'm4a' => 'audio/mp4',
    'pdf' => 'application/pdf',
    'zip' => 'application/zip',
    'txt' => 'text/plain',
    _ => 'application/octet-stream',
  };
}

// ------------------------------------------------------------------ opening

/// Decrypted files in memory (up to ~48 MiB), the most recent last.
final LinkedHashMap<String, Uint8List> _plain = LinkedHashMap();
final Map<String, Future<Uint8List?>> _loading = {};
var _plainBytes = 0;

/// What a decrypted file is kept under: the attachment id together with its file key and
/// nonce prefix from the encrypted message, so a server that hands out an id it used
/// before never makes one message show another message's file.
String e2eeCacheKey(Attachment a) => '${a.id}|${a.enc?['k']}|${a.enc?['np']}';

/// The most bytes an encrypted attachment may have: the size sealed in the message plus
/// the tag of every chunk, never more than 1 GiB (the server could send an endless body).
int encryptedSizeLimit(Map<String, dynamic> enc) {
  const cap = 1 << 30;
  final size = (enc['size'] as num?)?.toInt();
  final chunk = max(1, (enc['cs'] as num?)?.toInt() ?? fileChunk);
  if (size == null || size < 0 || size > cap) return cap;
  return min(cap, size + (size ~/ chunk + 2) * 16 + 4096);
}

/// Downloads and decrypts an encrypted attachment (null when it cannot).
Future<Uint8List?> e2eeBytes(Attachment a) {
  final enc = a.enc;
  if (enc == null) return Future.value(null);
  final key = e2eeCacheKey(a);
  final hit = _plain.remove(key);
  if (hit != null) {
    _plain[key] = hit;
    return Future.value(hit);
  }
  return _loading[key] ??= () async {
    try {
      final data = await plat.httpGetBytes(Uri.parse(a.url), maxBytes: encryptedSizeLimit(enc));
      if (data == null) return null;
      final plain = await decryptFile(data, enc);
      _plain[key] = plain;
      _plainBytes += plain.length;
      while (_plainBytes > 48 * 1024 * 1024 && _plain.length > 1) {
        _plainBytes -= _plain.remove(_plain.keys.first)!.length;
      }
      return plain;
    } catch (_) {
      return null;
    } finally {
      unawaited(Future(() => _loading.remove(key)));
    }
  }();
}

Widget? _thumb(Attachment a, BoxFit fit) {
  final th = a.enc?['th'] as String?;
  if (th == null) return null;
  try {
    return ImageFiltered(
      imageFilter: ui.ImageFilter.blur(sigmaX: 6, sigmaY: 6),
      child: Image.memory(base64.decode(th), fit: fit, gaplessPlayback: true, filterQuality: FilterQuality.medium),
    );
  } catch (_) {
    return null;
  }
}

/// An encrypted picture: the blurred thumbnail at once, the picture once decrypted.
class EncImage extends StatefulWidget {
  const EncImage({super.key, required this.attachment, this.fit = BoxFit.cover, this.dark = false});
  final Attachment attachment;
  final BoxFit fit;
  final bool dark;

  @override
  State<EncImage> createState() => _EncImageState();
}

class _EncImageState extends State<EncImage> {
  late Future<Uint8List?> _f = e2eeBytes(widget.attachment);

  @override
  void didUpdateWidget(EncImage old) {
    super.didUpdateWidget(old);
    if (old.attachment.id != widget.attachment.id) _f = e2eeBytes(widget.attachment);
  }

  @override
  Widget build(BuildContext context) {
    return FutureBuilder<Uint8List?>(
      future: _f,
      builder: (ctx, snap) {
        final b = snap.data;
        if (b != null) {
          return Image.memory(b, fit: widget.fit, gaplessPlayback: true,
              errorBuilder: (_, __, ___) => Center(child: Icon(Icons.broken_image_outlined, color: MagnupColors.muted)));
        }
        final failed = snap.connectionState == ConnectionState.done;
        return Stack(fit: StackFit.expand, children: [
          if (_thumb(widget.attachment, widget.fit) case final t?) t,
          Center(
            child: failed
                ? Tooltip(message: l10n.e2eeImageFailed, child: Icon(Icons.broken_image_outlined, color: widget.dark ? Colors.white54 : MagnupColors.muted))
                : SizedBox(width: 22, height: 22, child: CircularProgressIndicator(strokeWidth: 2, color: widget.dark ? Colors.white70 : MagnupColors.accent)),
          ),
        ]);
      },
    );
  }
}

/// Saves an encrypted attachment after decrypting it; returns a message for the person.
Future<String> saveEncrypted(Attachment a) async {
  final b = await e2eeBytes(a);
  if (b == null) return l10n.fileDownloadFailed;
  final where = await plat.saveDownload(b, a.name, a.mime);
  if (where == null) return l10n.fileSaveFailed;
  return plat.isWeb ? l10n.fileDownloaded(a.name) : l10n.fileSavedTo(a.name, where);
}

/// A decrypted voice message or video as something the player opens (a temporary file,
/// on the web a blob address).
Future<String?> playableUrl(Attachment a) async {
  final b = await e2eeBytes(a);
  if (b == null) return null;
  return plat.localFileFor(b, a.name);
}
