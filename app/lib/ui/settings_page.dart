// Settings, two panes (karar 0029): sections on the left, content on the right.

import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:url_launcher/url_launcher.dart';

import '../core/links.dart';
import '../core/app_state.dart';
import '../core/community_prefs.dart';
import '../core/plat/plat.dart' as plat;
import 'brand.dart';
import 'profile_page.dart';
import 'scope.dart';
import 'whats_new.dart';
import 'e2ee_ui.dart';
import 'theme.dart';
import 'theme_page.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class SettingsPage extends StatefulWidget {
  const SettingsPage({super.key, this.initial = 0});
  final int initial;

  @override
  State<SettingsPage> createState() => _SettingsPageState();
}

class _Section {
  const _Section(this.icon, this.title, this.subtitle);
  final IconData icon;
  final String title, subtitle;
}

List<_Section> get _sections => [
  _Section(Icons.person_outline, l10n.setProfile, l10n.setProfileSub),
  _Section(Icons.palette_outlined, l10n.tpTitle, l10n.setLookSub),
  _Section(Icons.translate_rounded, l10n.langTitle, l10n.langSub),
  _Section(Icons.notifications_none, l10n.obStepNotifications, l10n.setNotifSub),
  _Section(Icons.chat_bubble_outline, l10n.tabChat, l10n.setChatSub),
  _Section(Icons.headset_mic_outlined, l10n.setVoice, l10n.setVoiceSub),
  _Section(Icons.shield_outlined, l10n.setPrivacy, l10n.setPrivacySub),
  _Section(Icons.info_outline, l10n.setAbout, l10n.setAboutSub),
];

class _SettingsPageState extends State<SettingsPage> {
  late int _index = widget.initial;

  /// The selected chip on a phone, kept in view.
  final _chip = GlobalKey();

  void _showChip() => WidgetsBinding.instance.addPostFrameCallback((_) {
        final c = _chip.currentContext;
        if (c != null && c.mounted) Scrollable.ensureVisible(c, alignment: 0.5, duration: const Duration(milliseconds: 200));
      });

  @override
  void initState() {
    super.initState();
    _showChip();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final narrow = MediaQuery.sizeOf(context).width < 900;
    // Phones keep their narrow width for the settings, not for the margins.
    final side = MediaQuery.sizeOf(context).width < 600 ? 12.0 : 36.0;
    final content = ListView(
      padding: EdgeInsets.fromLTRB(side, side < 36 ? 16 : 28, side, 40),
      children: [
        Text(_sections[_index].title, style: const TextStyle(fontSize: 26, fontWeight: FontWeight.w800, letterSpacing: -0.4)),
        const SizedBox(height: 4),
        Text(_sections[_index].subtitle, style: TextStyle(color: MagnupColors.muted, fontSize: 14)),
        const SizedBox(height: 24),
        switch (_index) {
          0 => const ProfileSection(),
          1 => const AppearanceSection(),
          2 => _LanguageSection(app: app),
          3 => _NotificationsSection(app: app),
          4 => _ChatSection(app: app),
          5 => _VoiceSection(app: app),
          6 => _PrivacySection(app: app),
          _ => _AboutSection(app: app),
        },
      ],
    );
    return Scaffold(
      appBar: AppBar(
        title: Text(l10n.settingsTitle),
        bottom: PreferredSize(preferredSize: const Size.fromHeight(1), child: Divider(height: 1, color: MagnupColors.border)),
      ),
      body: narrow
          ? Column(children: [
              SizedBox(
                height: 56,
                // Mouse and trackpad can drag the chips too, not only a finger.
                child: ScrollConfiguration(
                  behavior: ScrollConfiguration.of(context).copyWith(dragDevices: PointerDeviceKind.values.toSet()),
                  child: SingleChildScrollView(scrollDirection: Axis.horizontal, padding: const EdgeInsets.all(8), child: Row(children: [
                  for (var i = 0; i < _sections.length; i++)
                    Padding(
                      padding: const EdgeInsetsDirectional.only(end: 6),
                      child: ChoiceChip(
                        key: _index == i ? _chip : null,
                        label: Text(_sections[i].title),
                        selected: _index == i,
                        onSelected: (_) {
                          setState(() => _index = i);
                          _showChip();
                        },
                      ),
                    ),
                  ])),
                ),
              ),
              Expanded(child: content),
            ])
          : Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Container(
                width: 270,
                decoration: BoxDecoration(color: MagnupColors.panel, border: Border(right: BorderSide(color: MagnupColors.border))),
                child: ListView(padding: const EdgeInsets.all(12), children: [
                  Padding(
                    padding: const EdgeInsets.fromLTRB(8, 6, 8, 16),
                    child: Row(children: [
                      NickAvatar(nick: app.profileNick.isEmpty ? (app.current?.nick ?? '?') : app.profileNick, size: 40),
                      const SizedBox(width: 12),
                      Expanded(
                        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                          Text(
                            app.profileNick.isEmpty ? (app.current?.nick ?? l10n.profileTitle) : app.profileNick,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15),
                          ),
                          Text(
                            app.profileRealName.isEmpty ? 'Magnup' : app.profileRealName,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(color: MagnupColors.muted, fontSize: 12.5),
                          ),
                        ]),
                      ),
                    ]),
                  ),
                  for (var i = 0; i < _sections.length; i++)
                    _NavItem(
                      section: _sections[i],
                      selected: _index == i,
                      onTap: () => setState(() => _index = i),
                    ),
                ]),
              ),
              Expanded(
                child: Align(
                  alignment: AlignmentDirectional.topStart,
                  child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 1060), child: content),
                ),
              ),
            ]),
    );
  }
}

