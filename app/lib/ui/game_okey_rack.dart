// The player's own rack arrangement (karar 0044, 0047): where each tile stands on the
// two-tier ıstaka, kept on this device only. A slot is `tier * 100 + column`. A phone held
// upright has 11 columns a tier, a desktop 15; a phone on its side has a single long tier.
// When the shape changes the tiles keep their order ([reflow]).

typedef Slots = Map<int, int>;

int slotOf(int tier, int col) => tier * 100 + col;
int tierOf(int slot) => slot ~/ 100;
int colOf(int slot) => slot % 100;

/// A tile as the arranger sees it. A false joker takes the okey's face; the okey itself
/// is wild.
class RackPiece {
  RackPiece(this.id, this.c, this.n, {this.wild = false});
  final int id;
  final int c, n;
  final bool wild;

  static RackPiece of(Map<String, dynamic> t, Map<String, dynamic>? okey) {
    final id = (t['id'] as num).toInt();
    final oc = (okey?['c'] as num?)?.toInt() ?? 0, on = (okey?['n'] as num?)?.toInt() ?? 1;
    if (t['fake'] == true) return RackPiece(id, oc, on);
    final c = (t['c'] as num).toInt(), n = (t['n'] as num).toInt();
    return RackPiece(id, c, n, wild: okey != null && c == oc && n == on);
  }
}

/// Keeps known tiles where they are, drops tiles that left the hand, moves tiles beyond
/// [cols] back in, and puts new tiles at [prefer] (if given) or after the last tile.
Slots reconcile(Slots pos, Iterable<int> ids, int cols, {Map<int, int> prefer = const {}, int tiers = 2}) {
  final keep = ids.toSet();
  var out = <int, int>{
    for (final e in pos.entries)
      if (keep.contains(e.key) && colOf(e.value) < cols && tierOf(e.value) < tiers) e.key: e.value,
  };
  // Two tiles on one slot (should not happen): the later one moves.
  final seen = <int>{};
  for (final id in out.keys.toList()) {
    if (!seen.add(out[id]!)) out.remove(id);
  }
  for (final id in ids) {
    if (out.containsKey(id)) continue;
    final p = prefer[id];
    if (p != null && colOf(p) < cols && tierOf(p) < tiers) {
      out = placeAt(out, id, p, cols, tiers: tiers);
    } else {
      final s = slotForNew(out, cols, tiers: tiers);
      if (s != null) out[id] = s;
    }
  }
  return out;
}

/// Where a newly drawn tile goes: right after the last tile on the lower tier, else after
/// the last on the upper tier, else the first free slot.
int? slotForNew(Slots pos, int cols, {int tiers = 2}) {
  final used = pos.values.toSet();
  for (final tier in [if (tiers > 1) 1, 0]) {
    var last = -1;
    for (final s in used) {
      if (tierOf(s) == tier && colOf(s) > last) last = colOf(s);
    }
    if (last + 1 < cols && !used.contains(slotOf(tier, last + 1))) return slotOf(tier, last + 1);
  }
  for (var tier = 0; tier < tiers; tier++) {
    for (var c = 0; c < cols; c++) {
      if (!used.contains(slotOf(tier, c))) return slotOf(tier, c);
    }
  }
  return null;
}

