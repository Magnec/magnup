// Pictures open over the conversation instead of a new browser tab (karar 0042):
// zoom with the wheel, a pinch or a double tap, drag to move, arrows or a swipe
// between the pictures of one message, Esc or a tap outside to close.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/links.dart';
import '../core/models.dart';
import 'magnup_ui.dart' show fileSize;
import 'e2ee_media.dart';
import '../l10n/l10n.dart';

Future<void> showImageViewer(BuildContext context, List<Attachment> images, int start) {
  return showGeneralDialog<void>(
    context: context,
    barrierDismissible: true,
    barrierLabel: l10n.commonClose,
    barrierColor: Colors.black.withValues(alpha: 0.88),
    transitionDuration: const Duration(milliseconds: 160),
    pageBuilder: (ctx, _, __) => _ImageViewer(images: images, start: start),
    transitionBuilder: (ctx, anim, _, child) => FadeTransition(opacity: anim, child: child),
  );
}

class _ImageViewer extends StatefulWidget {
  const _ImageViewer({required this.images, required this.start});
  final List<Attachment> images;
  final int start;

  @override
  State<_ImageViewer> createState() => _ImageViewerState();
}

class _ImageViewerState extends State<_ImageViewer> {
  late final PageController _pages = PageController(initialPage: widget.start);
  late int _at = widget.start;
  final _zoom = <int, TransformationController>{};
  bool _zoomed = false;

  @override
  void dispose() {
    _pages.dispose();
    for (final z in _zoom.values) {
      z.dispose();
    }
    super.dispose();
  }

  TransformationController _ctl(int i) => _zoom.putIfAbsent(i, () {
        final c = TransformationController();
        c.addListener(() {
          final z = c.value.getMaxScaleOnAxis() > 1.01;
          if (z != _zoomed && i == _at) setState(() => _zoomed = z);
        });
        return c;
      });

  void _go(int d) {
    final n = (_at + d).clamp(0, widget.images.length - 1);
    if (n != _at) _pages.animateToPage(n, duration: const Duration(milliseconds: 220), curve: Curves.easeOut);
  }

  void _toggleZoom(int i, TapDownDetails? at) {
    final c = _ctl(i);
    if (c.value.getMaxScaleOnAxis() > 1.01) {
      c.value = Matrix4.identity();
    } else {
      final p = at?.localPosition ?? Offset.zero;
      c.value = Matrix4.identity()
        // Zoom about the tapped point: x' = 2.5x − 1.5p.
        ..translate(-1.5 * p.dx, -1.5 * p.dy)
        ..scale(2.5);
    }
  }

  @override
  Widget build(BuildContext context) {
    final a = widget.images[_at];
    final many = widget.images.length > 1;
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.escape): () => Navigator.of(context).pop(),
        const SingleActivator(LogicalKeyboardKey.arrowLeft): () => _go(-1),
        const SingleActivator(LogicalKeyboardKey.arrowRight): () => _go(1),
      },
      child: Focus(
        autofocus: true,
        child: Material(
          color: Colors.transparent,
          child: SafeArea(
            child: Stack(children: [
              PageView.builder(
                controller: _pages,
                physics: _zoomed ? const NeverScrollableScrollPhysics() : null,
                itemCount: widget.images.length,
                onPageChanged: (i) => setState(() {
                  _at = i;
                  _zoomed = false;
                }),
                itemBuilder: (ctx, i) {
                  TapDownDetails? down;
                  return GestureDetector(
                    // A tap on the dark area closes; a tap on the picture does not.
                    onTap: () => Navigator.of(context).pop(),
                    child: Padding(
                      padding: const EdgeInsets.fromLTRB(12, 64, 12, 24),
                      child: InteractiveViewer(
                        transformationController: _ctl(i),
                        minScale: 1,
                        maxScale: 6,
                        child: Center(
                          child: GestureDetector(
                            onTap: () {},
                            onDoubleTapDown: (d) => down = d,
                            onDoubleTap: () => _toggleZoom(i, down),
                            child: widget.images[i].enc != null
                                ? SizedBox(
                                    width: (widget.images[i].width ?? 800).toDouble(),
                                    height: (widget.images[i].height ?? 600).toDouble(),
                                    child: EncImage(attachment: widget.images[i], fit: BoxFit.contain, dark: true),
                                  )
                                : Image.network(
                              widget.images[i].url,
                              fit: BoxFit.contain,
                              loadingBuilder: (_, child, p) => p == null
                                  ? child
                                  : const SizedBox(width: 40, height: 40, child: CircularProgressIndicator(strokeWidth: 2, color: Colors.white70)),
                              errorBuilder: (_, __, ___) => const Icon(Icons.broken_image_outlined, color: Colors.white54, size: 48),
                            ),
                          ),
                        ),
                      ),
                    ),
                  );
                },
              ),
              // Top bar: name, size, open/download, close.
              PositionedDirectional(
                start: 0,
                end: 0,
                top: 0,
                child: Container(
                  padding: const EdgeInsetsDirectional.fromSTEB(16, 8, 8, 8),
                  decoration: const BoxDecoration(
                    gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Colors.black54, Colors.transparent]),
                  ),
                  child: Row(children: [
                    Expanded(
                      child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                        Text(a.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: Colors.white, fontWeight: FontWeight.w600, fontSize: 15)),
                        Text([if (many) '${_at + 1} / ${widget.images.length}', if (a.width != null && a.height != null) '${a.width}×${a.height}', fileSize(a.size)].join(' · '),
                            style: const TextStyle(color: Colors.white70, fontSize: 12.5)),
                      ]),
                    ),
                    if (a.enc != null)
                      IconButton(
                        tooltip: l10n.imageDownloadDecrypt,
                        color: Colors.white,
                        icon: const Icon(Icons.download_rounded),
                        onPressed: () async {
                          final messenger = ScaffoldMessenger.maybeOf(context);
                          final msg = await saveEncrypted(a);
                          messenger?.showSnackBar(SnackBar(content: Text(msg)));
                        },
                      )
                    else
                      IconButton(
                        tooltip: l10n.imageOpenFull,
                        color: Colors.white,
                        icon: const Icon(Icons.open_in_new_rounded),
                        onPressed: () => openWebUrl(a.url),
                      ),
                    IconButton(
                      tooltip: l10n.imageCloseEsc,
                      color: Colors.white,
                      icon: const Icon(Icons.close_rounded),
                      onPressed: () => Navigator.of(context).pop(),
                    ),
                  ]),
                ),
              ),
              if (many && _at > 0) _arrow(left: true),
              if (many && _at < widget.images.length - 1) _arrow(left: false),
            ]),
          ),
        ),
      ),
    );
  }

  Widget _arrow({required bool left}) => PositionedDirectional(
        start: left ? 12 : null,
        end: left ? null : 12,
        top: 0,
        bottom: 0,
        child: Center(
          child: IconButton.filled(
            style: IconButton.styleFrom(backgroundColor: Colors.black54, foregroundColor: Colors.white, minimumSize: const Size(44, 44)),
            tooltip: left ? l10n.commonPrevious : l10n.commonNext,
            icon: Icon(left ? Icons.chevron_left_rounded : Icons.chevron_right_rounded, size: 28),
            onPressed: () => _go(left ? -1 : 1),
          ),
        ),
      );
}