class _NavItem extends StatelessWidget {
  const _NavItem({required this.section, required this.selected, required this.onTap});
  final _Section section;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Material(
        color: selected ? MagnupColors.accent.withValues(alpha: 0.14) : Colors.transparent,
        borderRadius: BorderRadius.circular(10),
        child: InkWell(
          borderRadius: BorderRadius.circular(10),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 11),
            child: Row(children: [
              Icon(section.icon, size: 20, color: selected ? MagnupColors.accent : MagnupColors.muted),
              const SizedBox(width: 12),
              Expanded(child: Text(section.title, style: TextStyle(fontWeight: selected ? FontWeight.w700 : FontWeight.w500, fontSize: 14.5))),
            ]),
          ),
        ),
      ),
    );
  }
}

/// A titled group of settings rows in a card.
/// Ayarlar → Ses → Ses işleme (karar 0048): the browser's / WebRTC's noise suppression,
/// echo cancellation and automatic gain, and what screen sharing sends as sound here.
class _AudioProcessing extends StatefulWidget {
  const _AudioProcessing({required this.app});
  final AppState app;

  @override
  State<_AudioProcessing> createState() => _AudioProcessingState();
}

class _AudioProcessingState extends State<_AudioProcessing> {
  final p = CommunityPrefs.instance;

  @override
  void initState() {
    super.initState();
    p.load().then((_) {
      if (mounted) setState(() {});
    });
  }

  Future<void> _set(void Function() f) async {
    setState(f);
    p.save();
    final err = await widget.app.voice.applyAudioProcessing();
    if (err != null && mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
  }

  @override
  Widget build(BuildContext context) {
    final share = plat.isWeb
        ? l10n.setShareAudioWeb
        : plat.isAndroid
            ? (widget.app.voice.phoneAudioPossible
                ? l10n.setShareAudioAndroid
                : l10n.setShareAudioOld)
            : plat.isWindows
                ? l10n.setShareAudioWindows
                : l10n.setShareAudioLinux;
    return _Group(title: l10n.setAudioProc, children: [
      SwitchListTile(
        secondary: const Icon(Icons.noise_aware_outlined),
        title: Text(l10n.setNoise),
        subtitle: Text(l10n.setNoiseSub),
        value: p.noiseSuppression,
        onChanged: (v) => _set(() => p.noiseSuppression = v),
      ),
      SwitchListTile(
        secondary: const Icon(Icons.surround_sound_outlined),
        title: Text(l10n.setEcho),
        subtitle: Text(l10n.setEchoSub),
        value: p.echoCancellation,
        onChanged: (v) => _set(() => p.echoCancellation = v),
      ),
      SwitchListTile(
        secondary: const Icon(Icons.graphic_eq),
        title: Text(l10n.setAgc),
        subtitle: Text(l10n.setAgcSub),
        value: p.autoGain,
        onChanged: (v) => _set(() => p.autoGain = v),
      ),
      ListTile(
        leading: const Icon(Icons.screen_share_outlined),
        title: Text(l10n.setShareAudio),
        subtitle: Text(share),
      ),
    ]);
  }
}

class _Group extends StatelessWidget {
  const _Group({this.title, required this.children});
  final String? title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final rows = <Widget>[];
    for (var i = 0; i < children.length; i++) {
      if (i > 0) rows.add(Divider(height: 1, color: MagnupColors.border));
      rows.add(children[i]);
    }
    return Padding(
      padding: const EdgeInsets.only(bottom: 24),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        if (title != null)
          Padding(
            padding: const EdgeInsetsDirectional.only(start: 4, bottom: 8),
            child: Text(upperCase(title!),
                style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted)),
          ),
        Card(clipBehavior: Clip.antiAlias, child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: rows)),
      ]),
    );
  }
}