/// Puts [id] on [slot]. A tile already there makes room: the tiles between it and the
/// nearest gap on the same tier slide one step towards that gap. With no gap on the tier
/// the two tiles change places.
Slots placeAt(Slots pos, int id, int slot, int cols, {int tiers = 2}) {
  final out = Map<int, int>.of(pos)..remove(id);
  final from = pos[id];
  final byslot = {for (final e in out.entries) e.value: e.key};
  if (!byslot.containsKey(slot)) {
    out[id] = slot;
    return out;
  }
  final tier = tierOf(slot), col = colOf(slot);
  int? right, left;
  for (var c = col + 1; c < cols; c++) {
    if (!byslot.containsKey(slotOf(tier, c))) {
      right = c;
      break;
    }
  }
  for (var c = col - 1; c >= 0; c--) {
    if (!byslot.containsKey(slotOf(tier, c))) {
      left = c;
      break;
    }
  }
  if (right == null && left == null) {
    final other = byslot[slot]!;
    if (from != null) {
      out[other] = from;
    } else {
      out.remove(other);
      final s = slotForNew(out..[id] = slot, cols, tiers: tiers);
      if (s != null) out[other] = s;
    }
    out[id] = slot;
    return out;
  }
  final goRight = left == null || (right != null && right - col <= col - left);
  if (goRight) {
    for (var c = right! - 1; c >= col; c--) {
      final t = byslot[slotOf(tier, c)];
      if (t != null) out[t] = slotOf(tier, c + 1);
    }
  } else {
    for (var c = left + 1; c <= col; c++) {
      final t = byslot[slotOf(tier, c)];
      if (t != null) out[t] = slotOf(tier, c - 1);
    }
  }
  out[id] = slot;
  return out;
}

enum RackSort { series, pairs, numbers }

/// Arranges the whole hand: groups first (runs and sets, or pairs), then the rest by
/// colour, the okeys last; a gap between groups when there is room.
Slots arrange(List<RackPiece> hand, int cols, RackSort how, {int tiers = 2}) {
  final wild = [for (final p in hand) if (p.wild) p];
  var rest = [for (final p in hand) if (!p.wild) p];
  final groups = <List<RackPiece>>[];
  switch (how) {
    case RackSort.series:
      final a = _groupsRunsFirst(rest), b = _groupsSetsFirst(rest);
      int used(List<List<RackPiece>> g) => g.fold(0, (s, x) => s + x.length);
      groups.addAll(used(b) > used(a) ? b : a);
    case RackSort.pairs:
      final byFace = <int, List<RackPiece>>{};
      for (final p in rest) {
        byFace.putIfAbsent(p.c * 100 + p.n, () => []).add(p);
      }
      final keys = byFace.keys.toList()..sort();
      for (final k in keys) {
        final l = byFace[k]!;
        while (l.length >= 2) {
          groups.add([l.removeAt(0), l.removeAt(0)]);
        }
      }
    case RackSort.numbers:
      final byN = <int, List<RackPiece>>{};
      for (final p in rest) {
        byN.putIfAbsent(p.n, () => []).add(p);
      }
      for (final n in byN.keys.toList()..sort()) {
        groups.add(byN[n]!..sort((x, y) => x.c.compareTo(y.c)));
      }
  }
  final grouped = {for (final g in groups) for (final p in g) p.id};
  rest = [for (final p in rest) if (!grouped.contains(p.id)) p]..sort((x, y) => x.c != y.c ? x.c.compareTo(y.c) : x.n.compareTo(y.n));
  final loose = <List<RackPiece>>[];
  for (final p in rest) {
    if (loose.isEmpty || loose.last.first.c != p.c) {
      loose.add([p]);
    } else {
      loose.last.add(p);
    }
  }
  final all = [...groups, ...loose, if (wild.isNotEmpty) wild];
  return _lay(all, cols, tiers, gaps: true) ?? _lay(all, cols, tiers, gaps: false) ?? _flat([for (final g in all) ...g], cols);
}

/// The same tiles in the same order on a rack of another shape: read left to right, upper
/// tier first, and laid again keeping one gap where there was one (if they fit).
Slots reflow(Slots pos, int cols, {int tiers = 2}) {
  final order = pos.entries.toList()..sort((a, b) => a.value.compareTo(b.value));
  final groups = <List<int>>[];
  int? prev;
  for (final e in order) {
    final s = e.value;
    if (prev == null || tierOf(prev) != tierOf(s) || colOf(s) != colOf(prev) + 1) groups.add([]);
    groups.last.add(e.key);
    prev = s;
  }
  Slots? lay(bool gaps) {
    final out = <int, int>{};
    var tier = 0, col = 0;
    for (final g in groups) {
      final need = g.length + (col > 0 && gaps ? 1 : 0);
      if (col + need > cols) {
        if (g.length > cols) return null;
        tier++;
        col = 0;
        if (tier >= tiers) return null;
      } else if (col > 0 && gaps) {
        col++;
      }
      for (final id in g) {
        out[id] = slotOf(tier, col++);
      }
    }
    return out;
  }

  final flat = [for (final g in groups) ...g];
  return lay(true) ?? lay(false) ?? {for (var i = 0; i < flat.length; i++) flat[i]: slotOf(i ~/ cols, i % cols)};
}

