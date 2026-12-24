// First-run welcome tour (karar 0027): welcome, profile, look, notifications,
// first server, done. Every step can be skipped.

import 'package:flutter/material.dart';

import '../core/models.dart';
import '../core/plat/plat.dart' as plat;
import 'brand.dart';
import 'magnup_ui.dart';
import 'profile_page.dart';
import 'scope.dart';
import 'server_dialog.dart';
import 'theme.dart';
import 'theme_page.dart';
import '../l10n/l10n.dart';

class OnboardingPage extends StatefulWidget {
  const OnboardingPage({super.key});

  @override
  State<OnboardingPage> createState() => _OnboardingPageState();
}

class _Network {
  const _Network(this.name, this.host, this.description);
  final String name, host, description;
}

List<_Network> get _networks => [
  // First suggestion (karar 0050): a Turkish network, TLS on 6697 like the others.
  _Network('Ayna', 'irc.ayna.org', l10n.obNetAyna),
  _Network('Libera.Chat', 'irc.libera.chat', l10n.obNetLibera),
  _Network('OFTC', 'irc.oftc.net', l10n.obNetOftc),
];

class _OnboardingPageState extends State<OnboardingPage> {
  static List<String> get _steps => [l10n.obStepWelcome, l10n.obStepProfile, l10n.obStepLook, l10n.obStepNotifications, l10n.obStepServer, l10n.obStepReady];
  int _step = 0;
  final _profileForm = GlobalKey<FormState>();
  late final TextEditingController _nick, _alt, _real, _about, _channels;
  bool _init = false;

