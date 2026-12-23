// Roles and permissions on Magnup servers (karar 0039). The server decides; these
// helpers only decide which buttons to show. Bits mirror crates/magnupd/src/perms.rs.

import 'package:flutter/material.dart';

import 'models.dart';

class P {
  static const view = 1 << 0;
  static const send = 1 << 1;
  static const threads = 1 << 2;
  static const attach = 1 << 3;
  static const embed = 1 << 4;
  static const react = 1 << 5;
  static const emoji = 1 << 6;
  static const mentionAll = 1 << 7;
  static const manageMessages = 1 << 8;
  static const mute = 1 << 9;
  static const kick = 1 << 10;
  static const ban = 1 << 11;
  static const manageChannel = 1 << 12;
  static const manageRoles = 1 << 13;
  static const connect = 1 << 14;
  static const speak = 1 << 15;
  static const video = 1 << 16;
  static const screen = 1 << 17;
  static const voiceModerate = 1 << 18;
  static const invite = 1 << 19;
  static const audit = 1 << 20;
  static const manageServer = 1 << 21;
  static const createChannels = 1 << 22;
  static const polls = 1 << 23;
  static const voiceMessages = 1 << 24;
  static const reports = 1 << 25;
  static const admin = 1 << 26;
  static const events = 1 << 27;
  static const manageEvents = 1 << 28;
  static const games = 1 << 29;
  static const manageGames = 1 << 30;
  /// Toplu mesaj silme (karar 0050 §L).
  static const purge = 1 << 31;
  static const all = 0xFFFFFFFF; // 32 bits (purge is bit 31)
}

class MRole {
  MRole({
    required this.id,
    required this.name,
    this.color,
    this.icon,
    required this.position,
    required this.perms,
    this.hoist = false,
    this.mentionable = false,
    this.builtin,
  });

  factory MRole.fromJson(Map<String, dynamic> j) => MRole(
        id: (j['id'] as num).toInt(),
        name: j['name'] as String? ?? '',
        color: j['color'] as String?,
        icon: j['icon'] as String?,
        position: (j['position'] as num?)?.toInt() ?? 0,
        perms: (j['perms'] as num?)?.toInt() ?? 0,
        hoist: j['hoist'] == true,
        mentionable: j['mentionable'] == true,
        builtin: j['builtin'] as String?,
      );

  final int id;
  final String name;
  final String? color;
  final String? icon;
  final int position;
  final int perms;
  final bool hoist;
  final bool mentionable;
  final String? builtin;

  bool get everyone => builtin == 'everyone';

  Color? get colorValue {
    final c = color;
    if (c == null || c.length != 7) return null;
    final v = int.tryParse(c.substring(1), radix: 16);
    return v == null ? null : Color(0xFF000000 | v);
  }
}

class MCategory {
  MCategory(this.id, this.name, this.position);
  final int id;
  final String name;
  final int position;
}

class PermDef {
  PermDef(this.bit, this.key, this.label, this.group, this.channel);
  factory PermDef.fromJson(Map<String, dynamic> j) =>
      PermDef((j['bit'] as num).toInt(), j['key'] as String, j['label'] as String, j['group'] as String, j['channel'] == true);
  final int bit;
  final String key;
  final String label;
  final String group;

  /// May be overridden per channel.
  final bool channel;
}

extension MagnupRoles on AccountSession {
  MRole? role(int id) => roles.where((r) => r.id == id).firstOrNull;

  bool isOwnerName(String user) => serverRoles[user.toLowerCase()] == 'owner';

  /// Role ids of a person (@herkes not included).
  List<int> rolesOf(String user) => userRoles[user.toLowerCase()] ?? const [];

  /// Their roles, highest first.
  List<MRole> rolesSorted(String user) {
    final ids = rolesOf(user);
    return roles.where((r) => ids.contains(r.id)).toList()..sort((a, b) => b.position.compareTo(a.position));
  }

  /// The colour of their name: their highest role that has one.
  Color? nameColor(String user) {
    for (final r in rolesSorted(user)) {
      final c = r.colorValue;
      if (c != null) return c;
    }
    return null;
  }

  /// The group they are listed under: their highest "show separately" role.
  MRole? hoistedRole(String user) => rolesSorted(user).where((r) => r.hoist).firstOrNull;

  /// Rank for acting on someone, as the server counts it.
  int rankOf(String user) {
    if (isOwnerName(user)) return 1 << 40;
    final r = rolesSorted(user);
    return r.isEmpty ? 0 : r.first.position;
  }

  /// Rank inside a channel: managers sit just above others with the same roles.
  int channelRank(Buffer? b, String user) {
    final manager = b?.members.any((m) => m.nick.toLowerCase() == user.toLowerCase() && m.prefixes.contains('%')) ?? false;
    return rankOf(user) * 2 + (manager ? 1 : 0);
  }

  bool outranks(Buffer? b, String target) => target.toLowerCase() != (nick ?? '').toLowerCase() && channelRank(b, nick ?? '') > channelRank(b, target);

  /// Do I have `bit` here? In a channel the server sends my effective permissions.
  bool can(int bit, [Buffer? b]) {
    if (!isMagnup) return false;
    final p = b != null && b.isChannel ? b.perms : perms;
    return p & bit == bit;
  }
}
