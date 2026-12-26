// What a Magnup message can carry besides text (karar 0039): a voice recording, a poll,
// a forwarded message, a forum post's title and tags, a reminder.

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:media_kit/media_kit.dart';

import '../core/links.dart';
import '../core/models.dart';
import 'bot_ui.dart';
import 'e2ee_media.dart' show playableUrl;
import 'games_ui.dart';
import 'theme.dart';
import '../l10n/l10n.dart';
import 'support_ui.dart' show SupportAskCard;

String mmss(int ms) {
  final s = (ms / 1000).round();
  return '${s ~/ 60}:${(s % 60).toString().padLeft(2, '0')}';
}

// ---------------------------------------------------------------- voice message

class VoiceMessagePlayer extends StatefulWidget {
  const VoiceMessagePlayer({super.key, required this.url, required this.duration, required this.waveform, this.mine = false, this.encrypted});
  final String url;

  /// An encrypted recording (karar 0047 §7): decrypted on the first play.
  final Attachment? encrypted;
  final int duration;
  final List<int> waveform;
  final bool mine;

  @override
  State<VoiceMessagePlayer> createState() => _VoiceMessagePlayerState();
}

class _VoiceMessagePlayerState extends State<VoiceMessagePlayer> {
  Player? _player;
  final List<StreamSubscription<dynamic>> _subs = [];
  bool _playing = false;
  Duration _pos = Duration.zero;
  double _rate = 1;

  @override
  void dispose() {
    for (final s in _subs) {
      s.cancel();
    }
    _player?.dispose();
    super.dispose();
  }

  Future<void> _toggle() async {
    var p = _player;
    if (p == null) {
      p = _player = Player();
      _subs.add(p.stream.playing.listen((v) => mounted ? setState(() => _playing = v) : null));
      _subs.add(p.stream.position.listen((v) => mounted ? setState(() => _pos = v) : null));
      _subs.add(p.stream.completed.listen((done) {
        if (done && mounted) {
          setState(() {
            _playing = false;
            _pos = Duration.zero;
          });
          _player?.seek(Duration.zero);
          _player?.pause();
        }
      }));
      var url = widget.url;
      final enc = widget.encrypted;
      // A server's address must be a web address (no local files or other protocols);
      // a decrypted recording is our own local file.
      if (enc == null && !isWebUrl(url)) {
        _player = null;
        await p.dispose();
        return;
      }
      if (enc != null) {
        final local = await playableUrl(enc);
        if (local == null) {
          _player = null;
          await p.dispose();
          if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.voiceMsgDecryptFailed)));
          return;
        }
        url = local;
      }
      await p.open(Media(url), play: false);
      await p.setRate(_rate);
    }
    await p.playOrPause();
  }

  void _seek(double frac) {
    final to = Duration(milliseconds: (widget.duration * frac).round());
    _player?.seek(to);
    setState(() => _pos = to);
  }

  @override
  Widget build(BuildContext context) {
    final frac = widget.duration == 0 ? 0.0 : (_pos.inMilliseconds / widget.duration).clamp(0.0, 1.0);
    final bars = widget.waveform.isEmpty ? List.filled(40, 60) : widget.waveform;
    return Container(
      margin: const EdgeInsets.only(top: 6),
      padding: const EdgeInsetsDirectional.fromSTEB(6, 6, 12, 6),
      constraints: const BoxConstraints(maxWidth: 420),
      decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(24), border: Border.all(color: MagnupColors.border)),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        IconButton.filled(tooltip: _playing ? l10n.a11yPause : l10n.a11yPlay, 
          onPressed: _toggle,
          style: IconButton.styleFrom(backgroundColor: MagnupColors.accent),
          icon: Icon(_playing ? Icons.pause_rounded : Icons.play_arrow_rounded, color: Colors.white),
        ),
        const SizedBox(width: 8),
        Expanded(
          child: LayoutBuilder(
            builder: (ctx, c) => GestureDetector(
              onTapDown: (d) => _seek(d.localPosition.dx / c.maxWidth),
              child: SizedBox(
                height: 34,
                child: CustomPaint(painter: _WavePainter(bars, frac, MagnupColors.accent, MagnupColors.muted.withValues(alpha: 0.5))),
              ),
            ),
          ),
        ),
        const SizedBox(width: 10),
        Text(mmss(_playing || _pos > Duration.zero ? _pos.inMilliseconds : widget.duration),
            style: TextStyle(fontSize: 12.5, color: MagnupColors.muted, fontFeatures: const [FontFeature.tabularFigures()])),
        const SizedBox(width: 6),
        InkWell(
          borderRadius: BorderRadius.circular(8),
          onTap: () {
            setState(() => _rate = _rate == 1 ? 1.5 : (_rate == 1.5 ? 2 : 1));
            _player?.setRate(_rate);
          },
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
            child: Text('${_rate == 1.5 ? '1.5' : _rate.toInt()}×', style: TextStyle(fontSize: 12.5, fontWeight: FontWeight.w700, color: MagnupColors.text)),
          ),
        ),
      ]),
    );
  }
}

