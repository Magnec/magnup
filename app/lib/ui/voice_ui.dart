// Voice rooms: the room in the channel list with who is in it, the bar that shows
// while you are connected, and the panel at the top of a voice room's window.

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

import '../core/app_state.dart';
import '../l10n/l10n.dart';
import '../core/guest.dart';
import '../core/models.dart';
import '../core/plat/plat.dart' as plat;
import '../core/voice.dart';
import '../core/voice_signal.dart' show routeBluetooth, routeEarpiece, routeSpeaker, routeWired;
import 'games_ui.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';

/// A voice room in the channel list, with its participants underneath.
class VoiceRoomTile extends StatelessWidget {
  const VoiceRoomTile({super.key, required this.session, required this.buffer, required this.selected, required this.onOpen});

  final AccountSession session;
  final Buffer buffer;
  final bool selected;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final v = app.voice;
    final parts = v.participants(session.info.id, buffer.name);
    final here = v.inRoom(session.info.id, buffer.name);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1),
        child: Material(
          color: selected ? MagnupColors.accent.withValues(alpha: 0.16) : Colors.transparent,
          borderRadius: BorderRadius.circular(8),
          child: InkWell(
            borderRadius: BorderRadius.circular(8),
            onTap: onOpen,
            onDoubleTap: () {
              onOpen();
              if (!here) v.join(session.info.id, buffer.name);
            },
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
              child: Row(children: [
                Icon(Icons.volume_up_rounded, size: 18, color: here ? MagnupColors.online : (selected ? MagnupColors.accent : MagnupColors.muted)),
                const SizedBox(width: 12),
                Expanded(
                  child: Text(
                    buffer.name.substring(1),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(fontSize: 14, fontWeight: selected || here ? FontWeight.w700 : FontWeight.w400),
                  ),
                ),
                if (buffer.unread > 0 && !selected)
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 1),
                    decoration: BoxDecoration(color: MagnupColors.text.withValues(alpha: 0.16), borderRadius: BorderRadius.circular(10)),
                    child: Text('${buffer.unread}', style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w700)),
                  )
                else if (parts.isNotEmpty)
                  Text('${parts.length}', style: TextStyle(fontSize: 13, color: MagnupColors.online)),
              ]),
            ),
          ),
        ),
      ),
      for (final p in parts) _ParticipantRow(p: p),
    ]);
  }
}

class _ParticipantRow extends StatelessWidget {
  const _ParticipantRow({required this.p});
  final Map<String, dynamic> p;

  @override
  Widget build(BuildContext context) {
    final user = p['user'] as String? ?? '';
    final speaking = p['speaking'] == true;
    final muted = p['muted'] == true;
    return Padding(
      padding: const EdgeInsets.fromLTRB(40, 2, 16, 2),
      child: Row(children: [
        _SpeakingRing(speaking: speaking, child: NickAvatar(nick: user, size: 22)),
        const SizedBox(width: 9),
        Expanded(
          child: Text(shownNameTagged(user),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 13, color: speaking ? MagnupColors.text : MagnupColors.muted)),
        ),
        if (p['screen'] == true) ...[Icon(Icons.screen_share_rounded, size: 14, color: MagnupColors.online), const SizedBox(width: 4)],
        if (p['camera'] == true) ...[Icon(Icons.videocam_rounded, size: 14, color: MagnupColors.online), const SizedBox(width: 4)],
        if (muted) ...[Icon(Icons.mic_off_rounded, size: 14, color: MagnupColors.danger), const SizedBox(width: 4)],
        PeerQualityIcon(user: user, quality: p['quality'] as String?, size: 14),
      ]),
    );
  }
}

/// A participant's connection quality as the server measures it (4.2, `voice.quality`):
/// signal bars in green / amber / red, with what it means. Nothing while unknown (older
/// servers, or the first seconds). One's own link has the detailed [QualityIcon].
class PeerQualityIcon extends StatelessWidget {
  const PeerQualityIcon({super.key, required this.user, required this.quality, this.size = 14});
  final String user;
  final String? quality;
  final double size;

  @override
  Widget build(BuildContext context) {
    final (icon, color, text) = switch (quality) {
      'good' => (Icons.signal_cellular_alt_rounded, MagnupColors.online, l10n.voicePeerQualityGood(user)),
      'medium' => (Icons.signal_cellular_alt_2_bar_rounded, MagnupColors.warning, l10n.voicePeerQualityFair(user)),
      'poor' => (Icons.signal_cellular_alt_1_bar_rounded, MagnupColors.danger, l10n.voicePeerQualityPoor(user)),
      _ => (null, null, ''),
    };
    if (icon == null) return const SizedBox.shrink();
    return Tooltip(message: text, child: Semantics(label: text, child: Icon(icon, size: size, color: color)));
  }
}

class _SpeakingRing extends StatelessWidget {
  const _SpeakingRing({required this.speaking, required this.child});
  final bool speaking;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return AnimatedContainer(
      duration: const Duration(milliseconds: 120),
      padding: const EdgeInsets.all(2),
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        border: Border.all(color: speaking ? MagnupColors.online : Colors.transparent, width: 2),
      ),
      child: child,
    );
  }
}

/// Shown above the server footer while connected to a voice room.
class VoiceBar extends StatelessWidget {
  const VoiceBar({super.key});

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final v = app.voice;
    if (!v.active && v.error == null) return const SizedBox.shrink();
    final server = app.sessions[v.accountId]?.info.name ?? '';
    final ringing = v.inCall && app.call?.state == 'ringing';
    final (label, color) = switch (v.status) {
      _ when v.reconnecting => (l10n.voiceReconnecting, MagnupColors.warning),
      _ when ringing => (l10n.voiceRinging, MagnupColors.warning),
      'connected' => (l10n.voiceConnected, MagnupColors.online),
      'connecting' => (l10n.voiceConnecting, MagnupColors.warning),
      _ => (l10n.voiceFailed, MagnupColors.danger),
    };
    return Container(
      decoration: BoxDecoration(border: Border(top: BorderSide(color: MagnupColors.border))),
      padding: const EdgeInsets.fromLTRB(14, 8, 8, 8),
      child: Row(children: [
        if (v.status == 'connected' && !v.reconnecting)
          QualityIcon(quality: v.quality, onTap: () => showVoiceQuality(context))
        else
          Icon(Icons.graphic_eq_rounded, size: 18, color: color),
        const SizedBox(width: 8),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(label, style: TextStyle(fontSize: 13, fontWeight: FontWeight.w700, color: color)),
            Text(
              v.active
                  ? (v.held
                      ? l10n.voiceOnHold
                      : v.callProblem.isNotEmpty
                          ? callProblemText(v.callProblem)
                          : (v.inCall ? l10n.voiceCallWith(app.personName(v.callPeer ?? ''), server) : '${v.room} · $server'))
                  : (v.error ?? ''),
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 11.5, color: MagnupColors.muted),
            ),
          ]),
        ),
        if (v.active) ...[
          _VoiceButton(
            icon: v.muted ? Icons.mic_off_rounded : Icons.mic_rounded,
            tooltip: v.muted ? l10n.voiceUnmute : l10n.voiceMute,
            danger: v.muted,
            onTap: v.toggleMute,
          ),
          _VoiceButton(
            icon: v.deafened ? Icons.headset_off_rounded : Icons.headset_rounded,
            tooltip: v.deafened ? l10n.voiceUndeafen : l10n.voiceDeafen,
            danger: v.deafened,
            onTap: v.toggleDeafen,
          ),
          if (!v.inCall && app.sessions[v.accountId]?.isMagnup == true && app.sessions[v.accountId]?.guest == null)
            _VoiceButton(
              icon: Icons.sports_esports_outlined,
              tooltip: l10n.voiceStartGame,
              onTap: () => showCreateTable(context, v.accountId!, place: v.room),
            ),
          _VoiceButton(icon: Icons.call_end_rounded, tooltip: v.inCall ? l10n.voiceEndCall : l10n.voiceLeave, danger: true, onTap: v.inCall ? app.hangUp : v.leave),
        ] else
          _VoiceButton(
            icon: Icons.close,
            tooltip: l10n.commonClose,
            onTap: () {
              v.error = null;
              app.changed();
            },
          ),
      ]),
    );
  }
}

/// Signal bars for the call; tap for details.
class QualityIcon extends StatelessWidget {
  const QualityIcon({super.key, required this.quality, this.onTap, this.size = 18, this.tap});

  /// The area a finger can hit, when it is larger than the bars (phones).
  final double? tap;
  final VoiceQuality quality;
  final VoidCallback? onTap;
  final double size;

