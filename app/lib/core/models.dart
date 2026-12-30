// Plain data classes for the UI. The JSON shapes come from crates/magnup-ffi
// (examples in target/ffi-samples.json after `cargo test`).

import 'guest.dart';
import 'plat/plat.dart' as plat;
import 'dart:collection';
import 'dart:ui' show Color;

import 'irc_format.dart';
import 'magnup_roles.dart';
import 'bridge_model.dart';
import 'support_model.dart';
import '../l10n/l10n.dart';

export 'magnup_roles.dart';

enum ConnState { disconnected, connecting, connected, reconnecting }

/// SASL login method of an IRC network.
enum SaslMode { none, plain, external }

/// Settings for a classic IRC server, as shown in the "Sunucu ekle" form.
class ServerSettings {
  ServerSettings({
    required this.host,
    this.port = 6697,
    this.tls = true,
    required this.nick,
    this.altNick = '',
    this.realname = 'Magnup',
    this.saslAccount = '',
    this.saslMode = SaslMode.plain,
    this.autojoin = const [],
    this.turkishEncoding = false,
    this.hasPassword = false,
    this.clientCert,
  });

  String host;
  int port;
  bool tls;
  String nick;
  String altNick;
  String realname;
  String saslAccount;

  /// How SASL logs in. `plain` with an empty account means no SASL (older saved accounts).
  SaslMode saslMode;
  List<String> autojoin;
  bool turkishEncoding;

  /// A server password is stored in the keyring (the password itself is never in JSON).
  bool hasPassword;

  /// PEM client certificate for CertFP (public). Its private key is in the keyring.
  String? clientCert;

  /// SASL in effect: none, PLAIN (account + password) or EXTERNAL (certificate).
  SaslMode get effectiveSasl =>
      saslMode == SaslMode.plain && saslAccount.trim().isEmpty ? SaslMode.none : saslMode;

  /// JSON for `magnup_irc::ServerConfig`.
  Map<String, dynamic> toConfigJson() {
    final user = nick.toLowerCase().replaceAll(RegExp(r'[^a-z0-9]'), '');
    return {
      'host': host.trim(),
      'port': port,
      'tls': tls,
      'tls_insecure': false,
      'nick': nick.trim(),
      'alt_nicks': [
        if (altNick.trim().isNotEmpty) altNick.trim(),
        '${nick.trim()}_',
        '${nick.trim()}__',
      ],
      'username': user.isEmpty ? 'magnup' : (user.length > 10 ? user.substring(0, 10) : user),
      'realname': realname.trim().isEmpty ? 'Magnup' : realname.trim(),
      'sasl': switch (effectiveSasl) {
        SaslMode.none => null,
        SaslMode.plain => {'account': saslAccount.trim(), 'mechanism': 'Plain'},
        SaslMode.external => {'account': '', 'mechanism': 'External'},
      },
      'autojoin': autojoin.where((c) => c.trim().isNotEmpty).toList(),
      'encoding': turkishEncoding ? 'Turkish' : 'Utf8',
      'has_password': hasPassword,
      'client_cert': clientCert,
    };
  }

  factory ServerSettings.fromConfigJson(Map<String, dynamic> c) {
    final alts = (c['alt_nicks'] as List<dynamic>? ?? []).cast<String>();
    final nick = c['nick'] as String? ?? '';
    final sasl = c['sasl'] as Map<String, dynamic>?;
    return ServerSettings(
      host: c['host'] as String? ?? '',
      port: (c['port'] as num?)?.toInt() ?? 6697,
      tls: c['tls'] as bool? ?? true,
      nick: nick,
      altNick: alts.firstWhere((a) => a != '${nick}_' && a != '${nick}__', orElse: () => ''),
      realname: c['realname'] as String? ?? 'Magnup',
      saslAccount: sasl == null ? '' : (sasl['account'] as String? ?? ''),
      saslMode: sasl == null
          ? SaslMode.none
          : (sasl['mechanism'] == 'External' ? SaslMode.external : SaslMode.plain),
      autojoin: (c['autojoin'] as List<dynamic>? ?? []).cast<String>(),
      turkishEncoding: c['encoding'] == 'Turkish',
      hasPassword: c['has_password'] == true,
      clientCert: c['client_cert'] as String?,
    );
  }
}

class AccountInfo {
  AccountInfo({
    required this.id,
    required this.name,
    required this.autoconnect,
    required this.settings,
    this.ignore = const [],
    this.magnup,
  });

  final String id;
  String name;
  bool autoconnect;
  ServerSettings settings;

  /// Ignored nick patterns (`/ignore`), kept by the Rust core.
  List<String> ignore;

  /// Set for Magnup servers; null for IRC networks.
  MagnupSettings? magnup;
  bool get isMagnup => magnup != null;

