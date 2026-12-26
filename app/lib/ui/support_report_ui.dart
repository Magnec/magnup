// Reports of the support centre (5.0 K5d, PROTOCOL §41 **Reports**): a whole page, opened
// from the manage page. A part of support_ui.dart.
//
// Charts follow the dataviz method: one hue per series in a fixed order (validated pair,
// light and dark), thin marks with rounded ends, recessive grid, a legend, values on hover
// or tap, and a table view of the daily numbers.

part of 'support_ui.dart';

bool get _dark => MagnupColors.panel.computeLuminance() < 0.2;
Color get _seriesNew => _dark ? const Color(0xFF338CED) : const Color(0xFF257DE0);
Color get _seriesDone => _dark ? const Color(0xFFE76624) : const Color(0xFFF47230);

/// A duration in words: seconds, minutes, hours or days.
String supportDuration(int? ms) {
  if (ms == null) return '–';
  String one(double v) => (v >= 10 ? v.round().toString() : v.toStringAsFixed(1)).replaceAll('.', L10n.isTurkish ? ',' : '.');
  final s = ms / 1000;
  if (s < 60) return l10n.supportDurSec(s.round());
  if (s < 3600) return l10n.supportDurMin((s / 60).round());
  if (s < 48 * 3600) return l10n.supportDurHour(one(s / 3600));
  return l10n.supportDurDay(one(s / 86400));
}

String _pct(int part, int whole) => whole == 0 ? '–' : '%${(part * 100 / whole).round()}';

String _shortDay(String iso) {
  final p = iso.split('-');
  return p.length == 3 ? '${p[2]}.${p[1]}' : iso;
}

class _ReportPane extends StatefulWidget {
  const _ReportPane({required this.session, required this.wide});
  final AccountSession session;
  final bool wide;

  @override
  State<_ReportPane> createState() => _ReportPaneState();
}

class _ReportPaneState extends State<_ReportPane> {
  int _days = 30;
  DateTimeRange? _custom;
  int? _inbox, _team;
  String? _agent;
  SupportReport? _report;
  String? _error;
  bool _loading = false, _exporting = false, _table = false;
  int _seq = 0;

  SupportData get _sp => widget.session.support;

  @override
  void initState() {
    super.initState();
    _load();
  }

  /// The range as the server takes it: whole local days, the last one today.
  Map<String, dynamic> _params() {
    final now = DateTime.now();
    final DateTime from, to;
    if (_custom case final c?) {
      from = DateTime(c.start.year, c.start.month, c.start.day);
      to = DateTime(c.end.year, c.end.month, c.end.day + 1);
    } else {
      to = DateTime(now.year, now.month, now.day + 1);
      from = DateTime(to.year, to.month, to.day - _days);
    }
    return {
      'from': from.millisecondsSinceEpoch,
      'to': to.millisecondsSinceEpoch,
      if (_inbox != null) 'inbox': _inbox,
      if (_team != null) 'team': _team,
      if (_agent != null) 'agent': _agent,
    };
  }

  Future<void> _load() async {
    final seq = ++_seq;
    setState(() {
      _loading = true;
      _error = null;
    });
    final (r, err) = await AppScope.read(context).supportReport(widget.session, _params());
    if (!mounted || seq != _seq) return;
    setState(() {
      _loading = false;
      _error = err;
      if (r != null) _report = r;
    });
  }

