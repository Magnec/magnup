// Android's microphone permission (5.3.1): asked once after the first login, so the first call
// does not wait for it; and when it was refused, the way to allow it.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../l10n/l10n.dart';
import 'theme.dart';

Future<void> showMicQuestion(BuildContext context, AppState app) => showDialog<void>(
      context: context,
      builder: (c) => _dialog(c, l10n.micAskTitle, l10n.micAskText, l10n.commonLater, l10n.micAskAllow, () => app.mobile.askMic()),
    );

Future<void> showMicRefused(BuildContext context, AppState app) => showDialog<void>(
      context: context,
      builder: (c) => _dialog(c, l10n.micRefusedTitle, l10n.micRefusedText, l10n.commonClose, l10n.micOpenSettings, app.mobile.openAppSettings),
    );

Widget _dialog(BuildContext c, String title, String text, String no, String yes, VoidCallback onYes) => AlertDialog(
      icon: Icon(Icons.mic_rounded, color: MagnupColors.accent, size: 32),
      title: Text(title, textAlign: TextAlign.center),
      content: Text(text, style: TextStyle(color: MagnupColors.muted, height: 1.45)),
      scrollable: true,
      actions: [
        TextButton(onPressed: () => Navigator.of(c).pop(), child: Text(no)),
        FilledButton(
          key: const Key('micYes'),
          onPressed: () {
            Navigator.of(c).pop();
            onYes();
          },
          child: Text(yes),
        ),
      ],
    );