  factory AccountInfo.fromJson(Map<String, dynamic> j) {
    final kind = j['kind'] as Map<String, dynamic>;
    final config = kind['config'] as Map<String, dynamic>;
    if (kind['type'] == 'Magnup') {
      final m = MagnupSettings.fromJson(config);
      return AccountInfo(
        id: j['id'] as String,
        name: j['name'] as String,
        autoconnect: j['autoconnect'] as bool? ?? true,
        // Kept so screens written for IRC (host, nick) keep working.
        settings: ServerSettings(host: m.host, port: 443, nick: m.username),
        ignore: (j['ignore'] as List<dynamic>? ?? []).cast<String>(),
        magnup: m,
      );
    }
    return AccountInfo(
      id: j['id'] as String,
      name: j['name'] as String,
      autoconnect: j['autoconnect'] as bool? ?? true,
      settings: ServerSettings.fromConfigJson(config),
      ignore: (j['ignore'] as List<dynamic>? ?? []).cast<String>(),
    );
  }
}

/// A Magnup server account (`magnup_core::MagnupConfig`).
class MagnupSettings {
  MagnupSettings({required this.server, this.username = ''});

  /// `https://chat.magnup.com`
  String server;
  String username;

  String get host => server.replaceFirst(RegExp(r'^https?://'), '').split('/').first;

  Map<String, dynamic> toJson() => {'server': server, 'username': username};

  factory MagnupSettings.fromJson(Map<String, dynamic> j) =>
      MagnupSettings(server: j['server'] as String? ?? '', username: j['username'] as String? ?? '');

  /// "chat.magnup.com" → "https://chat.magnup.com"; keeps an explicit http:// for testing.
  static String normalize(String input) {
    var s = input.trim();
    while (s.endsWith('/')) {
      s = s.substring(0, s.length - 1);
    }
    if (!s.startsWith('http://') && !s.startsWith('https://')) s = 'https://$s';
    return s;
  }
}

/// A file attached to a Magnup message.
class Attachment {
  const Attachment({required this.id, required this.url, required this.name, required this.size, required this.mime, this.width, this.height, this.enc});
  final String id, url, name, mime;
  final int size;
  final int? width, height;

  /// End-to-end encrypted (karar 0047 §7): the file key `{k, np, cs}` and a small
  /// thumbnail `th` (BMP, base64) from the encrypted message. The server only has
  /// ciphertext at [url].
  final Map<String, dynamic>? enc;

  bool get isImage => mime.startsWith('image/');

  factory Attachment.fromJson(Map<String, dynamic> j) => Attachment(
        id: j['id'] as String? ?? '',
        url: j['url'] as String? ?? '',
        name: j['name'] as String? ?? 'dosya',
        size: (j['size'] as num?)?.toInt() ?? 0,
        mime: j['mime'] as String? ?? 'application/octet-stream',
        width: (j['width'] as num?)?.toInt(),
        height: (j['height'] as num?)?.toInt(),
      );
}

/// One row of a `/list` reply.
class ChannelListEntry {
  const ChannelListEntry({required this.name, required this.users, required this.topic});
  final String name;
  final int users;
  final String topic;

  factory ChannelListEntry.fromJson(Map<String, dynamic> j) => ChannelListEntry(
        name: j['name'] as String,
        users: (j['users'] as num?)?.toInt() ?? 0,
        topic: j['topic'] as String? ?? '',
      );
}

/// A run of text with mIRC formatting.
/// Text of the line between restored history and the current session (a marker; the
/// separator widget draws its own label).
const sessionMarker = '──────── · ────────';

class StyledSpan {
  const StyledSpan(this.text,
      {this.bold = false,
      this.italic = false,
      this.underline = false,
      this.strike = false,
      this.mono = false,
      this.fg,
      this.bg});

  final String text;
  final bool bold, italic, underline, strike, mono;
  final Color? fg, bg;

  StyledSpan withText(String t) =>
      StyledSpan(t, bold: bold, italic: italic, underline: underline, strike: strike, mono: mono, fg: fg, bg: bg);

  factory StyledSpan.fromJson(Map<String, dynamic> j) {
    final s = j['style'] as Map<String, dynamic>? ?? const {};
    return StyledSpan(
      j['text'] as String? ?? '',
      bold: s['bold'] == true,
      italic: s['italic'] == true,
      underline: s['underline'] == true,
      strike: s['strikethrough'] == true,
      mono: s['monospace'] == true,
      fg: ircColor(s['fg']),
      bg: ircColor(s['bg']),
    );
  }

