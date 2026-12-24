import 'package:material_ui/material_ui.dart';

import 'data.dart';

void main() => runApp(const MaterialApp(title: 'Rows', debugShowCheckedModeBanner: false, home: Rows()));

class Rows extends StatefulWidget {
  const Rows({super.key});

  @override
  State<Rows> createState() => _RowsState();
}

class _RowsState extends State<Rows> {
  final List<RowData> _rows = buildRows(10000);
  final ScrollController _scroll = ScrollController();
  late List<RowData> _shown = _rows;

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _find(String text) {
    final wanted = text.toLowerCase();
    setState(() => _shown = _rows.where((row) => row.label.contains(wanted)).toList(growable: false));
    _scroll.jumpTo(0);
  }

  @override
  Widget build(BuildContext context) {
    final dim = TextStyle(color: ColorScheme.of(context).onSurfaceVariant);
    return Scaffold(
      body: Column(
        children: [
          Container(
            height: 96,
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: 8,
              children: [
                SizedBox(
                  height: 36,
                  child: TextField(
                    onChanged: _find,
                    decoration: const InputDecoration(
                      hintText: 'Filter',
                      border: OutlineInputBorder(),
                      contentPadding: EdgeInsets.symmetric(horizontal: 8),
                    ),
                  ),
                ),
                Text('${_shown.length} of ${_rows.length}'),
              ],
            ),
          ),
          Expanded(
            child: ListView.builder(
              controller: _scroll,
              itemExtent: 32,
              itemCount: _shown.length,
              itemBuilder: (context, index) {
                final row = _shown[index];
                return Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 16),
                  child: Row(
                    children: [
                      SizedBox(width: 64, child: Text('${row.id}', style: dim)),
                      Text(row.label),
                    ],
                  ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }
}