  Future<void> _export() async {
    setState(() => _exporting = true);
    final d = DateTime.now();
    final name = 'magnup-support-${d.year}-${d.month.toString().padLeft(2, '0')}-${d.day.toString().padLeft(2, '0')}.csv';
    final (where, err) = await AppScope.read(context).supportExport(widget.session, _params(), name);
    if (!mounted) return;
    setState(() => _exporting = false);
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? l10n.supportExported(where ?? name))));
  }

  Future<void> _pickRange() async {
    final now = DateTime.now();
    final r = await showDateRangePicker(
      context: context,
      firstDate: DateTime(now.year - 3),
      lastDate: now,
      initialDateRange: _custom ?? DateTimeRange(start: now.subtract(Duration(days: _days - 1)), end: now),
    );
    if (r == null) return;
    if (r.end.difference(r.start).inDays > 365) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(l10n.supportRangeTooLong)));
      return;
    }
    setState(() => _custom = r);
    await _load();
  }

  @override
  Widget build(BuildContext context) {
    final r = _report;
    final agents = _sp.members.where((m) => m.role != 'viewer').toList();
    final filters = Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Wrap(spacing: 8, runSpacing: 8, children: [
      // Chips, not a segmented button: they wrap on a narrow phone.
      for (final d in const [7, 30, 90])
        ChoiceChip(
          label: Text(l10n.supportLastDays(d)),
          selected: _custom == null && _days == d,
          onSelected: (_) {
            setState(() {
              _days = d;
              _custom = null;
            });
            _load();
          },
        ),
      ChoiceChip(
        avatar: const Icon(Icons.date_range, size: 16),
        label: Text(_custom == null ? l10n.supportCustomRange : '${_custom!.start.day}.${_custom!.start.month} – ${_custom!.end.day}.${_custom!.end.month}'),
        selected: _custom != null,
        onSelected: (_) => _pickRange(),
      ),
      ]),
      // Room for the floating labels above the boxes.
      const SizedBox(height: 20),
      LayoutBuilder(builder: (context, box) {
        // Side by side on a desktop, one per line on a phone.
        final w = box.maxWidth < 600 ? box.maxWidth : 220.0;
        return Wrap(spacing: 10, runSpacing: 18, children: [
          for (final d in <Widget>[
      _filter<int>(l10n.supportReportInbox, _inbox, [for (final i in _sp.inboxes) (i.id, i.name)], (v) => _inbox = v),
            if (_sp.teams.isNotEmpty) _filter<int>(l10n.supportTeam, _team, [for (final t in _sp.teams) (t.id, t.name)], (v) => _team = v),
            _filter<String>(l10n.supportReportAgent, _agent, [for (final m in agents) (m.user, m.shown)], (v) => _agent = v),
          ])
            SizedBox(width: w, child: d),
        ]);
      }),
    ]);
    return _Pane(
      sec: _Sec.reports,
      wide: widget.wide,
      maxWidth: 1120,
      hint: r == null || r.timezone.isEmpty ? null : l10n.supportReportTz(r.timezone),
      action: Wrap(spacing: 8, runSpacing: 8, children: [
        OutlinedButton.icon(
          icon: _exporting ? const SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2)) : const Icon(Icons.download_outlined, size: 18),
          label: Text(l10n.supportExportCsv),
          onPressed: _exporting || r == null ? null : _export,
        ),
        IconButton(tooltip: l10n.supportRefresh, icon: const Icon(Icons.refresh), onPressed: _loading ? null : _load),
      ]),
      children: [
        filters,
        // Always there, so the page does not jump while a filter loads.
        Padding(padding: const EdgeInsets.only(top: 14, bottom: 14), child: SizedBox(height: 2, child: _loading && r != null ? const LinearProgressIndicator(minHeight: 2) : null)),
        if (_error != null && r == null) Center(child: Padding(padding: const EdgeInsets.all(32), child: Text(_error!, textAlign: TextAlign.center))),
        if (_error != null && r != null) Padding(padding: const EdgeInsets.only(bottom: 12), child: Text(_error!, style: TextStyle(color: MagnupColors.danger))),
        if (r == null && _error == null) const Padding(padding: EdgeInsets.all(48), child: Center(child: CircularProgressIndicator())),
        if (r != null) ..._body(r),
      ],
    );
  }

  Widget _filter<T>(String label, T? value, List<(T, String)> items, void Function(T?) set) => DropdownButtonFormField<T?>(
          initialValue: value,
          isExpanded: true,
          decoration: InputDecoration(labelText: label, isDense: true),
          items: [
            DropdownMenuItem<T?>(value: null, child: Text(l10n.supportAll)),
            for (final (v, t) in items) DropdownMenuItem<T?>(value: v, child: Text(t, overflow: TextOverflow.ellipsis)),
          ],
          onChanged: (v) {
            setState(() => set(v));
            _load();
          },
      );

  List<Widget> _body(SupportReport r) {
    final s = r.summary;
    final rated = s.csatAnswered;
    final satisfied = r.csatDistribution[3] + r.csatDistribution[4];
    final empty = s.conversations == 0 && s.resolved == 0 && rated == 0;
    return [
      LayoutBuilder(builder: (context, box) {
        // Seven in a row where they fit, else four and three, else pairs (no lone card
        // after a long row). With the bot's card there are eight: two rows of four.
        final cols = box.maxWidth >= 1080 && r.botAnswered == 0 ? 7 : (box.maxWidth >= 620 ? 4 : 2);
        final w = (box.maxWidth - 12 * (cols - 1)) / cols;
        return Wrap(spacing: 12, runSpacing: 12, children: [
        for (final k in <_Kpi>[
        _Kpi(l10n.supportKpiNew, '${s.conversations}'),
        _Kpi(l10n.supportKpiResolved, '${s.resolved}'),
        _Kpi(l10n.supportKpiOpen, '${r.openNow}', hint: l10n.supportKpiOpenHint),
        _Kpi(l10n.supportKpiFirstReply, supportDuration(s.firstReply.median), hint: l10n.supportKpiMedianOf(s.firstReply.count)),
        _Kpi(l10n.supportKpiResolution, supportDuration(s.resolution.median), hint: l10n.supportKpiMedianOf(s.resolution.count)),
        _Kpi(l10n.supportKpiSla, _pct(r.slaFirst.$2, r.slaFirst.$1), hint: r.slaFirst.$1 == 0 ? l10n.supportKpiSlaNone : l10n.supportKpiSlaHint(r.slaFirst.$2, r.slaFirst.$1)),
        _Kpi(l10n.supportKpiCsat, s.csatAvg == null ? '–' : '${s.csatAvg!.toStringAsFixed(1).replaceAll('.', L10n.isTurkish ? ',' : '.')} / 5',
            hint: rated == 0 ? l10n.supportKpiCsatNone : l10n.supportKpiCsatHint(_pct(satisfied, rated), rated, r.csatSent)),
        if (r.botAnswered > 0) _Kpi(l10n.supportKpiBot, _pct(r.botAlone, r.botAnswered), hint: l10n.supportKpiBotHint(r.botAlone, r.botAnswered)),
        ])
          SizedBox(width: w, child: k),
      ]);
      }),
      if (empty) Padding(padding: const EdgeInsets.symmetric(vertical: 24), child: Text(l10n.supportReportEmpty, style: TextStyle(color: MagnupColors.muted))),
      const SizedBox(height: 24),
      _Card(
        title: l10n.supportReportDaily,
        action: IconButton(
          tooltip: _table ? l10n.supportShowChart : l10n.supportShowTable,
          icon: Icon(_table ? Icons.bar_chart : Icons.table_rows_outlined, size: 20),
          onPressed: () => setState(() => _table = !_table),
        ),
        child: _table ? _DailyTable(days: r.daily) : _DailyChart(days: r.daily),
      ),
      _Card(title: l10n.supportReportHeatmap, subtitle: l10n.supportReportHeatmapHint, child: _Heatmap(cells: r.heatmap)),
      if (rated > 0) _Card(title: l10n.supportReportCsat, child: _Bars(rows: [for (var i = 5; i >= 1; i--) ('$i', r.csatDistribution[i - 1])], color: _seriesNew, labelWidth: 28)),
      _Card(title: l10n.supportReportAgents, child: _Breakdown(rows: r.agents, nobody: l10n.supportFilterUnassigned, prefix: '@')),
      if (r.teams.any((t) => t.key.isNotEmpty)) _Card(title: l10n.supportTeams, child: _Breakdown(rows: r.teams, nobody: l10n.supportNoTeam)),
      _Card(title: l10n.supportReportInboxes, child: _Breakdown(rows: r.inboxes, nobody: '')),
      if (r.labels.isNotEmpty) _Card(title: l10n.supportReportLabels, child: _Bars(rows: r.labels, color: _seriesNew)),
    ];
  }
}