  static List<StyledSpan> listFromJson(dynamic spans, String fallback) {
    if (spans is! List || spans.isEmpty) {
      // The web app has no Rust core to send spans; parse the codes here.
      return hasIrcCodes(fallback) ? parseIrcFormatting(fallback) : [StyledSpan(fallback)];
    }
    return spans.map((e) => StyledSpan.fromJson(e as Map<String, dynamic>)).toList();
  }
}

/// The 16 standard mIRC colors. Extended colors 16-98 fall back to null (default).
const List<Color> mircPalette = [
  Color(0xFFFFFFFF), Color(0xFF000000), Color(0xFF00007F), Color(0xFF009300),
  Color(0xFFFF0000), Color(0xFF7F0000), Color(0xFF9C009C), Color(0xFFFC7F00),
  Color(0xFFFFFF00), Color(0xFF00FC00), Color(0xFF009393), Color(0xFF00FFFF),
  Color(0xFF0000FC), Color(0xFFFF00FF), Color(0xFF7F7F7F), Color(0xFFD2D2D2),
];

/// Parses `{"Palette": 4}` or `{"Rgb": [255, 136, 0]}`.
Color? ircColor(dynamic v) {
  if (v is! Map) return null;
  final p = v['Palette'];
  if (p is num) {
    final i = p.toInt();
    return i >= 0 && i < mircPalette.length ? mircPalette[i] : null;
  }
  final rgb = v['Rgb'];
  if (rgb is List && rgb.length == 3) {
    return Color.fromARGB(255, (rgb[0] as num).toInt(), (rgb[1] as num).toInt(), (rgb[2] as num).toInt());
  }
  return null;
}

/// `join` and `leave` are drawn as green / red boxes like in the mockup.
enum LineKind { message, action, notice, event, join, leave, error, server }

/// Who said this on which network, for a message that came through a linked channel.
({String network, String name})? bridgeOf(ChatLine l) {
  final b = l.extra?['bridge'];
  if (b is! Map || b['name'] is! String || b['network'] is! String) return null;
  return (network: b['network'] as String, name: b['name'] as String);
}

class ChatLine {
  ChatLine({
    required this.time,
    required this.kind,
    this.from,
    this.isSelf = false,
    this.highlight = false,
    required this.spans,
    this.msgid,
    this.replyTo,
    this.attachments = const [],
    this.edited = false,
    this.deleted = false,
    this.thread,
    this.replies = 0,
    this.lastReply,
    this.pinned = false,
  });

  /// Magnup: the thread root this line replies in (null in the main timeline).
  final String? thread;

  /// Magnup thread roots: reply count and time of the latest reply.
  int replies;
  DateTime? lastReply;

  /// Magnup: pinned in its conversation.
  bool pinned;

  /// Magnup (karar 0039): voice message, forward, forum post or reminder details, and a poll
  /// as I see it. Mutable: polls and edits update them.
  Map<String, dynamic>? extra;
  Map<String, dynamic>? poll;

  final DateTime time;
  final LineKind kind;

  /// Not final: a bot can be renamed (5.1).
  String? from;
  final bool isSelf;
  final bool highlight;

  /// Not final: a Magnup message can be edited or deleted later.
  List<StyledSpan> spans;

  /// Files attached on a Magnup server.
  List<Attachment> attachments;

  /// An encrypted message's attachments as the server lists them (ciphertext), kept
  /// aside until the message is opened.
  List<Attachment>? rawAttachments;
  bool edited;
  bool deleted;

  /// IRCv3 message id; needed to react or reply.
  final String? msgid;

  /// msgid of the message this one answers.
  final String? replyTo;

  /// Emoji -> nicks who reacted, in the order they arrived.
  final Map<String, List<String>> reactions = {};

  /// Disappearing messages (karar 0048 §G): when the server deletes this message.
  DateTime? expires;

  String get text => spans.map((s) => s.text).join();

  void addReaction(String emoji, String nick) {
    final list = reactions.putIfAbsent(emoji, () => []);
    if (!list.any((n) => n.toLowerCase() == nick.toLowerCase())) list.add(nick);
  }

  factory ChatLine.plain(LineKind kind, String text, {String? from}) =>
      ChatLine(time: DateTime.now(), kind: kind, from: from, spans: [StyledSpan(text)]);
}

class Member {
  const Member({required this.nick, required this.role, required this.prefixes, this.away = false, this.offline = false});
  final String nick;
  final bool away;

  /// Magnup servers know who is not connected; IRC lists only people who are.
  final bool offline;

  /// One of Founder, Sop, Aop, Op, Voice, Member (from the Rust `Role` enum).
  final String role;
  final String prefixes;

  factory Member.fromJson(Map<String, dynamic> j) =>
      Member(
        nick: j['nick'] as String,
        role: j['role'] as String,
        prefixes: j['prefixes'] as String? ?? '',
        away: j['away'] == true,
      );
}

