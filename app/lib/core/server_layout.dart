// Order of the server rail and its folders (karar 0051 §C). Magnup servers and IRC networks
// share one list; a folder holds one or more of them, has an optional name and colour and can
// be collapsed. The layout lives on this device only (inside ui_prefs.json): accounts unknown
// to it are appended at the end, accounts that are gone vanish from it, and a folder left
// empty disappears.

import 'dart:math';

/// One top-level row of the rail: a single server or a folder.
sealed class RailEntry {
  const RailEntry();
  String get id;
}

class RailServer extends RailEntry {
  RailServer(this.id);
  @override
  final String id;
}

class RailFolder extends RailEntry {
  RailFolder({required this.id, this.name = '', this.color, this.collapsed = true, List<String>? servers})
      : servers = servers ?? [];
  @override
  final String id;
  String name;

  /// ARGB colour, null for the default accent.
  int? color;
  bool collapsed;
  final List<String> servers;
}

class ServerLayout {
  ServerLayout([List<RailEntry>? entries]) : entries = entries ?? [];

  /// Top-level rows in display order.
  final List<RailEntry> entries;

  static const folderPrefix = 'folder:';
  static final _rand = Random();

  /// The layout of a device that has none yet: the accounts in their old order, no folders.
  factory ServerLayout.fromOrder(Iterable<String> ids) => ServerLayout([for (final id in ids) RailServer(id)]);

  /// Reads the stored layout; anything unreadable is skipped. Null (nothing stored) gives an
  /// empty layout which [sync] then fills in the accounts' own order (migration).
  factory ServerLayout.fromJson(Object? j) {
    final out = ServerLayout();
    if (j is! List) return out;
    final seen = <String>{};
    for (final e in j) {
      if (e is String) {
        if (seen.add(e)) out.entries.add(RailServer(e));
      } else if (e is Map) {
        final id = e['id'];
        final list = e['servers'];
        if (id is! String || !id.startsWith(folderPrefix) || list is! List || !seen.add(id)) continue;
        final f = RailFolder(
          id: id,
          name: e['name'] is String ? e['name'] as String : '',
          color: (e['color'] is num) ? (e['color'] as num).toInt() : null,
          collapsed: e['collapsed'] != false,
          servers: [for (final s in list) if (s is String && !s.startsWith(folderPrefix) && seen.add(s)) s],
        );
        if (f.servers.isNotEmpty) out.entries.add(f);
      }
    }
    return out;
  }

  List<Object> toJson() => [
        for (final e in entries)
          switch (e) {
            RailServer() => e.id,
            RailFolder() => {
                'id': e.id,
                if (e.name.isNotEmpty) 'name': e.name,
                if (e.color != null) 'color': e.color,
                'collapsed': e.collapsed,
                'servers': List<String>.of(e.servers),
              },
          },
      ];

  /// Every server in display order, folders flattened.
  List<String> get serverIds => [
        for (final e in entries)
          ...switch (e) {
            RailServer() => [e.id],
            RailFolder() => e.servers,
          },
      ];

  List<RailFolder> get folders => entries.whereType<RailFolder>().toList();

  RailFolder? folder(String id) {
    for (final e in entries) {
      if (e is RailFolder && e.id == id) return e;
    }
    return null;
  }

  /// The folder holding [serverId], null when it is at the top level (or unknown).
  RailFolder? folderOf(String serverId) {
    for (final e in entries) {
      if (e is RailFolder && e.servers.contains(serverId)) return e;
    }
    return null;
  }

  bool contains(String id) => id.startsWith(folderPrefix) ? folder(id) != null : serverIds.contains(id);

