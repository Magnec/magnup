// System notifications: D-Bus on Linux (no extra system libraries), notification
// channels on Android (karar 0040), toasts on Windows (karar 0058; while the app runs,
// also hidden in the tray; with the app closed the push gateway's WNS toasts appear).
// What a notification says and where a click goes: notification_router.dart.

import 'dart:io';
import 'dart:ui' show Color;

import 'package:flutter_local_notifications/flutter_local_notifications.dart';
import '../l10n/l10n.dart';
import 'notification_router.dart';

/// Android channel for messages; the FCM default channel points here too (manifest).
const androidMessagesChannel = 'magnup_messages';

/// Windows: the toast activator's CLSID; the same value is in pubspec.yaml
/// (msix_config → toast_activator → clsid), so a click on a toast reaches the app.
const windowsToastGuid = '580af74f-37a4-475e-8bf7-2c095badc366';

/// Web only (notifier_web.dart).
class WebPushSubscription {
  const WebPushSubscription(this.endpoint, this.p256dh, this.auth);
  final String endpoint, p256dh, auth;
}

class Notifier implements NoticeSink {
  final _plugin = FlutterLocalNotificationsPlugin();
  bool _ready = false;

  // Web only: Web Push and calls clicked in the browser.
  void Function(Map<String, dynamic> call, String action, bool fromUrl)? onCallClick;
  bool get pushSupported => false;
  bool ringBlocked = false;
  Future<WebPushSubscription?> pushSubscribe(String account, String vapidKey) async => null;
  Future<void> pushUnsubscribe(String account) async {}

  /// Web only (the browser's permission); here the system decides.
  String get permission => 'granted';
  bool get supported => _ready;
  Future<String> requestPermission() async => permission;

  /// `onTap` receives the payload of a clicked notification and the button pressed
  /// (null for the notification itself).
  Future<void> init(void Function(String payload, String? action) onTap) async {
    if (!Platform.isLinux && !Platform.isAndroid && !Platform.isWindows) return;
    try {
      final ok = await _plugin
          .initialize(
            settings: notificationSettings,
            onDidReceiveNotificationResponse: (r) {
              final p = r.payload;
              if (p != null) onTap(p, r.actionId);
            },
          )
          .timeout(const Duration(seconds: 3));
      _ready = ok ?? false;
      if (Platform.isAndroid) {
        final a = _plugin.resolvePlatformSpecificImplementation<AndroidFlutterLocalNotificationsPlugin>();
        await a?.createNotificationChannel(messagesChannel);
        // Android 13+: ask once; the answer is remembered by the system.
        await a?.requestNotificationsPermission();
      }
      // Opened by clicking a notification while the app was closed (Android; Windows
      // toasts of this process). The app follows it once the accounts are loaded.
      if (Platform.isAndroid || Platform.isWindows) {
        final launch = await _plugin.getNotificationAppLaunchDetails();
        final p = launch?.notificationResponse?.payload;
        if (launch?.didNotificationLaunchApp == true && p != null && p.isNotEmpty) onTap(p, launch?.notificationResponse?.actionId);
      }
    } catch (_) {
      _ready = false; // no notification service (e.g. a bare X session): stay silent
    }
  }

  @override
  Future<void> showNotice(Notice n) async {
    if (!_ready) return;
    try {
      await _plugin.show(
        id: n.id,
        title: n.title,
        // Linux notification daemons read the body as markup (links, images): other
        // people's message text must arrive as plain text.
        body: Platform.isLinux ? escapeNotificationMarkup(n.body) : n.body,
        notificationDetails: noticeDetails(n),
        payload: n.payload,
      );
      if (Platform.isAndroid && n.group != null && !n.isCall) await _androidSummary(n.group!);
    } catch (_) {}
  }

  @override
  Future<void> closeNotice(String tag) async {
    if (!_ready) return;
    try {
      await _plugin.cancel(id: NotificationRouter.idOf(tag), tag: Platform.isAndroid ? tag : null);
    } catch (_) {}
  }

  /// Android: removes the notifications of a conversation that was just opened (also the
  /// ones the background fetch showed, which are numbered by message).
  Future<void> closeConversation(String account, String buffer) async {
    if (!_ready || !Platform.isAndroid) return closeNotice(NotificationRouter.convTag(account, buffer));
    try {
      final a = _plugin.resolvePlatformSpecificImplementation<AndroidFlutterLocalNotificationsPlugin>();
      final active = await a?.getActiveNotifications() ?? const <ActiveNotification>[];
      var left = 0;
      final group = NotificationRouter.groupOf(account);
      for (final x in active) {
        final c = NotificationRouter.parseClick(x.payload);
        final mine = c != null && c.target.account == account && c.target.buffer.toLowerCase() == buffer.toLowerCase() && !c.isCall;
        if (mine && x.id != null) {
          await _plugin.cancel(id: x.id!, tag: x.tag);
        } else if (x.groupKey == group && x.id != _summaryId(group)) {
          left++;
        }
      }
      // The group's summary goes with its last notification.
      if (left == 0) await _plugin.cancel(id: _summaryId(group), tag: group);
    } catch (_) {}
  }