  /// Index into _networks, -1 = own server (dialog), null = none.
  int? _network;
  bool _busy = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_init) return;
    _init = true;
    final app = AppScope.of(context);
    _nick = TextEditingController(text: app.profileNick);
    _alt = TextEditingController(text: app.profileAltNick);
    _real = TextEditingController(text: app.profileRealName);
    _about = TextEditingController(text: app.profileAbout);
    _channels = TextEditingController();
  }

  @override
  void dispose() {
    for (final c in [_nick, _alt, _real, _about, _channels]) {
      c.dispose();
    }
    super.dispose();
  }

  void _next() {
    final app = AppScope.of(context);
    if (_step == 1) {
      if (!_profileForm.currentState!.validate()) return;
      final alt = _alt.text.trim().isEmpty ? '${_nick.text.trim()}_' : _alt.text.trim();
      app.saveProfile(nick: _nick.text, altNick: alt, realName: _real.text, about: _about.text);
    }
    if (_step < _steps.length - 1) setState(() => _step++);
  }

  void _back() {
    if (_step > 0) setState(() => _step--);
  }

  Future<void> _finish() async {
    final app = AppScope.of(context);
    if (_network != null && _network! >= 0 && app.profileNick.isNotEmpty) {
      setState(() => _busy = true);
      final n = _networks[_network!];
      final settings = ServerSettings(
        host: n.host,
        port: 6697,
        tls: true,
        nick: app.profileNick,
        altNick: app.profileAltNick,
        realname: app.profileRealName.isEmpty ? 'Magnup' : app.profileRealName,
        autojoin: _channels.text
            .split(RegExp(r'[,\s]+'))
            .where((c) => c.isNotEmpty)
            .map((c) => c.startsWith('#') ? c : '#$c')
            .toList(),
      );
      await app.addAccount(n.name, settings);
    }
    app.finishOnboarding();
  }

  @override
  Widget build(BuildContext context) {
    final last = _step == _steps.length - 1;
    // On a phone the tour fills the screen (no floating card, no wasted margins).
    final phone = MediaQuery.sizeOf(context).width < 600;
    final content = Column(children: [
      _StepBar(steps: _steps, current: _step, compact: phone),
      Divider(height: 1, color: MagnupColors.border),
      Expanded(
        child: AnimatedSwitcher(
          duration: const Duration(milliseconds: 250),
          transitionBuilder: (child, a) => FadeTransition(
            opacity: a,
            child: SlideTransition(
              position: Tween(begin: const Offset(0.04, 0), end: Offset.zero).animate(a),
              child: child,
            ),
          ),
          child: KeyedSubtree(key: ValueKey(_step), child: _page()),
        ),
      ),
      Divider(height: 1, color: MagnupColors.border),
      Padding(
        padding: EdgeInsets.symmetric(horizontal: phone ? 12 : 24, vertical: phone ? 10 : 14),
        child: Row(children: [
          if (_step > 0)
            phone
                ? IconButton(onPressed: _back, tooltip: l10n.commonBack, icon: const Icon(Icons.arrow_back))
                : TextButton.icon(onPressed: _back, icon: const Icon(Icons.arrow_back), label: Text(l10n.commonBack)),
          const Spacer(),
          if (!last && _step > 0 && _step != 4)
            Flexible(
              child: TextButton(
                onPressed: () => setState(() => _step++),
                child: Text(l10n.obSkipShort, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted)),
              ),
            ),
          if (_step == 0)
            Flexible(
              child: TextButton(
                onPressed: () => AppScope.of(context).finishOnboarding(),
                child: Text(phone ? l10n.obSkipShort : l10n.obSkipSetup, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted)),
              ),
            ),
          const SizedBox(width: 8),
          Flexible(
            flex: 2,
            child: FilledButton.icon(
              onPressed: _busy ? null : (last ? _finish : _next),
              icon: Icon(last ? Icons.rocket_launch_outlined : Icons.arrow_forward),
              label: Text(last ? l10n.obStartMagnup : (_step == 0 ? l10n.tourLetsGo : l10n.sideContinue), maxLines: 1, overflow: TextOverflow.ellipsis),
              style: FilledButton.styleFrom(padding: EdgeInsets.symmetric(horizontal: phone ? 18 : 22, vertical: phone ? 14 : 16)),
            ),
          ),
        ]),
      ),
    ]);
    if (phone) {
      return Scaffold(backgroundColor: MagnupColors.panel, body: SafeArea(child: content));
    }
    return Scaffold(
      body: Container(
        color: MagnupColors.bg,
        child: SafeArea(
          child: Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 860, maxHeight: 720),
              child: Padding(
                padding: const EdgeInsets.all(24),
                child: Material(
                  color: MagnupColors.panel,
                  elevation: 12,
                  shadowColor: Colors.black54,
                  borderRadius: BorderRadius.circular(22),
                  clipBehavior: Clip.antiAlias,
                  child: content,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _page() => switch (_step) {
        0 => const _WelcomeStep(),
        1 => _profileStep(),
        2 => const _LookStep(),
        3 => const _NotifyStep(),
        4 => _serverStep(),
        _ => _DoneStep(network: _network != null && _network! >= 0 ? _networks[_network!].name : null),
      };

  Widget _profileStep() {
    return _StepPage(
      title: l10n.welcomeIntro,
      subtitle: l10n.obProfileSub,
      child: Form(
        key: _profileForm,
        child: LayoutBuilder(builder: (context, c) {
          final fields = ProfileFields(
            nick: _nick,
            altNick: _alt,
            realName: _real,
            about: _about,
            onChanged: () => setState(() {}),
          );
          // Narrow: the picture on top, the fields under it at full width.
          if (c.maxWidth < 560) {
            return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              AvatarEditor(nick: _nick.text),
              const SizedBox(height: 20),
              fields,
            ]);
          }
          return Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            SizedBox(width: 240, child: AvatarEditor(nick: _nick.text)),
            const SizedBox(width: 28),
            Expanded(child: fields),
          ]);
        }),
      ),
    );
  }

  Widget _serverStep() {
    Widget card(int? idx, IconData icon, String title, String desc, {VoidCallback? onTap}) {
      final selected = _network == idx;
      return Material(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(14),
        child: InkWell(
          borderRadius: BorderRadius.circular(14),
          onTap: onTap ?? () => setState(() => _network = idx),
          child: Container(
            padding: const EdgeInsets.all(14),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(14),
              border: Border.all(color: selected ? MagnupColors.accent : MagnupColors.border, width: selected ? 2 : 1),
            ),
            child: Row(children: [
              Icon(icon, color: selected ? MagnupColors.accent : MagnupColors.muted, size: 28),
              const SizedBox(width: 14),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(title, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
                  const SizedBox(height: 2),
                  Text(desc, style: TextStyle(color: MagnupColors.muted, fontSize: 13)),
                ]),
              ),
              if (selected) Icon(Icons.check_circle, color: MagnupColors.accent),
            ]),
          ),
        ),
      );
    }

    return _StepPage(
      title: l10n.obFirstServer,
      subtitle: plat.isWeb
          ? l10n.obFirstServerWeb
          : l10n.obFirstServerApp,
      child: Column(children: [
        // The official Magnup server first: sign up or sign in happens in its own window.
        card(-2, Icons.forum_rounded, l10n.obOfficial, l10n.obOfficialSub,
            onTap: () async {
          setState(() => _network = -2);
          await showMagnupAddDialog(context);
          if (!context.mounted) return;
          // Added (or already there): the tour can end here.
          if (AppScope.of(context).sessions.values.any((s) => s.isMagnup)) setState(() => _step = _steps.length - 1);
        }),
        const SizedBox(height: 10),
        // The browser cannot open IRC connections (karar 0039).
        if (!plat.isWeb)
        for (var i = 0; i < _networks.length; i++) ...[
          card(i, Icons.public, _networks[i].name, '${_networks[i].description} · ${_networks[i].host}'),
          const SizedBox(height: 10),
        ],
        card(-1, Icons.dns_outlined, l10n.obOther, plat.isWeb ? l10n.obOtherWeb : l10n.obOtherApp,
            onTap: () async {
          setState(() => _network = -1);
          await showServerDialog(context);
        }),
        const SizedBox(height: 10),
        card(null, Icons.schedule, l10n.obSkip, l10n.obSkipSub),
        if (_network != null && _network! >= 0) ...[
          const SizedBox(height: 16),
          TextField(
            controller: _channels,
            decoration: InputDecoration(
              labelText: l10n.obChannels,
              hintText: l10n.obChannelsHint,
              prefixIcon: const Icon(Icons.tag),
            ),
          ),
        ],
      ]),
    );
  }
}