/// A window: the server window (name ""), a channel, or a private conversation.
class Buffer {
  Buffer(this.name);

  /// Changes only when a Magnup channel is renamed ([AccountSession.rename]).
  String name;
  final List<ChatLine> lines = [];
  List<Member> members = const [];
  String? topic;
  int unread = 0;
  bool highlighted = false;

  /// For channels: still joined. A kicked or parted channel stays open but inactive.
  bool joined = true;

  /// Magnup (4.2): the member hid this channel from the list (`channel.hide`).
  bool hidden = false;

  /// A Magnup voice room (kind "voice" or "stage").
  bool voiceRoom = false;

  /// Private chat on a Magnup server: true when our messages here are end-to-end
  /// encrypted, false when they cannot be (the other person has no key), null unknown.
  bool? encrypted;

  /// The scheme in use (karar 0047 §7): 2 with forward secrecy, 1 the first stage (an
  /// older app on one side), 0 not encrypted.
  int e2eeMode = 0;

  /// A verified person's safety number changed: warn in the conversation.
  bool identityWarning = false;

  /// Magnup channel (4.2): end-to-end encrypted, `{id, epoch, since, by}`; null if not.
  /// What this device saw before counts too (E2ee.checkChannel): a channel once seen
  /// encrypted stays so here.
  Map<String, dynamic>? e2eeChannel;

  /// The server's `e2ee` for this channel as last reported, and its stable id.
  Map<String, dynamic>? e2eeReported;
  int? serverId;

  /// The server reports less encryption than this device saw (no `e2ee`, another
  /// encryption id, an older epoch): nothing is sent here.
  bool e2eeDowngraded = false;

  /// Magnup (karar 0048 §G): the disappearing-message timer in seconds (0 off), how long
  /// the server keeps messages here (days, 0 forever; null not asked yet) and whether
  /// that is the channel's own setting ("channel") or the server's ("server").
  int disappear = 0;
  int? retentionDays;
  String retentionSource = 'server';

  /// Magnup channel kind: text, voice, forum, stage or ptt (telsiz, karar 0051 §B).
  String kind = 'text';

  /// Telsiz channels: how long clips are kept (seconds, 0 forever).
  int? pttTtl;

  /// Magnup (karar 0039): my effective permissions here, the category, place in the list,
  /// slow mode seconds and whether @herkes cannot see it.
  int perms = 0;
  int? category;
  int position = 0;
  int slowmode = 0;
  bool private = false;

  /// Magnup (karar 0042): who may write — "everyone", "managers" (read-only) or "roles"
  /// with [writeRoles].
  String writeMode = 'everyone';
  List<int> writeRoles = const [];

  /// Forum channels: tags posts may carry.
  List<String> tags = const [];

  /// Channel modes other than ranks, e.g. {'n': null, 'k': 'anahtar', 'l': '50'}.
  Map<String, String?> modes = const {};

  /// Ban list from the last request; null until requested.
  List<BanInfo>? bans;
  bool bansLoading = false;

  /// Index of the first line that arrived while the window was not visible ("Yeni mesajlar").
  int? markerAt;

  /// Magnup: the server has no messages older than the first one here.
  bool historyEnd = false;

  /// Magnup: older messages are being fetched.
  bool loadingOlder = false;

  /// A message to bring into view and highlight (opened from search).
  String? focusMsgid;

  /// Who is typing, with the time of their last typing notice.
  final Map<String, DateTime> typing = {};

  List<String> get typingNow {
    final cutoff = DateTime.now().subtract(const Duration(seconds: 6));
    typing.removeWhere((_, t) => t.isBefore(cutoff));
    return typing.keys.toList();
  }

  ChatLine? byMsgid(String id) {
    for (var i = lines.length - 1; i >= 0; i--) {
      if (lines[i].msgid == id) return lines[i];
    }
    return null;
  }

  bool get isServer => name.isEmpty;
  bool get isChannel => name.startsWith('#') || name.startsWith('&');

  static const maxLines = 2000;

  void add(ChatLine line) {
    lines.add(line);
    if (lines.length > maxLines) {
      final removed = lines.length - maxLines;
      lines.removeRange(0, removed);
      if (markerAt != null) markerAt = markerAt! - removed < 0 ? 0 : markerAt! - removed;
    }
  }
}

class BanInfo {
  const BanInfo({required this.mask, this.setBy, this.setAt});
  final String mask;
  final String? setBy;
  final DateTime? setAt;

  factory BanInfo.fromJson(Map<String, dynamic> j) => BanInfo(
        mask: j['mask'] as String,
        setBy: j['set_by'] as String?,
        setAt: j['set_at'] is num ? DateTime.fromMillisecondsSinceEpoch((j['set_at'] as num).toInt() * 1000) : null,
      );
}

