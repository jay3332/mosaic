# 17 Files and packages

A program of a hundred lines fits in one file. A larger one gets several, and sometimes you want to use what others have made.

## Several files

This program has two files. `src/books.mos` knows what a book is and how it looks in a list:

```mosaic src/books.mos
//! Books, and how they look in a list.

import std.ui.{Base}

/// A book on the shelf.
export struct Book {
  title: string
  author: string
  pages: int
}

/// A line for a book.
export component BookLine {
  property book: Book

  Row(pad: space.md, gap: space.md, border_bottom: color.line) {
    Column(fill: true) {
      Text(book.title, font: font.label, overflow: .ellipsis)
      Text(book.author, font: font.small, color: color.text_muted, overflow: .ellipsis)
    }
    Text(size(book), color: color.text_muted)
  }
}

func size(book: Book) -> string = if book.pages > 500 { "long" } else { "short" }
```

`src/main.mos` uses it:

```mosaic src/main.mos
import books.{Book, BookLine}
import std.ui.{Page}

const shelf = [
  Book(title: "Emma", author: "Jane Austen", pages: 474),
  Book(title: "Dune", author: "Frank Herbert", pages: 612),
]

app Shelf {
  title = "Shelf"
  window Main(title: "Shelf", width: 480px, height: 400px) { ShelfList() }
}

component ShelfList {
  Page(title: "Shelf") {
    Column {
      for book in shelf { BookLine(book: book) }
    }
  }
}
```

And `mosaic.toml` beside the folder `src` gives the whole its name:

```toml mosaic.toml
name = "shelf"
version = "1.0.0"
```

![A page "Shelf" with two books, each with its author and the word "short" or "long"](shelf-files.png)

- A file only shows others what it `export`s. `size` stays in its file, so you can change it without looking anywhere else.
- `import books.{Book, BookLine}` takes two things out of `src/books.mos`. For a file in a folder, `import lists.books.{Book}` reads `src/lists/books.mos`.
- `import books` takes the file as a whole, and then you write `books.Book`. With `import books.{Book as Volume}` something gets another name.
- What you use from the library is imported in the same way: `import std.time.{Date}`. Its modules all begin with `std`, and `mosaic docs std` lists them. You don't have to look them up: write the names, and `mosaic fix` writes the lines.
- `///` before something describes it for people who use it: `mosaic docs BookLine` shows that. `//!` at the top describes the file, and `//` is a note to yourself.

`mosaic outline` prints what is in all files of a package in a few lines. That is a good start in a program that you don't know.

**How to split?** By what it is about, not by kind. A file with everything about books is easier to live with than one for all structs and one for all components.

## Files that aren't code

A program can have texts and pictures of its own. They lie anywhere beside `src`, and a path starts at the folder with `mosaic.toml`:

- `asset("covers/dune.jpg")` is a picture, as you know from [chapter 2](02-views.md).
- `asset.text("notes/dune.md")` is the text of a file.
- `asset.names("notes")` is a sorted list of the files in a folder and in those below it, such as `["dune.md", "old/emma.md"]`.
- `asset.bytes("order.pdf")` are the bytes of any file.
- `asset.value("books.json")` is the value in a file with data.

They are read when the program is built. So they are part of it, and nobody has to wait for them or load them from anywhere. A path that is wrong is a mistake that `mosaic check` finds.

`asset.value` is for lists that don't belong between the code, and that somebody else may write. The books of the shelf can stand in `books.json`:

```json books.json
[
  { "title": "Emma", "author": "Jane Austen", "pages": 474 },
  { "title": "Dune", "author": "Frank Herbert", "pages": 612 }
]
```

And `src/stock.mos` reads them, so that `import stock.{shelf}` is all that `src/main.mos` needs:

```mosaic src/stock.mos
import books.{Book}

export const shelf: List<Book> = asset.value("books.json")

test "each book has pages" { expect shelf.all(book => book.pages > 0) }
```

