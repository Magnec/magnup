import 'dart:async';
import 'dart:io' show Platform;

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/core/notification_router.dart';

/// What the app asked the platform to show, close and ring (docs/BILDIRIMLER-4-2-3.md).
class FakeSink implements NoticeSink {
  final shown = <Notice>[];
  final closed = <String>[];
  final rings = <String>[];
  int ringStops = 0;
  int unread = -1;

  @override
  Future<void> showNotice(Notice n) async => shown.add(n);
  @override
  Future<void> closeNotice(String tag) async => closed.add(tag);
  @override
  void ringStart(String title, {bool sound = true}) => rings.add(title);
  @override
  void ringStop() => ringStops++;
  @override
  void setUnread(int n) => unread = n;
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const router = NotificationRouter();

  group('NotificationRouter', () {
    test('a target survives its payload, with and without a button', () {
      const t = NotifTarget(account: 'acc-1', buffer: '#genel', msgid: '42');
      final c = NotificationRouter.parseClick(t.encode())!;
      expect(c.target, t);
      expect(c.action, '');
      const call = NotifTarget(account: 'a', buffer: 'ece', callId: 7);
      final a = NotificationRouter.parseClick(call.encode(action: 'answer'))!;
      expect(a.target, call);
      expect(a.action, 'answer');
      expect(a.isCall, isTrue);
      // Linux gives the button separately from the payload.
      expect(NotificationRouter.parseClick(call.encode(), 'decline')!.action, 'decline');
      // Windows gives the button's arguments as both payload and action id.
      final w = call.encode(action: 'decline');
      expect(NotificationRouter.parseClick(w, w)!.action, 'decline');
    });

    test('buttons mean nothing on a message, unknown buttons are dropped', () {
      const t = NotifTarget(account: 'a', buffer: '#x');
      expect(NotificationRouter.parseClick(t.encode(), 'answer')!.action, '');
      expect(NotificationRouter.parseClick(const NotifTarget(account: 'a', callId: 1).encode(), 'reply')!.action, '');
    });

    test('notifications shown before 4.2.3 still open their conversation', () {
      final c = NotificationRouter.parseClick('acc\nece')!;
      expect(c.target, const NotifTarget(account: 'acc', buffer: 'ece'));
      expect(NotificationRouter.parseClick('acc\n~games')!.target.buffer, '~games');
    });

    test('anything else is not ours', () {
      for (final p in [null, '', 'x', '{"b":"#x"}', '{bad json', '[1,2]', 'a\nb\nc']) {
        expect(NotificationRouter.parseClick(p), isNull, reason: '$p');
      }
    });

    test('ids are stable per tag and positive', () {
      final a = NotificationRouter.idOf(NotificationRouter.callTag('a', 7));
      expect(a, NotificationRouter.idOf('c:a:7'));
      expect(a, isNot(NotificationRouter.idOf('c:a:8')));
      for (final t in ['', 'x', 'm:a:#genel', 'çok uzun bir etiket ' * 20]) {
        final id = NotificationRouter.idOf(t);
        expect(id, greaterThan(0));
        expect(id, lessThanOrEqualTo(0x7fffffff));
      }
    });

    test('when a system notification appears', () {
      bool show({bool on = true, bool active = false, bool dnd = false, NotifKind kind = NotifKind.message}) =>
          NotificationRouter.shouldShow(notificationsEnabled: on, appActive: active, dnd: dnd, kind: kind);
      expect(show(), isTrue);
      expect(show(active: true), isFalse, reason: 'looking at the app');
      expect(show(on: false), isFalse, reason: 'turned off');
      expect(show(dnd: true), isFalse, reason: 'do not disturb');
      expect(show(dnd: true, kind: NotifKind.call), isTrue, reason: 'a call the server rang');
      expect(show(active: true, kind: NotifKind.call), isFalse, reason: 'the ringing card is on screen');
    });

    test('one tag per conversation (case-insensitive) and per call', () {
      final m1 = router.message(account: 'a', buffer: '#Genel', title: 't', body: 'b', msgid: '1');
      final m2 = router.message(account: 'a', buffer: '#genel', title: 't', body: 'b', msgid: '2');
      expect(m1.tag, m2.tag);
      expect(m1.group, NotificationRouter.groupOf('a'));
      final c = router.call(account: 'a', id: 3, peer: 'ece', title: 'ece is calling', body: 'Voice call', video: false, answerLabel: 'Answer', declineLabel: 'Decline');
      expect(c.hasActions, isTrue);
      expect(c.tag, NotificationRouter.callTag('a', 3));
      final missed = router.missedCall(account: 'a', id: 3, peer: 'ece', title: 'Missed call', body: '');
      expect(missed.tag, c.tag, reason: 'the missed call replaces the ringing one');
      expect(missed.hasActions, isFalse);
      expect(NotificationRouter.parseClick(missed.payload)!.isCall, isFalse, reason: 'a click opens the conversation');
      expect(NotificationRouter.parseClick(c.actionPayload('answer'))!.action, 'answer');
    });
  });

