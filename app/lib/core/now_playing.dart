// "Ne dinliyorum": reads the song from media players over MPRIS (D-Bus, Linux) and
// can play/pause them. Works with Spotify, Rhythmbox, VLC, browsers and most players.

import 'dart:io';

import 'package:dbus/dbus.dart';

class NowPlayingInfo {
  const NowPlayingInfo({required this.title, required this.artist, required this.playing, required this.player});
  final String title;
  final String artist;
  final bool playing;

  /// D-Bus name of the player (org.mpris.MediaPlayer2.xxx), used for play/pause.
  final String player;

  /// "Sanatçı - Şarkı" (or just the title).
  String get text => artist.isEmpty ? title : '$artist - $title';

  @override
  bool operator ==(Object other) =>
      other is NowPlayingInfo &&
      other.title == title &&
      other.artist == artist &&
      other.playing == playing &&
      other.player == player;

  @override
  int get hashCode => Object.hash(title, artist, playing, player);
}

class NowPlaying {
  DBusClient? _client;
  static const _iface = 'org.mpris.MediaPlayer2.Player';
  static final _path = DBusObjectPath('/org/mpris/MediaPlayer2');

  /// The playing player, or else a paused one (so it can be resumed). Null if none.
  Future<NowPlayingInfo?> current() async {
    if (!Platform.isLinux) return null;
    try {
      final c = _client ??= DBusClient.session();
      final names = await c.listNames();
      NowPlayingInfo? paused;
      for (final name in names.where((n) => n.startsWith('org.mpris.MediaPlayer2.'))) {
        final obj = DBusRemoteObject(c, name: name, path: _path);
        final status = (await obj.getProperty(_iface, 'PlaybackStatus')).asString();
        if (status != 'Playing' && status != 'Paused') continue;
        final meta = (await obj.getProperty(_iface, 'Metadata')).asStringVariantDict();
        final title = meta['xesam:title']?.asString() ?? '';
        if (title.isEmpty) continue;
        final artistValue = meta['xesam:artist'];
        var artist = '';
        if (artistValue is DBusArray) {
          artist = artistValue.children.whereType<DBusString>().map((v) => v.value).where((s) => s.isNotEmpty).join(', ');
        } else if (artistValue is DBusString) {
          artist = artistValue.value;
        }
        final info = NowPlayingInfo(title: title, artist: artist, playing: status == 'Playing', player: name);
        if (info.playing) return info;
        paused ??= info;
      }
      return paused;
    } catch (_) {
      // No session bus (e.g. some remote sessions): the feature just stays empty.
      return null;
    }
  }

  Future<void> playPause(String player) async {
    try {
      final c = _client ??= DBusClient.session();
      await DBusRemoteObject(c, name: player, path: _path).callMethod(_iface, 'PlayPause', []);
    } catch (_) {}
  }
}
