// Etkinlikler (karar 0043): the server's dated events. Answer going / maybe / no; those
// going are reminded 15 minutes before. An event may point at a room or channel.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/ics.dart';
import '../core/plat/plat.dart' as plat;
import '../core/models.dart';
import 'magnup_pages.dart';
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

String _hm(DateTime t) => '${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}';

/// "12 Oca 2027" / "Jan 12 2027" (the year only when asked or not this one).
String _date(DateTime t, {bool year = true}) {
  final d = l10n.dateDayMonth(l10n.monthShort('${t.month}'), '${t.day}');
  return year ? '$d ${t.year}' : d;
}

/// "Bugün 21:00", "Yarın 20:30", "Cuma 19:00", "12 Oca 18:00" (Today 21:00 …).
String eventWhen(int ms) {
  final t = DateTime.fromMillisecondsSinceEpoch(ms);
  final now = DateTime.now();
  final today = DateTime(now.year, now.month, now.day);
  final day = DateTime(t.year, t.month, t.day);
  final diff = day.difference(today).inDays;
  final prefix = switch (diff) {
    0 => l10n.inboxDayToday,
    1 => l10n.evTomorrow,
    -1 => l10n.inboxDayYesterday,
    _ when diff > 1 && diff < 7 => l10n.weekdayLong('${t.weekday}'),
    _ => _date(t, year: t.year != now.year),
  };
  return '$prefix ${_hm(t)}';
}

/// "Every week, 10 times" for a series' rule (karar 0048).
String recurText(Map<String, dynamic>? r) {
  if (r == null) return l10n.evRecurring;
  final n = (r['interval'] as num?)?.toInt() ?? 1;
  final freq = '${r['freq']}';
  final base = n > 1 ? l10n.evRecurEveryN(n, freq) : l10n.evRecurEvery(freq);
  if (r['count'] is num) return l10n.evRecurTimes(base, (r['count'] as num).toInt());
  if (r['until'] is num) return l10n.evRecurUntil(base, _date(DateTime.fromMillisecondsSinceEpoch((r['until'] as num).toInt())));
  return base;
}

/// For an occurrence of a series: only this one, this and later, or all? Null: cancelled.
/// [title] names the action ("Delete recurring event").
Future<String?> askEventScope(BuildContext context, Map<String, dynamic> e, String title) async {
  if (e['series'] == null) return 'one';
  var pick = 'one';
  return showDialog<String>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) => AlertDialog(
        title: Text(title),
        scrollable: true,
        content: SizedBox(
          width: 420,
          child: RadioGroup<String>(
            groupValue: pick,
            onChanged: (v) => set(() => pick = v ?? pick),
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              RadioListTile<String>(value: 'one', title: Text(l10n.evScopeOne), subtitle: Text(eventWhen((e['starts'] as num).toInt())), contentPadding: EdgeInsets.zero),
              RadioListTile<String>(value: 'following', title: Text(l10n.evScopeFollowing), contentPadding: EdgeInsets.zero),
              RadioListTile<String>(value: 'all', title: Text(l10n.evScopeAll), subtitle: Text(l10n.evOccurrences((e['occurrences'] as num?)?.toInt() ?? 0)), contentPadding: EdgeInsets.zero),
            ]),
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(ctx, pick), child: Text(l10n.sideContinue)),
        ],
      ),
    ),
  );
}

