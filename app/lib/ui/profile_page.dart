// Profile: avatar, nick, alternative nick, real name, about (karar 0027).

import 'package:flutter/material.dart';

import '../core/plat/plat.dart' as plat;

import '../core/app_state.dart';
import '../core/avatar.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

final nickPattern = RegExp(r'^[A-Za-z\[\]\\`_^{|}][A-Za-z0-9\[\]\\`_^{|}-]{0,29}$');

String? validateNick(String? v, {bool required = true}) {
  final t = (v ?? '').trim();
  if (t.isEmpty) return required ? l10n.profileNickRequired : null;
  if (!nickPattern.hasMatch(t)) {
    return l10n.profileNickInvalid;
  }
  return null;
}

/// Avatar with change / remove buttons.
class AvatarEditor extends StatefulWidget {
  const AvatarEditor({super.key, required this.nick, this.size = 112});
  final String nick;
  final double size;

  @override
  State<AvatarEditor> createState() => _AvatarEditorState();
}

class _AvatarEditorState extends State<AvatarEditor> {
  bool _busy = false;

  Future<void> _pick(AppState app) async {
    setState(() => _busy = true);
    final path = await pickAndSaveAvatar(app.dataDir);
    if (!mounted) return;
    setState(() => _busy = false);
    if (path != null) {
      app.setAvatar(path);
    }
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    return Column(mainAxisSize: MainAxisSize.min, children: [
      Stack(children: [
        NickAvatar(
          key: ValueKey(app.avatarSerial),
          nick: widget.nick.isEmpty ? '?' : widget.nick,
          size: widget.size,
          imagePath: app.avatarPath,
        ),
        PositionedDirectional(
          end: 0,
          bottom: 0,
          child: Material(
            color: MagnupColors.accent,
            shape: const CircleBorder(),
            child: InkWell(
              customBorder: const CircleBorder(),
              onTap: _busy ? null : () => _pick(app),
              child: Padding(
                padding: const EdgeInsets.all(8),
                child: _busy
                    ? SizedBox(
                        width: 18,
                        height: 18,
                        child: CircularProgressIndicator(strokeWidth: 2, color: MagnupColors.onAccent),
                      )
                    : Icon(Icons.photo_camera_outlined, size: 18, color: MagnupColors.onAccent),
              ),
            ),
          ),
        ),
      ]),
      const SizedBox(height: 10),
      Wrap(alignment: WrapAlignment.center, children: [
        TextButton(onPressed: _busy ? null : () => _pick(app), child: Text(l10n.profilePickImage)),
        if (app.avatarPath != null) TextButton(onPressed: () => app.setAvatar(null), child: Text(l10n.commonRemove)),
      ]),
      Text(
        app.shareIrcAvatar && !plat.isWeb
            ? l10n.profileAvatarHelpIrc
            : l10n.profileAvatarHelp,
        textAlign: TextAlign.center,
        style: TextStyle(fontSize: 12, color: MagnupColors.muted),
      ),
      if (!plat.isWeb)
        SwitchListTile(
          dense: true,
          contentPadding: EdgeInsets.zero,
          value: app.shareIrcAvatar,
          onChanged: app.setShareIrcAvatar,
          title: Text(l10n.profileShareIrc),
          subtitle: Text(l10n.profileShareIrcOff),
        ),
    ]);
  }
}

/// The text fields of the profile. Used by the profile page and onboarding.
class ProfileFields extends StatelessWidget {
  const ProfileFields({
    super.key,
    required this.nick,
    required this.altNick,
    required this.realName,
    required this.about,
    this.onChanged,
  });

  final TextEditingController nick, altNick, realName, about;
  final VoidCallback? onChanged;