The type says what has to be in the file. If a book has no `pages`, or `"pages": "many"`, `mosaic check` shows the line in `books.json`, just as if it were code. Fields with a default can be left out. A file that ends with `.toml` works as well, and is nicer for settings. If a field is an `image`, the file has the path of the picture, seen from the file: `"cover": "covers/emma.jpg"`.

**Paths that are computed.** Because files are read when the program is built, Mosaic has to know every path before the program runs. A path can be made of constants, and of what a `for` gives that goes through a constant. So the shelf can have a folder with a note for each book, such as `notes/dune.md`:

```md notes/dune.md
A desert, two moons, and a boy who learns to ride a worm.
```

And `src/notes.mos` shows all of them, also those that you write tomorrow:

```mosaic src/notes.mos
import std.ui.{Base}

const names = asset.names("notes")

export component Notes {
  Column(gap: space.sm) {
    for name in names key name { Text(asset.text("notes/$name")) }
  }
}

test "every note is there" { expect (render Notes()).text.contains("two moons") }
```

Every file of the list is read, also one that an `if` in the `for` leaves out. If a folder has other files too, `filter` the list: `asset.names("notes").filter(name => name.ends_with(".md"))`.

A path can't be made of a `state` or a property, because these only have a value when the program runs. Give a component the text instead of its name, or the picture: `property cover: image`. To choose one while the program runs, make a constant with all of them: `const all = names.map(name => asset.text("notes/$name"))`.

Files that several packages share lie outside of yours. Give their folder a name in `mosaic.toml`, and paths can begin with that:

```toml
[assets]
guide = "../docs/guide"
```

Then `asset.text("guide/start.md")` is the text of `../docs/guide/start.md`. Only the program itself can do that, and not a package that it uses.

## A folder of texts

A blog, a handbook or a list of answers is a folder with one file in Markdown for each page. `markdown.files` reads all of them. Say that people write about the books of the shelf, in the folder `reviews`:

```md reviews/dune.md
---
day: 2026-12-20
stars: 5
---
# A desert worth the walk

I read it in **three** days. It is as long as [Emma](emma.md), and faster.
```

```md reviews/emma.md
---
title: Everybody is wrong about everybody
day: 2026-12-12
---
Nobody in it means any harm, and that is what makes it so funny.
```

What stands between the two lines `---` is the **head** of a file. Your program says what can be in it, with a struct. `src/reviews.mos` shows a list of all reviews, and a page for each:

```mosaic src/reviews.mos
import std.markdown
import std.markdown.{Document, Markdown}
import std.time.{Date}
import std.ui.{Link, Page}

/// What stands at the top of a review.
struct Head {
  day: Date
  stars: int = 3
}

const reviews: List<Document<Head>> = markdown.files("reviews", at: name => "/reviews/$name")

export component Reviews {
  Page(title: "Reviews") {
    Column(gap: space.md) {
      for review in reviews.sorted(by: review => review.head.day).reversed() key review.name {
        Link(review.title, href: review.address)
        Text("${review.head.stars} stars, ${review.head.day.text()}", color: color.text_muted)
      }
    }
  }
}

export component ReviewPage {
  property name: string

  if let review = reviews.find(review => review.name == name) {
    Page(title: review.title) { Markdown(review.text) }
  } else {
    Text("Nobody has written this yet.")
  }
}

test "the newest review comes first, and leads to the other one" {
  let list = render Reviews()
  expect list.find_all(.link).map(link => link.text)
    == ["A desert worth the walk", "Everybody is wrong about everybody"]
  let page = render ReviewPage("dune")
  expect page.text.contains("I read it in three days.")
  expect reviews.any(review => review.text.contains("[Emma](/reviews/emma)"))
}
```

Two lines in the `app` make a small blog out of it: `route "/" => Reviews()` and `route "/reviews/:name" => ReviewPage(name: route.name)`, as in [chapter 12](12-screens.md).