/// Android (karar 0040): how wake-ups reach the phone, and the background connection.
class _PhoneGroup extends StatefulWidget {
  const _PhoneGroup({required this.app});
  final AppState app;

  @override
  State<_PhoneGroup> createState() => _PhoneGroupState();
}

class _PhoneGroupState extends State<_PhoneGroup> with WidgetsBindingObserver {
  AppState get app => widget.app;

  /// Can an incoming call ring on this phone (4.2)? Asked again when the person comes
  /// back from the system settings.
  String _notif = 'ok';

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _check();
    unawaited(app.refreshCallPush());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) _check();
  }

  Future<void> _check() async {
    final st = await app.mobile.notificationState();
    if (mounted && st != _notif) setState(() => _notif = st);
  }

  /// The servers that cannot ring this phone while the app is closed, and why.
  List<Widget> _pushWarnings() {
    final out = <Widget>[];
    for (final e in app.callPushState.entries) {
      final why = switch (e.value) {
        'no_fcm' => l10n.setCallPushNoFcm,
        'no_gateway' => l10n.setCallPushNoGateway,
        'unreachable' => l10n.setCallPushUnreachable,
        _ => null,
      };
      if (why == null) continue;
      final s = app.sessions[e.key];
      if (s == null) continue;
      out.add(ListTile(
        leading: Icon(Icons.phone_disabled_outlined, color: MagnupColors.danger),
        title: Text(l10n.setCallPushOff(s.title)),
        subtitle: Text(why),
      ));
    }
    return out;
  }

  Future<void> _chooseDistributor(BuildContext context) async {
    final list = await app.mobile.distributors();
    if (!context.mounted) return;
    if (list.isEmpty) {
      await showDialog<void>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Text(l10n.setNoDistributor),
          scrollable: true,
          content: Text(
              l10n.setNoDistributorBody),
          actions: [FilledButton(onPressed: () => Navigator.of(ctx).pop(), child: Text(l10n.commonOk))],
        ),
      );
      return;
    }
    final pick = await showDialog<String>(
      context: context,
      builder: (ctx) => SimpleDialog(
        title: Text(l10n.setPushWhich),
        children: [
          for (final d in list)
            SimpleDialogOption(onPressed: () => Navigator.of(ctx).pop(d), child: Text(d)),
        ],
      ),
    );
    if (pick != null) await app.setPushMode('unifiedpush', distributor: pick);
  }

  @override
  Widget build(BuildContext context) {
    final hasIrc = app.sessions.values.any((s) => !s.isMagnup);
    return _Group(title: l10n.setPhone, children: [
      if (_notif != 'ok')
        ListTile(
          leading: Icon(Icons.notifications_off_outlined, color: MagnupColors.danger),
          title: Text(l10n.setCallsCannotRing),
          subtitle: Text(_notif == 'channel' ? l10n.setCallsChannelOff : l10n.setCallsNotifOff),
          trailing: const Icon(Icons.chevron_right),
          onTap: app.mobile.openNotificationSettings,
        ),
      ..._pushWarnings(),
      // 4.2.2: no wake-up address at all (no Firebase in this build or no Google services,
      // and no UnifiedPush app): servers cannot even be asked, so the server-side warnings
      // above never appeared, and calls silently did not come with the phone locked.
      if (app.pushMode != 'off' && app.mobile.status.isNotEmpty && app.mobile.address == null)
        ListTile(
          leading: Icon(Icons.phone_disabled_outlined, color: app.alwaysConnected ? MagnupColors.warning : MagnupColors.danger),
          title: Text(l10n.setNoWakeTitle),
          subtitle: Text(l10n.setNoWakeSub),
        ),
      // "Always connected" on a phone that may put it to sleep.
      if (app.alwaysConnected)
        FutureBuilder<bool>(
          future: app.mobile.batteryIgnored(),
          builder: (context, snap) => snap.data == false
              ? ListTile(
                  leading: Icon(Icons.battery_alert_outlined, color: MagnupColors.warning),
                  title: Text(l10n.setBatteryTitle),
                  subtitle: Text(l10n.setBatterySub),
                  trailing: const Icon(Icons.chevron_right),
                  onTap: app.mobile.askBattery,
                )
              : const SizedBox.shrink(),
        ),
      ListTile(
        leading: const Icon(Icons.notifications_active_outlined),
        title: Text(l10n.setPushClosed),
        subtitle: Text(app.mobile.status.isEmpty ? l10n.setPreparing : app.mobile.status),
      ),
      RadioGroup<String>(
        groupValue: app.pushMode,
        onChanged: (v) {
          if (v == 'unifiedpush') {
            _chooseDistributor(context);
          } else if (v != null) {
            app.setPushMode(v);
          }
        },
        child: Column(children: [
          RadioListTile(value: 'auto', title: Text(l10n.setPushAuto), subtitle: Text(l10n.setPushAutoSub)),
          RadioListTile(value: 'unifiedpush', title: const Text('UnifiedPush'), subtitle: Text(l10n.setPushUpSub)),
          RadioListTile(value: 'off', title: Text(l10n.dsOff), subtitle: Text(l10n.setPushOffSub)),
        ]),
      ),
      ListTile(
        dense: true,
        leading: const Icon(Icons.lock_outline, size: 20),
        subtitle: Text(l10n.setPushPrivacy),
      ),
      // Android 14+: incoming calls fill the (lock) screen only with this permission.
      if (app.mobile.androidSdk >= 34)
        FutureBuilder<bool>(
          future: app.mobile.fullScreenAllowed(),
          builder: (context, snap) => snap.data == false
              ? ListTile(
                  leading: const Icon(Icons.phone_callback_outlined),
                  title: Text(l10n.setFullScreenCalls),
                  subtitle: Text(l10n.setFullScreenCallsSub),
                  trailing: const Icon(Icons.chevron_right),
                  onTap: app.mobile.askFullScreen,
                )
              : const SizedBox.shrink(),
        ),
      SwitchListTile(
        secondary: const Icon(Icons.sync_outlined),
        title: Text(l10n.setAlways),
        subtitle: Text(hasIrc
            ? l10n.setAlwaysIrc
            : l10n.setAlwaysMagnup),
        value: app.alwaysConnected,
        onChanged: (v) async {
          app.setAlwaysConnected(v);
          if (v && !await app.mobile.batteryIgnored()) await app.mobile.askBattery();
        },
      ),
      SwitchListTile(
        secondary: const Icon(Icons.phone_in_talk_outlined),
        title: Text(l10n.setTelecom),
        subtitle: Text(l10n.setTelecomSub),
        value: app.useTelecom,
        onChanged: app.setUseTelecom,
      ),
    ]);
  }
}