class _StepBar extends StatelessWidget {
  const _StepBar({required this.steps, required this.current, this.compact = false});
  final List<String> steps;
  final int current;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    if (compact) {
      // Phone: "Adım 2 / 6 · Profil" and a segmented progress line; names never cut off.
      return Padding(
        padding: const EdgeInsets.fromLTRB(20, 14, 20, 12),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text.rich(
            TextSpan(children: [
              TextSpan(text: '${l10n.obStepOf(current + 1, steps.length)}  ·  ', style: TextStyle(color: MagnupColors.muted, fontWeight: FontWeight.w600)),
              TextSpan(text: steps[current], style: TextStyle(color: MagnupColors.text, fontWeight: FontWeight.w800)),
            ]),
            style: const TextStyle(fontSize: 13.5),
          ),
          const SizedBox(height: 10),
          Row(children: [
            for (var i = 0; i < steps.length; i++) ...[
              Expanded(
                child: AnimatedContainer(
                  duration: const Duration(milliseconds: 250),
                  height: 4,
                  decoration: BoxDecoration(
                    color: i <= current ? MagnupColors.accent : MagnupColors.border,
                    borderRadius: BorderRadius.circular(2),
                  ),
                ),
              ),
              if (i < steps.length - 1) const SizedBox(width: 6),
            ],
          ]),
        ]),
      );
    }
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 16, 24, 14),
      child: Row(children: [
        for (var i = 0; i < steps.length; i++) ...[
          Container(
            width: 26,
            height: 26,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: i <= current ? MagnupColors.accent : MagnupColors.panel2,
              border: Border.all(color: i <= current ? MagnupColors.accent : MagnupColors.border),
            ),
            child: i < current
                ? Icon(Icons.check, size: 15, color: MagnupColors.onAccent)
                : Text('${i + 1}',
                    style: TextStyle(
                      fontSize: 12,
                      fontWeight: FontWeight.w700,
                      color: i == current ? MagnupColors.onAccent : MagnupColors.muted,
                    )),
          ),
          const SizedBox(width: 8),
          // Only the current step keeps its name when space is short.
          if (i == current || MediaQuery.sizeOf(context).width >= 900)
            Flexible(
              flex: i == current ? 3 : 1,
              child: Text(steps[i],
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13,
                  fontWeight: i == current ? FontWeight.w700 : FontWeight.w400,
                  color: i == current ? MagnupColors.text : MagnupColors.muted,
                )),
            ),
          if (i < steps.length - 1)
            Expanded(
              child: Container(
                height: 2,
                margin: const EdgeInsets.symmetric(horizontal: 10),
                color: i < current ? MagnupColors.accent : MagnupColors.border,
              ),
            ),
        ],
      ]),
    );
  }
}

