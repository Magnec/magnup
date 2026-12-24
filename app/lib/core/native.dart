// Binding to the Rust core (crates/magnup-ffi). Four C functions, JSON in and out.
// See docs/kararlar/0020-rust-flutter-koprusu.md.

import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';
import '../l10n/l10n.dart';

typedef _InitNative = Int32 Function(Pointer<Utf8> dataDir);
typedef _InitDart = int Function(Pointer<Utf8> dataDir);
typedef _CallFn = Pointer<Utf8> Function(Pointer<Utf8> request);
typedef _PollFn = Pointer<Utf8> Function();
typedef _FreeNative = Void Function(Pointer<Utf8> p);
typedef _FreeDart = void Function(Pointer<Utf8> p);

class NativeCore {
  NativeCore._(DynamicLibrary lib)
      : _init = lib.lookupFunction<_InitNative, _InitDart>('magnup_init'),
        _call = lib.lookupFunction<_CallFn, _CallFn>('magnup_call'),
        _poll = lib.lookupFunction<_PollFn, _PollFn>('magnup_poll'),
        _free = lib.lookupFunction<_FreeNative, _FreeDart>('magnup_free');

  final _InitDart _init;
  final _CallFn _call;
  final _PollFn _poll;
  final _FreeDart _free;

  /// Loads the native library shipped next to the executable.
  static NativeCore load() {
    final String name;
    if (Platform.isWindows) {
      name = 'magnup_ffi.dll';
    } else if (Platform.isMacOS || Platform.isIOS) {
      name = 'libmagnup_ffi.dylib';
    } else {
      name = 'libmagnup_ffi.so';
    }
    final exeDir = File(Platform.resolvedExecutable).parent.path;
    // Windows: next to magnup.exe (the MSIX package's folder), with backslashes
    // (LoadLibrary does not take forward slashes), and never a bare name that the DLL
    // search order could find elsewhere.
    final sep = Platform.pathSeparator;
    final candidates = Platform.isWindows
        ? <String>['$exeDir$sep$name']
        : <String>['$exeDir/lib/$name', '$exeDir/$name', name];
    Object? lastError;
    for (final path in candidates) {
      try {
        return NativeCore._(DynamicLibrary.open(path));
      } catch (e) {
        lastError = e;
      }
    }
    throw StateError(l10n.startupCoreLoadFailed(name, '$lastError'));
  }

  /// Starts the core. Returns true if it is running (also when it was already started).
  bool init(String dataDir) {
    final p = dataDir.toNativeUtf8();
    try {
      final r = _init(p);
      wasRunning = r == 1;
      return r == 0 || r == 1;
    } finally {
      malloc.free(p);
    }
  }

  /// The core was already running in this process when [init] was called: this Dart side
  /// is a new one (Android: the app's screen was rebuilt while the process lived on), and
  /// the core's connections and queued events belong to the one before.
  bool wasRunning = false;

  /// Web only (native_web.dart): called when an event is queued. The Rust core's events
  /// are polled.
  void Function()? onEvent;

  /// Runs one command and returns the decoded reply.
  Map<String, dynamic> call(Map<String, dynamic> command) {
    final req = jsonEncode(command).toNativeUtf8();
    try {
      final res = _call(req);
      try {
        return jsonDecode(res.toDartString()) as Map<String, dynamic>;
      } finally {
        _free(res);
      }
    } finally {
      malloc.free(req);
    }
  }

  /// Returns events queued since the last poll.
  List<dynamic> poll() {
    final res = _poll();
    try {
      return jsonDecode(res.toDartString()) as List<dynamic>;
    } finally {
      _free(res);
    }
  }
}
