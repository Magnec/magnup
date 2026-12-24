import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

void main() {
  test('the web build reports the same version as pubspec.yaml', () {
    final pubspec = File('pubspec.yaml').readAsStringSync();
    final version = RegExp(r'^version:\s*([0-9.]+)', multiLine: true).firstMatch(pubspec)!.group(1)!;
    final web = File('lib/core/native_web.dart').readAsStringSync();
    final fallback = RegExp(r"MAGNUP_VERSION', defaultValue: '([0-9.]+)'").firstMatch(web)!.group(1)!;
    expect(fallback, version, reason: 'update the default in lib/core/native_web.dart when the version changes');
    final cargo = File('../Cargo.toml').readAsStringSync();
    final rust = RegExp(r'^version\s*=\s*"([0-9.]+)"', multiLine: true).firstMatch(cargo)!.group(1)!;
    expect(rust, version, reason: 'Cargo.toml and app/pubspec.yaml carry the same version');
  });
}
