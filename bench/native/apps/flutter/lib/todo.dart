import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

void main() => runApp(const MaterialApp(title: 'To do', debugShowCheckedModeBanner: false, home: Todo()));

enum Filter {
  all('All'),
  open('Open'),
  done('Done');

  const Filter(this.title);

  final String title;

  bool accepts(Item item) => this == all || item.done == (this == done);
}

class Item {
  Item(this.text);

  String text;
  bool done = false;
}

class Todo extends StatefulWidget {
  const Todo({super.key});

  @override
  State<Todo> createState() => _TodoState();
}

class _TodoState extends State<Todo> {
  final List<Item> _items = [];
  final TextEditingController _draft = TextEditingController();
  final FocusNode _draftFocus = FocusNode();
  Filter _filter = Filter.all;

  @override
  void dispose() {
    _draft.dispose();
    _draftFocus.dispose();
    super.dispose();
  }

  void _add() {
    final text = _draft.text.trim();
    if (text.isNotEmpty) {
      setState(() => _items.add(Item(text)));
      _draft.clear();
    }
    _draftFocus.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final shown = _items.where(_filter.accepts).toList();
    final open = _items.where((item) => !item.done).length;
    return Scaffold(
      body: SingleChildScrollView(
        padding: const EdgeInsets.all(16),
        child: Align(
          alignment: Alignment.topCenter,
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 520),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: 12,
              children: [
                const Text('To do', style: TextStyle(fontSize: 32)),
                Row(
                  spacing: 8,
                  children: [
                    Expanded(
                      child: TextField(
                        controller: _draft,
                        focusNode: _draftFocus,
                        onSubmitted: (_) => _add(),
                        decoration: const InputDecoration(hintText: 'What needs doing?', isDense: true, border: OutlineInputBorder()),
                      ),
                    ),
                    ValueListenableBuilder(
                      valueListenable: _draft,
                      builder: (context, value, _) => FilledButton(onPressed: value.text.trim().isEmpty ? null : _add, child: const Text('Add')),
                    ),
                  ],
                ),
                SegmentedButton(
                  segments: [for (final filter in Filter.values) ButtonSegment(value: filter, label: Text(filter.title))],
                  selected: {_filter},
                  onSelectionChanged: (selected) => setState(() => _filter = selected.single),
                ),
                Text('$open left'),
                if (shown.isEmpty)
                  Text('Nothing here', style: TextStyle(color: ColorScheme.of(context).onSurfaceVariant))
                else
                  Column(
                    children: [
                      for (final item in shown)
                        ItemView(
                          key: ObjectKey(item),
                          item: item,
                          onChanged: () => setState(() {}),
                          onDeleted: () => setState(() => _items.remove(item)),
                        ),
                    ],
                  ),
                if (open < _items.length)
                  TextButton(onPressed: () => setState(() => _items.removeWhere((item) => item.done)), child: const Text('Clear done')),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class ItemView extends StatefulWidget {
  const ItemView({super.key, required this.item, required this.onChanged, required this.onDeleted});

  final Item item;
  final VoidCallback onChanged;
  final VoidCallback onDeleted;

  @override
  State<ItemView> createState() => _ItemViewState();
}

class _ItemViewState extends State<ItemView> {
  final TextEditingController _editor = TextEditingController();
  bool _editing = false;

  @override
  void dispose() {
    _editor.dispose();
    super.dispose();
  }

  void _edit() {
    _editor.text = widget.item.text;
    setState(() => _editing = true);
  }

  void _cancel() => setState(() => _editing = false);

  void _save(String text) {
    _editing = false;
    if (text.trim().isEmpty) {
      widget.onDeleted();
    } else {
      widget.item.text = text.trim();
      widget.onChanged();
    }
  }

  void _toggle() {
    widget.item.done = !widget.item.done;
    widget.onChanged();
  }

  @override
  Widget build(BuildContext context) {
    if (_editing) {
      return CallbackShortcuts(
        bindings: {const SingleActivator(LogicalKeyboardKey.escape): _cancel},
        child: Focus(
          onFocusChange: (focused) {
            if (!focused && _editing) _cancel();
          },
          child: TextField(
            controller: _editor,
            autofocus: true,
            onSubmitted: _save,
            decoration: const InputDecoration(isDense: true, border: OutlineInputBorder()),
          ),
        ),
      );
    }
    final item = widget.item;
    return Row(
      spacing: 8,
      children: [
        Expanded(
          child: InkWell(
            onTap: _toggle,
            child: Row(
              children: [
                Checkbox(value: item.done, onChanged: (_) => _toggle()),
                Expanded(
                  child: Opacity(
                    opacity: item.done ? 0.6 : 1,
                    child: Text(item.text, style: item.done ? const TextStyle(decoration: TextDecoration.lineThrough) : null),
                  ),
                ),
              ],
            ),
          ),
        ),
        TextButton(onPressed: _edit, child: const Text('Edit')),
        TextButton(onPressed: widget.onDeleted, child: const Text('Delete')),
      ],
    );
  }
}
