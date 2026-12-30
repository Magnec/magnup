// Guests over the protocol (5.2, PROTOCOL §43): coming in on the login screen, and for
// members calling guests in and letting them in.

part of 'app_state.dart';

extension MagnupGuests on AppState {
  /// The server has the "come in as a guest" button.
  bool guestButton(AccountSession s) => (s.serverInfo?['features'] as List<dynamic>?)?.contains('guest_button') ?? false;

  /// What is behind a link, or the button (`key` null): place, who calls, rules.
  Future<MagnupReply> guestInfo(String accountId, String? key) => mreq(accountId, 'auth.guest.info', {if (key != null) 'key': key});

  /// Comes in. While waiting to be let in, [AccountSession.guestWait] holds the token.
  Future<MagnupReply> guestEnter(String accountId, {String? key, required String name, required String device, Map<String, dynamic>? puzzle}) async {
    final solved = puzzle == null ? null : await solveGuestPuzzle(puzzle);
    // Before asking: `ready` may come right behind the answer.
    if (key != null) {
      guestLinkUsed = _linkMark(key);
      _savePrefs();
    }
    final r = await mreq(accountId, 'auth.guest', {
      if (key != null) 'key': key,
      'name': name,
      'rules': true,
      'device': device,
      if (solved != null) 'puzzle': solved,
    });
    final s = sessions[accountId];
    if (r.ok && s != null) {
      s.guestEnded = null;
      s.guestWait = r.r['waiting'] == true ? r.r['token'] as String? : null;
      changed();
    }
    return r;
  }

  /// The link this page was opened with is not used after all.
  void dropGuestLink() {
    pendingGuest = null;
    plat.forgetGuestKey();
    changed();
  }

  /// What is behind the table's link this page was opened with. A guest may come in with the
  /// same key where the table is open to them. An error to show, or null.
  Future<String?> loadTableCall(String accountId) async {
    final key = pendingTable;
    if (key == null) return null;
    final r = await mreq(accountId, 'auth.table', {'key': key});
    if (pendingTable != key) return null;
    if (r.ok) {
      tableCall = r.r;
      if (r.r['guests'] == true) pendingGuest = key;
    } else if (r.code != 'offline') {
      dropTableLink();
      return r.message;
    }
    changed();
    return null;
  }

  /// The table's link has done its work (or does not work).
  void dropTableLink() {
    pendingTable = tableCall = null;
    plat.forgetTableKey();
    changed();
  }

  static String _linkMark(String key) => const DartSha256().hashSync(utf8.encode(key)).bytes.take(8).map((b) => b.toRadixString(16).padLeft(2, '0')).join();

  /// Logged in: what becomes of the guest link this page was opened with, and of a visit
  /// that is now an account.
  void _guestLinkAfterReady(AccountSession s, bool wasGuest) {
    // The voice room was the guest's; the account starts outside it.
    if (wasGuest && s.guest == null && voice.accountId == s.info.id) unawaited(voice.drop());
    // A table's link: a member sits down with it (the page does that), a guest who came by
    // it as well; a visit that was on already is asked about, as with any other link.
    if (pendingTable != null && selectedAccount == s.info.id) {
      if (s.guest == null) {
        pendingGuest = null;
        return;
      }
      if (guestLinkUsed != _linkMark(pendingTable!)) pendingGuest = pendingTable;
    }
    final key = pendingGuest;
    if (key == null || selectedAccount != s.info.id) return;
    if (s.guest == null) {
      // Someone with an account opened a link for people without one.
      dropGuestLink();
      _notify(s, '', l10n.guestTitle, l10n.guestMemberLink);
    } else if (guestLinkUsed == _linkMark(key)) {
      dropGuestLink();
    }
    // Else a visit is on and this is another link: the page asks which one.
  }

