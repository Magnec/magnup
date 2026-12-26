// Radyo (karar 0043): the server's live streams, what is playing now, and a small
// player at the bottom of the sidebar while one plays.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'magnup_pages.dart';
import 'scope.dart';
import 'theme.dart';
import 'widgets.dart';
import '../l10n/l10n.dart';

class RadioView extends StatelessWidget {
  const RadioView({super.key, required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final manage = session.can(P.manageServer);
    final edit = OutlinedButton.icon(
      onPressed: () => showStationsDialog(context, session),
      icon: const Icon(Icons.edit_outlined, size: 18),
      label: Text(l10n.radioEdit),
    );
    if (session.stations.isEmpty) {
      return EmptyPage(
        icon: Icons.podcasts,
        title: l10n.radioNone,
        text: manage ? l10n.radioNoneAdmin : l10n.radioNoneMember,
        action: manage ? edit : null,
      );
    }
    final r = app.radio;
    final here = r.accountId == session.info.id ? r.stationId : null;
    return ListView(padding: const EdgeInsets.fromLTRB(16, 12, 16, 24), children: [
      if (here != null) _NowPlaying(app: app),
      for (final st in session.stations)
        Container(
          margin: const EdgeInsets.only(bottom: 10),
          decoration: BoxDecoration(
            color: MagnupColors.panel2,
            borderRadius: BorderRadius.circular(14),
            border: Border.all(color: here == st['id'] ? MagnupColors.accent : MagnupColors.border),
          ),
          child: ListTile(
            contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 4),
            leading: CircleAvatar(
              backgroundColor: MagnupColors.accent.withValues(alpha: 0.15),
              child: Icon(Icons.radio, color: MagnupColors.accent),
            ),
            title: Text(st['name'] as String? ?? '', style: const TextStyle(fontWeight: FontWeight.w700)),
            subtitle: Text(
              here == st['id'] ? (r.loading ? l10n.radioConnecting : l10n.radioPlaying) : l10n.radioLive,
              style: TextStyle(color: here == st['id'] ? MagnupColors.online : MagnupColors.muted, fontSize: 12.5),
            ),
            trailing: IconButton.filled(
              tooltip: here == st['id'] ? l10n.replayPause : l10n.radioListen,
              style: IconButton.styleFrom(backgroundColor: MagnupColors.accent, foregroundColor: MagnupColors.onAccent),
              icon: Icon(here == st['id'] ? Icons.stop_rounded : Icons.play_arrow_rounded),
              onPressed: () => here == st['id'] ? r.stop() : r.play(session.info.id, st),
            ),
          ),
        ),
      if (r.error != null) Padding(padding: const EdgeInsets.only(top: 4), child: Text(r.error!, style: TextStyle(color: MagnupColors.danger))),
      if (manage) Padding(padding: const EdgeInsets.only(top: 8), child: Align(alignment: AlignmentDirectional.centerStart, child: edit)),
    ]);
  }
}

class _NowPlaying extends StatelessWidget {
  const _NowPlaying({required this.app});
  final AppState app;

  @override
  Widget build(BuildContext context) {
    final r = app.radio;
    final title = r.now['title'] as String?;
    final artist = r.now['artist'] as String?;
    final art = r.now['art'] as String?;
    final listeners = r.now['listeners'];
    return Container(
      margin: const EdgeInsets.only(bottom: 16),
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        gradient: LinearGradient(colors: [MagnupColors.accent.withValues(alpha: 0.25), MagnupColors.panel2]),
        borderRadius: BorderRadius.circular(16),
      ),
      child: Row(children: [
        ClipRRect(
          borderRadius: BorderRadius.circular(12),
          child: SizedBox(
            width: 88,
            height: 88,
            child: art != null
                ? Image.network(art, fit: BoxFit.cover, errorBuilder: (_, __, ___) => _artPlaceholder())
                : _artPlaceholder(),
          ),
        ),
        const SizedBox(width: 16),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(l10n.radioNowPlaying(r.name ?? ''), style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w800, color: MagnupColors.accent, letterSpacing: 0.6)),
            const SizedBox(height: 6),
            Text(title ?? r.name ?? '', maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w800)),
            if (artist != null && artist.isNotEmpty) Text(artist, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.muted)),
            if (listeners is num) Text('${listeners.toInt()} dinleyici', style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
            Row(children: [
              Icon(Icons.volume_down, size: 18, color: MagnupColors.muted),
              Expanded(child: Slider(value: r.volume, max: 100, onChanged: r.setVolume)),
              Icon(Icons.volume_up, size: 18, color: MagnupColors.muted),
            ]),
          ]),
        ),
      ]),
    );
  }

  Widget _artPlaceholder() => Container(color: MagnupColors.panel, child: Icon(Icons.music_note, size: 36, color: MagnupColors.muted));
}

