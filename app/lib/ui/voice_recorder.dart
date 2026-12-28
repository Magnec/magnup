// Recording a voice message (karar 0039): 16 kHz mono PCM from the microphone, saved as a
// WAV file, with a waveform of 48 bars. Works without extra tools on Linux (parecord),
// Android and in the browser.

import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:record/record.dart';

import '../core/plat/plat.dart' as plat;
import 'message_extras.dart' show mmss;
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

const _rate = 16000;
const _maxMs = 5 * 60 * 1000;

/// The sample rate of recordings (voice messages and telsiz clips).
const voiceSampleRate = _rate;

/// The loudest sample of a chunk of 16-bit PCM, 0–1.
double pcmPeak(Uint8List chunk) {
  final data = ByteData.sublistView(chunk);
  var peak = 0;
  for (var i = 0; i + 1 < chunk.length; i += 2) {
    final v = data.getInt16(i, Endian.little).abs();
    if (v > peak) peak = v;
  }
  return peak / 32768;
}

/// 48 bars (0–255) summing up the levels of a recording.
List<int> waveformBars(List<double> levels) {
  if (levels.isEmpty) return const [];
  const bars = 48;
  final out = <int>[];
  for (var b = 0; b < bars; b++) {
    final from = (b * levels.length / bars).floor();
    final to = math.max(from + 1, ((b + 1) * levels.length / bars).floor());
    var m = 0.0;
    for (var i = from; i < to && i < levels.length; i++) {
      m = math.max(m, levels[i]);
    }
    // A gentle curve so quiet speech still shows.
    out.add((math.sqrt(m) * 255).round().clamp(0, 255));
  }
  return out;
}

/// A WAV file (16 kHz mono, 16-bit) around raw PCM.
List<int> wavFile(Uint8List pcm) => [..._VoiceRecordBarState._wavHeader(pcm.length), ...pcm];

class VoiceRecording {
  VoiceRecording(this.path, this.durationMs, this.waveform);
  final String path;
  final int durationMs;
  final List<int> waveform;
}

/// The bar that replaces the message box while recording: time, live level, cancel, send.
class VoiceRecordBar extends StatefulWidget {
  const VoiceRecordBar({super.key, required this.onDone, required this.onCancel});
  final void Function(VoiceRecording rec) onDone;
  final VoidCallback onCancel;

  @override
  State<VoiceRecordBar> createState() => _VoiceRecordBarState();
}

class _VoiceRecordBarState extends State<VoiceRecordBar> {
  final _rec = AudioRecorder();
  final _pcm = BytesBuilder(copy: false);
  final List<double> _levels = [];
  StreamSubscription<Uint8List>? _sub;
  final _clock = Stopwatch();
  Timer? _tick;
  String? _error;

  @override
  void initState() {
    super.initState();
    _start();
  }

  Future<void> _start() async {
    try {
      if (!await _rec.hasPermission()) {
        if (!mounted) return;
        AppScope.read(context).micWasRefused();
        setState(() => _error = l10n.micNoPermission);
        return;
      }
      final stream = await _rec.startStream(const RecordConfig(encoder: AudioEncoder.pcm16bits, sampleRate: _rate, numChannels: 1));
      _clock.start();
      _sub = stream.listen((chunk) {
        _pcm.add(chunk);
        _levels.add(_level(chunk));
        if (_clock.elapsedMilliseconds >= _maxMs) _finish();
      });
      _tick = Timer.periodic(const Duration(milliseconds: 200), (_) => mounted ? setState(() {}) : null);
      setState(() {});
    } catch (e) {
      setState(() => _error = l10n.micOpenFailed(e));
    }
  }

  static double _level(Uint8List chunk) => pcmPeak(chunk);

  List<int> _waveform() => waveformBars(_levels);

