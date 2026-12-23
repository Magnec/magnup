// Settings of the 2.0 community features that live on this device (karar 0048 §D): how
// the microphone is processed (noise suppression, echo cancellation, automatic gain) and
// which server directory "Sunucu keşfet" reads. Kept in their own small file next to
// ui_prefs.json.

import 'dart:convert';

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
  Map<String, dynamic> get micConstraints => {
        'echoCancellation': echoCancellation,
        'noiseSuppression': noiseSuppression,
        'autoGainControl': autoGain,
        // libwebrtc's older names, still read by flutter_webrtc on desktop and Android.
        if (!plat.isWeb) ...{
          'googEchoCancellation': echoCancellation,
          'googNoiseSuppression': noiseSuppression,
          'googAutoGainControl': autoGain,
          'googHighpassFilter': noiseSuppression,
        },
      };
}