  /// A guest starts in their channel (or at the tables), also after a reload.
  void _guestPlace(AccountSession s) {
    if (s.guest == null || selectedAccount != s.info.id) return;
    final b = s.find(selectedBuffer);
    if (selectedBuffer == '~games' || (selectedBuffer == '~home' && s.guest!.home) || (selectedBuffer.isNotEmpty && b != null && b.isChannel && b.joined)) return;
    final mine = s.buffers.values.where((x) => x.isChannel && x.joined).toList()..sort((x, y) => x.voiceRoom == y.voiceRoom ? x.name.compareTo(y.name) : (x.voiceRoom ? 1 : -1));
    // Someone called in starts where they were called to, not in a channel they only read
    // along; those who came by the button start at home.
    final first = mine.where((x) => !guestReads(x)).firstOrNull;
    if (s.guest!.home && (first == null || s.guest!.via == 'open')) return select(s.info.id, '~home');
    select(s.info.id, (first ?? mine.firstOrNull)?.name ?? '~games');
  }

  String get _guestDevice => plat.isWeb ? 'Magnup Web $version' : 'Magnup $version';

  /// An account from inside a visit: this same connection becomes the account's, and what
  /// was written as a guest goes with it. Null means "go on": with a code from the e-mail,
  /// or, on a server that does not ask for one, already as a member.
  Future<String?> guestRegister(String accountId, {required String username, required String email, required String password}) async {
    final r = await mreq(accountId, 'auth.register', {'username': username, 'email': email, 'password': password, 'device': _guestDevice});
    if (!r.ok) return r.message;
    return r.r['mail'] == 'failed' ? l10n.loginMailFailed : null;
  }

  Future<String?> guestVerify(String accountId, String username, String code) async {
    final r = await mreq(accountId, 'auth.verify', {'username': username, 'code': code, 'device': _guestDevice});
    return r.ok ? null : r.message;
  }

  /// Gives up waiting: closing the page would do the same after a few minutes.
  void guestStopWaiting(AccountSession s) {
    s.guestWait = null;
    dropGuestLink();
    unawaited(connect(s.info.id));
    changed();
  }

  /// The connection came back while waiting, or someone let us in.
  Future<void> _guestAgain(AccountSession s) async {
    final token = s.guestWait;
    if (token == null) return;
    final r = await mreq(s.info.id, 'auth.guest', {'token': token});
    if (s.guestWait != token) return;
    if (r.ok) {
      if (r.r['waiting'] != true) s.guestWait = null;
    } else if (r.code == 'unauthorized') {
      // Turned down or timed out while we were away.
      s.guestWait = null;
      s.guestEnded = 'refused';
    }
    changed();
  }

  /// True when the event was about guests.
  bool _guestEvent(AccountSession s, String ev, Map<String, dynamic> d) {
    switch (ev) {
      case 'guest.admitted':
        unawaited(_guestAgain(s));
      case 'guest.refused':
        s.guestWait = null;
        s.guestEnded = d['reason'] as String? ?? 'refused';
      case 'guest.ended':
        s.guestEnded = d['reason'] as String? ?? 'expired';
        s.guest = null;
        if (voice.accountId == s.info.id) unawaited(voice.drop());
      case 'guest.perms':
        s.guest?.can = {for (final e in ((d['can'] as Map?) ?? const {}).entries) '${e.key}': e.value == true};
        s.perms = (d['perms'] as num?)?.toInt() ?? s.perms;
        // Channel by channel since 5.4: one they only read stays that.
        final each = {for (final e in ((d['channels'] as Map?) ?? const {}).entries) '${e.key}'.toLowerCase(): (e.value as num).toInt()};
        for (final b in s.buffers.values) {
          if (b.isChannel && b.joined) b.perms = each[b.name.toLowerCase()] ?? s.perms | P.view;
        }
        if (s.guest?.home == true) {
          unawaited(loadGuestHome(s.info.id));
        } else {
          s.guestHome = null;
          if (selectedAccount == s.info.id && selectedBuffer == '~home') _guestPlace(s);
        }
      case 'guest.waiting':
        final g = (d['guest'] as Map?)?.cast<String, dynamic>();
        if (g == null) break;
        s.guestsWaiting = [...s.guestsWaiting.where((x) => x['id'] != g['id']), g];
        final place = ((g['places'] as List<dynamic>?) ?? const []).join(', ');
        _notify(s, place.startsWith('#') ? place : '', l10n.guestAtDoor('${g['name']}'), place);
      case 'guest.changed':
        if (d['may'] is bool) s.mayCallGuests = d['may'] == true;
        unawaited(loadGuests(s.info.id));
      default:
        return false;
    }
    return true;
  }