class _Kpi extends StatelessWidget {
  const _Kpi(this.label, this.value, {this.hint});
  final String label, value;
  final String? hint;

  @override
  Widget build(BuildContext context) => Container(
        constraints: const BoxConstraints(minHeight: 112),
        padding: const EdgeInsets.fromLTRB(14, 12, 14, 12),
        decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(14), border: Border.all(color: MagnupColors.border)),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(label, style: TextStyle(fontSize: 12.5, color: MagnupColors.muted), maxLines: 2),
          const SizedBox(height: 4),
          FittedBox(fit: BoxFit.scaleDown, alignment: Alignment.centerLeft, child: Text(value, style: TextStyle(fontSize: 24, fontWeight: FontWeight.w800, color: MagnupColors.text))),
          if (hint != null) Text(hint!, style: TextStyle(fontSize: 11.5, color: MagnupColors.muted), maxLines: 2),
        ]),
      );
}

class _Card extends StatelessWidget {
  const _Card({required this.title, required this.child, this.subtitle, this.action});
  final String title;
  final String? subtitle;
  final Widget child;
  final Widget? action;

  @override
  Widget build(BuildContext context) => Container(
        margin: const EdgeInsets.only(bottom: 16),
        padding: const EdgeInsets.fromLTRB(16, 12, 16, 16),
        decoration: BoxDecoration(color: MagnupColors.panel, borderRadius: BorderRadius.circular(14), border: Border.all(color: MagnupColors.border)),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Row(children: [
            Expanded(child: Text(title, style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15))),
            if (action != null) action!,
          ]),
          if (subtitle != null) Text(subtitle!, style: TextStyle(fontSize: 12, color: MagnupColors.muted)),
          const SizedBox(height: 12),
          child,
        ]),
      );
}

