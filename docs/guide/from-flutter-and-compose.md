# From Flutter and Jetpack Compose

You describe an interface as a function of its state, with rows, columns and pieces of your own. Mosaic does the same. This page shows what is called differently, and where Mosaic thinks differently. Read [chapter 1](01-first-program.md) and [chapter 2](02-views.md) first.

## The same view three times

```dart
class BookList extends StatefulWidget {
  const BookList({super.key, required this.books, required this.onOpen});
  final List<Book> books;
  final ValueChanged<String> onOpen;

  @override
  State<BookList> createState() => _BookListState();
}

class _BookListState extends State<BookList> {
  String query = '';

  @override
  Widget build(BuildContext context) {
    final found = widget.books
        .where((b) => b.title.toLowerCase().contains(query.toLowerCase()))
        .toList();
    return Column(
      spacing: 12,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        TextField(
          decoration: const InputDecoration(labelText: 'Search'),
          onChanged: (text) => setState(() => query = text),
        ),
        if (found.isEmpty) const Text('Nothing found'),
        for (final book in found)
          FilledButton(
            key: ValueKey(book.id),
            onPressed: () => widget.onOpen(book.id),
            child: Text(book.title),
          ),
      ],
    );
  }
}
```

```kotlin
@Composable
fun BookList(books: List<Book>, onOpen: (String) -> Unit) {
    val query = rememberTextFieldState()
    val found = remember(books, query.text) {
        books.filter { it.title.contains(query.text, ignoreCase = true) }
    }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        TextField(state = query, label = { Text("Search") })
        if (found.isEmpty()) Text("Nothing found")
        for (book in found) {
            key(book.id) {
                Button(onClick = { onOpen(book.id) }) { Text(book.title) }
            }
        }
    }
}
```

```mosaic
import std.ui.{Button, TextField}

export struct Book { id: string, title: string }

export component BookList {
  property books: List<Book>
  event open(id: string)
  state query = ""
  computed found = books.filter(b => b.title.lower().contains(query.lower()))

  Column(gap: space.md, align: .start) {
    TextField(label: "Search", value: bind query)
    if found.is_empty { Text("Nothing found") }
    for book in found key book.id {
      Button(use Primary, on click => open(book.id)) { book.title }
    }
  }
}
```

Components with a design are imported from `std.ui`; `mosaic fix` writes the line.

## What is what

| Flutter | Compose | Mosaic | |
|---|---|---|---|
| `StatelessWidget`, `StatefulWidget` | `@Composable fun Name(…)` | `component Name { … }` | [5](05-components.md) |
| A `final` field | A parameter | `property title: string` | [5](05-components.md) |
| A callback such as `onOpen` | The same | `event open(id: string)` | [5](05-components.md) |
| `setState`, `ValueNotifier` | `remember { mutableStateOf(0) }` | `state count = 0`, and then `count += 1` | [3](03-state.md) |
| A `final` in `build` | `remember(key)`, `derivedStateOf` | `computed` | [3](03-state.md) |
| `child`, `children` | `content: @Composable () -> Unit` | `property children: View` | [5](05-components.md) |
| `Row`, `Column`, `Stack`, `Wrap` | `Row`, `Column`, `Box`, `FlowRow` | `Row`, `Column`, `Box`, `Flow` | [7](07-layout.md) |
| `Container`, `Padding`, `SizedBox` | `Modifier` | Arguments: `pad: space.md, width: 120px` | [2](02-views.md) |
| `Expanded` | `Modifier.weight(1f)` | `fill: true` | [7](07-layout.md) |
| `ListView.builder` | `LazyColumn` | `Column(lazy: true)` in a `Scroll` | [6](06-lists.md) |
| `ValueKey` | `key` | `for x in list key x.id { … }` | [6](06-lists.md) |
| `LayoutBuilder` | `BoxWithConstraints` | `self.width` | [7](07-layout.md) |
| `AppLifecycleListener` | `Lifecycle` | `window.active`, `window.visible` | [9](09-input.md) |
| `InheritedWidget` | `CompositionLocal` | `context`, `provide`, `consume` | [10](10-shared-state.md) |
| Provider, Riverpod, Bloc | `ViewModel`, `StateFlow` | `service` | [10](10-shared-state.md) |
| `initState`, `dispose` | `DisposableEffect` | `mount { … }`, and `defer` in it | [11](11-async.md) |
| `FutureBuilder` | `produceState` | `async computed`, and then `match` | [11](11-async.md) |
| `Navigator`, go_router | Navigation 3 | `route` in the `app`, and `Link` | [12](12-screens.md) |
| `showDialog` | `AlertDialog` | `if … { Dialog(…) }` | [12](12-screens.md) |
| `AnimatedContainer` | `animateDpAsState` and others | `animate: motion.settle` | [13](13-motion.md) |
| `AnimatedSwitcher` | `AnimatedVisibility` | `enter`, `exit` | [13](13-motion.md) |
| `Hero` | `SharedTransitionLayout` | `shared: "name"` | [13](13-motion.md) |
| `ThemeData` | `MaterialTheme` | `theme` | [8](08-look.md) |
| `CustomPaint` | `Canvas` | `draw` | [16](16-drawing.md) |
| Platform views | `AndroidView` | `platform` | [18](18-other-languages.md) |
| `testWidgets` | `createComposeRule` | `test`, `render`, `view.find` | [14](14-tests.md) |

