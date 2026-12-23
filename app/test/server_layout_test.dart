import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/server_layout.dart';

/// Compact picture of a layout: servers by id, folders as `[a b]`.
String shape(ServerLayout l) => l.entries
    .map((e) => switch (e) {
          RailServer() => e.id,
          RailFolder() => '[${e.servers.join(' ')}]',
        })
    .join(' ');

void main() {
  test('a device without a layout keeps the old order (migration)', () {
    final l = ServerLayout.fromJson(null);
    expect(l.sync(['a', 'b', 'c']), isTrue);
    expect(shape(l), 'a b c');
    expect(l.sync(['a', 'b', 'c']), isFalse);
  });

  test('new servers go to the end, removed ones vanish (folders too)', () {
    final l = ServerLayout.fromOrder(['a', 'b', 'c', 'd']);
    final f = l.combine('c', 'b')!;
    expect(shape(l), 'a [b c] d');
    l.sync(['a', 'c', 'd', 'e']);
    expect(shape(l), 'a [c] d e');
    expect(l.folder(f), isNotNull, reason: 'a folder with one server stays');
    l.sync(['a', 'd', 'e']);
    expect(shape(l), 'a d e');
    expect(l.folder(f), isNull, reason: 'an empty folder disappears');
  });

  test('dropping a server on another makes a folder in its place', () {
    final l = ServerLayout.fromOrder(['a', 'b', 'c']);
    final id = l.combine('a', 'c');
    expect(id, startsWith(ServerLayout.folderPrefix));
    expect(shape(l), 'b [c a]');
    expect(l.folder(id!)!.collapsed, isFalse);
    // On a server inside a folder: joins that folder after it.
    expect(l.combine('b', 'c'), id);
    expect(shape(l), '[c b a]');
    // Never on itself, never a folder into a folder.
    expect(l.combine('a', 'a'), isNull);
    expect(l.combine(id, 'a'), isNull);
  });

  test('adding to a folder, at an index or at the end', () {
    final l = ServerLayout.fromOrder(['a', 'b', 'c', 'd']);
    final f = l.combine('b', 'a')!;
    expect(l.addToFolder('c', f), isTrue);
    expect(shape(l), '[a b c] d');
    expect(l.addToFolder('d', f, index: 0), isTrue);
    expect(shape(l), '[d a b c]');
    // Reordering inside the same folder.
    expect(l.addToFolder('d', f, index: 3), isTrue);
    expect(shape(l), '[a b d c]');
    expect(l.addToFolder('zz', f), isFalse);
    expect(l.addToFolder('a', 'folder:none'), isFalse);
  });

  test('moving before and after servers and folders', () {
    final l = ServerLayout.fromOrder(['a', 'b', 'c', 'd']);
    final f = l.combine('c', 'b')!;
    expect(shape(l), 'a [b c] d');
    expect(l.move('d', 'a', after: false), isTrue);
    expect(shape(l), 'd a [b c]');
    // Next to a server inside a folder: into the folder.
    expect(l.move('a', 'c', after: false), isTrue);
    expect(shape(l), 'd [b a c]');
    // Next to the folder itself: out of it.
    expect(l.move('b', f, after: true), isTrue);
    expect(shape(l), 'd [a c] b');
    // Folders move whole, and next to an inner server means next to its folder.
    expect(l.move(f, 'd', after: false), isTrue);
    expect(shape(l), '[a c] d b');
    expect(l.move(f, 'a', after: true), isFalse);
    expect(l.move('a', 'a', after: true), isFalse);
    expect(l.move('x', 'a', after: true), isFalse);
    expect(l.moveToEnd(f), isTrue);
    expect(shape(l), 'd b [a c]');
    expect(l.moveToEnd('a'), isTrue);
    expect(shape(l), 'd b [c] a');
  });

  test('dragging the last server out removes the folder', () {
    final l = ServerLayout.fromOrder(['a', 'b']);
    final f = l.combine('b', 'a')!;
    l.move('a', f, after: false);
    expect(shape(l), 'a [b]');
    l.move('b', 'a', after: true);
    expect(shape(l), 'a b');
    expect(l.folders, isEmpty);
  });

  test('new folder, take out, dissolve', () {
    final l = ServerLayout.fromOrder(['a', 'b', 'c']);
    final f = l.newFolder('b', name: 'Oyun')!;
    expect(shape(l), 'a [b] c');
    expect(l.folder(f)!.name, 'Oyun');
    l.addToFolder('c', f);
    l.addToFolder('a', f);
    expect(shape(l), '[b c a]');
    expect(l.removeFromFolder('c'), isTrue);
    expect(shape(l), '[b a] c');
    expect(l.removeFromFolder('c'), isFalse);
    // A new folder from a server already in a folder: right after the old one.
    final g = l.newFolder('a')!;
    expect(shape(l), '[b] [a] c');
    expect(l.dissolve(f), isTrue);
    expect(l.dissolve(g), isTrue);
    expect(shape(l), 'b a c');
    expect(l.dissolve(g), isFalse);
  });

  test('rename, colour, collapse', () {
    final l = ServerLayout.fromOrder(['a', 'b']);
    final f = l.combine('b', 'a')!;
    expect(l.rename(f, '  Arkadaşlar  '), isTrue);
    expect(l.folder(f)!.name, 'Arkadaşlar');
    l.rename(f, 'x' * 80);
    expect(l.folder(f)!.name.length, 40);
    expect(l.setColor(f, 0xFFE91E63), isTrue);
    expect(l.folder(f)!.color, 0xFFE91E63);
    l.setColor(f, null);
    expect(l.folder(f)!.color, isNull);
    expect(l.setCollapsed(f, true), isTrue);
    expect(l.setCollapsed(f, true), isFalse);
    expect(l.rename('folder:none', 'x'), isFalse);
  });

  test('one step up and down (keyboard)', () {
    final l = ServerLayout.fromOrder(['a', 'b', 'c', 'd']);
    final f = l.combine('c', 'b')!;
    expect(shape(l), 'a [b c] d');
    expect(l.canMove('a', up: true), isFalse);
    expect(l.step('a', up: true), isFalse);
    // A top-level server steps over a whole folder.
    expect(l.step('a', up: false), isTrue);
    expect(shape(l), '[b c] a d');
    // Inside a folder: among neighbours, out at the edges.
    expect(l.step('b', up: false), isTrue);
    expect(shape(l), '[c b] a d');
    expect(l.step('b', up: false), isTrue);
    expect(shape(l), '[c] b a d');
    expect(l.step('c', up: true), isTrue);
    expect(shape(l), 'c b a d');
    expect(l.folder(f), isNull);
    // Folders step too.
    final g = l.combine('d', 'a')!;
    expect(l.step(g, up: true), isTrue);
    expect(shape(l), 'c [a d] b');
    expect(l.canMove('d', up: false), isTrue);
  });

  test('persistence round trip and damaged data', () {
    final l = ServerLayout.fromOrder(['a', 'b', 'c']);
    final f = l.combine('c', 'b')!;
    l
      ..rename(f, 'İş')
      ..setColor(f, 0xFF43B581)
      ..setCollapsed(f, true);
    final text = jsonEncode(l.toJson());
    final r = ServerLayout.fromJson(jsonDecode(text));
    expect(shape(r), 'a [b c]');
    expect(r.folder(f)!.name, 'İş');
    expect(r.folder(f)!.color, 0xFF43B581);
    expect(r.folder(f)!.collapsed, isTrue);
    expect(r.serverIds, ['a', 'b', 'c']);

    final bad = ServerLayout.fromJson([
      'a',
      'a', // duplicate
      7,
      {'id': 'nope', 'servers': ['x']}, // not a folder id
      {'id': 'folder:1', 'servers': ['b', 'a', 'folder:2', 3]}, // a is already used
      {'id': 'folder:2', 'servers': []}, // empty
      {'id': 'folder:3', 'name': 5, 'color': 'red', 'servers': ['c']},
    ]);
    expect(shape(bad), 'a [b] [c]');
    expect(bad.folder('folder:3')!.name, '');
    expect(bad.folder('folder:3')!.color, isNull);
    expect(ServerLayout.fromJson({'x': 1}).entries, isEmpty);
    // Unknown ids from another device's copy disappear on sync.
    bad.sync(['c', 'd']);
    expect(shape(bad), '[c] d');
  });
}
