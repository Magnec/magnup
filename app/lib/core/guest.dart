// Guests (5.2, karar 0064): people without an account who were let into one place. Their
// username is the name they typed with `_` for spaces, `~` and a number, which no account
// can have; the name shown is read back from it, also long after they have left.

import '../l10n/l10n.dart';

final RegExp _guest = RegExp(r'^(.{2,})~\d{3,9}$');

/// `Ayşe_Yılmaz~4821`? (`visitor~12` is a visitor of the support centre's widget.)
bool isGuestName(String user) => !user.startsWith('visitor~') && _guest.hasMatch(user);

/// The name to show: a guest's own name, everyone else's username as it is.
String shownName(String user) => isGuestName(user) ? _guest.firstMatch(user)![1]!.replaceAll('_', ' ') : user;

/// The same where there is only text, no room for a mark next to it.
String shownNameTagged(String user) => isGuestName(user) ? '${shownName(user)} (${l10n.guestTag})' : user;

/// A table as the screens draw it: `seats` hold the names shown, `users` the usernames
/// (for comparing and for requests).
Map<String, dynamic> tableNames(Map<String, dynamic> t) {
  final seats = t['seats'];
  if (seats is List) {
    t['users'] = seats;
    if (seats.any((x) => x is String && isGuestName(x))) t['seats'] = [for (final x in seats) x is String ? shownNameTagged(x) : x];
  }
  return t;
}

/// Usernames at a table, seat by seat.
List<String?> usersOf(Map<String, dynamic> t) => ((t['users'] ?? t['seats']) as List<dynamic>? ?? const []).cast<String?>();

/// What this visit allows, from `ready.guest` and `guest.perms`.
class GuestVisit {
  GuestVisit(Map<String, dynamic> d)
      : via = d['via'] as String? ?? 'link',
        by = d['by'] as String?,
        table = (d['table'] as num?)?.toInt(),
        expires = (d['expires'] as num?)?.toInt(),
        can = {for (final e in ((d['can'] as Map?) ?? const {}).entries) '${e.key}': e.value == true};

  /// "invite", "link" or "open" (the button on the login screen).
  final String via;

  /// Who called them in (their display name).
  final String? by;

  /// Called to one game table only.
  final int? table;
  final int? expires;
  Map<String, bool> can;

  bool allows(String what) => can[what] ?? false;

  /// There is a home page around their place (5.4, karar 0066).
  bool get home => table == null && allows('home');
}
