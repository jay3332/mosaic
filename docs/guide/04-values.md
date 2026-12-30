# 4 Values and functions

This chapter is about the language itself: numbers, texts, lists, and things of your own. If you have programmed before, look at the examples and read what is new to you.

## Names for values

`let` gives a value a name. `var` does the same, and lets you put in another value later. `func` makes a function, which takes values and gives one back.

```mosaic
import std.ui.{Base}

func days_needed(pages: int, per_day: int) -> int {
  var days = pages / per_day
  let rest = pages % per_day
  if rest > 0 { days += 1 }
  return days
}

func reading_time(pages: int) -> Duration = 90s * pages

export component App {
  Column(pad: space.xl, gap: space.sm) {
    "387 pages at 25 a day take ${days_needed(387, per_day: 25)} days."
    "That is ${(reading_time(387) / 1h).round()} hours."
  }
}
```

![Two sentences: 387 pages at 25 a day take 16 days, and that is 10 hours](reading-time.png)

A function says which kind of value it wants and which it gives: `(pages: int, per_day: int) -> int`. In a block, `return` gives the result. A function that is only one expression is written with `=`.

You may write the name of an argument, `per_day: 25`, and should when a number alone wouldn't say what it is. For a `true` or `false` beside other arguments, `mosaic check` asks for the name, because in `save("Emma", true)` nobody sees what is true. It also says so when two arguments look swapped. What stands behind `//` is a note for people, and Mosaic skips it.

## Kinds of values

| Kind | Written | For |
|---|---|---|
| `int` | `42`, `1_000_000` | Counting |
| `float` | `1.5` | Measuring |
| `string` | `"Hello"` | Text |
| `bool` | `true`, `false` | Yes or no |
| `px`, `Duration`, `Ratio`, `deg` | `16px`, `2s`, `50%`, `90deg` | Sizes, times, parts, angles |
| `Color` | `#1f2937` | Colors, when they don't come from the theme |

Two kinds never mix by accident. `count * 1.5` with an `int` is a mistake, because it isn't clear whether 3 should become 4 or 4.5: write `float(count) * 1.5`, and `.round()`, `.floor()` or `.ceil()` when it has to be a whole number again. Lengths, times and angles stay what they are, and go to the next step: `(50min).rounded(to: 15min)` is 45 minutes, and `width.floor()` a whole number of pixels. Dividing two `int`s gives an `int`: `7 / 2` is 3, and `7 % 2` is the rest, 1.

If a calculation can't have a right result, such as a number that is too large for an `int`, the program stops and says where. It never goes on with a wrong one. An `int` goes up to 2,147,483,647. That is enough for things that are counted, but as cents it is only 21 million euros: for large sums there is `int64`. `.round()` always gives an `int`, so for an `int64` write `int64.from((euros * 100.0).rounded(to: 0))`, which is `none` if even that is too small.

A text over several lines stands between `"""` and `"""`. The spaces that all its lines begin with don't count, so it can be indented like the code around it. Each line ends with a line break, also the last one, unless the closing `"""` stands right behind it:

```mosaic
const with_a_break = """
  one
  two
  """
const without = """
  one
  two"""

test "the last line break" {
  expect with_a_break == "one\ntwo\n"
  expect without == "one\ntwo"
}
```

## Lists

```mosaic
import std.ui.{Button}

export component App {
  state titles = ["Emma", "Dune", "Kindred", "Beloved"]
  computed long = titles.filter(title => title.count > 5)

  Column(pad: space.xl, gap: space.md, align: .start) {
    Text("${titles.count} books, ${long.count} with a long title")
    Text(titles.sorted().join(", "), color: color.text_muted)
    Text("The first one is ${titles.first ?? "missing"}.")
    Button(on click => titles.push("Middlemarch")) { "Add Middlemarch" }
    Button(disabled: titles.is_empty, on click { titles.remove(at: 0) }) { "Remove the first" }
  }
}
```

![Three lines about four books, and two buttons](book-names.png)

`title => title.count > 5` is a small function without a name: it takes a title, and says whether it has more than five letters. `filter` asks it about each title and keeps those with a yes. Lists can do much more: `map` changes each item, `find` looks for one, `any` and `all` ask about all of them, `sum` adds up. `mosaic docs List` shows everything. When a function has to do something for each item, there is `for title in titles { … }`.