  @override
  Widget build(BuildContext context) {
    final level = quality.level;
    final color = switch (level) {
      3 => MagnupColors.online,
      2 => MagnupColors.warning,
      1 => MagnupColors.danger,
      _ => MagnupColors.muted,
    };
    final tip = quality.rttMs == null ? l10n.voiceQualityMeasuring : l10n.voiceQualityTip(quality.rttMs!, quality.routeLabel);
    return Tooltip(
      message: tip,
      child: InkWell(
        borderRadius: BorderRadius.circular(6),
        onTap: onTap,
        child: SizedBox(
          width: tap ?? size + 4,
          height: tap ?? size + 4,
          child: Center(child: SizedBox(height: size + 4, child: Row(mainAxisSize: MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.end, children: [
            for (var i = 0; i < 3; i++)
              Container(
                width: size / 6,
                height: size * (0.4 + i * 0.3),
                margin: EdgeInsets.only(left: i == 0 ? 0 : size / 12, bottom: 2),
                decoration: BoxDecoration(color: i < level ? color : (_OnStage.of(context) ? Colors.white.withValues(alpha: 0.3) : MagnupColors.border), borderRadius: BorderRadius.circular(1)),
              ),
          ]))),
        ),
      ),
    );
  }
}

/// The call's connection in plain words: how media travels, delay, loss, speed, and
/// whose picture arrives. Updates while open.
Future<void> showVoiceQuality(BuildContext context) {
  return showDialog<void>(
    context: context,
    builder: (ctx) {
      final app = AppScope.of(ctx);
      return ListenableBuilder(
        listenable: app,
        builder: (ctx, _) {
          final q = app.voice.quality;
          Widget row(IconData i, String k, String v, [Color? c]) => Padding(
                padding: const EdgeInsets.symmetric(vertical: 6),
                child: Row(children: [
                  Icon(i, size: 18, color: MagnupColors.muted),
                  const SizedBox(width: 10),
                  Expanded(child: Text(k)),
                  Text(v, style: TextStyle(fontWeight: FontWeight.w600, color: c)),
                ]),
              );
          final verdict = switch (q.level) {
            3 => (l10n.voiceQualityGood, MagnupColors.online),
            2 => (l10n.voiceQualityFair, MagnupColors.warning),
            1 => (l10n.voiceQualityPoor, MagnupColors.danger),
            _ => (l10n.voiceQualityMeasuringShort, MagnupColors.muted),
          };
          return AlertDialog(
            title: Row(children: [
              QualityIcon(quality: q, size: 20),
              const SizedBox(width: 10),
              Text(l10n.voiceQualityTitle(verdict.$1)),
            ]),
            content: SizedBox(
              width: 380,
              child: Column(mainAxisSize: MainAxisSize.min, children: [
                row(Icons.alt_route_rounded, l10n.voiceQualityRoute, q.routeLabel),
                row(Icons.timer_outlined, l10n.voiceQualityDelay, q.rttMs == null ? '—' : '${q.rttMs} ms', verdict.$2),
                row(Icons.broken_image_outlined, l10n.voiceQualityLoss, l10n.voiceQualityPercent((q.loss * 100).toStringAsFixed(1)), q.loss > 0.05 ? MagnupColors.danger : null),
                row(Icons.upload_rounded, l10n.voiceQualityUp, l10n.voiceQualityKbps(q.upKbps)),
                row(Icons.download_rounded, l10n.voiceQualityDown, l10n.voiceQualityKbps(q.downKbps)),
                if (q.videoFps.isNotEmpty) ...[
                  const Divider(height: 20),
                  for (final e in q.videoFps.entries)
                    row(Icons.videocam_outlined, l10n.voiceQualityVideoOf(e.key), e.value > 0 ? l10n.voiceQualityFps(e.value) : l10n.voiceQualityNoVideo, e.value > 0 ? null : MagnupColors.danger),
                ],
                if (q.route.startsWith('relay'))
                  Padding(
                    padding: const EdgeInsets.only(top: 10),
                    child: Text(
                      l10n.voiceQualityRelayNote,
                      style: TextStyle(fontSize: 12.5, color: MagnupColors.muted),
                    ),
                  ),
              ]),
            ),
            actions: [
              TextButton(
                onPressed: () {
                  Navigator.pop(ctx);
                  unawaited(showVoiceDiagnostics(context));
                },
                child: Text(l10n.voiceDiagButton),
              ),
              TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonClose)),
            ],
          );
        },
      );
    },
  );
}

class _VoiceButton extends StatelessWidget {
  const _VoiceButton({required this.icon, required this.tooltip, required this.onTap, this.danger = false});
  final IconData icon;
  final String tooltip;
  final VoidCallback onTap;
  final bool danger;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: InkWell(
        borderRadius: BorderRadius.circular(8),
        onTap: onTap,
        child: SizedBox(width: 34, height: 34, child: Icon(icon, size: 19, color: danger ? MagnupColors.danger : MagnupColors.text)),
      ),
    );
  }
}

/// Top of a voice room's window: who is here, join / leave, and — once someone turns on
/// a camera or shares a screen — the video stage.
class VoiceRoomPanel extends StatelessWidget {
  const VoiceRoomPanel({super.key, required this.session, required this.buffer, this.callRoom});
  final AccountSession session;
  final Buffer buffer;

  /// Set for a one-to-one call shown in a private chat: the call's room.
  final String? callRoom;

  /// Pictures are only drawn for the room we are connected to.
  static bool stageActive(AppState app, AccountSession s, Buffer b) {
    final v = app.voice;
    if (!v.inRoom(s.info.id, b.name)) return false;
    return v.participants(s.info.id, b.name).any((p) => p['camera'] == true || p['screen'] == true);
  }

  /// A phone on its side: too low for the app's bars, a call and the chat together.
  static bool shortScreen(BuildContext context) {
    final z = MediaQuery.sizeOf(context);
    return z.height < 500 && z.width > z.height;
  }

  /// The open window has a call or pictures, and the phone is on its side: they take the
  /// whole screen (until "show chat", [AppState.voiceBeside]).
  static bool fillsScreen(BuildContext context, AppState app) {
    if (app.voiceBeside || !shortScreen(context)) return false;
    final s = app.current, b = app.currentBuffer;
    if (s == null || b == null || !s.isMagnup || app.selectedBuffer.startsWith('~')) return false;
    return callIn(app, s, b) || (b.voiceRoom && stageActive(app, s, b));
  }

  /// The running one-to-one call belongs to this private chat.
  static bool callIn(AppState app, AccountSession s, Buffer b) =>
      s.isMagnup &&
      !b.isChannel &&
      !b.isServer &&
      app.voice.inCall &&
      app.voice.accountId == s.info.id &&
      (app.voice.callPeer ?? '').toLowerCase() == b.name.toLowerCase();

