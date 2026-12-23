// The connection state, always in sight (4.2, docs/OZELLIKLER-4-2.md): a strip over every
// window of a server that is not connected, with the seconds to the next try, the reason
// of the last failure and a "Retry now" button.

import 'dart:async';

import 'package:flutter/material.dart';

import '../core/models.dart';
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

class ConnBanner extends StatefulWidget {
  const ConnBanner({super.key, required this.session});
  final AccountSession session;

  @override
  State<ConnBanner> createState() => _ConnBannerState();
}

class _ConnBannerState extends State<ConnBanner> {
  Timer? _tick;

  @override
  void initState() {
    super.initState();
    // The countdown moves every second while it is on screen.
    _tick = Timer.periodic(const Duration(seconds: 1), (_) {
      if (mounted && widget.session.state == ConnState.reconnecting) setState(() {});
    });
  }

  @override
  void dispose() {
    _tick?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final s = widget.session;
    if (s.state == ConnState.connected) return const SizedBox.shrink();
    final host = s.isMagnup ? s.info.magnup!.host.replaceFirst(RegExp(r'^\w+://'), '') : s.info.settings.host;
    final left = s.reconnectAt == null ? (s.reconnectIn ?? 0) : s.reconnectAt!.difference(DateTime.now()).inSeconds.clamp(0, 3600);
    final (text, color, busy) = switch (s.state) {
      ConnState.connecting => (l10n.connBannerConnecting(host), MagnupColors.warning, true),
      ConnState.reconnecting => (l10n.connBannerRetry(left, s.reconnectAttempt), MagnupColors.warning, false),
      _ => (l10n.connBannerOffline(host), MagnupColors.muted, false),
    };
    return Semantics(
      liveRegion: true,
      label: text,
      child: Container(
        width: double.infinity,
        padding: const EdgeInsetsDirectional.fromSTEB(14, 6, 8, 6),
        color: color.withValues(alpha: 0.14),
        child: Row(children: [
          if (busy)
            SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2, color: color))
          else
            Icon(s.state == ConnState.reconnecting ? Icons.sync_problem_rounded : Icons.cloud_off_rounded, size: 16, color: color),
          const SizedBox(width: 10),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              ExcludeSemantics(child: Text(text, style: TextStyle(fontWeight: FontWeight.w600, fontSize: 13, color: MagnupColors.text))),
              if (s.lastError != null && s.state != ConnState.connecting)
                Text(s.lastError!, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
            ]),
          ),
          TextButton(
            onPressed: () => app.select(s.info.id, ''),
            child: Text(l10n.connShowLog),
          ),
          if (s.state != ConnState.connecting)
            FilledButton.tonal(
              onPressed: () {
                if (s.isMagnup) {
                  app.reconnectNow(s.info.id);
                } else {
                  if (s.state != ConnState.disconnected) app.disconnect(s.info.id);
                  app.connect(s.info.id);
                }
              },
              child: Text(l10n.connRetryNow),
            ),
        ]),
      ),
    );
  }
}