  /// Brings the layout in line with the accounts that exist: new ones go to the end, removed
  /// ones disappear (and so does a folder left empty). Returns whether anything changed.
  bool sync(Iterable<String> accountIds) {
    final want = accountIds.toSet();
    var changed = false;
    entries.removeWhere((e) {
      if (e is RailServer && !want.contains(e.id)) return changed = true;
      return false;
    });
    for (final f in folders) {
      final before = f.servers.length;
      f.servers.removeWhere((s) => !want.contains(s));
      if (f.servers.length != before) changed = true;
    }
    if (_dropEmpty()) changed = true;
    final have = serverIds.toSet();
    for (final id in accountIds) {
      if (have.add(id)) {
        entries.add(RailServer(id));
        changed = true;
      }
    }
    return changed;
  }

  bool _dropEmpty() {
    final n = entries.length;
    entries.removeWhere((e) => e is RailFolder && e.servers.isEmpty);
    return entries.length != n;
  }

  String _newFolderId() {
    while (true) {
      final id = '$folderPrefix${DateTime.now().millisecondsSinceEpoch.toRadixString(36)}${_rand.nextInt(1 << 20).toRadixString(36)}';
      if (folder(id) == null) return id;
    }
  }

  /// Takes [serverId] out of wherever it is. Folders left empty stay until [_dropEmpty], so an
  /// anchor inside them can still be found.
  bool _detachServer(String serverId) {
    final i = entries.indexWhere((e) => e is RailServer && e.id == serverId);
    if (i >= 0) {
      entries.removeAt(i);
      return true;
    }
    for (final f in folders) {
      if (f.servers.remove(serverId)) return true;
    }
    return false;
  }

  /// Moves a server or a folder ([dragId]) next to [targetId] (a server or a folder).
  /// A folder dropped next to a server inside a folder goes next to that folder: folders
  /// are never nested. Returns whether the layout changed.
  bool move(String dragId, String targetId, {required bool after}) {
    if (dragId == targetId || !contains(dragId) || !contains(targetId)) return false;
    final before = _signature();
    if (dragId.startsWith(folderPrefix)) {
      final f = folder(dragId)!;
      final anchor = targetId.startsWith(folderPrefix) ? targetId : (folderOf(targetId)?.id ?? targetId);
      if (anchor == dragId) return false;
      entries.remove(f);
      final i = entries.indexWhere((e) => e.id == anchor);
      entries.insert(after ? i + 1 : i, f);
    } else {
      _detachServer(dragId);
      final inFolder = targetId.startsWith(folderPrefix) ? null : folderOf(targetId);
      if (inFolder != null) {
        final i = inFolder.servers.indexOf(targetId);
        inFolder.servers.insert(after ? i + 1 : i, dragId);
      } else {
        final i = entries.indexWhere((e) => e.id == targetId);
        entries.insert(after ? i + 1 : i, RailServer(dragId));
      }
      _dropEmpty();
    }
    return _signature() != before;
  }

  /// Moves a server or folder to the very end of the top level.
  bool moveToEnd(String dragId) {
    if (!contains(dragId)) return false;
    final before = _signature();
    if (dragId.startsWith(folderPrefix)) {
      final f = folder(dragId)!;
      entries
        ..remove(f)
        ..add(f);
    } else {
      _detachServer(dragId);
      entries.add(RailServer(dragId));
      _dropEmpty();
    }
    return _signature() != before;
  }

  /// Drops server [serverId] onto server [targetId]. At the top level the two become a new
  /// folder in the target's place; inside a folder the server joins it after the target.
  /// Returns the folder's id, null when nothing happened.
  String? combine(String serverId, String targetId) {
    if (serverId == targetId || serverId.startsWith(folderPrefix) || !contains(serverId) || !contains(targetId)) return null;
    if (targetId.startsWith(folderPrefix)) return addToFolder(serverId, targetId) ? targetId : null;
    final existing = folderOf(targetId);
    if (existing != null) {
      move(serverId, targetId, after: true);
      return existing.id;
    }
    _detachServer(serverId);
    final i = entries.indexWhere((e) => e.id == targetId);
    final f = RailFolder(id: _newFolderId(), collapsed: false, servers: [targetId, serverId]);
    entries[i] = f;
    _dropEmpty();
    return f.id;
  }

