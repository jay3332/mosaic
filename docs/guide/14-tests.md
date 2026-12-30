# 14 Tests

A test uses your program like a person does, and says what should happen. It does so in a few milliseconds and as often as you like. So you find out right away when a change has broken something at the other end.

## The first test

Tests stand in the same file as what they test:

```mosaic
import std.ui.{Button}

const pages = 100

export component App {
  state page = 1

  Column(pad: space.xl, gap: space.lg, align: .start) {
    Text("Page $page of $pages", font: font.heading)
    Row(gap: space.sm) {
      Button(disabled: page == 1, on click => page = 1) { "Start again" }
      Button(use Primary, disabled: page == pages, on click => page = min(page + 40, pages)) { "Read" }
    }
  }
}

test "stops at the last page" {
  let view = render App()
  expect view.text.contains("Page 1 of 100")
  view.find(.button, "Read").click()
  expect view.text.contains("Page 41 of 100")
  view.find(.button, "Read").click()
  view.find(.button, "Read").click()
  expect view.text.contains("Page 100 of 100")
  expect view.find(.button, "Read").disabled
}
```

```sh
mosaic test
```

`mosaic test "next page"` runs only the tests that have these words in their name, and `mosaic test --watch` runs them again after each change.

- `render App()` makes the component, on a screen that nobody sees.
- `view.find(.button, "Read")` looks for a button with this name, the way a person would. If there is none, or more than one, the test fails and lists what there is.
- `expect` says what must be true. If it isn't, you see both sides of the comparison.

While a `Dialog` is open, `view.text` and `find` know only what is in it, as somebody who uses the program does. So close it before you expect that something is *not* on the page: `!view.text.contains("Emma")` would be true because of the dialog.

A row of a `RowList` or a `Table` is called by all the words in it. `view.find_all(.table_row)[0]` is the first one, and `find_all(.table_row).find(row => row.text.contains("Emma"))` the one with this word.

Since a test looks for things by their role and name, it goes on working when you change the layout or the colors. And if it can't find a button, somebody with a screen reader can't either. `mosaic tree` shows the role and the name of everything on the screen.

| On the screen | On a view that was found |
|---|---|
| `find(role, name)`, `find_all(role)`, `has(role, name)` | `click()`, `click(at: Point(8px, 4px))`, `context_menu()`, `double_click()`, `type("…")`, `hover()`, `drag(by)`, `scroll(by)`, `pinch(2)` |
| `text`, all words that a screen reader finds | `text`, `value`, `label` |
| `press(.enter)`, `hold(.right)`, `release(.right)`, `type("…")`, `shortcut("s")`, `press_text("t", Modifiers(alt: true))`, `select(0, 3)`, `compose("に")`, `finish("日本")` | `checked`, `selected`, `disabled`, `focused` |
| `paste([.picture(data)])`, as with Ctrl+V while this is on the clipboard | |
| `spoken`, what is read aloud, and `title`, what `page(title: …)` says | `bounds`, where it is without motion |
| `announced`, what was read aloud with `window.announce`, or while keys moved something | |
| `events`, what it told its parent | `shown`, how it is painted at this moment |
| `settle()`, until nothing moves | `find(role, name)`, `find_all(role)`: what is in it, such as a button of a dialog |

So `text` has no words that are only for the eye, such as the number beside a `Slider`. Ask the control for them: `view.find(.slider, "Years").value`.

`mosaic docs TestView` and `mosaic docs Found` have the rest.

## What a component says

A component is a promise: give me these properties, and I tell you these events. Test exactly that:

```mosaic
import std.ui.{IconButton}

export component PageStepper {
  property page: int
  property pages: int
  event page_change(page: int)

  Row(gap: space.sm) {
    IconButton(icon: .minus, label: "One page back", disabled: page <= 1, on click => page_change(page - 1))
    Text("$page of $pages", font: font.body.numeric)
    IconButton(
      icon: .plus,
      label: "One page further",
      disabled: page >= pages,
      on click => page_change(page + 1),
    )
  }
}

test "tells the new page" {
  let view = render PageStepper(page: 4, pages: 5)
  view.find(.button, "One page further").click()
  view.find(.button, "One page back").click()
  expect view.events == [.page_change(5), .page_change(3)]
}

test "can't go past the end" {
  let view = render PageStepper(page: 5, pages: 5)
  expect view.find(.button, "One page further").disabled
}
```