  /// Someone in the room shares a screen.
  static bool screenShared(AppState app, AccountSession s, Buffer b) =>
      app.voice.inRoom(s.info.id, b.name) && app.voice.participants(s.info.id, b.name).any((p) => p['screen'] == true);

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final v = app.voice;
    final roomName = callRoom ?? buffer.name;
    final parts = v.participants(session.info.id, roomName);
    final here = v.inRoom(session.info.id, roomName);
    final stage = callRoom != null || stageActive(app, session, buffer);
    final controls = _RoomControls(session: session, buffer: buffer, here: here, stage: stage, call: callRoom != null);
    final short = shortScreen(context);
    if (stage && short && app.voiceBeside) {
      // The chat was asked for: only the buttons stay.
      return Container(
        color: const Color(0xFF090D18),
        padding: const EdgeInsets.symmetric(vertical: 4, horizontal: 8),
        alignment: Alignment.center,
        child: _OnStage(child: controls),
      );
    }
    if (stage) {
      if (callRoom != null && parts.length < 2) {
        // The other person is still connecting: show them anyway.
        final peer = v.callPeer ?? buffer.name;
        final me = session.nick ?? '';
        final shown = [
          ...parts,
          if (!parts.any((p) => (p['user'] as String?)?.toLowerCase() == peer.toLowerCase())) {'user': peer, 'connecting': true},
          if (!parts.any((p) => (p['user'] as String?)?.toLowerCase() == me.toLowerCase())) {'user': me},
        ];
        return _stageBox(shown, controls);
      }
      return _stageBox(parts, controls);
    }
    // From the window: the page's scaffold has already taken the keyboard off MediaQuery.
    final keyboard = View.of(context).viewInsets.bottom;
    // Many people scroll inside the panel: the buttons and the messages stay in sight.
    final people = ConstrainedBox(
      constraints: BoxConstraints(maxHeight: short || keyboard > 0 ? 88 : math.max(96, MediaQuery.sizeOf(context).height * 0.3)),
      child: SingleChildScrollView(
        child: parts.isEmpty ? Text(l10n.voiceRoomEmpty, style: TextStyle(color: MagnupColors.muted)) : _peopleView(context, parts, roomName),
      ),
    );
    return Container(
      margin: const EdgeInsets.fromLTRB(10, 10, 10, 0),
      padding: short ? const EdgeInsets.symmetric(horizontal: 12, vertical: 8) : const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(16),
        border: Border.all(color: here ? MagnupColors.online.withValues(alpha: 0.5) : MagnupColors.border),
      ),
      child: LayoutBuilder(builder: (context, box) {
        // Typing on a phone: the buttons only.
        if (keyboard > 0 && box.maxWidth < 560) return SizedBox(width: double.infinity, child: Center(child: controls));
        // Side by side only where the names keep some room beside the buttons.
        if (box.maxWidth >= 560 || (short && box.maxWidth >= 400)) {
          return Row(children: [
            Expanded(child: people),
            const SizedBox(width: 12),
            if (short) ConstrainedBox(constraints: BoxConstraints(maxWidth: box.maxWidth * 0.62), child: controls) else controls,
          ]);
        }
        return Column(mainAxisSize: MainAxisSize.min, children: [
          people,
          const SizedBox(height: 14),
          SizedBox(width: double.infinity, child: Center(child: controls)),
        ]);
      }),
    );
  }

  Widget _peopleView(BuildContext context, List<Map<String, dynamic>> parts, String roomName) {
    return _partsView(context, parts, (p) => GestureDetector(
                    onTap: () => showParticipantMenu(context, session, buffer, roomName, p),
                    onSecondaryTap: () => showParticipantMenu(context, session, buffer, roomName, p),
                    child: Column(mainAxisSize: MainAxisSize.min, children: [
                      Stack(clipBehavior: Clip.none, children: [
                        _SpeakingRing(speaking: p['speaking'] == true, child: NickAvatar(nick: AppScope.of(context).personName(p['user'] as String? ?? ''), size: 46, accountId: session.info.id, stranger: '${p['user']}'.startsWith('visitor~'))),
                        if (p['muted'] == true)
                          Positioned(
                            right: -2,
                            bottom: -2,
                            child: Container(
                              padding: const EdgeInsets.all(3),
                              decoration: BoxDecoration(color: MagnupColors.panel, shape: BoxShape.circle),
                              child: Icon(Icons.mic_off_rounded, size: 13, color: MagnupColors.danger),
                            ),
                          ),
                        if (p['quality'] == 'medium' || p['quality'] == 'poor')
                          Positioned(
                            right: -2,
                            top: -2,
                            child: Container(
                              padding: const EdgeInsets.all(3),
                              decoration: BoxDecoration(color: MagnupColors.panel, shape: BoxShape.circle),
                              child: PeerQualityIcon(user: p['user'] as String? ?? '', quality: p['quality'] as String?, size: 13),
                            ),
                          ),
                        if (p['camera'] == true || p['screen'] == true)
                          Positioned(
                            left: -2,
                            bottom: -2,
                            child: Container(
                              padding: const EdgeInsets.all(3),
                              decoration: BoxDecoration(color: MagnupColors.panel, shape: BoxShape.circle),
                              child: Icon(p['screen'] == true ? Icons.screen_share_rounded : Icons.videocam_rounded, size: 13, color: MagnupColors.online),
                            ),
                          ),
                      ]),
                      const SizedBox(height: 5),
                      Row(mainAxisSize: MainAxisSize.min, children: [
                        if (p['hand'] == true) ...[Icon(Icons.back_hand, size: 13, color: MagnupColors.warning), const SizedBox(width: 3)],
                        ConstrainedBox(
                          constraints: const BoxConstraints(maxWidth: 84),
                          child: Text(AppScope.of(context).personName(p['user'] as String? ?? ''), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12.5)),
                        ),
                      ]),
                    ]),
                  ));
  }

}

/// Everyone in a plain voice room; on a stage, speakers above and listeners below.
Widget _partsView(BuildContext context, List<Map<String, dynamic>> parts, Widget Function(Map<String, dynamic>) item) {
  final stage = parts.any((p) => p.containsKey('speaker')) && parts.any((p) => p['speaker'] == false);
  if (!stage) return Wrap(spacing: 18, runSpacing: 10, children: [for (final p in parts) item(p)]);
  final speakers = parts.where((p) => p['speaker'] == true).toList();
  final audience = parts.where((p) => p['speaker'] != true).toList()..sort((a, b) => (b['hand'] == true ? 1 : 0).compareTo(a['hand'] == true ? 1 : 0));
  Widget heading(String t) => Padding(
        padding: const EdgeInsets.only(bottom: 8, top: 4),
        child: Text(t, style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted)),
      );
  return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
    heading(l10n.voiceOnStage(speakers.length)),
    Wrap(spacing: 18, runSpacing: 10, children: [for (final p in speakers) item(p)]),
    const SizedBox(height: 12),
    heading(l10n.voiceAudience(audience.length, audience.where((p) => p['hand'] == true).length)),
    Wrap(spacing: 14, runSpacing: 8, children: [for (final p in audience) Transform.scale(scale: 0.85, child: item(p))]),
  ]);
}

Widget _stageBox(List<Map<String, dynamic>> parts, Widget controls) {
  return Builder(builder: (context) => _stageBoxIn(context, parts, controls));
}

Widget _stageBoxIn(BuildContext context, List<Map<String, dynamic>> parts, Widget controls) {
  final phone = MediaQuery.sizeOf(context).width < 600;
  return Container(
    margin: phone ? const EdgeInsets.fromLTRB(6, 6, 6, 0) : const EdgeInsets.fromLTRB(12, 10, 12, 0),
    padding: phone ? const EdgeInsets.fromLTRB(6, 6, 6, 8) : const EdgeInsets.fromLTRB(10, 10, 10, 10),
    decoration: BoxDecoration(
      color: const Color(0xFF090D18),
      borderRadius: BorderRadius.circular(14),
      border: Border.all(color: MagnupColors.online.withValues(alpha: 0.35)),
    ),
    child: Column(children: [
      Expanded(
        child: Stack(children: [
          Positioned.fill(child: _Stage(parts: parts)),
          const Positioned(top: 8, left: 0, right: 0, child: Center(child: ReconnectingChip())),
        ]),
      ),
      SizedBox(height: VoiceRoomPanel.shortScreen(context) ? 6 : 10),
      _OnStage(child: controls),
    ]),
  );
}

/// 4.2.3: the call screen's words for [VoiceController.callProblem].
String callProblemText(String problem) => switch (problem) {
      'dtls' => l10n.voiceLinkDtls,
      'direction' => l10n.voiceLinkDirection,
      'server' => l10n.voiceLinkServer,
      'incoming' => l10n.voiceLinkIncoming,
      'silent' => l10n.voiceMicSilent,
      _ => l10n.voiceMicNoSend,
    };

/// 4.2.3: the connection diagnostics (docs/SES-SORUNU-4-2-3.md "Tanılama"): what the call's
/// statistics, the server and the app say, refreshed every second, and a button that copies
/// it all as plain text.
Future<void> showVoiceDiagnostics(BuildContext context) => showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      builder: (_) => const _DiagnosticsSheet(),
    );

class _DiagnosticsSheet extends StatefulWidget {
  const _DiagnosticsSheet();

  @override
  State<_DiagnosticsSheet> createState() => _DiagnosticsSheetState();
}

