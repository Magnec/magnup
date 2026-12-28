// All app state. Polls the Rust core every 50 ms and turns events into windows and lines.

import 'dart:async';
import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/foundation.dart';
import 'package:media_kit/media_kit.dart' as mk;
import 'package:record/record.dart' as rec;

import 'package:cryptography/dart.dart' show DartSha256;

import 'call_push.dart';
import 'guest.dart';
import 'line_text.dart';
import 'links.dart' show isWebUrl, openWebUrl;
import 'models.dart';
import 'bridge_model.dart';
import 'support_model.dart';
import 'markdown.dart';
import 'mobile.dart' if (dart.library.js_interop) 'mobile_web.dart';
import 'native.dart' if (dart.library.js_interop) 'native_web.dart';
import 'notifier.dart' if (dart.library.js_interop) 'notifier_web.dart';
import 'notification_router.dart';
import 'desktop_window.dart';
import 'plat/plat.dart' as plat;
import 'now_playing.dart' if (dart.library.js_interop) 'now_playing_web.dart';
import 'secrets.dart';
import 'server_layout.dart';
import 'updater.dart';
import 'sound.dart';
import 'radio.dart';
import 'e2ee.dart';
import 'nearby.dart';
import 'e2ee_protocol.dart' show encryptFile;
import '../ui/e2ee_media.dart' show makeThumbnail, mimeOf;
import '../ui/game_kit.dart' show GameSounds;
import 'irc_format.dart';
import 'voice.dart';
import 'windows_shell.dart';
import 'passkey.dart' show passkeysInit;
import 'ptt_queue.dart';
import '../ui/voice_recorder.dart' show pcmPeak, voiceSampleRate, waveformBars, wavFile;
import '../ui/theme.dart';
import '../l10n/l10n.dart';

part 'magnup_ops.dart';
part 'magnup_commands.dart';
part 'ptt.dart';
part 'windows_ops.dart';
part 'magnup_v42.dart';
part 'magnup_bridges.dart';
part 'magnup_support.dart';
part 'magnup_guests.dart';

class AppState extends ChangeNotifier {
  NativeCore? _core;
  Timer? _timer;

  final Map<String, AccountSession> sessions = {};

  /// Passwords that could not be saved to the keyring; kept only while the app runs.
  final Map<String, String> _memorySecrets = {};
  String? selectedAccount;
  String selectedBuffer = '';
  String? startupError;
  bool ready = false;
  String version = '';

  final Notifier _notifier = Notifier();

  /// What system notifications go to: the platform's notifier, a fake in tests.
  @visibleForTesting
  NoticeSink? debugNoticeSink;
  NoticeSink get _notices => debugNoticeSink ?? _notifier;
  static const _router = NotificationRouter();

  /// A notification clicked before the accounts were loaded (the app was started by it).
  NotifClick? _pendingClick;
  final SoundPlayer _sound = SoundPlayer();
  final NowPlaying _nowPlaying = NowPlaying();
  String? _prefsFile;

  /// Song playing in a local media player ("Sanatçı - Şarkı"), via MPRIS.
  NowPlayingInfo? nowPlayingInfo;
  String? get nowPlaying => nowPlayingInfo?.text;
  bool previewsAuto = true;
  bool soundEnabled = true;
  bool nudgesEnabled = true;

  // ---- Oyun uyarıları (karar 0046)
  /// Show game alerts (banner, system notification) and play their sound.
  bool gameAlerts = true;
  bool gameAlertSound = true;

  /// Opens a game table on screen (set by the UI; used after `/game`).
  void Function(String accountId, int table)? openTableHook;

  /// A live announcement from a server's admins (karar 0047): (account, text, by), shown
  /// until closed.
  (String, String, String)? announcement;

  void onAnnounce(AccountSession s, Map<String, dynamic> d) {
    final text = (d['text'] as String? ?? '').trim();
    if (text.isEmpty) return;
    announcement = (s.info.id, text, d['by'] as String? ?? '');
    // The private message that carries it as a record would pop a toast as well.
    toasts.removeWhere((n) => n.accountId == s.info.id && n.body.contains(text));
    if (!dnd && soundEnabled) _sound.play('game_start');
    notifyListeners();
  }

  void dismissAnnouncement() {
    announcement = null;
    notifyListeners();
  }

  /// The table on screen (no alert for it), and the alert banner showing now.
  (String, int)? openTable;
  GameAlert? gameAlert;
  Timer? _gameAlertTimer;

  /// Extra words that count as a mention besides our nick.
  List<String> highlightWords = [];

  // ---- Görünüm (karar 0026)
  String themeId = themeNight.id;
  final List<Palette> customThemes = [];

  /// 4.2: follow the system's light/dark mode with [themeLightId] and [themeDarkId].
  bool themeSystem = false;
  String themeLightId = themeDay.id;
  String themeDarkId = themeNight.id;

  /// The system's light/dark mode, kept up to date by the app (main.dart).
  Brightness systemBrightness = PlatformDispatcher.instance.platformBrightness;

  /// 4.2: saved messages of Magnup accounts are kept on their servers too; accounts whose
  /// device list was already sent there once.
  bool savedSync = true;
  final Set<String> savedMigrated = {};

  /// 4.2: the last version whose "What's new" was shown ('' on a fresh install).
  String whatsNewSeen = '';

  /// 'modern' or 'klasik' (mIRC style single-line messages).
  String layout = 'modern';
  bool monoFont = false;

  /// Voice (karar 0039): "activity" or "ptt" (push to talk), the key (a LogicalKeyboardKey id,
  /// or 'mouse4' / 'mouse5'), how long to keep sending after release, beeps; per-person
  /// volume (0–2) and personal mutes, keyed "account|user".
  String voiceMode = 'activity';
  String pttKey = '${0x00000000020}';
  int pttReleaseMs = 200;
  bool pttSounds = true;
  final Map<String, double> userVolumes = {};
  final Set<String> localMutes = {};

  /// 'Manrope', 'Inter' or 'Roboto' (karar 0029).
  String fontName = 'Manrope';

  /// Show sections that are not built yet ("Yakında"). Hidden by default.
  bool showComingSoon = false;

  /// The message search panel on the right (Magnup servers).
  bool searchOpen = false;

  /// Bumped every time the search box should take the keyboard focus.
  int searchFocusTick = 0;

  /// The video stage fills the voice room's window (chat hidden).
  bool voiceFocus = false;

  /// A phone on its side shows a call alone; true once the chat was asked for beside it.
  bool voiceBeside = false;

  /// The one-to-one call ringing or in progress, if any.
  CallInfo? call;
  Timer? _ringTimer;

  /// A button of the incoming call notification waits for the connection:
  /// (call id, 'answer' | 'decline', the app was started for it).
  (int, String, bool)? _pushAction;

  /// [call] when only a phone push announced it and its server has not confirmed it over
  /// the connection yet (`call.ringing`).
  CallInfo? _pushCall;

  /// Calls declined while their account was not connected: (account, call id); the "no"
  /// goes out after `ready` (4.2.1).
  final Set<(String, int)> _declined = {};

  /// A `call.start` is on its way (a second tap does nothing), and the end of the call
  /// hung up last (a new call waits for it).
  bool _callStarting = false;

  /// Calls that went `active` while their own `call.start` reply was still on its way
  /// (4.2.3): the reply and the event come in one batch, the event is read first, and a
  /// callee who answers at once (a headset, an auto-answering device) left the caller on
  /// "calling…" for ever while the other side talked to nobody.
  final Set<(String, int)> _earlyActive = {};
  Future<void> _callEnding = Future<void>.value();

  /// How long a ringing call waits after `ready` for its server to repeat it (4.0 servers
  /// send `call.ringing` / `call.state ringing` right after `ready` for every call that
  /// still rings), and how long any call may ring at most (the server's 45 s and a margin).
  /// Changed by tests.
  @visibleForTesting
  static Duration callConfirmWait = const Duration(seconds: 6);
  @visibleForTesting
  static Duration callRingLimit = const Duration(seconds: 60);

  /// What the account's server said about ringing this phone while the app is closed
  /// (`push.register` / `push.status`, 4.2): "ok", "no_gateway", "no_fcm", "unreachable",
  /// "unknown"; missing when the server is older or the phone is not registered.
  final Map<String, String> callPushState = {};

  /// The Magnup thread open in the side panel.
  ThreadState? openThread;
  int threadFocusTick = 0;

  void toggleSearch([bool? open]) {
    searchOpen = open ?? !searchOpen;
    if (searchOpen) openThread = null;
    if (searchOpen) searchFocusTick++;
    notifyListeners();
  }

  String? get fontFamily => fontName == 'Roboto' ? null : fontName;

  /// The app's text size on top of the system's (4.2: a wider range, for low vision).
  double textScale = 1.0;
  static const minTextScale = 0.85;
  static const maxTextScale = 1.6;

  /// Bumped on every theme change so the whole widget tree repaints.
  int themeSerial = 0;

  /// The language chosen in Settings (`tr`, `en`…); null follows the device
  /// (docs/COK-DIL.md §6).
  String? localeTag;

  bool get classic => layout == 'klasik';
  List<Palette> get allThemes => [...builtInThemes, ...customThemes];

  // ---- İlk kurulum ve profil (karar 0027)
  bool onboarded = false;
  bool showOnboarding = false;

  /// Servers (`host|user`) whose tour this person has seen, and the account
  /// waiting to show it (karar 0041).
  final Set<String> toured = {};

  /// Bumped on every new inbox item (and when another device changed the inbox), so an
  /// open Mesaj Kutusu reloads.
  int inboxTick = 0;
  final Map<String, Timer> _inboxCountTimers = {};

  /// Game results already announced with a sound.
  final Set<String> _announcedGames = {};
  String? tourFor;

  void finishTour(String accountId) {
    final m = sessions[accountId]?.info.magnup;
    if (m != null) toured.add('${m.host}|${(sessions[accountId]!.nick ?? m.username).toLowerCase()}');
    if (tourFor == accountId) tourFor = null;
    _savePrefs();
    notifyListeners();
  }

  void openTour(String accountId) {
    tourFor = accountId;
    notifyListeners();
  }
  String profileNick = '';
  String profileAltNick = '';
  String profileRealName = '';
  String profileAbout = '';
  String? avatarPath;
  int avatarSerial = 0;
  String dataDir = '';

  // ---- Tur 4 (karar 0030)
  /// Do not disturb: no desktop notifications, toasts, sounds, nudges or animations.
  bool dnd = false;

  /// Per-window notification level: 'all' | 'mentions' | 'none'. Key: accountId/buffer (lower case).
  final Map<String, String> notifyLevels = {};

  /// Unsent text per window. Key: accountId/buffer (lower case).
  final Map<String, String> drafts = {};

  final List<SavedMessage> saved = [];

  /// Most recently opened windows first (quick switcher).
  final List<(String, String)> recent = [];
  final Map<String, String> _lastBuffer = {};

  /// Windows open at last exit, per account (lower-case names). Only these come back on start.
  final Map<String, Set<String>> _openAtExit = {};
  String _openSignature = '';

  /// Windows whose stored history has been put on screen this session.
  final Set<String> _historyLoaded = {};

  /// Convert **bold**, *italic*, `code`, ||spoiler|| to IRC formatting when sending.
  bool markdownEnabled = true;

  static String bufferKey(String accountId, String buffer) => '$accountId/${buffer.toLowerCase()}';

  /// Global away state (applied to every connected server), MSN style.
  bool away = false;
  String awayMessage = '';

  /// Bumped to shake the window (nudge) or play an animation (wink).
  int shakeSerial = 0;
  int winkSerial = 0;
  String? activeWink;
  final Map<String, DateTime> _lastFun = {};
  DateTime _lastTyping = DateTime.fromMillisecondsSinceEpoch(0);

  // ---- Magnup sunucuları (karar 0032-0034)
  int _magnupReq = 0;

  /// The last "I am writing" of the support centre: conversation, note, when.
  (int, bool, int)? _supportTyped;
  final Map<int, Completer<MagnupReply>> _magnupPending = {};

  /// Last message id marked read per window, so read.mark is sent once per message.
  final Map<String, int> _magnupRead = {};

  /// Files being uploaded right now (shown in the message box).
  int uploading = 0;

  /// Voice room hooks, set by the voice controller (voice.dart).
  void Function(String accountId, String room, List<Map<String, dynamic>> participants)? onVoiceState;
  void Function(String accountId, Map<String, dynamic> offer)? onVoiceOffer;

  void voiceStateChanged(String accountId, String room, List<Map<String, dynamic>> participants) =>
      onVoiceState?.call(accountId, room, participants);
  void voiceOfferReceived(String accountId, Map<String, dynamic> offer) => onVoiceOffer?.call(accountId, offer);

  static String roleLabel(String role) => MagnupColors.roleLabel(role);

  /// Voice rooms on Magnup servers.
  late final VoiceController voice = VoiceController(this);

  /// Radyo (karar 0043).
  late final RadioController radio = RadioController(this);

  /// Telsiz channels (karar 0051 §B): talking, listening, missed clips.
  late final PttController ptt = PttController(this);

  /// End-to-end encryption of private messages (karar 0043).
  late final E2ee e2ee = E2ee((acc, m, p) async {
    final r = await mreq(acc, m, p);
    return (r.ok, r.ok ? r.r : {'msg': r.message, 'code': r.code});
  }, storage: debugE2eeStorage);

  /// Tests keep the encryption state in memory (set before [e2ee] is first used).
  @visibleForTesting
  E2eeStorage? debugE2eeStorage;

  /// Yakındakiler and Güvendeyim (karar 0051 §A).
  late final NearbyService nearby = NearbyService(
    call: _call,
    request: (acc, m, p) async {
      final r = await mreq(acc, m, p);
      return (r.ok, r.r, r.code);
    },
    connected: (id) => sessions[id]?.state == ConnState.connected && sessions[id]?.authRequired == false,
    seal: (acc, m, text) => e2ee.sealNearby(acc, m.name, m.key, text, sign: m.sign, ksig: m.ksig),
    open: (acc, p, from, peer) => e2ee.openNearby(acc, p, from: from, peer: peer),
    deviceKey: e2ee.nearbyDeviceKey,
    secret: e2ee.storage.secret,
    setSecret: e2ee.storage.setSecret,
  )..addListener(() {
      notifyListeners();
      if (isPhone) unawaited(_updateService());
    });

  /// The local IRC history is encrypted with a key from the system keyring (karar 0043).
  bool historyEncrypted = false;

  Future<void> _initHistoryKey() async {
    if (plat.isWeb || _core == null) return;
    try {
      if (!await Secrets.available()) return;
      var key = await Secrets.read('_history', 'key');
      if (key == null) {
        final rnd = Random.secure();
        key = base64.encode(List<int>.generate(32, (_) => rnd.nextInt(256)));
        if (!await Secrets.write('_history', 'key', key)) return;
      }
      final r = _call({'cmd': 'history_key', 'key': key});
      historyEncrypted = r['ok'] == true;
    } catch (_) {}
  }

  /// Game sounds on/off (the table's menu, karar 0044).
  void setGameMuted(bool m) {
    GameSounds.muted = m;
    _savePrefs();
    notifyListeners();
  }

  /// Accounts whose "set up encryption" question was answered "not now" (kept).
  final Set<String> e2eeSkipped = {};

  /// Per account: the call key this phone gave its server (4.1, PROTOCOL §36), and the
  /// accounts whose server acknowledged it (`call_mac`): their call pushes must carry a
  /// valid mac. Kept in push.json with the push keys.
  final Map<String, String> callKeys = {};
  final Set<String> callMacAccounts = {};

  void _callKeysFrom(Map<String, dynamic> creds) {
    callKeys.clear();
    callMacAccounts.clear();
    for (final e in creds.entries) {
      final c = e.value;
      if (c is! Map) continue;
      if (c['call_key'] is String) callKeys[e.key] = c['call_key'] as String;
      if (c['call_mac'] == true) callMacAccounts.add(e.key);
    }
  }