`titles[0]` is the first item, because counting begins at 0. If there is none, the program stops. `titles.first` and `titles.get(0)` are careful: they give *maybe* a title. `titles[0..<2]` is a part of the list, here the first two. `titles.drop(1)` is everything after the first.

A **map** finds things by a key, `["Emma": 474, "Dune": 612]`, and a **set** has everything only once: `let seen: Set<string> = ["Emma", "Dune"]`. Two sets can be put together with `union`, and `mine.minus(yours)` is what only the first one has.

## Maybe

`string?` with a question mark means: a string, or nothing. Nothing is written `none`. Mosaic makes you say what happens in that case, so that a program never trips over it.

```mosaic
import std.ui.{Callout, TextField}

func find_pages(title: string) -> int? {
  let known = ["Emma": 474, "Dune": 612, "Kindred": 264]
  return known[title]
}

func describe(title: string) -> string {
  let pages = find_pages(title) else { return "I don't know “$title”." }
  return "“$title” has $pages pages."
}

export component App {
  state title = "Dune"

  Column(pad: space.xl, gap: space.md, max_width: 480px) {
    TextField(label: "Title", value: bind title)
    Text(describe(title))
    if let pages = find_pages(title), pages > 500 { Callout("Take your time.") }
  }
}
```

![A field with "Dune", the sentence "Dune has 612 pages", and a colored note](maybe-pages.png)

There are four ways to deal with it:

- `a ?? b` takes `b` if `a` is nothing: `titles.first ?? "missing"`.
- `if let pages = … { … }` does something only if there is a value, and calls it `pages`. Behind a comma, you can ask more about it.
- `let pages = … else { return … }` leaves the function if there is none. After that, `pages` is certain.
- `title?.count` asks further only if there is something, and gives nothing otherwise. In the same way, `book?.pages += 1` changes a `var` or a state only if there is something in it.

## Things of your own

A **struct** is several values that belong together. An **enum** is a choice between a few cases.

```mosaic
import std.ui.{Base}

enum Status {
  case waiting
  case reading(page: int)
  case finished
}

struct Book {
  title: string
  pages: int
  status: Status = .waiting

  func describe() -> string = match status {
    case waiting => "$title is waiting"
    case reading(page) if page > pages / 2 => "$title: more than half done"
    case reading(page) => "$title: page $page of $pages"
    case finished => "$title is finished"
  }
}

const books = [
  Book(title: "Kindred", pages: 264),
  Book(title: "Dune", pages: 612, status: .reading(page: 80)),
  Book(title: "Emma", pages: 474, status: .finished),
]

export component App {
  Column(pad: space.xl, gap: space.sm) {
    for book in books { Text(book.describe()) }
  }
}
```

![Three lines: Kindred is waiting, Dune: page 80 of 612, Emma is finished](book-status.png)