class _DiagnosticsSheetState extends State<_DiagnosticsSheet> {
  VoiceDiagnostics? _d;
  Timer? _timer, _copiedTimer;
  bool _busy = false, _copied = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _refresh());
    _timer = Timer.periodic(const Duration(seconds: 1), (_) => _refresh());
  }

  @override
  void dispose() {
    _timer?.cancel();
    _copiedTimer?.cancel();
    super.dispose();
  }

  Future<void> _refresh() async {
    if (_busy || !mounted) return;
    _busy = true;
    try {
      final d = await AppScope.of(context).voice.diagnostics();
      if (mounted) setState(() => _d = d);
    } catch (_) {
      // Diagnostics are best effort; the next second tries again.
    } finally {
      _busy = false;
    }
  }

  Future<void> _copy() async {
    final d = _d;
    if (d == null) return;
    await Clipboard.setData(ClipboardData(text: d.text));
    if (!mounted) return;
    setState(() => _copied = true);
    _copiedTimer?.cancel();
    _copiedTimer = Timer(const Duration(seconds: 2), () {
      if (mounted) setState(() => _copied = false);
    });
  }

  @override
  Widget build(BuildContext context) {
    final d = _d;
    final small = TextStyle(fontSize: 12.5, color: MagnupColors.muted);
    final server = d?.server;
    final serverLines = <String>[
      if (d?.serverSupported == false)
        l10n.voiceDiagServerOld
      else if (server == null)
        l10n.voiceDiagServerAsking
      else if (!server.peer)
        l10n.voiceDiagServerNoPeer
      else ...[
        l10n.voiceDiagServerGot(server.audioFromYou, server.videoFromYou),
        l10n.voiceDiagServerSent(server.audioToYou, server.videoToYou),
      ],
    ];
    final problem = d?.problem ?? '';
    final height = MediaQuery.sizeOf(context).height * 0.88;
    return SizedBox(
      height: height,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 14, 16, 12),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Row(children: [
            Icon(Icons.troubleshoot_rounded, size: 20, color: MagnupColors.text),
            const SizedBox(width: 10),
            Expanded(
              child: Text(l10n.voiceDiagTitle, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 16, fontWeight: FontWeight.w700, color: MagnupColors.text)),
            ),
            IconButton(key: const ValueKey('call-diag-close'), tooltip: l10n.commonClose, icon: const Icon(Icons.close), onPressed: () => Navigator.pop(context)),
          ]),
          // Large text on a small phone: the summary scrolls, the report keeps its room.
          ConstrainedBox(
            constraints: BoxConstraints(maxHeight: height * 0.36),
            child: SingleChildScrollView(
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                Text(l10n.voiceDiagHint, style: small),
                const SizedBox(height: 10),
                Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Icon(problem.isEmpty ? Icons.check_circle_outline : Icons.warning_amber_rounded, size: 18, color: problem.isEmpty ? MagnupColors.online : MagnupColors.warning),
                  const SizedBox(width: 8),
                  Expanded(child: Text(problem.isEmpty ? l10n.voiceDiagNoProblem : callProblemText(problem), style: TextStyle(fontSize: 13, color: MagnupColors.text, fontWeight: FontWeight.w600))),
                ]),
                const SizedBox(height: 6),
                for (final l in serverLines)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 2),
                    child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      Icon(Icons.dns_outlined, size: 16, color: MagnupColors.muted),
                      const SizedBox(width: 8),
                      Expanded(child: Text(l, style: TextStyle(fontSize: 12.5, color: MagnupColors.text))),
                    ]),
                  ),
              ]),
            ),
          ),
          const SizedBox(height: 8),
          Expanded(
            child: Container(
              decoration: BoxDecoration(color: MagnupColors.bg, borderRadius: BorderRadius.circular(8), border: Border.all(color: MagnupColors.border)),
              child: d == null
                  ? const Center(child: CircularProgressIndicator())
                  : Scrollbar(
                      child: SingleChildScrollView(
                        key: const ValueKey('call-diag-report'),
                        padding: const EdgeInsets.all(10),
                        child: SelectableText(d.text, style: TextStyle(fontFamily: 'JetBrainsMono', fontSize: 11, height: 1.35, color: MagnupColors.text)),
                      ),
                    ),
            ),
          ),
          const SizedBox(height: 10),
          FilledButton.icon(
            key: const ValueKey('call-diag-copy'),
            onPressed: d == null ? null : _copy,
            style: FilledButton.styleFrom(minimumSize: const Size.fromHeight(46)),
            icon: Icon(_copied ? Icons.check_rounded : Icons.copy_rounded, size: 18),
            label: Text(_copied ? l10n.voiceDiagCopied : l10n.voiceDiagCopy),
          ),
        ]),
      ),
    );
  }
}

/// "Reconnecting…" over the call while its connection is repaired (karar 0053 §B.2).
class ReconnectingChip extends StatelessWidget {
  const ReconnectingChip({super.key});

  @override
  Widget build(BuildContext context) {
    final v = AppScope.of(context).voice;
    // 4.2.2: on hold for a phone call, or our microphone does not reach the others; 4.2.3:
    // or the sound's path is broken (LinkHealth), with a way to the diagnostics.
    if (!v.reconnecting && (v.held || v.callProblem.isNotEmpty)) {
      final text = v.held ? '${l10n.voiceOnHold} · ${l10n.voiceResume}' : callProblemText(v.callProblem);
      final chip = Container(
        constraints: const BoxConstraints(maxWidth: 420),
        margin: const EdgeInsets.symmetric(horizontal: 12),
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
        decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.7), borderRadius: BorderRadius.circular(16)),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Icon(v.held ? Icons.pause_circle_outline : Icons.mic_off_rounded, size: 16, color: MagnupColors.warning),
          const SizedBox(width: 8),
          Flexible(child: Text(text, style: const TextStyle(fontSize: 12.5, color: Colors.white, fontWeight: FontWeight.w600))),
          if (!v.held) ...[
            const SizedBox(width: 4),
            TextButton(
              key: const ValueKey('call-diag-chip'),
              style: TextButton.styleFrom(foregroundColor: MagnupColors.warning, minimumSize: const Size(48, 40), padding: const EdgeInsets.symmetric(horizontal: 8)),
              onPressed: () => showVoiceDiagnostics(context),
              child: Text(l10n.voiceDiagButton),
            ),
          ],
        ]),
      );
      if (!v.held) return chip;
      return Semantics(button: true, child: GestureDetector(onTap: AppScope.of(context).resumeFromHold, child: chip));
    }
    if (!v.reconnecting) return const SizedBox.shrink();
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.65), borderRadius: BorderRadius.circular(16)),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        SizedBox(width: 12, height: 12, child: CircularProgressIndicator(strokeWidth: 2, color: MagnupColors.warning)),
        const SizedBox(width: 8),
        Text(l10n.voiceReconnecting, style: const TextStyle(fontSize: 12.5, color: Colors.white, fontWeight: FontWeight.w600)),
      ]),
    );
  }
}

/// Android call audio outputs (karar 0053 §B.4): label and icon per output.
Map<String, String> get _routeNames => {
  routeEarpiece: l10n.voiceRouteEarpiece,
  routeSpeaker: l10n.voiceRouteSpeaker,
  routeBluetooth: 'Bluetooth',
  routeWired: l10n.voiceRouteWired,
};

IconData _routeIcon(String r) => switch (r) {
      routeSpeaker => Icons.volume_up_rounded,
      routeBluetooth => Icons.bluetooth_audio_rounded,
      routeWired => Icons.headphones_rounded,
      _ => Icons.phone_in_talk_rounded,
    };

/// Picks where the call's sound plays: with only the earpiece and the speaker it switches
/// between them; with a headset it asks.
Future<void> chooseAudioRoute(BuildContext context) async {
  final v = AppScope.of(context).voice;
  final routes = v.audioRoutes;
  if (routes.length <= 2 && routes.every((r) => r == routeSpeaker || r == routeEarpiece)) {
    await v.selectAudioRoute(v.audioRoute == routeSpeaker && routes.contains(routeEarpiece) ? routeEarpiece : routeSpeaker);
    return;
  }
  final pick = await showModalBottomSheet<String>(
    context: context,
    builder: (ctx) => SafeArea(
      child: Column(mainAxisSize: MainAxisSize.min, children: [
        Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(20, 16, 20, 8),
          child: Align(alignment: AlignmentDirectional.centerStart, child: Text(l10n.voiceRouteTitle, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700))),
        ),
        for (final r in routes)
          ListTile(
            leading: Icon(_routeIcon(r)),
            title: Text(_routeNames[r] ?? r),
            trailing: r == v.audioRoute ? Icon(Icons.check_rounded, color: MagnupColors.online) : null,
            onTap: () => Navigator.pop(ctx, r),
          ),
        const SizedBox(height: 8),
      ]),
    ),
  );
  if (pick != null) await v.selectAudioRoute(pick);
}

/// Mic, camera, screen, focus and leave — or "join" when not in the room.
class _RoomControls extends StatelessWidget {
  const _RoomControls({required this.session, required this.buffer, required this.here, required this.stage, this.call = false});
  final AccountSession session;
  final Buffer buffer;
  final bool here;
  final bool stage;
  final bool call;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final v = app.voice;
    if (!here && call) {
      return Row(mainAxisSize: MainAxisSize.min, children: [
        Flexible(child: Text(l10n.voiceConnecting, style: TextStyle(color: _OnStage.of(context) ? _OnStage.muted : MagnupColors.muted))),
        const SizedBox(width: 12),
        _RoundButton(icon: Icons.call_end_rounded, tooltip: l10n.commonClose, danger: true, filled: true, onTap: app.hangUp),
      ]);
    }
    final phone = MediaQuery.sizeOf(context).width < 600;
    if (!here) {
      final join = FilledButton.icon(
        onPressed: buffer.joined && v.status != 'connecting' ? () => v.join(session.info.id, buffer.name) : null,
        style: FilledButton.styleFrom(
          backgroundColor: MagnupColors.online,
          minimumSize: phone ? const Size.fromHeight(46) : null,
          shape: phone ? RoundedRectangleBorder(borderRadius: BorderRadius.circular(23)) : null,
        ),
        icon: const Icon(Icons.headset_mic_rounded, size: 18),
        label: Text(l10n.voiceJoin),
      );
      return phone ? SizedBox(width: double.infinity, child: join) : join;
    }
    final ready = v.status == 'connected';
    void report(String? err) {
      if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
    }

