# 20 A finished app

Here everything comes together: a reading list that you could really use. It has two screens, keeps its books, can undo, has colors of its own, a promise and tests. It is one package with four files, and about 200 lines.

Read it from top to bottom. Nothing in it is new, and behind each file you find in which chapter it was explained.

## The data

What a book is, and what can be done with books. No file but this one knows how they are stored.

```mosaic src/library.mos
//! The books of the reader, and what can be done with them.

import std.num.{clamp}

/// A book on the list.
export struct Book {
  id: string
  title: string
  author: string
  pages: int
  /// The page that the reader is on.
  page: int = 0
}

/// How far a book is read.
export func progress(book: Book) -> Ratio = Ratio.of(book.page, book.pages)

/// Whether nothing is left to read.
export func is_finished(book: Book) -> bool = book.page >= book.pages

/// All books, kept on this computer.
export service library {
  consume storage, random
  state books: List<Book> = storage.load("books") ?? []

  /// Puts a book at the top of the list.
  func add(title: string, author: string, pages: int) {
    books.insert(Book(id: random.id(), title: title, author: author, pages: pages), at: 0)
  }

  /// Notes on which page the reader is.
  func read_to(id: string, page: int) {
    for (i, book) in books.enumerated() {
      if book.id == id { books[i].page = clamp(page, 0, book.pages) }
    }
  }

  /// Takes a book off the list, and gives back at which place it was.
  func remove(id: string) -> int? {
    let place = books.find_index(book => book.id == id) else { return none }
    books.remove(at: place)
    return place
  }

  /// Puts a book back that was removed. What has changed in the list since stays.
  func put_back(book: Book, at: int) { books.insert(book, at: min(at, books.count)) }

  watch books { storage.save("books", books) }
}
```

*Values and functions: [chapter 4](04-values.md). Services, storage and `watch`: [chapter 10](10-shared-state.md). Exports: [chapter 17](17-packages.md).*

## The list

```mosaic src/shelf.mos
//! The first screen: all books, and a form for a new one.

import library.{Book, is_finished, library, progress}
import std.ui.{Badge, Button, Dialog, EmptyState, Link, NumberField, Page, Progress, TextField}

/// All books of the reader.
export component Shelf {
  consume library
  state shows_form = false

  Page(title: "Reading list", actions: Button(use Primary, on click => shows_form = true) { "New book" }) {
    if library.books.is_empty {
      EmptyState(title: "Nothing to read yet", icon: .book_open) { "Add the book that lies beside your bed." }
    }
    Column(gap: space.sm) {
      for book in library.books key book.id { BookRow(book: book) }
    }
    if shows_form { NewBook(on close => shows_form = false) }
  }
}

/// A line for a book, which leads to its page.
component BookRow {
  property book: Book

  Row(pad: space.md, gap: space.md, background: color.surface_raised, radius: radius.md) {
    Column(fill: true) {
      Link(book.title, href: "/books/${book.id}", overflow: .ellipsis)
      Text(book.author, font: font.small, color: color.text_muted, overflow: .ellipsis)
    }
    if is_finished(book) {
      Badge("Finished", tone: .success)
    } else {
      Progress(value: progress(book), label: "Read of ${book.title}", width: 80px)
    }
  }

  spec {
    given self.width in 320px..7680px
    assert forall v in self.children { v.left >= self.left && v.right <= self.right }
  }
}

/// Asks for a book.
component NewBook {
  consume library
  event close()
  state title = ""
  state author = ""
  state pages = 300
  computed is_ready = title.trim() != "" && author.trim() != ""

  func save() {
    if !is_ready { return }
    library.add(title.trim(), author.trim(), pages)
    close()
  }

  Dialog(
    title: "New book",
    on close,
    actions: Button(use Primary, disabled: !is_ready, on click => save()) { "Add" },
  ) {
    Column(gap: space.md) {
      TextField(label: "Title", value: bind title, on submit => save())
      TextField(label: "Author", value: bind author, on submit => save())
      NumberField(label: "Pages", value: bind pages, low: 1, high: 9999)
    }
  }
}

test "a new book is on the list" {
  let view = render Shelf()
  expect view.text.contains("Nothing to read yet")
  view.find(.button, "New book").click()
  view.find(.text_field, "Title").type("Emma")
  view.find(.text_field, "Author").type("Jane Austen")
  view.find(.button, "Add").click()
  expect view.text.contains("Emma")
  expect !view.text.contains("Nothing to read yet")
}
```