  Future<void> _finish() async {
    if (!_clock.isRunning) return;
    _clock.stop();
    _tick?.cancel();
    await _rec.stop();
    await _sub?.cancel();
    final pcm = _pcm.takeBytes();
    final ms = (pcm.length / 2 / _rate * 1000).round();
    if (ms < 500) {
      widget.onCancel();
      return;
    }
    final path = '${await plat.tempDir()}${plat.pathSep}magnup-ses-${DateTime.now().millisecondsSinceEpoch}.wav';
    await plat.writeBytes(path, wavFile(pcm));
    widget.onDone(VoiceRecording(path, ms, _waveform()));
  }

  static List<int> _wavHeader(int dataLen) {
    final b = ByteData(44);
    void str(int at, String s) {
      for (var i = 0; i < s.length; i++) {
        b.setUint8(at + i, s.codeUnitAt(i));
      }
    }

    str(0, 'RIFF');
    b.setUint32(4, 36 + dataLen, Endian.little);
    str(8, 'WAVE');
    str(12, 'fmt ');
    b.setUint32(16, 16, Endian.little);
    b.setUint16(20, 1, Endian.little);
    b.setUint16(22, 1, Endian.little);
    b.setUint32(24, _rate, Endian.little);
    b.setUint32(28, _rate * 2, Endian.little);
    b.setUint16(32, 2, Endian.little);
    b.setUint16(34, 16, Endian.little);
    str(36, 'data');
    b.setUint32(40, dataLen, Endian.little);
    return b.buffer.asUint8List();
  }

  @override
  void dispose() {
    _tick?.cancel();
    _sub?.cancel();
    _rec.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final recent = _levels.length > 60 ? _levels.sublist(_levels.length - 60) : _levels;
    return Container(
      height: 56,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(12), border: Border.all(color: MagnupColors.danger.withValues(alpha: 0.6))),
      child: Row(children: [
        IconButton(
          tooltip: l10n.commonCancel,
          onPressed: () async {
            _clock.stop();
            await _rec.stop();
            widget.onCancel();
          },
          icon: Icon(Icons.delete_outline, color: MagnupColors.danger),
        ),
        if (_error != null)
          Expanded(child: Text(_error!, style: TextStyle(color: MagnupColors.danger)))
        else ...[
          _Blink(),
          const SizedBox(width: 8),
          Text(mmss(_clock.elapsedMilliseconds), style: const TextStyle(fontWeight: FontWeight.w700, fontFeatures: [FontFeature.tabularFigures()])),
          const SizedBox(width: 12),
          Expanded(
            child: SizedBox(
              height: 30,
              child: CustomPaint(painter: LiveLevelsPainter(recent, MagnupColors.accent)),
            ),
          ),
          const SizedBox(width: 8),
          Text(l10n.recorderMaxLength, style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
        ],
        const SizedBox(width: 8),
        IconButton.filled(
          tooltip: l10n.commonSend,
          onPressed: _error == null ? _finish : null,
          style: IconButton.styleFrom(backgroundColor: MagnupColors.accent),
          icon: const Icon(Icons.send_rounded, color: Colors.white),
        ),
      ]),
    );
  }
}

class _Blink extends StatefulWidget {
  @override
  State<_Blink> createState() => _BlinkState();
}

class _BlinkState extends State<_Blink> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 900))..repeat(reverse: true);

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => FadeTransition(
        opacity: _c,
        child: Container(width: 10, height: 10, decoration: BoxDecoration(color: MagnupColors.danger, shape: BoxShape.circle)),
      );
}

/// The last 60 live levels as bars, newest on the right.
class LiveLevelsPainter extends CustomPainter {
  LiveLevelsPainter(this.levels, this.color);
  final List<double> levels;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    const n = 60;
    final w = size.width / n;
    final p = Paint()
      ..color = color
      ..strokeCap = StrokeCap.round
      ..strokeWidth = (w * 0.55).clamp(1.5, 4.0);
    for (var i = 0; i < levels.length; i++) {
      final h = (math.sqrt(levels[i])).clamp(0.06, 1.0) * size.height;
      final x = (n - levels.length + i) * w + w / 2;
      canvas.drawLine(Offset(x, (size.height - h) / 2), Offset(x, (size.height + h) / 2), p);
    }
  }

  @override
  bool shouldRepaint(LiveLevelsPainter old) => true;
}