    final me = v.participants(session.info.id, buffer.name).where((p) => (p['user'] as String?)?.toLowerCase() == (session.nick ?? '').toLowerCase()).firstOrNull;
    final listener = buffer.kind == 'stage' && me != null && me['speaker'] != true;
    // What a role (or a guest's visit) leaves out is not offered; a call allows everything.
    bool may(int perm) => call || buffer.perms == 0 || session.can(perm, buffer);
    final short = VoiceRoomPanel.shortScreen(context);
    final full = short ? !app.voiceBeside : app.voiceFocus;
    final buttons = <Widget>[
      // Phones: the sidebar's voice bar is hidden in the drawer, so its parts live here.
      if (phone && ready && !v.reconnecting)
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4),
          child: QualityIcon(quality: v.quality, size: 20, tap: 44, onTap: () => showVoiceQuality(context)),
        ),
      if (listener)
        _RoundButton(
          icon: me['hand'] == true ? Icons.back_hand : Icons.back_hand_outlined,
          tooltip: me['hand'] == true ? l10n.voiceHandDown : l10n.voiceHandUp,
          active: me['hand'] == true,
          onTap: () => app.mreq(session.info.id, 'voice.hand', {'room': buffer.name, 'up': me['hand'] != true}),
        )
      else if (!may(P.speak))
        _RoundButton(icon: Icons.mic_off_rounded, tooltip: l10n.voiceListenOnly)
      else
        _RoundButton(
          icon: v.muted ? Icons.mic_off_rounded : (v.ptt && !v.transmitting ? Icons.keyboard_voice_outlined : Icons.mic_rounded),
          tooltip: v.muted ? l10n.voiceUnmute : (v.ptt ? l10n.voicePttHint : l10n.voiceMute),
          active: v.transmitting,
          danger: v.muted,
          onTap: () async {
            await v.toggleMute();
            if (me?['forced'] == true && !v.muted && context.mounted) {
              ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.voiceModMuted)));
            }
          },
        ),
      if (may(P.video) || v.cameraOn) _RoundButton(
        icon: v.cameraOn ? Icons.videocam_rounded : Icons.videocam_off_rounded,
        tooltip: v.cameraOn ? l10n.voiceCameraOff : l10n.voiceCameraOn,
        active: v.cameraOn,
        onTap: ready ? () async => report(await v.toggleCamera()) : null,
      ),
      // Android shares through the system's MediaProjection (karar 0050 §H); phones in
      // a browser cannot share a screen.
      if (!plat.isMobileWeb && (may(P.screen) || v.screenOn)) _RoundButton(
        secondary: true,
        icon: v.screenOn ? Icons.stop_screen_share_rounded : Icons.screen_share_rounded,
        tooltip: v.screenOn ? l10n.voiceShareStop : l10n.voiceShareScreen,
        active: v.screenOn,
        onTap: ready
            ? () async {
                if (v.screenOn) {
                  report(await v.shareScreen(null));
                  return;
                }
                if (plat.isWeb) {
                  report(await v.shareWeb());
                  return;
                }
                if (plat.isAndroid) {
                  final audio = await askPhoneAudio(context);
                  if (audio == null || !context.mounted) return;
                  report(await v.shareAndroid(withAudio: audio));
                  return;
                }
                final audio = await askShareAudio(context);
                if (audio == null || !context.mounted) return;
                if (VoiceController.wayland) {
                  // GNOME/KDE show their own "what to share" dialog.
                  report(await v.shareViaDesktop(withAudio: audio));
                  return;
                }
                final src = await showScreenPicker(context);
                if (src != null) report(await v.shareScreen(src, withAudio: audio));
              }
            : null,
      ),
      // While sharing: sharp text (documents, code) or smooth video (karar 0042).
      if (v.screenOn && !AppScope.of(context).isPhone && !plat.isMobileWeb)
        _RoundButton(
          secondary: true,
          icon: v.screenMode == 'motion' ? Icons.movie_outlined : Icons.text_fields_rounded,
          tooltip: v.screenMode == 'motion'
              ? l10n.voiceShareModeMotion
              : l10n.voiceShareModeDetail,
          onTap: () => v.setScreenMode(v.screenMode == 'motion' ? 'detail' : 'motion'),
        ),
      if (phone)
        _RoundButton(
          secondary: true,
          icon: v.deafened ? Icons.headset_off_rounded : Icons.headset_rounded,
          tooltip: v.deafened ? l10n.voiceUndeafen : l10n.voiceDeafen,
          danger: v.deafened,
          onTap: v.toggleDeafen,
        ),
      // Android: earpiece, loudspeaker or a headset.
      if (v.audioRoute.isNotEmpty)
        _RoundButton(
          icon: _routeIcon(v.audioRoute),
          tooltip: l10n.voiceRouteTip(_routeNames[v.audioRoute] ?? v.audioRoute),
          active: v.audioRoute == routeSpeaker,
          onTap: () => chooseAudioRoute(context),
        ),
      if (stage)
        _RoundButton(
          secondary: true,
          icon: full ? Icons.fullscreen_exit_rounded : Icons.fullscreen_rounded,
          tooltip: full ? l10n.voiceShowChat : l10n.voiceFocusStage,
          onTap: () {
            // On its side a phone shows the call alone unless the chat was asked for.
            if (short) {
              app.voiceBeside = !app.voiceBeside;
            } else {
              app.voiceFocus = !app.voiceFocus;
            }
            app.changed();
          },
        ),
      if (!phone && !short) const SizedBox(width: 6),
      _RoundButton(
        key: const ValueKey('call-hangup'),
        icon: Icons.call_end_rounded,
        tooltip: call ? l10n.voiceEndCall : l10n.voiceLeave,
        danger: true,
        filled: true,
        onTap: call ? app.hangUp : v.leave,
      ),
    ];
    // 4.2.3: items that live only in the "more" (⋯) menu, on every screen size.
    final menuOnly = [
      _RoundButton(icon: Icons.troubleshoot_rounded, tooltip: l10n.voiceDiagTitle, secondary: true, onTap: () => showVoiceDiagnostics(context)),
    ];
    if (!phone && !short) {
      // Before the gap in front of hang up.
      return Row(mainAxisSize: MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.center, children: [
        ...buttons.take(buttons.length - 2),
        _MoreButton(items: menuOnly),
        ...buttons.skip(buttons.length - 2),
      ]);
    }
    // 4.2.1: on a narrow phone all of them did not fit in one row and the last ones, hang
    // up included, were cut off. What does not fit goes into a "more" menu; hang up stays.
    return LayoutBuilder(builder: (context, box) {
      double width(List<Widget> l) => l.length * _RoundButton.space;
      Widget row(List<Widget> l) => width(l) <= box.maxWidth
          ? Row(mainAxisSize: phone && box.maxWidth.isFinite ? MainAxisSize.max : MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.spaceEvenly, children: l)
          : FittedBox(fit: BoxFit.scaleDown, child: Row(mainAxisSize: MainAxisSize.min, children: l));
      final all = [...buttons]..insert(buttons.length - 1, _MoreButton(items: menuOnly));
      if (!box.maxWidth.isFinite || width(all) <= box.maxWidth) return row(all);
      final extra = buttons.whereType<_RoundButton>().where((b) => b.secondary).toList();
      final shown = buttons.where((b) => !(b is _RoundButton && b.secondary)).toList();
      shown.insert(shown.length - 1, _MoreButton(items: [...extra, ...menuOnly]));
      return row(shown);
    });
  }
}

/// The controls that did not fit on a phone's row, in a menu.
class _MoreButton extends StatelessWidget {
  const _MoreButton({required this.items});
  final List<_RoundButton> items;

  @override
  Widget build(BuildContext context) {
    final stage = _OnStage.of(context);
    final ink = stage ? Colors.white : MagnupColors.text;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 2),
      child: PopupMenuButton<int>(
        key: const ValueKey('call-more'),
        tooltip: l10n.voiceMore,
        position: PopupMenuPosition.over,
        onSelected: (i) => items[i].onTap?.call(),
        itemBuilder: (_) => [
          for (var i = 0; i < items.length; i++)
            PopupMenuItem<int>(
              value: i,
              enabled: items[i].onTap != null,
              child: Row(children: [
                Icon(items[i].icon, size: 20, color: items[i].active || items[i].danger ? MagnupColors.online : null),
                const SizedBox(width: 12),
                Flexible(child: Text(items[i].tooltip)),
              ]),
            ),
        ],
        child: Material(
          color: ink.withValues(alpha: stage ? 0.14 : 0.06),
          shape: const CircleBorder(),
          child: SizedBox(width: 48, height: 48, child: Icon(Icons.more_horiz_rounded, size: 21, color: ink)),
        ),
      ),
    );
  }
}

/// The call area is dark in every theme, so what stands on it is light in every theme: with
/// the light theme's own ink the buttons could not be seen (5.4).
class _OnStage extends InheritedWidget {
  const _OnStage({required super.child});

  static bool of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<_OnStage>() != null;
  static const danger = Color(0xFFFF7A86), muted = Color(0xFFB4BDD3);

  @override
  bool updateShouldNotify(_OnStage oldWidget) => false;
}

class _RoundButton extends StatelessWidget {
  const _RoundButton({super.key, required this.icon, required this.tooltip, this.onTap, this.active = false, this.danger = false, this.filled = false, this.secondary = false});

  /// The width one takes in a row.
  static const space = 52.0;

  /// May go into the "more" menu when a phone's row is too narrow.
  final bool secondary;
  final IconData icon;
  final String tooltip;
  final VoidCallback? onTap;
  final bool active;
  final bool danger;
  final bool filled;