class _StepPage extends StatelessWidget {
  const _StepPage({required this.title, required this.subtitle, required this.child});
  final String title, subtitle;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final phone = MediaQuery.sizeOf(context).width < 600;
    return ListView(padding: phone ? const EdgeInsets.fromLTRB(20, 22, 20, 20) : const EdgeInsets.fromLTRB(36, 28, 36, 24), children: [
      Text(title, style: TextStyle(fontSize: phone ? 23 : 26, fontWeight: FontWeight.w800, letterSpacing: -0.4)),
      const SizedBox(height: 6),
      Text(subtitle, style: TextStyle(color: MagnupColors.muted, fontSize: 14.5, height: 1.4)),
      const SizedBox(height: 24),
      child,
    ]);
  }
}

class _WelcomeStep extends StatelessWidget {
  const _WelcomeStep();

  static List<(IconData, String, String)> get _features => [
    (Icons.forum_outlined, l10n.obFeatAll, l10n.obFeatAllSub),
    (Icons.graphic_eq_rounded, l10n.obFeatVoice, l10n.obFeatVoiceSub),
    (Icons.sports_esports_outlined, l10n.obFeatCommunity, l10n.obFeatCommunitySub),
    (Icons.palette_outlined, l10n.obFeatStyle, l10n.obFeatStyleSub),
  ];

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(builder: (context, c) {
      final phone = c.maxWidth < 560;
      Widget feature((IconData, String, String) f) => Container(
            padding: EdgeInsets.all(phone ? 14 : 16),
            decoration: BoxDecoration(
              color: MagnupColors.panel2,
              borderRadius: BorderRadius.circular(14),
              border: Border.all(color: MagnupColors.border),
            ),
            // A row on a phone (icon beside the text), a small card on wide screens.
            child: phone
                ? Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Icon(f.$1, color: MagnupColors.accent, size: 26),
                    const SizedBox(width: 14),
                    Expanded(
                      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                        Text(f.$2, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
                        const SizedBox(height: 3),
                        Text(f.$3, style: TextStyle(color: MagnupColors.muted, fontSize: 13, height: 1.35)),
                      ]),
                    ),
                  ])
                : Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Icon(f.$1, color: MagnupColors.accent, size: 28),
                    const SizedBox(height: 10),
                    Text(f.$2, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15)),
                    const SizedBox(height: 4),
                    Text(f.$3, style: TextStyle(color: MagnupColors.muted, fontSize: 13, height: 1.35)),
                  ]),
          );
      final title = Text(
        l10n.homeWelcome,
        textAlign: phone ? TextAlign.center : TextAlign.start,
        style: TextStyle(fontSize: phone ? 27 : 30, fontWeight: FontWeight.w800, letterSpacing: -0.5),
      );
      final tagline = Text(
        l10n.obTagline,
        textAlign: phone ? TextAlign.center : TextAlign.start,
        style: TextStyle(color: MagnupColors.muted, fontSize: 15, height: 1.4),
      );
      final cols = c.maxWidth >= 760 ? 4 : 2;
      final w = (c.maxWidth - 72 - 14 * (cols - 1)) / cols;
      return ListView(padding: phone ? const EdgeInsets.fromLTRB(20, 28, 20, 20) : const EdgeInsets.fromLTRB(36, 36, 36, 24), children: [
        if (phone) ...[
          const Center(child: MagnupMascot(size: 76)),
          const SizedBox(height: 16),
          title,
          const SizedBox(height: 6),
          tagline,
        ] else
          Row(children: [
            const MagnupMascot(size: 72),
            const SizedBox(width: 18),
            Expanded(child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [title, const SizedBox(height: 4), tagline])),
          ]),
        SizedBox(height: phone ? 24 : 32),
        if (phone)
          for (final f in _features) Padding(padding: const EdgeInsets.only(bottom: 10), child: feature(f))
        else
          Wrap(spacing: 14, runSpacing: 14, children: [for (final f in _features) SizedBox(width: w, child: ConstrainedBox(constraints: const BoxConstraints(minHeight: 150), child: feature(f)))]),
        SizedBox(height: phone ? 14 : 28),
        Text(
          l10n.obFewSteps,
          textAlign: phone ? TextAlign.center : TextAlign.start,
          style: TextStyle(color: MagnupColors.muted, fontSize: 13.5),
        ),
      ]);
    });
  }
}