class EventsView extends StatelessWidget {
  const EventsView({super.key, required this.session});
  final AccountSession session;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final now = DateTime.now().millisecondsSinceEpoch;
    int end(Map<String, dynamic> e) => ((e['ends'] as num?) ?? ((e['starts'] as num?) ?? 0) + 7200000).toInt();
    final live = [for (final e in session.events) if (((e['starts'] as num?) ?? 0) <= now && end(e) > now && e['cancelled'] != true) e];
    final upcoming = [for (final e in session.events) if (((e['starts'] as num?) ?? 0) > now) e];
    final past = [for (final e in session.events) if (end(e) <= now) e].reversed.toList();
    final canCreate = session.can(P.events);
    final createButton = FilledButton.icon(
      onPressed: () => showEventDialog(context, session),
      icon: const Icon(Icons.add, size: 18),
      label: Text(l10n.evCreate),
    );
    if (session.events.isEmpty) {
      return EmptyPage(
        icon: Icons.event_outlined,
        title: l10n.homeNoEvents,
        text: canCreate ? l10n.evEmptyCreate : l10n.evEmpty,
        action: canCreate ? createButton : null,
      );
    }
    return ListView(padding: const EdgeInsets.fromLTRB(16, 12, 16, 24), children: [
      if (canCreate) Align(alignment: AlignmentDirectional.centerEnd, child: createButton),
      if (live.isNotEmpty) ...[_head(l10n.evNow), for (final e in live) EventCard(session: session, event: e, app: app, live: true)],
      if (upcoming.isNotEmpty) ...[_head(l10n.evUpcoming), for (final e in upcoming) EventCard(session: session, event: e, app: app)],
      if (past.isNotEmpty) ...[_head(l10n.evPast), for (final e in past.take(10)) EventCard(session: session, event: e, app: app, past: true)],
    ]);
  }

  Widget _head(String t) => Padding(
        padding: const EdgeInsets.fromLTRB(4, 14, 4, 8),
        child: Text(t.toUpperCase(), style: TextStyle(fontSize: 12, fontWeight: FontWeight.w800, color: MagnupColors.muted, letterSpacing: 0.8)),
      );
}

class EventCard extends StatelessWidget {
  const EventCard({super.key, required this.session, required this.event, required this.app, this.live = false, this.past = false, this.compact = false});
  final AccountSession session;
  final Map<String, dynamic> event;
  final AppState app;
  final bool live, past, compact;

