// Magnup servers (magnup/1, protokol/PROTOCOL.md): turns protocol events into windows and
// lines, and user actions into requests. The Rust core only carries the traffic.

part of 'app_state.dart';

/// Answer to a Magnup request.
class MagnupReply {
  MagnupReply(this.ok, this.r, this.err);
  final bool ok;
  final Map<String, dynamic> r;
  final Map<String, dynamic> err;

  String get code => err['code'] as String? ?? '';

  /// An explanation for the user. 4.0 servers send `msg` already in the connection's
  /// language (with `key`); for older servers the app words it from the code.
  String get message {
    final msg = err['msg'] as String? ?? '';
    if (err['key'] != null && msg.isNotEmpty) return msg;
    return magnupErrorText(code, msg);
  }
}

String magnupErrorText(String code, String fallback) => switch (code) {
      'offline' => l10n.commonNotConnected,
      'unauthorized' => fallback.startsWith('Wrong username') ? l10n.errWrongLogin : l10n.errSignInFirst,
      'forbidden' => switch (fallback) {
          String f when f.contains('Registration is closed') => l10n.errRegClosed,
          String f when f.contains('topic') => l10n.errTopicOps,
          String f when f.contains('invites') => l10n.errInvitesAdmins,
          String f when f.contains('below') => l10n.errBelowRole,
          String f when f.contains('ban') => l10n.errBanAop,
          String f when f.contains('kick') => l10n.errKickOp,
          String f when f.contains('edit') => l10n.errEditOwn,
          String f when f.contains('delete') => l10n.errCantDelete,
          _ => l10n.errNoPermission,
        },
      'not_found' => fallback.startsWith('No user') ? l10n.errNoUser : (fallback.startsWith('No channel') ? l10n.errNoChannel : l10n.errNotFound),
      'conflict' => fallback.contains('username') ? l10n.errUsernameTaken : (fallback.contains('e-mail') ? l10n.errEmailTaken : l10n.errAlreadyDone),
      'rate_limited' => fallback.contains('code') ? l10n.errWaitCode : l10n.errSlowDown,
      'invalid_code' => l10n.errWrongCode,
      'expired' => l10n.errCodeExpired,
      'unverified' => l10n.errVerifyEmail,
      'invite_required' => fallback.contains('not valid') ? l10n.errInviteInvalid : l10n.errInviteRequired,
      'banned' => l10n.errBanned,
      'muted' => l10n.errMuted,
      'verification' => fallback.contains('rules') ? l10n.errAcceptRules : l10n.errNewMemberWait,
      'totp_required' => l10n.errTotpRequired,
      'password_required' => l10n.errPasswordRequired,
      'not_member' => l10n.errNotMember,
      'too_large' => fallback.contains('Password') ? l10n.errPwTooLong : l10n.errTooLarge,
      'upload' => fallback,
      'bad_request' => switch (fallback) {
          String f when f.contains('Password must be') => l10n.errPwShort,
          String f when f.contains('Username') => l10n.errUsernameRule,
          String f when f.contains('e-mail') => l10n.errEmailBad,
          String f when f.contains('Channel names') => l10n.errChannelName,
          String f when f.contains('yourself') => l10n.errSelfMsg,
          String f when f.contains('empty') => l10n.errEmptyMsg,
          _ => l10n.errInvalid(fallback),
        },
      _ => fallback.isEmpty ? l10n.errGeneric : fallback,
    };

/// A member of a Magnup channel (karar 0039). `role` is the group in the member list:
/// "Owner", "r<id>" for their highest "show separately" role, "Manager" for a channel
/// manager, "Vip" for a channel's VIP (5.3, IRC's +v), otherwise "Member". `prefixes` has `~`
/// for the owner, `%` for a manager and `+` for a VIP.
Member magnupMember(Map<String, dynamic> m, AccountSession s) {
  final user = m['user'] as String? ?? '';
  final owner = s.isOwnerName(user);
  final manager = (m['role'] as String? ?? 'member') == 'manager';
  final vip = m['vip'] == true;
  final hoisted = s.hoistedRole(user);
  final role = owner ? 'Owner' : (hoisted != null ? 'r${hoisted.id}' : (manager ? 'Manager' : (vip ? 'Vip' : 'Member')));
  final st = s.presence[user.toLowerCase()];
  return Member(nick: user, role: role, prefixes: '${owner ? '~' : ''}${manager ? '%' : ''}${vip ? '+' : ''}', away: st == 'away' || st == 'dnd', offline: st == null);
}

/// Order of member-list groups: owner, roles by position, channel managers, VIPs, everyone else.
int magnupGroupRank(AccountSession s, String group) {
  if (group == 'Owner') return 1 << 40;
  if (group.startsWith('r')) return 4 + 2 * (s.role(int.tryParse(group.substring(1)) ?? -1)?.position ?? 0);
  if (group == 'Manager') return 2;
  if (group == 'Vip') return 1;
  return 0;
}

extension MagnupOps on AppState {
  // ------------------------------------------------------------------ requests

  Future<MagnupReply> mreq(String accountId, String method, [Map<String, dynamic> params = const {}, Duration timeout = const Duration(seconds: 30)]) {
    final req = ++_magnupReq;
    final c = Completer<MagnupReply>();
    _magnupPending[req] = c;
    // Sign-in requests carry the app's language (docs/COK-DIL.md §4).
    if (method.startsWith('auth.')) params = {...params, 'locale': L10n.tag};
    _call({'cmd': 'magnup_request', 'id': accountId, 'req': req, 'm': method, 'p': params});
    return c.future.timeout(timeout, onTimeout: () {
      _magnupPending.remove(req);
      return MagnupReply(false, {}, {'code': 'offline', 'msg': 'timeout'});
    });
  }

  Future<MagnupReply> _mupload(String accountId, String path, String kind) {
    final req = ++_magnupReq;
    final c = Completer<MagnupReply>();
    _magnupPending[req] = c;
    _call({'cmd': 'magnup_upload', 'id': accountId, 'req': req, 'path': path, 'kind': kind});
    return c.future.timeout(const Duration(minutes: 3), onTimeout: () {
      _magnupPending.remove(req);
      return MagnupReply(false, {}, {'code': 'upload', 'msg': l10n.uploadTimeout});
    });
  }

  /// `#kanal` stays, a person's window `ayse` becomes `@ayse`.
  String _target(String buffer) => buffer.startsWith('#') ? buffer : '@$buffer';

  /// `@ayse` → window `ayse`; `#kanal` → `#kanal`.
  String _bufferOf(String target) => target.startsWith('@') ? target.substring(1) : target;

  /// Nudge or animation on a Magnup server (`fun.send`); nothing is stored.
  Future<void> _magnupFun(String accountId, String buffer, String kind, [String? name]) async {
    final r = await mreq(accountId, 'fun.send', {'target': _target(buffer), 'kind': kind, if (name != null) 'name': name});
    final s = sessions[accountId];
    if (s == null) return;
    if (!r.ok) {
      _event(s, buffer, l10n.commonSendFailedErr(r.err['msg'] ?? ''));
    } else if (r.r['delivered'] == false) {
      _event(s, buffer, l10n.msgOffline(buffer));
    }
    changed();
  }

  // ------------------------------------------------------------------ account

  Future<String?> addMagnupAccount(String server) async {
    final cfg = MagnupSettings(server: MagnupSettings.normalize(server));
    final r = _call({'cmd': 'add_magnup_account', 'name': cfg.host, 'config': cfg.toJson(), 'autoconnect': true});
    if (r['ok'] != true) return r['error'] as String? ?? l10n.commonUnknownError;
    final id = r['id'] as String;
    _loadAccounts();
    sessions[id]?.authRequired = true;
    selectedAccount = id;
    selectedBuffer = '';
    await connect(id);
    changed();
    return null;
  }

  Future<void> _connectMagnup(String id) async {
    final token = await _readSecret(id, 'token');
    _call({'cmd': 'connect', 'id': id, 'token': token});
  }

  /// Logs out on the server (this device's session ends).
  Future<void> magnupLogout(String accountId) async {
    await mreq(accountId, 'auth.logout');
    changed();
  }

  void saveMagnupAccount(AccountSession s) {
    final m = s.info.magnup!;
    _call({'cmd': 'update_magnup_account', 'id': s.info.id, 'name': s.info.name, 'config': m.toJson(), 'autoconnect': s.info.autoconnect});
    changed();
  }

  // ------------------------------------------------------------------ events

  void _applyMagnup(AccountSession s, Map<String, dynamic> k) {
    switch (k['type']) {
      case 'Reply':
        final c = _magnupPending.remove((k['req'] as num).toInt());
        c?.complete(MagnupReply(
          k['ok'] == true,
          (k['r'] as Map<String, dynamic>?) ?? {},
          (k['err'] as Map<String, dynamic>?) ?? {},
        ));
      case 'Token':
        final token = k['token'] as String?;
        _storeSecret(s.info.id, 'token', token);
        if (token != null) s.authRequired = false;
      case 'AuthRequired':
        if (!s.authRequired) _logLine(s, l10n.connNeedLogin);
        s.authRequired = true;
        s.state = ConnState.connected;
        // Still waiting to be let in: back to the same place in the line.
        if (s.guestWait != null) unawaited(_guestAgain(s));
      case 'Server':
        _applyMagnupEvent(s, k['ev'] as String, (k['d'] as Map<String, dynamic>?) ?? {});
    }
  }

  /// The call part of `ready` alone (the rest needs a whole server).
  @visibleForTesting
  void debugCallAfterReady(AccountSession s, Map<String, dynamic> d) {
    _callAfterReady(s, d);
    _sendDeclined(s);
    unawaited(_runPushAction(s));
  }

  @visibleForTesting
  void debugMagnupEvent(AccountSession s, String ev, Map<String, dynamic> d) => _applyMagnupEvent(s, ev, d);

  @visibleForTesting
  void debugMagnupReply(AccountSession s, int req, Map<String, dynamic> r, {Map<String, dynamic>? err}) =>
      _applyMagnup(s, {'type': 'Reply', 'req': req, 'ok': err == null, 'r': r, 'err': err ?? {}});

  Map<String, String> _magnupEmoji(dynamic list) => {
        for (final e in (list as List<dynamic>? ?? []).cast<Map<String, dynamic>>()) e['name'] as String: e['url'] as String,
      };

  /// A message by id in its window or in the open thread.
  ChatLine? _magnupFindLine(AccountSession s, Map<String, dynamic> d) {
    final id = '${d['id']}';
    final inBuffer = s.find(_bufferOf(d['target'] as String? ?? ''))?.byMsgid(id);
    if (inBuffer != null) return inBuffer;
    final t = openThread;
    if (t != null && t.accountId == s.info.id) return t.byMsgid(id);
    return null;
  }

  /// A reply inside a thread: shown in the thread panel if it is open; the root's count
  /// arrives separately (`thread.updated`). Replies to my messages or mentioning me notify.
  void _magnupThreadReply(AccountSession s, Map<String, dynamic> m) {
    final line = _magnupLine(s, m);
    final t = openThread;
    final buffer = _bufferOf(m['target'] as String? ?? '');
    if (t != null && t.accountId == s.info.id && t.rootId == line.thread && t.byMsgid(line.msgid!) == null) {
      t.lines.add(line);
    }
    if (line.isSelf) return;
    final root = s.find(buffer)?.byMsgid(line.thread!);
    final mine = root != null && root.isSelf;
    final looking = t != null && t.rootId == line.thread && appActive;
    if ((mine || line.highlight) && !looking) {
      final b = s.find(buffer);
      // A click opens the conversation at the thread's first message.
      _notify(s, buffer, l10n.notifThreadReply(line.from, b != null && b.isChannel ? ' · ${b.name}' : ''), line.text, msgid: line.thread, kind: NotifKind.thread);
      if (soundEnabled && !dnd) _sound.play('mention');
    }
  }

  // ------------------------------------------------------------------ calls

  void _startRing() {
    _ringTimer?.cancel();
    final sound = soundEnabled && !dnd;
    // The browser: a looping sound of the page (a background tab's timers are slowed down
    // to once a minute, a loop is not), the title and the tab's icon flash.
    final web = plat.isWeb && debugNoticeSink == null;
    final c = call;
    if (plat.isWeb) _notices.ringStart(l10n.webCallTabTitle(c?.peer ?? ''), sound: sound);
    if (sound && !web) _sound.play('ring');
    _ringTimer = Timer.periodic(const Duration(milliseconds: 2600), (_) {
      if (call?.state != 'ringing' || !(call?.incoming ?? false)) {
        _stopRing();
        return;
      }
      if (soundEnabled && !dnd && !web) _sound.play('ring');
    });
  }

  void _stopRing() {
    final ringing = _ringTimer != null;
    _ringTimer?.cancel();
    _ringTimer = null;
    if (plat.isWeb && ringing) _notices.ringStop();
    _closeCallNotice();
  }

  /// The ringing call's system notification (desktop, web) goes when the call stops
  /// ringing: answered here or elsewhere, declined, cancelled, missed.
  void _closeCallNotice() {
    final tag = _callNoticeTag;
    if (tag == null) return;
    _callNoticeTag = null;
    unawaited(_notices.closeNotice(tag));
  }

  /// Takes a call off the line without telling its server (it is over there already).
  void _dropCall(CallInfo c) {
    if (!identical(call, c)) return;
    telecomReason(c.incoming && c.state == 'ringing' ? 'missed' : 'remote');
    call = null;
    if (identical(c, _pushCall)) _pushCall = null;
    _stopRing();
    _callGone(c.accountId, c.id);
    // Only an answered call, or ours while it rang (the caller connects early), has a room.
    if ((c.state == 'active' || !c.incoming) && voice.inRoom(c.accountId, c.room)) unawaited(voice.drop());
    changed();
  }

  /// Is [c] a call whose end this app missed? (4.2, karar 0061 §A.3: "the phone does not ring,
  /// even with the app open".) A call ends with `call.state ended`; when that event is lost
  /// (the connection was down at that moment, the app was in the background), [call] stayed
  /// set for ever and every later `call.ringing` was dropped as "busy". `fromAccount`: the
  /// account a new call comes from. Its server rings only people who are in no call there,
  /// so any other call of that account is over.
  bool _callIsStale(CallInfo c, {String? fromAccount, int? newId}) {
    if (fromAccount != null && c.accountId == fromAccount && c.id != newId) return true;
    final age = DateTime.now().difference(c.since);
    if (c.state == 'ringing') return age > AppState.callRingLimit;
    // Answered, but not in its room (any more): a join that failed, or a room left without
    // the end being heard. A join in progress counts as in the room.
    return age > const Duration(seconds: 15) && !voice.inRoom(c.accountId, c.room);
  }

  /// A ringing call stops ringing by itself after the server's ringing time, even when its
  /// end never arrives.
  void _watchRinging(CallInfo c) {
    Timer(AppState.callRingLimit, () {
      if (identical(call, c) && c.state == 'ringing') _dropCall(c);
    });
  }

  /// `ready` of [s]: a call of this account must be confirmed by its server again. An
  /// answered call is confirmed by `voice_active` (we are still in its room there), a
  /// ringing one by the `call.ringing` / `call.state ringing` that follows `ready`.
  void _callAfterReady(AccountSession s, Map<String, dynamic> d) {
    final c = call;
    if (c == null || c.accountId != s.info.id) return;
    // A notification button waits for this connection: _runPushAction settles it.
    if (_pushAction != null && _pushAction!.$1 == c.id) return;
    if (c.state == 'active') {
      final va = d['voice_active'];
      final there = va is Map && (va['room'] as String?) == c.room;
      if (!there && !voice.inRoom(c.accountId, c.room)) _dropCall(c);
      return;
    }
    // Servers before 4.0 do not repeat ringing calls after `ready`.
    final version = (d['server'] as Map?)?['version'] as String? ?? (s.serverInfo?['version'] as String? ?? '');
    final major = int.tryParse(version.split('.').first) ?? 0;
    if (major < 4) return;
    final asked = DateTime.now();
    Timer(AppState.callConfirmWait, () {
      if (identical(call, c) && c.state == 'ringing' && c.seen.isBefore(asked)) _dropCall(c);
    });
  }

  void _callRinging(AccountSession s, Map<String, dynamic> d) {
    final id = (d['id'] as num).toInt();
    // Declined here while the connection was down: not shown again.
    if (_declined.contains((s.info.id, id))) return;
    final now = call;
    if (now != null) {
      if (now.accountId == s.info.id && now.id == id) {
        // The same call again: from a phone push first, or repeated after `ready`.
        now.seen = DateTime.now();
        if (identical(now, _pushCall)) _pushCall = null;
        return;
      }
      if (identical(now, _pushCall) || _callIsStale(now, fromAccount: s.info.id, newId: id)) {
        // A push that was not about this call, or a call that is over: it must not hold
        // the line.
        _dropCall(now);
      } else {
        // Really busy with a call of another account: the server rings until it gives up.
        return;
      }
    }
    final from = d['from'] as String? ?? '';
    final video = d['video'] == true;
    final c = CallInfo(
      accountId: s.info.id,
      id: id,
      peer: from,
      video: video,
      incoming: true,
      room: d['room'] as String? ?? 'call:$id',
    );
    call = c;
    _watchRinging(c);
    if (appActive) {
      _startRing();
    } else if (isPhone) {
      // In the background on Android: the full-screen call notification rings instead
      // (a push for the same call replaces it rather than ringing twice). When Android
      // does not let it ring (notifications off for the app), the app rings itself.
      unawaited(mobile.callShow(CallPush(type: 'call', callId: id, from: from, video: video, server: s.info.magnup?.server ?? ''), account: s.info.id).then((shown) {
        if (!shown && identical(call, c) && c.state == 'ringing' && _ringTimer == null) _startRing();
      }));
    } else {
      _startRing();
      // Windows: the window may be hidden in the tray; bring it up for the ringing card.
      if (plat.isWindows) {
        unawaited(winShell.show());
        unawaited(winShell.flash(true));
      }
    }
    // The ringing card is on screen; a system notification (with Answer / Decline) only
    // when the window is hidden or in the back. Android has its own call notification.
    if (!isPhone) _showCallNotice(s, c);
    changed();
  }

