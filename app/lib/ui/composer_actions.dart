// Composer extras on Magnup servers (karar 0039): start a poll, send later, see what is
// scheduled, write a forum post.

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/models.dart';
import 'message_extras.dart' show TagChip;
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

void _snack(BuildContext context, String? err, String ok) {
  if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? ok)));
}

String targetOf(Buffer b) => b.isChannel ? b.name : '@${b.name}';

Future<void> showPollDialog(BuildContext context, AccountSession s, Buffer b) async {
  final app = AppScope.of(context);
  final question = TextEditingController();
  final options = [TextEditingController(), TextEditingController()];
  var multi = false;
  var anonymous = false;
  var hours = 24;
  final ok = await showDialog<bool>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) => AlertDialog(
        title: Text(l10n.pollTitle),
        scrollable: true,
        content: SizedBox(
          width: 460,
          child: SingleChildScrollView(
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              TextField(controller: question, autofocus: true, maxLength: 300, decoration: InputDecoration(labelText: l10n.pollQuestion, hintText: l10n.pollQuestionHint)),
              for (var i = 0; i < options.length; i++)
                Row(children: [
                  Expanded(child: TextField(controller: options[i], maxLength: 100, decoration: InputDecoration(labelText: l10n.pollOptionN(i + 1)))),
                  if (options.length > 2)
                    IconButton(tooltip: l10n.commonRemove, onPressed: () => set(() => options.removeAt(i).dispose()), icon: const Icon(Icons.close, size: 18)),
                ]),
              if (options.length < 10)
                TextButton.icon(onPressed: () => set(() => options.add(TextEditingController())), icon: const Icon(Icons.add, size: 18), label: Text(l10n.pollAddOption)),
              SwitchListTile(contentPadding: EdgeInsets.zero, value: multi, onChanged: (v) => set(() => multi = v), title: Text(l10n.pollMulti)),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                value: anonymous,
                onChanged: (v) => set(() => anonymous = v),
                title: Text(l10n.pollAnon),
                subtitle: Text(l10n.pollAnonSub, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
              ),
              const SizedBox(height: 8),
              // Like the other forms' lists (an event's length, its place).
              DropdownButtonFormField<int>(
                  initialValue: hours,
                  isExpanded: true,
                  decoration: InputDecoration(labelText: l10n.pollDuration),
                  onChanged: (v) => set(() => hours = v ?? 24),
                  items: [
                    DropdownMenuItem(value: 1, child: Text(l10n.durHours(1))),
                    DropdownMenuItem(value: 4, child: Text(l10n.durHours(4))),
                    DropdownMenuItem(value: 8, child: Text(l10n.durHours(8))),
                    DropdownMenuItem(value: 24, child: Text(l10n.durDays(1))),
                    DropdownMenuItem(value: 72, child: Text(l10n.durDays(3))),
                    DropdownMenuItem(value: 168, child: Text(l10n.durWeeks(1))),
                  ],
              ),
            ]),
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonShare)),
        ],
      ),
    ),
  );
  final q = question.text.trim();
  final opts = [for (final o in options) o.text.trim()].where((x) => x.isNotEmpty).toList();
  question.dispose();
  for (final o in options) {
    o.dispose();
  }
  if (ok != true) return;
  if (q.isEmpty || opts.length < 2) return _snack(context, l10n.pollNeedOptions, '');
  final err = await app.sendSpecial(s.info.id, targetOf(b), {
    'poll': {'question': q, 'options': opts, 'multi': multi, 'anonymous': anonymous, 'hours': hours},
  });
  if (err != null && context.mounted) _snack(context, err, '');
}

/// Asks for a date and time (later today, tomorrow morning … or any). Null if cancelled.
Future<DateTime?> pickLaterTime(BuildContext context, {String? title}) async {
  final now = DateTime.now();
  final tomorrow9 = DateTime(now.year, now.month, now.day + 1, 9);
  final monday9 = DateTime(now.year, now.month, now.day + ((8 - now.weekday) % 7 == 0 ? 7 : (8 - now.weekday) % 7), 9);
  final quick = <(String, DateTime)>[
    (l10n.laterIn20m, now.add(const Duration(minutes: 20))),
    (l10n.laterIn1h, now.add(const Duration(hours: 1))),
    (l10n.laterIn3h, now.add(const Duration(hours: 3))),
    (l10n.laterTomorrow9, tomorrow9),
    (l10n.laterMonday9, monday9),
  ];
  final pick = await showDialog<Object>(
    context: context,
    builder: (ctx) => SimpleDialog(
      title: Text(title ?? l10n.laterWhen),
      children: [
        for (final q in quick)
          SimpleDialogOption(
            onPressed: () => Navigator.pop(ctx, q.$2),
            child: Row(children: [
              Expanded(child: Text(q.$1)),
              const SizedBox(width: 8),
              Flexible(child: Text(_fmt(q.$2), textAlign: TextAlign.end, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5))),
            ]),
          ),
        SimpleDialogOption(onPressed: () => Navigator.pop(ctx, 'custom'), child: Text(l10n.laterCustom)),
      ],
    ),
  );
  if (pick is DateTime) return pick;
  if (pick != 'custom' || !context.mounted) return null;
  final day = await showDatePicker(context: context, firstDate: now, lastDate: now.add(const Duration(days: 365)), initialDate: now);
  if (day == null || !context.mounted) return null;
  final time = await showTimePicker(context: context, initialTime: TimeOfDay.fromDateTime(now.add(const Duration(hours: 1))));
  if (time == null) return null;
  return DateTime(day.year, day.month, day.day, time.hour, time.minute);
}