  // The tab's own ringing and title: web only.
  @override
  void ringStart(String title, {bool sound = true}) {}
  @override
  void ringStop() {}
  @override
  void setUnread(int n) {}

  Future<void> _androidSummary(String group) => showAndroidSummary(_plugin, group);
}

int _summaryId(String group) => NotificationRouter.idOf('summary:$group');

/// Android: one summary per server, so a server's notifications fold into one group
/// (the background fetch uses it too). Its text is the server's name.
Future<void> showAndroidSummary(FlutterLocalNotificationsPlugin plugin, String group, {String? title}) async {
  try {
    await plugin.show(
      id: _summaryId(group),
      title: title,
      body: null,
      notificationDetails: NotificationDetails(
        android: AndroidNotificationDetails(
          androidMessagesChannel,
          l10n.notifChannelMessages,
          channelDescription: l10n.notifChannelMessagesDesc,
          importance: Importance.high,
          priority: Priority.high,
          category: AndroidNotificationCategory.message,
          color: const Color(0xFFFF6640),
          groupKey: group,
          setAsGroupSummary: true,
          groupAlertBehavior: GroupAlertBehavior.children,
          onlyAlertOnce: true,
          tag: group,
        ),
      ),
    );
  } catch (_) {}
}

/// The body as plain text for freedesktop notification markup.
String escapeNotificationMarkup(String s) =>
    s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;').replaceAll("'", '&#39;');

final notificationSettings = InitializationSettings(
  linux: LinuxInitializationSettings(defaultActionName: l10n.commonOpen, defaultIcon: ThemeLinuxIcon('magnup')),
  android: const AndroidInitializationSettings('ic_stat_magnup'),
  // With the MSIX package identity Windows takes the name and icon from the package.
  windows: const WindowsInitializationSettings(appName: 'Magnup', appUserModelId: 'Magnec.Magnup', guid: windowsToastGuid, groupName: 'Magnup'),
);

AndroidNotificationChannel get messagesChannel => AndroidNotificationChannel(
  androidMessagesChannel,
  l10n.notifChannelMessages,
  description: l10n.notifChannelMessagesDesc,
  importance: Importance.high,
);

/// How a [Notice] looks on each platform. Calls (shown here only on Linux and Windows:
/// Android rings with its own full-screen call notification) carry Answer / Decline.
NotificationDetails noticeDetails(Notice n) {
  final call = n.hasActions;
  return NotificationDetails(
    linux: LinuxNotificationDetails(
      category: call ? LinuxNotificationCategory.im : LinuxNotificationCategory.imReceived,
      urgency: call ? LinuxNotificationUrgency.critical : null,
      // A ringing call stays until it is answered, declined or over (the app closes it).
      timeout: call ? const LinuxNotificationTimeout.expiresNever() : const LinuxNotificationTimeout.systemDefault(),
      actions: call
          ? [
              LinuxNotificationAction(key: 'answer', label: n.answerLabel),
              LinuxNotificationAction(key: 'decline', label: n.declineLabel),
            ]
          : const [],
    ),
    windows: WindowsNotificationDetails(
      scenario: call ? WindowsNotificationScenario.incomingCall : null,
      duration: call ? WindowsNotificationDuration.long : null,
      actions: call
          ? [
              WindowsAction(content: n.answerLabel, arguments: n.actionPayload('answer'), buttonStyle: WindowsButtonStyle.success),
              WindowsAction(content: n.declineLabel, arguments: n.actionPayload('decline'), buttonStyle: WindowsButtonStyle.critical),
            ]
          : const [],
    ),
    android: AndroidNotificationDetails(
      androidMessagesChannel,
      l10n.notifChannelMessages,
      channelDescription: l10n.notifChannelMessagesDesc,
      importance: Importance.high,
      priority: Priority.high,
      category: n.kind == NotifKind.missedCall ? AndroidNotificationCategory.missedCall : AndroidNotificationCategory.message,
      color: const Color(0xFFFF6640),
      groupKey: n.group,
      tag: n.tag,
    ),
  );
}

/// The background fetch's notifications (Android, app closed): `tag` tells them apart by
/// (tag, id), so servers' message ids cannot replace each other's notifications.
NotificationDetails details(String? group, {String? tag}) => NotificationDetails(
      linux: const LinuxNotificationDetails(category: LinuxNotificationCategory.imReceived),
      windows: const WindowsNotificationDetails(),
      android: AndroidNotificationDetails(
        androidMessagesChannel,
        l10n.notifChannelMessages,
        channelDescription: l10n.notifChannelMessagesDesc,
        importance: Importance.high,
        priority: Priority.high,
        category: AndroidNotificationCategory.message,
        color: const Color(0xFFFF6640),
        groupKey: group,
        tag: tag,
      ),
    );