  @override
  Widget build(BuildContext context) {
    final e = event;
    final id = (e['id'] as num).toInt();
    final starts = DateTime.fromMillisecondsSinceEpoch((e['starts'] as num).toInt());
    final ends = e['ends'] is num ? DateTime.fromMillisecondsSinceEpoch((e['ends'] as num).toInt()) : null;
    final cancelled = e['cancelled'] == true;
    final going = (e['going'] as List<dynamic>? ?? const []).cast<String>();
    final maybe = (e['maybe'] as List<dynamic>? ?? const []).cast<String>();
    final me = e['me'] as String?;
    final place = e['place'] as String?;
    final mine = (e['by'] as String? ?? '').toLowerCase() == (session.nick ?? '').toLowerCase();
    final canEdit = mine || session.can(P.manageEvents);
    Future<void> answer(String a) async {
      final err = await app.eventCall(session.info.id, 'event.rsvp', {'id': id, 'answer': me == a ? 'none' : a});
      if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
    }

    return Container(
      margin: const EdgeInsets.only(bottom: 10),
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: MagnupColors.panel2,
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: live ? MagnupColors.online : MagnupColors.border, width: live ? 1.5 : 1),
      ),
      child: Opacity(
        opacity: past || cancelled ? 0.6 : 1,
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            // Calendar leaf.
            Container(
              width: 52,
              padding: const EdgeInsets.symmetric(vertical: 6),
              decoration: BoxDecoration(color: MagnupColors.accent.withValues(alpha: 0.14), borderRadius: BorderRadius.circular(10)),
              child: Column(children: [
                Text(l10n.monthShort('${starts.month}').toUpperCase(), style: TextStyle(fontSize: 11, fontWeight: FontWeight.w800, color: MagnupColors.accent)),
                Text('${starts.day}', style: const TextStyle(fontSize: 21, fontWeight: FontWeight.w800, height: 1.1)),
              ]),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Row(children: [
                  if (live) ...[
                    Container(
                      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                      decoration: BoxDecoration(color: MagnupColors.online, borderRadius: BorderRadius.circular(6)),
                      child: Text(l10n.evNowBadge, style: const TextStyle(color: Colors.white, fontSize: 10.5, fontWeight: FontWeight.w800)),
                    ),
                    const SizedBox(width: 6),
                  ],
                  if (cancelled) ...[
                    Text(l10n.evCancelledBadge, style: TextStyle(color: MagnupColors.danger, fontSize: 11, fontWeight: FontWeight.w800)),
                    const SizedBox(width: 6),
                  ],
                  Expanded(child: Text(e['title'] as String? ?? '', style: TextStyle(fontSize: 16, fontWeight: FontWeight.w700, decoration: cancelled ? TextDecoration.lineThrough : null))),
                  // 4.2: into the person's own calendar (.ics; Android: the calendar app).
                  if (!past && !cancelled)
                    IconButton(
                      tooltip: l10n.evAddToCalendar,
                      visualDensity: VisualDensity.compact,
                      icon: Icon(Icons.event_available_outlined, color: MagnupColors.muted, size: 20),
                      onPressed: () async {
                        final messenger = ScaffoldMessenger.of(context);
                        final host = session.info.magnup?.host.replaceFirst(RegExp(r'^\w+://'), '').split('/').first ?? 'magnup';
                        final where = await addEventToCalendar(e, host: host, serverName: session.title);
                        if (where == '') return;
                        messenger.showSnackBar(SnackBar(
                            content: Text(where == null ? l10n.evCalendarFailed : (plat.isWeb ? l10n.evCalendarDownloaded : l10n.evCalendarSaved(where)))));
                      },
                    ),
                  if (canEdit && !past)
                    PopupMenuButton<String>(
                      icon: Icon(Icons.more_horiz, color: MagnupColors.muted),
                      color: MagnupColors.panel2,
                      onSelected: (v) async {
                        String? err;
                        if (v == 'edit') {
                          await showEventDialog(context, session, existing: e);
                        } else if (v == 'cancel') {
                          final scope = await askEventScope(context, e, cancelled ? l10n.evScopeReopen : l10n.evScopeCancel);
                          if (scope == null) return;
                          err = await app.eventCall(session.info.id, 'event.cancel', {'id': id, 'cancelled': !cancelled, 'scope': scope});
                        } else if (v == 'delete') {
                          final scope = await askEventScope(context, e, l10n.evScopeDelete);
                          if (scope == null) return;
                          err = await app.eventCall(session.info.id, 'event.delete', {'id': id, 'scope': scope});
                        }
                        if (err != null && context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
                      },
                      itemBuilder: (_) => [
                        PopupMenuItem(value: 'edit', child: Text(l10n.commonEdit)),
                        PopupMenuItem(value: 'cancel', child: Text(cancelled ? l10n.evUncancel : l10n.laterCancel)),
                        PopupMenuItem(value: 'delete', child: Text(l10n.commonDelete, style: TextStyle(color: MagnupColors.danger))),
                      ],
                    ),
                ]),
                const SizedBox(height: 2),
                Text(
                  '${eventWhen(starts.millisecondsSinceEpoch)}${ends != null ? ' – ${ends.day == starts.day ? _hm(ends) : eventWhen(ends.millisecondsSinceEpoch)}' : ''}',
                  style: TextStyle(color: MagnupColors.muted, fontSize: 13),
                ),
                if (e['series'] != null) ...[
                  const SizedBox(height: 4),
                  Row(children: [
                    Icon(Icons.repeat_rounded, size: 15, color: MagnupColors.muted),
                    const SizedBox(width: 5),
                    Flexible(
                      child: Text('${recurText((e['recur'] as Map?)?.cast<String, dynamic>())} · ${e['occurrence']}/${e['occurrences']}${e['detached'] == true ? ' · ${l10n.evDetached}' : ''}',
                          style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                    ),
                  ]),
                ],
                if (place != null) ...[
                  const SizedBox(height: 6),
                  ActionChip(
                    avatar: Icon(session.find(place)?.voiceRoom == true ? Icons.volume_up_rounded : Icons.tag, size: 16),
                    label: Text(place),
                    visualDensity: VisualDensity.compact,
                    onPressed: () => app.select(session.info.id, session.buffer(place).name),
                  ),
                ],
              ]),
            ),
          ]),
          if (!compact && (e['about'] as String? ?? '').isNotEmpty) ...[
            const SizedBox(height: 10),
            SelectableText(e['about'] as String, style: const TextStyle(fontSize: 14, height: 1.4)),
          ],
          const SizedBox(height: 10),
          Row(children: [
            Icon(Icons.people_outline, size: 16, color: MagnupColors.muted),
            const SizedBox(width: 6),
            Expanded(
              child: Tooltip(
                message: [if (going.isNotEmpty) l10n.evGoingList(going.join(', ')), if (maybe.isNotEmpty) l10n.evMaybeList(maybe.join(', '))].join('\n'),
                child: Text(
                  '${l10n.evGoingCount(going.length)}${maybe.isNotEmpty ? ' · ${l10n.evMaybeCount(maybe.length)}' : ''}',
                  style: TextStyle(color: MagnupColors.muted, fontSize: 13),
                ),
              ),
            ),
            if (e['by'] != null) Text(l10n.evOrganizer(e['by']), style: TextStyle(color: MagnupColors.muted, fontSize: 12)),
          ]),
          if (!past && !cancelled) ...[
            const SizedBox(height: 10),
            Wrap(spacing: 8, runSpacing: 6, children: [
              for (final (k, label, icon) in [('going', l10n.evRsvpGoing, Icons.check_circle_outline), ('maybe', l10n.evRsvpMaybe, Icons.help_outline), ('no', l10n.evRsvpNo, Icons.cancel_outlined)])
                ChoiceChip(
                  avatar: Icon(icon, size: 16),
                  label: Text(label),
                  selected: me == k,
                  onSelected: (_) => answer(k),
                ),
            ]),
          ],
        ]),
      ),
    );
  }
}