class _LookStep extends StatelessWidget {
  const _LookStep();

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    return _StepPage(
      title: l10n.obLook,
      subtitle: l10n.obLookSub,
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        LayoutPicker(app: app),
        const SizedBox(height: 22),
        Text(l10n.obTheme, style: const TextStyle(fontWeight: FontWeight.w700)),
        const SizedBox(height: 10),
        ThemeGallery(app: app, compact: true),
      ]),
    );
  }
}

class _NotifyStep extends StatelessWidget {
  const _NotifyStep();

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    Widget tile(IconData icon, String title, String sub, bool value, ValueChanged<bool> onChanged) => Container(
          margin: const EdgeInsets.only(bottom: 10),
          decoration: BoxDecoration(
            color: MagnupColors.panel2,
            borderRadius: BorderRadius.circular(12),
            border: Border.all(color: MagnupColors.border),
          ),
          child: SwitchListTile(
            secondary: Icon(icon, color: MagnupColors.accent),
            title: Text(title, style: const TextStyle(fontWeight: FontWeight.w600)),
            subtitle: Text(sub),
            value: value,
            onChanged: onChanged,
          ),
        );
    return _StepPage(
      title: l10n.obNotif,
      subtitle: l10n.obNotifSub,
      child: Column(children: [
        tile(Icons.notifications_outlined, l10n.obPush, l10n.obPushSub,
            app.notificationsEnabled, app.setNotifications),
        tile(Icons.volume_up_outlined, l10n.obSound, l10n.obSoundSub, app.soundEnabled, app.setSound),
        tile(Icons.image_outlined, l10n.obPreviews, l10n.obPreviewsSub,
            app.previewsAuto, app.setPreviews),
        tile(Icons.vibration, l10n.obNudges, l10n.obNudgesSub,
            app.nudgesEnabled, app.setNudges),
      ]),
    );
  }
}

class _DoneStep extends StatelessWidget {
  const _DoneStep({this.network});
  final String? network;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final phone = MediaQuery.sizeOf(context).width < 600;
    Widget tip(String key, String text) => Padding(
          padding: const EdgeInsets.only(bottom: 10),
          child: Row(children: [
            // Same column width for every key so the explanations line up; the chip hugs its text.
            SizedBox(
              width: 132,
              child: Align(
              alignment: AlignmentDirectional.centerStart,
              child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
              decoration: BoxDecoration(
                color: MagnupColors.panel2,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: MagnupColors.border),
              ),
              child: FittedBox(fit: BoxFit.scaleDown, alignment: AlignmentDirectional.centerStart, child: Text(key, style: const TextStyle(fontFamily: 'JetBrainsMono', fontWeight: FontWeight.w700))),
            ))),
            const SizedBox(width: 12),
            Expanded(child: Text(text)),
          ]),
        );
    return _StepPage(
      title: app.profileNick.isEmpty ? l10n.obReady : l10n.obReadyNick(app.profileNick),
      subtitle: network == null
          ? (app.sessions.values.any((s) => s.isMagnup)
              ? l10n.obReadyMagnup
              : l10n.obReadyNoServer)
          : l10n.obReadyIrc(app.profileNick, network),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(l10n.obTips, style: const TextStyle(fontWeight: FontWeight.w700)),
        const SizedBox(height: 12),
        // Keyboard tips only where there is a keyboard.
        if (!phone) ...[
          tip('Ctrl+K', l10n.obTipCtrlK),
          tip('Tab', l10n.obTipTab),
        ],
        tip('/np', l10n.obTipNp),
        tip('/theme classic', l10n.obTipThemeCmd),
        tip(l10n.pageGames, l10n.obTipGames),
        tip(l10n.obNudge, l10n.obTipNudge),
      ]),
    );
  }
}
