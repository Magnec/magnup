import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/community_prefs.dart';
import 'package:magnup/ui/events_ui.dart';

void main() {
  test('recurring event rules read in Turkish', () {
    expect(recurText({'freq': 'weekly', 'interval': 1, 'count': 10}), 'Her hafta, 10 kez');
    expect(recurText({'freq': 'daily', 'interval': 2, 'count': 5}), '2 günde bir, 5 kez');
    expect(recurText({'freq': 'monthly', 'interval': 1, 'until': DateTime(2027, 3, 31).millisecondsSinceEpoch}), 'Her ay, 31 Mar 2027 tarihine kadar');
    expect(recurText(null), 'Tekrarlıyor');
  });

  test('microphone processing follows the settings', () {
    final p = CommunityPrefs.instance;
    p.noiseSuppression = false;
    p.echoCancellation = true;
    expect(p.micConstraints['noiseSuppression'], false);
    expect(p.micConstraints['echoCancellation'], true);
    expect(p.micConstraints['googNoiseSuppression'], false);
    p.noiseSuppression = true;
  });

  test('Android gets only the audio option names libwebrtc still reads (4.2.2)', () {
    final p = CommunityPrefs.instance;
    p.noiseSuppression = false;
    final c = p.micConstraintsFor(android: true, web: false);
    final opt = (c['optional'] as List).cast<Map<String, String>>();
    // MediaConstraintsUtils.parseMediaConstraints reads `optional` as a list of one-key maps
    // with string values; anything else in the list is skipped.
    expect(opt.every((m) => m.length == 1), isTrue);
    final keys = opt.map((m) => m.keys.single).toSet();
    expect(keys, {'googEchoCancellation', 'googNoiseSuppression', 'googAutoGainControl', 'googHighpassFilter'});
    expect(opt.firstWhere((m) => m.containsKey('googNoiseSuppression'))['googNoiseSuppression'], 'false');
    expect(c.containsKey('mandatory'), isFalse);
    expect(p.micConstraintsFor(android: false, web: true).containsKey('optional'), isFalse);
    p.noiseSuppression = true;
  });
}
