// What differs between the desktop/Android app and the web app (karar 0039): files,
// environment, the place to keep settings. Pick the implementation at compile time.

export 'plat_io.dart' if (dart.library.js_interop) 'plat_web.dart';