  @override
  Widget build(BuildContext context) {
    final stage = _OnStage.of(context);
    final ink = stage ? Colors.white : MagnupColors.text;
    final red = stage ? _OnStage.danger : MagnupColors.danger;
    final bg = filled
        ? MagnupColors.danger
        : active
            ? ink.withValues(alpha: stage ? 0.28 : 0.14)
            : danger
                ? red.withValues(alpha: stage ? 0.24 : 0.16)
                : ink.withValues(alpha: stage ? 0.14 : 0.06);
    final fg = filled ? Colors.white : (danger ? red : ink);
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 2),
      child: Tooltip(
        message: tooltip,
        child: Material(
          color: bg,
          shape: const CircleBorder(),
          child: InkWell(
            customBorder: const CircleBorder(),
            onTap: onTap,
            child: SizedBox(
              width: 48,
              height: 48,
              child: Icon(icon, size: 21, color: onTap == null ? fg.withValues(alpha: stage ? 0.55 : 0.35) : fg),
            ),
          ),
        ),
      ),
    );
  }
}

/// The video stage: a shared screen large with everyone else beside it, or a grid.
class _Stage extends StatelessWidget {
  const _Stage({required this.parts});
  final List<Map<String, dynamic>> parts;

  @override
  Widget build(BuildContext context) {
    final v = AppScope.of(context).voice;
    final screens = [for (final p in parts) if (v.feedOf(p, 'screen') != null) p];
    if (screens.isNotEmpty) {
      final main = screens.first;
      return LayoutBuilder(builder: (context, c) {
        final side = c.maxWidth > 760;
        final others = [
          for (final p in parts) _Tile(p: p, kind: 'camera'),
          for (final p in screens.skip(1)) _Tile(p: p, kind: 'screen'),
        ];
        final strip = side
            ? SizedBox(
                width: 230,
                child: ListView(children: [
                  for (final t in others) Padding(padding: const EdgeInsets.only(bottom: 8), child: AspectRatio(aspectRatio: 16 / 9, child: t)),
                ]),
              )
            // Below the screen: a short strip, so the screen keeps most of the room (like
            // Meet). Tiles keep 16:9 and are centred; more than fit can be scrolled.
            : Builder(builder: (context) {
                final h = (c.maxHeight * 0.2).clamp(56.0, 112.0);
                return SizedBox(
                  height: h,
                  child: Center(
                    child: SingleChildScrollView(
                      scrollDirection: Axis.horizontal,
                      child: Row(mainAxisSize: MainAxisSize.min, children: [
                        for (var i = 0; i < others.length; i++) ...[
                          if (i > 0) const SizedBox(width: 8),
                          SizedBox(width: h * 16 / 9, height: h, child: others[i]),
                        ],
                      ]),
                    ),
                  ),
                );
              });
        final big = _Tile(p: main, kind: 'screen', big: true);
        return side
            ? Row(children: [Expanded(child: big), const SizedBox(width: 8), strip])
            : Column(children: [Expanded(child: big), const SizedBox(height: 8), strip]);
      });
    }
    return LayoutBuilder(builder: (context, c) {
      final n = parts.length.clamp(1, 49);
      // Portrait phones: squarer tiles fill the tall screen better than 16:9.
      final ratio = c.maxWidth < 500 ? 4 / 3 : 16 / 9;
      // Pick the column count that makes the tiles as large as possible.
      var bestW = 0.0;
      for (var cols = 1; cols <= n; cols++) {
        final rows = (n / cols).ceil();
        final w = (c.maxWidth - (cols - 1) * 8) / cols;
        final h = (c.maxHeight - (rows - 1) * 8) / rows;
        final tileW = w / h > ratio ? h * ratio : w;
        if (tileW > bestW) bestW = tileW;
      }
      final tileH = bestW / ratio;
      return Center(
        child: Wrap(
          spacing: 8,
          runSpacing: 8,
          alignment: WrapAlignment.center,
          children: [for (final p in parts) SizedBox(width: bestW, height: tileH, child: _Tile(p: p, kind: 'camera'))],
        ),
      );
    });
  }
}

/// One person's picture (or their avatar when the camera is off).
class _Tile extends StatelessWidget {
  const _Tile({required this.p, required this.kind, this.big = false});
  final Map<String, dynamic> p;
  final String kind;
  final bool big;

  @override
  Widget build(BuildContext context) {
    final v = AppScope.of(context).voice;
    final id = p['user'] as String? ?? '';
    final user = AppScope.of(context).personName(id);
    final feed = v.feedOf(p, kind);
    final speaking = p['speaking'] == true && kind == 'camera';
    final muted = p['muted'] == true;
    final connecting = p['connecting'] == true;
    return AnimatedContainer(
      duration: const Duration(milliseconds: 150),
      decoration: BoxDecoration(
        color: const Color(0xFF141A2C),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: speaking ? MagnupColors.online : Colors.transparent, width: 2.5),
      ),
      clipBehavior: Clip.antiAlias,
      child: Stack(fit: StackFit.expand, children: [
        if (feed != null)
          _FeedView(feed: feed, kind: kind)
        else
          Center(
            child: LayoutBuilder(
              builder: (context, c) => Opacity(
                opacity: connecting ? 0.5 : 1,
                child: NickAvatar(nick: user, size: (c.maxHeight * 0.42).clamp(28, 96), stranger: user != id),
              ),
            ),
          ),
        if (connecting)
          Positioned(
            top: 10,
            right: 10,
            child: Text(l10n.voiceTileConnecting, style: const TextStyle(fontSize: 12, color: _OnStage.muted)),
          ),
        Positioned(
          left: 8,
          right: 8,
          bottom: 8,
          child: Align(alignment: Alignment.bottomLeft, child: Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.55), borderRadius: BorderRadius.circular(7)),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              if (kind == 'screen') ...[Icon(Icons.screen_share_rounded, size: 13, color: MagnupColors.online), const SizedBox(width: 5)],
              Flexible(child: Text(kind == 'screen' ? l10n.voiceTileScreen(user) : user, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: big ? 13.5 : 12, color: Colors.white, fontWeight: FontWeight.w600))),
              if (muted && kind == 'camera') ...[const SizedBox(width: 5), const Icon(Icons.mic_off_rounded, size: 13, color: _OnStage.danger)],
              if (kind == 'camera' && p['quality'] != null && p['quality'] != 'good') ...[const SizedBox(width: 5), PeerQualityIcon(user: user, quality: p['quality'] as String?, size: 13)],
            ]),
          )),
        ),
      ]),
    );
  }
}

/// A picture on screen. Tells the voice controller how large it is shown, and that it is
/// gone when the tile goes away, so the server stops sending it (`voice.layers` "off").
class _FeedView extends StatefulWidget {
  const _FeedView({required this.feed, required this.kind});
  final VideoFeed feed;
  final String kind;

  @override
  State<_FeedView> createState() => _FeedViewState();
}

class _FeedViewState extends State<_FeedView> {
  VoiceController? _voice;

  String get _key => VoiceController.feedKey(widget.feed.user, widget.kind);

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _voice = AppScope.of(context).voice;
  }

  @override
  void didUpdateWidget(_FeedView old) {
    super.didUpdateWidget(old);
    final was = VoiceController.feedKey(old.feed.user, old.kind);
    if (was != _key && !old.feed.local) _voice?.reportHidden(was);
  }

  @override
  void dispose() {
    if (!widget.feed.local) _voice?.reportHidden(_key);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final feed = widget.feed, kind = widget.kind;
    return LayoutBuilder(builder: (context, c) {
      if (!feed.local && c.maxHeight.isFinite) {
        _voice?.reportShown(_key, kind, c.maxHeight * MediaQuery.devicePixelRatioOf(context));
      }
      return RTCVideoView(
        feed.renderer,
        objectFit: kind == 'screen' ? RTCVideoViewObjectFit.RTCVideoViewObjectFitContain : RTCVideoViewObjectFit.RTCVideoViewObjectFitCover,
        mirror: feed.local && kind == 'camera',
      );
    });
  }
}

/// Lets the user pick a screen or a window to share.
Future<DesktopCapturerSource?> showScreenPicker(BuildContext context) {
  final v = AppScope.of(context).voice;
  return showDialog<DesktopCapturerSource>(
    context: context,
    builder: (ctx) => Dialog(
      child: SizedBox(
        width: 760,
        height: 560,
        child: FutureBuilder<List<DesktopCapturerSource>>(
          future: v.screenSources(),
          builder: (ctx, snap) {
            final list = snap.data;
            Widget body;
            if (list == null) {
              body = const Center(child: CircularProgressIndicator(strokeWidth: 2));
            } else if (list.isEmpty) {
              body = Center(
                child: Padding(
                  padding: const EdgeInsets.all(30),
                  child: Text(
                    l10n.voiceNoScreens,
                    textAlign: TextAlign.center,
                    style: TextStyle(color: MagnupColors.muted),
                  ),
                ),
              );
            } else {
              final screens = list.where((x) => x.type == SourceType.Screen).toList();
              final windows = list.where((x) => x.type == SourceType.Window && x.name.trim().isNotEmpty).toList();
              body = ListView(padding: const EdgeInsets.fromLTRB(20, 0, 20, 20), children: [
                if (screens.isNotEmpty) ...[_PickerHeading(l10n.voicePickerScreens), _SourceGrid(sources: screens)],
                if (windows.isNotEmpty) ...[_PickerHeading(l10n.voicePickerWindows), _SourceGrid(sources: windows)],
              ]);
            }
            return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(22, 18, 10, 8),
                child: Row(children: [
                  Expanded(child: Text(l10n.voicePickerTitle, style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w700))),
                  IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.pop(ctx), icon: const Icon(Icons.close)),
                ]),
              ),
              Expanded(child: body),
            ]);
          },
        ),
      ),
    ),
  );
}

