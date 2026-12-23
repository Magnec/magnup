// "Media and files" of a channel or a private conversation (4.2, karar 0061 §D.3):
// pictures and videos, files, links, newest first, a page at a time (`media.list`).
// End-to-end encrypted messages are not on the server in a readable form: in such a
// conversation the app adds what it has opened itself (the messages loaded on this device).

import 'package:flutter/material.dart';

import '../core/app_state.dart';
import '../core/links.dart' show openWebUrl;
import '../core/models.dart';
import 'e2ee_media.dart' show EncImage, saveEncrypted;
import 'image_viewer.dart';
import 'magnup_ui.dart' show fileSize;
import 'messages.dart' show dayLabel, hhmm;
import 'scope.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

Future<void> showMediaTab(BuildContext context, String accountId, String buffer) {
  return showDialog<void>(context: context, builder: (_) => _MediaDialog(accountId: accountId, buffer: buffer));
}

/// One picture, file or link and the message it came in.
class MediaItem {
  MediaItem({required this.messageId, required this.from, required this.time, this.attachment, this.url});
  final int messageId;
  final String from;
  final DateTime time;
  final Attachment? attachment;
  final String? url;

  static MediaItem? fromJson(Map<String, dynamic> j) {
    final id = (j['message_id'] as num?)?.toInt();
    if (id == null) return null;
    final att = j['attachment'];
    return MediaItem(
      messageId: id,
      from: j['from'] as String? ?? '',
      time: DateTime.fromMillisecondsSinceEpoch((j['ts'] as num?)?.toInt() ?? 0),
      attachment: att is Map<String, dynamic> ? Attachment.fromJson(att) : null,
      url: j['url'] as String?,
    );
  }
}

final _urlRe = RegExp(r'''https?://[^\s<>"]+''');

/// What this device opened of an encrypted conversation: the loaded lines' files and links.
List<MediaItem> localEncryptedItems(Buffer b, String kind) {
  final out = <MediaItem>[];
  for (final l in b.lines.reversed) {
    if ((l.extra?['e2ee'] is! Map && l.extra?['e2ee_ch'] is! Map) || l.msgid == null) continue;
    final id = int.tryParse(l.msgid!) ?? 0;
    if (kind == 'links') {
      for (final m in _urlRe.allMatches(l.text)) {
        var u = m.group(0)!;
        while (u.isNotEmpty && '.,;:!?)]\''.contains(u[u.length - 1])) {
          u = u.substring(0, u.length - 1);
        }
        out.add(MediaItem(messageId: id, from: l.from ?? '', time: l.time, url: u));
      }
      continue;
    }
    for (final a in l.attachments) {
      final visual = a.mime.startsWith('image/') || a.mime.startsWith('video/');
      if (visual == (kind == 'media')) out.add(MediaItem(messageId: id, from: l.from ?? '', time: l.time, attachment: a));
    }
  }
  return out;
}

class _MediaDialog extends StatelessWidget {
  const _MediaDialog({required this.accountId, required this.buffer});
  final String accountId, buffer;

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final b = app.sessions[accountId]?.find(buffer);
    final encrypted = b != null && (b.e2eeChannel != null || (!b.isChannel && (b.encrypted == true || b.e2eeMode != 0 || b.lines.any((l) => l.extra?['e2ee'] is Map))));
    return Dialog(
      insetPadding: const EdgeInsets.all(24),
      child: SizedBox(
        width: 760,
        height: 640,
        child: DefaultTabController(
          length: 3,
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Padding(
              padding: const EdgeInsetsDirectional.fromSTEB(22, 16, 12, 0),
              child: Row(children: [
                Icon(Icons.perm_media_outlined, color: MagnupColors.accent),
                const SizedBox(width: 10),
                Expanded(
                  child: Text('${l10n.mediaTitle} · $buffer', overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 19, fontWeight: FontWeight.w700)),
                ),
                IconButton(tooltip: l10n.commonClose, onPressed: () => Navigator.of(context).pop(), icon: const Icon(Icons.close)),
              ]),
            ),
            if (encrypted)
              Padding(
                padding: const EdgeInsets.fromLTRB(22, 4, 22, 0),
                child: Row(children: [
                  Icon(Icons.lock_rounded, size: 15, color: MagnupColors.online),
                  const SizedBox(width: 6),
                  Expanded(child: Text(l10n.mediaE2eeNote, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted))),
                ]),
              ),
            TabBar(tabs: [Tab(text: l10n.mediaTabMedia), Tab(text: l10n.mediaTabFiles), Tab(text: l10n.mediaTabLinks)]),
            Divider(height: 1, color: MagnupColors.border),
            Expanded(
              child: TabBarView(children: [
                for (final k in const ['media', 'files', 'links']) _MediaList(accountId: accountId, buffer: buffer, kind: k, encrypted: encrypted),
              ]),
            ),
          ]),
        ),
      ),
    );
  }
}

class _MediaList extends StatefulWidget {
  const _MediaList({required this.accountId, required this.buffer, required this.kind, required this.encrypted});
  final String accountId, buffer, kind;
  final bool encrypted;

  @override
  State<_MediaList> createState() => _MediaListState();
}

class _MediaListState extends State<_MediaList> with AutomaticKeepAliveClientMixin {
  final List<MediaItem> _items = [];
  int? _before;
  bool _more = true;
  bool _loading = false;
  String? _error;
  final _scroll = ScrollController();

