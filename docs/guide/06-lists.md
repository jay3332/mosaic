# 6 Lists and choices

Most of what programs show are lists: messages, files, songs, books. This chapter has our first small app that you could really use.

## One view for each item

```mosaic
import std.ui.{Checkbox, IconButton}

struct Book {
  id: int
  title: string
  is_read: bool = false
}

export component App {
  state books =
    [Book(id: 1, title: "Kindred", is_read: true), Book(id: 2, title: "Dune"), Book(id: 3, title: "Emma")]

  Column(pad: space.xl, gap: space.sm, max_width: 520px) {
    for (i, book) in books.enumerated() key book.id {
      Row(gap: space.sm) {
        Checkbox(
          label: book.title,
          value: book.is_read,
          fill: true,
          on change(is_read) => books[i].is_read = is_read,
        )
        IconButton(icon: .trash, label: "Remove ${book.title}", on click { books.remove(at: i) })
      }
    }
  }
}
```

![Three rows with a box to check, a title and a bin. The first one is checked](book-list.png)

`for … in` makes the views in its braces once for each item. `enumerated()` gives the position with each item, which we need to change the right one.

`key book.id` says what makes an item this one and no other. If you remove the first book, the second moves up, and with the key Mosaic knows that it is still the same: its focus, its state and its motion go with it. Mosaic asks for a key when something could get lost without one. Take something that never changes, like a number that each book gets when it is added. The position is not good, because it changes when something is removed.

A single view can have a key as well. `key book.id { Review(book: book) }` begins anew for each book, so that what was typed about one isn't there for the next.

## One of several

`if` shows something or not. For more than two possibilities there is `match`, here with the filter of a list:

```mosaic
import std.ui.{Checkbox, EmptyState, Segments}

struct Book {
  id: int
  title: string
  is_read: bool = false
}

enum Show {
  case all
  case to_read
  case read

  computed title: string = match self {
    case all => "All"
    case to_read => "To read"
    case read => "Read"
  }
  func accepts(book: Book) -> bool = match self {
    case all => true
    case to_read => !book.is_read
    case read => book.is_read
  }
}

export component App {
  state books = [Book(id: 1, title: "Kindred"), Book(id: 2, title: "Dune"), Book(id: 3, title: "Emma")]
  state show: Show = .all
  computed shown = books.filter(book => show.accepts(book))

  func set_read(id: int, is_read: bool) {
    for (i, book) in books.enumerated() {
      if book.id == id { books[i].is_read = is_read }
    }
  }

  Column(pad: space.xl, gap: space.lg, max_width: 520px) {
    Segments(label: "Show", options: Show.cases, name: s => s.title, value: bind show)
    if shown.is_empty {
      EmptyState(
        title: match show {
          case all => "No books yet"
          case to_read => "Everything is read"
          case read => "Nothing finished yet"
        },
        icon: .book_open,
      )
    } else {
      Column(gap: space.sm) {
        for book in shown key book.id {
          Checkbox(label: book.title, value: book.is_read, on change(v) => set_read(book.id, v))
        }
      }
    }
  }
}
```

![Three parts of a switch, "All", "To read" and "Read", above a list of three books](book-filter.png)

- `Show.cases` is the list of all cases, so the switch always has a part for each.
- `shown` is `computed`. When a book is read while only unread ones are shown, it leaves the list by itself.
- We show a part of the list, so the position in `shown` isn't the one in `books`. `set_read` therefore looks for the `id`.
- **Think of the empty list.** An empty area looks like a mistake. `EmptyState` says what is going on, and can hold a button that changes it.

## Add something

Now the list can grow:

```mosaic
import std.ui.{Button, Checkbox, EmptyState, Heading, TextField}

struct Book {
  id: int
  title: string
  is_read: bool = false
}

export component App {
  state books: List<Book> = []
  state next_id = 1
  state draft = ""
  computed left = books.count_where(book => !book.is_read)

  func add() {
    let title = draft.trim()
    if title == "" { return }
    books.push(Book(id: next_id, title: title))
    next_id += 1
    draft = ""
  }

  Column(pad: space.xl, gap: space.lg, max_width: 520px) {
    Heading("Books", level: 1)
    Row(gap: space.sm) {
      TextField(
        label: "New book",
        hide_label: true,
        placeholder: "A title",
        value: bind draft,
        autofocus: true,
        fill: true,
        on submit => add(),
      )
      Button(use Primary, disabled: draft.trim() == "", on click => add()) { "Add" }
    }
    if books.is_empty {
      EmptyState(
        title: "No books yet",
        text: "Write the title of one that you want to read.",
        icon: .book_open,
      )
    } else {
      Column(gap: space.sm) {
        for (i, book) in books.enumerated() key book.id {
          Checkbox(label: book.title, value: book.is_read, on change(v) => books[i].is_read = v)
        }
      }
      Text(if left == 0 { "All read" } else { "$left to read" }, color: color.text_muted)
    }
  }
}
```

![A field for a title with a button beside it, and below an open book with the words "No books yet"](book-add.png)

- `on submit` happens when somebody presses Enter in the field. So the mouse isn't needed.
- `autofocus: true` puts the cursor into the field when the program starts.
- `hide_label: true` doesn't show the label, but it is still there for people who can't see the screen.
- `return` ends the function: a title of nothing but spaces isn't added.

## Something for each

How many books are on each shelf? A function that counts them for one shelf goes through all books, and with a hundred shelves that is done a hundred times. Go through them once, and keep the answers in a map:

```mosaic
import std.ui.{Button}

struct Book {
  id: int
  title: string
  shelf: string
}

const shelves = ["Classics", "Poetry", "Science fiction"]

/// How many books are on each shelf.
func count_by_shelf(books: List<Book>) -> Map<string, int> {
  var counts: Map<string, int> = [:]
  for book in books { counts[book.shelf] = (counts[book.shelf] ?? 0) + 1 }
  return counts
}

export component App {
  state books =
    [Book(1, "Emma", "Classics"), Book(2, "Dune", "Science fiction"), Book(3, "Kindred", "Science fiction")]
  computed counts = count_by_shelf(books)

  Column(pad: space.xl, gap: space.md, max_width: 480px) {
    for shelf in shelves {
      Row(gap: space.md) {
        Text(shelf, fill: true)
        Text("${counts[shelf] ?? 0}", color: color.text_muted)
      }
    }
    Button(on click => books.push(Book(books.count + 1, "Persuasion", "Classics"))) { "Add “Persuasion”" }
  }
}
```

![Three shelves with their numbers 1, 0 and 2, and a button below](book-counts.png)

`counts` is worked out again when the books have changed, and not before. Each row only looks up its number. This is also the answer if you miss a `computed` with a parameter: a `computed` that is a map has a result for each key, and forgets them all at the right moment. If one answer needs others, as in a table that calculates, look them up in the map that you are filling.

## Long lists

A list with ten thousand entries would be slow if all of them were made. In a `Scroll`, `Column(lazy: true)` only makes the ones near the visible part:

```mosaic
import std.ui.{Base}

export component App {
  Scroll(height: 400px) {
    Column(lazy: true) {
      for number in 1..10_000 key number { Text("Page $number", pad: space.sm) }
    }
  }
}
```

![A list that begins with Page 1 and goes on below the edge](long-list.png)

What has been scrolled far away is taken out, together with its state. Whatever has to stay, such as which entries are open, belongs outside of the list.

A `Table` with more than 200 rows does this by itself, and its head stays in sight. If there are always few, `lazy: false` makes a page for the web smaller by what that needs.

With the keyboard, a `Table` is one stop for Tab, even if each of its rows has buttons in it. The arrow keys go from row to row and from cell to cell, Enter or F2 goes to the button or field in a cell, and Escape comes back to the cell. You write nothing for that.

What needs the arrow keys itself gets them once the keyboard is in there: a `Slider` moves, and `Segments` and a `RadioGroup` choose, and go on to the next cell after the last one. A `Switch` only needs Space, so Down goes on to the switch below. In a `RowList` and a `TileList`, Enter presses the row. There F2 or Tab leads to what is in it, and Escape back to the row.

`1..10_000` are the numbers from 1 to 10,000. `0..<10` begins with 0 and ends with 9.

---

[Components](05-components.md) · [Contents](README.md) · Next: [Layout](07-layout.md)
