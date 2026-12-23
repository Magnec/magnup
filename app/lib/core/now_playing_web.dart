// "Ne dinliyorum" reads MPRIS over D-Bus on Linux; a browser has nothing like it.

class NowPlayingInfo {
  const NowPlayingInfo({required this.player, required this.title, required this.artist, required this.playing});
  final String player;
  final String title;
  final String artist;
  final bool playing;
  String get text => artist.isEmpty ? title : '$artist - $title';
}

class NowPlaying {
  Future<NowPlayingInfo?> current() async => null;
  Future<void> playPause(String player) async {}
}