/// The sidebar's small player while a station plays.
class RadioBar extends StatelessWidget {
  const RadioBar({super.key});

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final r = app.radio;
    if (!r.playing) return const SizedBox.shrink();
    final title = r.now['title'] as String?;
    final artist = r.now['artist'] as String?;
    return Material(
      color: MagnupColors.panel2,
      child: InkWell(
        onTap: () => app.select(r.accountId!, '~radio'),
        child: Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(14, 6, 4, 6),
          child: Row(children: [
            Icon(Icons.podcasts, size: 20, color: MagnupColors.accent),
            const SizedBox(width: 10),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                Text(r.name ?? l10n.pageRadio, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 13)),
                Text(
                  r.loading ? l10n.radioConnecting : [if (artist != null && artist.isNotEmpty) artist, if (title != null) title].join(' — '),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(color: MagnupColors.muted, fontSize: 12),
                ),
              ]),
            ),
            IconButton(tooltip: l10n.replayPause, icon: const Icon(Icons.stop_rounded), onPressed: r.stop),
          ]),
        ),
      ),
    );
  }
}

/// Managers add, rename and remove stations.
Future<void> showStationsDialog(BuildContext context, AccountSession s) async {
  final app = AppScope.of(context);
  final rows = [
    for (final st in s.stations)
      (st['id'] as String?, TextEditingController(text: st['name'] as String? ?? ''), TextEditingController(text: st['url'] as String? ?? '')),
  ];
  if (rows.isEmpty) rows.add((null, TextEditingController(), TextEditingController()));
  String? error;
  await showDialog<void>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) => AlertDialog(
        title: Text(l10n.radioStations),
        scrollable: true,
        content: SizedBox(
          width: 520,
          child: SingleChildScrollView(
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              Text(l10n.radioStationsHelp,
                  style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
              const SizedBox(height: 12),
              for (final (i, row) in rows.indexed)
                Padding(
                  padding: const EdgeInsets.only(bottom: 10),
                  child: Builder(builder: (context) {
                    final name = TextField(controller: row.$2, decoration: InputDecoration(labelText: l10n.commonName, isDense: true));
                    final url = TextField(
                      controller: row.$3,
                      keyboardType: TextInputType.url,
                      decoration: InputDecoration(labelText: l10n.radioStreamUrl, hintText: 'https://…/radio.mp3', isDense: true),
                    );
                    final remove = IconButton(tooltip: l10n.commonRemove, icon: const Icon(Icons.delete_outline), onPressed: () => set(() => rows.removeAt(i)));
                    // On a phone the address gets a line of its own: it is long.
                    return MediaQuery.sizeOf(context).width < 520
                        ? Column(children: [Row(children: [Expanded(child: name), remove]), const SizedBox(height: 8), url])
                        : Row(crossAxisAlignment: CrossAxisAlignment.start, children: [SizedBox(width: 150, child: name), const SizedBox(width: 8), Expanded(child: url), remove]);
                  }),
                ),
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: TextButton.icon(
                  onPressed: rows.length >= 20 ? null : () => set(() => rows.add((null, TextEditingController(), TextEditingController()))),
                  icon: const Icon(Icons.add),
                  label: Text(l10n.radioAddStation),
                ),
              ),
              if (error != null) Text(error!, style: TextStyle(color: MagnupColors.danger)),
            ]),
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
          AsyncFilledButton(
            onPressed: () async {
              final list = [
                for (final r in rows)
                  if (r.$2.text.trim().isNotEmpty || r.$3.text.trim().isNotEmpty) {if (r.$1 != null) 'id': r.$1, 'name': r.$2.text.trim(), 'url': r.$3.text.trim()},
              ];
              final res = await app.mreq(s.info.id, 'radio.set', {'stations': list});
              if (!res.ok) return set(() => error = res.message);
              s.stations = [for (final e in (res.r['stations'] as List<dynamic>? ?? const [])) (e as Map).cast<String, dynamic>()];
              app.changed();
              if (ctx.mounted) Navigator.pop(ctx);
            },
            child: Text(l10n.commonSave),
          ),
        ],
      ),
    ),
  );
}