/// Windows (karar 0058): the tray, starting at sign-in, notifications with the app closed.
class _WindowsGroup extends StatelessWidget {
  const _WindowsGroup({required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    final st = app.autostartState;
    final autostartOn = st == 'enabled' || st == 'enabledByPolicy';
    final autostartChangeable = st == 'enabled' || st == 'disabled';
    final autostartSub = switch (st) {
      'disabledByUser' => l10n.setAutostartUser,
      'disabledByPolicy' || 'enabledByPolicy' => l10n.setAutostartPolicy,
      'unpackaged' || 'error' => l10n.winStoreOnly,
      _ => l10n.setAutostartSub,
    };
    return _Group(title: 'Windows', children: [
      SwitchListTile(
        secondary: const Icon(Icons.notifications_active_outlined),
        title: Text(l10n.setPushClosed),
        subtitle: Text(app.wnsStatus.isEmpty ? l10n.setPreparing : app.wnsStatus),
        value: app.pushMode != 'off',
        onChanged: (v) => app.setPushMode(v ? 'auto' : 'off'),
      ),
      ListTile(
        dense: true,
        leading: const Icon(Icons.lock_outline, size: 20),
        subtitle: Text(l10n.setWinPushPrivacy),
      ),
      SwitchListTile(
        secondary: const Icon(Icons.close_fullscreen_outlined),
        title: Text(l10n.setCloseToTray),
        subtitle: Text(l10n.setCloseToTraySub),
        value: app.closeToTray,
        onChanged: app.setCloseToTray,
      ),
      SwitchListTile(
        secondary: const Icon(Icons.power_settings_new_outlined),
        title: Text(l10n.setAutostart),
        subtitle: Text(autostartSub),
        value: autostartOn,
        onChanged: autostartChangeable ? app.setAutostart : null,
      ),
    ]);
  }
}

/// The browser (4.2.3, docs/BILDIRIMLER-4-2-3.md): its notification permission, what to
/// do when it is blocked, and Web Push for when no tab is open.
class _WebGroup extends StatelessWidget {
  const _WebGroup({required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    final perm = app.webNotifPermission;
    final sub = switch (perm) {
      'granted' => l10n.setWebNotifOn,
      'denied' => l10n.setWebNotifDenied,
      'unsupported' => l10n.setWebNotifUnsupported,
      _ => l10n.setWebNotifDefault,
    };
    return _Group(title: l10n.setWebNotifTitle, children: [
      ListTile(
        key: const Key('webNotifState'),
        leading: Icon(perm == 'granted' ? Icons.notifications_active_outlined : Icons.notifications_off_outlined),
        title: Text(l10n.setWebNotifTitle),
        subtitle: Text(sub),
        trailing: perm == 'default'
            ? FilledButton.tonal(
                onPressed: () async {
                  final messenger = ScaffoldMessenger.maybeOf(context);
                  final p = await app.enableWebNotifications();
                  if (p == 'denied') messenger?.showSnackBar(SnackBar(content: Text(l10n.setWebNotifDenied)));
                },
                child: Text(l10n.webNotifTurnOn),
              )
            : null,
      ),
      if (app.webPushSupported)
        SwitchListTile(
          secondary: const Icon(Icons.cloud_outlined),
          title: Text(l10n.setWebPush),
          subtitle: Text(l10n.setWebPushSub),
          value: app.pushMode != 'off' && perm == 'granted',
          onChanged: perm == 'granted' ? (v) => app.setPushMode(v ? 'auto' : 'off') : null,
        ),
    ]);
  }
}

class _NotificationsSection extends StatelessWidget {
  const _NotificationsSection({required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    return Column(children: [
      _Group(children: [
        SwitchListTile(
          secondary: const Icon(Icons.do_not_disturb_on_outlined),
          title: Text(l10n.statusDnd),
          subtitle: Text(l10n.setDndSub),
          value: app.dnd,
          onChanged: app.setDnd,
        ),
      ]),
      if (app.isPhone) _PhoneGroup(app: app),
      if (plat.isWindows) _WindowsGroup(app: app),
      if (plat.isWeb) _WebGroup(app: app),
      _Group(title: l10n.setHow, children: [
        SwitchListTile(
          secondary: const Icon(Icons.notifications_outlined),
          title: Text(app.isPhone ? l10n.setInAppNotif : l10n.setDesktopNotif),
          subtitle: Text(l10n.setDesktopNotifSub),
          value: app.notificationsEnabled,
          onChanged: app.setNotifications,
        ),
        SwitchListTile(
          secondary: const Icon(Icons.volume_up_outlined),
          title: Text(l10n.obSound),
          subtitle: Text(l10n.setSoundSub),
          value: app.soundEnabled,
          onChanged: app.setSound,
        ),
      ]),
      _Group(title: l10n.setGameAlerts, children: [
        SwitchListTile(
          secondary: const Icon(Icons.sports_esports_outlined),
          title: Text(l10n.setGameAlerts),
          subtitle: Text(l10n.setGameAlertsSub),
          value: app.gameAlerts,
          onChanged: (v) => app.setGameAlerts(on: v),
        ),
        SwitchListTile(
          secondary: const Icon(Icons.music_note_outlined),
          title: Text(l10n.setGameAlertSound),
          subtitle: Text(l10n.setGameAlertSoundSub),
          value: app.gameAlertSound,
          onChanged: app.gameAlerts ? (v) => app.setGameAlerts(sound: v) : null,
        ),
      ]),
      _Group(title: l10n.setWhen, children: [
        ListTile(
          leading: const Icon(Icons.highlight_outlined),
          title: Text(l10n.setHighlight),
          subtitle: Text(app.highlightWords.isEmpty
              ? l10n.setHighlightNone
              : app.highlightWords.join(', ')),
          trailing: const Icon(Icons.edit_outlined, size: 20),
          onTap: () async {
            final c = TextEditingController(text: app.highlightWords.join(', '));
            final v = await showDialog<String>(
              context: context,
              builder: (ctx) => AlertDialog(
                title: Text(l10n.setHighlight),
                scrollable: true,
                content: SizedBox(
                  width: 420,
                  child: TextField(
                    controller: c,
                    autofocus: true,
                    decoration: InputDecoration(hintText: l10n.setHighlightHint),
                  ),
                ),
                actions: [
                  TextButton(onPressed: () => Navigator.of(ctx).pop(), child: Text(l10n.commonCancel)),
                  FilledButton(onPressed: () => Navigator.of(ctx).pop(c.text), child: Text(l10n.commonSave)),
                ],
              ),
            );
            if (v != null) app.setHighlightWords(v);
          },
        ),
        ListTile(
          leading: const Icon(Icons.tune),
          title: Text(l10n.setPerWindow),
          subtitle: Text(
              l10n.setPerWindowSub),
        ),
      ]),
    ]);
  }
}

class _VoiceSection extends StatefulWidget {
  const _VoiceSection({required this.app});
  final AppState app;