class _Legend extends StatelessWidget {
  const _Legend(this.items);
  final List<(Color, String)> items;

  @override
  Widget build(BuildContext context) => Wrap(spacing: 16, runSpacing: 4, children: [
        for (final (c, t) in items)
          Row(mainAxisSize: MainAxisSize.min, children: [
            Container(width: 10, height: 10, decoration: BoxDecoration(color: c, borderRadius: BorderRadius.circular(3))),
            const SizedBox(width: 6),
            Text(t, style: TextStyle(fontSize: 12.5, color: MagnupColors.text)),
          ]),
      ]);
}

/// Started and resolved per day: paired bars, a value box on hover or tap.
class _DailyChart extends StatefulWidget {
  const _DailyChart({required this.days});
  final List<(String, int, int)> days;

  @override
  State<_DailyChart> createState() => _DailyChartState();
}

class _DailyChartState extends State<_DailyChart> {
  int? _at;

  int? _index(Offset p, double width) {
    final n = widget.days.length;
    if (n == 0) return null;
    final i = ((p.dx - _DailyPainter.left) / ((width - _DailyPainter.left) / n)).floor();
    return i < 0 || i >= n ? null : i;
  }

  @override
  Widget build(BuildContext context) {
    final days = widget.days;
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      _Legend([(_seriesNew, l10n.supportKpiNew), (_seriesDone, l10n.supportKpiResolved)]),
      const SizedBox(height: 8),
      LayoutBuilder(builder: (context, box) {
        final at = _at;
        return MouseRegion(
          onHover: (e) => setState(() => _at = _index(e.localPosition, box.maxWidth)),
          onExit: (_) => setState(() => _at = null),
          child: GestureDetector(
            onTapDown: (e) => setState(() => _at = _index(e.localPosition, box.maxWidth)),
            child: Stack(clipBehavior: Clip.none, children: [
              CustomPaint(
                size: Size(box.maxWidth, 200),
                painter: _DailyPainter(days: days, at: at, grid: MagnupColors.border, text: MagnupColors.muted, a: _seriesNew, b: _seriesDone, gap: MagnupColors.panel, font: Theme.of(context).textTheme.bodySmall?.fontFamily),
              ),
              if (at != null && at < days.length)
                Positioned(
                  left: (_DailyPainter.left + (box.maxWidth - _DailyPainter.left) * (at + 0.5) / days.length - 80).clamp(0, (box.maxWidth - 160).clamp(0, double.infinity)).toDouble(),
                  top: 0,
                  child: IgnorePointer(
                    child: Container(
                      width: 160,
                      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                      decoration: BoxDecoration(color: MagnupColors.panel2, borderRadius: BorderRadius.circular(8), border: Border.all(color: MagnupColors.border)),
                      child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                        Text(_shortDay(days[at].$1), style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 12.5)),
                        Text('${l10n.supportKpiNew}: ${days[at].$2}', style: const TextStyle(fontSize: 12.5)),
                        Text('${l10n.supportKpiResolved}: ${days[at].$3}', style: const TextStyle(fontSize: 12.5)),
                      ]),
                    ),
                  ),
                ),
            ]),
          ),
        );
      }),
    ]);
  }
}

class _DailyPainter extends CustomPainter {
  _DailyPainter({required this.days, required this.at, required this.grid, required this.text, required this.a, required this.b, required this.gap, this.font});
  static const left = 34.0, bottom = 20.0;
  final List<(String, int, int)> days;
  final int? at;
  final Color grid, text, a, b, gap;

  /// The app's font (a bare TextStyle in a painter would not have it).
  final String? font;

  /// A round step for four grid lines (1, 2, 5 × 10ⁿ).
  static int _step(double v) {
    if (v <= 1) return 1;
    final mag = pow(10, (log(v) / ln10).floor()).toInt();
    for (final m in const [1, 2, 5, 10]) {
      if (m * mag >= v) return m * mag;
    }
    return 10 * mag;
  }

