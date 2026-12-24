// One place that decides what a system notification says and where a click on it goes
// (docs/BILDIRIMLER-4-2-3.md). Every platform's notifier (D-Bus on Linux, toasts on
// Windows, channels on Android, the Notification API and the service worker on the web)
// shows a [Notice] and hands a click back as its payload and, for a button, its action;
// [NotificationRouter.parseClick] turns that into a [NotifClick] the app follows.
//
// Pure Dart: no platform imports, so it is unit-tested on its own.

import 'dart:convert';

/// What a notification is about. It decides its sound, its buttons and its grouping.
enum NotifKind { message, mention, dm, thread, call, missedCall, game, other }

/// Where a click on a notification goes: an account, a window in it ('' for the server's
/// home, '~games' for the games page), and optionally a message to scroll to or a call.
class NotifTarget {
  const NotifTarget({required this.account, this.buffer = '', this.msgid, this.callId});

  final String account;
  final String buffer;
  final String? msgid;
  final int? callId;

  /// The payload carried by the notification. `action` is set only on a button's own
  /// payload (Windows toasts give a button's arguments as the payload).
  String encode({String action = ''}) => jsonEncode({
        'v': 1,
        'a': account,
        if (buffer.isNotEmpty) 'b': buffer,
        if (msgid != null && msgid!.isNotEmpty) 'm': msgid,
        if (callId != null) 'c': callId,
        if (action.isNotEmpty) 'x': action,
      });

  @override
  bool operator ==(Object other) =>
      other is NotifTarget && other.account == account && other.buffer == buffer && other.msgid == msgid && other.callId == callId;

  @override
  int get hashCode => Object.hash(account, buffer, msgid, callId);

  @override
  String toString() => 'NotifTarget($account, $buffer, m=$msgid, c=$callId)';
}

/// A click: where to go and which button (`''` for the notification itself).
class NotifClick {
  const NotifClick(this.target, [this.action = '']);
  final NotifTarget target;

  /// '', 'answer' or 'decline'.
  final String action;

  bool get isCall => target.callId != null;
}

/// A notification to show.
class Notice {
  const Notice({
    required this.kind,
    required this.title,
    required this.body,
    required this.target,
    required this.tag,
    this.group,
    this.video = false,
    this.answerLabel = '',
    this.declineLabel = '',
  });

  final NotifKind kind;
  final String title;
  final String body;
  final NotifTarget target;

  /// A notification with the same tag replaces the earlier one (one per conversation,
  /// one per call); [NotificationRouter.callTag] closes a call's notification.
  final String tag;

  /// Notifications of one server are grouped together (Android summary, Windows header).
  final String? group;

  /// A video call (the answer button opens the camera too).
  final bool video;

  /// The words on a call's buttons; empty: no buttons.
  final String answerLabel;
  final String declineLabel;

  bool get isCall => kind == NotifKind.call;
  bool get hasActions => isCall && answerLabel.isNotEmpty && declineLabel.isNotEmpty;

  /// The payload of the notification itself.
  String get payload => target.encode();

  /// The payload of a button (Windows: the button's arguments).
  String actionPayload(String action) => target.encode(action: action);

  /// A number for platforms that tell notifications apart by number (Linux, Windows,
  /// Android): the same tag always gives the same number, so a notification replaces or
  /// closes the earlier one with its tag.
  int get id => NotificationRouter.idOf(tag);
}

/// What the platform shows. The app's notifier implements it; tests use a fake.
abstract class NoticeSink {
  Future<void> showNotice(Notice n);

  /// Removes the notification with this tag (a call that stopped ringing, a conversation
  /// that was opened).
  Future<void> closeNotice(String tag);

  /// Web: the tab's own ringing (a looping sound, the title and the icon flashing) while
  /// a call rings; elsewhere the app rings itself and this does nothing.
  void ringStart(String title, {bool sound = true});
  void ringStop();

  /// Web: the unread count in the tab's title and icon; elsewhere nothing.
  void setUnread(int n);
}

class NotificationRouter {
  const NotificationRouter();

  static const actions = {'answer', 'decline'};