- `review.head` is a `Head`. If a file has no `day`, or `stars: many`, `mosaic check` shows the line in it.
- `review.title` is the `title` in the head, or the heading at the top of the text, or else the name of the file. `review.text` is the rest.
- `at` says where the page of each file is. A link from one file to another, such as `[Emma](emma.md)`, works on GitHub and in your editor, and it leads to that page in your program. If there is no such file, `mosaic check` shows the line.
- Pictures lie beside the texts: `![The cover](dune.jpg)`.
- What gives code its colors only comes along if a text can have code with a language, as after ` ```js `. Of texts that stand in the program or in such a folder this is known, and of what somebody types it isn't.

A head has a value in each line. Lists are `[food, slow]`, or have a line with `- food` for each item. A text needs quotes only if it has signs such as `: ` or `#` in it, and `mosaic check` says when.

## Use what others have made

A folder with a `mosaic.toml` is a **package**. A package can use others, from the network or from a folder beside it. They stand in `mosaic.toml`:

```toml
name = "shelf"
version = "1.0.0"
edition = "2027"

[dependencies]
covers = { git = "https://github.com/ana/covers", version = "2.1" }
shared = { path = "../shared" }
```

`edition` is the year of the rules of Mosaic that the package is written with. `mosaic new` writes it, so that a later Mosaic knows which ones you mean. So far there is only this one, and it is also what a package without the line has, today and later.

Then `import covers.{Cover}` works like a file of your own. Packages don't have to be registered anywhere: any repository in Git is good, and its versions are tags such as `v2.1.0`.

`version = "2.1"` means: 2.1, or a later one that still fits, so 2.4 but not 3.0. If two packages ask for the same one, the newer of the two versions is taken, and never one that nobody has asked for. So your program doesn't change overnight because somebody published something.

You don't have to write this by hand:

```sh
mosaic search book covers
mosaic add github.com/ana/covers
mosaic update
mosaic remove covers
```

`mosaic search` looks in a list of packages, which is also on [a page of its own](https://jay3332.github.io/mosaic/packages). What it finds can be added by its name alone, as in `mosaic add covers`. The address is what gets into `mosaic.toml`, so your program doesn't need the list. Somebody has looked at a package before it got into the list, but nobody has read all of its code: look at the repository before you use it.

A package can call C or another language, which [the next chapter](18-other-languages.md) is about. Mosaic can't check such code: it can do more than `needs` says. So `mosaic check` and `mosaic build` warn when a dependency has some, or needs a package that has. If you have looked at it and trust it, say so with `foreign = true`:

```toml
covers = { git = "https://github.com/ana/covers", version = "2.1", foreign = true }
```

`mosaic add` doesn't write this for you, and `mosaic fix` only with `--likely`. A later version will not build without it.

`mosaic update` takes the newest versions that still fit. It also says when there is one that doesn't, and `--newest` takes that one.

Which versions these are, down to the last byte, is written in `mosaic.lock`. Put this file into Git too. Then everybody builds exactly the same.

## Give something away

To let others use your package, put it into a repository, and give the commit a tag:

```sh
git tag v1.0.0
git push --tags
```

What you `export` is what you promise. If you take something away later, or change it so that programs have to change, the first number goes up: 2.0.0. If something is added, the second one does: 1.1.0. If something is only repaired, the third: 1.0.1.

So that `mosaic search` finds your package, propose a file for the [list](https://github.com/jay3332/mosaic-packages), `packages/covers.toml`:

```toml
about = "Covers for books, drawn from their title"
git = "https://github.com/ana/covers"
words = ["library", "reading"]
```

If you like, `packages/covers.license` beside it says under which license it is, with a short name such as `MIT`.

Two things are looked at there that nobody asks for elsewhere. The `version` in `mosaic.toml` has to be the one of the tag, so change it before you write `git tag`. And a name must not look like one that is taken: `c0vers` and `cov_ers` count as `covers`.

If a version turns out to do harm, take it back there, with the reason. `mosaic add` and `mosaic update` don't choose it any more once the list is served as files, and who has it already can still build:

```toml
[withdrawn]
"1.0.1" = "loses the last book when the program ends"
```

Before you give a new version away, `mosaic diff v1.0.0` shows what behaves differently since that version, with properties and events that are gone at the top.

---

[Drawing](16-drawing.md) · [Contents](README.md) · Next: [Other languages](18-other-languages.md)
