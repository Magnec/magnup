// In the browser push to talk works only while the tab is in front.

import 'package:flutter/services.dart';

class GlobalKeyWatcher {
  GlobalKeyWatcher(this.onChange);
  final void Function(bool down) onChange;
  String? backend;
  static bool get wayland => false;
  Future<String?> start(LogicalKeyboardKey key, String label) async => null;
  Future<void> stop() async {}
}