class WhoisData {
  WhoisData(this.j);
  final Map<String, dynamic> j;

  String get nick => j['nick'] as String? ?? '';
  String get user => j['user'] as String? ?? '';
  String get host => j['host'] as String? ?? '';
  String get realname => j['realname'] as String? ?? '';
  String? get server => j['server'] as String?;
  String? get serverInfo => j['server_info'] as String?;
  String? get account => j['account'] as String?;
  List<String> get channels => (j['channels'] as List<dynamic>? ?? []).cast<String>();
  int? get idleSecs => (j['idle_secs'] as num?)?.toInt();
  DateTime? get signon =>
      j['signon'] is num ? DateTime.fromMillisecondsSinceEpoch((j['signon'] as num).toInt() * 1000) : null;
  bool get operator => j['operator'] == true;
  bool get secure => j['secure'] == true;
  String? get away => j['away'] as String?;
  List<String> get extra => (j['extra'] as List<dynamic>? ?? []).cast<String>();
}

/// A line from a network service (ChanServ, NickServ...).
class ServiceLine {
  ServiceLine(this.from, this.text) : time = DateTime.now();
  final String from;
  final String text;
  final DateTime time;
}

/// An in-app notification (also shown on the desktop when the window is in the background).
/// A game.alert shown as the banner (karar 0046).
class GameAlert {
  GameAlert({required this.accountId, required this.id, required this.kind, this.by, required this.table, this.minutes});
  final String accountId;
  final int id;

  /// joined, ready, started, turn, waiting, invited
  final String kind;
  final String? by;
  final Map<String, dynamic> table;
  final int? minutes;

  String get game => table['name'] as String? ?? table['kind'] as String? ?? l10n.gameFallback;
  List<dynamic> get _seats => table['seats'] as List<dynamic>? ?? const [];
  String get count => '${_seats.where((x) => x != null).length}/${_seats.length}';

  String get title => switch (kind) {
        'joined' => l10n.gaJoined(by ?? l10n.someone),
        'ready' => l10n.gaReady,
        'started' => l10n.gaStarted,
        'turn' => l10n.gaTurn,
        'waiting' => l10n.gaWaiting,
        'invited' => l10n.gaInvited(by ?? l10n.someone),
        'tourney' => l10n.gaTourney,
        _ => l10n.gameFallback,
      };

  String get body => switch (kind) {
        'joined' => '$game · $count',
        'ready' => l10n.gaReadyBody(game),
        'started' => by != null ? l10n.gaStartedBody(game, by!) : game,
        'turn' => l10n.gaTurnBody(game),
        'waiting' => l10n.gaWaitingBody(game, minutes ?? 10, count),
        'invited' => l10n.gaInvitedBody(game),
        'tourney' => l10n.gaTourneyBody(game),
        _ => game,
      };
}

class AppNotification {
  AppNotification({required this.accountId, required this.buffer, required this.title, required this.body, this.msgid})
      : time = DateTime.now(),
        id = _next++;
  static int _next = 1;
  final int id;
  final String accountId;
  final String buffer;
  final String title;
  final String body;

  /// The message a click scrolls to (Magnup), if any.
  final String? msgid;
  final DateTime time;
  bool read = false;
}

class AccountSession {
  /// The name to show for this server: what the user typed, or, when that is just its
  /// address (the web app adds its own server that way), the name the server gives itself.
  String get title {
    final given = info.name;
    final server = serverInfo?['name'];
    final looksLikeAddress = RegExp(r'^[\w.-]+(:\d+)?$').hasMatch(given) && (given.contains('.') || given.contains(':'));
    return isMagnup && looksLikeAddress && server is String && server.trim().isNotEmpty ? server.trim() : given;
  }

  AccountSession(this.info) {
    buffers[''] = Buffer('');
  }

  AccountInfo info;
  ConnState state = ConnState.disconnected;
  int? reconnectIn;
  String? nick;

  /// The connection log (4.2): tries since the last good connection, when the next one
  /// starts, why the last one failed (already worded), and the server's counts (`ready.stats`).
  int reconnectAttempt = 0;
  DateTime? reconnectAt;
  String? lastError;
  Map<String, dynamic>? serverStats;

  /// Saved messages of this account came from the server at least once (4.2).
  bool savedSynced = false;

  /// The support centre (5.0, karar 0062): workspaces, conversations, messages.
  final SupportData support = SupportData();

  /// Chats of other networks and linked channels (karar 0062, bridge_model.dart).
  final BridgeData bridges = BridgeData();