class _PickerHeading extends StatelessWidget {
  const _PickerHeading(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(2, 14, 2, 10),
        child: Text(upperCase(text), style: TextStyle(fontSize: 12, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted)),
      );
}

class _SourceGrid extends StatelessWidget {
  const _SourceGrid({required this.sources});
  final List<DesktopCapturerSource> sources;

  @override
  Widget build(BuildContext context) {
    return Wrap(spacing: 14, runSpacing: 14, children: [
      for (final s in sources)
        InkWell(
          borderRadius: BorderRadius.circular(10),
          onTap: () => Navigator.pop(context, s),
          child: SizedBox(
            width: 220,
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Container(
                height: 124,
                decoration: BoxDecoration(
                  color: Colors.black,
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(color: MagnupColors.border),
                ),
                clipBehavior: Clip.antiAlias,
                child: s.thumbnail != null && s.thumbnail!.isNotEmpty
                    ? Image.memory(s.thumbnail!, fit: BoxFit.contain, gaplessPlayback: true)
                    : Icon(s.type == SourceType.Screen ? Icons.desktop_windows_outlined : Icons.web_asset, size: 36, color: MagnupColors.muted),
              ),
              const SizedBox(height: 6),
              Text(
                s.type == SourceType.Screen && (s.name.isEmpty || s.name.toLowerCase().contains('screen'))
                    ? l10n.voicePickerScreenN(sources.indexOf(s) + 1)
                    : s.name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontSize: 13),
              ),
            ]),
          ),
        ),
    ]);
  }
}

/// Incoming and outgoing calls while they ring, above the whole app.
///
/// 4.2.1: on a phone (narrower than [CallLayer.fullScreenBelow]) an incoming call fills the
/// screen with large Decline / Answer buttons, like the phone's own call screen; on wider
/// windows it is a card. Before, the card had a fixed width and its buttons sat at the far
/// end of one row. The outgoing "calling…" card fits any width.
class CallLayer extends StatelessWidget {
  const CallLayer({super.key});

  /// Narrower than this, an incoming call takes the whole screen.
  static const double fullScreenBelow = 600;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final c = app.call;
    if (c == null || c.state != 'ringing') return const SizedBox.shrink();
    final server = app.sessions[c.accountId]?.info.name ?? '';
    final mq = MediaQuery.of(context);
    if (c.incoming && mq.size.width < fullScreenBelow) {
      return Positioned.fill(child: _IncomingCallScreen(app: app, call: c, server: server));
    }
    return Positioned(
      top: mq.padding.top + (mq.size.width < fullScreenBelow ? 12 : 76),
      left: 0,
      right: 0,
      child: Center(
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 460),
            child: Material(
              color: MagnupColors.panel2,
              elevation: 18,
              shadowColor: Colors.black,
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(18), side: BorderSide(color: MagnupColors.online.withValues(alpha: 0.5))),
              child: Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(16, 14, 12, 14),
                child: Row(children: [
                  _PulsingAvatar(nick: c.shown, accountId: c.accountId, size: 48),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                      Text(c.shown, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w800)),
                      const SizedBox(height: 2),
                      Text(
                        c.incoming
                            ? (c.answering ? l10n.voiceConnecting : '${c.video ? l10n.callKindVideo : l10n.callKindVoice} · $server')
                            : (c.video ? l10n.callCallingVideo : l10n.callCallingVoice),
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 13, color: MagnupColors.muted),
                      ),
                    ]),
                  ),
                  if (c.incoming) ...[
                    _RoundButton(
                      key: const ValueKey('call-decline'),
                      icon: Icons.call_end_rounded,
                      tooltip: c.answering ? l10n.voiceEndCall : l10n.commonDecline,
                      danger: true,
                      filled: true,
                      onTap: app.declineCall,
                    ),
                    if (c.answering)
                      const Padding(padding: EdgeInsets.all(14), child: SizedBox.square(dimension: 20, child: CircularProgressIndicator(strokeWidth: 2.4)))
                    else ...[
                      if (c.video)
                        _AnswerButton(key: const ValueKey('call-answer-video'), icon: Icons.videocam_rounded, tooltip: l10n.callAnswerVideo, onTap: () => app.acceptCall(video: true)),
                      _AnswerButton(
                        key: const ValueKey('call-answer'),
                        icon: Icons.call_rounded,
                        tooltip: c.video ? l10n.callAnswerNoCamera : l10n.callAnswer,
                        onTap: () => app.acceptCall(video: false),
                      ),
                    ],
                  ] else
                    _RoundButton(key: const ValueKey('call-cancel'), icon: Icons.call_end_rounded, tooltip: l10n.callCancel, danger: true, filled: true, onTap: app.hangUp),
                ]),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// An incoming call on a phone: who calls in the middle, large buttons at the bottom
/// within thumb reach. Fits any phone size and text size (the middle part shrinks rather
/// than pushing the buttons off the screen).
class _IncomingCallScreen extends StatelessWidget {
  const _IncomingCallScreen({required this.app, required this.call, required this.server});
  final AppState app;
  final CallInfo call;
  final String server;

  @override
  Widget build(BuildContext context) {
    final c = call;
    final kind = c.video ? l10n.callKindVideo : l10n.callKindVoice;
    return Material(
      color: MagnupColors.bg,
      child: DecoratedBox(
        decoration: BoxDecoration(
          gradient: LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: [MagnupColors.online.withValues(alpha: 0.22), MagnupColors.bg, MagnupColors.bg],
          ),
        ),
        child: SafeArea(
          child: LayoutBuilder(builder: (context, box) {
            final avatar = (box.maxHeight * 0.2).clamp(64.0, 132.0);
            return Padding(
              padding: const EdgeInsets.fromLTRB(16, 24, 16, 28),
              child: Column(children: [
                Expanded(
                  child: Center(
                    child: FittedBox(
                      fit: BoxFit.scaleDown,
                      child: ConstrainedBox(
                        constraints: BoxConstraints(maxWidth: box.maxWidth - 32),
                        child: Column(mainAxisSize: MainAxisSize.min, children: [
                          Text(
                            c.answering ? l10n.voiceConnecting : kind,
                            textAlign: TextAlign.center,
                            style: TextStyle(fontSize: 15, color: MagnupColors.muted, fontWeight: FontWeight.w600),
                          ),
                          if (server.isNotEmpty)
                            Text(server, textAlign: TextAlign.center, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13, color: MagnupColors.muted)),
                          SizedBox(height: avatar * 0.3),
                          _PulsingAvatar(nick: c.peer, accountId: c.accountId, size: avatar),
                          SizedBox(height: avatar * 0.25),
                          Text(
                            c.peer,
                            textAlign: TextAlign.center,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            // A long username stays in one piece rather than breaking mid-word.
                            style: TextStyle(fontSize: c.peer.length > 18 ? 20 : 28, fontWeight: FontWeight.w800),
                          ),
                        ]),
                      ),
                    ),
                  ),
                ),
                Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Expanded(
                    child: _LabeledCallButton(
                      key: const ValueKey('call-decline'),
                      icon: Icons.call_end_rounded,
                      label: c.answering ? l10n.voiceEndCall : l10n.commonDecline,
                      color: MagnupColors.danger,
                      onTap: app.declineCall,
                    ),
                  ),
                  if (c.answering)
                    Expanded(
                      child: Column(children: [
                        const SizedBox.square(dimension: 68, child: Padding(padding: EdgeInsets.all(18), child: CircularProgressIndicator(strokeWidth: 3))),
                        const SizedBox(height: 8),
                        Text(l10n.voiceConnecting, textAlign: TextAlign.center, maxLines: 2, style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)),
                      ]),
                    )
                  else ...[
                    if (c.video)
                      Expanded(
                        child: _LabeledCallButton(
                          key: const ValueKey('call-answer'),
                          icon: Icons.call_rounded,
                          label: l10n.callAnswerNoCamera,
                          color: MagnupColors.online,
                          onTap: () => app.acceptCall(video: false),
                        ),
                      ),
                    Expanded(
                      child: _LabeledCallButton(
                        key: ValueKey(c.video ? 'call-answer-video' : 'call-answer'),
                        icon: c.video ? Icons.videocam_rounded : Icons.call_rounded,
                        label: c.video ? l10n.callAnswerVideo : l10n.callAnswer,
                        color: MagnupColors.online,
                        onTap: () => app.acceptCall(video: c.video),
                      ),
                    ),
                  ],
                ]),
              ]),
            );
          }),
        ),
      ),
    );
  }
}