Slots? _lay(List<List<RackPiece>> groups, int cols, int tiers, {required bool gaps}) {
  final out = <int, int>{};
  var tier = 0, col = 0;
  for (final g in groups) {
    final need = g.length + (col > 0 && gaps ? 1 : 0);
    if (col + need > cols) {
      if (g.length > cols) return null;
      tier++;
      col = 0;
      if (tier >= tiers) return null;
    } else if (col > 0 && gaps) {
      col++;
    }
    for (final p in g) {
      out[p.id] = slotOf(tier, col++);
    }
  }
  return out;
}

Slots _flat(List<RackPiece> all, int cols) => {for (var i = 0; i < all.length; i++) all[i].id: slotOf(i ~/ cols, i % cols)};

/// Runs of one colour (3+, 12-13-1 allowed), longest first.
List<List<RackPiece>> _runs(List<RackPiece> pool) {
  final out = <List<RackPiece>>[];
  final left = List<RackPiece>.of(pool);
  while (true) {
    List<RackPiece>? best;
    for (var c = 0; c < 4; c++) {
      final byN = <int, RackPiece>{};
      for (final p in left) {
        if (p.c == c) byN.putIfAbsent(p.n, () => p);
      }
      // Positions 1..14, where 14 is the 1 after 13.
      var cur = <RackPiece>[];
      for (var pos = 1; pos <= 14; pos++) {
        final n = pos == 14 ? 1 : pos;
        final p = byN[n];
        final reused = pos == 14 && cur.isNotEmpty && cur.first.n == 1;
        if (p != null && !reused) {
          cur.add(p);
        } else {
          if (cur.length >= 3 && (best == null || cur.length > best.length)) best = cur;
          cur = p != null ? [p] : [];
        }
      }
      if (cur.length >= 3 && (best == null || cur.length > best.length)) best = cur;
    }
    if (best == null) break;
    out.add(best);
    final ids = {for (final p in best) p.id};
    left.removeWhere((p) => ids.contains(p.id));
  }
  return out;
}

/// Sets: one number in 3 or 4 different colours.
List<List<RackPiece>> _sets(List<RackPiece> pool) {
  final out = <List<RackPiece>>[];
  final left = List<RackPiece>.of(pool);
  for (var n = 1; n <= 13; n++) {
    while (true) {
      final byC = <int, RackPiece>{};
      for (final p in left) {
        if (p.n == n) byC.putIfAbsent(p.c, () => p);
      }
      if (byC.length < 3) break;
      final g = [for (final c in byC.keys.toList()..sort()) byC[c]!];
      out.add(g);
      final ids = {for (final p in g) p.id};
      left.removeWhere((p) => ids.contains(p.id));
    }
  }
  return out;
}

List<RackPiece> _minus(List<RackPiece> pool, List<List<RackPiece>> groups) {
  final ids = {for (final g in groups) for (final p in g) p.id};
  return [for (final p in pool) if (!ids.contains(p.id)) p];
}

List<List<RackPiece>> _groupsRunsFirst(List<RackPiece> pool) {
  final r = _runs(pool);
  return [...r, ..._sets(_minus(pool, r))];
}

List<List<RackPiece>> _groupsSetsFirst(List<RackPiece> pool) {
  final s = _sets(pool);
  return [..._runs(_minus(pool, s)), ...s];
}
