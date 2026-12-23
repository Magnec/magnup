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
}