  /// IRC: our user modes ("iwxo") and whether we are an IRC operator.
  String ircModes = '';
  bool ircOper = false;
  String? network;
  int? latencyMs;

  /// Last `/list` result; null until one arrives. `listLoading` while waiting.
  List<ChannelListEntry>? channelList;
  int channelListTotal = 0;
  bool listLoading = false;

  /// Whois results by lowercased nick; `whoisMissing` holds nicks the server did not find.
  final Map<String, WhoisData> whois = {};
  final Set<String> whoisMissing = {};

  /// Recent replies from services, newest last.
  final List<ServiceLine> serviceLines = [];

  /// IRCv3 capabilities of this connection.
  Set<String> caps = {};

  /// Reactions, replies and typing need message tags on the server.
  bool get supportsTags => caps.contains('message-tags');

  bool away = false;

  // ---- Magnup servers
  bool get isMagnup => info.isMagnup;

  /// Connected but not logged in: show the login / register screen.
  bool authRequired = false;

  /// Here without an account (5.2, karar 0064): what this visit allows. Null for members.
  GuestVisit? guest;

  /// What is around a guest's place (`guest.home`): null until it came.
  Map<String, dynamic>? guestHome;

  /// Waiting to be let in: the token that keeps the place. Why the last visit ended.
  String? guestEnded;
  String? _guestWait;
  String? get guestWait => _guestWait;

  /// In a browser the tab keeps it: an invitation works once, so a page reloaded at the door
  /// must find its place again.
  set guestWait(String? token) {
    if (token == _guestWait) return;
    _guestWait = token;
    plat.keepGuestWait(token);
  }

  /// For members: may I call guests in; those at the door and inside I may decide about.
  bool mayCallGuests = false;
  List<Map<String, dynamic>> guestsWaiting = [], guestsInside = [];

  /// Names a guest already asked the server about.
  final Set<String> guestAsked = {};

  /// From `hello`: name, version, registration ("invite" | "open" | "closed"), features.
  Map<String, dynamic>? serverInfo;

  /// Our role on the server: owner, admin or member.
  String serverRole = 'member';

  /// The newest message id per lower-case conversation name in the last `ready`: a
  /// `message.new` up to it is already in that snapshot's unread count (PROTOCOL §3.3).
  final Map<String, int> snapshotLast = {};

  /// Magnup: "owner" or "member" per known lower-case username.
  final Map<String, String> serverRoles = {};

  /// Magnup roles (karar 0039), highest first; role ids per lower-case username.
  List<MRole> roles = [];
  final Map<String, List<int>> userRoles = {};

  /// Account id per username (as written), for permission overrides on people.
  final Map<String, int> userIds = {};
  List<MCategory> categories = [];

  /// My server-wide permissions and the server's list of permissions with labels.
  int perms = 0;
  List<PermDef> permList = [];

  /// Rules and verification (karar 0039), as `ready` / `safety.changed` send them.
  Map<String, dynamic> safety = {};

  /// Open reports, for people who review them.
  int openReports = 0;

  /// My scheduled messages ({id, target, text, at}).
  List<Map<String, dynamic>> scheduled = [];

  /// Channels I can see but have not joined, from the last `channel.list` (name -> channel).
  final Map<String, Map<String, dynamic>> knownChannels = {};

  /// Avatar URL, display name and status ("online" | "away" | "dnd") per lower-case username.
  final Map<String, String> avatars = {};
  final Map<String, String> displayNames = {};

  /// Magnup: lower-case names of bot and webhook accounts.
  final Set<String> bots = {};

  /// Magnup (karar 0042): lower-case names of people I blocked, and who may call me
  /// ("everyone" | "contacts" | "nobody").
  final Set<String> blocks = {};
  String callPolicy = 'everyone';

  /// Magnup pages (karar 0043): unread items in the inbox (the badge; split into
  /// activity and private conversations since 3.2), the server's events and radio stations.
  int inboxUnread = 0;
  int inboxActivity = 0;
  int inboxChats = 0;

  /// The server is older than 3.2 (no `inbox_muted` in `ready`): the inbox falls back to
  /// `inbox.list` / `inbox.read`, without hiding, muting or search.
  bool inboxLegacy = false;

  /// Conversations muted in the inbox (karar 0052 §A), by window name in lower case
  /// (`#genel`, `ece`). They raise no notification on any device.
  final Set<String> inboxMuted = {};
  List<Map<String, dynamic>> events = [];
  List<Map<String, dynamic>> stations = [];

  /// Game tables seen (karar 0043): id → the table (summary, or the full view for those
  /// playing or watching), and the kinds of game this server offers.
  final Map<int, Map<String, dynamic>> tables = {};

