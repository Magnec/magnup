// Radyo (karar 0043): one player for the whole app, so the stream keeps playing while
// the person moves between windows. "Now playing" comes from the server every 20 s.

import 'dart:async';

import 'package:media_kit/media_kit.dart';

import 'links.dart';
import 'app_state.dart';
import '../l10n/l10n.dart';

class RadioController {
  RadioController(this.app);
  final AppState app;

  Player? _player;
  Timer? _poll;
  StreamSubscription<bool>? _buffering;

  String? accountId;
  String? stationId;
  String? name;
  bool loading = false;
  String? error;
  double volume = 80;

  /// {title, artist, art, listeners} of the station playing (may be empty).
  Map<String, dynamic> now = const {};

  bool get playing => stationId != null;

  Future<void> play(String account, Map<String, dynamic> station) async {
    await stop(notify: false);
    accountId = account;
    stationId = station['id'] as String?;
    name = station['name'] as String?;
    loading = true;
    error = null;
    app.changed();
    try {
      final p = _player ??= Player();
      _buffering ??= p.stream.buffering.listen((b) {
        if (loading != b) {
          loading = b;
          app.changed();
        }
      });
      await p.setVolume(volume);
      // Only a web address from the server (no local files or other protocols).
      final url = station['url'] as String?;
      if (!isWebUrl(url)) throw ArgumentError('station url');
      await p.open(Media(url!));
      loading = false;
    } catch (_) {
      loading = false;
      error = l10n.radioOpenFailed;
      stationId = null;
    }
    app.changed();
    _refresh();
    _poll = Timer.periodic(const Duration(seconds: 20), (_) => _refresh());
  }

  Future<void> stop({bool notify = true}) async {
    _poll?.cancel();
    _poll = null;
    stationId = null;
    now = const {};
    try {
      await _player?.stop();
    } catch (_) {}
    if (notify) app.changed();
  }

  Future<void> setVolume(double v) async {
    volume = v;
    try {
      await _player?.setVolume(v);
    } catch (_) {}
    app.changed();
  }

  Future<void> _refresh() async {
    final a = accountId, id = stationId;
    if (a == null || id == null) return;
    final r = await app.mreq(a, 'radio.now', {'id': id});
    if (r.ok && stationId == id) {
      now = r.r;
      app.changed();
    }
  }
}
