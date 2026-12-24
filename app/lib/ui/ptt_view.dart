// Telsiz channel window (karar 0051 §B, docs/TELSIZ.md): who is talking, the clips with
// "Kaçırdıkların", and the big hold-to-talk button (Space or the push-to-talk key on a
// computer while the window has focus).

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import '../core/plat/plat.dart' as plat;
import 'message_extras.dart' show mmss;
import 'messages.dart' show dayLabel, hhmm;
import 'scope.dart';
import 'theme.dart';
import 'voice_recorder.dart' show LiveLevelsPainter;
import 'widgets.dart';
import '../l10n/l10n.dart';

class PttView extends StatefulWidget {
  const PttView({super.key, required this.session, required this.buffer});
  final AccountSession session;
  final Buffer buffer;

  @override
  State<PttView> createState() => _PttViewState();
}

class _PttViewState extends State<PttView> {
  final _focus = FocusNode(debugLabel: 'telsiz');
  final _scroll = ScrollController();
  Timer? _tick;
  bool _keyDown = false;
  int _lastCount = -1;

  late AppState app;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    app = AppScope.of(context);
  }
  String get _acc => widget.session.info.id;
  String get _ch => widget.buffer.name;

  @override
  void initState() {
    super.initState();
    // The elapsed time of whoever talks.
    _tick = Timer.periodic(const Duration(milliseconds: 250), (_) {
      if (!mounted) return;
      final i = app.ptt.info(_acc, _ch);
      if (i.speaker != null || app.ptt.talkKey != null) setState(() {});
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) app.ptt.opened(widget.session, widget.buffer);
    });
  }

  @override
  void didUpdateWidget(PttView old) {
    super.didUpdateWidget(old);
    if (old.buffer != widget.buffer || old.session != widget.session) {
      _lastCount = -1;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) app.ptt.opened(widget.session, widget.buffer);
      });
    }
  }

  @override
  void dispose() {
    _tick?.cancel();
    _focus.dispose();
    _scroll.dispose();
    // Letting go of the window while holding Space must not leave the microphone open.
    if (_keyDown) unawaited(app.ptt.release(_acc, _ch));
    super.dispose();
  }

  void _snack(String? msg) {
    if (msg == null || !mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(msg)));
  }

  Future<void> _down() async => _snack(await app.ptt.press(_acc, _ch));
  Future<void> _up() async => _snack(await app.ptt.release(_acc, _ch));

  bool _isTalkKey(KeyEvent e) {
    if (e.logicalKey == LogicalKeyboardKey.space) return true;
    final id = int.tryParse(app.pttKey);
    return id != null && e.logicalKey.keyId == id;
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent e) {
    if (!_isTalkKey(e)) return KeyEventResult.ignored;
    if (e is KeyDownEvent && !_keyDown) {
      _keyDown = true;
      unawaited(_down());
    } else if (e is KeyUpEvent && _keyDown) {
      _keyDown = false;
      unawaited(_up());
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = widget.session, b = widget.buffer;
    final phone = MediaQuery.sizeOf(context).width < 600;
    final ptt = app.ptt;
    final info = ptt.info(_acc, _ch);
    final clips = PttController.clips(b);
    final missed = ptt.missed(_acc, b);
    final q = ptt.queue(_acc, _ch);
    if (clips.length != _lastCount) {
      _lastCount = clips.length;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (_scroll.hasClients) _scroll.jumpTo(_scroll.position.maxScrollExtent);
      });
    }
    final connected = s.state == ConnState.connected;
    final me = (s.nick ?? '').toLowerCase();
    final iTalk = ptt.talkKey == AppState.bufferKey(_acc, _ch);
    final other = info.speaker != null && info.speaker!.toLowerCase() != me ? info.speaker : null;
    final listening = ptt.isListening(_acc, _ch);
    final ttl = b.pttTtl ?? info.ttl;

    return Focus(
      focusNode: _focus,
      autofocus: !phone,
      onKeyEvent: _onKey,
      child: GestureDetector(
        behavior: HitTestBehavior.translucent,
        onTap: () => _focus.requestFocus(),
        child: Align(
          alignment: Alignment.topCenter,
          child: ConstrainedBox(
          // On wide screens the clips stay readable instead of stretching across.
          constraints: const BoxConstraints(maxWidth: 860),
          child: MinHeightScroll(minHeight: screenMinHeight(context) + 40, child: Column(children: [
          // Settings line: autoplay and how long clips stay.
          Padding(
            padding: EdgeInsetsDirectional.fromSTEB(phone ? 12 : 20, 10, phone ? 8 : 16, 4),
            child: Row(children: [
              Icon(Icons.schedule_rounded, size: 16, color: MagnupColors.muted),
              const SizedBox(width: 6),
              Expanded(
                child: Text(ttl == 0 ? l10n.pttKeepForever : l10n.pttDeletedAfter(pttTtlLabel(ttl).toLowerCase()),
                    maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
              ),
              Tooltip(
                message: listening
                    ? (plat.isAndroid ? l10n.pttAutoplayBg : l10n.pttAutoplayOn)
                    : l10n.pttAutoplayOff,
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  Text(l10n.pttAutoplay, style: TextStyle(fontSize: 13, color: MagnupColors.text)),
                  Switch(
                    value: listening,
                    onChanged: (v) => ptt.setAutoplay(s, b, v),
                  ),
                ]),
              ),
            ]),
          ),
          _SpeakerCard(
            info: info,
            iTalk: iTalk,
            talkState: ptt.talkState,
            myNick: s.nick ?? '',
            elapsedMs: iTalk ? ptt.talkClock.elapsedMilliseconds : (info.speakerSince == null ? 0 : DateTime.now().difference(info.speakerSince!).inMilliseconds),
            levels: iTalk ? ptt.levels : const [],
            onCut: info.canCut && other != null ? () async => _snack(await ptt.cut(_acc, _ch)) : null,
            playing: ptt.playingKey == AppState.bufferKey(_acc, _ch) ? clips.where((l) => l.msgid == '${ptt.playingId}').firstOrNull : null,
            playingPos: ptt.playingPos,
            onStopPlaying: ptt.stopPlaying,
            phone: phone,
          ),
          if (missed.isNotEmpty && ptt.playingKey != AppState.bufferKey(_acc, _ch))
            _MissedBar(
              count: missed.length,
              totalMs: missed.fold(0, (a, l) => a + PttController.durationOf(l)),
              onPlay: () => ptt.playMissed(_acc, b),
              onHeard: () => ptt.markAllHeard(_acc, b),
            ),
          Expanded(
            child: clips.isEmpty
                ? _Empty(phone: phone, canTalk: info.canTalk)
                : ListView.builder(
                    controller: _scroll,
                    padding: EdgeInsets.symmetric(horizontal: phone ? 8 : 16, vertical: 8),
                    itemCount: clips.length,
                    itemBuilder: (ctx, i) {
                      final l = clips[i];
                      final id = int.parse(l.msgid!);
                      final prev = i == 0 ? null : clips[i - 1];
                      final newDay = prev == null || dayLabel(prev.time) != dayLabel(l.time);
                      return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                        if (newDay)
                          Padding(
                            padding: const EdgeInsets.symmetric(vertical: 8),
                            child: Text(dayLabel(l.time), textAlign: TextAlign.center, style: TextStyle(fontSize: 12, color: MagnupColors.muted, fontWeight: FontWeight.w600)),
                          ),
                        _ClipRow(
                          line: l,
                          heard: l.isSelf || q.isHeard(id),
                          playing: ptt.playingKey == AppState.bufferKey(_acc, _ch) && ptt.playingId == id,
                          queued: q.pending.contains(id),
                          pos: ptt.playingPos,
                          onTap: () => ptt.playOne(_acc, b, l),
                        ),
                      ]);
                    },
                  ),
          ),
          _TalkButton(
            phone: phone,
            enabled: connected && info.canTalk && other == null && (ptt.talkKey == null || iTalk),
            active: iTalk && ptt.talkState != 'sending',
            sending: iTalk && ptt.talkState == 'sending',
            label: !connected
                ? l10n.pttNoConnection
                : !info.canTalk
                    ? l10n.pttNoPermission
                    : other != null
                        ? l10n.pttOtherSpeaking(other)
                        : iTalk
                            ? (ptt.talkState == 'sending' ? l10n.pttSending : (ptt.talkState == 'asking' ? l10n.radioConnecting : l10n.pttReleaseToSend))
                            : (phone ? l10n.pttHoldPhone : l10n.pttHoldDesk),
            notice: info.notice,
            onDown: _down,
            onUp: _up,
          ),
        ])),
        ),
        ),
      ),
    );
  }
}

