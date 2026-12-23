// Short notification sounds (our own recordings in assets/sounds), played with media_kit.

import 'package:media_kit/media_kit.dart';

class SoundPlayer {
  Player? _player;
  DateTime _last = DateTime.fromMillisecondsSinceEpoch(0);

  Future<void> play(String name) async {
    // Don't stack sounds when many messages arrive at once.
    final now = DateTime.now();
    if (now.difference(_last).inMilliseconds < 700) return;
    _last = now;
    try {
      final p = _player ??= Player();
      await p.setVolume(70);
      await p.open(Media('asset:///assets/sounds/$name.wav'));
    } catch (_) {
      // No audio device or libmpv problem: stay silent.
    }
  }
}