  @override
  State<_VoiceSection> createState() => _VoiceSectionState();
}

class _VoiceSectionState extends State<_VoiceSection> {
  bool _capturing = false;

  String _keyName(String k) {
    if (k == 'mouse4') return l10n.setMouseBack;
    if (k == 'mouse5') return l10n.setMouseForward;
    final id = int.tryParse(k);
    final key = id == null ? null : LogicalKeyboardKey.findKeyByKeyId(id);
    if (key == null) return '?';
    if (key == LogicalKeyboardKey.space) return l10n.setSpace;
    return key.keyLabel.isEmpty ? (key.debugName ?? '?') : key.keyLabel;
  }

  Future<void> _capture() async {
    setState(() => _capturing = true);
    final picked = await showDialog<String>(
      context: context,
      builder: (ctx) => Listener(
        onPointerDown: (e) {
          if (e.buttons & kBackMouseButton != 0) Navigator.pop(ctx, 'mouse4');
          if (e.buttons & kForwardMouseButton != 0) Navigator.pop(ctx, 'mouse5');
        },
        child: KeyboardListener(
          focusNode: FocusNode()..requestFocus(),
          autofocus: true,
          onKeyEvent: (e) {
            if (e is KeyDownEvent && e.logicalKey != LogicalKeyboardKey.escape) Navigator.pop(ctx, '${e.logicalKey.keyId}');
          },
          child: AlertDialog(
            title: Text(l10n.setPttKey),
            scrollable: true,
            content: Text(l10n.setPttKeyHelp),
            actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel))],
          ),
        ),
      ),
    );
    if (!mounted) return;
    setState(() => _capturing = false);
    if (picked != null) widget.app.setVoiceSettings(key: picked);
  }