/// Create (or edit) an event: title, description, day, time, length, place.
Future<void> showEventDialog(BuildContext context, AccountSession s, {Map<String, dynamic>? existing}) async {
  final app = AppScope.of(context);
  final title = TextEditingController(text: existing?['title'] as String? ?? '');
  final about = TextEditingController(text: existing?['about'] as String? ?? '');
  final start0 = existing?['starts'] is num ? DateTime.fromMillisecondsSinceEpoch((existing!['starts'] as num).toInt()) : null;
  final now = DateTime.now();
  var day = start0 ?? DateTime(now.year, now.month, now.day).add(const Duration(days: 1));
  var time = start0 != null ? TimeOfDay.fromDateTime(start0) : const TimeOfDay(hour: 21, minute: 0);
  var hours = existing?['ends'] is num && start0 != null ? ((existing!['ends'] as num).toInt() - start0.millisecondsSinceEpoch) / 3600000 : 2.0;
  if (![0.5, 1.0, 2.0, 3.0, 4.0, 6.0].contains(hours)) hours = 2.0;
  String? place = existing?['place'] as String?;
  final places = [for (final b in s.buffers.values) if (b.isChannel && b.joined) b.name]..sort();
  if (place != null && !places.contains(place)) places.add(place);
  String? error;
  var busy = false;
  // Recurrence (karar 0048), only when creating.
  var freq = '';
  var interval = 1;
  var byCount = true;
  var count = 8;
  DateTime? until;
  await showDialog<void>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) {
        final when = DateTime(day.year, day.month, day.day, time.hour, time.minute);
        return AlertDialog(
          title: Text(existing == null ? l10n.evCreate : l10n.evEdit),
          scrollable: true,
          content: SizedBox(
            width: 460,
            child: SingleChildScrollView(
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                TextField(controller: title, maxLength: 100, autofocus: existing == null, decoration: InputDecoration(labelText: l10n.forumPostTitle, hintText: l10n.evTitleHint)),
                TextField(controller: about, maxLength: 2000, minLines: 2, maxLines: 5, decoration: InputDecoration(labelText: l10n.evAbout)),
                const SizedBox(height: 8),
                Row(children: [
                  Expanded(
                    child: OutlinedButton.icon(
                      icon: const Icon(Icons.calendar_today_outlined, size: 18),
                      label: Text(_date(day)),
                      onPressed: () async {
                        final d = await showDatePicker(context: ctx, initialDate: day.isBefore(now) ? now : day, firstDate: DateTime(now.year, now.month, now.day), lastDate: now.add(const Duration(days: 365)));
                        if (d != null) set(() => day = d);
                      },
                    ),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: OutlinedButton.icon(
                      icon: const Icon(Icons.schedule, size: 18),
                      label: Text('${time.hour.toString().padLeft(2, '0')}:${time.minute.toString().padLeft(2, '0')}'),
                      onPressed: () async {
                        final t = await showTimePicker(
                          context: ctx,
                          initialTime: time,
                          builder: (c, child) => MediaQuery(data: MediaQuery.of(c).copyWith(alwaysUse24HourFormat: true), child: child!),
                        );
                        if (t != null) set(() => time = t);
                      },
                    ),
                  ),
                ]),
                const SizedBox(height: 12),
                DropdownButtonFormField<double>(
                  isExpanded: true,
                  initialValue: hours,
                  decoration: InputDecoration(labelText: l10n.pollDuration),
                  items: [
                    DropdownMenuItem(value: 0.5, child: Text(l10n.durMinutes(30))),
                    DropdownMenuItem(value: 1.0, child: Text(l10n.durHours(1))),
                    DropdownMenuItem(value: 2.0, child: Text(l10n.durHours(2))),
                    DropdownMenuItem(value: 3.0, child: Text(l10n.durHours(3))),
                    DropdownMenuItem(value: 4.0, child: Text(l10n.durHours(4))),
                    DropdownMenuItem(value: 6.0, child: Text(l10n.durHours(6))),
                  ],
                  onChanged: (v) => set(() => hours = v ?? 2),
                ),
                const SizedBox(height: 12),
                DropdownButtonFormField<String?>(
                  isExpanded: true,
                  initialValue: place,
                  decoration: InputDecoration(labelText: l10n.evPlace),
                  items: [
                    DropdownMenuItem(value: null, child: Text(l10n.srvSaslNone)),
                    for (final p in places)
                      DropdownMenuItem(
                        value: p,
                        child: Row(children: [
                          Icon(s.find(p)?.voiceRoom == true ? Icons.volume_up_rounded : Icons.tag, size: 16, color: MagnupColors.muted),
                          const SizedBox(width: 6),
                          Text(p),
                        ]),
                      ),
                  ],
                  onChanged: (v) => set(() => place = v),
                ),
                if (existing == null) ...[
                  const SizedBox(height: 12),
                  // Narrow screens: "every" goes under the repeat choice.
                  Flex(direction: MediaQuery.sizeOf(context).width < 520 ? Axis.vertical : Axis.horizontal, mainAxisSize: MainAxisSize.min, crossAxisAlignment: MediaQuery.sizeOf(context).width < 520 ? CrossAxisAlignment.stretch : CrossAxisAlignment.center, children: [
                    Flexible(
                      // Vertical in a scrolling dialog: no flex, it takes its own height.
                      flex: MediaQuery.sizeOf(context).width < 520 ? 0 : 1,
                      fit: MediaQuery.sizeOf(context).width < 520 ? FlexFit.loose : FlexFit.tight,
                      child: DropdownButtonFormField<String>(
                        isExpanded: true,
                        initialValue: freq,
                        decoration: InputDecoration(labelText: l10n.evRepeat),
                        items: [
                          DropdownMenuItem(value: '', child: Text(l10n.evNoRepeat)),
                          DropdownMenuItem(value: 'daily', child: Text(l10n.evRecurEvery('daily'))),
                          DropdownMenuItem(value: 'weekly', child: Text(l10n.evRecurEvery('weekly'))),
                          DropdownMenuItem(value: 'monthly', child: Text(l10n.evRecurEvery('monthly'))),
                        ],
                        onChanged: (v) => set(() => freq = v ?? ''),
                      ),
                    ),
                    if (freq.isNotEmpty) ...[
                      const SizedBox(width: 10, height: 12),
                      SizedBox(
                        width: MediaQuery.sizeOf(context).width < 520 ? null : 170,
                        child: DropdownButtonFormField<int>(
                          isExpanded: true,
                          initialValue: interval,
                          decoration: InputDecoration(labelText: l10n.evInterval),
                          items: [
                            for (final n in [1, 2, 3, 4, 6])
                              DropdownMenuItem(
                                value: n,
                                child: Text(n == 1 ? l10n.evRecurEvery(freq) : l10n.evRecurEveryN(n, freq),
                                    overflow: TextOverflow.ellipsis),
                              ),
                          ],
                          onChanged: (v) => set(() => interval = v ?? 1),
                        ),
                      ),
                    ],
                  ]),
                  if (freq.isNotEmpty) ...[
                    const SizedBox(height: 10),
                    Row(children: [
                      ChoiceChip(label: Text(l10n.evCount), selected: byCount, onSelected: (_) => set(() => byCount = true)),
                      const SizedBox(width: 8),
                      ChoiceChip(label: Text(l10n.evEndDate), selected: !byCount, onSelected: (_) => set(() => byCount = false)),
                      const Spacer(),
                      if (byCount)
                        Row(children: [
                          IconButton(tooltip: l10n.evDecrease, onPressed: count > 2 ? () => set(() => count--) : null, icon: const Icon(Icons.remove)),
                          Text(l10n.inboxTimes(count), style: const TextStyle(fontWeight: FontWeight.w700)),
                          IconButton(tooltip: l10n.evIncrease, onPressed: count < 100 ? () => set(() => count++) : null, icon: const Icon(Icons.add)),
                        ])
                      else
                        OutlinedButton(
                          onPressed: () async {
                            final d = await showDatePicker(context: ctx, initialDate: until ?? day.add(const Duration(days: 60)), firstDate: day, lastDate: day.add(const Duration(days: 730)));
                            if (d != null) set(() => until = d);
                          },
                          child: Text(until == null ? l10n.evPickDate : _date(until!)),
                        ),
                    ]),
                  ],
                ],
                const SizedBox(height: 10),
                Text(freq.isEmpty ? l10n.evReminderNote : l10n.evSeriesNote,
                    style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
                if (error != null) ...[const SizedBox(height: 8), Text(error!, style: TextStyle(color: MagnupColors.danger))],
              ]),
            ),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonCancel)),
            FilledButton(
              onPressed: busy
                  ? null
                  : () async {
                      if (title.text.trim().isEmpty) return set(() => error = l10n.evNeedTitle);
                      if (when.isBefore(DateTime.now())) return set(() => error = l10n.evNoPast);
                      if (freq.isNotEmpty && !byCount && until == null) return set(() => error = l10n.evNeedEnd);
                      String? scope = 'one';
                      if (existing != null) {
                        scope = await askEventScope(ctx, existing, l10n.evScopeEdit);
                        if (scope == null) return;
                      }
                      set(() => busy = true);
                      final ms = when.millisecondsSinceEpoch;
                      final params = {
                        if (existing != null) 'id': existing['id'],
                        'title': title.text.trim(),
                        'about': about.text.trim(),
                        'starts': ms,
                        'ends': ms + (hours * 3600000).round(),
                        'place': place ?? '',
                        if (existing != null) 'scope': scope,
                        if (freq.isNotEmpty) ...{
                          'recur': {
                            'freq': freq,
                            'interval': interval,
                            if (byCount) 'count': count else 'until': DateTime(until!.year, until!.month, until!.day, 23, 59).millisecondsSinceEpoch,
                          },
                          'tz': DateTime.now().timeZoneOffset.inMinutes,
                        },
                      };
                      final err = await app.eventCall(s.info.id, existing == null ? 'event.create' : 'event.update', params);
                      if (err != null) return set(() {
                        busy = false;
                        error = err;
                      });
                      if (ctx.mounted) Navigator.pop(ctx);
                    },
              child: Text(existing == null ? l10n.certCreate : l10n.commonSave),
            ),
          ],
        );
      },
    ),
  );
  title.dispose();
  about.dispose();
}
