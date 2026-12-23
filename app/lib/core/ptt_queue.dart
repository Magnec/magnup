// Telsiz (karar 0051 §B): which clips of a channel are still to be heard, and in what
// order they play. Pure logic, no audio: the controller in ptt.dart drives a player with it.
//
// Clip ids are message ids (they grow with time), so "in order" means by id. A clip is
// heard once it played to the end (or the person skipped it); clips I sent count as heard.
// `floor` remembers on this device up to where everything was heard, so "Kaçırdıkların"
// survives a restart without keeping every id.

class PttQueue {
  PttQueue({this.floor = 0});

  /// Every clip with an id up to this one is heard.
  int floor;

  /// Heard clips above [floor] (played out of order).
  final Set<int> heard = {};

  /// Clips waiting to play, oldest first.
  final List<int> pending = [];

  /// The clip playing now.
  int? playing;

  bool isHeard(int id) => id <= floor || heard.contains(id);

  /// The clips not heard yet, oldest first. `clips` are the ids known now; `mine` those
  /// I sent (never "missed").
  List<int> missed(Iterable<int> clips, {Set<int> mine = const {}}) {
    final out = [for (final id in clips) if (!isHeard(id) && !mine.contains(id)) id]..sort();
    return out;
  }

  /// Puts a clip in the queue (a new clip while listening, or one the person picked).
  /// Returns false if it was already heard, queued or playing.
  bool enqueue(int id) {
    if (isHeard(id) || id == playing || pending.contains(id)) return false;
    var at = pending.length;
    while (at > 0 && pending[at - 1] > id) {
      at--;
    }
    pending.insert(at, id);
    return true;
  }

  /// "Hepsini çal": every missed clip in order. Returns how many were added.
  int enqueueAll(Iterable<int> ids) {
    var n = 0;
    for (final id in [...ids]..sort()) {
      if (enqueue(id)) n++;
    }
    return n;
  }

  /// Takes the next clip to play, or null when the queue is empty.
  int? startNext() {
    if (playing != null || pending.isEmpty) return null;
    playing = pending.removeAt(0);
    return playing;
  }

  /// The clip playing now ended (or was skipped): it is heard.
  void finished(int id) {
    if (playing == id) playing = null;
    markHeard(id);
  }

  void markHeard(int id) {
    if (id > floor) heard.add(id);
    pending.remove(id);
  }

  /// Raises [floor] as far as every known clip below it is heard, and forgets the ids
  /// under it. `clips`: the ids known now; `mine`: mine (heard by definition).
  void compact(Iterable<int> clips, {Set<int> mine = const {}}) {
    final sorted = [...clips]..sort();
    for (final id in sorted) {
      if (id <= floor) continue;
      if (heard.contains(id) || mine.contains(id)) {
        floor = id;
      } else {
        break;
      }
    }
    heard.removeWhere((id) => id <= floor);
  }

  /// A clip is gone (expired or deleted).
  void remove(int id) {
    pending.remove(id);
    heard.remove(id);
    if (playing == id) playing = null;
  }

  /// Stops: nothing playing, nothing waiting. What was heard stays heard.
  void stop() {
    pending.clear();
    playing = null;
  }
}