*Rows, columns and `fill`: [chapter 7](07-layout.md). Lists and `key`: [chapter 6](06-lists.md). Fields: [chapter 9](09-input.md). Dialogs: [chapter 12](12-screens.md). The promise: [chapter 15](15-specs.md). The test: [chapter 14](14-tests.md).*

## A book

```mosaic src/book_page.mos
//! The second screen: one book, and how far it is read.

import library.{Book, is_finished, library, progress}
import std.ui.{Button, Link, Page, Progress, Slider, toasts}

/// The page of a book, or a word that it isn't there.
export component BookPage {
  property id: string
  consume library
  computed found = library.books.find(book => book.id == id)

  if let book = found {
    BookDetails(book: book)
  } else {
    Page(title: "Nothing here") { Link("All books", href: "/") }
  }
}

component BookDetails {
  property book: Book
  consume library, toasts, router

  func remove() {
    let place = library.remove(book.id) else { return }
    toasts.show("Removed “${book.title}”", action: "Undo", run: () => library.put_back(book, at: place))
    router.push("/")
  }

  Page(title: book.title, subtitle: book.author) {
    Column(gap: space.lg, max_width: 480px) {
      Link("All books", href: "/")
      Progress(value: progress(book), label: "Read")
      if is_finished(book) {
        Text("You have finished it.")
      } else {
        Text("Page ${book.page} of ${book.pages}", font: font.body.numeric)
      }
      Slider(
        label: "Page",
        value: float(book.page),
        high: float(book.pages),
        step: 1.0,
        on change(v) => library.read_to(book.id, v.round()),
      )
      Row(gap: space.sm) {
        Button(
          use Primary,
          disabled: is_finished(book),
          on click => library.read_to(book.id, book.page + 20),
        ) { "Read 20 pages" }
        Button(use Danger, on click => remove()) { "Remove" }
      }
    }
  }
}
```

*Components inside of components: [chapter 5](05-components.md). `if let`: [chapter 4](04-values.md). Notes at the edge, with "Undo": [chapter 12](12-screens.md).*

## The program

```mosaic src/main.mos
//! A reading list.

import book_page.{BookPage}
import shelf.{Shelf}
import std.ui.{Base, Toasts}

theme Paper: Base {
  look {
    hue = 75.0
    accent_hue = 40.0
    tint = 1.6
    title_font = "system_serif"
  }
}

app ReadingList {
  id = "com.example.reading-list"
  title = "Reading list"
  theme = Paper
  route "/" => Shelf()
  route "/books/:id" => BookPage(id: route.id)
  route "/*rest" => Shelf()
  window Main(title: "Reading list", width: 720px, height: 640px, min_width: 320px) {
    Box(width: .fill, height: .fill) {
      Router()
      Toasts()
    }
  }
}
```

```toml mosaic.toml
name = "reading_list"
version = "1.0.0"
```

![A page "Reading list" in warm colors with three books. Two have a bar that shows how far they are read, and one has the word "Finished"](reading-list.png)

*Themes: [chapter 8](08-look.md). Routes: [chapter 12](12-screens.md). `id`: [chapter 19](19-shipping.md).*

## Now you

Some things that this program still lacks, from easy to hard:

1. Books that are finished go to the end of the list.
2. A field above the list that searches titles and authors.
3. A number at the top that says how many pages are left in all books.
4. `NewBook` asks a service in the network for the author when somebody types a title. Think of what is on the screen while it waits, and when it fails.
5. A chart with the pages of the last thirty days. For this, `read_to` has to note when something was read, and so it needs `consume clock`.
6. A test for the fifth that doesn't take thirty days.

## Where to go from here

- `mosaic docs` knows every component and every function. `mosaic docs Dialog` shows one with an example, and `mosaic docs pick a date` finds what fits these words.
- [`examples/`](../../examples) has larger programs: a chat, a pomodoro clock, a file manager, a mail program.
- [The language](../design/language.md) has every rule, in the order in which you would look for it.

---

[Ship it](19-shipping.md) · [Contents](README.md) · Next: [The command line](21-command-line.md)