class _WavePainter extends CustomPainter {
  _WavePainter(this.bars, this.progress, this.on, this.off);
  final List<int> bars;
  final double progress;
  final Color on;
  final Color off;

  @override
  void paint(Canvas canvas, Size size) {
    final n = bars.length;
    final w = size.width / n;
    final p = Paint()..strokeCap = StrokeCap.round;
    for (var i = 0; i < n; i++) {
      final h = (bars[i] / 255).clamp(0.08, 1.0) * size.height;
      p
        ..color = (i + 0.5) / n <= progress ? on : off
        ..strokeWidth = (w * 0.6).clamp(1.5, 4.0);
      final x = i * w + w / 2;
      canvas.drawLine(Offset(x, (size.height - h) / 2), Offset(x, (size.height + h) / 2), p);
    }
  }

  @override
  bool shouldRepaint(_WavePainter old) => old.progress != progress || old.bars != bars;
}

// ---------------------------------------------------------------- poll

class PollCard extends StatefulWidget {
  const PollCard({super.key, required this.poll, required this.onVote});
  final Map<String, dynamic> poll;
  final Future<String?> Function(List<int> options)? onVote;

  @override
  State<PollCard> createState() => _PollCardState();
}

class _PollCardState extends State<PollCard> {
  Set<int>? _picked;
  bool _busy = false;

