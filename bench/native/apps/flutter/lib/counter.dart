import 'package:material_ui/material_ui.dart';

void main() => runApp(const MaterialApp(title: 'Counter', debugShowCheckedModeBanner: false, home: Counter()));

class Counter extends StatefulWidget {
  const Counter({super.key});

  @override
  State<Counter> createState() => _CounterState();
}

class _CounterState extends State<Counter> {
  int _count = 0;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          spacing: 16,
          children: [
            Text('$_count', style: const TextStyle(fontSize: 40)),
            Row(
              mainAxisSize: MainAxisSize.min,
              spacing: 8,
              children: [
                FilledButton(onPressed: _count > 0 ? () => setState(() => _count--) : null, child: const Text('Less')),
                FilledButton(onPressed: () => setState(() => _count++), child: const Text('More')),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