  @override
  Widget build(BuildContext context) {
    final app = widget.app;
    final v = app.voice;
    final ptt = app.voiceMode == 'ptt';
    final global = switch (v.globalBackend) {
      'x11' => l10n.setPttX11,
      'portal' => l10n.setPttPortal,
      _ => v.active && ptt
          ? l10n.setPttFocusOnly
          : l10n.setPttUnknown,
    };
    return Column(children: [
      _Group(title: l10n.setMicWhen, children: [
        RadioListTile<String>(
          value: 'activity',
          groupValue: app.voiceMode,
          onChanged: (x) => app.setVoiceSettings(mode: x),
          title: Text(l10n.setVoiceActivity),
          subtitle: Text(l10n.setVoiceActivitySub),
        ),
        RadioListTile<String>(
          value: 'ptt',
          groupValue: app.voiceMode,
          onChanged: (x) => app.setVoiceSettings(mode: x),
          title: Text(l10n.pttLabel),
          subtitle: Text(l10n.setPttSub),
        ),
      ]),
      _AudioProcessing(app: app),
      if (ptt)
        _Group(title: l10n.pttLabel, children: [
          ListTile(
            leading: const Icon(Icons.keyboard_outlined),
            title: Text(l10n.setKey),
            subtitle: Text(global),
            trailing: OutlinedButton(onPressed: _capturing ? null : _capture, child: Text(_capturing ? l10n.setPressKey : _keyName(app.pttKey))),
          ),
          ListTile(
            leading: const Icon(Icons.timer_outlined),
            title: Text(l10n.setRelease),
            subtitle: Text(l10n.setReleaseSub(app.pttReleaseMs)),
            trailing: SizedBox(
              width: 220,
              child: Slider(
                value: app.pttReleaseMs.toDouble(),
                min: 0,
                max: 1000,
                divisions: 20,
                label: '${app.pttReleaseMs} ms',
                onChanged: (x) => app.setVoiceSettings(releaseMs: x.round()),
              ),
            ),
          ),
          SwitchListTile(
            secondary: const Icon(Icons.notifications_active_outlined),
            title: Text(l10n.setPttSounds),
            value: app.pttSounds,
            onChanged: (x) => app.setVoiceSettings(sounds: x),
          ),
        ]),
      _Group(title: l10n.inboxPeople, children: [
        ListTile(
          leading: const Icon(Icons.tune),
          title: Text(l10n.setPerUserVol),
          subtitle: Text(app.userVolumes.isEmpty && app.localMutes.isEmpty
              ? l10n.setPerUserVolNone
              : l10n.setPerUserVolSome(app.userVolumes.length, app.localMutes.length)),
          trailing: app.userVolumes.isEmpty && app.localMutes.isEmpty
              ? null
              : TextButton(
                  onPressed: () {
                    app.userVolumes.clear();
                    app.localMutes.clear();
                    app.setVoiceSettings();
                    app.voice.applyVolumes();
                  },
                  child: Text(l10n.setReset),
                ),
        ),
      ]),
    ]);
  }
}