  /// Android: phone notifications and the background connection (karar 0040).
  final mobile = Mobile();
  /// 'auto' (FCM, else UnifiedPush) | 'unifiedpush' | 'off'
  String pushMode = 'auto';
  String? pushDistributor;
  /// Keep connections open in the background (an ongoing notification). Needed for IRC.
  bool alwaysConnected = false;
  bool get isPhone => isAndroid;

  /// Registers a wake-up address with Magnup servers: Android phones, and the Windows
  /// app (its WNS channel, karar 0058).
  bool get pushCapable => isPhone || plat.isWindows || (plat.isWeb && _notifier.pushSupported);

  /// Windows: tray, links from WNS toasts, the startup task (windows_ops.dart).
  final winShell = WindowsShell();
  /// Closing the window keeps the app in the tray (Settings → Windows).
  bool closeToTray = true;
  /// The startup task's state (WindowsShell.startupState), '' until known.
  String autostartState = '';
  /// The WNS channel as a wake-up address, null when there is none (off, not packaged).
  WakeAddress? wnsAddress;
  /// A line for Settings: how notifications reach the closed Windows app.
  String wnsStatus = '';
  /// Windows has answered the channel request at least once.
  bool wnsAsked = false;
  Timer? _backgroundTimer;
  final Set<String> _sleeping = {};

  /// notifyListeners for the Magnup extension (part file).
  void changed() => notifyListeners();

  /// The window has focus (set from the app lifecycle).
  bool appActive = true;
  bool notificationsEnabled = true;

  // ---- Masaüstü güncellemeleri (karar 0048; Linux)
  bool updatesAuto = true;
  int _updatesLast = 0;
  String _updatesSkip = '';
  UpdateInfo? update;
  UpdateStep updateStep = UpdateStep.idle;
  double updateProgress = 0;
  String updateMessage = '';
  bool updateChecking = false;
  Timer? _updateTimer;

  /// Updates are offered only in the Linux desktop app (the Windows app is updated by the
  /// Microsoft Store, karar 0058; Android by Google Play).
  bool get updatesSupported => plat.isLinux && !plat.isAndroid;

  void _scheduleUpdateChecks() {
    if (!updatesSupported) return;
    _updateTimer?.cancel();
    // A while after start, then every few hours (a check happens at most once a day).
    Timer(const Duration(seconds: 25), () => checkForUpdates());
    _updateTimer = Timer.periodic(const Duration(hours: 3), (_) => checkForUpdates());
  }

  /// Asks magnup.com for a newer version. [manual]: from Settings (ignores the daily
  /// limit, the "skip" choice and the automatic switch). Returns a message for Settings.
  Future<String> checkForUpdates({bool manual = false}) async {
    if (!updatesSupported || updateChecking) return '';
    final now = DateTime.now().millisecondsSinceEpoch;
    if (!manual && (!updatesAuto || now - _updatesLast < 22 * 3600 * 1000)) return '';
    updateChecking = true;
    notifyListeners();
    try {
      final u = await fetchUpdate(version);
      _updatesLast = now;
      _savePrefs();
      if (u == null) {
        if (manual) update = null;
        return l10n.updUpToDate(version);
      }
      if (!manual && u.version == _updatesSkip) return '';
      update = u;
      updateStep = UpdateStep.idle;
      return l10n.updOutDot(u.version);
    } catch (_) {
      return l10n.updUnreachable;
    } finally {
      updateChecking = false;
      notifyListeners();
    }
  }

  /// "Sonra": hide this version's banner (Settings can still install it).
  void skipUpdate() {
    final u = update;
    if (u == null) return;
    _updatesSkip = u.version;
    update = null;
    _savePrefs();
    notifyListeners();
  }

  void setUpdatesAuto(bool on) {
    updatesAuto = on;
    _savePrefs();
    notifyListeners();
  }

  /// Downloads, verifies and installs the offered version, then restarts.
  Future<void> installUpdate() async {
    final u = update;
    if (u == null || updateStep == UpdateStep.downloading || updateStep == UpdateStep.installing) return;
    if (!canAutoInstall) {
      // No release key in this build: the file cannot be checked, so the user installs it
      // from the download page.
      updateStep = UpdateStep.manual;
      updateMessage = l10n.updNoReleaseKey;
      notifyListeners();
      await openWebUrl(downloadPage);
      return;
    }
    updateStep = UpdateStep.downloading;
    updateProgress = 0;
    updateMessage = '';
    notifyListeners();
    final path = '${await plat.privateTempDir()}${plat.pathSep}${u.file}';
    var lastShown = 0.0;
    final ok = await plat.downloadToFile(u.url, path, (got, total) {
      final t = total > 0 ? total : u.size;
      updateProgress = t > 0 ? (got / t).clamp(0, 1) : 0;
      if (updateProgress - lastShown >= 0.01) {
        lastShown = updateProgress;
        notifyListeners();
      }
    });
    if (!ok) return _updateFailed(l10n.updDownloadCut);
    updateStep = UpdateStep.verifying;
    notifyListeners();
    final sig = await plat.httpGetBytes(u.sigUrl, maxBytes: 1024, within: const Duration(seconds: 30));
    if (sig == null) {
      plat.deleteFile(path);
      return _updateFailed(l10n.updNoSignature);
    }
    final bytes = await plat.readBytes(path);
    if (await sha256Hex(bytes) != u.sha256 || !await verifyReleaseSignature(bytes, sig, releasePublicKey())) {
      plat.deleteFile(path);
      return _updateFailed(l10n.updVerifyFailed);
    }
    updateStep = UpdateStep.installing;
    notifyListeners();
    final (done, out) = await plat.installDeb(path);
    if (done == true) {
      await plat.restartApp();
      return;
    }
    // No pkexec, or the password dialog was closed: leave the file where the user finds it.
    final dir = await plat.downloadsDir();
    final kept = dir.isEmpty ? path : await plat.moveFile(path, dir);
    updateStep = UpdateStep.manual;
    updateMessage = done == null
        ? l10n.updNoPkexec(kept)
        : l10n.updInstallFailed(kept);
    notifyListeners();
  }

  void _updateFailed(String msg) {
    updateStep = UpdateStep.failed;
    updateMessage = msg;
    notifyListeners();
  }
  bool historyEnabled = true;

  /// Bumped when a `/list` result arrives, so the UI can open the channel list.
  int channelListSerial = 0;
  String? channelListAccount;

  /// Set by the channel list window while it is open, so a second one is not opened.
  bool channelListDialogOpen = false;

  /// In-app notifications, newest first, and the ones currently shown as toasts.
  final List<AppNotification> notifications = [];
  final List<AppNotification> toasts = [];
  int get unreadNotifications => notifications.where((n) => !n.read).length;

  AccountSession? get current => selectedAccount == null ? null : sessions[selectedAccount];

  // ---- Sunucu listesi düzeni (karar 0051 §C)
  /// Order and folders of the server rail, kept on this device.
  ServerLayout railLayout = ServerLayout();

  /// Servers in the order the rail shows them.
  List<AccountSession> get orderedSessions {
    final out = <AccountSession>[];
    final seen = <String>{};
    for (final id in railLayout.serverIds) {
      final s = sessions[id];
      if (s != null && seen.add(id)) out.add(s);
    }
    for (final s in sessions.values) {
      if (seen.add(s.info.id)) out.add(s);
    }
    return out;
  }

  /// Changes the rail layout; saved and redrawn only when [change] reports a change.
  bool editRail(bool Function(ServerLayout l) change) {
    if (!change(railLayout)) return false;
    _savePrefs();
    notifyListeners();
    return true;
  }
  Buffer? get currentBuffer => current?.find(selectedBuffer) ?? current?.buffers[''];