  void _label(Canvas c, String s, Offset at, {TextAlign align = TextAlign.left}) {
    final tp = TextPainter(text: TextSpan(text: s, style: TextStyle(fontSize: 11, color: text, fontFamily: font)), textDirection: TextDirection.ltr)..layout();
    final dx = switch (align) { TextAlign.right => at.dx - tp.width, TextAlign.center => at.dx - tp.width / 2, _ => at.dx };
    tp.paint(c, Offset(dx, at.dy - tp.height / 2));
  }

  @override
  void paint(Canvas canvas, Size size) {
    final h = size.height - bottom;
    final w = size.width - left;
    final top = days.fold<int>(0, (m, d) => max(m, max(d.$2, d.$3)));
    final step = _step(top / 4);
    final scale = step * 4;
    final line = Paint()
      ..color = grid
      ..strokeWidth = 1;
    for (var i = 0; i <= 4; i++) {
      final y = h - h * i / 4;
      canvas.drawLine(Offset(left, y), Offset(size.width, y), line);
      _label(canvas, '${step * i}', Offset(left - 6, y), align: TextAlign.right);
    }
    if (days.isEmpty) return;
    final slot = w / days.length;
    final bar = max(1.0, min(14.0, (slot - 4) / 2 - 1));
    for (var i = 0; i < days.length; i++) {
      final x = left + slot * i + slot / 2;
      if (at == i) canvas.drawRect(Rect.fromLTWH(left + slot * i, 0, slot, h), Paint()..color = grid.withValues(alpha: 0.35));
      for (final (v, c, dx) in [(days[i].$2, a, -bar - 1), (days[i].$3, b, 1.0)]) {
        if (v == 0) continue;
        final bh = max(2.0, h * v / scale);
        final r = RRect.fromRectAndCorners(Rect.fromLTWH(x + dx, h - bh, bar, bh), topLeft: Radius.circular(min(4, bar / 2)), topRight: Radius.circular(min(4, bar / 2)));
        canvas.drawRRect(r, Paint()..color = c);
      }
    }
    // A few day labels: first, middle, last (and more when there is room).
    final every = max(1, (days.length / max(1, (w / 64).floor())).ceil());
    for (var i = 0; i < days.length; i += every) {
      _label(canvas, _shortDay(days[i].$1), Offset(left + slot * i + slot / 2, size.height - bottom / 2), align: TextAlign.center);
    }
  }

  @override
  bool shouldRepaint(_DailyPainter o) => o.days != days || o.at != at || o.a != a || o.grid != grid;
}

class _DailyTable extends StatelessWidget {
  const _DailyTable({required this.days});
  final List<(String, int, int)> days;

  @override
  Widget build(BuildContext context) => SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: DataTable(
          headingRowHeight: 36,
          dataRowMinHeight: 32,
          dataRowMaxHeight: 36,
          columns: [DataColumn(label: Text(l10n.supportDay)), DataColumn(label: Text(l10n.supportKpiNew), numeric: true), DataColumn(label: Text(l10n.supportKpiResolved), numeric: true)],
          rows: [for (final d in days.reversed) DataRow(cells: [DataCell(Text(d.$1)), DataCell(Text('${d.$2}')), DataCell(Text('${d.$3}'))])],
        ),
      );
}

/// Customer messages by weekday and hour: one hue, light to strong.
class _Heatmap extends StatelessWidget {
  const _Heatmap({required this.cells});
  final List<List<int>> cells;