  /// Should a system notification appear? Only when the person is not looking at the
  /// app, notifications are on and "do not disturb" is off. Calls ring through "do not
  /// disturb" only when the server rang (the server does not ring a person on dnd).
  static bool shouldShow({required bool notificationsEnabled, required bool appActive, required bool dnd, NotifKind kind = NotifKind.message}) {
    if (!notificationsEnabled || appActive) return false;
    if (dnd && kind != NotifKind.call) return false;
    return true;
  }

  /// The tag of a conversation's notifications.
  static String convTag(String account, String buffer) => 'm:$account:${buffer.toLowerCase()}';

  /// The tag of a call's notification (ringing, then missed).
  static String callTag(String account, int id) => 'c:$account:$id';

  static String groupOf(String account) => 'magnup:$account';

  /// FNV-1a over the tag, 31 bits, never 0.
  static int idOf(String tag) {
    var h = 0x811c9dc5;
    for (final u in utf8.encode(tag)) {
      h ^= u;
      h = (h * 0x01000193) & 0xffffffff;
    }
    final id = h & 0x7fffffff;
    return id == 0 ? 1 : id;
  }

  /// A message, mention, thread reply or private message.
  Notice message({
    required String account,
    required String buffer,
    required String title,
    required String body,
    String? msgid,
    NotifKind kind = NotifKind.message,
  }) =>
      Notice(
        kind: kind,
        title: title,
        body: body,
        target: NotifTarget(account: account, buffer: buffer, msgid: msgid),
        tag: convTag(account, buffer),
        group: groupOf(account),
      );

  /// A ringing call. `title` is "X is calling", `body` the kind of call.
  Notice call({
    required String account,
    required int id,
    required String peer,
    required String title,
    required String body,
    required bool video,
    required String answerLabel,
    required String declineLabel,
  }) =>
      Notice(
        kind: NotifKind.call,
        title: title,
        body: body,
        target: NotifTarget(account: account, buffer: peer, callId: id),
        tag: callTag(account, id),
        group: groupOf(account),
        video: video,
        answerLabel: answerLabel,
        declineLabel: declineLabel,
      );

  /// A call that rang here and was not answered: it replaces the ringing notification and
  /// a click opens the conversation with the caller.
  Notice missedCall({required String account, required int id, required String peer, required String title, required String body}) => Notice(
        kind: NotifKind.missedCall,
        title: title,
        body: body,
        target: NotifTarget(account: account, buffer: peer),
        tag: callTag(account, id),
        group: groupOf(account),
      );

  Notice other({required String account, required String buffer, required String title, required String body, NotifKind kind = NotifKind.other}) =>
      Notice(kind: kind, title: title, body: body, target: NotifTarget(account: account, buffer: buffer), tag: convTag(account, buffer), group: groupOf(account));

  /// A click from any platform: the payload (ours, or the "account\nbuffer" of notifications
  /// shown before 4.2.3 and still in the tray) and the button pressed, if any. Null for
  /// anything that is not ours.
  static NotifClick? parseClick(String? payload, [String? actionId]) {
    if (payload == null || payload.isEmpty) return null;
    var action = actionId != null && actions.contains(actionId) ? actionId : '';
    if (payload.startsWith('{')) {
      try {
        final j = jsonDecode(payload);
        if (j is! Map) return null;
        final a = j['a'];
        if (a is! String || a.isEmpty) return null;
        final b = j['b'] is String ? j['b'] as String : '';
        final m = j['m'] is String ? j['m'] as String : (j['m'] is num ? '${j['m']}' : null);
        final c = j['c'] is num ? (j['c'] as num).toInt() : (j['c'] is String ? int.tryParse(j['c'] as String) : null);
        final x = j['x'];
        if (action.isEmpty && x is String && actions.contains(x)) action = x;
        // A button only means something on a call.
        if (c == null) action = '';
        return NotifClick(NotifTarget(account: a, buffer: b, msgid: m, callId: c), action);
      } catch (_) {
        return null;
      }
    }
    // Before 4.2.3: "account\nbuffer".
    final parts = payload.split('\n');
    if (parts.length != 2 || parts[0].isEmpty) return null;
    return NotifClick(NotifTarget(account: parts[0], buffer: parts[1]));
  }
}
