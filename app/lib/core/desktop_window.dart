// The Linux window's native side (app/linux/runner/my_application.cc, "magnup/linux"
// method channel). Windows has its own (windows_shell.dart).

import 'package:flutter/services.dart';

const _linux = MethodChannel('magnup/linux');

/// Brings the window to the front (a click on a notification).
Future<void> linuxPresent() async {
  try {
    await _linux.invokeMethod<void>('present');
  } catch (_) {
    // An older runner without the channel: the notification daemon may raise it itself.
  }
}
