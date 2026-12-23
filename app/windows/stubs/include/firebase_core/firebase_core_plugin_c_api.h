// Stand-in for firebase_core's Windows plugin header (see stubs/firebase_core_stub.cpp
// and ../CMakeLists.txt): the Windows app does not use Firebase (karar 0040, 0058).

#ifndef MAGNUP_FIREBASE_CORE_STUB_H_
#define MAGNUP_FIREBASE_CORE_STUB_H_

#include <flutter_plugin_registrar.h>

#ifdef FLUTTER_PLUGIN_IMPL
#define FLUTTER_PLUGIN_EXPORT __declspec(dllexport)
#else
#define FLUTTER_PLUGIN_EXPORT __declspec(dllimport)
#endif

FLUTTER_PLUGIN_EXPORT void FirebaseCorePluginCApiRegisterWithRegistrar(
    FlutterDesktopPluginRegistrarRef registrar);

#endif  // MAGNUP_FIREBASE_CORE_STUB_H_