class _SpeakerCard extends StatelessWidget {
  const _SpeakerCard({
    required this.info,
    required this.iTalk,
    required this.talkState,
    required this.myNick,
    required this.elapsedMs,
    required this.levels,
    required this.onCut,
    required this.playing,
    required this.playingPos,
    required this.onStopPlaying,
    required this.phone,
  });
  final PttInfo info;
  final bool iTalk;
  final String talkState;
  final String myNick;
  final int elapsedMs;
  final List<double> levels;
  final VoidCallback? onCut;
  final ChatLine? playing;
  final Duration playingPos;
  final VoidCallback onStopPlaying;
  final bool phone;

  @override
  Widget build(BuildContext context) {
    final live = iTalk || info.speaker != null;
    final who = iTalk ? l10n.youSubject : info.speaker;
    final String title;
    final String sub;
    if (iTalk) {
      title = talkState == 'sending' ? l10n.pttYourClipSending : (talkState == 'asking' ? l10n.pttAskingTurn : l10n.pttYouTalking);
      sub = talkState == 'talking' ? '${mmss(elapsedMs)} / ${mmss(info.maxMs)}' : '';
    } else if (info.speaker != null) {
      title = info.speakerState == 'sending' ? l10n.pttSpeakerSending(info.speaker) : l10n.pttSpeaking(info.speaker);
      sub = info.speakerState == 'sending' ? l10n.pttPlaysSoon : mmss(elapsedMs);
    } else if (playing != null) {
      title = '${playing!.from ?? ''} · ${hhmm(playing!.time)}';
      sub = '${mmss(playingPos.inMilliseconds)} / ${mmss(PttController.durationOf(playing!))}';
    } else {
      title = l10n.pttQuiet;
      sub = info.canTalk ? l10n.pttQuietCanTalk : l10n.pttQuietListen;
    }
    final color = live ? MagnupColors.danger : (playing != null ? MagnupColors.accent : MagnupColors.muted);
    return Semantics(
      liveRegion: true,
      label: sub.isEmpty ? title : '$title, $sub',
      child: Container(
        margin: EdgeInsets.fromLTRB(phone ? 10 : 18, 4, phone ? 10 : 18, 6),
        padding: const EdgeInsetsDirectional.fromSTEB(14, 12, 10, 12),
        decoration: BoxDecoration(
          color: MagnupColors.panel2,
          borderRadius: BorderRadius.circular(14),
          border: Border.all(color: live ? MagnupColors.danger.withValues(alpha: 0.6) : MagnupColors.border),
        ),
        child: Row(children: [
          if (who != null && live)
            NickAvatar(nick: iTalk ? myNick : who, size: 38)
          else
            Container(
              width: 38,
              height: 38,
              decoration: BoxDecoration(color: color.withValues(alpha: 0.14), shape: BoxShape.circle),
              child: Icon(playing != null ? Icons.volume_up_rounded : Icons.cell_tower_rounded, color: color, size: 21),
            ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
              if (sub.isNotEmpty)
                Text(sub,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(color: MagnupColors.muted, fontSize: 12.5, fontFeatures: const [FontFeature.tabularFigures()])),
            ]),
          ),
          if (iTalk && talkState == 'talking')
            SizedBox(width: phone ? 90 : 160, height: 30, child: CustomPaint(painter: LiveLevelsPainter(levels.length > 60 ? levels.sublist(levels.length - 60) : levels, MagnupColors.danger)))
          else if (live && info.speakerState == 'talking')
            const _Pulse()
          else if (playing != null)
            IconButton(tooltip: l10n.replayPause, onPressed: onStopPlaying, icon: const Icon(Icons.stop_rounded)),
          if (onCut != null)
            Padding(
              padding: const EdgeInsetsDirectional.only(start: 6),
              child: TextButton.icon(
                onPressed: onCut,
                style: TextButton.styleFrom(foregroundColor: MagnupColors.danger, minimumSize: const Size(44, 44)),
                icon: const Icon(Icons.mic_off_rounded, size: 18),
                label: Text(l10n.pttCut),
              ),
            ),
        ]),
      ),
    );
  }
}