  @override
  Widget build(BuildContext context) {
    final p = widget.poll;
    final options = (p['options'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    final mine = {for (final x in (p['mine'] as List<dynamic>? ?? [])) (x as num).toInt()};
    final multi = p['multi'] == true;
    final closed = p['closed'] == true || DateTime.now().millisecondsSinceEpoch >= ((p['ends'] as num?)?.toInt() ?? 0);
    final total = options.fold<int>(0, (a, o) => a + ((o['votes'] as num?)?.toInt() ?? 0));
    final voters = (p['voters'] as num?)?.toInt() ?? 0;
    final picked = _picked ?? mine;
    final showResults = closed || mine.isNotEmpty;
    final ends = DateTime.fromMillisecondsSinceEpoch((p['ends'] as num?)?.toInt() ?? 0);
    final left = ends.difference(DateTime.now());
    final maxVotes = options.fold<int>(0, (a, o) => ((o['votes'] as num?)?.toInt() ?? 0) > a ? (o['votes'] as num).toInt() : a);

    Future<void> send(Set<int> sel) async {
      if (widget.onVote == null) return;
      setState(() => _busy = true);
      final err = await widget.onVote!(sel.toList()..sort());
      if (!mounted) return;
      setState(() {
        _busy = false;
        _picked = null;
      });
      if (err != null) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
    }

    return Container(
      margin: const EdgeInsets.only(top: 6),
      padding: const EdgeInsets.all(14),
      constraints: const BoxConstraints(maxWidth: 520),
      decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(14), border: Border.all(color: MagnupColors.border)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Icon(Icons.poll_outlined, size: 18, color: MagnupColors.accent),
          const SizedBox(width: 8),
          Expanded(child: Text('${p['question'] ?? ''}', style: const TextStyle(fontSize: 15.5, fontWeight: FontWeight.w700))),
        ]),
        const SizedBox(height: 4),
        Text(multi ? l10n.pollPickMany : l10n.pollPickOne, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
        const SizedBox(height: 10),
        for (var i = 0; i < options.length; i++)
          Builder(builder: (_) {
            final votes = (options[i]['votes'] as num?)?.toInt() ?? 0;
            final pct = total == 0 ? 0.0 : votes / total;
            final who = (options[i]['who'] as List<dynamic>?)?.cast<String>();
            final sel = picked.contains(i);
            final win = closed && votes == maxVotes && votes > 0;
            return Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: Tooltip(
                message: who == null || who.isEmpty ? '' : who.join(', '),
                child: InkWell(
                  borderRadius: BorderRadius.circular(10),
                  onTap: closed || _busy || widget.onVote == null
                      ? null
                      : () {
                          final next = {...picked};
                          if (multi) {
                            next.contains(i) ? next.remove(i) : next.add(i);
                            setState(() => _picked = next);
                          } else {
                            send(mine.contains(i) ? <int>{} : {i});
                          }
                        },
                  child: Stack(children: [
                    if (showResults)
                      Positioned.fill(
                        child: FractionallySizedBox(
                          alignment: AlignmentDirectional.centerStart,
                          widthFactor: pct,
                          child: Container(decoration: BoxDecoration(color: MagnupColors.accent.withValues(alpha: win ? 0.35 : 0.18), borderRadius: BorderRadius.circular(10))),
                        ),
                      ),
                    Container(
                      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
                      decoration: BoxDecoration(border: Border.all(color: sel ? MagnupColors.accent : MagnupColors.border), borderRadius: BorderRadius.circular(10)),
                      child: Row(children: [
                        Icon(
                          multi ? (sel ? Icons.check_box : Icons.check_box_outline_blank) : (sel ? Icons.radio_button_checked : Icons.radio_button_off),
                          size: 18,
                          color: sel ? MagnupColors.accent : MagnupColors.muted,
                        ),
                        const SizedBox(width: 10),
                        Expanded(child: Text('${options[i]['text']}', style: TextStyle(fontWeight: win ? FontWeight.w700 : FontWeight.w500))),
                        if (showResults) Text('${(pct * 100).round()}%  ·  $votes', style: TextStyle(fontSize: 12.5, color: MagnupColors.muted)),
                      ]),
                    ),
                  ]),
                ),
              ),
            );
          }),
        const SizedBox(height: 4),
        Row(children: [
          Expanded(
            child: Text(
            '${l10n.pollVoters(voters)} · ${closed ? l10n.pollEnded : l10n.pollTimeLeft(left.inHours > 0 ? l10n.durHoursShort(left.inHours) : l10n.durMinutesShort(left.inMinutes.clamp(1, 59)))}${p['anonymous'] == true ? ' · ${l10n.pollAnonymous}' : ''}',
            style: TextStyle(fontSize: 12, color: MagnupColors.muted),
            ),
          ),
          if (multi && !closed && _picked != null)
            Flexible(child: FilledButton(onPressed: _busy ? null : () => send(_picked!), child: Text(l10n.pollVote, overflow: TextOverflow.ellipsis)))
          else if (!closed && mine.isNotEmpty && widget.onVote != null)
            Flexible(child: TextButton(onPressed: _busy ? null : () => send(<int>{}), child: Text(l10n.pollUndoVote, overflow: TextOverflow.ellipsis))),
        ]),
      ]),
    );
  }
}

// ---------------------------------------------------------------- forwarded message

class ForwardCard extends StatelessWidget {
  const ForwardCard({super.key, required this.forward, this.onOpen});
  final Map<String, dynamic> forward;
  final VoidCallback? onOpen;

  @override
  Widget build(BuildContext context) {
    final ts = DateTime.fromMillisecondsSinceEpoch((forward['ts'] as num?)?.toInt() ?? 0);
    final place = (forward['channel'] as String? ?? '').isEmpty ? l10n.forwardPrivate : forward['channel'] as String;
    final atts = (forward['attachments'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
    final voice = forward['voice'] as Map<String, dynamic>?;
    return InkWell(
      onTap: onOpen,
      borderRadius: BorderRadius.circular(10),
      child: Container(
        margin: const EdgeInsets.only(top: 6),
        padding: const EdgeInsets.fromLTRB(12, 8, 12, 10),
        constraints: const BoxConstraints(maxWidth: 560),
        decoration: BoxDecoration(
          border: Border(left: BorderSide(color: MagnupColors.muted.withValues(alpha: 0.6), width: 3)),
          color: MagnupColors.panel2.withValues(alpha: 0.6),
          borderRadius: const BorderRadius.horizontal(right: Radius.circular(10)),
        ),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Row(children: [
            Icon(Icons.shortcut_rounded, size: 15, color: MagnupColors.muted),
            const SizedBox(width: 6),
            Flexible(
              child: Text(l10n.forwardedFrom('${forward['from']}', place, '${ts.day}.${ts.month}.${ts.year}'),
                  overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
            ),
          ]),
          if ((forward['text'] as String? ?? '').isNotEmpty) ...[
            const SizedBox(height: 4),
            Text(forward['text'] as String, maxLines: 12, overflow: TextOverflow.ellipsis),
          ],
          if (voice != null && atts.isNotEmpty)
            VoiceMessagePlayer(
              url: atts.first['url'] as String,
              duration: (voice['duration'] as num?)?.toInt() ?? 0,
              waveform: [for (final x in (voice['waveform'] as List<dynamic>? ?? [])) (x as num).toInt()],
            )
          else
            for (final a in atts)
              Padding(
                padding: const EdgeInsets.only(top: 4),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  Icon(Icons.attach_file, size: 15, color: MagnupColors.muted),
                  const SizedBox(width: 4),
                  Flexible(child: Text('${a['name']}', overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.link))),
                ]),
              ),
        ]),
      ),
    );
  }
}

