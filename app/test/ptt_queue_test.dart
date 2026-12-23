import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/ptt_queue.dart';

void main() {
  test('missed clips skip heard ones and mine, oldest first', () {
    final q = PttQueue(floor: 10);
    q.markHeard(14);
    expect(q.missed([16, 9, 12, 14, 15], mine: {15}), [12, 16]);
  });

  test('clips play one at a time, in order, even when they arrive out of order', () {
    final q = PttQueue();
    expect(q.enqueue(5), isTrue);
    expect(q.enqueue(3), isTrue);
    expect(q.enqueue(5), isFalse, reason: 'already queued');
    expect(q.startNext(), 3);
    expect(q.startNext(), isNull, reason: 'one at a time');
    expect(q.enqueue(3), isFalse, reason: 'playing');
    q.finished(3);
    expect(q.isHeard(3), isTrue);
    expect(q.enqueue(3), isFalse, reason: 'heard');
    expect(q.startNext(), 5);
    q.finished(5);
    expect(q.startNext(), isNull);
  });

  test('"Hepsini çal" queues every missed clip once', () {
    final q = PttQueue(floor: 1);
    q.enqueue(4);
    expect(q.enqueueAll([7, 4, 1, 6]), 2);
    expect(q.pending, [4, 6, 7]);
  });

  test('compact raises the floor over heard and own clips only up to the first gap', () {
    final q = PttQueue();
    for (final id in [2, 3, 6]) {
      q.markHeard(id);
    }
    q.compact([2, 3, 4, 5, 6], mine: {4});
    expect(q.floor, 4);
    expect(q.heard, {6});
    expect(q.missed([2, 3, 4, 5, 6]), [5]);
    q.markHeard(5);
    q.compact([2, 3, 4, 5, 6], mine: {4});
    expect(q.floor, 6);
    expect(q.heard, isEmpty);
  });

  test('a removed clip leaves the queue; stop keeps what was heard', () {
    final q = PttQueue();
    q.enqueueAll([1, 2, 3]);
    expect(q.startNext(), 1);
    q.remove(1);
    expect(q.playing, isNull);
    q.remove(2);
    expect(q.pending, [3]);
    q.markHeard(9);
    q.stop();
    expect(q.pending, isEmpty);
    expect(q.isHeard(9), isTrue);
  });
}
