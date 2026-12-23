// Wording and grouping of the inbox (karar 0052 §A, docs/GELEN-KUTUSU.md): day headers,
// short relative times, group titles. Pure functions in the current language, tested in
// test/inbox_format_test.dart.

import '../l10n/l10n.dart';

/// The day an item falls under.
enum InboxDay { today, yesterday, thisWeek, older }

InboxDay inboxDayOf(DateTime t, DateTime now) {
  final today = DateTime(now.year, now.month, now.day);
  final day = DateTime(t.year, t.month, t.day);
  final days = (today.difference(day).inHours + 12) ~/ 24; // whole days, also across a clock change
  if (days <= 0) return InboxDay.today;
  if (days == 1) return InboxDay.yesterday;
  if (days < 7) return InboxDay.thisWeek;
  return InboxDay.older;
}

/// The day header an item falls under: Today, Yesterday, This week, Older.
String inboxDay(DateTime t, DateTime now) => switch (inboxDayOf(t, now)) {
      InboxDay.today => l10n.inboxDayToday,
      InboxDay.yesterday => l10n.inboxDayYesterday,
      InboxDay.thisWeek => l10n.inboxDayThisWeek,
      InboxDay.older => l10n.inboxDayOlder,
    };

String _two(int n) => n.toString().padLeft(2, '0');

/// A short time: "now", "5m", "3h", "yesterday", "Mon", "Mar 12", "2025-03-02" (Turkish:
/// "şimdi", "5 dk", "3 sa", "dün", "Pzt", "12 Mar", "02.03.2025").
String inboxAgo(DateTime t, DateTime now) {
  final d = now.difference(t);
  if (d.inSeconds < 60) return l10n.agoNow;
  if (d.inMinutes < 60) return l10n.durMinutesShort(d.inMinutes);
  switch (inboxDayOf(t, now)) {
    case InboxDay.today:
      return l10n.durHoursShort(d.inHours);
    case InboxDay.yesterday:
      return l10n.agoYesterday;
    case InboxDay.thisWeek:
      return l10n.weekdayShort('${t.weekday}');
    case InboxDay.older:
      if (t.year == now.year) return l10n.dateDayMonth(l10n.monthShort('${t.month}'), '${t.day}');
      return l10n.dateNumeric('${t.year}', _two(t.month), _two(t.day));
  }
}

/// Rows of a list with day headers: a header (String) before the first item of each day.
List<Object> withDayHeaders<T>(List<T> items, DateTime Function(T) timeOf, DateTime now) {
  final out = <Object>[];
  String? last;
  for (final it in items) {
    final day = inboxDay(timeOf(it), now);
    if (day != last) {
      out.add(day);
      last = day;
    }
    out.add(it as Object);
  }
  return out;
}

/// Turkish only: the locative ending of a name as Turkish says it: "#genel" → "de", "#oyun" → "da",
/// "#sohbet" → "te", "#kitap" → "ta", "#oda3" → "te" (üç).
// i18n-ignore-start
String turkishLocative(String name) {
  final s = name.toLowerCase().replaceAll(RegExp(r'[^a-zçğıöşü0-9]'), '');
  if (s.isEmpty) return 'de';
  // A final digit is said as a word.
  const digits = {
    '0': 'sıfır', '1': 'bir', '2': 'iki', '3': 'üç', '4': 'dört', //
    '5': 'beş', '6': 'altı', '7': 'yedi', '8': 'sekiz', '9': 'dokuz',
  };
  final last = s[s.length - 1];
  final word = digits[last] ?? s;
  const back = 'aıou', front = 'eiöü', hard = 'fstkçşhp';
  var vowel = 'e';
  for (var i = word.length - 1; i >= 0; i--) {
    final ch = word[i];
    if (back.contains(ch)) {
      vowel = 'a';
      break;
    }
    if (front.contains(ch)) {
      vowel = 'e';
      break;
    }
  }
  final end = word[word.length - 1];
  return '${hard.contains(end) ? 't' : 'd'}$vowel';
}
// i18n-ignore-end

/// A piece of a title; bold pieces are names.
typedef TitlePart = (String text, bool bold);

/// "Ece and 3 others mentioned you in #general", "Kerem replied to your message", …
/// (Turkish: "Ece ve 3 kişi seni #genel'de andı"). The sentence comes from the language
/// file; names inside it become the bold parts.
List<TitlePart> inboxGroupTitle({
  required String kind,
  required List<String> people,
  required int peopleCount,
  required int count,
  required String channel,
}) {
  // Marks for the names: the translated sentence is split at them.
  const mWho = '\u0001', mA = '\u0002', mB = '\u0003', mChan = '\u0004';
  final String who;
  if (people.isEmpty) {
    who = mA;
  } else if (peopleCount == 2 && people.length > 1) {
    who = l10n.inboxWhoTwo(mA, mB);
  } else if (peopleCount > 1) {
    who = l10n.inboxWhoMany(mA, peopleCount - 1);
  } else {
    who = mA;
  }
  // One person, several messages: "3 times".
  final times = peopleCount <= 1 && count > 1 ? ' ${l10n.inboxTimes(count)}' : '';
  final sentence = switch (kind) {
    'reply' => l10n.inboxTitleReply(mWho, times),
    'thread' => l10n.inboxTitleThread(mWho, times),
    _ => l10n.inboxTitleMention(mWho, mChan, times),
  }
      .replaceAll(mWho, who);
  final names = {
    mA: people.isEmpty ? l10n.someone : people.first,
    mB: people.length > 1 ? people[1] : '',
    mChan: channel,
  };
  final out = <TitlePart>[];
  final plain = StringBuffer();
  for (final ch in sentence.split('')) {
    final name = names[ch];
    if (name == null) {
      plain.write(ch);
      continue;
    }
    if (plain.isNotEmpty) out.add((plain.toString(), false));
    plain.clear();
    out.add((name, true));
    // Turkish says the place with a suffix: #genel'de, #oyun'da.
    if (ch == mChan && L10n.isTurkish) plain.write("'${turkishLocative(channel)}");
  }
  if (plain.isNotEmpty) out.add((plain.toString(), false));
  return out;
}
