// Link previews under a message: images, video files (played in the app), YouTube cards.

import 'package:flutter/material.dart';
import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';

import '../core/links.dart';
import 'theme.dart';
import '../l10n/l10n.dart';

Future<void> openExternal(String url) => openWebUrl(url);

class MessagePreviews extends StatefulWidget {
  const MessagePreviews({super.key, required this.urls, required this.autoLoad});
  final List<String> urls;
  final bool autoLoad;

  @override
  State<MessagePreviews> createState() => _MessagePreviewsState();
}

class _MessagePreviewsState extends State<MessagePreviews> {
  bool _show = false;

  @override
  Widget build(BuildContext context) {
    final targets = widget.urls.map(previewFor).whereType<PreviewTarget>().take(2).toList();
    if (targets.isEmpty) return const SizedBox.shrink();
    // Addresses on the local network load only on a click (see isLocalNetworkHost).
    final auto = widget.autoLoad && targets.every((t) => !isLocalNetworkHost(Uri.parse(t.url).host));
    if (!auto && !_show) {
      return Padding(
        padding: const EdgeInsets.only(top: 6),
        child: TextButton.icon(
          onPressed: () => setState(() => _show = true),
          icon: const Icon(Icons.image_outlined, size: 18),
          label: Text(l10n.previewShow),
        ),
      );
    }
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      for (final t in targets)
        Padding(
          padding: const EdgeInsets.only(top: 8),
          child: switch (t.kind) {
            PreviewKind.image => _ImagePreview(url: t.url),
            PreviewKind.video => _VideoPreview(url: t.url),
            PreviewKind.youtube => _YoutubeCard(url: t.url, id: t.youtubeId!),
          },
        ),
    ]);
  }
}

class _ImagePreview extends StatelessWidget {
  const _ImagePreview({required this.url});
  final String url;

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        onTap: () => showDialog<void>(
          context: context,
          builder: (ctx) => Dialog(
            backgroundColor: Colors.black,
            insetPadding: const EdgeInsets.all(24),
            child: Stack(children: [
              InteractiveViewer(maxScale: 5, child: Center(child: Image.network(url, fit: BoxFit.contain))),
              PositionedDirectional(
                end: 8,
                top: 8,
                child: Row(children: [
                  IconButton.filledTonal(
                    tooltip: l10n.commonOpenInBrowser,
                    onPressed: () => openExternal(url),
                    icon: const Icon(Icons.open_in_new),
                  ),
                  const SizedBox(width: 6),
                  IconButton.filledTonal(
                    tooltip: l10n.commonClose,
                    onPressed: () => Navigator.of(ctx).pop(),
                    icon: const Icon(Icons.close),
                  ),
                ]),
              ),
            ]),
          ),
        ),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(10),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 420, maxHeight: 300),
            child: Image.network(
              url,
              fit: BoxFit.cover,
              loadingBuilder: (_, child, progress) => progress == null
                  ? child
                  : Container(
                      width: 240,
                      height: 140,
                      color: MagnupColors.panel2,
                      alignment: Alignment.center,
                      child: const CircularProgressIndicator(strokeWidth: 2),
                    ),
              errorBuilder: (_, __, ___) => Container(
                padding: const EdgeInsets.all(10),
                color: MagnupColors.panel2,
                child: Text(l10n.previewImageFailed, style: TextStyle(color: MagnupColors.muted)),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _VideoPreview extends StatefulWidget {
  const _VideoPreview({required this.url});
  final String url;

  @override
  State<_VideoPreview> createState() => _VideoPreviewState();
}

class _VideoPreviewState extends State<_VideoPreview> {
  Player? _player;
  VideoController? _controller;

  void _start() {
    final p = Player();
    setState(() {
      _player = p;
      _controller = VideoController(p);
    });
    if (isWebUrl(widget.url)) p.open(Media(widget.url));
  }

  @override
  void dispose() {
    _player?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final name = Uri.tryParse(widget.url)?.pathSegments.lastOrNull ?? 'video';
    return ClipRRect(
      borderRadius: BorderRadius.circular(10),
      child: SizedBox(
        width: 420,
        height: 236,
        child: _controller != null
            ? Video(controller: _controller!)
            : Material(
                color: Colors.black,
                child: InkWell(
                  onTap: _start,
                  child: Stack(children: [
                    const Center(child: Icon(Icons.play_circle_fill, size: 64, color: Colors.white70)),
                    PositionedDirectional(
                      start: 10,
                      bottom: 10,
                      end: 10,
                      child: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: Colors.white70)),
                    ),
                  ]),
                ),
              ),
      ),
    );
  }
}

class _YoutubeCard extends StatelessWidget {
  const _YoutubeCard({required this.url, required this.id});
  final String url;
  final String id;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: MagnupColors.panel2,
      borderRadius: BorderRadius.circular(10),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: () => openExternal(url),
        child: Container(
          width: 420,
          decoration: const BoxDecoration(border: Border(left: BorderSide(color: Color(0xFFFF0033), width: 4))),
          padding: const EdgeInsets.all(10),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            FutureBuilder<YoutubeInfo?>(
              future: youtubeInfo(url),
              builder: (_, snap) {
                final info = snap.data;
                return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text('YouTube', style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
                  if (info != null && info.author.isNotEmpty)
                    Text(info.author, style: TextStyle(fontSize: 12.5, color: MagnupColors.text)),
                  Text(
                    info?.title.isNotEmpty == true ? info!.title : l10n.previewYoutube,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(fontWeight: FontWeight.w700, color: MagnupColors.link),
                  ),
                ]);
              },
            ),
            const SizedBox(height: 8),
            AspectRatio(
              aspectRatio: 16 / 9,
              child: Stack(fit: StackFit.expand, children: [
                ClipRRect(
                  borderRadius: BorderRadius.circular(8),
                  child: Image.network(
                    'https://i.ytimg.com/vi/$id/hqdefault.jpg',
                    fit: BoxFit.cover,
                    errorBuilder: (_, __, ___) => Container(color: Colors.black),
                  ),
                ),
                Center(
                  child: Container(
                    width: 68,
                    height: 48,
                    decoration: BoxDecoration(color: const Color(0xFFFF0033), borderRadius: BorderRadius.circular(12)),
                    child: const Icon(Icons.play_arrow_rounded, color: Colors.white, size: 36),
                  ),
                ),
              ]),
            ),
            const SizedBox(height: 6),
            Text(l10n.previewClickOpens, style: TextStyle(fontSize: 11.5, color: MagnupColors.muted)),
          ]),
        ),
      ),
    );
  }
}
