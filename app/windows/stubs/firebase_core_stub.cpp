// firebase_core is a dependency for Android's push notifications (karar 0040). Its
// Windows plugin would download and link the Firebase C++ SDK, which the Windows app
// never uses (lib/core/mobile.dart starts Firebase only on Android). ../CMakeLists.txt
// skips that plugin and builds this empty registration in its place, so the generated
// plugin registrant still compiles and links.

#define FLUTTER_PLUGIN_IMPL
#include "firebase_core/firebase_core_plugin_c_api.h"

void FirebaseCorePluginCApiRegisterWithRegistrar(FlutterDesktopPluginRegistrarRef registrar) {
  (void)registrar;
}
