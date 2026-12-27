// A game table's one address (5.3, karar 0065, PROTOCOL §44): sharing it from the table, and
// what happens when someone opens it — with an account they sit down (or watch), without one
// they see who calls them on the login screen.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../core/app_state.dart';
import '../core/links.dart';
import '../core/models.dart';
import '../l10n/l10n.dart';
import 'game_room.dart' show botsOf;
import 'game_screen.dart' show gameIconWidget, gameName, openGame;
import 'scope.dart';
import 'theme.dart';

/// The key of a table link of this server, else null.
String? tableKeyOf(String url, AccountSession s) {
  final u = webUri(url), at = webUri(s.info.magnup?.server);
  if (u == null || at == null || u.host.toLowerCase() != at.host.toLowerCase() || u.port != at.port) return null;
  if (!RegExp(r'^/table/?$').hasMatch(u.path) || u.fragment.length < 20) return null;
  return u.fragment;
}

/// Opens an address from a message: a table of a server I am on right here, anything else in
/// the browser.
Future<void> openMessageLink(BuildContext context, String url) async {
  final app = AppScope.of(context);
  for (final s in app.sessions.values) {
    final key = s.isMagnup && !s.authRequired && s.guest == null && _has(s) ? tableKeyOf(url, s) : null;
    if (key != null) return openTableLink(context, s.info.id, key);
  }
  await openWebUrl(url);
}

bool _has(AccountSession s) => (s.serverInfo?['features'] as List<dynamic>? ?? const []).contains('table_links');

/// May I share this table's address?
bool canShareTable(AccountSession s, Map<String, dynamic> t) =>
    s.guest == null && _has(s) && t['you'] != null && t['tourney'] == null && t['status'] != 'done';

/// Someone with an account opened a table's link: they sit down at once; when no seat is
/// free, they watch.
Future<void> openTableLink(BuildContext context, String accountId, String key) async {
  final app = AppScope.of(context);
  final say = ScaffoldMessenger.of(context);
  final (t, err) = await app.gameCall(accountId, 'game.open', {'key': key});
  if (!context.mounted) return;
  if (t == null) {
    say.showSnackBar(SnackBar(content: Text(err ?? l10n.gTableClosedWas)));
    return;
  }
  await sitDown(context, accountId, t);
}

/// Sits at a table (a computer's place while its game is on) and opens it.
Future<void> sitDown(BuildContext context, String accountId, Map<String, dynamic> t) async {
  final app = AppScope.of(context);
  final say = ScaffoldMessenger.of(context);
  final id = (t['id'] as num).toInt();
  if (t['you'] == null && t['status'] != 'done') {
    final free = t['status'] == 'waiting' ? (t['seats'] as List<dynamic>? ?? const []).contains(null) : botsOf(t).contains(true);
    final (now, err) = free ? await app.gameCall(accountId, 'game.join', {'id': id}) : (null, null);
    if (!context.mounted) return;
    if (now == null) say.showSnackBar(SnackBar(content: Text(err ?? l10n.tableLinkFull)));
  }
  await openGame(context, accountId, id);
}

/// The window with the table's address.
Future<void> showTableLink(BuildContext context, AccountSession s, int table) =>
    showDialog<void>(context: context, builder: (_) => _TableLink(session: s, table: table));

class _TableLink extends StatefulWidget {
  const _TableLink({required this.session, required this.table});
  final AccountSession session;
  final int table;

  @override
  State<_TableLink> createState() => _TableLinkState();
}