class _ChatSection extends StatelessWidget {
  const _ChatSection({required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    return Column(children: [
      _Group(title: l10n.inboxTabMessages, children: [
        SwitchListTile(
          secondary: const Icon(Icons.format_bold),
          title: Text(l10n.setMarkdown),
          subtitle: Text(l10n.setMarkdownSub),
          value: app.markdownEnabled,
          onChanged: app.setMarkdown,
        ),
        SwitchListTile(
          secondary: const Icon(Icons.image_outlined),
          title: Text(l10n.setPreviewsAuto),
          subtitle: Text(l10n.setPreviewsAutoSub),
          value: app.previewsAuto,
          onChanged: app.setPreviews,
        ),
      ]),
      _Group(title: l10n.setFun, children: [
        SwitchListTile(
          secondary: const Icon(Icons.vibration),
          title: Text(l10n.setNudges),
          subtitle: Text(l10n.setNudgesSub),
          value: app.nudgesEnabled,
          onChanged: app.setNudges,
        ),
      ]),
      _Group(title: l10n.setShortcuts, children: [
        for (final (k, d) in [
          ('Ctrl+K', l10n.setScCtrlK),
          ('Tab', l10n.setScTab),
          ('↑ / ↓', l10n.setScHistory),
          ('/np', l10n.obTipNp),
          ('/theme classic', l10n.setScTheme),
        ])
          // The key and what it does side by side, one under the other when narrow.
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
            child: Wrap(spacing: 14, runSpacing: 6, crossAxisAlignment: WrapCrossAlignment.center, children: [
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                decoration: BoxDecoration(
                  color: MagnupColors.panel2,
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: MagnupColors.border),
                ),
                child: Text(k, style: const TextStyle(fontFamily: 'JetBrainsMono', fontWeight: FontWeight.w700, fontSize: 12.5)),
              ),
              Text(d, style: const TextStyle(fontSize: 15)),
            ]),
          ),
      ]),
    ]);
  }
}

/// Settings → Language (docs/COK-DIL.md §6): each language in its own name; applies
/// at once and tells the Magnup servers.
class _LanguageSection extends StatelessWidget {
  const _LanguageSection({required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    final device = L10n.resolveList(WidgetsBinding.instance.platformDispatcher.locales);
    return _Group(title: l10n.langTitle, children: [
      RadioGroup<String?>(
        groupValue: app.localeTag,
        onChanged: app.setLocale,
        child: Column(children: [
          RadioListTile<String?>(
            value: null,
            title: Text(l10n.langDevice),
            subtitle: Text(L10n.nameOf(device)),
          ),
          for (final l in L10n.supported)
            RadioListTile<String?>(
              value: l.languageCode,
              title: Text(L10n.nameOf(l)),
            ),
        ]),
      ),
      ListTile(
        dense: true,
        leading: const Icon(Icons.info_outline, size: 20),
        title: Text(l10n.langNote),
      ),
    ]);
  }
}

class _PrivacySection extends StatelessWidget {
  const _PrivacySection({required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    return Column(children: [
      _Group(title: l10n.setE2ee, children: [
        const Padding(padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8), child: const E2eeSettings()),
      ]),
      _Group(title: l10n.setHistory, children: [
        SwitchListTile(
          secondary: const Icon(Icons.history),
          title: Text(l10n.setSaveHistory),
          subtitle: Text(app.historyEncrypted
              ? l10n.setSaveHistoryEnc
              : l10n.setSaveHistoryPlain),
          value: app.historyEnabled,
          onChanged: app.setHistory,
        ),
      ]),
      _Group(title: l10n.setDanger, children: [
        Padding(
          padding: const EdgeInsets.all(16),
          child: Row(children: [
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(l10n.setWipe, style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w700)),
                const SizedBox(height: 4),
                Text(
                  l10n.setWipeSub,
                  style: TextStyle(color: MagnupColors.muted, height: 1.4),
                ),
              ]),
            ),
            const SizedBox(width: 16),
            OutlinedButton.icon(
              style: OutlinedButton.styleFrom(
                foregroundColor: MagnupColors.danger,
                side: BorderSide(color: MagnupColors.danger.withValues(alpha: 0.6)),
              ),
              icon: const Icon(Icons.delete_forever, size: 18),
              label: Text(l10n.commonDelete),
              onPressed: () async {
                final ok = await showDialog<bool>(
                  context: context,
                  builder: (ctx) => AlertDialog(
                    title: Text(l10n.setSure),
                    scrollable: true,
                    content: Text(l10n.setIrreversible),
                    actions: [
                      TextButton(onPressed: () => Navigator.of(ctx).pop(false), child: Text(l10n.commonCancel)),
                      FilledButton(
                        style: FilledButton.styleFrom(backgroundColor: MagnupColors.danger, foregroundColor: Colors.white),
                        onPressed: () => Navigator.of(ctx).pop(true),
                        child: Text(l10n.setWipeAll),
                      ),
                    ],
                  ),
                );
                if (ok == true) {
                  await app.wipeAll();
                  if (context.mounted) Navigator.of(context).pop();
                }
              },
            ),
          ]),
        ),
      ]),
    ]);
  }
}