  /// Puts a server into a folder, at [index] or at its end.
  bool addToFolder(String serverId, String folderId, {int? index}) {
    final f = folder(folderId);
    if (f == null || serverId.startsWith(folderPrefix) || !contains(serverId)) return false;
    final before = _signature();
    final old = f.servers.indexOf(serverId);
    _detachServer(serverId);
    var at = index ?? f.servers.length;
    if (old >= 0 && index != null && old < index) at -= 1;
    f.servers.insert(at.clamp(0, f.servers.length), serverId);
    _dropEmpty();
    return _signature() != before;
  }

  /// Wraps a server into a new folder of its own, in its place. Returns the folder id.
  String? newFolder(String serverId, {String name = '', int? color}) {
    if (serverId.startsWith(folderPrefix) || !contains(serverId)) return null;
    final old = folderOf(serverId);
    final f = RailFolder(id: _newFolderId(), name: name, color: color, collapsed: false, servers: [serverId]);
    if (old != null) {
      // Out of the old folder, right after it.
      old.servers.remove(serverId);
      entries.insert(entries.indexOf(old) + 1, f);
      _dropEmpty();
    } else {
      final i = entries.indexWhere((e) => e is RailServer && e.id == serverId);
      entries[i] = f;
    }
    return f.id;
  }

  /// Takes a server out of its folder and puts it right after the folder.
  bool removeFromFolder(String serverId) {
    final f = folderOf(serverId);
    if (f == null) return false;
    f.servers.remove(serverId);
    entries.insert(entries.indexOf(f) + 1, RailServer(serverId));
    _dropEmpty();
    return true;
  }

  /// Dissolves a folder: its servers take its place, in order.
  bool dissolve(String folderId) {
    final f = folder(folderId);
    if (f == null) return false;
    final i = entries.indexOf(f);
    entries
      ..removeAt(i)
      ..insertAll(i, [for (final s in f.servers) RailServer(s)]);
    return true;
  }

  bool rename(String folderId, String name) {
    final f = folder(folderId);
    if (f == null) return false;
    final n = name.trim();
    f.name = n.length > 40 ? n.substring(0, 40) : n;
    return true;
  }

  bool setColor(String folderId, int? color) {
    final f = folder(folderId);
    if (f == null) return false;
    f.color = color;
    return true;
  }

  bool setCollapsed(String folderId, bool collapsed) {
    final f = folder(folderId);
    if (f == null || f.collapsed == collapsed) return false;
    f.collapsed = collapsed;
    return true;
  }

  /// Can [id] move one step up / down (keyboard and menu use)?
  bool canMove(String id, {required bool up}) {
    if (!contains(id)) return false;
    final f = id.startsWith(folderPrefix) ? null : folderOf(id);
    // A server inside a folder can always step out of it at either edge.
    if (f != null) return true;
    final i = entries.indexWhere((e) => e.id == id);
    return up ? i > 0 : i < entries.length - 1;
  }

  /// One step up or down. Inside a folder a server moves among its neighbours and steps out
  /// at the edges; at the top level it steps over a whole folder without entering it.
  bool step(String id, {required bool up}) {
    if (!canMove(id, up: up)) return false;
    final f = id.startsWith(folderPrefix) ? null : folderOf(id);
    if (f != null) {
      final i = f.servers.indexOf(id);
      final j = up ? i - 1 : i + 1;
      if (j < 0 || j >= f.servers.length) {
        f.servers.removeAt(i);
        final fi = entries.indexOf(f);
        entries.insert(up ? fi : fi + 1, RailServer(id));
        _dropEmpty();
      } else {
        f.servers
          ..removeAt(i)
          ..insert(j, id);
      }
      return true;
    }
    final i = entries.indexWhere((e) => e.id == id);
    final e = entries.removeAt(i);
    entries.insert(up ? i - 1 : i + 1, e);
    return true;
  }

  String _signature() => toJson().toString();
}
