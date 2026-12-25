# 14 Tests

A test uses your program like a person does, and says what should happen. It does so in a few milliseconds and as often as you like. So you find out right away when a change has broken something at the other end.

## The first test

Tests stand in the same file as what they test:

```mosaic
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

- `render App()` makes the component, on a screen that nobody sees.
- `view.find(.button, "Read")` looks for a button with this name, the way a person would. If there is none, or more than one, the test fails and lists what there is.
- `expect` says what must be true. If it isn't, you see both sides of the comparison.

Since a test looks for things by their role and name, it goes on working when you change the layout or the colors. And if it can't find a button, somebody with a screen reader can't either.

| On the screen | On a view that was found |
|---|---|
| `find(role, name)`, `find_all(role)`, `has(role, name)` | `click()`, `double_click()`, `type("…")`, `hover()`, `drag(by)` |
| `text`, everything that can be read | `text`, `value`, `label` |
| `press(.enter)`, `type("…")`, `shortcut("s")` | `checked`, `selected`, `disabled`, `focused` |
| `spoken`, what is read aloud | `bounds`, where it is |
| `events`, what it told its parent | |

## What a component says

A component is a promise: give me these properties, and I tell you these events. Test exactly that:

```mosaic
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
const all = ["Emma", "Dune", "Kindred", "Beloved"]

export component Search {
  consume clock
  state query = ""
  state found = all

  Column(pad: space.xl, gap: space.md) {
    SearchField(value: bind query)
    for title in found { Text(title) }
  }

  watch query {
    await clock.sleep(300ms)
    found = all.filter(title => title.lower().contains(query.lower()))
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

`clock.advance(1h)` lets an hour pass as it does while somebody watches: whatever happens every minute happens sixty times. `clock.skip(1h)` is what a program notices of a computer that has slept: an hour has passed at once, and whatever slept goes on a single time. Try your timer with both.

## Without a network

In the same way you put something else in the place of a server. A service that stands in for another is declared with `for`:

```mosaic
struct Book { title: string }

async func load_book(isbn: string) -> Result<Book, HttpError> needs { http } {
  let answer = await http.get("https://example.com/books/$isbn")?
  return json.decode<Book>(answer.body).map_error(e => .failed(e.message))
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
    answer.map(body => Response(status: 200, headers: [:], body: body))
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

`FakeHttp` has the same functions as `http`, and answers with whatever the test has given it. `get` uses `send`, so one function is enough.

You need this for what is outside of the program. Storage, files and the clipboard are empty at the beginning of each test, and nothing of them stays, so a test never touches those of your computer.

Three stand-ins come with Mosaic, because real ones don't refuse when you want them to: `TestStorage(fails: .full)`, `TestClipboard(allowed: false)` and `TestNotifications(allowed: false)`. They also show what the program did, as in `expect notifications.shown == ["Tea: It is ready"]`.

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

Test what is hard to see when you try the program yourself: no connection, an empty list, a very long title, a second click while the first is still at work.

## Other sizes

`render App() at (390px, 844px)` makes a screen of the size of a phone. If there are services too, they come first: `render App() with { clock } at (390px, 844px)`. Without a size it is 1280 by 800.

## What not to test

- **Not the look.** `mosaic diff` compares pictures and layout with the last version that you saved in Git, and shows what has changed. A test for "the title is 28 pixels high" only says that you have written 28.
- **Not every line.** Test what the program promises to people.

Some promises can't be tested, because there are too many cases: "no text sticks out, at any width". They can be *proved*, and that is the next chapter.

---

[Motion](13-motion.md) · [Contents](README.md) · Next: [Promises](15-specs.md)