class _AboutSection extends StatelessWidget {
  const _AboutSection({required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    return Column(children: [
      _Group(children: [
        Padding(
          padding: const EdgeInsets.all(20),
          child: Row(children: [
            const MagnupMascot(size: 64),
            const SizedBox(width: 18),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                const MagnupLogo(height: 30),
                const SizedBox(height: 6),
                Text(l10n.setVersion(app.version), style: TextStyle(color: MagnupColors.muted)),
              ]),
            ),
          ]),
        ),
      ]),
      if (app.updatesSupported) _UpdatesGroup(app: app),
      _Group(children: [
        ListTile(
          leading: const Icon(Icons.new_releases_outlined),
          title: Text(l10n.wnSettings),
          trailing: const Icon(Icons.chevron_right),
          onTap: () => showWhatsNew(context, whatsNewItems(releaseOf(app.version)) != null ? releaseOf(app.version) : null),
        ),
        ListTile(
          leading: const Icon(Icons.auto_awesome_outlined),
          title: Text(l10n.setReopenWizard),
          trailing: const Icon(Icons.chevron_right),
          onTap: () {
            Navigator.of(context).popUntil((r) => r.isFirst);
            app.openOnboarding();
          },
        ),
        // AGPL-3.0 (karar 0049): the license and where the source is, also for the server
        // you are on (a modified server must point at its own source).
        ListTile(
          leading: const Icon(Icons.balance_outlined),
          title: Text(l10n.setLicense),
          subtitle: Text(l10n.setLicenseSub),
          trailing: const Icon(Icons.open_in_new, size: 18),
          onTap: () => launchUrl(Uri.parse('https://magnup.com/license'), mode: LaunchMode.externalApplication),
        ),
        for (final (name, url) in app.sourceLinks())
          ListTile(
            leading: const Icon(Icons.code),
            title: Text(name == null ? l10n.setSource : l10n.setSourceOf(name)),
            subtitle: Text(url, maxLines: 1, overflow: TextOverflow.ellipsis),
            trailing: const Icon(Icons.open_in_new, size: 18),
            onTap: () => openWebUrl(url),
          ),
        ListTile(
          leading: const Icon(Icons.description_outlined),
          title: Text(l10n.setOssLicenses),
          subtitle: Text(l10n.setOssLicensesSub),
          trailing: const Icon(Icons.chevron_right),
          onTap: () => showLicensePage(
            context: context,
            applicationName: 'Magnup',
            applicationVersion: app.version,
            applicationIcon: const Padding(padding: EdgeInsets.all(8), child: MagnupMascot(size: 56)),
          ),
        ),
      ]),
    ]);
  }
}


/// Settings → About → Updates (Linux desktop; karar 0048).
class _UpdatesGroup extends StatefulWidget {
  const _UpdatesGroup({required this.app});
  final AppState app;

  @override
  State<_UpdatesGroup> createState() => _UpdatesGroupState();
}

class _UpdatesGroupState extends State<_UpdatesGroup> {
  String _msg = '';

  @override
  Widget build(BuildContext context) {
    final app = widget.app;
    return _Group(title: l10n.setUpdates, children: [
      ListTile(
        leading: const Icon(Icons.system_update_alt_rounded),
        title: Text(app.update != null ? l10n.setUpdateReady(app.update!.version) : l10n.setCheckUpdates),
        subtitle: Text(_msg.isNotEmpty ? _msg : l10n.setCheckUpdatesSub),
        trailing: app.updateChecking
            ? const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2))
            : app.update != null
                ? FilledButton(onPressed: app.installUpdate, child: Text(l10n.updUpdate))
                : OutlinedButton(
                    onPressed: () async {
                      final m = await app.checkForUpdates(manual: true);
                      if (mounted) setState(() => _msg = m);
                    },
                    child: Text(l10n.setCheckNow),
                  ),
      ),
      SwitchListTile(
        secondary: const Icon(Icons.update),
        title: Text(l10n.setAutoCheck),
        subtitle: Text(l10n.setAutoCheckSub),
        value: app.updatesAuto,
        onChanged: app.setUpdatesAuto,
      ),
    ]);
  }
}