  Future<void> start() async {
    try {
      final core = NativeCore.load();
      final dirPath = await plat.appDataDir();
      if (!core.init(dirPath)) {
        throw StateError(l10n.startupCoreFailed);
      }
      _core = core;
      // Web: events are handled as they arrive, not at the next (throttled) poll.
      core.onEvent = _pollSoon;
      version = (core.call({'cmd': 'version'})['version'] as String?) ?? '';
      historyEnabled = core.call({'cmd': 'settings'})['history_enabled'] == true;
      await _initHistoryKey();
      // Decrypted attachments of the last run (voice messages played, files opened).
      unawaited(plat.clearLocalFiles());
      _prefsFile = '$dirPath${plat.pathSep}ui_prefs.json';
      dataDir = dirPath;
      final hadPrefs = plat.fileExists(_prefsFile!);
      _loadPrefs();
      // Magnup connections the Rust core opens say the app's language in `hello`.
      _call({'cmd': 'set_locale', 'locale': localeTag ?? L10n.tag});
      await _notifier.init(_onNotificationTap);
      _loadAccounts();
      if (plat.isWeb) {
        addListener(_webBadge);
        _notifier.onCallClick = _webCallClick;
        _callKeysFrom(await loadCreds());
      }
      // Users coming from an older version already have servers: no welcome tour for them.
      if (!onboarded && (sessions.isNotEmpty || hadPrefs)) {
        onboarded = true;
        _savePrefs();
      }
      // Web app served by a Magnup server: that server is already chosen (karar 0039).
      if (plat.isWeb && sessions.isEmpty) await _webHomeServer();
      if (plat.isWeb) _webGuestLink();
      showOnboarding = !onboarded;
      for (final s in sessions.values) {
        _loadHistory(s);
      }
      if (core.wasRunning) {
        // A new Dart side in a process whose core kept running (Android rebuilt the app's
        // screen): what the core queued and the connections it holds were the old side's.
        // Reconnect, so `ready` and everything after it reaches this side.
        core.poll();
        for (final s in sessions.values) {
          _call({'cmd': 'disconnect', 'id': s.info.id});
        }
      }
      // 4.2.1: started by Android without a screen (see Mobile.headless): in the
      // background, so an incoming call rings with the notification, not inside the app.
      if (isPhone && await mobile.headless()) setActive(false);
      for (final s in sessions.values) {
        if (s.info.autoconnect) await connect(s.info.id);
      }
      unawaited(syncIrcAvatar());
      unawaited(nearby.init());
      _scheduleUpdateChecks();
      if (plat.isWindows) await windowsStart();
      if (isPhone) {
        mobile.onChange = notifyListeners;
        unawaited(mobile.setLocale(localeTag));
        mobile.listen(
          onPttStop: ptt.stopListening,
          onFocusLost: ptt.focusLost,
          onFocusGained: ptt.focusGained,
          onNetChanged: () => unawaited(checkConnections(network: true)),
          onCallAction: (p, action, shownFor) => handleCallPush(p, action, shownFor: shownFor),
          onPip: pipChanged,
          onTelecom: onTelecomAction,
          onKeepAlive: () => unawaited(checkConnections()),
        );
        mobile.onCallPush = (p) => handleCallPush(p, 'ring');
        _callKeysFrom(await loadCreds());
        unawaited(mobile.syncCallKeys());
        unawaited(mobile.start(pushMode, pushDistributor, onAddress: (_) => _pushAddressChanged()));
        _updateService();
        // Started by the incoming call notification (karar 0053 §B.5).
        final launch = await mobile.callLaunch();
        if (launch != null) handleCallPush(launch.$1, launch.$2, launched: true, shownFor: launch.$3);
      }
      // Started by a click on a notification: followed now that the accounts are there.
      final click = _pendingClick;
      _pendingClick = null;
      if (click != null) unawaited(followNotification(click));
      final callClick = _pendingCallClick;
      _pendingCallClick = null;
      if (callClick != null) _webCallClick(callClick.$1, callClick.$2, callClick.$3);
      _timer = Timer.periodic(const Duration(milliseconds: 50), (_) => _poll());
      Timer.periodic(const Duration(seconds: 3), (_) => _refreshNowPlaying());
      Timer.periodic(const Duration(seconds: 5), (_) => sweepDisappearing());
      // "Yazıyor..." disappears on its own after 6 seconds. Expired notices are dropped here,
      // also in windows not on screen, so the app rebuilds only while someone types (and
      // once more when the last notice runs out).
      Timer.periodic(const Duration(seconds: 1), (_) {
        var typingChanged = false;
        for (final s in sessions.values) {
          for (final b in s.buffers.values) {
            if (b.typing.isEmpty) continue;
            final before = b.typing.length;
            final now = b.typingNow.length;
            if (now > 0 || now != before) typingChanged = true;
          }
        }
        if (typingChanged) notifyListeners();
        // Remember which windows are open, so closed ones stay closed after a restart.
        final sig = jsonEncode(_openBuffersJson());
        if (sig != _openSignature) {
          _openSignature = sig;
          _savePrefs();
        }
      });
      _refreshNowPlaying();
      ready = true;
    } catch (e) {
      startupError = e.toString();
    }
    notifyListeners();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  /// Invite code from an `/invite/CODE` link the web app was opened with.
  String? pendingInvite;

  /// The key of the guest link this page was opened with (5.2); until it is used.
  String? pendingGuest;

  /// The key of the game table's link this page was opened with (5.3), until the table is
  /// open; and what the server said about it (`auth.table`).
  String? pendingTable;
  Map<String, dynamic>? tableCall;

  /// A mark of the link the visit in this browser came by: opening it again goes back in
  /// without a question.
  String? guestLinkUsed;

  /// Opened with a guest link: this server's login screen, with that link's place on it.
  void _webGuestLink() {
    final table = plat.tableKey;
    final key = table ?? plat.guestKey;
    if (key == null || key.isEmpty) return;
    final here = Uri.tryParse(plat.pageOrigin ?? '')?.host;
    final s = sessions.values.where((x) => x.isMagnup && x.info.magnup!.host.split(':').first == here).firstOrNull;
    if (s == null) return;
    if (table != null) {
      pendingTable = table;
      plat.forgetGuestKey();
    } else {
      pendingGuest = key;
    }
    selectedAccount = s.info.id;
    selectedBuffer = '';
    // Reloaded while waiting at the door: back into the line (else `AuthRequired` does it).
    final wait = plat.guestWaitKept;
    if (wait != null) {
      s.guestWait = wait;
      if (s.authRequired && s.state == ConnState.connected) unawaited(_guestAgain(s));
    }
  }

  Future<void> _webHomeServer() async {
    final origin = plat.pageOrigin;
    if (origin == null) return;
    final path = Uri.base.path;
    if (path.startsWith('/invite/')) pendingInvite = path.substring(8).split('/').first;
    final info = await plat.httpGetText(Uri.parse('$origin/api/info'));
    if (info == null || !info.contains('magnup/1')) return;
    onboarded = true;
    _savePrefs();
    await addMagnupAccount(origin);
  }

  // ---------------------------------------------------------------- phone (karar 0040)

  /// Registers this phone's wake-up address with every connected Magnup server.
  void _pushAddressChanged() {
    for (final s in sessions.values) {
      if (s.isMagnup && s.state == ConnState.connected) unawaited(_pushRegister(s));
    }
  }

  Future<void> _pushRegister(AccountSession s) async {
    if (!pushCapable) return;
    final creds = await loadCreds();
    Map<String, dynamic>? params;
    if (plat.isWeb) {
      // The browser (4.2.3): a push subscription to this server's own key, once the person
      // allowed notifications.
      if (pushMode != 'off' && _notifier.permission == 'granted') {
        final v = await mreq(s.info.id, 'push.vapid');
        final key = v.ok ? v.r['key'] : null;
        // A server before 4.2.3 has no Web Push: the tab's own notifications only.
        if (key is! String || key.isEmpty) return;
        final sub = await _notifier.pushSubscribe(s.info.id, key);
        if (sub == null) return;
        params = {'kind': 'webpush', 'target': sub.endpoint, 'p256dh': sub.p256dh, 'auth': sub.auth, 'device': 'Web'};
      }
    } else {
      final a = isPhone ? mobile.address : wnsAddress;
      // Windows asks for its channel at start: until the answer, keep what is registered.
      if (!isPhone && a == null && pushMode != 'off' && !wnsAsked) return;
      if (a != null && pushMode != 'off') params = a.toParams();
    }
    if (params == null) {
      if (plat.isWeb) unawaited(_notifier.pushUnsubscribe(s.info.id));
      callPushState.remove(s.info.id);
      if (creds.containsKey(s.info.id)) {
        await mreq(s.info.id, 'push.unregister');
        await saveCred(s.info.id, null);
        callKeys.remove(s.info.id);
        callMacAccounts.remove(s.info.id);
      }
      return;
    }
    // The call key stays the same for the account (a push already on its way still checks).
    final old = creds[s.info.id];
    final callKey = old is Map && old['call_key'] is String ? old['call_key'] as String : newCallKey();
    final r = await mreq(s.info.id, 'push.register', {...params, 'call_key': callKey});
    if (!r.ok) return;
    final mac = r.r['call_mac'] == true;
    final cp = r.r['call_push'];
    if (cp is String) {
      callPushState[s.info.id] = cp;
    } else {
      callPushState.remove(s.info.id);
    }
    await saveCred(s.info.id, {
      'server': s.info.magnup!.server,
      'name': s.network ?? s.info.name,
      'device': r.r['device'],
      'key': r.r['key'],
      'call_key': callKey,
      if (mac) 'call_mac': true,
    });
    callKeys[s.info.id] = callKey;
    if (mac) {
      callMacAccounts.add(s.info.id);
    } else {
      callMacAccounts.remove(s.info.id);
    }
  }

  /// Asks each connected Magnup server again whether it can ring this phone while the app
  /// is closed (Settings → Phone shows the answer).
  Future<void> refreshCallPush() async {
    for (final s in sessions.values) {
      if (!s.isMagnup || s.state != ConnState.connected || s.nick == null) continue;
      final r = await mreq(s.info.id, 'push.status');
      final cp = r.ok ? r.r['call_push'] : null;
      if (cp is String && cp != 'none') {
        callPushState[s.info.id] = cp;
      } else if (r.ok) {
        callPushState.remove(s.info.id);
      }
    }
    notifyListeners();
  }

  Future<void> setPushMode(String mode, {String? distributor}) async {
    pushMode = mode;
    if (distributor != null) pushDistributor = distributor;
    _savePrefs();
    notifyListeners();
    if (plat.isWindows) {
      await windowsPushStart();
      return;
    }
    if (plat.isWeb) {
      _pushAddressChanged();
      return;
    }
    await mobile.start(pushMode, pushDistributor, onAddress: (_) => _pushAddressChanged());
    if (mode == 'off') _pushAddressChanged();
  }

  /// Android: hand calls to the phone's call system (Telecom: Bluetooth/car buttons, hold
  /// during a phone call). On by default; a switch in case a phone misbehaves with it.
  bool useTelecom = true;

  void setUseTelecom(bool on) {
    useTelecom = on;
    _savePrefs();
    if (isPhone) unawaited(mobile.telecomEnable(on));
    notifyListeners();
  }

  void setAlwaysConnected(bool on) {
    alwaysConnected = on;
    _savePrefs();
    _updateService();
    notifyListeners();
  }

  /// Android: whether the first-open question about the microphone was asked (5.3.1).
  bool micAsked = false;

  /// The microphone was refused just now: the page says how to allow it.
  bool micRefused = false;

  /// Android (5.3.1): the microphone's permission is asked for and answered before anything
  /// of a call is set up. WebRTC's audio device, once it tried to record without it, stays
  /// silent until the app is started again (docs/ANDROID-ARAMA.md).
  Future<bool> micReady({bool camera = false}) async {
    if (!isPhone) return true;
    if (await mobile.askMic(camera: camera) == 'granted') return true;
    micWasRefused();
    return false;
  }

  void micWasRefused() {
    if (!isPhone) return;
    micRefused = true;
    notifyListeners();
  }

  void micQuestionAsked() {
    micAsked = true;
    _savePrefs();
  }

  /// The ongoing notification: while in a voice room, or always when chosen.
  String _serviceKey = '';
  Future<void> _updateService() async {
    if (!isPhone) return;
    // Only once connected: the microphone permission is there by then (micReady). Android
    // 14+ stops an app that starts a "microphone" service without it.
    final inVoice = voice.status == 'connected' && voice.room != null;
    final screen = inVoice && _screenService;
    final n = sessions.values.where((s) => s.state == ConnState.connected).length;
    // Yakındakiler keeps Bluetooth and Wi-Fi Direct going in the background (karar 0051 §A);
    // listening to a telsiz channel (§B) shows "Telsiz: #kanal" with a stop button.
    final near = nearby.running;
    final telsiz = ptt.listening ? ptt.listenChannel! : null;
    final key = (inVoice ? 'v${voice.room}${screen ? '+s' : ''}' : (telsiz != null ? 't$telsiz' : (alwaysConnected ? 'a$n' : (near ? 'y' : '')))) + (near ? '+y' : '');
    if (key == _serviceKey) return;
    _serviceKey = key;
    if (inVoice) {
      await mobile.service(true, title: screen ? l10n.svcSharingScreen : l10n.svcInVoice, text: voice.room!, voice: true, screen: screen, nearby: near, keep: alwaysConnected);
    } else if (telsiz != null) {
      final server = sessions[ptt.listenAccount]?.info.name ?? '';
      await mobile.service(true, title: l10n.svcPtt(telsiz), text: server.isEmpty ? l10n.pttAutoplayOn : l10n.svcPttServer(server), ptt: true, nearby: near, keep: alwaysConnected);
    } else if (alwaysConnected) {
      unawaited(mobile.service(true, title: l10n.svcConnected, text: l10n.railServerCount(n), nearby: near, keep: true));
    } else if (near) {
      unawaited(mobile.service(true, title: l10n.svcNearby, text: l10n.svcNearbySub, nearby: true, keep: false));
    } else {
      unawaited(mobile.service(false));
    }
  }

  /// Called by the voice controller when joining or leaving a room.
  void voiceChanged() {
    unawaited(_updateService());
    _updatePip();
  }

  /// Android (4.2, karar 0061 §A.4): leaving the app during a call with pictures keeps them
  /// playing in a small window (picture in picture). [inPip] while that window shows.
  bool inPip = false;
  bool _pipWanted = false;

  void _updatePip() {
    if (!isPhone) return;
    final want = voice.active && voice.status == 'connected' && voice.feeds.isNotEmpty;
    if (want == _pipWanted) return;
    _pipWanted = want;
    unawaited(mobile.setPip(want));
  }

  void pipChanged(bool on) {
    if (on == inPip) return;
    inPip = on;
    notifyListeners();
  }

  /// Android: the screen share needs a "mediaProjection" service running before the
  /// capture starts (after the consent dialog). Waits until the service is told.
  bool _screenService = false;
  Future<void> screenService(bool on) {
    _screenService = on;
    return _updateService();
  }

  /// Without "always connected", Magnup connections close a little after the app goes to
  /// the background, so servers know to wake the phone; they reopen on return.
  void _phoneActive(bool active) {
    _backgroundTimer?.cancel();
    if (active) {
      for (final id in _sleeping) {
        if (sessions.containsKey(id)) unawaited(connect(id));
      }
      _sleeping.clear();
      unawaited(fetchPendingClear());
      return;
    }
    if (alwaysConnected) return;
    _armSleep();
  }

  /// Puts the Magnup connections to sleep 45 s from now, unless something needs them then.
  /// 4.2.2: never while a call rings or runs. Before, a call that came in shortly before the
  /// 45 s were up rang with the notification, the connection then closed under it, and the
  /// caller's hang-up never arrived: the notification kept ringing and vibrating as if the
  /// call went on (until its 45 s were over). The wait starts again after the call.
  @visibleForTesting
  static Duration backgroundSleep = const Duration(seconds: 45);

  void _armSleep() {
    _backgroundTimer?.cancel();
    _backgroundTimer = Timer(backgroundSleep, () {
      if (appActive || alwaysConnected || ptt.listening) return;
      if (call != null || voice.status != 'idle') {
        _armSleep();
        return;
      }
      for (final s in sessions.values) {
        if (s.isMagnup && s.state == ConnState.connected) {
          _sleeping.add(s.info.id);
          disconnect(s.info.id);
        }
      }
    });
  }

  /// 4.2.2: the connection of an account whose call rings here dropped (network change, a
  /// dead link after the phone slept). Without it the end of the call (the caller hung up,
  /// answered elsewhere) cannot arrive, so it reconnects at once instead of after the core's
  /// growing wait; after `ready` the server repeats the ringing, or the call is dropped
  /// ([_callAfterReady]).
  DateTime _ringReconnectAt = DateTime.fromMillisecondsSinceEpoch(0);
  void _callLinkChanged(AccountSession s) {
    final c = call;
    if (c == null || c.accountId != s.info.id || s.state != ConnState.reconnecting) return;
    // An answered call repairs its own link (voice.dart `_kick`).
    if (!(c.incoming && c.state == 'ringing')) return;
    final now = DateTime.now();
    if (now.difference(_ringReconnectAt) < const Duration(seconds: 3)) return;
    _ringReconnectAt = now;
    reconnectNow(s.info.id);
  }

  /// 4.2.2: the phone's network changed or the keep-alive alarm went off (Android, in the
  /// background): every Magnup connection that should be open is checked with a `ping` and
  /// reopened at once when it does not answer, instead of waiting up to 75 s for the dead
  /// link to be noticed (calls would not ring meanwhile).
  Future<void> checkConnections({bool network = false}) async {
    if (network) voice.networkChanged();
    if (appActive && !network) return;
    for (final s in sessions.values.toList()) {
      if (!s.isMagnup || _sleeping.contains(s.info.id)) continue;
      final id = s.info.id;
      if (s.state == ConnState.connected) {
        final r = await mreq(id, 'ping', const {}, const Duration(seconds: 8));
        if (!r.ok && sessions[id]?.state == ConnState.connected) reconnectNow(id);
      } else if (s.state == ConnState.reconnecting && (alwaysConnected || call != null)) {
        reconnectNow(id);
      }
    }
  }

  // ---- Android's call system (Telecom; 4.2.2, docs/ANDROID-ARAMA.md)

  /// What the Android side was last told about [call]: (account, id, 'ringing-in' |
  /// 'dialing' | 'active').
  (String, int, String)? _telecomSent;

  /// Why the call that is going away ended (for Android's call log and the car/headset):
  /// local, remote, missed, rejected, elsewhere, error.
  String _telecomReason = '';

  @override
  void notifyListeners() {
    _syncTelecom();
    super.notifyListeners();
  }

  void _syncTelecom() {
    if (!isPhone) return;
    final c = call;
    final sent = _telecomSent;
    if (sent != null && (c == null || c.accountId != sent.$1 || c.id != sent.$2)) {
      _telecomSent = null;
      final why = _telecomReason.isEmpty ? (sent.$3 == 'ringing-in' ? 'missed' : 'local') : _telecomReason;
      _telecomReason = '';
      unawaited(mobile.telecomEnd(sent.$1, sent.$2, why));
    }
    if (c == null || c.elsewhere) return;
    final want = c.state == 'active' ? 'active' : (c.incoming ? 'ringing-in' : 'dialing');
    if (_telecomSent?.$3 == want) return;
    if (_telecomSent == null) _telecomReason = '';
    _telecomSent = (c.accountId, c.id, want);
    switch (want) {
      case 'dialing':
        unawaited(mobile.telecomOutgoing(c.accountId, c.id, c.peer, c.video));
      case 'active':
        unawaited(mobile.telecomActive(c.accountId, c.id, c.peer, c.incoming ? c.answerVideo : c.video, c.incoming));
      // An incoming call that rings is registered by the Android side itself, when it shows
      // the call notification (also without Dart): nothing to send.
    }
  }

  /// The person takes the call off hold themselves (Android does not always do it when the
  /// phone call that put it on hold ends).
  void resumeFromHold() {
    final c = call;
    if (c == null || !voice.held) return;
    voice.setHeld(false);
    if (isPhone && c.state == 'active') unawaited(mobile.telecomActive(c.accountId, c.id, c.peer, c.incoming ? c.answerVideo : c.video, c.incoming));
    notifyListeners();
  }

  /// Sets why the current call ends; read by [_syncTelecom] when it goes.
  void telecomReason(String reason) => _telecomReason = reason;

  /// Android's call system asked for something (a Bluetooth headset or car button, a phone
  /// call coming in, the system's own call controls).
  void onTelecomAction(String action, String account, int id, Map<dynamic, dynamic> args) {
    final c = call;
    final ours = c != null && c.accountId == account && c.id == id;
    switch (action) {
      // A headset or car answered while the app rang with its own card (4.2.2 review).
      case 'answer':
        if (ours && c.incoming && c.state == 'ringing' && !c.answering) unawaited(acceptCall());
      case 'hangup':
        if (!ours) return;
        if (c.incoming && c.state == 'ringing') {
          unawaited(declineCall());
        } else {
          unawaited(hangUp());
        }
      case 'hold':
      case 'unhold':
        if (ours && voice.inRoom(c.accountId, c.room)) {
          voice.setHeld(action == 'hold');
          notifyListeners();
        }
      case 'mute':
        if (ours && voice.inRoom(c.accountId, c.room) && voice.muted != (args['muted'] == true)) unawaited(voice.toggleMute());
      case 'route':
        if (ours) voice.systemRouteChanged('${args['route'] ?? ''}');
    }
  }

  /// Back in the app: the connection brings everything, so the queue is not needed.
  Future<void> fetchPendingClear() async {}

  // ---------------------------------------------------------------- preferences

  void _loadPrefs() {
    try {
      final f = _prefsFile;
      final text = f == null ? null : plat.readText(f);
      if (text != null) {
        final j = jsonDecode(text) as Map<String, dynamic>;
        notificationsEnabled = j['notifications'] as bool? ?? true;
        webNotifAsked = j['web_notif_asked'] as bool? ?? false;
        guestLinkUsed = j['guest_link'] as String?;
        previewsAuto = j['previews'] as bool? ?? true;
        soundEnabled = j['sound'] as bool? ?? true;
        nudgesEnabled = j['nudges'] as bool? ?? true;
        highlightWords = (j['highlight_words'] as List<dynamic>? ?? []).cast<String>();
        for (final t in (j['custom_themes'] as List<dynamic>? ?? [])) {
          final p = Palette.fromJson(t as Map<String, dynamic>);
          if (p != null) customThemes.add(p);
        }
        themeId = j['theme'] as String? ?? themeNight.id;
        final ts = j['theme_system'] as Map<String, dynamic>? ?? const {};
        themeSystem = ts['on'] as bool? ?? false;
        themeLightId = ts['light'] as String? ?? themeDay.id;
        themeDarkId = ts['dark'] as String? ?? themeNight.id;
        savedSync = j['saved_sync'] as bool? ?? true;
        savedMigrated
          ..clear()
          ..addAll((j['saved_migrated'] as List<dynamic>? ?? []).cast<String>());
        micAsked = j['mic_asked'] == true;
        whatsNewSeen = j['whats_new'] as String? ?? (j.containsKey('onboarded') ? '4.1.0' : '');
        layout = j['layout'] as String? ?? 'modern';
        monoFont = j['mono'] as bool? ?? false;
        final v = j['voice'] as Map<String, dynamic>? ?? const {};
        voiceMode = v['mode'] as String? ?? 'activity';
        pttKey = v['ptt_key'] as String? ?? pttKey;
        pttReleaseMs = (v['ptt_release'] as num? ?? 200).toInt();
        pttSounds = v['ptt_sounds'] as bool? ?? true;
        userVolumes.addAll(((v['volumes'] as Map<String, dynamic>?) ?? {}).map((k, x) => MapEntry(k, (x as num).toDouble())));
        localMutes.addAll(((v['mutes'] as List<dynamic>?) ?? []).cast<String>());
        fontName = j['font'] as String? ?? 'Manrope';
        dnd = j['dnd'] as bool? ?? false;
        final up = j['updates'] as Map<String, dynamic>? ?? const {};
        updatesAuto = up['auto'] as bool? ?? true;
        _updatesLast = (up['last'] as num?)?.toInt() ?? 0;
        _updatesSkip = up['skip'] as String? ?? '';
        final tz = j['telsiz'] as Map<String, dynamic>? ?? const {};
        ptt.autoplay = tz['autoplay'] as bool? ?? true;
        ((tz['heard'] as Map<String, dynamic>?) ?? {}).forEach((k, v) => ptt.savedFloors[k] = (v as num).toInt());
        final ga = j['game_alerts'] as Map<String, dynamic>? ?? const {};
        gameAlerts = ga['on'] as bool? ?? true;
        gameAlertSound = ga['sound'] as bool? ?? true;
        final ph = j['phone'] as Map<String, dynamic>? ?? const {};
        pushMode = ph['push'] as String? ?? 'auto';
        pushDistributor = ph['distributor'] as String?;
        alwaysConnected = ph['always'] as bool? ?? false;
        useTelecom = ph['telecom'] as bool? ?? true;
        // The native side keeps its own copy; tell it again in case it was reset (reinstall).
        if (isPhone) unawaited(mobile.telecomEnable(useTelecom));
        final win = j['windows'] as Map<String, dynamic>? ?? const {};
        closeToTray = win['close_to_tray'] as bool? ?? true;
        ((j['open_buffers'] as Map<String, dynamic>?) ?? {}).forEach((k, v) {
          _openAtExit[k] = (v as List<dynamic>).cast<String>().map((e) => e.toLowerCase()).toSet();
        });
        markdownEnabled = j['markdown'] as bool? ?? true;
        notifyLevels.addAll(((j['notify_levels'] as Map<String, dynamic>?) ?? {}).cast<String, String>());
        drafts.addAll(((j['drafts'] as Map<String, dynamic>?) ?? {}).cast<String, String>());
        for (final m in (j['saved'] as List<dynamic>? ?? [])) {
          final sm = SavedMessage.fromJson(m as Map<String, dynamic>);
          if (sm != null) saved.add(sm);
        }
        showComingSoon = j['coming_soon'] as bool? ?? false;
        GameSounds.muted = j['game_muted'] as bool? ?? false;
        e2eeSkipped
          ..clear()
          ..addAll((j['e2ee_skipped'] as List<dynamic>? ?? []).cast<String>());
        textScale = (j['text_scale'] as num? ?? 1.0).toDouble().clamp(minTextScale, maxTextScale);
        localeTag = j['locale'] as String?;
        onboarded = j['onboarded'] as bool? ?? false;
        toured
          ..clear()
          ..addAll((j['toured'] as List<dynamic>? ?? []).cast<String>());
        final pr = j['profile'] as Map<String, dynamic>? ?? const {};
        profileNick = pr['nick'] as String? ?? '';
        profileAltNick = pr['alt_nick'] as String? ?? '';
        profileRealName = pr['real_name'] as String? ?? '';
        profileAbout = pr['about'] as String? ?? '';
        avatarPath = pr['avatar'] as String?;
        if (avatarPath != null && !plat.fileExists(avatarPath!)) avatarPath = null;
        shareIrcAvatar = pr['share_irc_avatar'] as bool? ?? true;
        _ircAvatarId = pr['irc_avatar_id'] as String?;
        _ircAvatarFor = pr['irc_avatar_for'] as String?;
        railLayout = ServerLayout.fromJson(j['rail']);
      }
      MagnupColors.palette = allThemes.firstWhere((t) => t.id == _activeThemeId, orElse: () => themeNight);
    } catch (_) {}
  }

  void _savePrefs() {
    try {
      final pf = _prefsFile;
      if (pf != null) plat.writeText(pf, jsonEncode(debugPrefsJson()));
    } catch (_) {}
  }

  /// What ui_prefs.json holds.
  @visibleForTesting
  Map<String, dynamic> debugPrefsJson() => {
        'notifications': notificationsEnabled,
        if (webNotifAsked) 'web_notif_asked': true,
        if (guestLinkUsed != null) 'guest_link': guestLinkUsed,
        'previews': previewsAuto,
        'sound': soundEnabled,
        'nudges': nudgesEnabled,
        'highlight_words': highlightWords,
        'theme': themeId,
        'theme_system': {'on': themeSystem, 'light': themeLightId, 'dark': themeDarkId},
        'saved_sync': savedSync,
        'saved_migrated': savedMigrated.toList(),
        'whats_new': whatsNewSeen,
        'mic_asked': micAsked,
        'custom_themes': customThemes.map((t) => t.toJson()).toList(),
        'layout': layout,
        'mono': monoFont,
        'voice': {
          'mode': voiceMode,
          'ptt_key': pttKey,
          'ptt_release': pttReleaseMs,
          'ptt_sounds': pttSounds,
          'volumes': userVolumes,
          'mutes': localMutes.toList(),
        },
        'game_alerts': {'on': gameAlerts, 'sound': gameAlertSound},
        'telsiz': {'autoplay': ptt.autoplay, 'heard': ptt.savedFloors},
        'updates': {'auto': updatesAuto, 'last': _updatesLast, 'skip': _updatesSkip},
        'font': fontName,
        'dnd': dnd,
        'phone': {'push': pushMode, 'distributor': pushDistributor, 'always': alwaysConnected, 'telecom': useTelecom},
        'windows': {'close_to_tray': closeToTray},
        'open_buffers': _openBuffersJson(),
        'markdown': markdownEnabled,
        'notify_levels': notifyLevels,
        'drafts': drafts,
        'saved': saved.map((m) => m.toJson()).toList(),
        'coming_soon': showComingSoon,
        'e2ee_skipped': e2eeSkipped.toList(),
        'game_muted': GameSounds.muted,
        'text_scale': textScale,
        'locale': localeTag,
        'onboarded': onboarded,
        'toured': toured.toList(),
        'rail': railLayout.toJson(),
        'profile': {
          'nick': profileNick,
          'alt_nick': profileAltNick,
          'real_name': profileRealName,
          'about': profileAbout,
          'avatar': avatarPath,
          'share_irc_avatar': shareIrcAvatar,
          'irc_avatar_id': _ircAvatarId,
          'irc_avatar_for': _ircAvatarFor,
        },
      };

  void setNotifications(bool on) {
    notificationsEnabled = on;
    _savePrefs();
    notifyListeners();
  }

  // ---------------------------------------------------------------- görünüm

  /// Applies a palette. With persist=false it is only a live preview (theme editor).
  void setTheme(Palette p, {bool persist = true}) {
    if (persist && themeSystem) {
      // Following the system: the pick fills the light or the dark place, and the one
      // for the system's mode is shown.
      if (p.dark) {
        themeDarkId = p.id;
      } else {
        themeLightId = p.id;
      }
      themeId = p.id;
      _savePrefs();
      p = allThemes.firstWhere((t) => t.id == _activeThemeId, orElse: () => p);
    } else if (persist) {
      themeId = p.id;
      _savePrefs();
    }
    MagnupColors.palette = p;
    themeSerial++;
    notifyListeners();
  }

  /// "What's new" of [v] was shown (or this is a fresh install of it).
  void setWhatsNewSeen(String v) {
    whatsNewSeen = v;
    _savePrefs();
  }

  /// Restores the saved theme after a cancelled preview.
  void restoreTheme() {
    setTheme(allThemes.firstWhere((t) => t.id == _activeThemeId, orElse: () => themeNight), persist: false);
  }

  /// The theme to show now: the chosen one, or the light/dark one for the system's mode.
  String get _activeThemeId => themeSystem ? (systemBrightness == Brightness.dark ? themeDarkId : themeLightId) : themeId;

  /// "Follow the system" on or off (4.2). Turning it on keeps the current theme in the
  /// place for its own mode.
  void setThemeSystem(bool on) {
    themeSystem = on;
    if (on) {
      final cur = allThemes.firstWhere((t) => t.id == themeId, orElse: () => themeNight);
      if (cur.dark) {
        themeDarkId = cur.id;
      } else {
        themeLightId = cur.id;
      }
    }
    _savePrefs();
    setTheme(allThemes.firstWhere((t) => t.id == _activeThemeId, orElse: () => themeNight), persist: false);
  }

  /// The system switched between light and dark (or the app just started).
  void setSystemBrightness(Brightness b) {
    if (systemBrightness == b) return;
    systemBrightness = b;
    if (themeSystem) setTheme(allThemes.firstWhere((t) => t.id == _activeThemeId, orElse: () => themeNight), persist: false);
  }

  Palette get currentTheme => MagnupColors.palette;

  /// Saves (or replaces, same id) a user theme and applies it.
  void saveCustomTheme(Palette p) {
    final i = customThemes.indexWhere((t) => t.id == p.id);
    if (i >= 0) {
      customThemes[i] = p;
    } else {
      customThemes.add(p);
    }
    setTheme(p);
  }

  void deleteCustomTheme(String id) {
    customThemes.removeWhere((t) => t.id == id);
    if (themeId == id) {
      setTheme(themeNight);
    } else {
      _savePrefs();
      notifyListeners();
    }
  }

  void setLayout(String l) {
    layout = l;
    _savePrefs();
    themeSerial++;
    notifyListeners();
  }

  void setVoiceSettings({String? mode, String? key, int? releaseMs, bool? sounds}) {
    voiceMode = mode ?? voiceMode;
    pttKey = key ?? pttKey;
    pttReleaseMs = releaseMs ?? pttReleaseMs;
    pttSounds = sounds ?? pttSounds;
    _savePrefs();
    voice.applyMode();
    notifyListeners();
  }

  /// Someone's volume just for me (0–2, 1 = normal) and my own mute of them.
  void setUserVolume(String account, String user, {double? volume, bool? mute}) {
    final k = '$account|${user.toLowerCase()}';
    if (volume != null) {
      if ((volume - 1).abs() < 0.01) {
        userVolumes.remove(k);
      } else {
        userVolumes[k] = volume;
      }
    }
    if (mute != null) mute ? localMutes.add(k) : localMutes.remove(k);
    _savePrefs();
    voice.applyVolumes();
    notifyListeners();
  }

  double userVolume(String account, String user) => userVolumes['$account|${user.toLowerCase()}'] ?? 1;
  bool userMutedLocally(String account, String user) => localMutes.contains('$account|${user.toLowerCase()}');

  void setMonoFont(bool on) {
    monoFont = on;
    _savePrefs();
    themeSerial++;
    notifyListeners();
  }

  void setFont(String name) {
    fontName = name;
    _savePrefs();
    themeSerial++;
    notifyListeners();
  }

  // ---------------------------------------------------------------- bildirim seviyeleri, DND

  /// Effective level of a window (defaults: channels "mentions", private messages "all").
  /// Muted in a Magnup inbox (karar 0052 §A) is "none" on every device.
  String notifyLevel(String accountId, Buffer b) {
    if (sessions[accountId]?.inboxMuted.contains(b.name.toLowerCase()) ?? false) return 'none';
    return notifyLevels[bufferKey(accountId, b.name)] ?? (b.isChannel || b.isServer ? 'mentions' : 'all');
  }

  /// On a Magnup server "none" mutes the conversation on the server (inbox, phone
  /// notifications, other devices); another level unmutes it.
  void setNotifyLevel(String accountId, String buffer, String level) {
    final s = sessions[accountId];
    if (s != null && s.isMagnup && buffer.isNotEmpty) {
      final muted = s.inboxMuted.contains(buffer.toLowerCase());
      if (level == 'none' && !muted) unawaited(setInboxMuted(accountId, buffer, true));
      if (level != 'none' && muted) unawaited(setInboxMuted(accountId, buffer, false));
    }
    notifyLevels[bufferKey(accountId, buffer)] = level;
    _savePrefs();
    notifyListeners();
  }

  void setDnd(bool on) {
    dnd = on;
    _savePrefs();
    for (final s in sessions.values) {
      if (s.isMagnup && !s.authRequired && s.state == ConnState.connected) {
        mreq(s.info.id, 'presence.set', {'status': on ? 'dnd' : (away ? 'away' : 'online'), 'message': on ? '' : awayMessage});
      }
    }
    notifyListeners();
  }

  void setMarkdown(bool on) {
    markdownEnabled = on;
    _savePrefs();
    notifyListeners();
  }

  // ---------------------------------------------------------------- kaydedilenler

  bool isSaved(String accountId, String buffer, ChatLine l) => saved.any((m) => m.matches(accountId, buffer, l));

  void toggleSaved(String accountId, String buffer, ChatLine l) {
    final i = saved.indexWhere((m) => m.matches(accountId, buffer, l));
    if (i >= 0) {
      removeSaved(saved[i]);
      return;
    }
    final s = sessions[accountId];
    final net = s?.info.name ?? '';
    // Encrypted messages never go to the server, nor do IRC ones (4.2).
    final toServer = s != null && savedOnServer(s) && l.msgid != null && int.tryParse(l.msgid!) != null && l.extra?['e2ee'] is! Map && l.extra?['e2ee_ch'] is! Map;
    final m = SavedMessage(
      accountId: accountId,
      network: net,
      buffer: buffer,
      from: l.from ?? '',
      text: l.text,
      time: l.time,
      msgid: l.msgid,
      savedAt: DateTime.now(),
      deviceOnly: !toServer,
    );
    saved.insert(0, m);
    if (saved.length > 1000) saved.removeLast();
    if (toServer) unawaited(_savedPush(s, m));
    _savePrefs();
    notifyListeners();
  }

  void removeSaved(SavedMessage m) {
    saved.remove(m);
    final s = sessions[m.accountId];
    final id = m.serverId;
    if (s != null && id != null && !m.deviceOnly && savedOnServer(s)) unawaited(mreq(s.info.id, 'saved.remove', {'id': id}));
    _savePrefs();
    notifyListeners();
  }

  // ---------------------------------------------------------------- taslaklar

  String draftOf(String accountId, String buffer) => drafts[bufferKey(accountId, buffer)] ?? '';

  Timer? _draftTimer;
  void setDraft(String accountId, String buffer, String text) {
    final k = bufferKey(accountId, buffer);
    final had = drafts.containsKey(k);
    if (text.trim().isEmpty) {
      drafts.remove(k);
    } else {
      drafts[k] = text;
    }
    // Save to disk a moment after typing stops.
    _draftTimer?.cancel();
    _draftTimer = Timer(const Duration(seconds: 1), _savePrefs);
    if (had != drafts.containsKey(k)) notifyListeners();
  }

  String lastBufferOf(String accountId) => _lastBuffer[accountId] ?? '';

  void setShowComingSoon(bool on) {
    showComingSoon = on;
    _savePrefs();
    notifyListeners();
  }

  /// Changes the app's language right away (null: the device's); Magnup servers are told
  /// once the new language is on screen ([localeApplied]).
  void setLocale(String? tag) {
    if (tag == localeTag) return;
    localeTag = tag;
    _savePrefs();
    notifyListeners();
  }

  /// The language on screen changed (Settings or the device): every connected Magnup
  /// server builds its texts (errors, system lines, command descriptions) in it.
  void localeApplied() {
    _commandCache.clear();
    _call({'cmd': 'set_locale', 'locale': L10n.tag});
    if (isPhone) unawaited(mobile.setLocale(localeTag));
    for (final s in sessions.values) {
      if (s.isMagnup && s.state == ConnState.connected) _sendLocale(s);
    }
  }

  /// After `ready`: the account's language on the server, if it is not the app's.
  void _syncLocale(AccountSession s, String? serverLocale) {
    if (serverLocale != L10n.tag) _sendLocale(s);
  }

  /// `account.update {locale}`; servers that do not know the field ignore it.
  void _sendLocale(AccountSession s) => unawaited(mreq(s.info.id, 'account.update', {'locale': L10n.tag}));

  void setTextScale(double v) {
    textScale = v.clamp(minTextScale, maxTextScale);
    _savePrefs();
    notifyListeners();
  }

  /// Sends a theme's share code to the open window.
  void shareTheme(Palette p) {
    final s = current;
    if (s == null || selectedBuffer.isEmpty) return;
    _call({'cmd': 'input', 'id': s.info.id, 'buffer': selectedBuffer, 'line': l10n.themeShareLine(p.toCode())});
  }

  // ---------------------------------------------------------------- profil

  void saveProfile({String? nick, String? altNick, String? realName, String? about}) {
    if (nick != null) profileNick = nick.trim();
    if (altNick != null) profileAltNick = altNick.trim();
    if (realName != null) profileRealName = realName.trim();
    if (about != null) profileAbout = about.trim();
    _savePrefs();
    _syncMagnupProfile();
    notifyListeners();
  }

  void setAvatar(String? path) {
    avatarPath = path;
    avatarSerial++;
    _savePrefs();
    _syncMagnupProfile(avatar: true);
    unawaited(syncIrcAvatar());
    notifyListeners();
  }

  // ---- Profile picture on IRC networks (karar 0043)

  /// The picture store for IRC (the official server keeps them).
  static const ircAvatarServer = 'https://chat.magnup.com';

  /// Share our picture with other Magnup users on IRC networks.
  bool shareIrcAvatar = true;
  String? _ircAvatarId;
  String? _ircAvatarFor;

  void setShareIrcAvatar(bool on) {
    shareIrcAvatar = on;
    _savePrefs();
    unawaited(syncIrcAvatar());
    notifyListeners();
  }

  /// Uploads our picture to the store once (again only when it changes) and tells the
  /// core its id, which goes out on IRC as a message tag or a CTCP answer.
  Future<void> syncIrcAvatar() async {
    if (plat.isWeb || _core == null) return;
    final path = avatarPath;
    if (!shareIrcAvatar || path == null || !sessions.values.any((s) => !s.isMagnup)) {
      _call({'cmd': 'irc_avatar', 'avatar': null});
      return;
    }
    try {
      final bytes = await plat.readBytes(path);
      // A cheap fingerprint of the file (FNV-1a): upload only when it changed.
      var h = 0x811c9dc5;
      for (final b in bytes) {
        h = ((h ^ b) * 0x01000193) & 0xffffffff;
      }
      final key = '${bytes.length}:$h';
      if (key != _ircAvatarFor || _ircAvatarId == null) {
        final r = await plat.httpPostBytes(Uri.parse('$ircAvatarServer/api/irc-avatar'), bytes);
        final id = r == null ? null : (jsonDecode(r) as Map<String, dynamic>)['id'] as String?;
        if (id == null) return;
        _ircAvatarId = id;
        _ircAvatarFor = key;
        _savePrefs();
      }
      _call({'cmd': 'irc_avatar', 'avatar': _ircAvatarId});
    } catch (_) {}
  }

  /// Tells the picture store someone's IRC picture is unsuitable.
  Future<bool> reportIrcAvatar(String url, String reason) async {
    final id = Uri.tryParse(url)?.pathSegments.lastOrNull?.replaceAll('.png', '');
    if (id == null || !url.startsWith('$ircAvatarServer/api/irc-avatar/')) return false;
    final r = await plat.httpPostBytes(Uri.parse('$ircAvatarServer/api/irc-avatar/$id/report'), utf8.encode(jsonEncode({'reason': reason})));
    return r != null;
  }

  /// Our own nick on any connected account (to show the avatar there).
  bool isMyNick(String nick) {
    final n = nick.toLowerCase();
    if (profileNick.isNotEmpty && profileNick.toLowerCase() == n) return true;
    return sessions.values.any((s) => (s.nick ?? '').toLowerCase() == n);
  }

  void finishOnboarding() {
    onboarded = true;
    showOnboarding = false;
    _savePrefs();
    notifyListeners();
  }

  void openOnboarding() {
    showOnboarding = true;
    notifyListeners();
  }

  void setPreviews(bool on) {
    previewsAuto = on;
    _savePrefs();
    notifyListeners();
  }

  void setSound(bool on) {
    soundEnabled = on;
    _savePrefs();
    notifyListeners();
  }

  void setNudges(bool on) {
    nudgesEnabled = on;
    _savePrefs();
    notifyListeners();
  }

  void setHighlightWords(String commaSeparated) {
    highlightWords = commaSeparated.split(',').map((w) => w.trim()).where((w) => w.isNotEmpty).toList();
    _savePrefs();
    notifyListeners();
  }

  /// True if the text mentions our nick or one of the highlight words (whole words).
  bool isHighlight(AccountSession s, String text) {
    final words = [if (s.nick != null && s.nick!.isNotEmpty) s.nick!, ...highlightWords];
    for (final w in words) {
      final re = RegExp('(^|[^\\w])${RegExp.escape(w)}(\$|[^\\w])', caseSensitive: false, unicode: true);
      if (re.hasMatch(text)) return true;
    }
    return false;
  }

  void setHistory(bool on) {
    _call({'cmd': 'set_history', 'enabled': on});
    historyEnabled = on;
    notifyListeners();
  }

  /// The window is shown or hidden (minimised, another app in front on a phone): pictures
  /// in a call are switched off while hidden (karar 0053 §B.3–4).
  void setVisible(bool visible) {
    voice.setBackground(!visible);
    // A call that connected while the app was not in front could not start its "microphone"
    // service (Android 14+): now it can, so the microphone stays when the app is left.
    if (visible && isPhone && voice.active && !_screenService) {
      _serviceKey = '';
      unawaited(_updateService());
    }
    // Back in front while a call rings: the ringing card takes over from the notification.
    final c = call;
    // Once Answer was pressed the call is no longer "ringing" for the person: nothing rings again.
    if (visible && isPhone && c != null && c.incoming && c.state == 'ringing' && !c.answering && _pushAction == null) {
      unawaited(mobile.callCancel(c.id, account: c.accountId));
      if (_ringTimer == null) _startRing();
    } else if (!visible && isPhone && c != null && c.incoming && c.state == 'ringing' && !c.answering && _pushAction == null) {
      // 4.2.1: left while the ringing card was up (power button, home, another app): the
      // ringing card is not on screen any more, so the call notification (full screen on
      // the lock screen, with Answer / Decline) rings instead of the app's own sound.
      final server = sessions[c.accountId]?.info.magnup?.server ?? '';
      _stopRing();
      unawaited(mobile.callShow(CallPush(type: 'call', callId: c.id, from: c.peer, video: c.video, server: server), account: c.accountId).then((shown) {
        if (!shown && identical(call, c) && c.state == 'ringing' && _ringTimer == null) _startRing();
      }));
    }
  }

  void setActive(bool active) {
    appActive = active;
    nearby.setActive(app: active);
    if (isPhone) _phoneActive(active);
    if (active) {
      // Back at the app while a call rings: the ringing card takes over from the
      // notification.
      if (!isPhone) _closeCallNotice();
      final b = currentBuffer;
      if (b != null) {
        b.unread = 0;
        b.highlighted = false;
        final ses = current;
        if (ses != null && ses.isMagnup) _magnupMarkReadIfVisible(ses, b);
        final acc = selectedAccount;
        if (acc != null && b.name.isNotEmpty && !b.name.startsWith('~')) _closeConversationNotices(acc, b.name);
      }
      notifyListeners();
    }
  }

  void _onNotificationTap(String payload, String? action) {
    final click = NotificationRouter.parseClick(payload, action);
    if (click == null) {
      _bringToFront();
      return;
    }
    if (!ready || sessions.isEmpty) {
      _pendingClick = click;
      return;
    }
    unawaited(followNotification(click));
  }

  /// The window comes to the front (from the tray on Windows, minimised on Linux). The
  /// browser focuses the tab itself (notifier_web.dart, the service worker).
  void _bringToFront() {
    if (plat.isWindows) {
      unawaited(winShell.show());
    } else if (plat.isLinux) {
      unawaited(linuxPresent());
    }
  }

  /// A click on a notification, from any platform (docs/BILDIRIMLER-4-2-3.md): the window
  /// comes to the front and shows what the notification was about: the conversation and
  /// the message, or the call (its buttons answer or decline it).
  Future<void> followNotification(NotifClick click) async {
    final t = click.target;
    if (click.action != 'decline') _bringToFront();
    final s = sessions[t.account];
    if (s == null) return;
    if (s.state != ConnState.connected && s.state != ConnState.connecting) {
      _sleeping.remove(t.account);
      unawaited(connect(t.account));
    }
    if (click.isCall) {
      final c = call;
      final same = c != null && c.accountId == t.account && c.id == t.callId;
      if (same && c.incoming && c.state == 'ringing') {
        switch (click.action) {
          case 'answer':
            await acceptCall();
            return;
          case 'decline':
            await declineCall();
            return;
        }
        // The notification itself: the ringing card is on screen with its buttons.
        if (selectedAccount != t.account) select(t.account, selectedBuffer);
        changed();
        return;
      }
      if (same) {
        // Answered already: the call's conversation.
        select(t.account, s.buffer(c.peer).name);
        return;
      }
      // The call is over: the conversation with the caller (a decline does nothing more).
      if (click.action == 'decline') return;
    }
    final buffer = t.buffer;
    // A customer's message (5.0): the Support page at that conversation (`m` is `c<id>`).
    if (buffer == '~support') {
      supportShow(s, t.msgid);
      return;
    }
    if (buffer == '~bridges') {
      bridgeShow(s, t.msgid);
      return;
    }
    if (t.msgid != null && buffer.isNotEmpty && s.isMagnup) {
      final ok = await openMessage(t.account, buffer, t.msgid!);
      if (ok) return;
    }
    if (buffer.isEmpty || buffer.startsWith('~')) {
      select(t.account, buffer);
    } else {
      select(t.account, s.buffer(buffer).name);
    }
  }

  /// Shows a system notification when the person is not looking at the app.
  void _systemNotice(Notice n) {
    if (!NotificationRouter.shouldShow(notificationsEnabled: notificationsEnabled, appActive: appActive, dnd: dnd, kind: n.kind)) return;
    unawaited(_notices.showNotice(n));
  }

  (Map<String, dynamic>, String, bool)? _pendingCallClick;

  /// Web: a click on a call notification that came by Web Push (the service worker), or
  /// the address the app was opened with for one. `fromUrl`: any page can make such a
  /// link, so it presses a button only when the call's mac checks under this browser's
  /// call key for the account (PROTOCOL §36), like the Windows `magnup://` links.
  void _webCallClick(Map<String, dynamic> m, String action, bool fromUrl) {
    if (!ready || sessions.isEmpty) {
      _pendingCallClick = (m, action, fromUrl);
      return;
    }
    final p = CallPush.fromMap(m);
    if (p == null || p.isEnd) return;
    final acc = accountForCallMac(p, callKeys);
    if (fromUrl && acc == null) {
      // Not provably ours: at most the conversation with the caller, never a ringing call.
      final named = accountForServer(p.server, {
        for (final s in sessions.values)
          if (s.isMagnup) s.info.id: [s.info.magnup!.server, s.info.magnup!.host],
      }, strict: true);
      if (named != null && p.from.isNotEmpty) unawaited(followNotification(NotifClick(NotifTarget(account: named, buffer: p.from))));
      return;
    }
    // Already ringing here over the connection: the same as a click on its own notification.
    final c = call;
    if (c != null && acc != null && c.accountId == acc && c.id == p.callId) {
      unawaited(followNotification(NotifClick(NotifTarget(account: acc, buffer: c.peer, callId: c.id), action)));
      return;
    }
    handleCallPush(p, action.isEmpty ? 'open' : action, launched: fromUrl);
  }

  /// The browser's notification permission ('default', 'granted', 'denied',
  /// 'unsupported'); elsewhere always 'granted'.
  String get webNotifPermission => _notifier.permission;
  bool get webPushSupported => _notifier.pushSupported;

  /// True while the browser refused to start the ringing sound (no click on the page yet).
  bool get webRingBlocked => _notifier.ringBlocked;

  /// "Not now" in the explainer: not asked again on this browser.
  bool webNotifAsked = false;

  /// Should the app show its explainer about browser notifications? Only after the person
  /// is signed in somewhere (never at the first page load), while the browser has not been
  /// asked, and until they answered it.
  bool get showWebNotifPrompt =>
      plat.isWeb && !webNotifAsked && onboarded && _notifier.permission == 'default' && sessions.values.any((s) => s.state == ConnState.connected);

  /// The explainer's "Turn on" (a click: browsers ask only from one).
  Future<String> enableWebNotifications() async {
    final p = await _notifier.requestPermission();
    webNotifAsked = true;
    if (p == 'granted' && !notificationsEnabled) notificationsEnabled = true;
    _savePrefs();
    notifyListeners();
    if (p == 'granted') _pushAddressChanged();
    return p;
  }

  void dismissWebNotifPrompt() {
    webNotifAsked = true;
    _savePrefs();
    notifyListeners();
  }

  /// The call notification on screen (desktop and web), closed when the call stops ringing.
  String? _callNoticeTag;

  /// Web: the count in the tab's title and icon (private messages and mentions).
  int get attentionCount {
    var n = 0;
    for (final s in sessions.values) {
      for (final b in s.buffers.values) {
        if (b.isServer) continue;
        if (b.isChannel) {
          if (b.highlighted) n += b.unread > 0 ? b.unread : 1;
        } else {
          n += b.unread;
        }
      }
    }
    return n;
  }

  int _webBadgeShown = -1;
  void _webBadge() {
    final n = attentionCount;
    if (n == _webBadgeShown) return;
    _webBadgeShown = n;
    _notices.setUnread(n);
  }

  void _themeCommand(AccountSession s, String arg) {
    final a = arg.toLowerCase();
    if (a == 'classic' || a == 'klasik' || a == 'mirc') {
      // Full mIRC look: single-line layout and the white Klasik colors.
      setLayout('klasik');
      setTheme(themeClassic);
      _event(s, selectedBuffer, l10n.themeCmdClassic);
    } else if (a == 'modern') {
      setLayout('modern');
      if (themeId == themeClassic.id) setTheme(themeNight);
      _event(s, selectedBuffer, l10n.themeCmdModern);
    } else {
      final t = allThemes.where((t) => t.name.toLowerCase() == a || t.id == a).firstOrNull;
      if (t != null) {
        setTheme(t);
        _event(s, selectedBuffer, l10n.themeCmdSet(t.name));
      } else {
        _event(s, selectedBuffer, l10n.themeCmdUsage(allThemes.map((t) => t.name).join(', ')));
      }
    }
    notifyListeners();
  }

  /// Pause / resume the media player from the top bar.
  Future<void> togglePlayback() async {
    final p = nowPlayingInfo;
    if (p == null) return;
    await _nowPlaying.playPause(p.player);
    await Future<void>.delayed(const Duration(milliseconds: 250));
    await _refreshNowPlaying();
  }

  Future<void> _refreshNowPlaying() async {
    final song = await _nowPlaying.current();
    if (song != nowPlayingInfo) {
      nowPlayingInfo = song;
      notifyListeners();
    }
  }

  // ---------------------------------------------------------------- reactions, replies, fun

  void react(String accountId, String buffer, String msgid, String emoji) {
    final s = sessions[accountId];
    if (s != null && s.isMagnup) {
      final line = s.find(buffer)?.byMsgid(msgid);
      if (line != null) magnupReact(s, buffer, line, emoji);
      return;
    }
    if (s == null || !s.supportsTags) return;
    _call({'cmd': 'react', 'id': accountId, 'buffer': buffer, 'msgid': msgid, 'emoji': emoji});
    // Without echo-message our own reaction does not come back; show it right away.
    if (!s.caps.contains('echo-message')) {
      s.find(buffer)?.byMsgid(msgid)?.addReaction(emoji, s.nick ?? '');
      notifyListeners();
    }
  }

  /// Sends a reply. Uses the IRCv3 reply tag when possible, otherwise "nick: text".
  void reply(String accountId, String buffer, ChatLine to, String text) {
    final s = sessions[accountId];
    if (s == null) return;
    if (s.isMagnup) {
      _magnupSay(s, buffer, markdownEnabled ? markdownToIrc(text) : text, replyTo: to.msgid);
      return;
    }
    final id = to.msgid;
    if (id != null && s.supportsTags) {
      _call({'cmd': 'reply', 'id': accountId, 'buffer': buffer, 'msgid': id, 'text': markdownEnabled ? markdownToIrc(text) : text});
    } else {
      _call({'cmd': 'input', 'id': accountId, 'buffer': buffer, 'line': _formatOutgoing('${to.from}: $text')});
    }
  }

  /// Tells others we are typing; at most every 3 seconds for "active".
  void typing(String accountId, String buffer, String state) {
    final s = sessions[accountId];
    if (s == null || (!s.supportsTags && !s.isMagnup) || buffer.isEmpty || s.state != ConnState.connected) return;
    final now = DateTime.now();
    if (state == 'active' && now.difference(_lastTyping).inSeconds < 3) return;
    _lastTyping = state == 'active' ? now : DateTime.fromMillisecondsSinceEpoch(0);
    if (s.isMagnup) {
      mreq(accountId, 'typing', {'target': _target(buffer), 'state': state == 'done' ? 'done' : 'active'});
      return;
    }
    _call({'cmd': 'typing', 'id': accountId, 'buffer': buffer, 'state': state});
  }

  /// Nudges and animations: at most one per 15 seconds per window. Returns seconds to wait.
  int _funWait(String key) {
    final last = _lastFun[key];
    if (last == null) return 0;
    final left = 15 - DateTime.now().difference(last).inSeconds;
    return left > 0 ? left : 0;
  }

  int nudge(String accountId, String target) {
    final key = '$accountId/$target/nudge';
    final wait = _funWait(key);
    if (wait > 0) return wait;
    _lastFun[key] = DateTime.now();
    if (sessions[accountId]?.isMagnup ?? false) {
      unawaited(_magnupFun(accountId, target, 'nudge'));
    } else {
      _call({'cmd': 'nudge', 'id': accountId, 'target': target});
    }
    final s = sessions[accountId];
    if (s != null) _event(s, target, l10n.nudgeSent);
    notifyListeners();
    return 0;
  }

  int wink(String accountId, String target, String name) {
    final key = '$accountId/$target/wink';
    final wait = _funWait(key);
    if (wait > 0) return wait;
    _lastFun[key] = DateTime.now();
    if (sessions[accountId]?.isMagnup ?? false) {
      unawaited(_magnupFun(accountId, target, 'wink', name));
    } else {
      _call({'cmd': 'wink', 'id': accountId, 'target': target, 'name': name});
    }
    final s = sessions[accountId];
    if (s != null) _event(s, target, l10n.winkSent(winkLabel(name)));
    _playWink(name);
    return 0;
  }

  void _receivedNudge(AccountSession s, String buffer, String from) {
    _event(s, buffer, l10n.nudgeReceived(from), LineKind.join);
    if (nudgesEnabled && !dnd) {
      shakeSerial++;
      if (soundEnabled) _sound.play('nudge');
      _notify(s, buffer, l10n.nudgeReceived(from), l10n.nudgeTitle);
    }
  }

  void _receivedWink(AccountSession s, String buffer, String from, String name) {
    _event(s, buffer, l10n.winkReceived(from, winkLabel(name).toLowerCase()));
    if (nudgesEnabled && !dnd) _playWink(name);
  }

  void _playWink(String name) {
    activeWink = name;
    winkSerial++;
    final serial = winkSerial;
    notifyListeners();
    Timer(const Duration(milliseconds: 3600), () {
      if (winkSerial == serial) {
        activeWink = null;
        notifyListeners();
      }
    });
  }

  static String winkLabel(String name) => switch (name) {
        'balloon' => l10n.winkBalloon,
        'confetti' => l10n.winkConfetti,
        'hearts' => l10n.winkHearts,
        'applause' => l10n.effectApplause,
        _ => l10n.winkAnimation,
      };

  /// Away on every connected server (empty message = back).
  void setAway(bool on, [String message = '']) {
    away = on;
    awayMessage = on ? (message.isEmpty ? l10n.statusAway : message) : '';
    for (final s in sessions.values) {
      if (s.state == ConnState.connected) command(s.info.id, on ? '/away $awayMessage' : '/back');
    }
    notifyListeners();
  }

  /// Shares the playing song in a window, mIRC "now playing" style.
  void shareNowPlaying(String accountId, String buffer) {
    final song = nowPlaying;
    if (song == null || buffer.isEmpty) return;
    final s = sessions[accountId];
    if (s != null && s.isMagnup) {
      _magnupInput(s, buffer, l10n.npListening(song));
      return;
    }
    _call({'cmd': 'input', 'id': accountId, 'buffer': buffer, 'line': l10n.npListening(song)});
  }

  // ---------------------------------------------------------------- history

  /// Restores windows and their last lines from the local database.
  /// Private chats and joined channels: the windows that should come back after a restart.
  Map<String, List<String>> _openBuffersJson() => {
        for (final s in sessions.values)
          s.info.id: [
            for (final b in s.buffers.values)
              if (!b.isServer && (!b.isChannel || b.joined)) b.name,
          ],
      };

  /// Restores the windows that were open at exit (and auto-join channels) with their history.
  /// Closed windows keep their history; it comes back when the window opens again.
  void _loadHistory(AccountSession s) {
    if (s.isMagnup) return;
    final r = _call({'cmd': 'history_buffers', 'id': s.info.id});
    final names = (r['buffers'] as List<dynamic>? ?? []).cast<String>();
    final autojoin = s.info.settings.autojoin.map((c) => c.toLowerCase()).toSet();
    final open = _openAtExit[s.info.id];
    for (final name in names) {
      final key = name.toLowerCase();
      final wanted = autojoin.contains(key) || (open != null && open.contains(key));
      if (!wanted) continue;
      final b = s.buffer(name);
      if (b.isChannel) b.joined = false;
      _loadBufferHistory(s, b);
      if (b.lines.isNotEmpty) b.add(ChatLine.plain(LineKind.server, sessionMarker));
    }
  }

  /// Puts a window's stored history on screen once per session.
  void _loadBufferHistory(AccountSession s, Buffer b, {bool skipJustNow = false}) {
    if (s.isMagnup) {
      // The server keeps the history.
      if (s.state == ConnState.connected && !s.authRequired) _magnupLoadHistory(s, b);
      return;
    }
    if (b.isServer || !historyEnabled) return;
    final key = bufferKey(s.info.id, b.name);
    if (!_historyLoaded.add(key)) return;
    final h = _call({'cmd': 'history', 'id': s.info.id, 'buffer': b.name, 'limit': 500});
    var rows = (h['lines'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    if (skipJustNow) {
      // The event that reopened the window is already stored; it is added live, not from history.
      final cutoff = DateTime.now().millisecondsSinceEpoch - 1500;
      rows = rows.where((r) => (r['ts'] as num).toInt() < cutoff).toList();
    }
    if (rows.isEmpty) return;
    final keep = List<ChatLine>.of(b.lines);
    b.lines.clear();
    for (final row in rows) {
      final ev = row['event'] as Map<String, dynamic>;
      if (ev['type'] == 'Reaction') {
        b.byMsgid(ev['msgid'] as String? ?? '')?.addReaction(ev['emoji'] as String, ev['from'] as String);
        continue;
      }
      final line = _historyLine(ev, (row['ts'] as num).toInt());
      if (line != null) b.add(line);
    }
    for (final l in keep) {
      b.add(l);
    }
  }

  /// Settings → About (karar 0049): Magnup's own source, plus each connected Magnup server
  /// whose source is somewhere else (a modified server must say where its source is).
  List<(String?, String)> sourceLinks() {
    const own = 'https://github.com/Magnec/magnup';
    final out = <(String?, String)>[(null, own)];
    final seen = {own};
    for (final s in sessions.values) {
      if (!s.isMagnup) continue;
      final url = s.serverInfo?['source_url'] as String?;
      if (url == null || !url.startsWith('https://') && !url.startsWith('http://') || !seen.add(url)) continue;
      out.add((s.network, url));
    }
    return out;
  }

  /// IRC: scrolling up past the first 500 lines loads older ones from this device's
  /// history, a page at a time (karar 0048). Returns whether anything came.
  bool loadOlderIrc(String accountId, String buffer) {
    final s = sessions[accountId];
    final b = s?.find(buffer);
    if (s == null || b == null || s.isMagnup || b.isServer || !historyEnabled || b.historyEnd) return false;
    final first = b.lines.where((l) => l.text != sessionMarker).firstOrNull;
    if (first == null) {
      b.historyEnd = true;
      return false;
    }
    const page = 200;
    final h = _call({'cmd': 'history', 'id': accountId, 'buffer': b.name, 'limit': page, 'before': first.time.millisecondsSinceEpoch});
    final rows = (h['lines'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    if (rows.length < page) b.historyEnd = true;
    final older = <ChatLine>[];
    for (final row in rows) {
      final ev = row['event'] as Map<String, dynamic>;
      if (ev['type'] == 'Reaction') continue;
      final line = _historyLine(ev, (row['ts'] as num).toInt());
      if (line != null) older.add(line);
    }
    if (older.isNotEmpty) b.lines.insertAll(0, older);
    notifyListeners();
    return older.isNotEmpty;
  }

  /// Keeps the server's auto-join list in step with the channels you are in:
  /// joining adds a channel, leaving it removes it (so left channels stay gone after a restart).
  void _rememberChannel(AccountSession s, String channel, bool joined) {
    if (s.isMagnup) return; // the server remembers your channels
    final list = s.info.settings.autojoin;
    final has = list.any((c) => c.toLowerCase() == channel.toLowerCase());
    if (joined == has) return;
    // A fresh list: the stored one may be unmodifiable.
    s.info.settings.autojoin = joined
        ? [...list, channel]
        : list.where((c) => c.toLowerCase() != channel.toLowerCase()).toList();
    _call({
      'cmd': 'update_irc_account',
      'id': s.info.id,
      'name': s.info.name,
      'config': s.info.settings.toConfigJson(),
      'autoconnect': s.info.autoconnect,
    });
  }

  /// "Konuşmayı sil": closes the window and deletes its stored history.
  void deleteConversation(String accountId, String name) {
    if (sessions[accountId]?.isMagnup ?? false) {
      drafts.remove(bufferKey(accountId, name));
      closeBuffer(accountId, name);
      return;
    }
    _call({'cmd': 'history_delete', 'id': accountId, 'buffer': name});
    drafts.remove(bufferKey(accountId, name));
    closeBuffer(accountId, name);
  }

  ChatLine? _historyLine(Map<String, dynamic> k, int ts) {
    final time = DateTime.fromMillisecondsSinceEpoch(ts);
    ChatLine plain(LineKind kind, String text) => ChatLine(time: time, kind: kind, spans: [StyledSpan(text)]);
    switch (k['type']) {
      case 'Message':
        final text = k['text'] as String? ?? '';
        return ChatLine(
          time: _time(k),
          kind: switch (k['kind']) {
            'Action' => LineKind.action,
            'Notice' => LineKind.notice,
            _ => LineKind.message,
          },
          from: k['from'] as String?,
          isSelf: k['is_self'] == true,
          spans: StyledSpan.listFromJson(k['spans'], text),
          msgid: k['msgid'] as String?,
          replyTo: k['reply_to'] as String?,
        );
      case 'Join':
        // "You joined" from earlier sessions is only noise.
        if (k['is_self'] == true) return null;
        return plain(LineKind.join, joinText(k));
      case 'Part':
        return plain(LineKind.leave, partText(k));
      case 'Quit':
        return plain(LineKind.leave, quitText(k));
      case 'Kick':
        return plain(LineKind.leave, kickText(k));
      case 'NickChange':
        return plain(LineKind.event, nickText(k));
      case 'Topic':
        return plain(LineKind.event, topicText(k));
      case 'Mode':
        return plain(LineKind.event, modeText(k));
    }
    return null;
  }

  // ---------------------------------------------------------------- channel list and ignore

  void requestChannelList(String accountId) {
    final s = sessions[accountId];
    if (s == null) return;
    s.listLoading = true;
    command(accountId, '/list');
    notifyListeners();
  }

  void addIgnore(String accountId, String mask) {
    _call({'cmd': 'ignore', 'id': accountId, 'mask': mask.trim()});
    _loadAccounts();
    notifyListeners();
  }

  void removeIgnore(String accountId, String mask) {
    _call({'cmd': 'unignore', 'id': accountId, 'mask': mask});
    _loadAccounts();
    notifyListeners();
  }

  /// Tests: stands in for the native core (a request is answered with
  /// `debugMagnupReply`).
  @visibleForTesting
  Map<String, dynamic> Function(Map<String, dynamic> cmd)? debugCore;

  Map<String, dynamic> _call(Map<String, dynamic> cmd) {
    final fake = debugCore;
    if (fake != null) return fake(cmd);
    final core = _core;
    if (core == null) return {'ok': false, 'error': l10n.coreNotReady};
    return core.call(cmd);
  }

  void _loadAccounts() {
    final r = _call({'cmd': 'list_accounts'});
    final list = (r['accounts'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    final seen = <String>{};
    for (final j in list) {
      final info = AccountInfo.fromJson(j);
      seen.add(info.id);
      final existing = sessions[info.id];
      if (existing != null) {
        existing.info = info;
      } else {
        sessions[info.id] = AccountSession(info);
      }
    }
    sessions.removeWhere((id, _) => !seen.contains(id));
    // New servers join the end of the rail, removed ones leave it (and their folder).
    if (railLayout.sync(sessions.keys)) _savePrefs();
    if (selectedAccount == null || !sessions.containsKey(selectedAccount)) {
      selectedAccount = sessions.isEmpty ? null : orderedSessions.first.info.id;
      selectedBuffer = '';
    }
  }

  // ---------------------------------------------------------------- actions

  /// Adds a server and connects. Returns an error message or null.
  Future<String?> addAccount(String name, ServerSettings s,
      {String? saslPassword, String? serverPassword, String? clientKey, bool autoconnect = true}) async {
    s.hasPassword = (serverPassword ?? '').isNotEmpty;
    final r = _call({'cmd': 'add_irc_account', 'name': name, 'config': s.toConfigJson(), 'autoconnect': autoconnect});
    if (r['ok'] != true) return r['error'] as String? ?? l10n.commonUnknownError;
    final id = r['id'] as String;
    final saved = await _storeSecret(id, 'sasl', saslPassword) &
        await _storeSecret(id, 'server', serverPassword) &
        await _storeSecret(id, 'certkey', s.clientCert == null ? null : clientKey);
    _loadAccounts();
    if (!saved) {
      _addLine(sessions[id]!, sessions[id]!.buffers['']!,
          ChatLine.plain(LineKind.error, l10n.secretSaveFailed));
    }
    selectedAccount = id;
    selectedBuffer = '';
    await connect(id);
    notifyListeners();
    return null;
  }

  /// [clientKey]: null keeps the stored certificate key, '' removes it, otherwise the new key.
  Future<String?> updateAccount(String id, String name, ServerSettings s,
      {String? saslPassword, String? serverPassword, String? clientKey, required bool autoconnect}) async {
    s.hasPassword = serverPassword != null ? serverPassword.isNotEmpty : (sessions[id]?.info.settings.hasPassword ?? false);
    final r = _call({
      'cmd': 'update_irc_account',
      'id': id,
      'name': name,
      'config': s.toConfigJson(),
      'autoconnect': autoconnect,
    });
    if (r['ok'] != true) return r['error'] as String? ?? l10n.commonUnknownError;
    if (saslPassword != null) await _storeSecret(id, 'sasl', saslPassword);
    if (serverPassword != null) await _storeSecret(id, 'server', serverPassword);
    if (clientKey != null && !await _storeSecret(id, 'certkey', clientKey)) {
      final session = sessions[id];
      if (session != null) {
        _addLine(session, session.buffers['']!,
            ChatLine.plain(LineKind.error, l10n.certKeySaveFailed));
      }
    }
    _loadAccounts();
    notifyListeners();
    return null;
  }

  Future<void> removeAccount(String id) async {
    await _pushForget(id);
    _call({'cmd': 'remove_account', 'id': id});
    await nearby.forget(id);
    await e2ee.forget(id);
    await Secrets.deleteAccount(id);
    await Secrets.write(id, 'token', null);
    _memorySecrets.removeWhere((k, _) => k.startsWith('$id.'));
    sessions.remove(id);
    _loadAccounts();
    notifyListeners();
  }

  Future<void> connect(String id) async {
    if (sessions[id]?.isMagnup ?? false) return _connectMagnup(id);
    final settings = sessions[id]?.info.settings;
    if (settings == null) return;
    // Only touch the keyring when there is something to read.
    final sasl = settings.saslAccount.isEmpty ? null : await _readSecret(id, 'sasl');
    final server = settings.hasPassword ? await _readSecret(id, 'server') : null;
    final key = settings.clientCert == null ? null : await _readSecret(id, 'certkey');
    _call({'cmd': 'connect', 'id': id, 'sasl_password': sasl, 'server_password': server, 'client_key': key});
  }

  /// A new self-signed client certificate (CertFP): `{ok, cert, key, sha256, sha512}`.
  Map<String, dynamic> generateClientCert(String name) => _call({'cmd': 'generate_client_cert', 'name': name});

  /// Checks a pasted or picked certificate (with its key in the same text or in [key]).
  Map<String, dynamic> importClientCert(String cert, {String? key}) =>
      _call({'cmd': 'import_client_cert', 'cert': cert, 'key': key});

  /// `{ok, sha256, sha512}` of a certificate.
  Map<String, dynamic> clientCertFingerprints(String cert) => _call({'cmd': 'client_cert_fingerprints', 'cert': cert});

  Future<bool> _storeSecret(String id, String kind, String? value) async {
    _memorySecrets.remove('$id.$kind');
    if (value == null || value.isEmpty) {
      await Secrets.write(id, kind, null);
      return true;
    }
    final ok = await Secrets.write(id, kind, value);
    if (!ok) _memorySecrets['$id.$kind'] = value;
    return ok;
  }

  Future<String?> _readSecret(String id, String kind) async {
    return _memorySecrets['$id.$kind'] ?? await Secrets.read(id, kind);
  }

  void disconnect(String id) {
    _call({'cmd': 'disconnect', 'id': id});
  }

  /// Drops and reopens a Magnup connection at once, without the core's growing wait
  /// (a call is being repaired, karar 0053 §B.2).
  void reconnectNow(String id) {
    final s = sessions[id];
    if (s == null || !s.isMagnup) return;
    disconnect(id);
    unawaited(_connectMagnup(id));
  }

  /// Sends one IRC command line to an IRC account (oper panel), whatever window is open.
  void sendIrcLine(String accountId, String line, {String buffer = ''}) {
    _call({'cmd': 'input', 'id': accountId, 'buffer': buffer, 'line': line});
  }

  /// Sends what the user typed to the open window.
  void send(String text) {
    final s = current;
    if (s == null) return;
    var accountsChanged = false;
    for (final line in text.split('\n')) {
      if (line.trim().isEmpty) continue;
      final lower = line.trimLeft().toLowerCase();
      if (lower.startsWith('/ignore') || lower.startsWith('/unignore')) accountsChanged = true;
      if (lower == '/list' || lower.startsWith('/list ')) s.listLoading = true;
      if (lower.startsWith('/away ')) awayMessage = line.trim().substring(6).trim();
      if (lower.trim() == '/theme' || lower.startsWith('/theme ')) {
        _themeCommand(s, line.trim().substring(6).trim());
        continue;
      }
      if (lower.trim() == '/np') {
        if (nowPlaying == null) {
          _event(s, selectedBuffer, l10n.npNothing);
          notifyListeners();
        } else {
          shareNowPlaying(s.info.id, selectedBuffer);
        }
        continue;
      }
      if (s.isMagnup) {
        _magnupInput(s, selectedBuffer, _formatOutgoing(line));
        continue;
      }
      _call({'cmd': 'input', 'id': s.info.id, 'buffer': selectedBuffer, 'line': _formatOutgoing(line)});
    }
    if (accountsChanged) _loadAccounts();
  }

  /// Markdown shortcuts for chat text and /me (not for other commands).
  String _formatOutgoing(String line) {
    if (!markdownEnabled) return line;
    if (line.startsWith('/me ')) return '/me ${markdownToIrc(line.substring(4))}';
    if (line.startsWith('/') && !line.startsWith('//')) return line;
    return markdownToIrc(line);
  }

  /// Runs a command for an account as if typed in its server window (e.g. "/join #x").
  void command(String accountId, String line) {
    final s = sessions[accountId];
    if (s != null && s.isMagnup) {
      _magnupInput(s, '', line);
      return;
    }
    _call({'cmd': 'input', 'id': accountId, 'buffer': '', 'line': line});
  }

  void select(String accountId, [String buffer = '']) {
    // Leaving a window clears its "Yeni mesajlar" line.
    current?.find(selectedBuffer)?.markerAt = null;
    selectedAccount = accountId;
    selectedBuffer = buffer;
    _lastBuffer[accountId] = buffer;
    final ses = sessions[accountId];
    final opened = ses?.find(buffer);
    if (ses != null && opened != null) _loadBufferHistory(ses, opened);
    if (ses != null && opened != null && ses.isMagnup) unawaited(loadConvSettings(accountId, opened.name));
    if (!buffer.startsWith('~')) {
      recent.removeWhere((r) => r.$1 == accountId && r.$2.toLowerCase() == buffer.toLowerCase());
      recent.insert(0, (accountId, buffer));
      if (recent.length > 30) recent.removeLast();
    }
    final b = sessions[accountId]?.find(buffer);
    if (b != null) {
      b.unread = 0;
      b.highlighted = false;
      if (ses != null && ses.isMagnup) _magnupMarkReadIfVisible(ses, b);
    }
    // Its notifications are read now: they leave the notification list.
    if (buffer.isNotEmpty && !buffer.startsWith('~')) _closeConversationNotices(accountId, buffer);
    notifyListeners();
  }

  void _closeConversationNotices(String accountId, String buffer) {
    if (debugNoticeSink == null && isPhone) {
      unawaited(_notifier.closeConversation(accountId, buffer));
    } else {
      unawaited(_notices.closeNotice(NotificationRouter.convTag(accountId, buffer)));
    }
  }

  void closeBuffer(String accountId, String name) {
    final s = sessions[accountId];
    final b = s?.find(name);
    if (s == null || b == null || b.isServer) return;
    if (b.isChannel && b.joined && s.state == ConnState.connected) {
      command(accountId, '/part ${b.name}');
    }
    if (b.isChannel) _rememberChannel(s, b.name, false);
    s.remove(name);
    _historyLoaded.remove(bufferKey(accountId, name));
    if (selectedAccount == accountId && selectedBuffer.toLowerCase() == name.toLowerCase()) {
      selectedBuffer = '';
    }
    notifyListeners();
  }

  /// Deletes all accounts, passwords and history. Leaves nothing behind in the home folder
  /// except the empty application folder, which the core recreates on next start.
  Future<void> wipeAll() async {
    for (final id in sessions.keys.toList()) {
      await _pushForget(id);
      await nearby.forget(id);
      await e2ee.forget(id);
    }
    // The phone's wake-up address and push keys go too: servers that could not be told
    // (offline) can no longer reach it.
    if (isPhone) await mobile.forget();
    if (plat.isWindows) {
      wnsAddress = null;
      await deleteCreds();
    }
    _call({'cmd': 'wipe'});
    await Secrets.deleteAll();
    _memorySecrets.clear();
    try {
      if (_prefsFile != null) plat.deleteFile(_prefsFile!);
      if (avatarPath != null) plat.deleteFile(avatarPath!);
    } catch (_) {}
    avatarPath = null;
    saved.clear();
    drafts.clear();
    notifyLevels.clear();
    recent.clear();
    customThemes.clear();
    dnd = false;
    setTheme(themeNight, persist: false);
    themeId = themeNight.id;
    onboarded = false;
    showOnboarding = true;
    notificationsEnabled = true;
    historyEnabled = true;
    notifications.clear();
    toasts.clear();
    sessions.clear();
    railLayout = ServerLayout();
    selectedAccount = null;
    selectedBuffer = '';
    // Everything else ui_prefs.json keeps about the person (profile, servers and people
    // seen, muted people): reset, so the next save cannot write it back.
    profileNick = '';
    profileAltNick = '';
    profileRealName = '';
    profileAbout = '';
    guestLinkUsed = pendingGuest = pendingTable = null;
    _ircAvatarId = null;
    _ircAvatarFor = null;
    toured.clear();
    highlightWords = [];
    userVolumes.clear();
    localMutes.clear();
    e2eeSkipped.clear();
    ptt.savedFloors.clear();
    _openAtExit.clear();
    _openSignature = jsonEncode(_openBuffersJson());
    try {
      if (_prefsFile != null) plat.deleteFile(_prefsFile!);
    } catch (_) {}
    notifyListeners();
    // A new, unknown wake-up address for accounts added from now on.
    if (isPhone) unawaited(mobile.start(pushMode, pushDistributor, onAddress: (_) => _pushAddressChanged()));
    if (plat.isWindows) unawaited(windowsPushStart());
  }

  /// This phone stops getting the account's notifications: the server is told when it
  /// can be, and the push key is forgotten in any case.
  Future<void> _pushForget(String id) async {
    if (!pushCapable) return;
    if (plat.isWeb) unawaited(_notifier.pushUnsubscribe(id));
    final s = sessions[id];
    final creds = await loadCreds();
    if (!creds.containsKey(id)) return;
    if (s != null && s.isMagnup && s.state == ConnState.connected) {
      await mreq(id, 'push.unregister', const {}, const Duration(seconds: 5));
    }
    await saveCred(id, null);
    callKeys.remove(id);
    callMacAccounts.remove(id);
  }

  // ---------------------------------------------------------------- events

  bool _pollQueued = false;

  /// Drains the core's queue right after the current event (web: a background tab's
  /// timers are slowed down to once a minute; the socket's events are not).
  void _pollSoon() {
    if (_pollQueued) return;
    _pollQueued = true;
    scheduleMicrotask(() {
      _pollQueued = false;
      _poll();
    });
  }

  void _poll() {
    final core = _core;
    if (core == null) return;
    final events = core.poll();
    if (events.isEmpty) return;
    for (final e in events) {
      try {
        if (e is Map<String, dynamic> && e['source'] == 'Nearby') {
          nearby.onCoreEvent(e);
          continue;
        }
        _apply(e as Map<String, dynamic>);
      } catch (err) {
        debugPrint('event error: $err\n$e');
      }
    }
    notifyListeners();
  }

  void _apply(Map<String, dynamic> e) {
    final s = sessions[e['account'] as String?];
    if (s == null) return;
    final k = e['kind'] as Map<String, dynamic>;
    switch (k['source']) {
      case 'Status': {
        _applyStatus(s, k);
      }
      case 'Notice': {
        final target = s.find(k['buffer'] as String? ?? '') ?? s.buffers['']!;
        // Connection failures and bad commands in red; confirmations (e.g. /ignore) neutral.
        final isError = k['error'] == true;
        _addLine(s, target, ChatLine.plain(isError ? LineKind.error : LineKind.server, coreNoticeText(k)));
      }
      case 'OpenBuffer': {
        final name = k['buffer'] as String;
        s.buffer(name);
        select(s.info.id, name);
      }
      case 'Irc': {
        _applyIrc(s, k);
      }
      case 'Magnup': {
        _applyMagnup(s, k);
      }
    }
  }

  @visibleForTesting
  void debugStatus(AccountSession s, String status) => _applyStatus(s, {'status': status});

  void _applyStatus(AccountSession s, Map<String, dynamic> k) {
    final server = s.buffers['']!;
    switch (k['status']) {
      case 'Connecting': {
        s.state = ConnState.connecting;
        s.reconnectIn = null;
        _addLine(s, server, ChatLine.plain(LineKind.server, l10n.connConnecting(s.info.settings.host)));
      }
      case 'Connected': {
        s.state = ConnState.connected;
        s.reconnectAt = null;
      }
      case 'Reconnecting': {
        s.state = ConnState.reconnecting;
        s.reconnectIn = (k['in_secs'] as num?)?.toInt();
        s.reconnectAttempt++;
        s.reconnectAt = DateTime.now().add(Duration(seconds: s.reconnectIn ?? 0));
        _addLine(s, server, ChatLine.plain(LineKind.server, l10n.connReconnectAttempt(s.reconnectIn ?? 0, s.reconnectAttempt)));
      }
      case 'Disconnected': {
        s.state = ConnState.disconnected;
        s.latencyMs = null;
        s.reconnectAt = null;
        s.reconnectAttempt = 0;
        for (final b in s.buffers.values) {
          if (b.isChannel) b.joined = false;
        }
      }
    }
    if (s.isMagnup) {
      voice.linkChanged(s.info.id, s.state);
      _callLinkChanged(s);
    }
  }

  DateTime _time(Map<String, dynamic> k) {
    final st = k['server_time'] as String?;
    if (st != null) {
      final t = DateTime.tryParse(st);
      if (t != null) return t.toLocal();
    }
    final ms = k['received_ms'];
    if (ms is num) return DateTime.fromMillisecondsSinceEpoch(ms.toInt());
    return DateTime.now();
  }

  /// [counted]: already in the unread count the server sent (PROTOCOL §3.3).
  void _addLine(AccountSession s, Buffer b, ChatLine line, {bool counted = false}) {
    // A window that opens again (new message, rejoin) gets its earlier history back.
    if (b.lines.isEmpty) _loadBufferHistory(s, b, skipJustNow: true);
    b.add(line);
    final chat = line.kind == LineKind.message || line.kind == LineKind.action || line.kind == LineKind.notice;
    if (!chat || line.isSelf) return;
    // People I blocked do not ring or count as unread (karar 0042).
    if (s.isMagnup && s.isBlocked(line.from ?? '')) return;
    final visible = selectedAccount == s.info.id && selectedBuffer.toLowerCase() == b.name.toLowerCase();
    final level = notifyLevel(s.info.id, b);
    final important = level != 'none' && (line.highlight || level == 'all');
    if (!visible || !appActive) {
      if (!counted) b.unread++;
      if (important) b.highlighted = true;
      b.markerAt ??= b.lines.length - 1;
    }
    // Notify for private messages and mentions when the user is not looking at them.
    if (important && (!visible || !appActive) && !b.isServer) {
      final from = bridgeOf(line)?.name ?? line.from ?? '';
      final body = line.spans.map((x) => x.text).join();
      _notify(s, b.name, b.isChannel ? '$from · ${b.name}' : from, line.kind == LineKind.action ? '* $from $body' : body,
          msgid: line.msgid, kind: b.isChannel ? NotifKind.mention : NotifKind.dm);
    }
    if (important && soundEnabled && !dnd && (!visible || !appActive)) _sound.play('mention');
  }

  /// Shows an in-app toast, keeps it in the bell list and, when enabled and the window is in
  /// the background, a desktop notification.
  void _notify(AccountSession s, String buffer, String title, String body, {String? msgid, NotifKind kind = NotifKind.message}) {
    final n = AppNotification(accountId: s.info.id, buffer: buffer, title: title, body: body, msgid: msgid);
    notifications.insert(0, n);
    if (notifications.length > 50) notifications.removeLast();
    if (dnd) return; // Rahatsız etme: only the bell list.
    toasts.insert(0, n);
    if (toasts.length > 3) toasts.removeLast();
    Timer(const Duration(seconds: 6), () {
      if (toasts.remove(n)) notifyListeners();
    });
    _systemNotice(_router.message(account: s.info.id, buffer: buffer, title: title, body: body, msgid: msgid, kind: kind));
  }

  void setGameAlerts({bool? on, bool? sound}) {
    gameAlerts = on ?? gameAlerts;
    gameAlertSound = sound ?? gameAlertSound;
    _savePrefs();
    notifyListeners();
  }

  /// game.alert from the server (karar 0046): a banner on every page for 12 s, a sound,
  /// a system notification when the app is in the background. Nothing for the table that
  /// is on screen.
  void onGameAlert(AccountSession s, Map<String, dynamic> d) {
    final id = (d['id'] as num?)?.toInt();
    if (id == null || !gameAlerts) return;
    if (openTable == (s.info.id, id) && appActive) return;
    final t = d['table'] is Map ? tableNames((d['table'] as Map).cast<String, dynamic>()) : const <String, dynamic>{};
    if (t.isNotEmpty) s.tables[id] = {...?s.tables[id], ...t};
    final a = GameAlert(accountId: s.info.id, id: id, kind: d['kind'] as String? ?? '', by: d['by'] is String ? shownNameTagged(d['by'] as String) : null, table: t, minutes: (d['minutes'] as num?)?.toInt());
    gameAlert = a;
    // The invitation card's private message would pop a toast too: one alert is enough.
    if (a.kind == 'invited' && a.by != null) toasts.removeWhere((n) => n.accountId == s.info.id && n.buffer.toLowerCase() == a.by!.toLowerCase());
    _gameAlertTimer?.cancel();
    _gameAlertTimer = Timer(const Duration(seconds: 12), dismissGameAlert);
    notifications.insert(0, AppNotification(accountId: s.info.id, buffer: '~games', title: a.title, body: a.body));
    if (notifications.length > 50) notifications.removeLast();
    if (!dnd && gameAlertSound && soundEnabled) _sound.play(a.kind == 'turn' ? 'game_turn' : 'game_start');
    if (!dnd) _systemNotice(_router.other(account: s.info.id, buffer: '~games', title: a.title, body: a.body, kind: NotifKind.game));
    notifyListeners();
  }

  /// tourney.updated (karar 0048 §E): the summary is kept; a tournament that ended with
  /// me as the winner, or that started with me in it, is a notification.
  void onTourney(AccountSession s, Map<String, dynamic> t) {
    final id = (t['id'] as num).toInt();
    final old = s.tourneys[id];
    s.tourneys[id] = t;
    s.tourneyRev++;
    final me = s.nick?.toLowerCase();
    final inIt = (t['players'] as List? ?? const []).any((p) => '$p'.toLowerCase() == me);
    if (old != null && old['status'] != t['status'] && inIt) {
      final won = t['status'] == 'done' && '${t['winner']}'.toLowerCase() == me;
      final title = switch (t['status']) {
        'running' => l10n.tourneyStarted(t['name']),
        'done' => won ? l10n.tourneyYouWon(t['name']) : l10n.tourneyOver(t['name']),
        'cancelled' => l10n.tourneyCancelled(t['name']),
        _ => null,
      };
      if (title != null) {
        final body = t['status'] == 'done' ? l10n.tourneyWinner(t['winner'] ?? '—') : (t['status'] == 'running' ? l10n.tourneyTableOpen : '');
        notifications.insert(0, AppNotification(accountId: s.info.id, buffer: '~games', title: title, body: body));
        if (notifications.length > 50) notifications.removeLast();
        if (!dnd && gameAlertSound && soundEnabled) _sound.play(won ? 'game_turn' : 'game_start');
      }
    }
    notifyListeners();
  }

  void dismissGameAlert() {
    _gameAlertTimer?.cancel();
    if (gameAlert == null) return;
    gameAlert = null;
    notifyListeners();
  }

  /// A toast or an item of the bell list: the same place a system notification goes.
  void openNotification(AppNotification n) {
    n.read = true;
    toasts.remove(n);
    if (sessions.containsKey(n.accountId)) {
      final s = sessions[n.accountId]!;
      if (n.buffer == '~support') {
        supportShow(s, n.msgid);
        return;
      }
      if (n.buffer == '~bridges') {
        bridgeShow(s, n.msgid);
        return;
      }
      if (n.msgid != null && n.buffer.isNotEmpty && s.isMagnup) {
        unawaited(openMessage(n.accountId, n.buffer, n.msgid!).then((ok) {
          if (!ok) select(n.accountId, s.buffer(n.buffer).name);
        }));
        return;
      }
      if (n.buffer.isNotEmpty) s.buffer(n.buffer);
      select(n.accountId, n.buffer);
    } else {
      notifyListeners();
    }
  }

  void dismissToast(AppNotification n) {
    toasts.remove(n);
    notifyListeners();
  }

  void markAllNotificationsRead() {
    for (final n in notifications) {
      n.read = true;
    }
    notifyListeners();
  }

  void clearNotifications() {
    notifications.clear();
    toasts.clear();
    notifyListeners();
  }

  // ---------------------------------------------------------------- management helpers

  void whois(String accountId, String nick) {
    final s = sessions[accountId];
    if (s == null) return;
    s.whois.remove(nick.toLowerCase());
    s.whoisMissing.remove(nick.toLowerCase());
    command(accountId, '/whois $nick');
    notifyListeners();
  }

  void requestBans(String accountId, String channel) {
    final b = sessions[accountId]?.find(channel);
    if (b == null) return;
    b.bansLoading = true;
    command(accountId, '/banlist $channel');
    notifyListeners();
  }

  /// Runs a command as if typed in a channel window (so /op, /kick etc. know the channel).
  void channelCommand(String accountId, String channel, String line) {
    final s = sessions[accountId];
    if (s != null && s.isMagnup) {
      _magnupInput(s, channel, line);
      return;
    }
    _call({'cmd': 'input', 'id': accountId, 'buffer': channel, 'line': line});
  }

  /// Our prefixes in a channel, e.g. "@".
  String myPrefixes(String accountId, String channel) {
    final s = sessions[accountId];
    final b = s?.find(channel);
    final me = s?.nick?.toLowerCase();
    if (b == null || me == null) return '';
    for (final m in b.members) {
      if (m.nick.toLowerCase() == me) return m.prefixes;
    }
    return '';
  }

  /// IRC: founder, SOP, AOP or HalfOp. Magnup: may manage messages here (karar 0039).
  bool canManage(String accountId, String channel) {
    final s = sessions[accountId];
    if (s != null && s.isMagnup) return s.can(P.manageMessages, s.find(channel));
    return myPrefixes(accountId, channel).contains(RegExp(r'[~&@%]'));
  }

  /// May I delete this line? Mine, or (Magnup) I manage messages and outrank the author.
  bool canDeleteLine(String accountId, Buffer b, ChatLine line) {
    if (line.isSelf) return true;
    if (!b.isChannel) return false;
    final s = sessions[accountId];
    if (s != null && s.isMagnup) return s.can(P.manageMessages, b) && s.outranks(b, line.from ?? '');
    return canManage(accountId, b.name);
  }

  void _event(AccountSession s, String buffer, String text, [LineKind kind = LineKind.event]) {
    _addLine(s, s.buffer(buffer), ChatLine.plain(kind, text));
  }

  void _applyIrc(AccountSession s, Map<String, dynamic> k) {
    final server = s.buffers['']!;
    switch (k['type']) {
      case 'Connected': {
        _addLine(s, server, ChatLine.plain(LineKind.server, l10n.connSigningIn));
      }
      case 'Registered': {
        if (!s.isMagnup) unawaited(syncIrcAvatar());
        s.nick = k['nick'] as String?;
        s.network = k['network'] as String?;
        _addLine(s, server, ChatLine.plain(LineKind.server, l10n.connSignedIn(s.nick)));
      }
      case 'UserModes': {
        final was = s.ircOper;
        s.ircModes = k['modes'] as String? ?? '';
        s.ircOper = k['oper'] == true;
        if (s.ircOper && !was) {
          _addLine(s, server, ChatLine.plain(LineKind.server, l10n.operNow));
        } else if (!s.ircOper && was) {
          _addLine(s, server, ChatLine.plain(LineKind.server, l10n.operEnded));
        }
      }
      case 'Disconnected': {
        s.ircOper = false;
        s.ircModes = '';
        final err = k['error'] as String?;
        _addLine(s, server, ChatLine.plain(LineKind.server, err == null ? l10n.connClosed : l10n.connLostErr(err)));
      }
      case 'Message': {
        final text = k['text'] as String? ?? '';
        final from = k['from'] as String? ?? '';
        final isSelf = k['is_self'] == true;
        final nick = s.nick;
        final highlight = !isSelf && nick != null && isHighlight(s, text);
        final kind = switch (k['kind']) {
          'Action' => LineKind.action,
          'Notice' => LineKind.notice,
          _ => LineKind.message,
        };
        // Replies from services (ChanServ, NickServ...) go to the open window, not a new one.
        if (!isSelf && kind == LineKind.notice && RegExp(r'^[A-Za-z]+Serv$').hasMatch(from)) {
          s.serviceLines.add(ServiceLine(from, text));
          if (s.serviceLines.length > 200) s.serviceLines.removeAt(0);
          final open = selectedAccount == s.info.id ? (s.find(selectedBuffer) ?? s.buffers['']!) : s.buffers['']!;
          _addLine(s, open, ChatLine(time: _time(k), kind: LineKind.notice, from: from, spans: StyledSpan.listFromJson(k['spans'], text)));
          return;
        }
        final b = s.buffer(k['buffer'] as String? ?? '');
        _addLine(
          s,
          b,
          ChatLine(
            time: _time(k),
            kind: kind,
            from: from,
            isSelf: isSelf,
            highlight: highlight,
            spans: StyledSpan.listFromJson(k['spans'], text),
            msgid: k['msgid'] as String?,
            replyTo: k['reply_to'] as String?,
          ),
        );
        b.typing.remove(from);
      }
      case 'Join': {
        final channel = k['channel'] as String;
        if (k['is_self'] == true) {
          final b = s.buffer(channel);
          b.joined = true;
          _rememberChannel(s, channel, true);
          _event(s, channel, joinText(k), LineKind.join);
          if (selectedAccount == s.info.id && (selectedBuffer.isEmpty || selectedBuffer == channel)) {
            selectedBuffer = b.name;
          }
        } else {
          _event(s, channel, joinText(k), LineKind.join);
        }
      }
      case 'Part': {
        final channel = k['channel'] as String;
        if (k['is_self'] == true) {
          s.find(channel)?.joined = false;
          _rememberChannel(s, channel, false);
          final b = s.find(channel);
          if (b != null) _addLine(s, b, ChatLine.plain(LineKind.leave, l10n.evPartSelf));
        } else {
          _event(s, channel, partText(k), LineKind.leave);
        }
      }
      case 'Quit': {
        for (final c in (k['channels'] as List<dynamic>? ?? []).cast<String>()) {
          _event(s, c, quitText(k), LineKind.leave);
        }
      }
      case 'Kick': {
        final channel = k['channel'] as String;
        if (k['is_self'] == true) {
          s.find(channel)?.joined = false;
          _rememberChannel(s, channel, false);
          _event(s, channel, kickText(k), LineKind.leave);
          _notify(s, channel, l10n.kickedFrom(channel), kickText(k));
        } else {
          _event(s, channel, kickText(k), LineKind.leave);
        }
      }
      case 'NickChange': {
        final av = s.avatars.remove((k['old'] as String? ?? '').toLowerCase());
        if (av != null) s.avatars[(k['new'] as String? ?? '').toLowerCase()] = av;
        if (k['is_self'] == true) s.nick = k['new'] as String?;
        for (final c in (k['channels'] as List<dynamic>? ?? []).cast<String>()) {
          _event(s, c, nickText(k));
        }
        if (k['is_self'] == true) {
          _addLine(s, server, ChatLine.plain(LineKind.server, l10n.nickChanged(k['new'])));
        }
      }
      case 'Topic': {
        final channel = k['channel'] as String;
        final b = s.buffer(channel);
        b.topic = k['topic'] as String?;
        final by = k['set_by'] as String?;
        if (by != null) _event(s, channel, topicText(k));
      }
      case 'Mode': {
        _event(s, k['channel'] as String, modeText(k));
      }
      case 'Members': {
        final b = s.buffer(k['channel'] as String);
        b.members = (k['members'] as List<dynamic>? ?? [])
            .map((m) => Member.fromJson(m as Map<String, dynamic>))
            .toList();
      }
      case 'Caps': {
        s.caps = (k['enabled'] as List<dynamic>? ?? []).cast<String>().toSet();
        // Re-apply the global away state after (re)connecting.
        if (away) command(s.info.id, '/away $awayMessage');
      }
      case 'Reaction': {
        s.find(k['buffer'] as String? ?? '')?.byMsgid(k['msgid'] as String? ?? '')?.addReaction(
              k['emoji'] as String,
              k['from'] as String,
            );
      }
      case 'Profile': {
        // Another Magnup user's picture on this IRC network (karar 0043).
        final nick = (k['nick'] as String? ?? '').toLowerCase();
        final id = k['avatar'] as String? ?? '';
        if (nick.isNotEmpty && RegExp(r'^[0-9a-f]{16,64}$').hasMatch(id)) {
          s.avatars[nick] = '$ircAvatarServer/api/irc-avatar/$id.png';
        }
      }
      case 'Typing': {
        final b = s.find(k['buffer'] as String? ?? '');
        final nick = k['nick'] as String? ?? '';
        if (b != null) {
          if (k['state'] == 'done') {
            b.typing.remove(nick);
          } else {
            b.typing[nick] = DateTime.now();
          }
        }
      }
      case 'SelfAway': {
        s.away = k['away'] == true;
        // Typed /away or /back: keep the status menu in step.
        if (s.away != away) {
          away = s.away;
          awayMessage = away ? (awayMessage.isEmpty ? l10n.statusAway : awayMessage) : '';
        }
      }
      case 'Nudge': {
        final from = k['from'] as String? ?? '';
        if (k['is_self'] == true) return;
        _receivedNudge(s, k['buffer'] as String? ?? from, from);
      }
      case 'Wink': {
        final from = k['from'] as String? ?? '';
        if (k['is_self'] == true) return;
        _receivedWink(s, k['buffer'] as String? ?? from, from, k['name'] as String? ?? '');
      }
      case 'Whois': {
        final info = WhoisData(k['info'] as Map<String, dynamic>);
        s.whois[info.nick.toLowerCase()] = info;
      }
      case 'NoSuchNick': {
        final nick = k['nick'] as String? ?? '';
        s.whoisMissing.add(nick.toLowerCase());
        final open = selectedAccount == s.info.id ? (s.find(selectedBuffer) ?? s.buffers['']!) : s.buffers['']!;
        _addLine(s, open, ChatLine.plain(LineKind.error, l10n.noSuchNick(nick)));
      }
      case 'BanList': {
        final b = s.buffer(k['channel'] as String);
        b.bans = (k['bans'] as List<dynamic>? ?? []).map((e) => BanInfo.fromJson(e as Map<String, dynamic>)).toList();
        b.bansLoading = false;
      }
      case 'ChannelModes': {
        final b = s.buffer(k['channel'] as String);
        b.modes = {
          for (final m in (k['modes'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>())
            m['mode'] as String: m['param'] as String?,
        };
      }
      case 'ChannelList': {
        s.channelList = (k['channels'] as List<dynamic>? ?? [])
            .map((e) => ChannelListEntry.fromJson(e as Map<String, dynamic>))
            .toList();
        s.channelListTotal = (k['total'] as num?)?.toInt() ?? 0;
        s.listLoading = false;
        channelListAccount = s.info.id;
        channelListSerial++;
      }
      case 'ServerText': {
        _addLine(s, server, ChatLine.plain(LineKind.server, k['text'] as String? ?? ''));
      }
      case 'Latency': {
        s.latencyMs = (k['ms'] as num?)?.toInt();
      }
      case 'Error': {
        _addLine(s, server, ChatLine.plain(LineKind.error, k['message'] as String? ?? ''));
      }
    }
  }
}

/// A notice of the Rust core (`crates/magnup-core/src/notice.rs`: `key` and `args`) or of
/// the web input parser (`message`), in the app's language.
String coreNoticeText(Map<String, dynamic> k) {
  final a = (k['args'] as Map?)?.cast<String, dynamic>() ?? const <String, dynamic>{};
  String arg(String n) => '${a[n] ?? ''}';
  return switch (k['key']) {
    'usage' => l10n.webUsage(arg('usage')),
    'unknown_command' => l10n.coreUnknownCommand(arg('command')),
    'no_window' => l10n.webNoWindow,
    'need_channel' => l10n.webNeedChannel,
    'not_connected' => l10n.coreNotConnected,
    'ignore_empty' => l10n.coreIgnoreEmpty,
    'ignore_list' => l10n.coreIgnoreList(arg('list')),
    'ignored' => l10n.coreIgnored(arg('mask')),
    'already_ignored' => l10n.coreAlreadyIgnored(arg('mask')),
    'unignored' => l10n.coreUnignored(arg('mask')),
    'not_ignored' => l10n.coreNotIgnored(arg('mask')),
    'save_failed' => l10n.coreSaveFailed(arg('error')),
    'bad_line' => l10n.coreBadLine(arg('error')),
    'connect_failed' => l10n.coreConnectFailed(arg('error')),
    _ => k['message'] as String? ?? k['text'] as String? ?? '',
  };
}