  @override
  Widget build(BuildContext context) {
    return Column(children: [
      TextFormField(
        controller: nick,
        decoration: InputDecoration(labelText: l10n.profileNickLabel, prefixIcon: const Icon(Icons.alternate_email)),
        validator: validateNick,
        autovalidateMode: AutovalidateMode.onUserInteraction,
        onChanged: (_) => onChanged?.call(),
      ),
      const SizedBox(height: 12),
      TextFormField(
        controller: altNick,
        decoration: InputDecoration(
          labelText: l10n.profileAltNick,
          helperText: l10n.profileAltNickHelp,
          prefixIcon: const Icon(Icons.swap_horiz),
        ),
        validator: (v) => validateNick(v, required: false),
        autovalidateMode: AutovalidateMode.onUserInteraction,
      ),
      const SizedBox(height: 12),
      TextFormField(
        controller: realName,
        decoration: InputDecoration(
          labelText: l10n.profileRealName,
          helperText: l10n.profileRealNameHelp,
          prefixIcon: const Icon(Icons.badge_outlined),
        ),
      ),
      const SizedBox(height: 12),
      TextFormField(
        controller: about,
        maxLines: 3,
        maxLength: 200,
        decoration: InputDecoration(labelText: l10n.profileAbout, prefixIcon: const Icon(Icons.edit_note)),
      ),
    ]);
  }
}

class ProfilePage extends StatelessWidget {
  const ProfilePage({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(l10n.profileTitle)),
      body: const Center(
        child: SingleChildScrollView(padding: EdgeInsets.all(24), child: ProfileSection()),
      ),
    );
  }
}

/// Profile form with its own save button (settings page and profile page).
class ProfileSection extends StatefulWidget {
  const ProfileSection({super.key});

  @override
  State<ProfileSection> createState() => _ProfileSectionState();
}

class _ProfileSectionState extends State<ProfileSection> {
  final _form = GlobalKey<FormState>();
  late final TextEditingController _nick, _alt, _real, _about;
  bool _init = false;
  bool _dirty = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_init) return;
    _init = true;
    final app = AppScope.of(context);
    final fallback = app.current?.nick ?? app.current?.info.settings.nick ?? '';
    _nick = TextEditingController(text: app.profileNick.isEmpty ? fallback : app.profileNick);
    _alt = TextEditingController(text: app.profileAltNick);
    _real = TextEditingController(text: app.profileRealName);
    _about = TextEditingController(text: app.profileAbout);
    for (final c in [_alt, _real, _about]) {
      c.addListener(() {
        if (!_dirty) setState(() => _dirty = true);
      });
    }
  }

  @override
  void dispose() {
    for (final c in [_nick, _alt, _real, _about]) {
      c.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    return ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 720),
      child: Form(
        key: _form,
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          LayoutBuilder(builder: (context, box) {
            final fields = ProfileFields(
              nick: _nick,
              altNick: _alt,
              realName: _real,
              about: _about,
              onChanged: () => setState(() => _dirty = true),
            );
            // On a phone the picture goes above the fields instead of beside them.
            if (box.maxWidth < 560) {
              return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Center(child: SizedBox(width: 220, child: AvatarEditor(nick: _nick.text))),
                const SizedBox(height: 20),
                fields,
              ]);
            }
            return Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              SizedBox(width: 220, child: AvatarEditor(nick: _nick.text)),
              const SizedBox(width: 28),
              Expanded(child: fields),
            ]);
          }),
          const SizedBox(height: 8),
          Text(
            l10n.profileDefaultsNote,
            style: TextStyle(fontSize: 12.5, color: MagnupColors.muted),
          ),
          const SizedBox(height: 16),
          Align(
            alignment: AlignmentDirectional.centerEnd,
            child: FilledButton.icon(
              onPressed: _dirty
                  ? () {
                      if (!_form.currentState!.validate()) return;
                      app.saveProfile(nick: _nick.text, altNick: _alt.text, realName: _real.text, about: _about.text);
                      setState(() => _dirty = false);
                      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.profileSaved)));
                    }
                  : null,
              icon: const Icon(Icons.check, size: 18),
              label: Text(l10n.commonSave),
            ),
          ),
        ]),
      ),
    );
  }
}