/// Moving bars while someone else talks (their sound arrives when they let go).
class _Pulse extends StatefulWidget {
  const _Pulse();

  @override
  State<_Pulse> createState() => _PulseState();
}

class _PulseState extends State<_Pulse> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1100))..repeat();

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (MediaQuery.of(context).disableAnimations) {
      return Icon(Icons.graphic_eq_rounded, color: MagnupColors.danger);
    }
    return AnimatedBuilder(
      animation: _c,
      builder: (ctx, _) => SizedBox(
        width: 44,
        height: 28,
        child: Row(mainAxisAlignment: MainAxisAlignment.spaceEvenly, children: [
          for (var i = 0; i < 5; i++)
            Container(
              width: 4,
              height: 6 + 20 * (0.5 + 0.5 * math.sin((_c.value * 2 * math.pi) + i * 1.3)).abs(),
              decoration: BoxDecoration(color: MagnupColors.danger, borderRadius: BorderRadius.circular(2)),
            ),
        ]),
      ),
    );
  }
}

class _MissedBar extends StatelessWidget {
  const _MissedBar({required this.count, required this.totalMs, required this.onPlay, required this.onHeard});
  final int count;
  final int totalMs;
  final VoidCallback onPlay;
  final VoidCallback onHeard;

  @override
  Widget build(BuildContext context) {
    final phone = MediaQuery.sizeOf(context).width < 600;
    return Container(
      margin: EdgeInsets.fromLTRB(phone ? 10 : 18, 0, phone ? 10 : 18, 4),
      padding: const EdgeInsetsDirectional.fromSTEB(14, 6, 6, 6),
      decoration: BoxDecoration(color: MagnupColors.accent.withValues(alpha: 0.12), borderRadius: BorderRadius.circular(12)),
      child: Row(children: [
        Icon(Icons.history_rounded, size: 18, color: MagnupColors.accent),
        const SizedBox(width: 8),
        Expanded(
          child: phone
              ? Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                  Text(l10n.pttMissed, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 13.5)),
                  Text(l10n.pttMissedCount(count, mmss(totalMs)), maxLines: 1, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
                ])
              : Text(l10n.pttMissedLine(count, mmss(totalMs)),
                  maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13.5)),
        ),
        TextButton(onPressed: onHeard, style: TextButton.styleFrom(minimumSize: const Size(44, 40)), child: Text(phone ? l10n.tourSkip : l10n.pttMarkHeard)),
        FilledButton.icon(
          onPressed: onPlay,
          style: FilledButton.styleFrom(minimumSize: const Size(44, 40)),
          icon: const Icon(Icons.play_arrow_rounded, size: 18),
          label: Text(l10n.pttPlayAll),
        ),
      ]),
    );
  }
}