  /// A guest's home: who is around, what opens with an account, what is coming up.
  Future<void> loadGuestHome(String accountId) async {
    final s = sessions[accountId];
    if (s?.guest?.home != true) return;
    final r = await mreq(accountId, 'guest.home');
    if (!r.ok || s?.guest?.home != true) return;
    s!.guestHome = r.r;
    for (final u in (r.r['people'] as List<dynamic>? ?? const [])) {
      _magnupUser(s, (u as Map).cast<String, dynamic>());
    }
    changed();
  }

  /// Guests waiting and inside that I may decide about.
  Future<void> loadGuests(String accountId) async {
    final s = sessions[accountId];
    if (s == null || s.guest != null || !(s.serverInfo?['features'] as List<dynamic>? ?? const []).contains('guests')) return;
    final r = await mreq(accountId, 'guest.list');
    if (!r.ok) return;
    List<Map<String, dynamic>> list(String k) => [for (final x in (r.r[k] as List<dynamic>? ?? const [])) (x as Map).cast<String, dynamic>()];
    s.guestsWaiting = list('waiting');
    s.guestsInside = list('inside');
    changed();
  }

  /// `guest.admit`, `guest.refuse`, `guest.remove`. An error to show, or null.
  Future<String?> guestDecide(String accountId, String what, int id, {bool ban = false}) async {
    final r = await mreq(accountId, 'guest.$what', {'id': id, if (ban) 'ban': true});
    sessions[accountId]?.guestsWaiting.removeWhere((g) => g['id'] == id);
    changed();
    return r.ok ? null : r.message;
  }

  /// A guest sees names as they come up: whoever wrote is asked for once (picture, name).
  void _guestMeet(AccountSession s, String user) {
    if (s.guest == null || user.isEmpty || s.serverRoles.containsKey(user.toLowerCase()) || !s.guestAsked.add(user.toLowerCase())) return;
    unawaited(mreq(s.info.id, 'profile.get', {'user': user}).then((r) {
      final u = r.r['user'];
      if (r.ok && u is Map<String, dynamic>) {
        _magnupUser(s, u);
        changed();
      }
    }));
  }
}

/// A channel a guest only reads along: nothing of theirs goes in.
bool guestReads(Buffer b) => b.isChannel && !b.voiceRoom && b.perms & P.send == 0;

/// Finds the number that opens the button (PROTOCOL §43.2): SHA-256 of "salt:n" starting
/// with `bits` zero bits. In slices, so the page keeps moving.
Future<Map<String, dynamic>> solveGuestPuzzle(Map<String, dynamic> p) async {
  final salt = p['salt'] as String, bits = (p['bits'] as num).toInt();
  const sha = DartSha256();
  final watch = Stopwatch()..start();
  for (var n = 0;; n++) {
    final h = sha.hashSync(utf8.encode('$salt:$n')).bytes;
    var zero = 0;
    for (final b in h) {
      if (b == 0) {
        zero += 8;
        continue;
      }
      zero += 8 - b.bitLength;
      break;
    }
    if (zero >= bits) return {'salt': salt, 'n': n};
    if (watch.elapsedMilliseconds > 12) {
      await Future<void>.delayed(Duration.zero);
      watch.reset();
    }
  }
}
