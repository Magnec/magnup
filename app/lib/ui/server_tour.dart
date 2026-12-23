// The short tour a person sees the first time they enter a Magnup server
// (karar 0041): where the channels are, how to write, talk, call and find
// their profile. Shown once per server and account; reopened from the
// profile menu ("Nasıl kullanılır?").

import 'package:flutter/material.dart';

import '../core/models.dart';
import '../core/plat/plat.dart' as plat;
import 'account_ui.dart';
import 'scope.dart';
import 'server_brand.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

Future<void> showServerTour(BuildContext context, String accountId) async {
  final app = AppScope.of(context);
  final phone = MediaQuery.sizeOf(context).width < 600;
  final page = _ServerTour(accountId: accountId, phone: phone);
  await showDialog<void>(
    context: context,
    barrierDismissible: false,
    builder: (_) => phone ? Dialog.fullscreen(backgroundColor: MagnupColors.bg, child: page) : Dialog(
      backgroundColor: MagnupColors.panel,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(18)),
      child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 500, maxHeight: 680), child: page),
    ),
  );
  app.finishTour(accountId);
}

class _Tip {
  const _Tip(this.icon, this.text);
  final IconData icon;
  final String text;
}

class _Step {
  const _Step(this.icon, this.title, this.lead, this.tips);
  final IconData icon;
  final String title, lead;
  final List<_Tip> tips;
}

class _ServerTour extends StatefulWidget {
  const _ServerTour({required this.accountId, required this.phone});
  final String accountId;
  final bool phone;

  @override
  State<_ServerTour> createState() => _ServerTourState();
}

class _ServerTourState extends State<_ServerTour> {
  final _pages = PageController();
  int _at = 0;

  @override
  void dispose() {
    _pages.dispose();
    super.dispose();
  }

  AccountSession? get _session => AppScope.of(context).sessions[widget.accountId];