class _ClipRow extends StatelessWidget {
  const _ClipRow({required this.line, required this.heard, required this.playing, required this.queued, required this.pos, required this.onTap});
  final ChatLine line;
  final bool heard;
  final bool playing;
  final bool queued;
  final Duration pos;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final dur = PttController.durationOf(line);
    final wave = PttController.waveformOf(line);
    final name = line.isSelf ? l10n.youSubject : (line.from ?? '');
    final frac = playing && dur > 0 ? (pos.inMilliseconds / dur).clamp(0.0, 1.0) : 0.0;
    return Semantics(
      button: true,
      label: '$name, ${hhmm(line.time)}, ${mmss(dur)}${heard ? '' : ', ${l10n.pttUnheard}'}${playing ? ', ${l10n.pttPlaying}' : ''}',
      hint: playing ? l10n.pttTapStop : l10n.pttTapListen,
      excludeSemantics: true,
      child: Material(
        color: playing ? MagnupColors.accent.withValues(alpha: 0.10) : Colors.transparent,
        borderRadius: BorderRadius.circular(12),
        child: InkWell(
          borderRadius: BorderRadius.circular(12),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
            child: Row(children: [
              NickAvatar(nick: line.from ?? '', size: 34),
              const SizedBox(width: 10),
              SizedBox(
                width: 110,
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Row(children: [
                    Flexible(child: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontWeight: heard ? FontWeight.w500 : FontWeight.w700))),
                    if (!heard) ...[
                      const SizedBox(width: 5),
                      Container(width: 7, height: 7, decoration: BoxDecoration(color: MagnupColors.accent, shape: BoxShape.circle)),
                    ],
                  ]),
                  Text('${hhmm(line.time)} · ${mmss(dur)}', style: TextStyle(fontSize: 12, color: MagnupColors.muted, fontFeatures: const [FontFeature.tabularFigures()])),
                ]),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: SizedBox(
                  height: 28,
                  child: CustomPaint(painter: _MiniWave(wave.isEmpty ? List.filled(32, 60) : wave, frac, MagnupColors.accent, MagnupColors.muted.withValues(alpha: heard ? 0.35 : 0.6))),
                ),
              ),
              const SizedBox(width: 6),
              Icon(playing ? Icons.pause_circle_filled_rounded : (queued ? Icons.queue_music_rounded : Icons.play_circle_fill_rounded),
                  size: 32, color: playing || !heard ? MagnupColors.accent : MagnupColors.muted),
            ]),
          ),
        ),
      ),
    );
  }
}