  @override
  bool get wantKeepAlive => true;

  @override
  void initState() {
    super.initState();
    _scroll.addListener(() {
      if (_scroll.position.pixels > _scroll.position.maxScrollExtent - 300) _load();
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final app = AppScope.of(context);
      final b = app.sessions[widget.accountId]?.find(widget.buffer);
      if (widget.encrypted && b != null) _items.addAll(localEncryptedItems(b, widget.kind));
      _load();
    });
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    if (_loading || !_more) return;
    setState(() => _loading = true);
    final r = await AppScope.of(context).mediaPage(widget.accountId, widget.buffer, widget.kind, before: _before);
    if (!mounted) return;
    setState(() {
      _loading = false;
      if (r == null || !r.ok) {
        _more = false;
        _error = r?.message;
        return;
      }
      final have = {for (final i in _items) '${i.messageId}/${i.attachment?.id ?? i.url}'};
      for (final j in (r.r['items'] as List<dynamic>? ?? const []).cast<Map<String, dynamic>>()) {
        final it = MediaItem.fromJson(j);
        if (it != null && have.add('${it.messageId}/${it.attachment?.id ?? it.url}')) _items.add(it);
      }
      _items.sort((a, b) => b.messageId.compareTo(a.messageId));
      _more = r.r['more'] == true;
      _before = (r.r['before'] as num?)?.toInt();
    });
  }

  String _meta(MediaItem i) => '${i.from} · ${dayLabel(i.time)} ${hhmm(i.time)}';

  @override
  Widget build(BuildContext context) {
    super.build(context);
    if (_items.isEmpty) {
      if (_loading) return const Center(child: CircularProgressIndicator());
      return Center(
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          Icon(Icons.perm_media_outlined, size: 44, color: MagnupColors.muted),
          const SizedBox(height: 10),
          Text(_error ?? l10n.mediaEmpty, style: TextStyle(color: MagnupColors.muted)),
        ]),
      );
    }
    final footer = _loading
        ? const Padding(padding: EdgeInsets.all(16), child: Center(child: CircularProgressIndicator()))
        : _more
            ? Center(child: TextButton(onPressed: _load, child: Text(l10n.mediaMore)))
            : const SizedBox(height: 12);
    if (widget.kind == 'media') {
      final images = [for (final i in _items) if (i.attachment?.isImage ?? false) i.attachment!];
      return CustomScrollView(controller: _scroll, slivers: [
        SliverPadding(
          padding: const EdgeInsets.all(12),
          sliver: SliverGrid(
            gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(maxCrossAxisExtent: 160, mainAxisSpacing: 8, crossAxisSpacing: 8),
            delegate: SliverChildBuilderDelegate(childCount: _items.length, (ctx, n) {
              final i = _items[n];
              final a = i.attachment!;
              return Semantics(
                button: true,
                label: '${a.name}, ${_meta(i)}',
                child: Tooltip(
                  message: '${a.name}\n${_meta(i)}',
                  child: InkWell(
                    borderRadius: BorderRadius.circular(10),
                    onTap: () => a.isImage ? showImageViewer(context, images, images.indexOf(a)) : openWebUrl(a.url),
                    child: ClipRRect(
                      borderRadius: BorderRadius.circular(10),
                      child: Container(
                        color: MagnupColors.panel2,
                        child: !a.isImage
                            ? Center(child: Icon(Icons.play_circle_outline, size: 40, color: MagnupColors.muted))
                            : a.enc != null
                                ? EncImage(attachment: a)
                                : Image.network(a.url, fit: BoxFit.cover,
                                    errorBuilder: (_, __, ___) => Center(child: Icon(Icons.broken_image_outlined, color: MagnupColors.muted))),
                      ),
                    ),
                  ),
                ),
              );
            }),
          ),
        ),
        SliverToBoxAdapter(child: footer),
      ]);
    }
    return ListView.builder(
      controller: _scroll,
      itemCount: _items.length + 1,
      itemBuilder: (ctx, n) {
        if (n == _items.length) return footer;
        final i = _items[n];
        if (widget.kind == 'links') {
          return ListTile(
            leading: Icon(Icons.link_rounded, color: MagnupColors.accent),
            title: Text(i.url ?? '', maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: MagnupColors.link)),
            subtitle: Text(_meta(i), style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
            onTap: () => openWebUrl(i.url ?? ''),
          );
        }
        final a = i.attachment!;
        return ListTile(
          leading: Icon(a.mime == 'application/pdf' ? Icons.picture_as_pdf_outlined : (a.mime.startsWith('audio/') ? Icons.audiotrack_outlined : Icons.insert_drive_file_outlined),
              color: MagnupColors.accent),
          title: Text(a.name, maxLines: 1, overflow: TextOverflow.ellipsis),
          subtitle: Text('${fileSize(a.size)} · ${_meta(i)}', style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
          trailing: a.enc != null ? Tooltip(message: l10n.fileE2ee, child: Icon(Icons.lock_rounded, size: 16, color: MagnupColors.online)) : null,
          onTap: () async {
            if (a.enc == null) {
              openWebUrl(a.url);
              return;
            }
            final messenger = ScaffoldMessenger.of(context);
            final msg = await saveEncrypted(a);
            messenger.showSnackBar(SnackBar(content: Text(msg)));
          },
        );
      },
    );
  }
}
