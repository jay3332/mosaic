# 5 Components

As soon as a program does more than one thing, you split it into components of your own. A component is a good size when you can say in one sentence what it is for.

## A row for a book

```mosaic
import std.ui.{Avatar, Badge}

struct Book {
  title: string
  author: string
  is_read: bool = false
}

component BookRow {
  property book: Book

  Row(pad: space.md, gap: space.md, border_bottom: color.line) {
    Avatar(name: book.author)
    Column(fill: true) {
      Text(book.title, font: font.body.semibold, overflow: .ellipsis)
      Text(book.author, color: color.text_muted, overflow: .ellipsis)
    }
    if book.is_read { Badge("Read", tone: .success) }
  }
}

export component App {
  Column(max_width: 520px) {
    BookRow(book: Book(title: "Kindred", author: "Octavia E. Butler"))
    BookRow(book: Book(title: "Emma", author: "Jane Austen", is_read: true))
  }
}
```

![Two rows, each with a round field with initials, a title and an author. The second one has a green label "Read"](book-rows.png)

A `property` is what a component wants to be told by the one who uses it. Without it, the program is wrong. With a default, `property compact: bool = false`, it may be left out. Inside of the component a property can be read but not changed: it belongs to the other side.

`overflow: .ellipsis` shortens a text that is too long, with "…" at its end.

Each component shows exactly one view. If you need two, put them into a `Column` or a `Row`.

## Tell the parent

`BookRow` can't change its book. But it can say that something has happened, with an **event**:

```mosaic
import std.ui.{Button, Checkbox, IconButton}

struct Book {
  title: string
  is_read: bool = false
}

component BookRow {
  property book: Book
  event toggle()
  event remove()

  Row(pad: space.md, gap: space.sm, border_bottom: color.line) {
    Checkbox(label: book.title, value: book.is_read, fill: true, on change(_) => toggle())
    IconButton(icon: .trash, label: "Remove ${book.title}", on click => remove())
  }
}

export component App {
  state kindred = Book(title: "Kindred")
  state is_there = true

  Column(max_width: 520px) {
    if is_there {
      BookRow(book: kindred, on toggle => kindred.is_read = !kindred.is_read, on remove => is_there = false)
    } else {
      Button(on click => is_there = true) { "Bring it back" }
    }
  }
}
```

![A row with a box to check, the title and a button with a bin](book-events.png)

So values go down, and events go up. The state is in one place, here in `App`, and whoever reads the code finds every change to it there.

- An event is called like a function: `toggle()`.
- The parent has to say what happens on each event, otherwise `mosaic check` complains. For one that may be ignored, write `event remove?()`. Then `if remove != none { … }` shows something only where somebody listens, such as the button with the bin.
- An event can have values with it: `event rename(title: string)`. The parent gets them as `on rename(title) => …`. When it doesn't need one, it writes `_`.
- A component between the two only passes an event on, and there the name is enough: `BookRow(book: book, on toggle, on remove)` calls the events `toggle` and `remove` of the component where it stands.

## Changing something for the parent

A component for a number has to show it and to change it. If the event for the change is called `change`, or `…_change` after the property, the parent can use `bind`, as for a text field:

```mosaic
import std.ui.{IconButton}

component PageStepper {
  property page: int
  property pages: int
  event page_change(page: int)

  Row(gap: space.sm) {
    IconButton(icon: .minus, label: "One page back", on click => page_change(max(page - 1, 1)))
    Text("$page of $pages", font: font.body.numeric, min_width: 96px, text_align: .center)
    IconButton(icon: .plus, label: "One page further", on click => page_change(min(page + 1, pages)))
  }
}

export component App {
  state page = 80

  Column(pad: space.xl, gap: space.lg, align: .start) {
    PageStepper(page: bind page, pages: 612)
    Text(if page > 306 { "The second half" } else { "The first half" }, color: color.text_muted)
  }
}
```

![Minus, "80 of 612", plus, and the words "The first half"](page-stepper.png)

`font.body.numeric` has digits that are all equally wide, so nothing jumps when the number changes.

## Views as properties

Many components are a frame around something. They take it as `children`, and whoever uses them writes it in braces:

```mosaic
import std.ui.{Button}

component Panel {
  property title: string
  property actions: View
  property children: View

  Column(
    pad: space.lg,
    gap: space.md,
    background: color.surface_raised,
    border: color.line,
    radius: radius.lg,
  ) {
    Row(gap: space.sm) {
      Text(title, font: font.heading, fill: true)
      actions
    }
    children
  }
}

export component App {
  state count = 2

  Column(pad: space.xl, max_width: 520px) {
    Panel(title: "On my table", actions: Button(on click => count += 1) { "Add" }) {
      Text("$count books")
      Text("The oldest one has been here since March.", color: color.text_muted)
    }
  }
}
```

![A frame with the title "On my table", a button on the right, and two lines of text](panel.png)

`children` is the name that braces fill. Any other property of the kind `View`, like `actions`, is given as an argument. Several views stand in braces there, too: `actions: { EditButton() DeleteButton() }`. If nobody gives one, nothing is there.

A component of one's own can also be a part of a text. Its view is a `Span` then, `component Term { property word: string; Span(word, underline: true) }`, and it stands among the strings: `Text { "Read the "; Term("terms") }`. A frame around such words has a property `children: TextPart` and shows it in a `Text`.

The button is written in `App`, so its handler changes the state of `App`, although `Panel` decides where the button stands.

## When a function is enough

If a piece of interface has no state and no events, a function that returns a `View` does it too:

```mosaic
import std.ui.{Base}

func fact(name: string, value: string) -> View = Column {
  Text(name, font: font.caption, color: color.text_muted)
  Text(value, font: font.body.semibold)
}

export component App {
  Row(pad: space.xl, gap: space.xl) {
    fact("Pages", "612")
    fact("Year", "1965")
    fact("Language", "English")
  }
}
```

![Three facts side by side, each with a small gray name above a bold value](facts.png)

---

[Values and functions](04-values.md) · [Contents](README.md) · Next: [Lists and choices](06-lists.md)