/// Title and tags of a forum post.
class ForumTitle extends StatelessWidget {
  const ForumTitle({super.key, required this.title, this.tags = const []});
  final String title;
  final List<String> tags;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(title, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w800)),
        if (tags.isNotEmpty) ...[
          const SizedBox(height: 4),
          Wrap(spacing: 6, runSpacing: 4, children: [for (final t in tags) TagChip(t)]),
        ],
      ]),
    );
  }
}

class TagChip extends StatelessWidget {
  const TagChip(this.text, {super.key, this.selected = false, this.onTap});
  final String text;
  final bool selected;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(20),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
          decoration: BoxDecoration(
            color: selected ? MagnupColors.accent.withValues(alpha: 0.2) : MagnupColors.panel2,
            borderRadius: BorderRadius.circular(20),
            border: Border.all(color: selected ? MagnupColors.accent : MagnupColors.border),
          ),
          child: Text(text, style: TextStyle(fontSize: 12, fontWeight: FontWeight.w600, color: selected ? MagnupColors.accent : MagnupColors.text)),
        ),
      );
}

/// The extras of `line`, in display order. `onVote` and `onJump` are null when not available.
List<Widget> lineExtras(
  ChatLine line, {
  Future<String?> Function(ChatLine line, List<int> options)? onVote,
  void Function(String target, int id)? onJump,
  Future<String?> Function(ChatLine line, String component, List<String>? values)? onComponent,
}) {
  final e = line.extra;
  final out = <Widget>[];
  if (line.poll != null) out.add(PollCard(poll: line.poll!, onVote: onVote == null ? null : (o) => onVote(line, o)));
  if (e == null) return out;
  // Bots' cards and buttons (karar 0047).
  for (final card in embedsOf(line)) {
    out.add(EmbedCard(embed: card));
  }
  final rows = e['components'];
  if (rows is List && rows.isNotEmpty) {
    out.add(ComponentRows(rows: rows, onClick: onComponent == null ? null : (id, values) => onComponent(line, id, values)));
  }
  final voice = e['voice'] as Map<String, dynamic>?;
  if (voice != null && line.attachments.isNotEmpty) {
    out.add(VoiceMessagePlayer(
      url: line.attachments.first.url,
      encrypted: line.attachments.first.enc != null ? line.attachments.first : null,
      duration: (voice['duration'] as num?)?.toInt() ?? 0,
      waveform: [for (final x in (voice['waveform'] as List<dynamic>? ?? [])) (x as num).toInt()],
      mine: line.isSelf,
    ));
  }
  final fwd = e['forward'] as Map<String, dynamic>?;
  if (fwd != null) {
    final ch = fwd['channel'] as String? ?? '';
    out.add(ForwardCard(forward: fwd, onOpen: ch.isEmpty || onJump == null ? null : () => onJump(ch, (fwd['id'] as num).toInt())));
  }
  final game = e['game'] as Map<String, dynamic>?;
  if (game != null && game['id'] is num) out.add(GameInviteCard(game: game));
  final ask = e['support_ask'];
  if (ask is Map<String, dynamic>) out.add(SupportAskCard(ask: ask));
  final rem = e['reminder'] as Map<String, dynamic>?;
  if (rem != null && rem['message'] != null && onJump != null) {
    out.add(Padding(
      padding: const EdgeInsets.only(top: 6),
      child: OutlinedButton.icon(
        onPressed: () => onJump(rem['target'] as String? ?? '', (rem['message'] as num).toInt()),
        icon: const Icon(Icons.north_east, size: 16),
        label: Text(l10n.msgGoTo),
      ),
    ));
  }
  return out;
}
