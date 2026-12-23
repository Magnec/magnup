// Runs before every test file: the existing tests read the Turkish texts, so they run in
// Turkish; tests about other languages set theirs (L10n.set) themselves.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:magnup/l10n/l10n.dart';

Future<void> testExecutable(FutureOr<void> Function() testMain) async {
  L10n.set(const Locale('tr'));
  await testMain();
}