  void _showCallNotice(AccountSession s, CallInfo c) {
    if (!NotificationRouter.shouldShow(notificationsEnabled: notificationsEnabled, appActive: appActive, dnd: dnd, kind: NotifKind.call)) return;
    final n = AppState._router.call(
      account: s.info.id,
      id: c.id,
      peer: c.peer,
      title: l10n.callIncomingTitle(c.peer),
      body: '${c.video ? l10n.callKindVideo : l10n.callKindVoice} · ${s.title}',
      video: c.video,
      answerLabel: l10n.callAnswer,
      declineLabel: l10n.commonDecline,
    );
    _callNoticeTag = n.tag;
    unawaited(_notices.showNotice(n));
  }

  /// `account`'s incoming call notification and the lock-screen permission are not needed
  /// any more.
  void _callGone(String? account, int id) {
    if (!isPhone) return;
    // Android's call system hears of the end at once, not at the next repaint.
    _syncTelecom();
    unawaited(mobile.callCancel(id, account: account));
    if (call == null) unawaited(mobile.lockScreen(false));
  }

  void _callState(AccountSession s, Map<String, dynamic> d) {
    final id = (d['id'] as num?)?.toInt();
    // Only this server's own call: call ids are per server, and one server's events must
    // not end or change a call that belongs to another account.
    final c = call != null && call!.accountId == s.info.id ? call : null;
    switch (d['state']) {
      case 'ringing':
        if (c != null && c.id == id) {
          // Ours, repeated after `ready`: it still rings.
          c.seen = DateTime.now();
        } else if (call == null || _callIsStale(call!, fromAccount: s.info.id, newId: id)) {
          // We started this call on another device.
          if (call != null) _dropCall(call!);
          final made = CallInfo(
            accountId: s.info.id,
            id: id ?? 0,
            peer: d['to'] as String? ?? '',
            video: d['video'] == true,
            incoming: false,
            room: d['room'] as String? ?? 'call:$id',
            elsewhere: true,
            guest: CallGuest.of(d['guest']),
          );
          call = made;
          _watchRinging(made);
        }
      case 'active':
        if ((c == null || c.id != id) && _callStarting && id != null) _earlyActive.add((s.info.id, id));
        if (c == null || c.id != id) break;
        c.seen = DateTime.now();
        if (c.elsewhere) {
          // Answered, and it goes on on the device that called (a server before 4.2.1
          // tells every device `active`): this one stops showing it.
          _dropCall(c);
        } else if (!c.incoming && c.state == 'ringing') {
          c.state = 'active';
          // Usually already connected while it rang (karar 0053 §B.3).
          if (!voice.inRoom(c.accountId, c.room)) _joinCall(c, c.video);
        } else if (c.state == 'active' && !voice.inRoom(c.accountId, c.room)) {
          // 4.2.1: repeated after `ready` for a call this device is in but whose room it
          // is not in (it was away when the call was answered, or its join was lost).
          _joinCall(c, c.incoming ? c.answerVideo : c.video);
        }
      case 'answered_elsewhere':
        if (c != null && c.id == id) {
          telecomReason('elsewhere');
          call = null;
          _stopRing();
          _callGone(c.accountId, c.id);
        }
      case 'ended':
        if (c != null && c.id == id) {
          telecomReason(switch (d['reason']) {
            'declined' => c.incoming ? 'rejected' : 'remote',
            'missed' || 'cancelled' => c.incoming && c.state == 'ringing' ? 'missed' : 'local',
            _ => 'remote',
          });
          call = null;
          _stopRing();
          _callGone(c.accountId, c.id);
          if (voice.inRoom(s.info.id, c.room)) voice.drop();
          final reason = d['reason'];
          final note = switch (reason) {
            'declined' when !c.incoming => l10n.callDeclinedBy(c.shown),
            'missed' when !c.incoming => l10n.callNoAnswer(c.shown),
            'cancelled' when c.incoming => l10n.callMissedFrom(c.peer),
            'missed' when c.incoming => l10n.callMissedFrom(c.peer),
            _ => null,
          };
          final g = c.guest;
          if (note != null) _notify(s, g == null ? c.peer : '~support', note, c.video ? l10n.callKindVideo : l10n.callKindVoice, msgid: g == null ? null : 'c${g.conversation}');
        }
    }
  }

  Future<void> _joinCall(CallInfo c, bool camera) async {
    // People who never wrote to each other have no private window yet: open it, so the
    // call has somewhere to show (like WhatsApp/Discord).
    final ses = sessions[c.accountId];
    _showCallPlace(c);
    // The camera opens together with the microphone, not after the connection is up.
    final ok = await voice.join(c.accountId, c.room, callPeer: c.peer, camera: camera);
    // No microphone (none, or the permission refused): the call cannot go on. Before
    // 4.2.1 the other person waited in it alone; now it ends and this side says why.
    if (!ok && identical(call, c) && voice.error == l10n.voiceErrMic) {
      callLost();
      if (ses != null) _notify(ses, c.guest == null ? c.peer : '~support', c.shown, l10n.voiceErrMic);
    }
  }

  /// The call's connection could not be repaired (voice.dart): it is over for us.
  void callLost() {
    final c = call;
    if (c == null) return;
    telecomReason('error');
    call = null;
    _stopRing();
    _callGone(c.accountId, c.id);
    unawaited(mreq(c.accountId, 'call.end', {'id': c.id}));
    changed();
  }

  /// Opens where a call is shown: the private window, or the customer's conversation.
  void _showCallPlace(CallInfo c) {
    final g = c.guest;
    final s = sessions[c.accountId];
    if (g != null && s != null) {
      supportShow(s, 'c${g.conversation}');
      return;
    }
    select(c.accountId, s?.buffer(c.peer).name ?? c.peer);
  }

  /// The name shown for a participant of a voice room (a visitor's is their own).
  String personName(String user) => user.startsWith('visitor~') ? (call?.guest?.name ?? l10n.supportCustomer) : shownNameTagged(user);

  /// Calls someone. Returns an error message, or null. [guest]: the visitor of a support
  /// conversation instead (`user` is their name).
  Future<String?> startCall(String accountId, String user, {bool video = false, CallGuest? guest}) async {
    if (_callStarting) return null; // a second tap on the call button
    final old = call;
    if (old != null) {
      // A call whose end was missed does not block a new one; the server refuses a
      // second call itself if one is still on.
      if (!_callIsStale(old)) return l10n.callAlreadyOn;
      _dropCall(old);
    }
    _callStarting = true;
    // The other phone rings only once we can speak (5.3.1).
    if (isPhone) {
      final ok = await micReady(camera: video);
      if (!ok || call != null) {
        _callStarting = false;
        return ok ? l10n.callAlreadyOn : null;
      }
    }
    final MagnupReply r;
    try {
      // The end of the call just hung up goes first (calling again at once was refused
      // as "already in a call" while it was on its way).
      await _callEnding;
      if (voice.active) await voice.leave();
      r = await mreq(accountId, 'call.start', guest == null ? {'user': user, 'video': video} : {'ws': guest.ws, 'conversation': guest.conversation, 'video': video}, const Duration(seconds: 15));
    } finally {
      _callStarting = false;
    }
    final now = call;
    if (now != null) {
      // While we asked, a call came in. Both of us calling each other at once (S6): the
      // server took theirs first and refused ours: their call rings here, answer it.
      if (!r.ok && now.incoming && now.accountId == accountId && now.peer.toLowerCase() == user.toLowerCase()) return null;
      // Ours went through too (another server): ours gives way.
      if (r.ok) unawaited(mreq(accountId, 'call.end', {'id': (r.r['id'] as num).toInt()}));
      return l10n.callAlreadyOn;
    }
    if (!r.ok) {
      // 4.0 servers word the error in our language (`key` is set); older ones in English.
      if (r.err['key'] != null) return r.message;
      return switch (r.code) {
        'not_found' => l10n.callNotOnline(user),
        'forbidden' => (r.err['msg'] as String? ?? '').contains('unblock') ? l10n.callBlocked : l10n.callNotTaking(user),
        'conflict' => (r.err['msg'] as String? ?? '').contains('another') ? l10n.callInAnother(user) : l10n.callAlreadyOn,
        _ => r.message,
      };
    }
    final c = CallInfo(
      accountId: accountId,
      id: (r.r['id'] as num).toInt(),
      peer: guest == null ? user : '${r.r['to']}',
      video: video,
      incoming: false,
      room: r.r['room'] as String,
      guest: guest == null ? null : (CallGuest.of(r.r['guest']) ?? guest),
    );
    if (_earlyActive.remove((accountId, c.id))) c.state = 'active';
    _earlyActive.clear();
    call = c;
    _watchRinging(c);
    // 4.2: the other person's app is closed and their server cannot wake their phone (its
    // push gateway has no Firebase key, …): say so instead of ringing into the void.
    if (guest == null && r.r['online'] == false && r.r['push'] == false) {
      final s = sessions[accountId];
      if (s != null) _addLine(s, s.buffer(user), ChatLine.plain(LineKind.server, l10n.callNoPush(user)));
    }
    _showCallPlace(c);
    changed();
    // Connect while it rings (karar 0053 §B.3): when they answer, sound flows at once. The
    // server forwards nothing until the call is active; a server before 4.0 refuses the
    // early join quietly and the call joins on "active" as before.
    unawaited(voice.join(accountId, c.room, callPeer: c.peer, camera: video, quiet: true).then((ok) {
      if (!ok && call == c && c.state == 'active' && !voice.inRoom(accountId, c.room)) _joinCall(c, video);
    }));
    return null;
  }

  Future<void> acceptCall({bool? video}) async {
    final c = call;
    // Once only: a second tap (or a tap on the other answer button) while the first is on
    // its way did a second `call.accept`, whose refusal took the call away (4.2.0).
    if (c == null || !c.incoming || c.state != 'ringing' || c.answering) return;
    c.answering = true;
    c.answerVideo = video ?? c.video;
    _stopRing();
    _callGone(c.accountId, c.id);
    changed();
    await _accept(c);
  }

  /// Sends the answer for [c] (answering already set), or waits for the connection.
  Future<void> _accept(CallInfo c) async {
    // Rang from a push, or the connection dropped while it rang: answered once it is back
    // (`ready` runs the pending action).
    if (sessions[c.accountId]?.state != ConnState.connected) {
      _pushAction = (c.id, 'answer', false);
      changed();
      return;
    }
    // Without the microphone there is no answering: the card stays, to try again once it is
    // allowed, or to decline (5.3.1).
    if (isPhone && !await micReady(camera: c.answerVideo)) {
      c.answering = false;
      changed();
      return;
    }
    if (!identical(call, c)) return;
    // The microphone opens while the server hears the answer.
    voice.warmUp();
    final r = await mreq(c.accountId, 'call.accept', {'id': c.id}, const Duration(seconds: 15));
    if (!identical(call, c)) {
      // Declined, hung up or ended while the answer was on its way.
      voice.coolDown();
      return;
    }
    if (!r.ok) {
      voice.coolDown();
      if (r.code == 'offline') {
        // The connection dropped with the answer: asked again when it is back (the
        // server knows it is the same device), or the call is gone by then.
        _pushAction = (c.id, 'answer', false);
        changed();
        return;
      }
      call = null;
      _callGone(c.accountId, c.id);
      // Taken on another device, or over: say so instead of a card that just vanishes.
      final s = sessions[c.accountId];
      if (s != null) _notify(s, c.peer, c.peer, r.message.isNotEmpty ? r.message : l10n.callAnswerFailed);
      changed();
      return;
    }
    c.state = 'active';
    c.seen = DateTime.now();
    changed();
    if (voice.active && !voice.inRoom(c.accountId, c.room)) await voice.leave();
    if (!identical(call, c)) return;
    await _joinCall(c, c.answerVideo);
  }

  Future<void> declineCall() async {
    final c = call;
    if (c == null) return;
    telecomReason(c.incoming && c.state == 'ringing' ? 'rejected' : 'local');
    call = null;
    if (identical(c, _pushCall)) _pushCall = null;
    if (_pushAction?.$1 == c.id) _pushAction = null;
    _stopRing();
    _callGone(c.accountId, c.id);
    changed();
    if (c.incoming && c.state == 'ringing' && sessions[c.accountId]?.state != ConnState.connected) {
      // Rang from a push, or the connection is down: the ringing screen goes at once, the
      // "no" is sent when the connection is back (and the server's repeat of the ring
      // after `ready` is not shown again).
      _declineLater(c.accountId, c.id);
      return;
    }
    await mreq(c.accountId, c.incoming && c.state == 'ringing' ? 'call.decline' : 'call.end', {'id': c.id});
  }

  void _declineLater(String account, int id) {
    _declined.add((account, id));
    Timer(const Duration(seconds: 90), () => _declined.remove((account, id)));
  }

  /// `ready` of [s]: sends the "no" for calls declined while it was down.
  void _sendDeclined(AccountSession s) {
    for (final (acc, id) in _declined.where((x) => x.$1 == s.info.id).toList()) {
      unawaited(mreq(acc, 'call.decline', {'id': id}));
    }
  }

  /// Ends the call we are in (or stops calling).
  Future<void> hangUp() async {
    final c = call;
    if (c == null) return;
    telecomReason('local');
    call = null;
    _stopRing();
    _callGone(c.accountId, c.id);
    changed();
    // The end first: it takes both out of the room on the server. A new call made at once
    // waits for it (startCall).
    final end = mreq(c.accountId, 'call.end', {'id': c.id}, const Duration(seconds: 10));
    _callEnding = end.then((_) {});
    if (voice.inRoom(c.accountId, c.room)) await voice.drop();
    await end;
  }

  // ------------------------------------------------------------------ calls from a push

  /// A call push (karar 0053 §B.5) reached the app: `action` is 'ring' (it arrived while
  /// the app runs), 'open' (the notification was tapped or filled the screen), 'answer'
  /// or 'decline' (its buttons). `launched`: the app was started for it.
  ///
  /// `shownFor`: the account the Android side showed the notification for (from its own
  /// token-checked intent, 4.2); used when the push's mac does not name one (a call that
  /// came over a connection has none).
  void handleCallPush(CallPush p, String action, {bool launched = false, String? shownFor}) {
    // Matched only against the addresses the user saved, never against the name a server
    // gives itself (another server could take that name).
    final saved = {
      for (final s in sessions.values)
        if (s.isMagnup) s.info.id: [s.info.magnup!.server, s.info.magnup!.host],
    };
    // The Android side may already show the app over the lock screen for this push: take
    // that back when no call comes of it.
    void noCall() {
      if (isPhone && call == null) unawaited(mobile.lockScreen(false));
    }

    // 4.1 (PROTOCOL §36): the account is the one whose call key the push's mac checks
    // under; `server` alone is a value any server can write.
    var acc = accountForCallMac(p, callKeys);
    if (acc == null && action == 'ring') {
      // A push as it arrived, without a valid mac: no ring and no call_end from it. A
      // server before 4.1 (it never acknowledged a call key) cannot sign: the app only
      // connects to it, and a real call then comes as call.ringing over the connection.
      final named = accountForServer(p.server, saved, strict: true);
      if (!p.isEnd && named != null && !callMacAccounts.contains(named)) {
        final s = sessions[named];
        if (s != null && s.state != ConnState.connected && s.state != ConnState.connecting) {
          _sleeping.remove(named);
          unawaited(connect(named));
        }
      }
      return noCall();
    }
    // From the notification the Android side showed (its own one-time token): shown
    // only for a push it checked the same way, or for a call that came over a connection.
    acc ??= (shownFor != null && saved.containsKey(shownFor)) ? shownFor : accountForServer(p.server, saved);

    if (p.isEnd) {
      final c = call;
      if (c != null && c.id == p.callId && c.accountId == acc) {
        if (c.state == 'ringing') {
          telecomReason('missed');
          call = null;
          if (identical(c, _pushCall)) _pushCall = null;
          _stopRing();
          changed();
        }
        _callGone(acc, p.callId);
      } else {
        noCall();
      }
      return;
    }
    if (acc == null) return noCall();
    // Declined here already (the push came late, or again).
    if (_declined.contains((acc, p.callId))) return noCall();
    final c = call;
    if (c != null && (c.id != p.callId || c.accountId != acc)) return; // busy with another call
    if (c == null) {
      final made = CallInfo(accountId: acc, id: p.callId, peer: p.from, video: p.video, incoming: true, room: 'call:${p.callId}');
      call = made;
      _pushCall = made;
      // Nothing more is heard from the server if the call is not confirmed: stop
      // ringing after the server's ringing time (45 s).
      Timer(const Duration(seconds: 45), () {
        final now = call;
        if (identical(now, made) && made.state == 'ringing') {
          call = null;
          _stopRing();
          _callGone(made.accountId, p.callId);
          changed();
        }
      });
    }
    if (isPhone) unawaited(mobile.lockScreen(true));
    if (action == 'answer' || action == 'decline') {
      _pushAction = (p.callId, action, launched);
      _stopRing();
    } else if (appActive) {
      // In front: the ringing card rings; the notification is not needed.
      _callGone(acc, p.callId);
      _startRing();
    }
    final s = sessions[acc];
    if (s != null && s.state == ConnState.connected && !s.authRequired && s.nick != null) {
      unawaited(_runPushAction(s));
    } else if (s != null && s.state != ConnState.connecting) {
      _sleeping.remove(acc);
      unawaited(connect(acc));
    }
    changed();
  }

  /// After `ready`: does a notification button wait for this account's connection?
  Future<void> _runPushAction(AccountSession s) async {
    final pending = _pushAction;
    final c = call;
    if (pending == null || c == null || c.accountId != s.info.id || c.id != pending.$1) return;
    _pushAction = null;
    if (pending.$2 == 'answer') {
      if (c.state != 'ringing') return;
      // From the notification's button the call's own kind; from the ringing screen what
      // was chosen there.
      if (!c.answering) c.answerVideo = c.video;
      c.answering = true;
      _stopRing();
      await _accept(c);
    } else {
      await declineCall();
      // Opened only to say no: back to what the person was doing.
      if (pending.$3) unawaited(mobile.toBack());
    }
  }