class _MiniWave extends CustomPainter {
  _MiniWave(this.bars, this.progress, this.on, this.off);
  final List<int> bars;
  final double progress;
  final Color on;
  final Color off;

  @override
  void paint(Canvas canvas, Size size) {
    final n = bars.length;
    if (n == 0) return;
    final w = size.width / n;
    final p = Paint()
      ..strokeCap = StrokeCap.round
      ..strokeWidth = (w * 0.55).clamp(1.5, 3.5);
    for (var i = 0; i < n; i++) {
      final h = (bars[i] / 255).clamp(0.08, 1.0) * size.height;
      final x = i * w + w / 2;
      p.color = (i + 0.5) / n <= progress ? on : off;
      canvas.drawLine(Offset(x, (size.height - h) / 2), Offset(x, (size.height + h) / 2), p);
    }
  }

  @override
  bool shouldRepaint(_MiniWave old) => old.progress != progress || old.bars != bars || old.off != off;
}

class _Empty extends StatelessWidget {
  const _Empty({required this.phone, required this.canTalk});
  final bool phone;
  final bool canTalk;

  @override
  Widget build(BuildContext context) => Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Icon(Icons.cell_tower_rounded, size: 44, color: MagnupColors.muted),
            const SizedBox(height: 10),
            Text(l10n.pttNoClips, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 16)),
            const SizedBox(height: 4),
            Text(
              canTalk
                  ? l10n.pttFirstTalk
                  : l10n.pttSomeoneTalks,
              textAlign: TextAlign.center,
              style: TextStyle(color: MagnupColors.muted),
            ),
          ]),
        ),
      );
}

class _TalkButton extends StatelessWidget {
  const _TalkButton({
    required this.phone,
    required this.enabled,
    required this.active,
    required this.sending,
    required this.label,
    required this.notice,
    required this.onDown,
    required this.onUp,
  });
  final bool phone;
  final bool enabled;
  final bool active;
  final bool sending;
  final String label;
  final String? notice;
  final VoidCallback onDown;
  final VoidCallback onUp;

  @override
  Widget build(BuildContext context) {
    final size = phone ? 112.0 : 92.0;
    final color = !enabled ? MagnupColors.muted.withValues(alpha: 0.35) : (active ? MagnupColors.danger : MagnupColors.accent);
    final anim = MediaQuery.of(context).disableAnimations ? Duration.zero : const Duration(milliseconds: 140);
    return SafeArea(
      top: false,
      child: Padding(
        padding: EdgeInsets.fromLTRB(16, 6, 16, phone ? 14 : 18),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          if (notice != null)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Text(notice!, textAlign: TextAlign.center, style: TextStyle(color: MagnupColors.danger, fontSize: 13)),
            ),
          Semantics(
            button: true,
            enabled: enabled,
            label: l10n.pttLabel,
            hint: enabled ? l10n.pttHint : label,
            child: Listener(
              onPointerDown: enabled ? (_) => onDown() : null,
              onPointerUp: enabled || active ? (_) => onUp() : null,
              onPointerCancel: enabled || active ? (_) => onUp() : null,
              child: AnimatedContainer(
                duration: anim,
                width: active ? size * 1.08 : size,
                height: active ? size * 1.08 : size,
                decoration: BoxDecoration(
                  color: color,
                  shape: BoxShape.circle,
                  boxShadow: active ? [BoxShadow(color: MagnupColors.danger.withValues(alpha: 0.45), blurRadius: 24, spreadRadius: 4)] : null,
                ),
                child: Center(
                  child: sending
                      ? SizedBox(width: 30, height: 30, child: CircularProgressIndicator(strokeWidth: 3, color: MagnupColors.onAccent))
                      : Icon(enabled || active ? Icons.mic_rounded : Icons.lock_rounded, size: size * 0.42, color: enabled || active ? MagnupColors.onAccent : MagnupColors.muted),
                ),
              ),
            ),
          ),
          const SizedBox(height: 8),
          Text(label, textAlign: TextAlign.center, maxLines: 2, style: TextStyle(fontSize: 13, color: MagnupColors.muted, fontWeight: FontWeight.w600)),
        ]),
      ),
    );
  }
}
