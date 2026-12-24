// Settings of the 2.0 community features that live on this device (karar 0048 §D): how
// the microphone is processed (noise suppression, echo cancellation, automatic gain) and
// which server directory "Sunucu keşfet" reads. Kept in their own small file next to
// ui_prefs.json.

import 'dart:convert';

import 'package:flutter/foundation.dart' show visibleForTesting;

import 'plat/plat.dart' as plat;

class CommunityPrefs {
  CommunityPrefs._();
  static final CommunityPrefs instance = CommunityPrefs._();

  static const defaultDirectory = 'https://chat.magnup.com';

  bool noiseSuppression = true;
  bool echoCancellation = true;
  bool autoGain = true;
  String directoryUrl = defaultDirectory;

  String? _file;

  Future<void> load() async {
    if (_file != null) return;
    try {
      final dir = await plat.appDataDir();
      _file = '$dir${plat.pathSep}community_prefs.json';
      final text = plat.readText(_file!);
      if (text == null || text.isEmpty) return;
      final j = jsonDecode(text) as Map<String, dynamic>;
      noiseSuppression = j['noise'] as bool? ?? true;
      echoCancellation = j['echo'] as bool? ?? true;
      autoGain = j['agc'] as bool? ?? true;
      directoryUrl = (j['directory'] as String?)?.trim().isNotEmpty == true ? j['directory'] as String : defaultDirectory;
    } catch (_) {}
  }

  void save() {
    final f = _file;
    if (f == null) return;
    try {
      plat.writeText(f, jsonEncode({'noise': noiseSuppression, 'echo': echoCancellation, 'agc': autoGain, 'directory': directoryUrl}));
    } catch (_) {}
  }

  /// WebRTC constraints for the microphone.
  ///
  /// flutter_webrtc on Android reads only the old `mandatory` / `optional` form; the flat
  /// keys above it were ignored there before 4.2, so the settings did nothing on phones (the
  /// engine's defaults applied whatever was chosen). The desktop reads the flat keys, the
  /// browser the standard ones.
  ///
  /// 4.2.2: on Android only the four names libwebrtc still maps to audio options are sent
  /// (`CopyConstraintsIntoAudioOptions`). 4.2.0 also sent names libwebrtc dropped years ago
  /// (`googEchoCancellation2`, `googDAEchoCancellation`, `googTypingNoiseDetection`, …): they
  /// were ignored, but they made the list look as if it did more than it does.
  Map<String, dynamic> get micConstraints => micConstraintsFor(android: plat.isAndroid, web: plat.isWeb);

  @visibleForTesting
  Map<String, dynamic> micConstraintsFor({required bool android, required bool web}) {
    String b(bool v) => v ? 'true' : 'false';
    return {
      'echoCancellation': echoCancellation,
      'noiseSuppression': noiseSuppression,
      'autoGainControl': autoGain,
      // libwebrtc's older names, read by flutter_webrtc on the desktop.
      if (!web) ...{
        'googEchoCancellation': echoCancellation,
        'googNoiseSuppression': noiseSuppression,
        'googAutoGainControl': autoGain,
        'googHighpassFilter': noiseSuppression,
      },
      if (android)
        'optional': [
          {'googEchoCancellation': b(echoCancellation)},
          {'googNoiseSuppression': b(noiseSuppression)},
          {'googAutoGainControl': b(autoGain)},
          {'googHighpassFilter': b(noiseSuppression)},
        ],
    };
  }
}
