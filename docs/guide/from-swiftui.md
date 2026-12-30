# From SwiftUI

Much will feel familiar: views are described and not built step by step, state lives where it is used, and arguments have names. This page shows what is called differently, and where Mosaic thinks differently. Read [chapter 1](01-first-program.md) and [chapter 2](02-views.md) first.

## The same view twice

```swift
struct BookList: View {
    let books: [Book]
    let onOpen: (Book.ID) -> Void
    @State private var query = ""

    private var found: [Book] {
        books.filter { $0.title.localizedCaseInsensitiveContains(query) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            TextField("Search", text: $query)
            if found.isEmpty { Text("Nothing found") }
            ForEach(found) { book in
                Button(book.title) { onOpen(book.id) }
                    .padding(8)
                    .background(.quaternary, in: .rect(cornerRadius: 8))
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
      Button(pad: space.sm, radius: radius.md, on click => open(book.id)) { book.title }
    }
  }
}
```

Components with a design are imported from `std.ui`; `mosaic fix` writes the line.

## What is what

| SwiftUI | Mosaic | |
|---|---|---|
| `struct Name: View` | `component Name` | [5](05-components.md) |
| `let title: String` | `property title: string` | [5](05-components.md) |
| A closure such as `onOpen` | `event open(…)` | [5](05-components.md) |
| `@State` | `state` | [3](03-state.md) |
| `@Binding` | A property with an event, and `bind` where it is used | [5](05-components.md) |
| `var x: T { … }` | `computed x = …`, which is remembered until something changes | [3](03-state.md) |
| `@Observable`, `@StateObject` | `service` | [10](10-shared-state.md) |
| `@Environment`, `.environment` | `consume`, `provide`, `context` | [10](10-shared-state.md) |
| `@AppStorage` | `storage` in a service | [10](10-shared-state.md) |
| `@FocusState` | `id: "name"`, and `focus.to("name")` | [9](09-input.md) |
| `HStack`, `VStack`, `ZStack` | `Row`, `Column`, `Box` | [2](02-views.md) |
| `Spacer()` | `Spacer()`, or `fill: true` on the view that should grow | [7](07-layout.md) |
| `LazyVStack` | `Column(lazy: true)` in a `Scroll` | [6](06-lists.md) |
| `LazyVGrid`, `Grid` | `Grid` | [7](07-layout.md) |
| `ForEach(items) { … }` | `for item in items key item.id { … }` | [6](06-lists.md) |
| `.padding().background()` | `pad: …, background: …` as arguments, in any order | [7](07-layout.md) |
| `ViewModifier`, `ButtonStyle` | `template`, and `use` | [8](08-look.md) |
| `@ViewBuilder content` | `property children: View` | [5](05-components.md) |
| `GeometryReader` | `self.width` | [7](07-layout.md) |
| `NavigationStack`, `NavigationLink` | `route` in the `app`, and `Link` | [12](12-screens.md) |
| `.sheet`, `.alert`, `.popover` | `if … { Sheet(…) }`, `Dialog`, `Popover` | [12](12-screens.md) |
| `.task { … }` | `mount { … }`, or `async computed` | [11](11-async.md) |
| `scenePhase` | `window.active`, `window.visible` | [9](09-input.md) |
| `.onChange(of: x)` | `watch x { … }` | [11](11-async.md) |
| `withAnimation`, `.animation` | `animate`, and `enter` and `exit` for what comes and goes | [13](13-motion.md) |
| `matchedGeometryEffect` | `shared` | [13](13-motion.md) |
| `Canvas`, `Layout` | `draw`, `layout` | [16](16-drawing.md) |
| `UIViewRepresentable` | `platform` | [18](18-other-languages.md) |
| XCTest, ViewInspector | `test`, `render`, `view.find` | [14](14-tests.md) |
| `guard let x else { return }` | `let x = … else { return }` | [4](04-values.md) |
| `switch` | `match`, which also gives a value | [4](04-values.md) |

## What works differently

**The order of modifiers doesn't matter, because there are none.** `.padding().background()` and `.background().padding()` look different in SwiftUI. In Mosaic both are arguments of one view, and mean what they mean in CSS: the background is behind the padding. A view has no space outside of its background: that is the `gap` of what is around it.

**Views share space by one rule.** In SwiftUI, parents propose sizes and children answer. In Mosaic, rows and columns work like flexbox: each view says how large it wants to be, `fill: true` takes what is left, and what is too much is shared. You never need a `GeometryReader` to find out what goes on.

**What is updated is exact.** SwiftUI evaluates a `body` again and compares. Mosaic knows for each view what it reads, and changes only that. Splitting a view into smaller ones to make it faster isn't necessary.

**Events go up, and values go down.** There is no `Binding` that can be passed through five views. The one who owns a value changes it. `bind` is short for a value and its event, one level at a time.

**Structs in state are simply changed.** `book.title = "Emma"` works, and so does `books[2].is_read = true`. There are no classes, so there is no question of whether a change is seen.

**Not only on Apple's systems.** The same program runs in browsers, on Windows, Linux and Android, and in terminals. What looks native, and what looks the same everywhere, is up to you: see `fidelity` in [chapter 19](19-shipping.md).

---

[Contents](README.md) · [From React](from-react.md) · [From Flutter and Jetpack Compose](from-flutter-and-compose.md) · [From Vue and Svelte](from-vue-and-svelte.md)