String _fmt(DateTime t) {
  final now = DateTime.now();
  final hm = '${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}';
  if (t.year == now.year && t.month == now.month && t.day == now.day) return l10n.laterToday(hm);
  final tm = now.add(const Duration(days: 1));
  if (t.year == tm.year && t.month == tm.month && t.day == tm.day) return l10n.laterTomorrow(hm);
  return l10n.laterDate(l10n.dateNumeric('${t.year}', '${t.month}'.padLeft(2, '0'), '${t.day}'.padLeft(2, '0')), hm);
}

String laterLabel(DateTime t) => _fmt(t);

/// Schedules `text` for this window. Returns true when scheduled.
Future<bool> scheduleMessage(BuildContext context, AccountSession s, Buffer b, String text) async {
  if (text.trim().isEmpty) {
    _snack(context, l10n.laterWriteFirst, '');
    return false;
  }
  final at = await pickLaterTime(context, title: l10n.laterWhenSend);
  if (at == null || !context.mounted) return false;
  final r = await AppScope.of(context).mreq(s.info.id, 'msg.schedule', {'target': targetOf(b), 'text': text, 'at': at.millisecondsSinceEpoch});
  if (r.ok) s.scheduled = (r.r['scheduled'] as List<dynamic>? ?? []).cast<Map<String, dynamic>>();
  if (context.mounted) _snack(context, r.ok ? null : r.message, l10n.laterScheduled(_fmt(at)));
  return r.ok;
}

Future<void> showScheduledDialog(BuildContext context, String accountId, {String? target}) {
  return showDialog<void>(
    context: context,
    builder: (ctx) {
      final app = AppScope.of(ctx);
      return ListenableBuilder(
        listenable: app,
        builder: (ctx, _) {
          final s = app.sessions[accountId];
          final list = (s?.scheduled ?? const []).where((x) => target == null || (x['target'] as String).toLowerCase() == target.toLowerCase()).toList();
          return AlertDialog(
            title: Text(l10n.laterListTitle),
            scrollable: true,
            content: SizedBox(
              width: 520,
              child: list.isEmpty
                  ? Text(l10n.laterNone, style: TextStyle(color: MagnupColors.muted))
                  : ListView(shrinkWrap: true, children: [
                      for (final x in list)
                        ListTile(
                          leading: const Icon(Icons.schedule_send_outlined),
                          title: Text(x['text'] as String, maxLines: 2, overflow: TextOverflow.ellipsis),
                          subtitle: Text('${x['target']} · ${_fmt(DateTime.fromMillisecondsSinceEpoch((x['at'] as num).toInt()))}', style: TextStyle(color: MagnupColors.muted)),
                          trailing: Wrap(children: [
                            IconButton(
                              tooltip: l10n.laterChangeTime,
                              onPressed: () async {
                                final at = await pickLaterTime(ctx, title: l10n.laterNewTime);
                                if (at == null) return;
                                final r = await app.mreq(accountId, 'msg.scheduled.edit', {'id': x['id'], 'at': at.millisecondsSinceEpoch});
                                if (r.ok && s != null) s.scheduled = (r.r['scheduled'] as List<dynamic>).cast<Map<String, dynamic>>();
                                app.changed();
                              },
                              icon: const Icon(Icons.edit_calendar_outlined, size: 20),
                            ),
                            IconButton(
                              tooltip: l10n.laterCancel,
                              onPressed: () async {
                                final r = await app.mreq(accountId, 'msg.scheduled.cancel', {'id': x['id']});
                                if (r.ok && s != null) s.scheduled = (r.r['scheduled'] as List<dynamic>).cast<Map<String, dynamic>>();
                                app.changed();
                              },
                              icon: Icon(Icons.delete_outline, size: 20, color: MagnupColors.danger),
                            ),
                          ]),
                        ),
                    ]),
            ),
            actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(l10n.commonClose))],
          );
        },
      );
    },
  );
}

/// A new forum post: title, text, tags from the channel.
Future<void> showForumPostDialog(BuildContext context, AccountSession s, Buffer b, List<String> tags) async {
  final app = AppScope.of(context);
  final title = TextEditingController();
  final body = TextEditingController();
  final picked = <String>{};
  final ok = await showDialog<bool>(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) => AlertDialog(
        title: Text(l10n.forumNewPost),
        scrollable: true,
        content: SizedBox(
          width: 560,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            TextField(controller: title, autofocus: true, maxLength: 100, decoration: InputDecoration(labelText: l10n.forumPostTitle)),
            TextField(controller: body, minLines: 4, maxLines: 10, decoration: InputDecoration(labelText: l10n.forumFirstMsg, alignLabelWithHint: true)),
            if (tags.isNotEmpty) ...[
              const SizedBox(height: 12),
              Text(l10n.forumTags, style: TextStyle(color: MagnupColors.muted, fontSize: 12.5)),
              const SizedBox(height: 6),
              Wrap(spacing: 6, runSpacing: 6, children: [
                for (final t in tags)
                  TagChip(t, selected: picked.contains(t), onTap: () => set(() => picked.contains(t) ? picked.remove(t) : (picked.length < 5 ? picked.add(t) : null))),
              ]),
            ],
          ]),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(l10n.commonCancel)),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(l10n.commonShare)),
        ],
      ),
    ),
  );
  final t = title.text.trim(), x = body.text.trim();
  title.dispose();
  body.dispose();
  if (ok != true) return;
  if (t.isEmpty || x.isEmpty) return _snack(context, l10n.forumNeedTitle, '');
  final err = await app.sendSpecial(s.info.id, b.name, {'text': x, 'title': t, 'tags': picked.toList()});
  if (err != null && context.mounted) _snack(context, err, '');
}