  @override
  Widget build(BuildContext context) {
    final top = cells.fold<int>(0, (m, r) => max(m, r.fold<int>(0, max)));
    final names = l10n.supportWeekdays.split(',');
    final lo = _dark ? const Color(0xFF0E3D7E) : const Color(0xFFCCE3FD);
    final hi = _dark ? const Color(0xFF9DC8F7) : const Color(0xFF0F4A96);
    return LayoutBuilder(builder: (context, box) {
      const labelW = 36.0;
      final cell = ((box.maxWidth - labelW) / 24).clamp(8.0, 40.0);
      return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        for (var d = 0; d < 7; d++)
          Row(children: [
            SizedBox(width: labelW, child: Text(names.length == 7 ? names[d] : '$d', style: TextStyle(fontSize: 11, color: MagnupColors.muted))),
            for (var h = 0; h < 24; h++)
              Tooltip(
                message: l10n.supportHeatCell(names.length == 7 ? names[d] : '$d', h.toString().padLeft(2, '0'), cells[d][h]),
                waitDuration: const Duration(milliseconds: 150),
                child: Container(
                  width: cell - 2,
                  height: cell - 2,
                  margin: const EdgeInsets.all(1),
                  decoration: BoxDecoration(
                    color: cells[d][h] == 0 ? MagnupColors.panel2 : Color.lerp(lo, hi, top <= 1 ? 1 : (cells[d][h] - 1) / (top - 1)),
                    borderRadius: BorderRadius.circular(3),
                  ),
                ),
              ),
          ]),
        Row(children: [
          const SizedBox(width: labelW),
          for (var h = 0; h < 24; h += 6) SizedBox(width: cell * 6, child: Text(h.toString().padLeft(2, '0'), style: TextStyle(fontSize: 11, color: MagnupColors.muted))),
        ]),
        const SizedBox(height: 8),
        Row(children: [
          Text(l10n.supportHeatLess, style: TextStyle(fontSize: 11, color: MagnupColors.muted)),
          const SizedBox(width: 6),
          for (var i = 0; i < 5; i++) Container(width: 14, height: 10, margin: const EdgeInsets.only(right: 2), decoration: BoxDecoration(color: Color.lerp(lo, hi, i / 4), borderRadius: BorderRadius.circular(2))),
          const SizedBox(width: 4),
          Text(l10n.supportHeatMore, style: TextStyle(fontSize: 11, color: MagnupColors.muted)),
        ]),
      ]);
    });
  }
}

/// Horizontal bars with their values written next to them (one series).
class _Bars extends StatelessWidget {
  const _Bars({required this.rows, required this.color, this.labelWidth = 110});
  final List<(String, int)> rows;
  final Color color;
  final double labelWidth;

  @override
  Widget build(BuildContext context) {
    final top = rows.fold<int>(0, (m, r) => max(m, r.$2));
    return Column(children: [
      for (final (name, n) in rows)
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 3),
          child: Row(children: [
            SizedBox(width: labelWidth, child: Text(name, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 13))),
            Expanded(
              child: LayoutBuilder(
                builder: (context, box) => Align(
                  alignment: Alignment.centerLeft,
                  child: Container(
                    width: top == 0 ? 0 : max(2, box.maxWidth * n / top),
                    height: 12,
                    decoration: BoxDecoration(color: color, borderRadius: const BorderRadius.horizontal(right: Radius.circular(4))),
                  ),
                ),
              ),
            ),
            SizedBox(width: 44, child: Text('$n', textAlign: TextAlign.right, style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600))),
          ]),
        ),
    ]);
  }
}

class _Breakdown extends StatelessWidget {
  const _Breakdown({required this.rows, required this.nobody, this.prefix = ''});
  final List<SupportReportRow> rows;
  final String nobody, prefix;

  @override
  Widget build(BuildContext context) {
    if (rows.isEmpty) return Text(l10n.supportReportEmpty, style: TextStyle(color: MagnupColors.muted));
    return SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      child: DataTable(
        headingRowHeight: 36,
        dataRowMinHeight: 34,
        dataRowMaxHeight: 40,
        columnSpacing: 22,
        columns: [
          DataColumn(label: Text(l10n.supportName)),
          DataColumn(label: Text(l10n.supportKpiNew), numeric: true),
          DataColumn(label: Text(l10n.supportKpiResolved), numeric: true),
          DataColumn(label: Text(l10n.supportKpiFirstReply), numeric: true),
          DataColumn(label: Text(l10n.supportKpiResolution), numeric: true),
          DataColumn(label: Text(l10n.supportKpiCsat), numeric: true),
        ],
        rows: [
          for (final r in rows)
            DataRow(cells: [
              DataCell(Text(r.key.isEmpty ? nobody : (r.name.isEmpty ? r.key : '$prefix${r.name}'))),
              DataCell(Text('${r.conversations}')),
              DataCell(Text('${r.resolved}')),
              DataCell(Text(supportDuration(r.firstReply.median))),
              DataCell(Text(supportDuration(r.resolution.median))),
              DataCell(Text(r.csatAvg == null ? '–' : '${r.csatAvg!.toStringAsFixed(1).replaceAll('.', L10n.isTurkish ? ',' : '.')} (${r.csatAnswered})')),
            ]),
        ],
      ),
    );
  }
}
