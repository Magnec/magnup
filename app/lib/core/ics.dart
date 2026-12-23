// "Add to calendar" for an event card (4.2, karar 0061 §D.4): an iCalendar file
// (RFC 5545) on the desktop and the web; on Android the calendar app's new event screen.

import 'dart:convert';

import 'package:flutter/services.dart';

import 'plat/plat.dart' as plat;

/// One event (as `event.list` sends it) as an `.ics` file. [host] makes the UID unique
/// across servers, so importing it again updates the same calendar entry.
String eventIcs(Map<String, dynamic> e, {required String host, required String serverName, DateTime? now}) {
  final id = (e['id'] as num?)?.toInt() ?? 0;
  final starts = DateTime.fromMillisecondsSinceEpoch((e['starts'] as num?)?.toInt() ?? 0, isUtc: true);
  final endsMs = (e['ends'] as num?)?.toInt();
  final ends = endsMs != null ? DateTime.fromMillisecondsSinceEpoch(endsMs, isUtc: true) : starts.add(const Duration(hours: 2));
  final place = (e['place'] as String? ?? '').trim();
  final about = (e['about'] as String? ?? '').trim();
  final lines = <String>[
    'BEGIN:VCALENDAR',
    'VERSION:2.0',
    'PRODID:-//Magnup//Magnup//EN',
    'CALSCALE:GREGORIAN',
    'METHOD:PUBLISH',
    'BEGIN:VEVENT',
    'UID:magnup-event-$id@${_text(host)}',
    'DTSTAMP:${_utc((now ?? DateTime.now()).toUtc())}',
    'DTSTART:${_utc(starts)}',
    'DTEND:${_utc(ends)}',
    'SUMMARY:${_text(e['title'] as String? ?? '')}',
    if (about.isNotEmpty) 'DESCRIPTION:${_text(about)}',
    'LOCATION:${_text(place.isEmpty ? serverName : '$place · $serverName')}',
    if (e['by'] is String) 'ORGANIZER;CN=${_param(e['by'] as String)}:mailto:noreply@${_text(host)}',
    if (e['cancelled'] == true) 'STATUS:CANCELLED' else 'STATUS:CONFIRMED',
    'END:VEVENT',
    'END:VCALENDAR',
  ];
  return '${lines.map(_fold).join('\r\n')}\r\n';
}

/// A safe file name for the event's `.ics`.
String icsFileName(Map<String, dynamic> e) {
  final t = (e['title'] as String? ?? 'event').replaceAll(RegExp(r'[^\p{L}\p{N} _-]', unicode: true), '').trim();
  return '${t.isEmpty ? 'event' : t}.ics';
}

String _two(int n) => n.toString().padLeft(2, '0');

String _utc(DateTime t) => '${t.year.toString().padLeft(4, '0')}${_two(t.month)}${_two(t.day)}T${_two(t.hour)}${_two(t.minute)}${_two(t.second)}Z';

/// TEXT values: backslash, semicolon, comma and new lines escaped (RFC 5545 §3.3.11).
String _text(String s) => s.replaceAll('\\', '\\\\').replaceAll(';', '\\;').replaceAll(',', '\\,').replaceAll('\r\n', '\\n').replaceAll('\n', '\\n');

/// A parameter value: quoted, without quotes or control characters.
String _param(String s) => '"${s.replaceAll(RegExp(r'["\x00-\x1F]'), '')}"';

/// Lines longer than 75 bytes continue on the next line after a space (§3.1), never
/// inside a UTF-8 character.
String _fold(String line) {
  final out = StringBuffer();
  var used = 0;
  for (final r in line.runes) {
    final ch = String.fromCharCode(r);
    final n = utf8.encode(ch).length;
    if (used + n > 75) {
      out.write('\r\n ');
      used = 1;
    }
    out.write(ch);
    used += n;
  }
  return out.toString();
}

/// Adds the event to a calendar: Android opens the calendar app, other platforms save
/// (the web downloads) the `.ics` file. Returns the saved path, '' when handed to the
/// calendar app, or null on failure.
Future<String?> addEventToCalendar(Map<String, dynamic> e, {required String host, required String serverName}) async {
  if (plat.isAndroid) {
    final starts = (e['starts'] as num?)?.toInt() ?? 0;
    final about = (e['about'] as String? ?? '').trim();
    final place = (e['place'] as String? ?? '').trim();
    try {
      final ok = await const MethodChannel('magnup/android').invokeMethod<bool>('calendar.insert', {
        'begin': starts,
        'end': (e['ends'] as num?)?.toInt() ?? starts + 7200000,
        'title': e['title'] as String? ?? '',
        'description': about,
        'location': place.isEmpty ? serverName : '$place · $serverName',
      });
      if (ok == true) return '';
    } catch (_) {}
    // No calendar app: fall back to the file.
  }
  return plat.saveDownload(utf8.encode(eventIcs(e, host: host, serverName: serverName)), icsFileName(e), 'text/calendar');
}
