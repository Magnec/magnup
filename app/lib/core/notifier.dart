// System notifications: D-Bus on Linux (no extra system libraries), notification
// channels on Android (karar 0040), toasts on Windows (karar 0058; while the app runs,
// also hidden in the tray; with the app closed the push gateway's WNS toasts appear).

import 'dart:io';
import 'dart:ui' show Color;

import 'package:flutter_local_notifications/flutter_local_notifications.dart';
import '../l10n/l10n.dart';

/// Android channel for messages; the FCM default channel points here too (manifest).
const androidMessagesChannel = 'magnup_messages';

/// Windows: the toast activator's CLSID; the same value is in pubspec.yaml
/// (msix_config → toast_activator → clsid), so a click on a toast reaches the app.
const windowsToastGuid = '580af74f-37a4-475e-8bf7-2c095badc366';

class Notifier {
  final _plugin = FlutterLocalNotificationsPlugin();
  bool _ready = false;
  int _nextId = 1;

  /// `onTap` receives the payload of a clicked notification.
  Future<void> init(void Function(String payload) onTap) async {
    if (!Platform.isLinux && !Platform.isAndroid && !Platform.isWindows) return;
    try {
      final ok = await _plugin
          .initialize(
            settings: notificationSettings,
            onDidReceiveNotificationResponse: (r) {
              final p = r.payload;
              if (p != null) onTap(p);
            },
          )
          .timeout(const Duration(seconds: 3));
      _ready = ok ?? false;
      if (Platform.isAndroid) {
        final a = _plugin.resolvePlatformSpecificImplementation<AndroidFlutterLocalNotificationsPlugin>();
        await a?.createNotificationChannel(messagesChannel);
        // Android 13+: ask once; the answer is remembered by the system.
        await a?.requestNotificationsPermission();
        // Opened by tapping a notification while the app was closed.
        final launch = await _plugin.getNotificationAppLaunchDetails();
        final p = launch?.notificationResponse?.payload;
        if (launch?.didNotificationLaunchApp == true && p != null) {
          Future.delayed(const Duration(milliseconds: 800), () => onTap(p));
        }
      }
    } catch (_) {
      _ready = false; // no notification service (e.g. a bare X session): stay silent
    }
  }

  Future<void> show({required String title, required String body, required String payload, String? group}) async {
    if (!_ready) return;
    try {
      await _plugin.show(
        id: _nextId++ & 0x7fffffff,
        title: title,
        // Linux notification daemons read the body as markup (links, images): other
        // people's message text must arrive as plain text.
        body: Platform.isLinux ? escapeNotificationMarkup(body) : body,
        notificationDetails: details(group),
        payload: payload,
      );
    } catch (_) {}
  }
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

/// `tag`: Android tells notifications apart by (tag, id); the background path passes the
/// account, so servers' message ids cannot replace each other's notifications.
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