  group('AppState and notifications', () {
    late List<(String, Map<String, dynamic>)> sent;

    (AppState, AccountSession, FakeSink) fakeApp() {
      final app = AppState()..soundEnabled = false;
      final sink = FakeSink();
      app.debugNoticeSink = sink;
      final s = AccountSession(AccountInfo(
        id: 'a',
        name: 'one.example',
        autoconnect: false,
        settings: ServerSettings(host: 'one.example', nick: 'deniz'),
        magnup: MagnupSettings(server: 'https://one.example', username: 'deniz'),
      ))
        ..nick = 'deniz'
        ..state = ConnState.connected;
      app.sessions['a'] = s;
      app.ready = true;
      sent = [];
      app.debugCore = (cmd) {
        if (cmd['cmd'] == 'magnup_request') {
          final m = cmd['m'] as String;
          final p = (cmd['p'] as Map).cast<String, dynamic>();
          sent.add((m, p));
          final req = cmd['req'] as int;
          final r = switch (m) {
            'call.accept' => {'room': 'call:${p['id']}', 'video': false},
            'voice.join' => {'ice_servers': [], 'participants': [], 'trickle': false},
            _ => <String, dynamic>{},
          };
          Future<void>.delayed(Duration.zero, () => app.debugMagnupReply(s, req, r));
        }
        return {'ok': true};
      };
      return (app, s, sink);
    }

    void ring(AppState app, AccountSession s, int id, {bool video = false}) =>
        app.debugMagnupEvent(s, 'call.ringing', {'id': id, 'room': 'call:$id', 'from': 'ece', 'to': 'deniz', 'video': video});
    Future<void> settle() => Future<void>.delayed(const Duration(milliseconds: 50));

    test('a call in the background: a notification with Answer / Decline, gone when it stops ringing', () async {
      final (app, s, sink) = fakeApp();
      app.setActive(false);
      ring(app, s, 9, video: true);
      expect(sink.shown, hasLength(1));
      final n = sink.shown.single;
      expect(n.kind, NotifKind.call);
      expect(n.hasActions, isTrue);
      expect(n.video, isTrue);
      expect(n.tag, NotificationRouter.callTag('a', 9));
      expect(n.title, contains('ece'));
      app.debugMagnupEvent(s, 'call.state', {'id': 9, 'room': 'call:9', 'state': 'ended', 'reason': 'cancelled'});
      expect(sink.closed, contains(n.tag));
      // The missed call is said in its place, and a click opens the conversation.
      final missed = sink.shown.last;
      expect(missed.kind, isNot(NotifKind.call));
      expect(NotificationRouter.parseClick(missed.payload)!.target.buffer.toLowerCase(), 'ece');
    });

    test('no call notification while the app is in front (the ringing card shows)', () {
      final (app, s, sink) = fakeApp();
      app.setActive(true);
      ring(app, s, 3);
      expect(sink.shown, isEmpty);
    });

    test('coming back to the app while it rings closes the notification', () {
      final (app, s, sink) = fakeApp();
      app.setActive(false);
      ring(app, s, 4);
      app.setActive(true);
      expect(sink.closed, contains(NotificationRouter.callTag('a', 4)));
      expect(app.call?.state, 'ringing', reason: 'still ringing on the card');
    });

    test('answered on another device: the notification goes', () {
      final (app, s, sink) = fakeApp();
      app.setActive(false);
      ring(app, s, 5);
      app.debugMagnupEvent(s, 'call.state', {'id': 5, 'room': 'call:5', 'state': 'answered_elsewhere'});
      expect(sink.closed, contains(NotificationRouter.callTag('a', 5)));
      expect(app.call, isNull);
    });

    test('the notification\'s Answer button answers, Decline declines', () async {
      final (app, s, sink) = fakeApp();
      app.setActive(false);
      ring(app, s, 6);
      final n = sink.shown.single;
      await app.followNotification(NotificationRouter.parseClick(n.actionPayload('answer'))!);
      await settle();
      expect(sent.map((x) => x.$1), contains('call.accept'));
      expect(sink.closed, contains(n.tag));

      final (app2, s2, sink2) = fakeApp();
      app2.setActive(false);
      ring(app2, s2, 7);
      await app2.followNotification(NotificationRouter.parseClick(sink2.shown.single.payload, 'decline')!);
      await settle();
      expect(sent.map((x) => x.$1), contains('call.decline'));
      expect(app2.call, isNull);
    });

    test('a click on the call itself shows the ringing card; on a call that is over, the conversation', () async {
      final (app, s, sink) = fakeApp();
      app.setActive(false);
      ring(app, s, 8);
      final n = sink.shown.single;
      await app.followNotification(NotificationRouter.parseClick(n.payload)!);
      expect(app.call?.state, 'ringing', reason: 'not answered by a plain click');
      expect(sent.map((x) => x.$1), isNot(contains('call.accept')));
      app.debugMagnupEvent(s, 'call.state', {'id': 8, 'room': 'call:8', 'state': 'ended', 'reason': 'cancelled'});
      await app.followNotification(NotificationRouter.parseClick(n.payload)!);
      expect(app.selectedAccount, 'a');
      expect(app.selectedBuffer.toLowerCase(), 'ece');
      // A late Answer on a call that is over answers nothing.
      await app.followNotification(NotificationRouter.parseClick(n.actionPayload('answer'))!);
      await settle();
      expect(sent.map((x) => x.$1), isNot(contains('call.accept')));
    });

    test('a private message in the background: a notification that opens it at the message', () async {
      final (app, s, sink) = fakeApp();
      app.setActive(false);
      app.debugMagnupEvent(s, 'message.new', {
        'message': {'id': 31, 'target': '@deniz', 'from': 'ece', 'text': 'selam', 'ts': 1000},
      });
      expect(sink.shown, hasLength(1));
      final n = sink.shown.single;
      expect(n.kind, NotifKind.dm);
      expect(n.body, 'selam');
      final click = NotificationRouter.parseClick(n.payload)!;
      expect(click.target.msgid, '31');
      final buffer = click.target.buffer;
      expect(s.find(buffer), isNotNull);
      // The unread count goes to the tab (web).
      expect(app.attentionCount, 1);
      app.setActive(true);
      unawaited(app.followNotification(click));
      await settle();
      expect(app.selectedBuffer, buffer);
      expect(sink.closed, contains(NotificationRouter.convTag('a', buffer)), reason: 'read: its notification goes');
    });

    test('do not disturb and the switch keep messages out of the system', () {
      final (app, s, sink) = fakeApp();
      app.setActive(false);
      app.dnd = true;
      app.debugMagnupEvent(s, 'message.new', {
        'message': {'id': 1, 'target': '@deniz', 'from': 'ece', 'text': 'a', 'ts': 1},
      });
      app.dnd = false;
      app.notificationsEnabled = false;
      app.debugMagnupEvent(s, 'message.new', {
        'message': {'id': 2, 'target': '@deniz', 'from': 'ece', 'text': 'b', 'ts': 2},
      });
      expect(sink.shown, isEmpty);
    });

    test('a click from an old notification (account\\nbuffer) opens the conversation, creating it', () async {
      final (app, s, _) = fakeApp();
      await app.followNotification(NotificationRouter.parseClick('a\ncem')!);
      expect(app.selectedBuffer, 'cem');
      expect(s.find('cem'), isNotNull);
      await app.followNotification(NotificationRouter.parseClick('a\n~games')!);
      expect(app.selectedBuffer, '~games');
    });

    test('Linux: a click brings the window to the front over the "magnup/linux" channel', () async {
      final calls = <String>[];
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('magnup/linux'), (c) async {
        calls.add(c.method);
        return null;
      });
      final (app, _, _) = fakeApp();
      await app.followNotification(NotificationRouter.parseClick('a\ncem')!);
      expect(calls, ['present']);
      // Declining a call from its notification needs no window.
      await app.followNotification(const NotifClick(NotifTarget(account: 'a', buffer: 'ece', callId: 99), 'decline'));
      expect(calls, ['present']);
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('magnup/linux'), null);
    }, skip: Platform.isLinux ? false : 'Linux only');
  });
}
