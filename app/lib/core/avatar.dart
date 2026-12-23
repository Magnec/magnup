// Local avatar: pick an image, crop the center square, scale to 256 px, save as PNG
// in the app's data folder (karar 0027). Sharing with others comes with the server.

import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:file_selector/file_selector.dart';
import 'package:flutter/painting.dart';

import 'plat/plat.dart' as plat;
import '../l10n/l10n.dart';

const avatarSize = 256;

/// Opens a file dialog; returns the saved avatar path, or null if cancelled or unreadable.
Future<String?> pickAndSaveAvatar(String dataDir) async {
  final group = XTypeGroup(label: l10n.avatarImages, extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp']);
  final file = await openFile(acceptedTypeGroups: [group]);
  if (file == null) return null;
  final bytes = await file.readAsBytes();
  return saveAvatar(bytes, dataDir);
}

Future<String?> saveAvatar(List<int> bytes, String dataDir) async {
  try {
    final codec = await ui.instantiateImageCodec(Uint8List.fromList(bytes));
    final frame = await codec.getNextFrame();
    final img = frame.image;
    final side = img.width < img.height ? img.width : img.height;
    final src = Rect.fromLTWH((img.width - side) / 2, (img.height - side) / 2, side.toDouble(), side.toDouble());
    const dst = Rect.fromLTWH(0, 0, avatarSize * 1.0, avatarSize * 1.0);

    final recorder = ui.PictureRecorder();
    final canvas = Canvas(recorder);
    canvas.drawImageRect(img, src, dst, Paint()..filterQuality = FilterQuality.high);
    final out = await recorder.endRecording().toImage(avatarSize, avatarSize);
    final png = await out.toByteData(format: ui.ImageByteFormat.png);
    if (png == null) return null;

    // New file name each time so images cached by Flutter refresh.
    for (final old in plat.listFiles(dataDir, 'avatar-')) {
      plat.deleteFile(old);
    }
    final path = '$dataDir${plat.pathSep}avatar-${DateTime.now().millisecondsSinceEpoch}.png';
    await plat.writeBytes(path, png.buffer.asUint8List());
    return path;
  } catch (_) {
    return null;
  }
}