- You make a value with the name of the struct: `Book(title: "Kindred", pages: 264)`. What has a value in the declaration, like `status`, may be left out.
- Case `reading` has something with it, the page. The others have nothing. So a book that is waiting can't have a page by mistake. An enum is often better than several `bool`s, of which only some combinations make sense.
- `match` looks which case it is and gives the value behind it. The first line that fits counts, so the one with `if` stands before the one without. There must be an answer for each case. If you add a case to `Status` next month, `mosaic check` shows every place that has to know about it. A short `match` fits on one line, with commas: `match n { case 0 => "none", case _ => "$n books" }`.
- Where it is clear which enum is meant, a dot and the case are enough: `.finished`. `book.status is .finished` asks for one case alone.
- If no case has anything with it, as in `enum Genre { case novel, case essay }`, then `genre.name` is its name as a text, `"novel"`, and `genre.name.capitalized()` is `"Novel"`. In [chapter 6](06-lists.md#one-of-several), an enum gives its cases words of their own.

In a `var` or a `state`, you can change a part of a value: `book.status = .finished`. To get a second book that differs in one thing, write `book.with(status: .finished)`. The old one stays as it is.

A struct can also say what a sign does with it: with `func +(other: Money) -> Money = Money(cents + other.cents)` in `struct Money { cents: int }`, you write `price + shipping`, and `sum += price` works too. Do this only where everybody would write the sign on paper. Moments have it already: `clock.now() - began` is the time that has passed.

## Numbers and dates for people

`"$n"` writes a number the same way everywhere: `38200.5`. People like it better as `38,200.5`, and in Germany as `38.200,5`. `.text()` writes a value as people read it, and it has some relatives:

```mosaic
import std.time.{Date}
import std.ui.{Base}

const due = Date(2026, 12, 24)

export component App {
  state copies = 38200
  state price = 89.5
  state writers = ["Austen", "Butler", "Morrison"]

  Column(pad: space.xl, gap: space.sm) {
    Text("${copies.text()} copies for ${price.money("EUR")} each")
    Text("By ${writers.listed()}")
    Text("Back by ${due.text(.long)}, ${due.ago(Date(2026, 12, 21))}")
  }
}
```

![Three lines: 38,200 copies for €89.50 each, By Austen, Butler, and Morrison, and Back by December 24, 2026, in 3 days](for-people.png)

| Written | Gives |
|---|---|
| `copies.text()`, `price.text(digits: 2)` | `38,200`, `89.50` |
| `copies.compact()` | `38K`, where there is little room |
| `price.money("EUR")` | `€89.50` |
| `share.text()`, for a `Ratio` | `45%` |
| `length.unit(.kilometer)` | `12.5 km` |
| `day.text()`, `day.text(.long)`, `day.text(.full)` | `Dec 24, 2026`, `December 24, 2026`, `Thursday, December 24, 2026` |
| `time.text()` | `6:05 PM` |
| `(90min).text()` | `1 hr, 30 min` |
| `day.ago(today)` | `yesterday`, `in 3 days` |
| `names.listed()` | `Austen, Butler, and Morrison` |

The other way round, `Locale.current().number("38.200,5")` reads what somebody typed as people write it in their language, and gives a `float?`. An `AmountField` does it by itself.

Don't put these together from pieces, as in `"€${price}"`: the sign stands behind the number in half of Europe. `"$n"` and `day.iso` are right for files, addresses and other programs, which want the same text everywhere.

### One book, two books

For a text with a number, write what fits most numbers, `"$count books"`. The other forms stand in a file of the language that the program is written in, next to `mosaic.toml`:

```mosaic src/main.mos
import std.ui.{Button, Page}

export component Main {
  state count = 1

  Page(title: "Books") {
    Text("$count books")
    Button(on click => count += 1) { "One more" }
  }
}

test "one book has no s" {
  let view = render Main()
  expect !view.text.contains("1 books")
  view.find(.button, "One more").click()
  expect view.text.contains("2 books")
}
```

```toml languages/en.toml
"$count books" = { one = "$count book", other = "$count books" }
```

```toml mosaic.toml
name = "books"
version = "1.0.0"
```

`0 = "No books"` in it is for this one number. An `if count == 1` in the program would do for English, but not for Polish or Arabic, which have more forms. In their files, each language has the ones it needs, and `mosaic languages --add pl` makes such a file.

## Everything is a value

When you put a list or a struct somewhere else, it is a copy. If you then change one, the other stays the same:

```mosaic
import std.ui.{Button}

export component App {
  state favorites = ["Emma", "Dune"]
  state saved: List<string> = []

  Column(pad: space.xl, gap: space.md, align: .start) {
    Text("Now: ${favorites.join(", ")}")
    Text("Saved: ${saved.join(", ")}")
    Row(gap: space.sm) {
      Button(on click => saved = favorites) { "Save" }
      Button(on click => favorites.push("Beloved")) { "Add one" }
    }
  }
}
```

![Two lines, "Now: Emma, Dune" and "Saved:", and two buttons](copies.png)

What was saved doesn't grow with the favorites. That sounds natural, but in many languages it is otherwise, and a frequent reason for mistakes. Copying costs nothing until one of the two changes.

`state saved: List<string> = []` says what kind of list it is, because an empty one doesn't show it.

A function gets a copy as well, so it can't change what you gave it. One that is meant to do that says `mutating`, and whoever calls it writes `&`:

```mosaic
import std.ui.{Button}

func add_once(title: string, mutating to: List<string>) {
  if !to.contains(title) { to.push(title) }
}

export component App {
  state favorites = ["Emma", "Dune"]

  Column(pad: space.xl, gap: space.md, align: .start) {
    Text(favorites.join(", "))
    Button(on click { add_once("Beloved", to: &favorites) }) { "Add Beloved" }
  }
}
```

So wherever there is a `&`, something may be different after the call, and nowhere else. A function in a struct that changes its own fields is a `mutating func`. It is called like any other: `book.finish()`.

---

[State](03-state.md) · [Contents](README.md) · Next: [Components](05-components.md)