## What works differently

**Nothing is built again.** Flutter calls `build` again, and Compose the functions whose state has changed. In Mosaic each view is connected with the values that it reads, and only those views change. So there is nothing to `remember`, no `const` in front of widgets, no question of what is stable, and no reason to split a component to make it faster.

**State is simply changed.** `books[2].title = "Emma"` and `books.push(book)` update the screen. There is no `setState` to forget, and no list whose changes nobody sees. Lists and structs are values: a copy stays what it was, whatever happens to the original.

**No modifiers, and no widgets for space.** In Compose, `padding` before `background` isn't the same as after it. In Mosaic both are arguments of the view, their order means nothing, and the background is always behind the padding. Views have no space around themselves: that is the `gap` of the container.

**Containers have other habits.** Rows and columns are as large as what is in them, unless something in them fills or the container around them stretches them. Those of Flutter take all the space along their axis. A `Column` stretches its children. In Flutter it centers them, and in Compose they stand at the start: that is `align: .start`. A `Row` centers its children, as in Flutter but not in Compose.

```mosaic
import std.ui.{IconButton}

export component App {
  Column(width: .fill, height: .fill) {
    Row(pad: space.md, border_bottom: color.line) {
      Text("Books", font: font.heading, fill: true)
      IconButton(icon: .plus, label: "Add a book", on click {})
    }
    Scroll(fill: true) {
      Column(pad: space.md, lazy: true) {
        for number in 1..1000 { Text("Book $number") }
      }
    }
  }
}
```

If a row is too narrow, its texts give way first. What still doesn't fit sticks out at the end, and is never cut silently.

**`context` is something else.** There is no `BuildContext`. The tokens of the theme, such as `color.accent`, are there everywhere, and what comes from elsewhere is named with `consume`. A `context` in Mosaic is a value for a part of the screen.

**Waiting ends with the component.** After an `await` you don't ask whether it is still `mounted`, and there is no scope to choose. If the component goes away, its handler stops where it waits.

**It isn't Material.** The library has a look of its own, which your `theme` changes. In browsers Mosaic makes HTML and CSS, not a canvas, unless you ask for `.exact` in [chapter 19](19-shipping.md).

## What trips people up

| Instead of | Write |
|---|---|
| `16`, `16.dp` | `16px`. It isn't a dot of the display either |
| `'text'` | `"text"`. In single quotes stands one character |
| `x ?: y`, `x!!`, `x!` | `x ?? y`, or `if let value = x { … }` |
| `{ it.id }` | `book => book.id` |
| `switch`, `when` | `match`. `when` changes the look: `when hovered { … }` |
| `LaunchedEffect(id)` to load something | `async computed`. `watch id { … }` doesn't run at the start, only when `id` has changed |
| `Theme.of(context).colorScheme.primary` | `color.accent` |

`mosaic docs` knows the names that you know: `mosaic docs LazyColumn` shows `Column`.

---

[Contents](README.md) · [From React](from-react.md) · [From SwiftUI](from-swiftui.md) · [From Vue and Svelte](from-vue-and-svelte.md)
