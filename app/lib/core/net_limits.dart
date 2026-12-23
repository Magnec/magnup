// Limits for reading replies from servers: a reply must not be able to stall the app or
// fill its memory. Plain Dart (no dart:io), so it works on every platform and in tests.

import 'dart:async';
import 'dart:typed_data';

/// The reply was larger than allowed.
class TooLargeException implements Exception {
  const TooLargeException(this.max);
  final int max;
  @override
  String toString() => 'reply larger than $max bytes';
}

/// Reads `body` into memory, at most `max` bytes and within `timeout` for the whole body.
/// Throws [TooLargeException] or [TimeoutException] otherwise (and stops reading).
Future<Uint8List> readCapped(Stream<List<int>> body, {required int max, required Duration timeout}) {
  final out = BytesBuilder(copy: false);
  final done = Completer<Uint8List>();
  late StreamSubscription<List<int>> sub;
  final timer = Timer(timeout, () {
    if (done.isCompleted) return;
    unawaited(sub.cancel());
    done.completeError(TimeoutException('reply too slow', timeout));
  });
  sub = body.listen(
    (part) {
      if (done.isCompleted) return;
      if (out.length + part.length > max) {
        timer.cancel();
        unawaited(sub.cancel());
        done.completeError(TooLargeException(max));
        return;
      }
      out.add(part);
    },
    onError: (Object e, StackTrace st) {
      if (done.isCompleted) return;
      timer.cancel();
      done.completeError(e, st);
    },
    onDone: () {
      if (done.isCompleted) return;
      timer.cancel();
      done.complete(out.takeBytes());
    },
    cancelOnError: true,
  );
  return done.future;
}

/// The largest attachment downloaded into memory (server uploads are far smaller).
const downloadMax = 256 * 1024 * 1024;

/// How long one attachment download may take in all.
const downloadDeadline = Duration(minutes: 10);