  /// Reactions seen at tables lately (karar 0044): id → [{seat, user, key, at}].
  final Map<int, List<Map<String, dynamic>>> gameReactions = {};
  List<Map<String, dynamic>> gameKinds = [];
  List<String> quizCategories = [];

  /// Tournaments (karar 0048 §E): id → summary, kept up to date by tourney.updated.
  final Map<int, Map<String, dynamic>> tourneys = {};
  int tourneyRev = 0;
  bool isBlocked(String nick) => blocks.contains(nick.toLowerCase());
  final Map<String, String> presence = {};

  /// Voice rooms: lower-case room → participants ({user, muted, speaking}).
  final Map<String, List<Map<String, dynamic>>> voice = {};

  /// Magnup custom emoji: name -> image URL.
  Map<String, String> emoji = {};

  bool get isAdmin => serverRole == 'owner' || (perms & (1 << 26)) != 0;

  /// Insertion-ordered: server window first, then windows in the order they opened.
  final LinkedHashMap<String, Buffer> buffers = LinkedHashMap();

  String _key(String name) => name.toLowerCase();

  Buffer buffer(String name) {
    final k = _key(name);
    for (final b in buffers.values) {
      if (_key(b.name) == k) return b;
    }
    final b = Buffer(name);
    buffers[name] = b;
    return b;
  }

  Buffer? find(String name) {
    final k = _key(name);
    for (final b in buffers.values) {
      if (_key(b.name) == k) return b;
    }
    return null;
  }

  void remove(String name) => buffers.removeWhere((k, b) => _key(b.name) == _key(name) && !b.isServer);

  /// A channel got a new name: same window, same history, new key.
  /// A bot or webhook goes by another username (5.1): its lines, its place in member lists,
  /// what is known about it and the private chat with it follow.
  void renameUser(String from, String to) {
    final a = from.toLowerCase(), b = to.toLowerCase();
    bool it(String? n) => n?.toLowerCase() == a;
    if (it(nick)) nick = to;
    for (final x in buffers.values) {
      for (final l in x.lines) {
        if (it(l.from)) l.from = to;
      }
      if (x.members.any((m) => it(m.nick))) {
        x.members = [for (final m in x.members) it(m.nick) ? Member(nick: to, role: m.role, prefixes: m.prefixes, away: m.away, offline: m.offline) : m];
      }
    }
    void move<T>(Map<String, T> m) {
      final v = m.remove(a);
      if (v != null) m[b] = v;
    }

    move(serverRoles);
    move(userRoles);
    move(avatars);
    move(displayNames);
    move(presence);
    if (bots.remove(a)) bots.add(b);
    final pm = find(from);
    if (pm != null && it(pm.name)) rename(pm.name, to);
  }

  void rename(String from, String to) {
    final b = find(from);
    if (b == null) return;
    buffers.removeWhere((k, v) => identical(v, b));
    b.name = to;
    buffers[to] = b;
  }
}


/// A message bookmarked by the user (stored locally, karar 0030).
class SavedMessage {
  SavedMessage({
    required this.accountId,
    required this.network,
    required this.buffer,
    required this.from,
    required this.text,
    required this.time,
    this.msgid,
    DateTime? savedAt,
    this.deviceOnly = false,
    this.gone = false,
  }) : savedAt = savedAt ?? time;

  final String accountId, network, buffer, from, text;
  final DateTime time;
  final String? msgid;

  /// When it was saved (the list is newest first).
  final DateTime savedAt;

  /// Kept on this device only (4.2): end-to-end encrypted messages, IRC, or saved while
  /// saving on the server was off or not offered by the server.
  final bool deviceOnly;

  /// The server says the message was deleted or can no longer be read.
  final bool gone;

  /// The Magnup message id, when this is a Magnup message.
  int? get serverId => msgid == null ? null : int.tryParse(msgid!);

  bool matches(String account, String buf, ChatLine l) =>
      accountId == account &&
      buffer.toLowerCase() == buf.toLowerCase() &&
      (msgid != null && l.msgid != null ? msgid == l.msgid : (from == (l.from ?? '') && text == l.text && time == l.time));

  SavedMessage copyWith({bool? deviceOnly, bool? gone}) => SavedMessage(
        accountId: accountId,
        network: network,
        buffer: buffer,
        from: from,
        text: text,
        time: time,
        msgid: msgid,
        savedAt: savedAt,
        deviceOnly: deviceOnly ?? this.deviceOnly,
        gone: gone ?? this.gone,
      );

  Map<String, dynamic> toJson() => {
        'account': accountId,
        'network': network,
        'buffer': buffer,
        'from': from,
        'text': text,
        'time': time.millisecondsSinceEpoch,
        'msgid': msgid,
        'saved_at': savedAt.millisecondsSinceEpoch,
        if (deviceOnly) 'device_only': true,
        if (gone) 'gone': true,
      };