/// A large round call button with its name underneath (the incoming call screen).
class _LabeledCallButton extends StatelessWidget {
  const _LabeledCallButton({super.key, required this.icon, required this.label, required this.color, required this.onTap});
  final IconData icon;
  final String label;
  final Color color;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    // The whole column (circle and name) takes the tap: a large target.
    return Semantics(
      button: true,
      label: label,
      excludeSemantics: true,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 4),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Material(
              color: color,
              shape: const CircleBorder(),
              elevation: 4,
              child: InkWell(
                customBorder: const CircleBorder(),
                onTap: onTap,
                child: SizedBox.square(dimension: 68, child: Icon(icon, size: 30, color: Colors.white)),
              ),
            ),
            const SizedBox(height: 8),
            Text(label, textAlign: TextAlign.center, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)),
          ]),
        ),
      ),
    );
  }
}

class _AnswerButton extends StatelessWidget {
  const _AnswerButton({super.key, required this.icon, required this.tooltip, required this.onTap});
  final IconData icon;
  final String tooltip;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 2),
      child: Tooltip(
        message: tooltip,
        child: Material(
          color: MagnupColors.online,
          shape: const CircleBorder(),
          child: InkWell(
            customBorder: const CircleBorder(),
            onTap: onTap,
            child: SizedBox(width: 48, height: 48, child: Icon(icon, size: 21, color: Colors.white)),
          ),
        ),
      ),
    );
  }
}

class _PulsingAvatar extends StatefulWidget {
  const _PulsingAvatar({required this.nick, required this.accountId, this.size = 52});
  final String nick;
  final String accountId;
  final double size;

  @override
  State<_PulsingAvatar> createState() => _PulsingAvatarState();
}

class _PulsingAvatarState extends State<_PulsingAvatar> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1300))..repeat();

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _c,
      builder: (_, child) => Container(
        padding: const EdgeInsets.all(4),
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          boxShadow: [
            BoxShadow(
              color: MagnupColors.online.withValues(alpha: 0.45 * (1 - _c.value)),
              spreadRadius: widget.size * 0.2 * _c.value,
              blurRadius: 2,
            ),
          ],
        ),
        child: child,
      ),
      child: NickAvatar(nick: widget.nick, size: widget.size, accountId: widget.accountId),
    );
  }
}


/// What I can do about someone in a voice room: their volume just for me, a personal mute,
/// and moderation for those allowed (karar 0039).
Future<void> showParticipantMenu(BuildContext context, AccountSession s, Buffer b, String room, Map<String, dynamic> p) async {
  final app = AppScope.of(context);
  final user = p['user'] as String? ?? '';
  final me = user.toLowerCase() == (s.nick ?? '').toLowerCase();
  final stage = b.kind == 'stage';
  final mod = s.can(P.voiceModerate, b) && !room.startsWith('call:');
  final above = s.outranks(b, user);
  await showDialog<void>(
    context: context,
    builder: (ctx) => ListenableBuilder(
      listenable: app,
      builder: (ctx, _) {
        final vol = app.userVolume(s.info.id, user);
        final localMute = app.userMutedLocally(s.info.id, user);
        Future<void> moderate(String action) async {
          final r = await app.mreq(s.info.id, 'voice.moderate', {'room': room, 'user': user, 'action': action});
          if (!r.ok && ctx.mounted) ScaffoldMessenger.of(ctx).showSnackBar(SnackBar(content: Text(r.message)));
          if (ctx.mounted) Navigator.pop(ctx);
        }

        return AlertDialog(
          title: Row(children: [NickAvatar(nick: user, size: 30), const SizedBox(width: 10), Expanded(child: Text(shownNameTagged(user), overflow: TextOverflow.ellipsis))]),
          content: SizedBox(
            width: 380,
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              if (!me) ...[
                Text(l10n.voiceUserVolume((vol * 100).round()), style: const TextStyle(fontWeight: FontWeight.w600)),
                Slider(value: vol, min: 0, max: 2, divisions: 40, onChanged: (x) => app.setUserVolume(s.info.id, user, volume: x)),
                SwitchListTile(
                  contentPadding: EdgeInsets.zero,
                  value: localMute,
                  onChanged: (x) => app.setUserVolume(s.info.id, user, mute: x),
                  title: Text(l10n.voiceMuteForMe),
                  subtitle: Text(l10n.voiceMuteForMeSub, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                ),
              ] else
                Text(l10n.voiceThisIsYou, style: TextStyle(color: MagnupColors.muted)),
              if (mod && (stage || (!me && above))) ...[
                const Divider(),
                Text(l10n.voiceModeration, style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, letterSpacing: 0.6, color: MagnupColors.muted)),
                const SizedBox(height: 6),
                Wrap(spacing: 8, runSpacing: 8, children: [
                  if (stage && p['speaker'] != true) FilledButton.tonalIcon(onPressed: () => moderate('speaker'), icon: const Icon(Icons.record_voice_over_outlined, size: 18), label: Text(l10n.voiceToStage)),
                  if (stage && p['speaker'] == true && (me || above))
                    OutlinedButton.icon(onPressed: () => moderate('audience'), icon: const Icon(Icons.hearing_outlined, size: 18), label: Text(l10n.voiceToAudience)),
                  if (!me && above && p['forced'] != true) OutlinedButton.icon(onPressed: () => moderate('mute'), icon: const Icon(Icons.mic_off_outlined, size: 18), label: Text(l10n.voiceModMute)),
                  if (!me && p['forced'] == true) OutlinedButton.icon(onPressed: () => moderate('unmute'), icon: const Icon(Icons.mic_none_outlined, size: 18), label: Text(l10n.voiceModUnmute)),
                  if (!me && above)
                    OutlinedButton.icon(
                      style: OutlinedButton.styleFrom(foregroundColor: MagnupColors.danger),
                      onPressed: () => moderate('kick'),
                      icon: const Icon(Icons.logout, size: 18),
                      label: Text(l10n.voiceModKick),
                    ),
                ]),
              ],
            ]),
          ),
          actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonClose))],
        );
      },
    ),
  );
}

/// Android: asks whether to share the phone's sound too (Android 10+, karar 0050 §H).
Future<bool?> askPhoneAudio(BuildContext context) async {
  final v = AppScope.of(context).voice;
  if (!v.phoneAudioPossible) return false;
  return showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(l10n.voiceShareScreen),
      content: SizedBox(
        width: 400,
        child: Text(l10n.voiceSharePhoneAudioAsk),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
        OutlinedButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.voiceShareVideoOnly)),
        FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.voiceShareWithPhoneAudio)),
      ],
    ),
  );
}

/// Asks whether to share the computer's sound too (when there is a source for it).
Future<bool?> askShareAudio(BuildContext context) async {
  final v = AppScope.of(context).voice;
  if (!await v.canShareAudio) return false;
  if (!context.mounted) return null;
  return showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(l10n.voiceShareScreen),
      content: SizedBox(
        width: 400,
        child: Text(l10n.voiceSharePcAudioAsk),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
        OutlinedButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.voiceShareVideoOnly)),
        FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.voiceShareWithAudio)),
      ],
    ),
  );
}


/// The small window while the app is in picture in picture on Android (4.2): the other
/// person's picture (or the shared screen) fills it, nothing else; tapping it brings the
/// whole app back (Android's own controls).
class PipLayer extends StatelessWidget {
  const PipLayer({super.key});

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    if (!app.inPip) return const SizedBox.shrink();
    final v = app.voice;
    final remote = v.feeds.values.where((f) => !f.local).toList();
    // In a call: the other person's camera; in a room: a shared screen, then anyone's camera.
    final peer = v.callPeer?.toLowerCase();
    final VideoFeed? pick = remote.where((f) => f.user.toLowerCase() == peer && f.kind == 'camera').firstOrNull ??
        remote.where((f) => f.kind == 'screen').firstOrNull ??
        remote.firstOrNull ??
        v.feeds.values.firstOrNull;
    final name = app.personName(pick?.user ?? v.callPeer ?? v.room ?? '');
    return Positioned.fill(
      child: ColoredBox(
        color: Colors.black,
        child: Stack(fit: StackFit.expand, children: [
          if (pick != null)
            RTCVideoView(
              pick.renderer,
              objectFit: pick.kind == 'screen' ? RTCVideoViewObjectFit.RTCVideoViewObjectFitContain : RTCVideoViewObjectFit.RTCVideoViewObjectFitCover,
              mirror: pick.local && pick.kind == 'camera',
            )
          else
            Center(child: NickAvatar(nick: name, size: 56)),
          Positioned(
            left: 6,
            bottom: 6,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(color: Colors.black.withValues(alpha: 0.55), borderRadius: BorderRadius.circular(5)),
              child: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 11, color: Colors.white, fontWeight: FontWeight.w600)),
            ),
          ),
        ]),
      ),
    );
  }
}
