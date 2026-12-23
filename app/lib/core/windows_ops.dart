// The Windows app (karar 0058, docs/WINDOWS.md): tray, closing to the tray, starting at
// sign-in, WNS registration and `magnup://` links from WNS toasts. The native side is
// app/windows/runner/windows_shell.cpp; the Dart side of the channel is windows_shell.dart.

part of 'app_state.dart';

extension WindowsOps on AppState {
  /// Called from [AppState.start] on Windows, after the accounts are loaded.
  Future<void> windowsStart() async {
    if (!plat.isWindows) return;
    // Whether Windows has its WebAuthn API (passkeys, Windows Hello); before the login
    // screen asks.
    await passkeysInit();
    winShell.onLink = windowsLink;
    winShell.onMenu = _windowsMenu;
    final links = await winShell.init();
    unawaited(winShell.closeToTray(closeToTray));
    _callKeysFrom(await loadCreds());
    addListener(_windowsTray);
    _windowsTray();
    unawaited(windowsAutostartRefresh());
    unawaited(windowsPushStart());
    for (final l in links) {
      windowsLink(l);
    }
  }

  /// The total of unread windows' counts (the tray's mark).
  int get windowsUnread {
    var n = 0;
    for (final s in sessions.values) {
      for (final b in s.buffers.values) {
        n += b.unread;
      }
    }
    return n;
  }

  void _windowsTray() {
    final n = windowsUnread;
    final status = dnd ? 'dnd' : (away ? 'away' : 'online');
    unawaited(winShell.tray(
      tooltip: n > 0 ? l10n.winTrayTooltipUnread(n) : 'Magnup',
      unread: n,
      overlay: n > 0 ? l10n.winUnreadCount(n) : '',
      items: [
        TrayItem('open', l10n.winTrayOpen),
        TrayItem('status', l10n.winTrayStatus, children: [
          TrayItem('status.online', l10n.winTrayOnline, checked: status == 'online'),
          TrayItem('status.away', l10n.statusAway, checked: status == 'away'),
          TrayItem('status.dnd', l10n.statusDnd, checked: status == 'dnd'),
        ]),
        const TrayItem.separator(),
        TrayItem('quit', l10n.winTrayQuit),
      ],
    ));
  }

  void _windowsMenu(String id) {
    switch (id) {
      case 'status.online':
        if (dnd) setDnd(false);
        if (away) setAway(false);
      case 'status.away':
        if (dnd) setDnd(false);
        setAway(true);
      case 'status.dnd':
        setDnd(true);
    }
  }

  void setCloseToTray(bool on) {
    closeToTray = on;
    _savePrefs();
    unawaited(winShell.closeToTray(on));
    changed();
  }

  Future<void> windowsAutostartRefresh() async {
    autostartState = await winShell.startupState();
    changed();
  }

  Future<void> setAutostart(bool on) async {
    autostartState = await winShell.setStartup(on);
    changed();
  }

  /// Gets the WNS channel (unless notifications with the app closed are turned off) and
  /// registers it with every connected Magnup server. Windows hands out a new channel
  /// now and then (they expire after 30 days), so this runs at every start.
  Future<void> windowsPushStart() async {
    if (!plat.isWindows) return;
    if (pushMode == 'off') {
      wnsAddress = null;
      wnsStatus = l10n.pushStatusOff;
    } else {
      final uri = await winShell.wnsChannel();
      if (uri != null) {
        wnsAddress = WakeAddress('wns', uri, device: 'Windows');
        wnsStatus = l10n.pushStatusWns;
      } else {
        wnsAddress = null;
        wnsStatus = winShell.wnsError == 'unpackaged' ? l10n.winStoreOnly : l10n.pushStatusWnsFailed(winShell.wnsError);
      }
    }
    wnsAsked = true;
    changed();
    _pushAddressChanged();
  }

  /// A `magnup://` link: a click on a WNS toast or one of its buttons (PROTOCOL §37), or
  /// a second launch of the app.
  void windowsLink(String text) {
    final link = MagnupLink.parse(text);
    if (link == null) {
      unawaited(winShell.show());
      return;
    }
    if (link.kind == 'open') {
      unawaited(winShell.show());
      final saved = {
        for (final s in sessions.values)
          if (s.isMagnup) s.info.id: [s.info.magnup!.server, s.info.magnup!.host],
      };
      final acc = accountForServer(link.server, saved, strict: true);
      if (acc != null) {
        final s = sessions[acc]!;
        if (s.state != ConnState.connected && s.state != ConnState.connecting) unawaited(connect(acc));
        select(acc);
      }
      return;
    }
    final p = link.call;
    if (p == null) {
      unawaited(winShell.show());
      return;
    }
    // Anything on this computer can open a magnup:// link, so a button acts only when
    // the call's mac checks under one of this app's call keys (PROTOCOL §36, §37).
    final verified = accountForCallMac(p, callKeys) != null;
    final action = verified ? link.action : 'open';
    if (action != 'decline') unawaited(winShell.show());
    handleCallPush(p, action == 'open' ? 'ring' : action, launched: true);
  }
}