  static SavedMessage? fromJson(Map<String, dynamic> j) {
    try {
      final saved = (j['saved_at'] as num?)?.toInt();
      return SavedMessage(
        accountId: j['account'] as String,
        network: j['network'] as String? ?? '',
        buffer: j['buffer'] as String,
        from: j['from'] as String? ?? '',
        text: j['text'] as String? ?? '',
        time: DateTime.fromMillisecondsSinceEpoch((j['time'] as num).toInt()),
        msgid: j['msgid'] as String?,
        savedAt: saved == null ? null : DateTime.fromMillisecondsSinceEpoch(saved),
        deviceOnly: j['device_only'] as bool? ?? false,
        gone: j['gone'] as bool? ?? false,
      );
    } catch (_) {
      return null;
    }
  }
}

/// One search result: the window it belongs to and the message.
class SearchHit {
  const SearchHit({required this.buffer, required this.line});
  final String buffer;
  final ChatLine line;
}

/// A Magnup thread open in the side panel.
class ThreadState {
  ThreadState({required this.accountId, required this.buffer, required this.rootId, this.root});
  final String accountId;
  final String buffer;
  final String rootId;
  ChatLine? root;
  final List<ChatLine> lines = [];
  bool loading = true;

  ChatLine? byMsgid(String id) {
    if (root?.msgid == id) return root;
    for (final l in lines) {
      if (l.msgid == id) return l;
    }
    return null;
  }
}

class CallGuest {
  const CallGuest(this.name, this.ws, this.conversation);

  /// From a call's `guest`, or null when it is with an account.
  static CallGuest? of(Object? v) => v is Map && v['conversation'] is num ? CallGuest('${v['name'] ?? ''}', (v['ws'] as num?)?.toInt() ?? 0, (v['conversation'] as num).toInt()) : null;
  final String name;
  final int ws, conversation;
}

/// A one-to-one call on a Magnup server, ringing or in progress.
class CallInfo {
  CallInfo({required this.accountId, required this.id, required this.peer, required this.video, required this.incoming, required this.room, this.state = 'ringing', this.elsewhere = false, this.guest, DateTime? since})
      : since = since ?? DateTime.now(),
        seen = since ?? DateTime.now();
  final String accountId;
  final int id;

  /// When the app first heard of it, and when its server last confirmed it (`call.ringing`
  /// or `call.state` for it). A call whose end the app missed (the connection was down
  /// when it ended) must not keep the line busy (4.2, karar 0061 §A.3).
  final DateTime since;
  DateTime seen;

  /// The other person.
  final String peer;

  /// A visitor of a site instead of an account (5.0, the support centre): their name and
  /// conversation. [peer] is then the server's name for them in this call (`visitor~ID`).
  final CallGuest? guest;

  /// The other person's name as it is shown.
  String get shown => guest?.name ?? peer;
  final bool video;
  final bool incoming;

  /// The private voice room (`call:ID`).
  final String room;

  /// 'ringing' | 'active'
  String state;

  /// Started on another device of mine (we heard `call.state ringing`, not our own
  /// `call.start`): this device only shows it, and never joins it (4.2.1: joining pushed
  /// the device that called out of the call).
  final bool elsewhere;

  /// Answer was pressed on this device and the server has not confirmed it yet: a second
  /// tap does nothing and the ringing screen shows that it connects.
  bool answering = false;

  /// With the camera on (chosen when answering).
  bool answerVideo = false;
}


/// A group of the Magnup inbox's activity tab (karar 0052 §A): mentions, replies or
/// thread replies in one channel about one message, newest first.
class InboxGroup {
  InboxGroup({
    required this.id,
    required this.kind,
    required this.buffer,
    required this.line,
    required this.people,
    required this.peopleCount,
    required this.count,
    required this.unread,
    this.ref,
    this.about,
  });

  final int id;

  /// "mention" | "reply" | "thread"
  final String kind;

  /// The channel (`#genel`).
  final String buffer;

  /// The newest message of the group.
  final ChatLine line;

  /// Up to three people, newest first (usernames), and how many there are in all.
  final List<String> people;
  final int peopleCount;
  final int count;
  int unread;

  /// The message replied to / the thread root, and a line of its text.
  final int? ref;
  final String? about;

  DateTime get time => line.time;
}

/// A private conversation in the inbox's messages tab.
class InboxChat {
  InboxChat({required this.peer, required this.line, required this.last, required this.unread, this.muted = false, this.blocked = false});

  /// The other person's username (the window's name).
  final String peer;
  final ChatLine line;

  /// Id of the last message (the paging cursor).
  final int last;
  int unread;
  bool muted;
  final bool blocked;
}
