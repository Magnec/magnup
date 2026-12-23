import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/ui/game_boards.dart';
import 'package:magnup/ui/game_card_table.dart';
import 'package:magnup/ui/game_tavla.dart';
import 'package:magnup/ui/games_tourney.dart';

/// Game boards bound the numbers a server sends before they size loops and widgets.
void main() {
  test('card counts are bounded to a deck and a few seats', () {
    expect(debugCardCounts([5, 1 << 30, -4]), [5, 52, 0]);
    expect(debugCardCounts(List.filled(1000, 1)).length, maxCardSeats);
  });

  test('tavla values are bounded', () {
    expect(tavlaInts([1 << 30, -(1 << 30)], 'points', 24).take(2), [15, -15]);
    expect(tavlaInts(List.filled(100, 2), 'points', 24).length, 24);
    expect(tavlaInts([99, -3, 4], 'bar', 2), [15, 0]);
    expect(tavlaInts(List.filled(100, 9), 'dice', 0), [6, 6, 6, 6]);
  });

  test('tournament rounds are bounded', () {
    expect(debugTotalRounds({'rounds': 1 << 40, 'rounds_detail': []}), trMaxRounds);
    expect(debugTotalRounds({'rounds': 3, 'rounds_detail': []}), 3);
  });

  testWidgets('a quiz with a huge question count still builds', (tester) async {
    final t = <String, dynamic>{
      'id': 1,
      'status': 'playing',
      'seats': ['deniz'],
      'game': {
        'phase': 'question',
        'count': 1 << 30,
        'index': 0,
        'question': 'Q?',
        'options': ['a', 'b', 'c', 'd', 'e', 'f'],
      },
    };
    await tester.pumpWidget(MaterialApp(home: Scaffold(body: QuizBoard(t: t, move: (_) async => null))));
    expect(find.text('Q?'), findsOneWidget);
    expect(find.text('e'), findsNothing);
  });
}
