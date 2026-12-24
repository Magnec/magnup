// "What's new" after an update (4.2, karar 0061 §D.5): once per new version, on the first
// start, a few highlights and a link to the blog post; again from Settings → About.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/links.dart' show openWebUrl;
import '../l10n/l10n.dart';
import 'theme.dart';

/// `4.2.0` → `4.2`.
String releaseOf(String version) {
  final parts = version.split(RegExp(r'[.+-]'));
  return parts.length >= 2 ? '${parts[0]}.${parts[1]}' : version;
}

/// The releases that have highlights: their icons and texts, and the blog post's name.
List<(IconData, String)>? whatsNewItems(String release) => switch (release) {
      '4.2' => [
          (Icons.desktop_windows_outlined, l10n.wn42Windows),
          (Icons.graphic_eq_rounded, l10n.wn42Calls),
          (Icons.lock_outline_rounded, l10n.wn42ChannelE2ee),
          (Icons.tag_rounded, l10n.wn42Channels),
          (Icons.receipt_long_outlined, l10n.wn42ConnLog),
          (Icons.bookmarks_outlined, l10n.wn42Saved),
          (Icons.perm_media_outlined, l10n.wn42Media),
          (Icons.event_available_outlined, l10n.wn42Calendar),
          (Icons.contrast_rounded, l10n.wn42Theme),
          (Icons.text_increase_rounded, l10n.wn42Text),
        ],
      _ => null,
    };

const _blogSlugs = {'4.2': 'magnup-4-2'};

/// The blog post of a release in the app's language (magnup.com/blog/… or /en/blog/…).
String? whatsNewBlogUrl(String release, String lang) {
  final slug = _blogSlugs[release];
  if (slug == null) return null;
  return lang == 'tr' ? 'https://magnup.com/blog/$slug' : 'https://magnup.com/en/blog/$slug';
}

/// Which release to show after starting [current] when [seen] was shown last: none on a
/// fresh install (`seen` empty), none twice, none for a release without highlights.
String? whatsNewToShow(String seen, String current) {
  if (current.isEmpty || seen.isEmpty) return null;
  final r = releaseOf(current);
  if (releaseOf(seen) == r) return null;
  return whatsNewItems(r) == null ? null : r;
}

/// On the first start of a new version: shows the dialog once and remembers it.
Future<void> maybeShowWhatsNew(BuildContext context, AppState app) async {
  final current = app.version;
  if (current.isEmpty) return;
  final r = whatsNewToShow(app.whatsNewSeen, current);
  if (app.whatsNewSeen != current) app.setWhatsNewSeen(current);
  if (r != null && context.mounted) await showWhatsNew(context, r);
}

Future<void> showWhatsNew(BuildContext context, [String? release]) {
  final r = release ?? '4.2';
  final items = whatsNewItems(r) ?? const [];
  final url = whatsNewBlogUrl(r, L10n.tag.startsWith('tr') ? 'tr' : 'en');
  return showDialog<void>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Row(children: [
        Icon(Icons.auto_awesome_rounded, color: MagnupColors.accent),
        const SizedBox(width: 10),
        Expanded(child: Text(l10n.wnTitle(r))),
      ]),
      scrollable: true,
      content: SizedBox(
        width: 460,
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            for (final (icon, text) in items)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 6),
                child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  ExcludeSemantics(child: Icon(icon, size: 20, color: MagnupColors.accent)),
                  const SizedBox(width: 12),
                  Expanded(child: Text(text, style: const TextStyle(height: 1.35))),
                ]),
              ),
          ]),
        ),
      ),
      actions: [
        if (url != null)
          TextButton.icon(
            onPressed: () => openWebUrl(url),
            icon: const Icon(Icons.open_in_new, size: 18),
            label: Text(l10n.wnBlog),
          ),
        FilledButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.wnOk)),
      ],
    ),
  );
}