Why 5 and then 3, and not 4? The component only asks for a change. Nobody in the test changes `page`, so it stays 4.

## Time stands still

In a test no time passes, unless you say so. So a test for something that takes an hour is as fast as any other, and has the same result every time:

```mosaic
import std.test.{TestClock}
import std.ui.{SearchField}

const titles = ["Emma", "Dune", "Kindred", "Beloved"]

async func search(words: string) -> List<string> needs { clock } {
  if words == "" { return titles }
  await clock.sleep(300ms)
  return titles.filter(title => title.lower().contains(words.lower()))
}

export component Search {
  consume clock
  state query = ""
  async computed found = search(query)

  Column(pad: space.xl, gap: space.md) {
    SearchField(value: bind query)
    for title in found.value ?? [] { Text(title) }
  }
}

test "searches when nobody types any more" {
  let clock = TestClock()
  let view = render Search() with { clock }
  view.find(.search_field, "Search").type("du")
  clock.advance(299ms)
  expect view.text.contains("Emma")
  clock.advance(1ms)
  expect !view.text.contains("Emma")
  expect view.text.contains("Dune")
}
```

`TestClock` is a clock that you move by hand. `with { clock }` gives it to the component in place of the real one. That works because time is a [service](10-shared-state.md), like everything that comes from outside.

Functions that the test calls itself get their services from the test, with `with` behind its name. In the test, `clock` is then your clock:

```mosaic
import std.test.{TestClock}
import std.time.{Instant}

func greeting() -> string needs { clock } =
  if clock.now() - Instant(0) < 12h { "Good morning" } else { "Hello" }

test "knows when it is noon" with { clock: TestClock() } {
  expect greeting() == "Good morning"
  clock.advance(12h)
  expect greeting() == "Hello"
}
```

`TestRandom(seed: 7)` does the same for `random`: it gives numbers that look like chance and are the same ones every time.

`clock.advance(1h)` lets an hour pass as it does while somebody watches: whatever happens every minute happens sixty times. `clock.skip(1h)` is what a program notices of a computer that has slept: an hour has passed at once, and whatever slept goes on a single time. Try your timer with both.

Things that move are at their end at once in a test, so it never has to wait for an animation. To look at one on its way, ask for `motion: true`:

```mosaic
import std.style.{linear}
import std.test.{TestClock}
import std.ui.{Button}

export component Notice {
  state is_open = true

  if is_open {
    Column(id: "notice", exit: Transition(opacity: 0%, motion: linear(200ms))) {
      Text("Saved")
      Button(on click => is_open = false) { "Close" }
    }
  }
}

test "fades away" {
  let clock = TestClock()
  let view = render Notice() with { clock, motion: true }
  let notice = view.by_id("notice")
  view.find(.button, "Close").click()
  clock.advance(100ms)
  expect notice.shown.opacity > 40% && notice.shown.opacity < 60%
  view.settle()
  expect view.text == ""
}
```

`shown` is how a view is painted at this moment: its `box`, `opacity`, `scale` and `rotate`. `settle` lets time pass until nothing moves any more. And `drag(by: Point(80px, 0px), over: 160ms)` is a hand that takes its time, so what it lets go of has a speed.

## Without a network

In the same way you put something else in the place of a server. A service that stands in for another is declared with `for`:

```mosaic
import std.http.{HttpError, Request, Response}
import std.json
import std.ui.{ErrorNote, Skeleton}

struct Book { title: string }

async func load_book(isbn: string) -> Result<Book, HttpError> needs { http } {
  let answer = await http.get("https://example.com/books/$isbn")?
  return json.decode<Book>(answer.text).map_error(e => .failed(e.message))
}

export component BookTitle {
  property isbn: string
  consume http
  async computed book = load_book(isbn)

  match book {
    case loading => Skeleton()
    case failed(e) => ErrorNote(message: e.message, on retry => book.reload())
    case ready(found) => Text(found.title)
  }
}

service FakeHttp for http {
  property answer: Result<string, HttpError>
  async func send(request: Request) -> Result<Response, HttpError> =
    answer.map(body => Response(status: 200, body: .text(body)))
}

test "shows the title" {
  let http = FakeHttp(answer: .ok("{\"title\": \"Emma\"}"))
  let view = render BookTitle(isbn: "1") with { http }
  expect view.text == "Emma"
}

test "says when there is no connection" {
  let view = render BookTitle(isbn: "1") with { http: FakeHttp(answer: .error(.offline)) }
  expect view.text.contains("No internet connection")
  expect view.has(.button, "Try again")
}
```