  List<_Step> _steps(BuildContext context) {
    final s = AppScope.of(context).sessions[widget.accountId];
    final server = s?.network ?? 'sunucu';
    final all = [for (final b in s?.buffers.values ?? const Iterable.empty()) if (b.isChannel && b.joined) b];
    final channels = [for (final b in all) if (!b.voiceRoom) b.name];
    final rooms = [for (final b in all) if (b.voiceRoom) b.name];
    final rules = (s?.safety['rules'] as String? ?? '').trim().isNotEmpty;
    final mustAccept = const {'rules', 'both'}.contains(s?.safety['verification']);
    final phone = widget.phone;
    final touch = phone || plat.isMobileWeb;
    return [
      // The server's own welcome text, when it has one (karar 0046).
      _Step(Icons.waving_hand_outlined, l10n.tourWelcome(server), s?.brandWelcome ?? l10n.tourWelcomeSub, [
        if (channels.isNotEmpty) _Tip(Icons.tag, l10n.tourInChannels(channels.join(', '))),
        if (rooms.isNotEmpty) _Tip(Icons.volume_up_outlined, l10n.tourVoiceRooms(rooms.join(', '))),
        if (rules) _Tip(Icons.gavel_outlined, mustAccept ? l10n.tourRulesAccept : l10n.tourRules),
        _Tip(Icons.lock_outline, l10n.tourData),
      ]),
      _Step(Icons.forum_outlined, l10n.tourChannels, phone ? l10n.tourChannelsPhone : l10n.tourChannelsDesk, [
        _Tip(Icons.tag, l10n.tourText),
        _Tip(Icons.volume_up_outlined, l10n.tourVoice),
        _Tip(Icons.search, touch ? l10n.tourSearchTouch : l10n.tourSearchKeys),
      ]),
      _Step(Icons.edit_outlined, l10n.tourWriting, l10n.tourWritingSub, [
        _Tip(Icons.alternate_email, l10n.tourMention),
        _Tip(Icons.add_circle_outline, touch ? l10n.tourAttachTouch : l10n.tourAttachDesk),
        _Tip(Icons.reply_outlined, touch ? l10n.tourReplyTouch : l10n.tourReplyDesk),
      ]),
      _Step(Icons.headset_mic_outlined, l10n.tourVoiceTitle, l10n.tourVoiceSub, [
        _Tip(Icons.mic_off_outlined, l10n.tourVoiceMute),
        if (!touch) _Tip(Icons.screen_share_outlined, l10n.tourScreen),
        _Tip(Icons.signal_cellular_alt, l10n.tourSignal),
      ]),
      _Step(Icons.person_outline, l10n.tourPeople, l10n.tourPeopleSub, [
        _Tip(Icons.group_outlined, touch ? l10n.tourMembersTouch : l10n.tourMembersDesk),
        _Tip(Icons.account_circle_outlined, phone ? l10n.tourAccountPhone : l10n.tourAccountDesk),
        _Tip(Icons.help_outline, l10n.tourAgain),
      ]),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final steps = _steps(context);
    final last = _at == steps.length - 1;
    final pad = widget.phone ? const EdgeInsets.fromLTRB(22, 12, 22, 18) : const EdgeInsets.fromLTRB(28, 18, 28, 22);
    return SafeArea(
      child: Padding(
        padding: pad,
        child: Column(children: [
          SizedBox(height: 48, child: Row(children: [
            Text('${_at + 1} / ${steps.length}', style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
            const Spacer(),
            if (!last) TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(l10n.tourSkip)),
          ])),
          Expanded(
            child: PageView(
              controller: _pages,
              onPageChanged: (i) => setState(() => _at = i),
              children: [for (final st in steps) _page(st)],
            ),
          ),
          Row(mainAxisAlignment: MainAxisAlignment.center, children: [
            for (var i = 0; i < steps.length; i++)
              AnimatedContainer(
                duration: const Duration(milliseconds: 200),
                margin: const EdgeInsets.symmetric(horizontal: 3),
                width: i == _at ? 22 : 7,
                height: 7,
                decoration: BoxDecoration(color: i == _at ? MagnupColors.accent : MagnupColors.border, borderRadius: BorderRadius.circular(4)),
              ),
          ]),
          const SizedBox(height: 16),
          Row(children: [
            if (_at > 0)
              OutlinedButton(
                style: OutlinedButton.styleFrom(minimumSize: const Size(0, 48)),
                onPressed: () => _pages.previousPage(duration: const Duration(milliseconds: 250), curve: Curves.easeOut),
                child: const Icon(Icons.arrow_back, size: 20),
              ),
            if (_at > 0) const SizedBox(width: 10),
            if (last) ...[
              Expanded(
                child: OutlinedButton(
                  style: OutlinedButton.styleFrom(minimumSize: const Size(0, 48)),
                  onPressed: () async {
                    Navigator.of(context).pop();
                    await showAccountDialog(context, widget.accountId);
                  },
                  child: Text(l10n.tourEditProfile),
                ),
              ),
              const SizedBox(width: 10),
            ],
            Expanded(
              child: FilledButton(
                style: FilledButton.styleFrom(minimumSize: const Size(0, 48), backgroundColor: MagnupColors.accent, foregroundColor: MagnupColors.onAccent),
                onPressed: last ? () => Navigator.of(context).pop() : () => _pages.nextPage(duration: const Duration(milliseconds: 250), curve: Curves.easeOut),
                child: Text(last ? l10n.tourLetsGo : l10n.commonNext2),
              ),
            ),
          ]),
        ]),
      ),
    );
  }

  Widget _page(_Step st) {
    return SingleChildScrollView(
      padding: const EdgeInsets.symmetric(vertical: 12),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        SizedBox(height: widget.phone ? 24 : 8),
        if (st.icon == Icons.waving_hand_outlined && _session?.brandIcon != null)
          ServerLogo(session: _session!, size: 64, radius: 18)
        else
          Container(
            width: 64,
            height: 64,
            decoration: BoxDecoration(color: MagnupColors.accent.withValues(alpha: 0.14), borderRadius: BorderRadius.circular(18)),
            child: Icon(st.icon, size: 32, color: MagnupColors.accent),
          ),
        const SizedBox(height: 20),
        Text(st.title, style: TextStyle(color: MagnupColors.text, fontSize: 22, fontWeight: FontWeight.w800, height: 1.2)),
        const SizedBox(height: 8),
        Text(st.lead, style: TextStyle(color: MagnupColors.muted, fontSize: 15, height: 1.4)),
        const SizedBox(height: 22),
        for (final t in st.tips)
          Container(
            margin: const EdgeInsets.only(bottom: 10),
            padding: const EdgeInsets.all(14),
            decoration: BoxDecoration(
              color: widget.phone ? MagnupColors.panel : MagnupColors.panel2,
              borderRadius: BorderRadius.circular(14),
              border: Border.all(color: MagnupColors.border),
            ),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Icon(t.icon, size: 22, color: MagnupColors.accent),
              const SizedBox(width: 12),
              Expanded(child: Text(t.text, style: TextStyle(color: MagnupColors.text, fontSize: 14.5, height: 1.4))),
            ]),
          ),
      ]),
    );
  }
}