  // ------------------------------------------------------------------ threads

  /// Opens the thread of `rootId` in the side panel and loads its replies.
  Future<void> openThreadOf(String accountId, String buffer, String rootId) async {
    final s = sessions[accountId];
    if (s == null) return;
    final t = ThreadState(accountId: accountId, buffer: buffer, rootId: rootId, root: s.find(buffer)?.byMsgid(rootId));
    openThread = t;
    searchOpen = false;
    threadFocusTick++;
    changed();
    final r = await mreq(accountId, 'msg.history', {'target': _target(buffer), 'thread': int.parse(rootId), 'limit': 100});
    if (openThread != t) return;
    t.loading = false;
    if (r.ok) {
      if (r.r['root'] is Map<String, dynamic>) {
        final fresh = _magnupLine(s, r.r['root'] as Map<String, dynamic>);
        t.root ??= fresh;
      }
      final have = {for (final l in t.lines) l.msgid};
      t.lines.insertAll(0, [
        for (final m in (r.r['messages'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>())
          if (!have.contains('${m['id']}')) _magnupLine(s, m),
      ]);
    }
    changed();
  }

  void closeThread() {
    openThread = null;
    changed();
  }

  Future<MagnupReply> sendThreadReply(String text) async {
    final t = openThread!;
    final ts = sessions[t.accountId];
    final content = E2eeContent(text: text);
    final cipher = ts == null ? const <String, dynamic>{} : await _dmCipher(ts, t.buffer, content);
    if (cipher == null) {
      return MagnupReply(false, const {}, {'code': 'forbidden', 'msg': t.buffer.startsWith('#') ? l10n.e2eeChCantSend : l10n.e2eeDowngradeHeld(t.buffer)});
    }
    final params = {'target': _target(t.buffer), 'text': text, 'thread': int.parse(t.rootId)};
    final (r, sent) = ts == null ? (await mreq(t.accountId, 'msg.send', params), cipher) : await _sendCiphered(ts, t.buffer, content, cipher, params);
    if (r.ok && ts != null && sent != null) _rememberSent(ts, t.buffer, sent, r.r['message'] as Map<String, dynamic>?, content);
    if (r.ok && openThread == t) {
      final s = sessions[t.accountId];
      final m = r.r['message'] as Map<String, dynamic>?;
      if (s != null && m != null && t.byMsgid('${m['id']}') == null) {
        t.lines.add(_magnupLine(s, m));
        changed();
      }
    }
    return r;
  }

  // ------------------------------------------------------------------ pins

  Future<void> setPinned(String accountId, String msgid, bool pin) async {
    final r = await mreq(accountId, pin ? 'msg.pin' : 'msg.unpin', {'id': int.parse(msgid)});
    final s = sessions[accountId];
    if (!r.ok && s != null) {
      _addLine(s, s.find(selectedBuffer) ?? s.buffers['']!, ChatLine.plain(LineKind.error, r.message));
      changed();
    }
  }

  Future<List<ChatLine>?> pinnedMessages(String accountId, String buffer) async {
    final s = sessions[accountId];
    if (s == null) return null;
    final r = await mreq(accountId, 'msg.pins', {'target': _target(buffer)});
    if (!r.ok) return null;
    return [for (final m in (r.r['messages'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>()) _magnupLine(s, m)];
  }

  /// Can I pin in this window? Operators in channels, anyone in private chats.
  bool canPin(AccountSession s, Buffer b) {
    if (!s.isMagnup || b.isServer) return false;
    if (!b.isChannel) return true;
    return s.can(P.manageMessages, b);
  }

  ChatLine _magnupLine(AccountSession s, Map<String, dynamic> m) {
    final from = m['from'] as String? ?? '';
    final me = s.nick?.toLowerCase();
    final isSelf = me != null && from.toLowerCase() == me;
    _guestMeet(s, from);
    var text = m['text'] as String? ?? '';
    var kind = LineKind.message;
    var spans = StyledSpan.listFromJson(m['spans'], text);
    if (text.startsWith('\x01ACTION ') && text.endsWith('\x01')) {
      kind = LineKind.action;
      text = text.substring(8, text.length - 1);
      spans = [StyledSpan(text)];
    }
    final deleted = m['deleted'] == true;
    // A reply to one of my messages rings like a mention (the server puts it in my inbox).
    final replyTo = m['reply_to'] == null ? null : '${m['reply_to']}';
    final repliesToMe = !isSelf && replyTo != null && (s.find(_bufferOf(m['target'] as String? ?? ''))?.byMsgid(replyTo)?.isSelf ?? false);
    // A line the server wrote (the timer changed, karar 0048 §G) reads as an event.
    if ((m['extra'] as Map?)?['system'] is Map) kind = LineKind.event;
    final line = ChatLine(
      time: DateTime.fromMillisecondsSinceEpoch((m['ts'] as num?)?.toInt() ?? 0),
      kind: kind,
      from: from,
      isSelf: isSelf,
      highlight: !isSelf && !deleted && (repliesToMe || isHighlight(s, text)),
      spans: deleted ? [const StyledSpan('')] : spans,
      msgid: m['id'] == null || m['id'] == 0 ? null : '${m['id']}',
      replyTo: replyTo,
      attachments: [for (final a in (m['attachments'] as List<dynamic>? ?? [])) Attachment.fromJson(a as Map<String, dynamic>)],
      edited: m['edited'] != null,
      deleted: deleted,
      thread: m['thread'] == null ? null : '${m['thread']}',
      replies: (m['replies'] as num?)?.toInt() ?? 0,
      lastReply: m['last_reply'] == null ? null : DateTime.fromMillisecondsSinceEpoch((m['last_reply'] as num).toInt()),
      pinned: m['pinned'] == true,
    );
    line.extra = m['extra'] as Map<String, dynamic>?;
    line.poll = m['poll'] as Map<String, dynamic>?;
    if (m['expires'] is num) line.expires = DateTime.fromMillisecondsSinceEpoch((m['expires'] as num).toInt());
    if (!deleted && _isEncrypted(line)) {
      line.spans = [const StyledSpan('🔒 …', italic: true)];
      // The server's attachments are ciphertext: shown once the message opens.
      line.rawAttachments = line.attachments;
      line.attachments = const [];
      unawaited(_decryptLine(s, line, _bufferOf(m['target'] as String? ?? '')));
    }
    final tb = s.find(_bufferOf(m['target'] as String? ?? ''));
    if (tb != null && tb.isChannel) _markPlain(tb, line);
    for (final r in (m['reactions'] as List<dynamic>? ?? [])) {
      final rr = r as Map<String, dynamic>;
      for (final u in (rr['users'] as List<dynamic>? ?? [])) {
        line.addReaction(rr['emoji'] as String, u as String);
      }
    }
    return line;
  }

  void _setMembers(AccountSession s, Buffer b, List<dynamic> members) {
    b.members = [for (final m in members) magnupMember(m as Map<String, dynamic>, s)];
  }

  void _refreshAway(AccountSession s) {
    for (final b in s.buffers.values) {
      if (!b.isChannel) continue;
      b.members = [
        for (final m in b.members)
          Member(
            nick: m.nick,
            role: m.role,
            prefixes: m.prefixes,
            away: ['away', 'dnd'].contains(s.presence[m.nick.toLowerCase()]),
            offline: !s.presence.containsKey(m.nick.toLowerCase()),
          )
      ];
    }
  }

  void _applyMagnupEvent(AccountSession s, String ev, Map<String, dynamic> d) {
    if (_magnupCommandEvent(s, ev, d)) return;
    if (ev.startsWith('guest.') && _guestEvent(s, ev, d)) return;
    switch (ev) {
      case 'hello':
        s.serverInfo = d['server'] as Map<String, dynamic>?;
        final name = s.serverInfo?['name'] as String?;
        if (name != null && name.isNotEmpty) s.network = name;
        _logHello(s, s.serverInfo);
      case 'client.connected':
        _logConnected(s, d);
      case 'channel.hidden':
        s.find(d['name'] as String? ?? '')?.hidden = d['hidden'] == true;
      case 'saved.added' || 'saved.removed' || 'saved.cleared':
        _savedEvent(s, ev, d);
      case final String e when e.startsWith('support.'):
        _supportEvent(s, ev, d);
      case final String e when e.startsWith('bridge.'):
        _bridgeEvent(s, ev, d);
      case 'server.announce':
        onAnnounce(s, d);
      case 'automod.alert':
        // Only moderators get it (karar 0048 §D): a line in the server tab and a notification.
        final who = d['user'] as String? ?? '';
        final where = d['channel'] as String? ?? '';
        final what = d['label'] as String? ?? d['rule'] as String? ?? '';
        final excerpt = (d['excerpt'] as String? ?? '').trim();
        final text = l10n.automodLine(who, where.isEmpty ? '' : '$where · ', what, excerpt.isEmpty ? '' : ' — “$excerpt”');
        _addLine(s, s.buffers['']!, ChatLine.plain(LineKind.server, text));
        _notify(s, '', l10n.automod, '$who · $what${where.isEmpty ? '' : ' · $where'}');
      case 'server.updated':
        // Name, logo, banner, colour, texts changed in the admin panel (karar 0046).
        final server = (d['server'] as Map?)?.cast<String, dynamic>();
        if (server != null) {
          s.serverInfo = {...?s.serverInfo, ...server};
          for (final k in const ['icon', 'banner', 'color', 'description', 'welcome', 'source_url', 'license']) {
            if (!server.containsKey(k)) s.serverInfo!.remove(k);
          }
          final name = server['name'] as String?;
          if (name != null && name.isNotEmpty) s.network = name;
        }
      case 'client.error':
        _logError(s, d);
      case 'client.latency':
        s.latencyMs = (d['ms'] as num?)?.toInt();
      case 'fun':
        final from = d['from'] as String? ?? '';
        final buffer = _bufferOf(d['target'] as String? ?? '@$from');
        // The private window opens like it does for a message.
        s.buffer(buffer);
        if (d['kind'] == 'nudge') {
          _receivedNudge(s, buffer, from);
        } else {
          _receivedWink(s, buffer, from, d['name'] as String? ?? '');
        }
      case 'ready' when d['guest'] is Map:
        // A guest has none of what follows for members: no keys, saved messages, pushes, …
        _magnupReady(s, d);
        _guestPlace(s);
        _logReady(s, d);
        unawaited(voice.onReady(s.info.id, d['voice_active']));
      case 'ready':
        final pins = e2ee.loadChannelPins(s.info.id);
        _magnupReady(s, d);
        unawaited(pins.then((_) => _recheckChannelPins(s)));
        _callAfterReady(s, d);
        _sendDeclined(s);
        _logReady(s, d);
        unawaited(_savedSync(s));
        unawaited(supportLoad(s));
        unawaited(bridgeLoad(s));
        ptt.onReady(s);
        unawaited(voice.onReady(s.info.id, d['voice_active']));
        unawaited(_runPushAction(s));
        unawaited(_e2eeReady(s).whenComplete(() => nearby.onReady(s.info.id, myName: s.nick ?? '', serverName: s.title)));
        if (pushCapable) unawaited(_pushRegister(s));
        s.mayCallGuests = (d['guests'] as Map?)?['invite'] == true;
        unawaited(loadGuests(s.info.id));
      case 'message.new':
        final m = d['message'] as Map<String, dynamic>;
        if (m['thread'] != null) {
          _magnupThreadReply(s, m);
          return;
        }
        final b = s.buffer(_bufferOf(m['target'] as String? ?? ''));
        if (b.byMsgid('${m['id']}') != null) return;
        final line = _magnupLine(s, m);
        // Sent while `ready` was gathered: its unread count may already hold it.
        final id = (m['id'] as num?)?.toInt() ?? 0;
        _addLine(s, b, line, counted: id <= (s.snapshotLast[b.name.toLowerCase()] ?? 0));
        b.typing.remove(line.from);
        _magnupMarkReadIfVisible(s, b);
        if (b.kind == 'ptt') ptt.onClip(s, b, line);
      case 'message.edited':
        final line = _magnupFindLine(s, d);
        if (line != null) {
          line.edited = d['edited'] != null;
          if (d['extra'] is Map<String, dynamic>) line.extra = d['extra'] as Map<String, dynamic>;
          if (_isEncrypted(line)) {
            unawaited(_decryptLine(s, line, _bufferOf(d['target'] as String? ?? '')));
          } else {
            line.spans = StyledSpan.listFromJson(d['spans'], d['text'] as String? ?? '');
            final tb = s.find(_bufferOf(d['target'] as String? ?? ''));
            if (tb != null && tb.isChannel) _markPlain(tb, line);
          }
        }
      case 'e2ee.key':
        if ((d['user'] as String? ?? '').toLowerCase() == (s.nick ?? '').toLowerCase()) {
          // My own key changed on another device (a new key after a forgotten passphrase):
          // this device is locked until the new passphrase is entered.
          unawaited(_e2eeReady(s));
          return;
        }
        e2ee.keyChanged(s.info.id, d['user'] as String? ?? '');
        final b = s.find(d['user'] as String? ?? '');
        if (b != null) unawaited(e2eeCheckBuffer(s.info.id, b.name));
      case 'e2ee.devices':
        e2ee.devicesChanged(s.info.id, d['user'] as String? ?? '');
        final b = s.find(d['user'] as String? ?? '');
        if (b != null) unawaited(e2eeCheckBuffer(s.info.id, b.name));
      case 'e2ee.otks':
        unawaited(e2ee.otksLow(s.info.id, d['device'] as String? ?? ''));
      case 'e2ee.skeys':
        // Sender keys of an encrypted channel are waiting for this device (4.2).
        unawaited(e2ee.syncChannelKeys(s.info.id));
      case 'e2ee.repair':
        // Someone's device could not open a message I sent (karar 0048 §G).
        unawaited(e2ee.answerRepair(s.info.id,
            msgid: '${d['id']}',
            device: d['device'] as String? ?? '',
            user: d['user'] as String? ?? '',
            sender: d['sender'] as String? ?? '',
            peer: _bufferOf(d['target'] as String? ?? '')));
      case 'e2ee.resent':
        final line = _magnupFindLine(s, d);
        final p = line?.extra?['e2ee'];
        if (line != null && p is Map && d['e2ee'] is Map) {
          final r = Map<String, dynamic>.of((p['r'] as Map?)?.cast<String, dynamic>() ?? const {});
          r[d['device'] as String? ?? ''] = d['e2ee'];
          line.extra = {...line.extra!, 'e2ee': {...p.cast<String, dynamic>(), 'r': r}};
          unawaited(_decryptLine(s, line, _bufferOf(d['target'] as String? ?? '')));
        }
      case 'conv.settings':
        final b = s.find(_bufferOf(d['target'] as String? ?? ''));
        if (b != null) _applyConvSettings(b, d);
      case 'safety.poll' || 'safety.answer':
        nearby.onSafetyEvent(s.info.id, ev, d);
      case 'poll.updated':
        final line = _magnupFindLine(s, d);
        if (line != null) line.poll = d['poll'] as Map<String, dynamic>?;
      case 'scheduled.changed':
        s.scheduled = (d['scheduled'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
      case 'channel.purged':
        // Someone bulk deleted messages here (karar 0050 §L): drop what is on screen and
        // fetch the newest page again; the server already decided what is gone.
        final b = s.find(_bufferOf(d['target'] as String? ?? ''));
        if (b != null) {
          for (final l in b.lines) {
            if (l.msgid != null) e2ee.forgetMessage(s.info.id, l.msgid!);
          }
          b.lines.removeWhere((l) => l.msgid != null);
          b.markerAt = null;
          b.historyEnd = false;
          _historyLoaded.remove(AppState.bufferKey(s.info.id, b.name));
          _magnupLoadHistory(s, b);
        }
      case 'message.deleted' when d['expired'] == true:
        // A disappearing message's time is up: it leaves without a trace.
        _forgetLine(s, d);
        final gone = (d['id'] as num?)?.toInt();
        if (gone != null) ptt.onGone(s.info.id, _bufferOf(d['target'] as String? ?? ''), gone);
      case 'ptt.floor':
        ptt.onFloor(s, d);
      case 'message.deleted':
        final line = _magnupFindLine(s, d);
        if (line?.msgid != null) e2ee.forgetMessage(s.info.id, line!.msgid!);
        if (line != null) {
          line.deleted = true;
          line.spans = [const StyledSpan('')];
          line.attachments = const [];
          line.reactions.clear();
        }
      case 'reaction.updated':
        final line = _magnupFindLine(s, d);
        if (line != null) {
          line.reactions.clear();
          for (final r in (d['reactions'] as List<dynamic>? ?? [])) {
            final rr = r as Map<String, dynamic>;
            for (final u in (rr['users'] as List<dynamic>? ?? [])) {
              line.addReaction(rr['emoji'] as String, u as String);
            }
          }
        }
      case 'thread.updated':
        final root = _magnupFindLine(s, d);
        if (root != null) {
          root.replies = (d['replies'] as num?)?.toInt() ?? 0;
          root.lastReply = d['last_reply'] == null ? null : DateTime.fromMillisecondsSinceEpoch((d['last_reply'] as num).toInt());
        }
      case 'message.pinned':
        final line = _magnupFindLine(s, d);
        if (line != null) line.pinned = d['pinned'] == true;
        final b = s.find(_bufferOf(d['target'] as String? ?? ''));
        if (b != null && d['pinned'] == true) {
          _event(s, b.name, l10n.msgPinned(d['by']));
        }
      case 'emoji.updated':
        s.emoji = _magnupEmoji(d['emoji']);
      case 'typing':
        final b = s.find(_bufferOf(d['target'] as String? ?? ''));
        final user = d['user'] as String? ?? '';
        if (b != null) {
          if (d['state'] == 'done') {
            b.typing.remove(user);
          } else {
            b.typing[user] = DateTime.now();
          }
        }
      case 'read.updated':
        final t = d['target'] as String? ?? '';
        final b = s.find(_bufferOf(t));
        if (b != null) {
          b.unread = 0;
          b.highlighted = false;
        }
        // A private conversation read on another device: its row in an open inbox too.
        if (t.startsWith('@')) inboxTick++;
      case 'channel.joined':
        _magnupUsers(s, d['users']);
        _magnupChannelState(s, d['state'] as Map<String, dynamic>, select: false);
        _magnupPresenceList(s, d['presence']);
      case 'channel.left':
        final b = s.find(d['name'] as String? ?? '');
        if (b != null) {
          b.joined = false;
          b.members = const [];
          switch (d['reason']) {
            case 'access':
              _addLine(s, b, ChatLine.plain(LineKind.error, l10n.accessRemoved));
            case 'deleted':
              // Nothing of a deleted channel stays on screen either (karar 0041).
              b.lines.clear();
              drafts.remove(AppState.bufferKey(s.info.id, b.name));
              final wasOpen = selectedAccount == s.info.id && selectedBuffer.toLowerCase() == b.name.toLowerCase();
              s.remove(b.name);
              if (wasOpen) selectedBuffer = '';
              _addLine(s, s.buffers['']!, ChatLine.plain(LineKind.server, l10n.channelDeleted(b.name)));
          }
        }
      case 'game.table':
        final t = (d['table'] as Map).cast<String, dynamic>();
        t['_rx'] = DateTime.now().millisecondsSinceEpoch;
        for (final u in usersOf(t)) {
          _guestMeet(s, u ?? '');
        }
        if (_storeTable(s, t)) _gameEnded(s, t);
      case 'game.chat':
        final t = s.tables[(d['id'] as num).toInt()];
        if (t != null) {
          final line = (d['line'] as Map).cast<String, dynamic>();
          // Spectators have their own chat (karar 0048 §E).
          final key = line['role'] == 'spectator' ? 'spectator_chat' : 'chat';
          final chat = [...(t[key] as List<dynamic>? ?? const []), line];
          t[key] = chat.length > 100 ? chat.sublist(chat.length - 100) : chat;
        }
      case 'game.react':
        final list = s.gameReactions.putIfAbsent((d['id'] as num).toInt(), () => []);
        list.add({...d, 'at': DateTime.now().millisecondsSinceEpoch});
        if (list.length > 20) list.removeAt(0);
      case 'game.alert':
        onGameAlert(s, d);
      case 'tourney.updated':
        onTourney(s, (d['tournament'] as Map).cast<String, dynamic>());
      case 'game.kicked':
        _notify(s, '~games', l10n.tableKicked, l10n.tableKickedBy(d['by']));
      case 'game.summary':
        final t = tableNames((d['table'] as Map).cast<String, dynamic>());
        final id = (t['id'] as num).toInt();
        // Keep a full view's game part; the summary updates the rest.
        if (!_olderTable(s, t)) s.tables[id] = {...?s.tables[id], ...t};
      case 'radio.changed':
        s.stations = [for (final e in (d['stations'] as List<dynamic>? ?? const [])) (e as Map).cast<String, dynamic>()];
        if (radio.accountId == s.info.id && radio.stationId != null && !s.stations.any((x) => x['id'] == radio.stationId)) unawaited(radio.stop());
      case 'event.changed':
        final e = (d['event'] as Map).cast<String, dynamic>();
        s.events = [...s.events.where((x) => x['id'] != e['id']), e]..sort((a, b) => ((a['starts'] as num?) ?? 0).compareTo((b['starts'] as num?) ?? 0));
      case 'event.removed':
        s.events = s.events.where((x) => x['id'] != d['id']).toList();
      case 'event.starting':
        _notify(s, '~events', l10n.eventStarting, l10n.eventStartingIn(d['title']));
      case 'inbox.new':
        inboxTick++;
        _inboxRefreshSoon(s);
      case 'inbox.unread':
        _inboxCounts(s, d);
      case 'inbox.changed':
        inboxTick++;
      case 'inbox.muted':
        _inboxMutedList(s, d['muted']);
      case 'channel.write':
        final b = s.find(d['name'] as String? ?? '');
        if (b != null) _magnupWrite(b, d['write']);
      case 'blocks.changed':
        _magnupBlocks(s, d['blocks']);
      case 'privacy.changed':
        s.callPolicy = d['calls'] as String? ?? s.callPolicy;
      case 'safety.changed':
        s.safety = d;
        s.openReports = (d['open_reports'] as num?)?.toInt() ?? s.openReports;
      case 'reports.changed':
        s.openReports = (d['open'] as num?)?.toInt() ?? 0;
      case 'roles.changed':
        _magnupRoles(s, d['roles']);
        _regroupMembers(s);
      case 'categories.changed':
        _magnupCategories(s, d['categories']);
      case 'perms.changed':
        s.perms = (d['perms'] as num?)?.toInt() ?? 0;
        for (final c in (d['channels'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>()) {
          final b = s.find(c['name'] as String? ?? '');
          if (b == null) continue;
          b.perms = (c['perms'] as num?)?.toInt() ?? 0;
          b.private = c['private'] == true;
        }
      case 'channels.moved':
        for (final c in (d['channels'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>()) {
          final name = c['name'] as String? ?? '';
          final b = s.find(name);
          if (b != null) {
            b.category = (c['category'] as num?)?.toInt();
            b.position = (c['position'] as num?)?.toInt() ?? 0;
            b.private = c['private'] == true;
          }
          final k = s.knownChannels[name.toLowerCase()];
          if (k != null) k.addAll(c);
        }
      case 'member.joined':
        if (d['user'] is Map<String, dynamic>) _magnupUser(s, d['user'] as Map<String, dynamic>);
        final ch = d['channel'] as String;
        final b = s.buffer(ch);
        final m = d['member'] as Map<String, dynamic>;
        b.members = [...b.members.where((x) => x.nick.toLowerCase() != (m['user'] as String).toLowerCase()), magnupMember(m, s)];
        _sortMembers(s, b);
        _event(s, ch, l10n.evMagnupJoin(shownNameTagged('${m['user']}')), LineKind.join);
      case 'member.left':
        final ch = d['channel'] as String;
        final user = d['user'] as String? ?? '';
        final b = s.buffer(ch);
        b.members = b.members.where((x) => x.nick.toLowerCase() != user.toLowerCase()).toList();
        // Someone left an encrypted channel: my next message goes under a new sender key.
        final encId = b.e2eeChannel?['id'] as String?;
        if (encId != null) e2ee.channelMembersChanged(s.info.id, encId);
        final reason = d['reason'];
        final by = d['by'] as String?;
        final msg = (d['message'] as String? ?? '').trim();
        final tail = msg.isEmpty ? '' : ' ($msg)';
        _event(
            s,
            ch,
            switch (reason) {
              'kick' => l10n.evKickedBy(shownNameTagged(user), by, tail),
              'ban' => l10n.evBannedBy(shownNameTagged(user), by, tail),
              _ => l10n.evMagnupPart(shownNameTagged(user)),
            },
            LineKind.leave);
      case 'member.updated':
        final ch = d['channel'] as String;
        final b = s.buffer(ch);
        final m = d['member'] as Map<String, dynamic>;
        final user = (m['user'] as String).toLowerCase();
        final before = b.members.where((x) => x.nick.toLowerCase() == user).firstOrNull;
        final after = magnupMember(m, s);
        b.members = [...b.members.where((x) => x.nick.toLowerCase() != user), after];
        _sortMembers(s, b);
        if (before != null && before.prefixes.contains('%') != after.prefixes.contains('%')) {
          _event(s, ch, after.prefixes.contains('%') ? l10n.evNowManager(m['user']) : l10n.evNoLongerManager(m['user']));
        }
        if (before != null && before.prefixes.contains('+') != after.prefixes.contains('+')) {
          _event(s, ch, after.prefixes.contains('+') ? l10n.evNowVip(m['user']) : l10n.evNoLongerVip(m['user']));
        }
        final muted = m['muted_until'];
        if (muted is num) {
          final until = DateTime.fromMillisecondsSinceEpoch(muted.toInt());
          _event(s, ch, l10n.evMutedUntil(m['user'], _hm(until)));
        }
      case 'channel.renamed':
        final from = d['old'] as String? ?? '';
        final to = d['name'] as String? ?? '';
        if (from.isEmpty || to.isEmpty) break;
        s.rename(from, to);
        e2ee.channelPinRenamed(s.info.id, from, to);
        final oldKey = AppState.bufferKey(s.info.id, from);
        final level = notifyLevels.remove(oldKey);
        if (level != null) notifyLevels[AppState.bufferKey(s.info.id, to)] = level;
        if (selectedAccount == s.info.id && selectedBuffer.toLowerCase() == from.toLowerCase()) selectedBuffer = to;
        _event(s, to, l10n.evRenamed(d['by'] ?? l10n.pttAnAdmin, from, to));
      case 'user.renamed':
        final from = d['old'] as String? ?? '';
        final to = d['name'] as String? ?? '';
        if (from.isEmpty || to.isEmpty) break;
        s.renameUser(from, to);
        final t = openThread;
        if (t != null && t.accountId == s.info.id) {
          for (final l in [if (t.root != null) t.root!, ...t.lines]) {
            if (l.from?.toLowerCase() == from.toLowerCase()) l.from = to;
          }
        }
        // The private chat with it: what was being written, its notification level, the window.
        final was = AppState.bufferKey(s.info.id, from), now = AppState.bufferKey(s.info.id, to);
        if (was != now) {
          final level = notifyLevels.remove(was);
          if (level != null) notifyLevels[now] = level;
          final draft = drafts.remove(was);
          if (draft != null) drafts[now] = draft;
          if (_historyLoaded.remove(was)) _historyLoaded.add(now);
        }
        if (selectedAccount == s.info.id && selectedBuffer.toLowerCase() == from.toLowerCase()) selectedBuffer = to;
      case 'channel.updated':
        final c = d['channel'] as Map<String, dynamic>;
        final b = s.buffer(c['name'] as String);
        final slowBefore = b.slowmode;
        _magnupChannelFields(s, b, c);
        if (b.slowmode != slowBefore) {
          _event(s, b.name, b.slowmode == 0 ? l10n.evSlowOff : l10n.evSlowOn(_slowLabel(b.slowmode)));
        }
        final topic = c['topic'] as String? ?? '';
        if (topic != (b.topic ?? '')) {
          b.topic = topic;
          final by = d['by'] as String?;
          _event(s, b.name, by == null ? l10n.evTopicIs(topic) : l10n.evTopicBy(by, topic));
        }
      case 'kicked':
      case 'banned':
        final b = s.find(d['channel'] as String? ?? '');
        if (b != null) {
          b.joined = false;
          b.members = const [];
          final reason = (d['reason'] as String? ?? '').trim();
          _addLine(s, b, ChatLine.plain(LineKind.error,
              (ev == 'kicked' ? l10n.evYouKicked : l10n.evYouBanned)(d['by'], reason.isEmpty ? '' : ' ($reason)')));
        }
      case 'presence':
        _magnupPresence(s, d['presence'] as Map<String, dynamic>);
        _refreshAway(s);
      case 'profile.updated':
        _magnupUser(s, d['user'] as Map<String, dynamic>);
      case 'voice.kicked':
        if (voice.inRoom(s.info.id, d['room'] as String? ?? '')) voice.drop();
        _event(s, d['room'] as String? ?? '', l10n.voiceKickedYou(d['by'] as Object? ?? ''));
      case 'voice.moved':
        // The same person went in with another device (5.4): the sound is there now.
        if (!voice.inRoom(s.info.id, d['room'] as String? ?? '')) break;
        unawaited(voice.drop());
        _notify(s, d['room'] as String, l10n.voiceMoved, l10n.voiceMovedText);
      case 'voice.state':
        _voiceState(s, d);
      case 'voice.speaking':
        _voiceSpeaking(s, d);
      case 'voice.quality':
        _voiceQuality(s, d);
      case 'call.ringing':
        _callRinging(s, d);
      case 'call.state':
        _callState(s, d);
      case 'voice.offer':
        _voiceOffer(s, d);
    }
  }

  static String _slowLabel(int secs) => secs < 60 ? l10n.durSeconds(secs) : (secs < 3600 ? l10n.durMinutes(secs ~/ 60) : l10n.durHours(secs ~/ 3600));

  static String _hm(DateTime t) => '${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}';

  void _sortMembers(AccountSession s, Buffer b) {
    b.members.sort((a, c) {
      final r = magnupGroupRank(s, c.role).compareTo(magnupGroupRank(s, a.role));
      return r != 0 ? r : a.nick.toLowerCase().compareTo(c.nick.toLowerCase());
    });
  }

  /// Roles or ownership changed: everyone's group and order follow.
  void _regroupMembers(AccountSession s, [String? only]) {
    for (final b in s.buffers.values.where((b) => b.isChannel)) {
      var changed = false;
      for (var i = 0; i < b.members.length; i++) {
        final old = b.members[i];
        if (only != null && old.nick.toLowerCase() != only) continue;
        b.members[i] = magnupMember({'user': old.nick, 'role': old.prefixes.contains('%') ? 'manager' : 'member'}, s);
        changed = true;
      }
      if (changed) _sortMembers(s, b);
    }
  }

  void _magnupRoles(AccountSession s, dynamic list) {
    s.roles = [for (final r in (list as List<dynamic>? ?? [])) MRole.fromJson(r as Map<String, dynamic>)]
      ..sort((a, b) => b.position.compareTo(a.position));
  }

  void _magnupCategories(AccountSession s, dynamic list) {
    s.categories = [
      for (final c in (list as List<dynamic>? ?? []).cast<Map<String, dynamic>>())
        MCategory((c['id'] as num).toInt(), c['name'] as String? ?? '', (c['position'] as num?)?.toInt() ?? 0)
    ]..sort((a, b) => a.position.compareTo(b.position));
  }

  /// Fields of a channel object that every message carrying one updates.
  void _magnupChannelFields(AccountSession s, Buffer b, Map<String, dynamic> ch) {
    b.kind = ch['kind'] as String? ?? 'text';
    b.voiceRoom = b.kind == 'voice' || b.kind == 'stage';
    b.pttTtl = (ch['ptt_ttl'] as num?)?.toInt();
    b.category = (ch['category'] as num?)?.toInt();
    b.position = (ch['position'] as num?)?.toInt() ?? b.position;
    b.slowmode = (ch['slowmode'] as num?)?.toInt() ?? 0;
    b.private = ch['private'] == true;
    b.tags = [for (final t in (ch['tags'] as List<dynamic>? ?? [])) '$t'];
    // A server that stops sending the id keeps the one it sent before.
    b.serverId = (ch['id'] as num?)?.toInt() ?? b.serverId;
    b.e2eeReported = (ch['e2ee'] as Map?)?.cast<String, dynamic>();
    _applyE2eePin(s, b);
  }

  /// Sets a channel's encryption from what the server reports and what this device saw
  /// before (E2ee.checkChannel): a channel once seen encrypted stays encrypted, and when
  /// the server reports less, a warning goes into the channel and nothing is sent there.
  void _applyE2eePin(AccountSession s, Buffer b) {
    final r = e2ee.checkChannel(s.info.id, serverId: b.serverId, name: b.name, reported: b.e2eeReported);
    final was = b.e2eeDowngraded;
    b
      ..e2eeChannel = r.e2ee
      ..e2eeDowngraded = r.downgraded;
    if (r.downgraded && !was) _addLine(s, b, ChatLine.plain(LineKind.error, l10n.e2eeChServerDowngrade));
    if (b.e2eeChannel != null) {
      for (final l in b.lines) {
        _markPlain(b, l);
      }
    }
  }

  /// Every channel again once the channels seen encrypted on this device are read.
  void _recheckChannelPins(AccountSession s) {
    for (final b in s.buffers.values.toList()) {
      if (b.isChannel) _applyE2eePin(s, b);
    }
    changed();
  }

  /// Reads the channels seen encrypted (if not yet) and checks this one again: before
  /// anything is sent to a channel.
  Future<void> _pinCheck(AccountSession s, String buffer) async {
    if (!buffer.startsWith('#') || !s.isMagnup) return;
    await e2ee.loadChannelPins(s.info.id);
    final b = s.find(buffer);
    if (b != null) _applyE2eePin(s, b);
  }

  /// A plain line in an encrypted channel, sent after encryption was turned on, is shown
  /// with a mark: it did not come encrypted (the server wrote or let it through).
  void _markPlain(Buffer b, ChatLine line) {
    final e = b.e2eeChannel;
    if (e == null || line.deleted || _isEncrypted(line)) return;
    if (line.kind != LineKind.message && line.kind != LineKind.action) return;
    if (line.extra?['system'] is Map) return;
    if (line.time.millisecondsSinceEpoch <= ((e['since'] as num?)?.toInt() ?? 0)) return;
    final mark = l10n.e2eeChPlainMark;
    if (line.spans.isNotEmpty && line.spans.first.text == '$mark ') return;
    line.spans = [StyledSpan('$mark ', italic: true, fg: MagnupColors.danger), ...line.spans];
  }

  void _magnupUser(AccountSession s, Map<String, dynamic> u) {
    final name = (u['username'] as String? ?? '').toLowerCase();
    if (name.isEmpty) return;
    final id = (u['id'] as num?)?.toInt();
    if (id != null && u['bot'] != true) s.userIds[u['username'] as String] = id;
    final role = u['role'] as String? ?? 'member';
    final roles = [for (final x in (u['roles'] as List<dynamic>? ?? [])) (x as num).toInt()]..sort();
    final before = s.userRoles[name] ?? const <int>[];
    if (s.serverRoles[name] != role || before.join(',') != roles.join(',')) {
      s.serverRoles[name] = role;
      s.userRoles[name] = roles;
      // Their group in member lists follows their roles.
      _regroupMembers(s, name);
    }
    final avatar = u['avatar'] as String?;
    if (avatar != null) {
      s.avatars[name] = avatar;
    } else {
      s.avatars.remove(name);
    }
    if (u['bot'] == true) {
      s.bots.add(name);
    } else {
      s.bots.remove(name);
    }
    final dn = (u['display_name'] as String? ?? '').trim();
    if (dn.isNotEmpty) {
      s.displayNames[name] = dn;
    } else {
      s.displayNames.remove(name);
    }
    avatarSerial++;
  }

  void _magnupBlocks(AccountSession s, dynamic list) {
    s.blocks
      ..clear()
      ..addAll([for (final x in (list as List<dynamic>? ?? const [])) '$x'.toLowerCase()]);
  }

  /// Blocks or unblocks someone on a Magnup server (karar 0042). Returns an error or null.
  Future<String?> setBlocked(String accountId, String user, bool on) async {
    final s = sessions[accountId];
    if (s == null) return null;
    final r = await mreq(accountId, on ? 'user.block' : 'user.unblock', {'user': user});
    if (!r.ok) return r.message;
    _magnupBlocks(s, r.r['blocks']);
    changed();
    return null;
  }

  /// Who may call me on a Magnup server: everyone, contacts or nobody.
  Future<String?> setCallPolicy(String accountId, String policy) async {
    final s = sessions[accountId];
    if (s == null) return null;
    final r = await mreq(accountId, 'privacy.set', {'calls': policy});
    if (!r.ok) return r.message;
    s.callPolicy = (r.r['privacy'] as Map?)?['calls'] as String? ?? policy;
    changed();
    return null;
  }

  void _magnupUsers(AccountSession s, dynamic list) {
    for (final u in (list as List<dynamic>? ?? [])) {
      _magnupUser(s, u as Map<String, dynamic>);
    }
  }

  void _magnupPresence(AccountSession s, Map<String, dynamic> p) {
    final user = (p['user'] as String? ?? '').toLowerCase();
    if (user.isEmpty) return;
    final st = p['status'] as String? ?? 'offline';
    if (st == 'offline') {
      s.presence.remove(user);
    } else {
      s.presence[user] = st;
    }
  }

  void _magnupPresenceList(AccountSession s, dynamic list) {
    for (final p in (list as List<dynamic>? ?? [])) {
      _magnupPresence(s, p as Map<String, dynamic>);
    }
    _refreshAway(s);
  }

  Buffer _magnupChannelState(AccountSession s, Map<String, dynamic> st, {required bool select}) {
    final ch = st['channel'] as Map<String, dynamic>;
    final b = s.buffer(ch['name'] as String);
    b.joined = true;
    b.hidden = st['hidden'] == true;
    b.topic = (ch['topic'] as String? ?? '').isEmpty ? null : ch['topic'] as String;
    _magnupChannelFields(s, b, ch);
    b.perms = (st['perms'] as num?)?.toInt() ?? 0;
    _magnupWrite(b, st['write']);
    _setMembers(s, b, st['members'] as List<dynamic>? ?? []);
    _sortMembers(s, b);
    final visible = selectedAccount == s.info.id && selectedBuffer.toLowerCase() == b.name.toLowerCase();
    if (!visible) {
      b.unread = (st['unread'] as num?)?.toInt() ?? 0;
      b.highlighted = ((st['mentions'] as num?)?.toInt() ?? 0) > 0;
    }
    return b;
  }

  void _magnupWrite(Buffer b, dynamic w) {
    if (w is! Map) return;
    b.writeMode = w['mode'] as String? ?? 'everyone';
    b.writeRoles = [for (final r in (w['roles'] as List<dynamic>? ?? const [])) (r as num).toInt()];
  }

  // ------------------------------------------------------------------ end-to-end encryption

  /// After `ready`: where this account's encryption stands; lines that arrived locked
  /// are opened once the key is here.
  Future<void> _e2eeReady(AccountSession s) async {
    e2ee.names[s.info.id] = s.nick ?? '';
    e2ee.onIdentityChanged ??= _e2eeIdentityChanged;
    e2ee.onKeyRejected ??= (acc, user) => _e2eeNotice(acc, user, l10n.e2eeKeyRejected);
    e2ee.onDowngrade ??= (acc, user) => _e2eeNotice(acc, user, l10n.e2eeDowngraded);
    e2ee.onChanged ??= changed;
    e2ee.onRestored ??= (id) {
      final rs = sessions[id];
      if (rs != null) _e2eeRetry(rs);
      changed();
    };
    e2ee.onChannelKeys ??= (id) {
      final rs = sessions[id];
      if (rs != null) _e2eeRetryChannels(rs);
    };
    final st = await e2ee.refresh(s.info.id);
    if (st == E2eeStatus.ready) {
      _e2eeRetry(s);
      // Sender keys that came while this device was away (4.2).
      if ((s.serverInfo?['features'] as List? ?? const []).contains('e2ee_channels')) {
        unawaited(e2ee.syncChannelKeys(s.info.id).then((_) => _e2eeRetryChannels(s)));
      }
    }
    changed();
  }

  /// Someone's keys changed (a new key after a forgotten passphrase, or a server that
  /// slipped in its own): a line in the conversation, a warning if they were verified.
  void _e2eeIdentityChanged(String accountId, String user, bool wasVerified) {
    final s = sessions[accountId];
    final b = s?.find(user);
    if (s == null || b == null) return;
    b.identityWarning = wasVerified;
    _event(s, b.name, wasVerified
        ? l10n.e2eeChangedVerified(b.name)
        : l10n.e2eeChangedInfo(b.name));
    changed();
  }

  /// A line about someone's encryption in the private chat with them.
  void _e2eeNotice(String accountId, String user, String Function(Object? name) text) {
    final s = sessions[accountId];
    final b = s?.find(user);
    if (s == null || b == null) return;
    _event(s, b.name, text(b.name));
    changed();
  }

  bool _isEncrypted(ChatLine l) => l.extra?['e2ee'] is Map || l.extra?['e2ee_ch'] is Map;

  /// An end-to-end encrypted channel's encryption id (4.2), or null.
  String? _encChannel(AccountSession s, String buffer) => buffer.startsWith('#') ? (s.find(buffer)?.e2eeChannel?['id'] as String?) : null;

  /// Whether a Magnup window is an end-to-end encrypted channel.
  bool isEncryptedChannel(String accountId, String buffer) {
    final s = sessions[accountId];
    return s != null && _encChannel(s, buffer) != null;
  }

  /// Opens an encrypted line in place (the text is not on the server). `peer` is the
  /// other person of the private chat.
  Future<void> _decryptLine(AccountSession s, ChatLine line, String peer) async {
    final pc = line.extra?['e2ee_ch'];
    if (pc is Map) return _decryptChannelLine(s, line, pc.cast<String, dynamic>(), peer);
    final p = line.extra?['e2ee'];
    if (p is! Map) return;
    final payload = p.cast<String, dynamic>();
    final (content, fail) = await e2ee.decrypt(s.info.id, payload,
        msgid: line.msgid, from: line.from ?? '', peer: peer, ts: line.time.millisecondsSinceEpoch, expires: line.expires?.millisecondsSinceEpoch);
    if (content == null) {
      // An envelope made for this device that did not open: ask the sender's device to
      // send it again in a new session (karar 0048 §G). Not for old messages.
      final recent = DateTime.now().difference(line.time) < const Duration(days: 30);
      final hoping = fail != E2eeFail.locked && recent && line.msgid != null && e2ee.canRepair(s.info.id, payload) && await e2ee.requestRepair(s.info.id, line.msgid!, payload);
      line.spans = [StyledSpan(switch (fail) {
        _ when hoping => l10n.e2eeRetrying,
        E2eeFail.locked => l10n.e2eeLockedMsg,
        _ when e2ee.canRepair(s.info.id, payload) => l10n.e2eeRepairWait,
        // Short, because a whole run of old messages shows it (karar 0048).
        E2eeFail.notForThisDevice => l10n.e2eeBeforeDevice,
        _ => l10n.e2eeCantOpen,
      }, italic: true)];
    } else {
      _applyContent(line, content);
    }
    changed();
  }

  /// Opens a line of an encrypted channel (4.2). No repair here: a sender key that has not
  /// arrived yet opens the line when it does ([E2ee.onChannelKeys]).
  Future<void> _decryptChannelLine(AccountSession s, ChatLine line, Map<String, dynamic> payload, String window) async {
    final (content, fail) = await e2ee.decryptChannel(s.info.id, payload,
        window: _encChannel(s, window),
        msgid: line.msgid, from: line.from ?? '', ts: line.time.millisecondsSinceEpoch, expires: line.expires?.millisecondsSinceEpoch);
    if (content == null) {
      line.spans = [StyledSpan(switch (fail) {
        E2eeFail.locked => l10n.e2eeChLocked,
        E2eeFail.waitingKey => l10n.e2eeChWaiting,
        E2eeFail.beforeJoined => l10n.e2eeChBeforeJoined,
        E2eeFail.notForThisDevice => l10n.e2eeBeforeDevice,
        _ => l10n.e2eeCantOpen,
      }, italic: true)];
    } else {
      _applyContent(line, content);
    }
    changed();
  }

  /// Tries the encrypted channels' lines again (their sender keys arrived).
  void _e2eeRetryChannels(AccountSession s) {
    for (final b in s.buffers.values) {
      if (b.e2eeChannel == null) continue;
      for (final l in b.lines) {
        if (l.extra?['e2ee_ch'] is Map && !l.deleted) unawaited(_decryptLine(s, l, b.name));
      }
    }
    final t = openThread;
    if (t != null && t.accountId == s.info.id) {
      for (final l in [if (t.root != null) t.root!, ...t.lines]) {
        if (l.extra?['e2ee_ch'] is Map && !l.deleted) unawaited(_decryptLine(s, l, t.buffer));
      }
    }
  }

  /// Turns on end-to-end encryption in a private channel (managers; 4.2). Returns the
  /// error text, or null.
  Future<String?> enableChannelE2ee(String accountId, String buffer) async {
    final r = await mreq(accountId, 'channel.e2ee.enable', {'name': buffer, 'confirm': buffer});
    if (!r.ok) return r.message;
    final s = sessions[accountId];
    final c = (r.r['channel'] as Map?)?.cast<String, dynamic>();
    if (s != null && c != null) _magnupChannelFields(s, s.buffer(buffer), c);
    changed();
    return null;
  }

  /// Members of an encrypted channel who cannot read it on any device (no encryption set
  /// up), or null when it cannot be told.
  Future<List<String>?> channelE2eeUnreadable(String accountId, String buffer) async {
    final s = sessions[accountId];
    final id = s == null ? null : _encChannel(s, buffer);
    if (id == null) return null;
    return e2ee.channelUnreadable(accountId, buffer, id);
  }

  void _applyContent(ChatLine line, E2eeContent content) {
    var t = content.text;
    if (t.startsWith('\x01ACTION ') && t.endsWith('\x01')) t = '* ${line.from} ${t.substring(8, t.length - 1)}';
    line.spans = t.isEmpty ? const [StyledSpan('')] : parseIrcFormatting(t);
    // Opened under a key never accepted for the sender: the server could have made it.
    if (content.unverified) line.spans = [StyledSpan('${l10n.e2eeUnverifiedSender} ', italic: true), ...line.spans];
    final raw = line.rawAttachments ?? const <Attachment>[];
    line.attachments = [
      for (final f in content.files)
        if (raw.where((r) => r.id == f['id']).firstOrNull case final r?)
          Attachment(
            id: r.id,
            url: r.url,
            name: f['name'] as String? ?? 'dosya',
            size: (f['size'] as num?)?.toInt() ?? r.size,
            mime: f['mime'] as String? ?? 'application/octet-stream',
            width: (f['w'] as num?)?.toInt(),
            height: (f['h'] as num?)?.toInt(),
            enc: f,
          ),
    ];
    if (content.voice != null) line.extra = {...?line.extra, 'voice': content.voice};
  }

  /// Tries again every locked line of an account (after unlocking or a restore).
  void _e2eeRetry(AccountSession s) {
    for (final b in s.buffers.values) {
      for (final l in b.lines) {
        if (_isEncrypted(l)) unawaited(_decryptLine(s, l, b.name));
      }
    }
  }

  /// Unlocks this device's key with the recovery passphrase.
  Future<bool> e2eeUnlock(String accountId, String passphrase) async {
    final ok = await e2ee.unlock(accountId, passphrase);
    final s = sessions[accountId];
    if (ok && s != null) {
      _e2eeRetry(s);
      for (final b in s.buffers.values) {
        b.encrypted = null;
      }
    }
    changed();
    return ok;
  }

  /// Restores the encrypted history backup and opens what it holds.
  Future<int?> e2eeRestore(String accountId) => e2ee.restoreHistory(accountId);

  Future<String?> e2eeSetUp(String accountId, String passphrase, {bool replace = false, String? password}) async {
    final err = await e2ee.setUp(accountId, passphrase, replace: replace, password: password);
    final s = sessions[accountId];
    if (err == null && s != null) {
      for (final b in s.buffers.values) {
        b.encrypted = null;
      }
      _e2eeRetry(s);
    }
    changed();
    return err;
  }

  void e2eeSkip(String accountId) {
    e2eeSkipped.add(accountId);
    _savePrefs();
    changed();
  }

  /// The fields that make a private-chat message encrypted, or empty when it cannot be.
  /// Null: the message must not go (a v2 conversation would drop to an unconfirmed key;
  /// the person was told, and sending again goes on).
  Future<Map<String, dynamic>?> _dmCipher(AccountSession s, String buffer, E2eeContent content) async {
    await _pinCheck(s, buffer);
    final ch = _encChannel(s, buffer);
    if (ch != null) return _chCipher(s, buffer, ch, content);
    if (buffer.startsWith('#') || buffer.isEmpty || (content.text.isEmpty && content.files.isEmpty && content.voice == null)) return const {};
    final Map<String, dynamic>? p;
    try {
      p = await e2ee.encrypt(s.info.id, buffer, content);
    } on E2eeHeld catch (h) {
      _e2eeHeld(s, h);
      return null;
    }
    final b = s.find(buffer);
    final ready = e2ee.of(s.info.id).status == E2eeStatus.ready;
    if (b != null) b.encrypted = ready ? p != null : null;
    return p == null ? const {} : {'text': '', 'e2ee': p};
  }

  /// The fields of a message for an encrypted channel (4.2), or null when it cannot go: a
  /// line says why. Never plain text: the server would refuse it anyway.
  Future<Map<String, dynamic>?> _chCipher(AccountSession s, String buffer, String channelId, E2eeContent content) async {
    if (s.find(buffer)?.e2eeDowngraded ?? false) {
      _addLine(s, s.find(buffer)!, ChatLine.plain(LineKind.error, l10n.e2eeChServerDowngrade));
      changed();
      return null;
    }
    for (var attempt = 0; attempt < 2; attempt++) {
      try {
        final p = await e2ee.encryptChannel(s.info.id, name: buffer, channelId: channelId, content: content);
        return {'text': '', 'e2ee': p};
      } on E2eeChannelError catch (e) {
        // The members changed while the key went out: once more with a new key.
        if (e.problem == E2eeChannelProblem.rekey && attempt == 0) continue;
        _addLine(s, s.find(buffer) ?? s.buffers['']!,
            ChatLine.plain(LineKind.error, e.problem == E2eeChannelProblem.notReady ? l10n.e2eeChNotReady : l10n.e2eeChCantSend));
        changed();
        return null;
      }
    }
    return null;
  }

  /// Sends a message, and once more under a new sender key when the server says the
  /// encrypted channel's members changed in between (4.2).
  Future<(MagnupReply, Map<String, dynamic>?)> _sendCiphered(
      AccountSession s, String buffer, E2eeContent content, Map<String, dynamic>? cipher, Map<String, dynamic> params) async {
    var c = cipher;
    if (c == null) return (MagnupReply(false, const {}, {'code': 'forbidden', 'msg': l10n.e2eeChCantSend}), null);
    var r = await mreq(s.info.id, 'msg.send', {...params, ...c});
    final ch = _encChannel(s, buffer);
    if (!r.ok && r.code == 'conflict' && ch != null) {
      e2ee.channelMembersChanged(s.info.id, ch);
      c = await _chCipher(s, buffer, ch, content);
      if (c == null) return (r, null);
      r = await mreq(s.info.id, 'msg.send', {...params, ...c});
    }
    return (r, c);
  }

  void _e2eeHeld(AccountSession s, E2eeHeld h) {
    e2ee.acceptDowngrade(s.info.id, h.peer);
    final b = s.find(h.peer);
    if (b != null) {
      b.encrypted = null;
      _event(s, b.name, l10n.e2eeDowngradeHeld(b.name));
    }
    changed();
  }

  /// After sending: this device keeps what it sent (its own envelope is not in it).
  void _rememberSent(AccountSession s, String buffer, Map<String, dynamic> cipher, Map<String, dynamic>? m, E2eeContent content) {
    final p = cipher['e2ee'];
    if (p is! Map<String, dynamic> || m == null) return;
    // An encrypted channel's message is kept under the channel's encryption id.
    final peer = p['v'] == 3 ? '#${p['ch']}' : buffer;
    unawaited(e2ee.remember(s.info.id, '${m['id']}', peer, p, content, ts: (m['ts'] as num?)?.toInt(), expires: (m['expires'] as num?)?.toInt()));
  }

  // ------------------------------------------------------------------ disappearing messages, retention

  void _applyConvSettings(Buffer b, Map<String, dynamic> d) {
    b.disappear = (d['disappear'] as num?)?.toInt() ?? 0;
    b.retentionDays = (d['retention_days'] as num?)?.toInt() ?? 0;
    b.retentionSource = d['retention_source'] as String? ?? 'server';
  }

  /// Asks once per window for its timer and retention (servers before 2.0 have neither).
  Future<void> loadConvSettings(String accountId, String buffer, {bool force = false}) async {
    final s = sessions[accountId];
    final b = s?.find(buffer);
    if (s == null || b == null || !s.isMagnup || s.guest != null || b.isServer || buffer.startsWith('~')) return;
    if (b.retentionDays != null && !force) return;
    if (!(s.serverInfo?['features'] as List? ?? const []).contains('privacy')) return;
    b.retentionDays ??= 0;
    final r = await mreq(accountId, 'conv.settings', {'target': _target(buffer)});
    if (r.ok) {
      _applyConvSettings(b, r.r);
      changed();
    }
  }

  /// Bulk delete (karar 0050 §L): how many messages a filter would remove, or the error text.
  Future<(int?, List<Map<String, dynamic>>, String?)> purgePreview(String accountId, String buffer, Map<String, dynamic> filter) async {
    final r = await mreq(accountId, 'channel.purge.preview', {'name': buffer, ...filter});
    if (!r.ok) return (null, const <Map<String, dynamic>>[], _purgeError(r));
    return ((r.r['count'] as num?)?.toInt() ?? 0, (r.r['channels'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>(), null);
  }

  /// Runs a bulk delete; a big channel can take a while, so up to ten minutes. Returns
  /// (deleted, error text).
  Future<(int, String?)> purge(String accountId, String buffer, Map<String, dynamic> filter) async {
    final r = await mreq(accountId, 'channel.purge', {'name': buffer, ...filter}, const Duration(minutes: 10));
    if (!r.ok) return (0, _purgeError(r));
    return ((r.r['deleted'] as num?)?.toInt() ?? 0, null);
  }

  String _purgeError(MagnupReply r) => switch (r.code) {
        'forbidden' => l10n.purgeForbidden,
        'rate_limited' => l10n.purgeBusy,
        'not_found' => l10n.purgeNotFound,
        'offline' => l10n.purgeOffline,
        _ => r.message,
      };

  /// Sets the disappearing-message timer of a window: 0, 300, 3600, 86400 or 604800 s.
  Future<String?> setDisappear(String accountId, String buffer, int seconds) async {
    final s = sessions[accountId];
    final b = s?.find(buffer);
    final r = await mreq(accountId, 'conv.disappear', {'target': _target(buffer), 'seconds': seconds});
    if (!r.ok) return r.code == 'forbidden' ? l10n.dsManagersOnly : r.message;
    if (b != null) _applyConvSettings(b, r.r);
    changed();
    return null;
  }

  /// A message whose time is up: out of its window and off this device.
  void _forgetLine(AccountSession s, Map<String, dynamic> d) {
    final id = '${d['id']}';
    e2ee.forgetMessage(s.info.id, id);
    s.find(_bufferOf(d['target'] as String? ?? ''))?.lines.removeWhere((l) => l.msgid == id);
    final t = openThread;
    if (t != null && t.accountId == s.info.id) t.lines.removeWhere((l) => l.msgid == id);
  }

  /// Every few seconds: disappearing messages whose time is up leave the screen and the
  /// device even when the server's deletion has not arrived (offline, a closed laptop).
  void sweepDisappearing() {
    final now = DateTime.now();
    var any = false;
    for (final s in sessions.values) {
      if (!s.isMagnup) continue;
      for (final b in s.buffers.values) {
        final before = b.lines.length;
        b.lines.removeWhere((l) => l.expires != null && !l.expires!.isAfter(now));
        any |= before != b.lines.length;
      }
      final t = openThread;
      if (t != null && t.accountId == s.info.id) {
        final before = t.lines.length;
        t.lines.removeWhere((l) => l.expires != null && !l.expires!.isAfter(now));
        any |= before != t.lines.length;
      }
      if (e2ee.of(s.info.id).status == E2eeStatus.ready) any |= e2ee.sweepExpired(s.info.id).isNotEmpty;
    }
    if (any) changed();
  }

  /// Whether files to this private chat go encrypted (both sides have keys).
  /// In an encrypted channel (4.2) always: a file is never uploaded in the clear there.
  Future<bool> _dmEncrypts(AccountSession s, String buffer) async {
    await _pinCheck(s, buffer);
    return _encChannel(s, buffer) != null || (!buffer.startsWith('#') && buffer.isNotEmpty && await e2ee.modeFor(s.info.id, buffer) > 0);
  }

  /// Encrypts a file on this device and uploads only ciphertext. Returns the encrypted
  /// details for the message, or an error.
  Future<(Map<String, dynamic>?, String?)> _uploadEncrypted(String accountId, String path) async {
    final bytes = await plat.readBytes(path);
    final name = path.split(RegExp(r'[/\\]')).last;
    final mime = mimeOf(name);
    String? thumb;
    int? w, h;
    if (mime.startsWith('image/')) (thumb, w, h) = await makeThumbnail(bytes);
    final (data, key) = await encryptFile(bytes);
    final tmp = '${await plat.tempDir()}${plat.pathSep}sifreli-${DateTime.now().microsecondsSinceEpoch}.bin';
    await plat.writeBytes(tmp, data);
    final r = await _mupload(accountId, tmp, 'file');
    plat.deleteFile(tmp);
    if (!r.ok) return (null, r.message);
    final id = (r.r['attachment'] as Map<String, dynamic>)['id'] as String;
    return (
      {'id': id, ...key, 'name': name, 'mime': mime, 'size': bytes.length, if (w != null) 'w': w, if (h != null) 'h': h, if (thumb != null) 'th': thumb},
      null
    );
  }

  /// Finds out whether a private chat will be encrypted (for the lock in its header).
  Future<void> e2eeCheckBuffer(String accountId, String buffer) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup || buffer.startsWith('#') || buffer.isEmpty || buffer.startsWith('~')) return;
    final b = s.find(buffer);
    if (b == null) return;
    if (e2ee.of(accountId).status != E2eeStatus.ready) {
      b.encrypted = null;
      return;
    }
    final mode = await e2ee.modeFor(accountId, buffer);
    final now = mode > 0;
    if (b.encrypted != now || b.e2eeMode != mode) {
      b.encrypted = now;
      b.e2eeMode = mode;
      changed();
    }
  }

  void _magnupReady(AccountSession s, Map<String, dynamic> d) {
    final user = d['user'] as Map<String, dynamic>;
    s.nick = user['username'] as String?;
    s.serverRole = user['role'] as String? ?? 'member';
    s.authRequired = false;
    final wasGuest = s.guest != null;
    s.guest = d['guest'] is Map ? GuestVisit((d['guest'] as Map).cast<String, dynamic>()) : null;
    s.guestWait = s.guestEnded = null;
    s.guestAsked.clear();
    s.guestHome = null;
    if (s.guest?.home == true) unawaited(loadGuestHome(s.info.id));
    _guestLinkAfterReady(s, wasGuest);
    _magnupRoles(s, d['roles']);
    _magnupCategories(s, d['categories']);
    s.perms = (d['perms'] as num?)?.toInt() ?? 0;
    s.permList = [for (final p in (d['perm_list'] as List<dynamic>? ?? [])) PermDef.fromJson(p as Map<String, dynamic>)];
    s.safety = (d['safety'] as Map<String, dynamic>?) ?? {};
    _magnupBlocks(s, d['blocks']);
    s.callPolicy = (d['privacy'] as Map?)?['calls'] as String? ?? 'everyone';
    if (s.guest == null) loadScheduled(s.info.id);
    // Open tables right away, so "Masan bekliyor" shows after a reload (karar 0046).
    loadTables(s.info.id);
    s.openReports = (s.safety['open_reports'] as num?)?.toInt() ?? 0;
    s.state = ConnState.connected;
    final server = d['server'] as Map<String, dynamic>?;
    if (server != null) {
      s.serverInfo = server;
      s.network = server['name'] as String?;
    }
    // Carried by `ready` (since 1.3): inbox badge, events for the home page, radio stations.
    _inboxFromReady(s, d);
    s.events = [for (final e in (d['events'] as List<dynamic>? ?? const [])) (e as Map).cast<String, dynamic>()];
    s.stations = [for (final e in (d['stations'] as List<dynamic>? ?? const [])) (e as Map).cast<String, dynamic>()];
    _magnupUser(s, user);
    _syncLocale(s, user['locale'] as String?);
    // The profile picture is chosen once in the app (Profil) and may have been picked
    // before this server was added: send it now if the server has none, so others see it.
    final me = (s.nick ?? '').toLowerCase();
    final pic = avatarPath;
    if (pic != null && s.guest == null && me.isNotEmpty && !s.avatars.containsKey(me)) {
      unawaited(_mupload(s.info.id, pic, 'avatar').then((r) {
        final u = r.r['user'];
        if (r.ok && u is Map<String, dynamic>) {
          _magnupUser(s, u);
          changed();
        }
      }));
    }
    // A first visit to this server shows the short tour (karar 0041).
    final joinedAt = (s.safety['joined'] as num?)?.toInt() ?? 0;
    final key = '${s.info.magnup!.host}|${(s.nick ?? '').toLowerCase()}';
    if (s.guest == null && !toured.contains(key) && DateTime.now().millisecondsSinceEpoch - joinedAt < 3 * 86400000) tourFor = s.info.id;
    // Remember the username and a friendly name for the server list.
    final m = s.info.magnup!;
    final rename = s.network != null && s.network!.isNotEmpty && s.info.name == m.host;
    if (m.username != s.nick || rename) {
      m.username = s.nick ?? m.username;
      if (rename) s.info.name = s.network!;
      saveMagnupAccount(s);
    }
    _magnupUsers(s, d['users']);
    s.presence.clear();
    _magnupPresenceList(s, d['presence']);
    s.snapshotLast.clear();
    final joined = <String>{};
    for (final st in (d['channels'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>()) {
      final b = _magnupChannelState(s, st, select: false);
      joined.add(b.name.toLowerCase());
      s.snapshotLast[b.name.toLowerCase()] = (st['last_message'] as num?)?.toInt() ?? 0;
    }
    for (final b in s.buffers.values) {
      if (b.isChannel && !joined.contains(b.name.toLowerCase())) b.joined = false;
    }
    // Nothing of an earlier visit (or of a member who used this browser) stays in the list.
    if (s.guest != null) s.buffers.removeWhere((k, b) => !b.isServer && !b.joined);
    for (final dm in (d['dms'] as List<dynamic>? ?? [])) {
      final j = dm as Map<String, dynamic>;
      final u = j['user'] as Map<String, dynamic>;
      _magnupUser(s, u);
      final unread = (j['unread'] as num?)?.toInt() ?? 0;
      final name = u['username'] as String;
      s.snapshotLast[name.toLowerCase()] = (j['last_message'] as num?)?.toInt() ?? 0;
      // Private conversations appear when they have something new (or were open at exit).
      final open = _openAtExit[s.info.id]?.contains(name.toLowerCase()) ?? false;
      if (unread == 0 && !open && s.find(name) == null) continue;
      final b = s.buffer(name);
      final visible = selectedAccount == s.info.id && selectedBuffer.toLowerCase() == b.name.toLowerCase();
      if (!visible && unread > 0) {
        b.unread = unread;
        b.highlighted = true;
      }
    }
    s.emoji = _magnupEmoji(d['emoji']);
    s.voice.clear();
    for (final v in (d['voice'] as List<dynamic>? ?? [])) {
      final r = v as Map<String, dynamic>;
      s.voice[(r['room'] as String).toLowerCase()] = (r['participants'] as List<dynamic>).cast<Map<String, dynamic>>();
    }
    // Windows already on screen get what was said while we were away; others load on open.
    for (final b in s.buffers.values.toList()) {
      if (b.isServer) continue;
      final key = AppState.bufferKey(s.info.id, b.name);
      if (_historyLoaded.contains(key)) {
        _magnupCatchUp(s, b);
      }
    }
    // A guest's first page is chosen in [_guestPlace].
    if (s.guest == null && selectedAccount == s.info.id && selectedBuffer.isEmpty) {
      final first = s.buffers.values.where((b) => b.isChannel && b.joined).firstOrNull;
      if (first != null) select(s.info.id, first.name);
    }
    changed();
  }

  // ------------------------------------------------------------------ history and read state

  /// First time a window opens: the latest messages from the server.
  Future<void> _magnupLoadHistory(AccountSession s, Buffer b) async {
    if (b.isServer) return;
    final key = AppState.bufferKey(s.info.id, b.name);
    if (!_historyLoaded.add(key)) return;
    final r = await mreq(s.info.id, 'msg.history', {'target': _target(b.name), 'limit': 60});
    if (!r.ok) {
      _historyLoaded.remove(key);
      return;
    }
    final msgs = (r.r['messages'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    if (msgs.length < 60) b.historyEnd = true;
    final have = {for (final l in b.lines) if (l.msgid != null) l.msgid};
    final older = [for (final m in msgs) if (!have.contains('${m['id']}')) _magnupLine(s, m)];
    if (older.isEmpty) {
      changed();
      return;
    }
    final keep = List<ChatLine>.of(b.lines);
    b.lines
      ..clear()
      ..addAll(older)
      ..addAll(keep);
    if (b.markerAt != null) b.markerAt = b.markerAt! + older.length;
    _magnupMarkReadIfVisible(s, b);
    changed();
  }

  /// After a reconnect: messages that arrived while we were away, without notifications.
  Future<void> _magnupCatchUp(AccountSession s, Buffer b) async {
    final r = await mreq(s.info.id, 'msg.history', {'target': _target(b.name), 'limit': 100});
    if (!r.ok) return;
    final msgs = (r.r['messages'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    final have = {for (final l in b.lines) if (l.msgid != null) l.msgid};
    var added = false;
    for (final m in msgs) {
      if (have.contains('${m['id']}')) continue;
      b.add(_magnupLine(s, m));
      added = true;
    }
    if (added) changed();
  }

  /// Loads older messages above the first one on screen. Returns false at the beginning.
  Future<bool> loadOlder(String accountId, String buffer) async {
    final s = sessions[accountId];
    final b = s?.find(buffer);
    if (s == null || b == null || !s.isMagnup || b.isServer) return false;
    if (b.historyEnd || b.loadingOlder) return false;
    final key = AppState.bufferKey(accountId, b.name);
    if (!_historyLoaded.contains(key)) return false; // the first page is still on its way
    final first = b.lines.where((l) => l.msgid != null).firstOrNull;
    if (first == null) {
      b.historyEnd = true;
      changed();
      return false;
    }
    b.loadingOlder = true;
    changed();
    final r = await mreq(accountId, 'msg.history', {'target': _target(b.name), 'before': int.parse(first.msgid!), 'limit': 60});
    b.loadingOlder = false;
    if (!r.ok) {
      changed();
      return false;
    }
    final msgs = (r.r['messages'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    if (msgs.length < 60) b.historyEnd = true;
    final have = {for (final l in b.lines) if (l.msgid != null) l.msgid};
    final older = [for (final m in msgs) if (!have.contains('${m['id']}')) _magnupLine(s, m)];
    // Older pages sit above what is on screen; trim the newest end only if the window gets huge.
    b.lines.insertAll(0, older);
    if (b.markerAt != null) b.markerAt = b.markerAt! + older.length;
    changed();
    return older.isNotEmpty;
  }

  // ------------------------------------------------------------------ games (karar 0043)

  /// Game kinds and quiz categories (fetched once per connection).
  Future<void> loadGameKinds(String accountId) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup || s.gameKinds.isNotEmpty) return;
    final r = await mreq(accountId, 'game.kinds');
    if (!r.ok) return;
    s.gameKinds = [for (final k in (r.r['kinds'] as List<dynamic>? ?? const [])) (k as Map).cast<String, dynamic>()];
    s.quizCategories = [for (final c in (r.r['quiz_categories'] as List<dynamic>? ?? const [])) '$c'];
    changed();
  }

  /// Open tables I can see (the lobby).
  Future<void> loadTables(String accountId) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup) return;
    final r = await mreq(accountId, 'game.list');
    if (!r.ok) return;
    for (final t in (r.r['tables'] as List<dynamic>? ?? const [])) {
      final m = tableNames((t as Map).cast<String, dynamic>());
      final id = (m['id'] as num).toInt();
      if (!_olderTable(s, m)) s.tables[id] = {...?s.tables[id], ...m};
    }
    changed();
  }

  /// Is this view of a table older than the one we have? (`rev` goes up with every change
  /// on the server; a reply can arrive after a newer event.)
  bool _olderTable(AccountSession s, Map<String, dynamic> t) {
    final have = (s.tables[(t['id'] as num).toInt()]?['rev'] as num?)?.toInt();
    final got = (t['rev'] as num?)?.toInt();
    return have != null && got != null && got < have;
  }

  /// Keeps a full view unless we already have a newer one. Returns whether it was kept.
  bool _storeTable(AccountSession s, Map<String, dynamic> t) {
    if (_olderTable(s, t)) return false;
    s.tables[(t['id'] as num).toInt()] = tableNames(t);
    return true;
  }

  /// game.create / join / start / leave / watch / move / rematch / get. The table, or an
  /// error message in `.$2`.
  Future<(Map<String, dynamic>?, String?)> gameCall(String accountId, String method, Map<String, dynamic> params) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup) return (null, null);
    final r = await mreq(accountId, method, params);
    if (!r.ok) return (null, r.message);
    final t = r.r['table'];
    if (t is Map) {
      final m = t.cast<String, dynamic>();
      m['_rx'] = DateTime.now().millisecondsSinceEpoch;
      if (!_storeTable(s, m)) {
        changed();
        return (s.tables[(m['id'] as num).toInt()], null);
      }
      changed();
      return (m, null);
    }
    changed();
    return (null, null);
  }

  void _gameEnded(AccountSession s, Map<String, dynamic> t) {
    if (t['status'] != 'done') return;
    final o = t['outcome'];
    final you = t['you'];
    if (o is! Map || you is! num) return;
    final key = 'g${t['id']}-${(t['rematch'] as List?)?.length ?? 0}-${o['reason']}';
    if (_announcedGames.contains(key)) return;
    _announcedGames.add(key);
    // The table screen plays the win / lose sound (game_kit.dart).
  }

  // ------------------------------------------------------------------ events (karar 0043)

  /// event.create / event.update / event.cancel / event.delete / event.rsvp. Error or null.
  Future<String?> eventCall(String accountId, String method, Map<String, dynamic> params) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup) return null;
    final r = await mreq(accountId, method, params);
    if (!r.ok) return r.message;
    // A recurring series (karar 0048) answers with every occurrence it changed.
    final many = [
      if (r.r['events'] is List) for (final x in r.r['events'] as List) (x as Map).cast<String, dynamic>() else if (r.r['event'] is Map) (r.r['event'] as Map).cast<String, dynamic>(),
    ];
    if (many.isNotEmpty) {
      final ids = {for (final x in many) x['id']};
      s.events = [...s.events.where((x) => !ids.contains(x['id'])), ...many]..sort((a, b) => ((a['starts'] as num?) ?? 0).compareTo((b['starts'] as num?) ?? 0));
    } else if (method == 'event.delete') {
      final gone = r.r['removed'] is List ? (r.r['removed'] as List).toSet() : {params['id']};
      s.events = s.events.where((x) => !gone.contains(x['id'])).toList();
    }
    changed();
    return null;
  }

  // ------------------------------------------------------------------ inbox (karar 0043, 0052 §A)

  /// The inbox's activity tab: groups, newest first; `before` is the last group's `last`.
  /// Null on error.
  Future<(List<InboxGroup>, int?, bool)?> loadInboxActivity(String accountId, {int? before}) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup) return null;
    if (s.inboxLegacy) {
      // A 3.0/3.1 server: every item is a group of its own.
      final old = await _legacyInbox(accountId, before: before);
      if (old == null) return null;
      final groups = [
        for (final i in old.$1.where((i) => i['kind'] != 'dm'))
          InboxGroup(
            id: ((i['message'] as Map)['id'] as num).toInt(),
            kind: i['kind'] as String? ?? 'mention',
            buffer: i['target'] as String? ?? '',
            line: _magnupLine(s, (i['message'] as Map).cast<String, dynamic>()),
            people: [((i['message'] as Map)['from'] as String?) ?? ''],
            peopleCount: 1,
            count: 1,
            unread: i['read'] == true ? 0 : 1,
          ),
      ];
      final cursor = old.$1.isEmpty ? null : ((old.$1.last['message'] as Map)['id'] as num?)?.toInt();
      return (groups, cursor, old.$2);
    }
    final r = await mreq(accountId, 'inbox.activity', {if (before != null) 'before': before, 'limit': 30});
    if (!r.ok) return null;
    final raw = (r.r['groups'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    final groups = [for (final g in raw) _inboxGroup(s, g)];
    final cursor = raw.isEmpty ? null : (raw.last['last'] as num?)?.toInt();
    return (groups, cursor, r.r['more'] == true);
  }

  /// The inbox's messages tab: one row per private conversation. Null on error.
  Future<(List<InboxChat>, bool)?> loadInboxChats(String accountId, {int? before}) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup) return null;
    if (s.inboxLegacy) {
      // A 3.0/3.1 server: the newest private messages from others, one row per person.
      if (before != null) return (<InboxChat>[], false);
      final old = await _legacyInbox(accountId);
      if (old == null) return null;
      final rows = <String, InboxChat>{};
      for (final i in old.$1.where((i) => i['kind'] == 'dm')) {
        final peer = _bufferOf(i['target'] as String? ?? '');
        final unread = i['read'] == true ? 0 : 1;
        final row = rows[peer.toLowerCase()];
        if (row == null) {
          final m = (i['message'] as Map).cast<String, dynamic>();
          rows[peer.toLowerCase()] = InboxChat(peer: peer, line: _magnupLine(s, m), last: (m['id'] as num?)?.toInt() ?? 0, unread: unread);
        } else {
          row.unread += unread;
        }
      }
      return (rows.values.toList(), false);
    }
    final r = await mreq(accountId, 'inbox.chats', {if (before != null) 'before': before, 'limit': 50});
    if (!r.ok) return null;
    final chats = [for (final c in (r.r['chats'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>()) _inboxChat(s, c)];
    return (chats, r.r['more'] == true);
  }

  /// Search in the inbox: (conversations, private messages as (window, line), activity groups).
  Future<(List<InboxChat>, List<(String, ChatLine)>, List<InboxGroup>)?> searchInbox(String accountId, String query) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup) return null;
    if (s.inboxLegacy) return (<InboxChat>[], <(String, ChatLine)>[], <InboxGroup>[]);
    final r = await mreq(accountId, 'inbox.search', {'query': query});
    if (!r.ok) return null;
    return (
      [for (final c in (r.r['chats'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>()) _inboxChat(s, c)],
      [
        for (final m in (r.r['messages'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>())
          (_bufferOf(m['target'] as String? ?? ''), _magnupLine(s, (m['message'] as Map).cast<String, dynamic>())),
      ],
      [for (final g in (r.r['activity'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>()) _inboxGroup(s, g)],
    );
  }

  /// The inbox part of `ready`: the badge, the muted list and which protocol the server has.
  void _inboxFromReady(AccountSession s, Map<String, dynamic> d) {
    s.inboxUnread = (d['inbox_unread'] as num?)?.toInt() ?? 0;
    // A 3.2 server sends the muted list; an older one knows only `inbox.list` / `inbox.read`.
    s.inboxLegacy = !d.containsKey('inbox_muted');
    _inboxMutedList(s, d['inbox_muted']);
    // The tabs' own counts (activity, chats) are not in `ready`: ask once.
    if (!s.inboxLegacy) _inboxRefreshSoon(s);
  }

  @visibleForTesting
  void debugInboxReady(AccountSession s, Map<String, dynamic> d) => _inboxFromReady(s, d);

  /// Whether the inbox counts are about to be asked for.
  @visibleForTesting
  bool debugInboxCountsAsked(String accountId) => _inboxCountTimers[accountId]?.isActive ?? false;

  /// `inbox.list` of 3.0/3.1 servers: (items newest first, more). Null on error.
  Future<(List<Map<String, dynamic>>, bool)?> _legacyInbox(String accountId, {int? before}) async {
    final s = sessions[accountId];
    if (s == null) return null;
    final r = await mreq(accountId, 'inbox.list', {if (before != null) 'before': before, 'limit': 50});
    if (!r.ok) return null;
    s.inboxUnread = (r.r['unread'] as num?)?.toInt() ?? s.inboxUnread;
    return ((r.r['items'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>(), r.r['more'] == true);
  }

  InboxGroup _inboxGroup(AccountSession s, Map<String, dynamic> g) {
    final people = <String>[];
    for (final p in (g['people'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>()) {
      final name = p['name'] as String? ?? '';
      final dn = (p['display'] as String? ?? '').trim();
      if (dn.isNotEmpty) s.displayNames[name.toLowerCase()] = dn;
      people.add(name);
    }
    return InboxGroup(
      id: (g['id'] as num).toInt(),
      kind: g['kind'] as String? ?? 'mention',
      buffer: g['target'] as String? ?? '',
      line: _magnupLine(s, (g['message'] as Map).cast<String, dynamic>()),
      people: people,
      peopleCount: (g['people_count'] as num?)?.toInt() ?? people.length,
      count: (g['count'] as num?)?.toInt() ?? 1,
      unread: (g['unread'] as num?)?.toInt() ?? 0,
      ref: (g['ref'] as num?)?.toInt(),
      about: g['about'] as String?,
    );
  }

  InboxChat _inboxChat(AccountSession s, Map<String, dynamic> c) {
    final u = (c['user'] as Map).cast<String, dynamic>();
    _magnupUser(s, u);
    return InboxChat(
      peer: u['username'] as String? ?? _bufferOf(c['target'] as String? ?? ''),
      line: _magnupLine(s, (c['message'] as Map).cast<String, dynamic>()),
      last: (c['last'] as num?)?.toInt() ?? 0,
      unread: (c['unread'] as num?)?.toInt() ?? 0,
      muted: c['muted'] == true,
      blocked: c['blocked'] == true,
    );
  }

  void _inboxCounts(AccountSession s, Map<String, dynamic> d) {
    s.inboxUnread = (d['unread'] as num?)?.toInt() ?? 0;
    s.inboxActivity = (d['activity'] as num?)?.toInt() ?? s.inboxActivity;
    s.inboxChats = (d['chats'] as num?)?.toInt() ?? s.inboxChats;
  }

  /// Marks groups, private conversations, or a whole tab (`all`: "activity" | "chats") read.
  Future<void> inboxRead(String accountId, {List<int> groups = const [], List<String> chats = const [], String? all}) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup) return;
    if (s.inboxLegacy) {
      // 3.0/3.1 servers keep one mark: activity up to a message (private conversations are
      // read by opening them).
      if (groups.isNotEmpty || all == 'activity') {
        final r = await mreq(accountId, 'inbox.read', {if (groups.isNotEmpty) 'upto': groups.reduce((a, b) => a > b ? a : b)});
        if (r.ok) s.inboxUnread = (r.r['unread'] as num?)?.toInt() ?? s.inboxUnread;
      }
    } else {
      final r = await mreq(accountId, 'inbox.read', {
        if (groups.isNotEmpty) 'groups': groups,
        if (chats.isNotEmpty) 'targets': [for (final c in chats) '@$c'],
        if (all != null) 'all': all,
      });
      if (r.ok) _inboxCounts(s, r.r);
    }
    // The conversations' own unread marks go with them.
    for (final c in chats) {
      final b = s.find(c);
      if (b != null) {
        b.unread = 0;
        b.highlighted = false;
      }
    }
    if (all == 'chats') {
      for (final b in s.buffers.values) {
        if (!b.isChannel && !b.isServer) {
          b.unread = 0;
          b.highlighted = false;
        }
      }
    }
    changed();
  }

  /// Hides groups or private conversations (a conversation comes back with its next message).
  Future<bool> inboxHide(String accountId, {List<int> groups = const [], List<String> chats = const []}) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup || s.inboxLegacy) return false;
    final r = await mreq(accountId, 'inbox.hide', {
      if (groups.isNotEmpty) 'groups': groups,
      if (chats.isNotEmpty) 'targets': [for (final c in chats) '@$c'],
    });
    if (r.ok) _inboxCounts(s, r.r);
    changed();
    return r.ok;
  }

  /// Mutes or unmutes a channel or private conversation on every device (karar 0052 §A).
  Future<String?> setInboxMuted(String accountId, String buffer, bool muted) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup) return l10n.commonNotConnected;
    if (s.inboxLegacy) return l10n.inboxMuteUnsupported;
    final r = await mreq(accountId, 'inbox.mute', {'target': _target(buffer), 'muted': muted});
    if (!r.ok) return r.message;
    _inboxMutedList(s, r.r['muted']);
    changed();
    return null;
  }

  void _inboxMutedList(AccountSession s, dynamic list) {
    final now = {for (final t in (list as List<dynamic>? ?? const [])) _bufferOf(t as String).toLowerCase()};
    // Unmuted (here or on another device): a "Sessiz" kept on this device goes too.
    for (final gone in s.inboxMuted.difference(now)) {
      final key = AppState.bufferKey(s.info.id, gone);
      if (notifyLevels[key] == 'none') notifyLevels.remove(key);
    }
    s.inboxMuted
      ..clear()
      ..addAll(now);
  }

  /// After `inbox.new`: the counts come from the server (a second message in a conversation
  /// that is already unread does not add one), once for a burst.
  void _inboxRefreshSoon(AccountSession s) {
    if (s.guest != null) return; // guests have no inbox
    if (s.inboxLegacy) {
      // 3.0/3.1 servers: one more item, as those apps counted.
      s.inboxUnread = (s.inboxUnread + 1).clamp(0, 99);
      return;
    }
    _inboxCountTimers[s.info.id]?.cancel();
    _inboxCountTimers[s.info.id] = Timer(const Duration(milliseconds: 400), () async {
      final r = await mreq(s.info.id, 'inbox.unread');
      if (r.ok) {
        _inboxCounts(s, r.r);
        changed();
      }
    });
  }

  // ------------------------------------------------------------------ search

  /// Server-side search over the channels and private chats this account can see.
  /// `target` narrows it to one window; `before` pages to older results.
  Future<List<SearchHit>?> searchMessages(String accountId, String query, {String? target, int? before}) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup || query.trim().isEmpty) return const [];
    final r = await mreq(accountId, 'msg.search', {
      'query': query.trim(),
      if (target != null) 'target': _target(target),
      if (before != null) 'before': before,
      'limit': 30,
    });
    if (!r.ok) return null;
    return [
      for (final m in (r.r['messages'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>())
        SearchHit(buffer: _bufferOf(m['target'] as String? ?? ''), line: _magnupLine(s, m)),
    ];
  }

  /// Opens the window a message lives in, loads older pages until the message is there,
  /// then scrolls to it and highlights it. Returns false if it could not be reached.
  Future<bool> openMessage(String accountId, String buffer, String msgid) async {
    final s = sessions[accountId];
    if (s == null) return false;
    final b = s.buffer(buffer);
    select(accountId, b.name);
    final key = AppState.bufferKey(accountId, b.name);
    for (var i = 0; i < 50 && !_historyLoaded.contains(key); i++) {
      await Future<void>.delayed(const Duration(milliseconds: 60));
    }
    final want = int.tryParse(msgid) ?? 0;
    for (var page = 0; page < 40 && b.byMsgid(msgid) == null; page++) {
      final first = b.lines.where((l) => l.msgid != null).firstOrNull;
      if (b.historyEnd || (first != null && int.parse(first.msgid!) < want)) break;
      while (b.loadingOlder) {
        await Future<void>.delayed(const Duration(milliseconds: 40));
      }
      if (!await loadOlder(accountId, b.name) && b.historyEnd) break;
    }
    if (b.byMsgid(msgid) == null) return false;
    b.focusMsgid = msgid;
    changed();
    Future<void>.delayed(const Duration(seconds: 3), () {
      if (b.focusMsgid == msgid) {
        b.focusMsgid = null;
        changed();
      }
    });
    return true;
  }

  void _magnupMarkReadIfVisible(AccountSession s, Buffer b) {
    final visible = selectedAccount == s.info.id && selectedBuffer.toLowerCase() == b.name.toLowerCase() && appActive;
    if (!visible) return;
    final last = b.lines.lastWhere((l) => l.msgid != null, orElse: () => ChatLine.plain(LineKind.server, ''));
    final id = int.tryParse(last.msgid ?? '');
    if (id == null) return;
    final key = AppState.bufferKey(s.info.id, b.name);
    if ((_magnupRead[key] ?? 0) >= id) return;
    _magnupRead[key] = id;
    mreq(s.info.id, 'read.mark', {'target': _target(b.name), 'id': id});
  }

  // ------------------------------------------------------------------ sending

  Future<void> _magnupError(AccountSession s, String buffer, MagnupReply r) async {
    if (r.ok) return;
    _addLine(s, s.find(buffer) ?? s.buffers['']!, ChatLine.plain(LineKind.error, r.message));
    changed();
  }

  Future<void> _magnupSay(AccountSession s, String buffer, String text,
      {String? replyTo, List<String> attachments = const [], List<Map<String, dynamic>> encFiles = const []}) async {
    if (buffer.isEmpty) {
      _addLine(s, s.buffers['']!, ChatLine.plain(LineKind.error, l10n.noServerWindowMsg));
      changed();
      return;
    }
    final content = E2eeContent(text: text, files: encFiles);
    final cipher = encFiles.isNotEmpty || attachments.isEmpty ? await _dmCipher(s, buffer, content) : const <String, dynamic>{};
    if (cipher == null) return;
    if (encFiles.isNotEmpty && cipher.isEmpty) {
      return _magnupError(s, buffer, MagnupReply(false, const {}, {'code': 'forbidden', 'msg': l10n.e2eeFileFailed}));
    }
    final (r, sent) = await _sendCiphered(s, buffer, content, cipher, {
      'target': _target(buffer),
      'text': text,
      if (replyTo != null) 'reply_to': int.tryParse(replyTo),
      if (attachments.isNotEmpty) 'attachments': attachments,
    });
    if (!r.ok || sent == null) return _magnupError(s, buffer, r);
    final m = r.r['message'] as Map<String, dynamic>;
    _rememberSent(s, buffer, sent, m, content);
    final b = s.buffer(buffer);
    if (b.byMsgid('${m['id']}') == null) {
      _addLine(s, b, _magnupLine(s, m));
      _magnupRead[AppState.bufferKey(s.info.id, b.name)] = (m['id'] as num).toInt();
    }
    changed();
  }

  /// A typed line (text or a /command) in a Magnup window.
  Future<void> _magnupInput(AccountSession s, String buffer, String line) async {
    if (line.startsWith('/') && !line.startsWith('//')) {
      // The server's commands (karar 0047): built-ins and bots' commands.
      if (await _magnupRunCommand(s, buffer, line)) return;
      // The app's own commands (/leave → /part …).
      final sp = line.indexOf(' ');
      final name = foldCommand(line.substring(1, sp < 0 ? line.length : sp));
      final alias = clientCommands.where((c) => foldCommand(c.name) == name).firstOrNull;
      if (alias != null && (alias.irc == 'theme' || alias.irc == 'np')) {
        send('/${alias.irc}${sp < 0 ? '' : line.substring(sp)}');
        return;
      }
      if (alias != null) line = '/${alias.irc}${sp < 0 ? '' : line.substring(sp)}';
    }
    final parsed = _call({'cmd': 'parse_input', 'line': line, 'buffer': buffer})['input'] as Map<String, dynamic>?;
    if (parsed == null) return;
    final id = s.info.id;
    Future<void> run(String m, Map<String, dynamic> p) async => _magnupError(s, buffer, await mreq(id, m, p));
    switch (parsed['type']) {
      case 'Say':
        await _magnupSay(s, _bufferOf(parsed['target'] as String), parsed['text'] as String);
      case 'Action':
        await _magnupSay(s, _bufferOf(parsed['target'] as String), '\x01ACTION ${parsed['text']}\x01');
      case 'Notice':
        await _magnupSay(s, _bufferOf(parsed['target'] as String), parsed['text'] as String);
      case 'Join':
        final r = await mreq(id, 'channel.join', {'name': parsed['channel']});
        if (!r.ok) return _magnupError(s, buffer, r);
        _magnupUsers(s, r.r['users']);
        final b = _magnupChannelState(s, r.r['state'] as Map<String, dynamic>, select: true);
        _magnupPresenceList(s, r.r['presence']);
        select(id, b.name);
      case 'Part':
        final ch = parsed['channel'] as String;
        final r = await mreq(id, 'channel.part', {'name': ch});
        final b = s.find(ch);
        if (r.ok && b != null) {
          b.joined = false;
          b.members = const [];
        }
        await _magnupError(s, buffer, r);
      case 'Query':
        final nick = parsed['nick'] as String;
        s.buffer(nick);
        select(id, nick);
        final text = parsed['text'] as String?;
        if (text != null && text.isNotEmpty) await _magnupSay(s, nick, text);
      case 'Topic':
        final ch = parsed['channel'] as String;
        final t = parsed['topic'] as String?;
        if (t == null) {
          final b = s.find(ch);
          _event(s, ch, (b?.topic ?? '').isEmpty ? l10n.noTopic : l10n.evTopicIs(b!.topic));
        } else {
          await run('channel.topic', {'name': ch, 'topic': t});
        }
      case 'Kick':
        await run('channel.kick', {'name': parsed['channel'], 'user': parsed['nick'], 'reason': parsed['reason'] ?? ''});
      case 'Ban':
        await run('channel.ban', {'name': parsed['channel'], 'user': parsed['target'], 'reason': parsed['reason'] ?? ''});
      case 'Unban':
        await run('channel.unban', {'name': parsed['channel'], 'user': parsed['mask']});
      case 'Rank':
        // /voice gives the VIP mark (5.3); any other "rank up" makes a channel manager.
        final role = parsed['add'] == true ? 'manager' : 'member';
        for (final n in (parsed['nicks'] as List<dynamic>)) {
          if (parsed['mode'] == 'v') {
            await run('channel.vip', {'name': parsed['channel'], 'user': n, 'on': parsed['add'] == true});
            continue;
          }
          await run('channel.role', {'name': parsed['channel'], 'user': n, 'role': role});
        }
      case 'Away':
        final reason = parsed['reason'] as String?;
        await run('presence.set', {'status': reason == null ? 'online' : 'away', 'message': reason ?? ''});
      case 'List':
        s.listLoading = true;
        final r = await mreq(id, 'channel.list');
        s.listLoading = false;
        if (!r.ok) return _magnupError(s, buffer, r);
        final list = [
          for (final c in (r.r['channels'] as List<dynamic>))
            ChannelListEntry(
              name: (c as Map<String, dynamic>)['name'] as String,
              users: (c['members_count'] as num?)?.toInt() ?? 0,
              topic: c['topic'] as String? ?? '',
            )
        ]..sort((a, b) => b.users.compareTo(a.users));
        s.channelList = list;
        s.channelListTotal = list.length;
      case 'Whois':
        final nick = parsed['nick'] as String;
        final r = await mreq(id, 'profile.get', {'user': nick});
        if (!r.ok) return _magnupError(s, buffer, r);
        final u = r.r['user'] as Map<String, dynamic>;
        final p = r.r['presence'] as Map<String, dynamic>?;
        _magnupUser(s, u);
        final st = l10n.presence('${p?['status']}');
        final dn = (u['display_name'] as String? ?? '').isEmpty ? '' : ' (${u['display_name']})';
        final about = (u['about'] as String? ?? '').isEmpty ? '' : ' — ${u['about']}';
        s.whois[nick.toLowerCase()] = WhoisData({
          'nick': u['username'],
          'realname': u['display_name'] ?? '',
          'away': p?['status'] == 'away' ? (p?['message'] ?? l10n.statusAway) : null,
          'extra': [
            if ((u['about'] as String? ?? '').isNotEmpty) u['about'],
            l10n.whoisStatus(st),
            if (u['role'] == 'owner') l10n.whoisOwner else if (u['role'] == 'admin') l10n.whoisAdmin else if (u['role'] == 'moderator') l10n.roleModerator,
          ],
          'channels': [
            for (final b in s.buffers.values)
              if (b.isChannel && b.members.any((m) => m.nick.toLowerCase() == nick.toLowerCase())) b.name
          ],
        });
        if (buffer.isNotEmpty) _event(s, buffer, '${u['username']}$dn: $st$about');
      case 'BanList':
        final ch = parsed['channel'] as String;
        final r = await mreq(id, 'channel.bans', {'name': ch});
        final b = s.find(ch);
        if (b != null) {
          b.bansLoading = false;
          b.bans = [
            for (final x in (r.r['bans'] as List<dynamic>? ?? []))
              BanInfo(
                mask: (x as Map<String, dynamic>)['user'] as String,
                setBy: x['by'] as String?,
                setAt: x['ts'] is num ? DateTime.fromMillisecondsSinceEpoch((x['ts'] as num).toInt()) : null,
              )
          ];
        }
        await _magnupError(s, buffer, r);
      case 'Invite':
        final r = await mreq(id, 'invite.create', {'uses': 1, 'hours': 168});
        if (!r.ok) return _magnupError(s, buffer, r);
        _event(s, buffer, l10n.inviteCode((r.r['invite'] as Map)['code']));
      case 'Nick':
        _addLine(s, s.find(buffer) ?? s.buffers['']!, ChatLine.plain(LineKind.error, l10n.nickFixed));
      case 'Quit':
        disconnect(id);
      case 'Error':
        _addLine(s, s.find(buffer) ?? s.buffers['']!, ChatLine.plain(LineKind.error, coreNoticeText(parsed)));
      case 'Ignore':
      case 'Unignore':
        _call({'cmd': 'input', 'id': id, 'buffer': buffer, 'line': line});
      default:
        _addLine(s, s.find(buffer) ?? s.buffers['']!, ChatLine.plain(LineKind.error, l10n.noSuchCmdMagnup));
    }
    changed();
  }

  // ------------------------------------------------------------------ message actions

  Future<void> magnupReact(AccountSession s, String buffer, ChatLine line, String emoji) async {
    final me = s.nick?.toLowerCase() ?? '';
    final mine = (line.reactions[emoji] ?? const []).any((n) => n.toLowerCase() == me);
    final r = await mreq(s.info.id, mine ? 'msg.unreact' : 'msg.react', {'id': int.parse(line.msgid!), 'emoji': emoji});
    await _magnupError(s, buffer, r);
  }

  Future<void> editMessage(String accountId, String buffer, ChatLine line, String text) async {
    final s = sessions[accountId];
    if (s == null || line.msgid == null) return;
    final t = markdownEnabled ? markdownToIrc(text) : text;
    if (_isEncrypted(line)) {
      // Files stay as they were; only the text changes (a new ratchet message).
      final content = E2eeContent(text: t, files: [for (final a in line.attachments) if (a.enc != null) a.enc!], voice: line.extra?['voice'] as Map<String, dynamic>?);
      final ch = _encChannel(s, buffer);
      if (line.extra?['e2ee_ch'] is Map && ch != null) {
        // An encrypted channel (4.2): the next message key of my sender key.
        final c = await _chCipher(s, buffer, ch, content);
        if (c == null) return;
        final p = c['e2ee'] as Map<String, dynamic>;
        final r = await mreq(accountId, 'msg.edit', {'id': int.parse(line.msgid!), 'e2ee': p});
        if (r.ok) await e2ee.remember(accountId, line.msgid!, '#$ch', p, content);
        return _magnupError(s, buffer, r);
      }
      final Map<String, dynamic>? p;
      try {
        p = await e2ee.encrypt(accountId, buffer, content);
      } on E2eeHeld catch (h) {
        return _e2eeHeld(s, h);
      }
      if (p == null) return _magnupError(s, buffer, MagnupReply(false, const {}, {'code': 'forbidden', 'msg': l10n.e2eeEditLocked}));
      final r = await mreq(accountId, 'msg.edit', {'id': int.parse(line.msgid!), 'e2ee': p});
      if (r.ok) await e2ee.remember(accountId, line.msgid!, buffer, p, content);
      return _magnupError(s, buffer, r);
    }
    // Never a plain edit in an encrypted channel (a server that stopped reporting it
    // would take it).
    await _pinCheck(s, buffer);
    if (_encChannel(s, buffer) != null) {
      final down = s.find(buffer)?.e2eeDowngraded ?? false;
      return _magnupError(s, buffer, MagnupReply(false, const {}, {'code': 'forbidden', 'msg': down ? l10n.e2eeChServerDowngrade : l10n.e2eeChCantSend}));
    }
    final r = await mreq(accountId, 'msg.edit', {'id': int.parse(line.msgid!), 'text': t});
    await _magnupError(s, buffer, r);
  }

  Future<void> deleteMessage(String accountId, String buffer, ChatLine line) async {
    final s = sessions[accountId];
    if (s == null || line.msgid == null) return;
    final r = await mreq(accountId, 'msg.delete', {'id': int.parse(line.msgid!)});
    await _magnupError(s, buffer, r);
  }

  /// Uploads files and sends them as one message (with optional text).
  Future<String?> sendFiles(String accountId, String buffer, List<String> paths, {String text = ''}) async {
    final s = sessions[accountId];
    if (s == null || !s.isMagnup) return l10n.fileMagnupOnly;
    final ids = <String>[];
    final enc = <Map<String, dynamic>>[];
    // In an encrypted private chat files are encrypted here first (karar 0047 §7).
    final encrypt = await _dmEncrypts(s, buffer);
    for (final p in paths) {
      uploading++;
      changed();
      if (encrypt) {
        final (meta, err) = await _uploadEncrypted(accountId, p);
        uploading--;
        if (meta == null) {
          changed();
          return err;
        }
        // At most four thumbnails ride along (the message has a size limit).
        if (enc.where((e) => e['th'] != null).length >= 4) meta.remove('th');
        enc.add(meta);
        ids.add(meta['id'] as String);
        continue;
      }
      final r = await _mupload(accountId, p, 'file');
      uploading--;
      if (!r.ok) {
        changed();
        return r.message;
      }
      ids.add((r.r['attachment'] as Map<String, dynamic>)['id'] as String);
    }
    await _magnupSay(s, buffer, text, attachments: ids, encFiles: enc);
    return null;
  }

  /// Sends the local profile (avatar, display name, about) to every logged-in Magnup server.
  Future<void> _syncMagnupProfile({bool avatar = false}) async {
    for (final s in sessions.values) {
      if (!s.isMagnup || s.authRequired || s.state != ConnState.connected) continue;
      await mreq(s.info.id, 'profile.set', {'display_name': profileRealName, 'about': profileAbout});
      if (avatar && avatarPath != null) {
        await _mupload(s.info.id, avatarPath!, 'avatar');
      }
    }
  }

  /// Opens (creating if needed) a voice room and connects to it.
  /// Votes in a poll (several options in a multiple-choice poll; none takes my vote back).
  Future<String?> vote(String accountId, ChatLine line, List<int> options) async {
    final r = await mreq(accountId, 'msg.vote', {'id': int.parse(line.msgid!), 'options': options});
    if (r.ok) {
      line.poll = r.r['poll'] as Map<String, dynamic>?;
      changed();
    }
    return r.ok ? null : r.message;
  }

  /// Uploads a recorded voice message and sends it (karar 0039).
  Future<String?> sendVoice(String accountId, String buffer, String path, int durationMs, List<int> waveform) async {
    try {
      return await _sendVoice(accountId, buffer, path, durationMs, waveform);
    } finally {
      // The recording is not kept on the device once sent (or failed).
      try {
        plat.deleteFile(path);
      } catch (_) {}
    }
  }

  Future<String?> _sendVoice(String accountId, String buffer, String path, int durationMs, List<int> waveform) async {
    final s = sessions[accountId];
    if (s != null && await _dmEncrypts(s, buffer)) {
      uploading++;
      changed();
      final (meta, err) = await _uploadEncrypted(accountId, path);
      uploading--;
      changed();
      if (meta == null) return err;
      final content = E2eeContent(files: [meta], voice: {'duration': durationMs, 'waveform': waveform});
      final cipher = await _dmCipher(s, buffer, content);
      if (cipher == null) return null;
      if (cipher.isEmpty) return l10n.e2eeVoiceFailed;
      final r = await mreq(accountId, 'msg.send', {'target': _target(buffer), 'text': '', 'attachments': [meta['id']], ...cipher});
      if (!r.ok) return r.message;
      final m = r.r['message'] as Map<String, dynamic>;
      _rememberSent(s, buffer, cipher, m, content);
      final b = s.buffer(buffer);
      final line = _magnupLine(s, m);
      if (b.byMsgid(line.msgid!) == null) _addLine(s, b, line);
      changed();
      return null;
    }
    uploading++;
    changed();
    final r = await _mupload(accountId, path, 'file');
    uploading--;
    changed();
    if (!r.ok) return r.message;
    final id = (r.r['attachment'] as Map<String, dynamic>)['id'] as String;
    final target = buffer.startsWith('#') ? buffer : '@$buffer';
    return sendSpecial(accountId, target, {'attachments': [id], 'voice': {'duration': durationMs, 'waveform': waveform}});
  }

  /// Sends a plain text line to a window (encrypted in a private chat when it can be).
  Future<String?> sendText(String accountId, String buffer, String text) async {
    final s = sessions[accountId];
    if (s == null) return null;
    await _magnupSay(s, buffer, text);
    return null;
  }

  /// Sends a message with extra fields (poll, voice, forward, forum title) to a window.
  Future<String?> sendSpecial(String accountId, String target, Map<String, dynamic> p) async {
    final s = sessions[accountId];
    if (s == null) return null;
    // Polls, forwards and the like are plain: never into an encrypted channel.
    if (target.startsWith('#') && p['e2ee'] == null) {
      await _pinCheck(s, target);
      if (_encChannel(s, target) != null) return (s.find(target)?.e2eeDowngraded ?? false) ? l10n.e2eeChServerDowngrade : l10n.e2eeChCantSend;
    }
    final r = await mreq(accountId, 'msg.send', {'target': target, 'text': '', ...p});
    if (!r.ok) return r.message;
    final m = r.r['message'] as Map<String, dynamic>;
    final b = s.buffer(_bufferOf(m['target'] as String? ?? target));
    final line = _magnupLine(s, m);
    if (line.thread == null && b.byMsgid(line.msgid!) == null) _addLine(s, b, line);
    changed();
    return null;
  }

  Future<void> loadScheduled(String accountId) async {
    final s = sessions[accountId];
    if (s == null) return;
    final r = await mreq(accountId, 'msg.scheduled', {});
    if (r.ok) {
      s.scheduled = (r.r['scheduled'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
      changed();
    }
  }

  Future<void> acceptRules(String accountId) async {
    final s = sessions[accountId];
    if (s == null) return;
    final r = await mreq(accountId, 'server.rules.accept', {});
    if (r.ok) {
      s.safety = r.r;
      changed();
    }
  }

  /// Opens (or joins) a Magnup channel of any kind (karar 0039). Voice rooms are entered.
  Future<String?> createChannel(String accountId, String name,
      {String kind = 'text', bool private = false, int? category, bool addEveryone = false, String write = 'everyone', List<int> writeRoles = const [], int? pttTtl}) async {
    final s = sessions[accountId];
    if (s == null) return null;
    final r = await mreq(accountId, 'channel.join', {
      'name': name,
      'kind': kind,
      if (kind == 'ptt' && pttTtl != null) 'ptt_ttl': pttTtl,
      if (private) 'private': true,
      if (category != null) 'category': category,
      if (addEveryone) 'add_everyone': true,
      if (write != 'everyone') 'write': write,
      if (write == 'roles') 'write_roles': writeRoles,
    });
    if (!r.ok) return r.message;
    _magnupUsers(s, r.r['users']);
    final b = _magnupChannelState(s, r.r['state'] as Map<String, dynamic>, select: true);
    _magnupPresenceList(s, r.r['presence']);
    select(accountId, b.name);
    if (b.voiceRoom) voice.join(accountId, b.name);
    return null;
  }

  /// Sends a new order: `names` are the channels of one category (null: none), top first.
  Future<String?> arrangeChannels(String accountId, int? category, List<String> names) async {
    final s = sessions[accountId];
    if (s == null) return null;
    // Keep categories apart in the global order: category n uses positions n*1000+.
    final catIndex = category == null ? 0 : s.categories.indexWhere((c) => c.id == category) + 1;
    final items = [
      for (var i = 0; i < names.length; i++) {'name': names[i], 'category': category, 'position': catIndex * 1000 + i},
    ];
    for (var i = 0; i < names.length; i++) {
      final b = s.find(names[i]);
      if (b != null) {
        b.category = category;
        b.position = catIndex * 1000 + i;
      }
    }
    changed();
    final r = await mreq(accountId, 'channel.reorder', {'channels': items});
    return r.ok ? null : r.message;
  }

  // ------------------------------------------------------------------ voice (see voice.dart)

  void _voiceState(AccountSession s, Map<String, dynamic> d) {
    final room = (d['room'] as String? ?? '').toLowerCase();
    final parts = (d['participants'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    if (parts.isEmpty) {
      s.voice.remove(room);
    } else {
      s.voice[room] = parts;
    }
    voiceStateChanged(s.info.id, d['room'] as String? ?? '', parts);
  }

  /// Since 4.0 "speaking" comes on its own, only to the people in the room (karar 0053
  /// §B.1): `{room, user, on}`.
  void _voiceSpeaking(AccountSession s, Map<String, dynamic> d) {
    final parts = s.voice[(d['room'] as String? ?? '').toLowerCase()];
    final user = (d['user'] as String? ?? '').toLowerCase();
    if (parts == null || user.isEmpty) return;
    for (final p in parts) {
      if ((p['user'] as String?)?.toLowerCase() == user) p['speaking'] = d['on'] == true;
    }
  }

  /// 4.2: a participant's connection quality changed ("good" | "medium" | "poor").
  void _voiceQuality(AccountSession s, Map<String, dynamic> d) {
    final parts = s.voice[(d['room'] as String? ?? '').toLowerCase()];
    final user = (d['user'] as String? ?? '').toLowerCase();
    if (parts == null || user.isEmpty) return;
    for (final p in parts) {
      if ((p['user'] as String?)?.toLowerCase() == user) p['quality'] = d['quality'];
    }
  }

  void _voiceOffer(AccountSession s, Map<String, dynamic> d) {
    voiceOfferReceived(s.info.id, d);
  }
}