`FakeHttp` has the same functions as `http`, and answers with whatever the test has given it. `get` uses `send`, so one function is enough. What the program has sent is `request.text`.

For an answer that comes piece by piece, `TestHttp` of `std.test` is the server: `server.arrive("…")`, `server.finish()` and `server.drop()` say what happens next. [Chapter 11](11-async.md#take-an-answer-while-it-comes) has an example.

Test what is hard to see when you try the program yourself: no connection, an empty list, a very long title, a second click while the first is still at work.

## What was kept the last time

Storage, files and the clipboard need no other service. A test has its own, which are empty at the beginning and gone at the end, so it never touches those of your computer. If the program should find something there, put it in before `render`:

```mosaic
import std.ui.{Button}

struct Book { title: string }

export component Shelf {
  consume storage
  state books: List<Book> = storage.load("books") ?? []

  Column(pad: space.xl, gap: space.md) {
    for book in books { Text(book.title) }
    Button(disabled: books.is_empty, on click => books = []) { "Remove all" }
  }

  watch books { storage.save("books", books) }
}

test "still has the books of yesterday" {
  storage.save("books", [Book(title: "Emma")])
  let view = render Shelf()
  expect view.text.contains("Emma")
  view.find(.button, "Remove all").click()
  expect storage.get("books") == "[]"
}
```

A test may use services directly, without `consume`.

Several stand-ins come with Mosaic, because real ones don't refuse when you want them to: `TestStorage(fails: .full)`, `TestClipboard(allowed: false)`, which has a `text` and a `picture`, and `TestNotifications(allowed: false)`. They also show what the program did, as in `expect notifications.shown == ["Tea: It is ready"]`. What was planned for later is in `notifications.scheduled`, and with `TestNotifications(until: clock.until)` it is shown when your `TestClock` has come to its time. `notifications.answer(.button(0))` presses the first button of the last message of `ask`, and `notifications.answer(.opened)` clicks the message, which opens its `to`. And `TestFiles([path: data], chosen: [path])` is a [disk](10-shared-state.md#files) on which somebody chooses files. `TestSecrets(fails: .unsupported)`, from `std.test`, is a computer without a place for [secrets](10-shared-state.md#secrets).

## Closing and opening again

Does your program remember what it should? `view.restart()` closes it and opens it again. Every `state` begins anew, and what is in `storage` and `files` is still there:

```mosaic
component Notepad {
  consume storage
  state text = storage.get("note") ?? ""
  TextInput(
    label: "Note",
    value: text,
    on change(new) {
      text = new
      storage.set("note", new)
    },
  )
}

test "the note is still there" {
  let view = render Notepad()
  view.find(.text_field, "Note").type("Buy milk")
  view.restart()
  expect view.find(.text_field, "Note").value == "Buy milk"
}
```

A view that you have found before is gone after it. Find it again.

## A program with routes

`render` takes a component, and not the `app`. `Router()` shows the routes, so `render Router()` is the whole program, and `router.push` goes to another place. If the window has more around it, make that a component of its own, and render this one. `view.open("shop:/books/7")` is an address that [somebody opens from outside](12-screens.md#opened-from-outside).

```mosaic
app Shop {
  route "/" => Text("All books")
  route "/books/:id" => Text("The book ${route.id}")
  window Main { Router() }
}

test "a book has its own address" {
  let view = render Router()
  expect view.text == "All books"
  router.push("/books/emma")
  expect view.text == "The book emma"
}
```

## Other sizes

`render App() at (390px, 844px)` makes a screen of the size of a phone. If there are services too, they come first: `render App() with { clock } at (390px, 844px)`. Without a size it is 1280 by 800.

## See what a test sees

`mosaic render --test "a long name" -o out.png` makes a picture of what this test has on the screen at its end, or where it fails, and `mosaic tree --test "a long name"` lists it. So a test is also a sample: `mosaic render BookRow --test "a long name"` shows the row in that state.

## What not to test

- **Not the look.** A test for "the title is 28 pixels high" only says that you have written 28. `mosaic diff` compares looks, layout and pictures with the last version in Git, and shows what has changed.
- **Not every line.** Test what the program promises to people.

Some promises can't be tested, because there are too many cases: "no text sticks out, at any width". They can be *proved*, and that is the next chapter.

---

[Motion](13-motion.md) · [Contents](README.md) · Next: [Promises](15-specs.md)