class _TableLinkState extends State<_TableLink> {
  Map<String, dynamic>? _r;
  String? _error;
  bool _busy = false, _copied = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _load());
  }

  Future<void> _load({bool guests = false}) async {
    setState(() => _busy = true);
    final r = await AppScope.of(context).mreq(widget.session.info.id, 'game.link', {'id': widget.table, if (guests) 'guests': true});
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = r.ok ? null : r.message;
      if (r.ok) _r = r.r;
    });
  }

  @override
  Widget build(BuildContext context) {
    final url = _r?['url'] as String?;
    final guests = _r?['guests'] == true, may = _r?['may_guests'] == true;
    final muted = TextStyle(color: MagnupColors.muted, fontSize: 13, height: 1.4);
    return AlertDialog(
      title: Text(l10n.tableLinkTitle),
      scrollable: true,
      content: SizedBox(
        width: 420,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          if (url == null && _error == null) const Center(heightFactor: 2, child: CircularProgressIndicator()),
          if (url != null) ...[
            Text(l10n.tableLinkText, style: TextStyle(color: MagnupColors.muted, height: 1.45)),
            const SizedBox(height: 14),
            Container(
              padding: const EdgeInsetsDirectional.fromSTEB(12, 6, 4, 6),
              decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(10), border: Border.all(color: MagnupColors.border)),
              child: Row(children: [
                Expanded(child: SelectableText(url, maxLines: 2, style: const TextStyle(fontFamily: 'JetBrainsMono', fontSize: 12.5))),
                IconButton(tooltip: l10n.commonCopy, icon: Icon(_copied ? Icons.check_rounded : Icons.copy_rounded, size: 19), onPressed: () => _copy(url)),
              ]),
            ),
            const SizedBox(height: 10),
            if (guests || may)
              Material(
                type: MaterialType.transparency,
                child: SwitchListTile(
                  key: const Key('tableGuests'),
                  contentPadding: EdgeInsets.zero,
                  value: guests,
                  // Opened once, it stays: people may be on their way.
                  onChanged: guests || _busy ? null : (_) => _load(guests: true),
                  title: Text(l10n.tableLinkGuests, style: const TextStyle(fontSize: 14.5)),
                  subtitle: Text(guests ? l10n.tableLinkGuestsOn : l10n.tableLinkGuestsHelp, style: muted),
                ),
              )
            else
              Text(l10n.tableLinkMembers, style: muted),
            const SizedBox(height: 14),
            Center(
              child: Container(
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(color: Colors.white, borderRadius: BorderRadius.circular(12)),
                child: Semantics(
                  label: l10n.tableLinkQr,
                  image: true,
                  child: CustomPaint(size: const Size.square(150), painter: QrPainter(data: url, version: QrVersions.auto, errorCorrectionLevel: QrErrorCorrectLevel.L, gapless: true)),
                ),
              ),
            ),
          ],
          if (_error != null) Padding(padding: const EdgeInsets.only(top: 10), child: Text(_error!, style: TextStyle(color: MagnupColors.danger))),
        ]),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(l10n.commonClose)),
        if (url != null) FilledButton(key: const Key('tableCopy'), onPressed: () => _copy(url), child: Text(_copied ? l10n.guestCopied : l10n.tableLinkCopy)),
      ],
    );
  }

  Future<void> _copy(String url) async {
    await Clipboard.setData(ClipboardData(text: url));
    if (mounted) setState(() => _copied = true);
  }
}

/// On the login screen: who calls to which table (`auth.table`).
class TableCall extends StatelessWidget {
  const TableCall({super.key, required this.info});
  final Map<String, dynamic> info;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.all(12),
        decoration: BoxDecoration(color: MagnupColors.accent.withValues(alpha: 0.1), borderRadius: BorderRadius.circular(12), border: Border.all(color: MagnupColors.accent.withValues(alpha: 0.35))),
        child: Row(children: [
          gameIconWidget(info['game'] as String? ?? '', size: 30, color: MagnupColors.accent),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(l10n.tableCallTitle('${info['by']}', gameName(info)), style: const TextStyle(fontWeight: FontWeight.w700, height: 1.3)),
              const SizedBox(height: 2),
              Text(info['guests'] == true ? l10n.tableCallGuest : l10n.tableCallLogin, style: TextStyle(color: MagnupColors.muted, fontSize: 13, height: 1.35)),
            ]),
          ),
        ]),
      );
}
