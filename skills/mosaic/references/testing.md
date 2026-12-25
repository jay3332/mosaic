# Tests, specs and budgets

## Tests

Tests stand in the same file as what they test. They find views by role and name, so they keep working when the layout changes.

```mosaic
component Search {
  event search(text: string)
  consume clock
  state text = ""
  TextField(label: "Search", value: bind text)
  watch text {
    await clock.sleep(300ms)
    search(text)
  }
}

test "searches once after typing stops" {
  let clock = TestClock()
  let view = render Search() with { clock }
  view.find(.text_field, "Search").type("ru")
  clock.advance(200ms)
  view.find(.text_field, "Search").type("rust")
  clock.advance(299ms)
  expect view.events.is_empty
  clock.advance(1ms)
  expect view.events == [.search("rust")]
}
```

- `render C(…) with { service: Fake() } at (390px, 844px)`: first the services, then the size. Both can be left out.
- `view.text`, `view.find(role, name)`, `view.has(role, name)`, `view.press(.enter)`, `view.shortcut("s")`, `view.events`, `view.spoken`. On a found view: `click() type() hover() drag() text value checked disabled focused bounds shown`, and `find(role, name)`, `find_all(role)` for what is inside: `view.find(.dialog).find(.button, "Delete")`.
- Time stands still: `clock.advance(1s)` runs all that would happen in that second.
- Motion is at its end at once. To look at a moment: `with { clock, motion: true }`, then `clock.advance(80ms)` and `found.shown.box`, `.opacity`, `.scale`, `.rotate`. `view.settle()` goes on until nothing moves. `drag(by: p, over: 80ms)` has a speed when it lets go.
- What waits for `clock.frame()`, such as something that glides in, needs `clock.advance(16ms)` before it can be pressed.
- The role is what a screen reader says. Not evident: a row of a `RowList(selectable: true)` is an `.option`, a part of `Segments` a `.radio`, a `NumberField` a `.stepper`, a `NavItem` and everything with an `href` a `.link`. A number beside a name isn't part of it.
- A failing `expect` prints the whole tree with roles, names and places. So `expect false` shows what there is.
- `find(role, name)` fails when two views match. Two rows with the same name are a mistake for a screen reader too.
- `test "…" with { http: FakeHttp(body: "[]") } { … }` gives services to functions that the test calls itself.
- No network and no files in tests, but a fake:

```mosaic
service FakeHttp for http {
  property body: string
  async func send(request: Request) -> Result<Response, HttpError> = .ok(Response(status: 200, headers: [:], body: body))
}
```

Another service that a test often stands in for is `router`: to begin somewhere else than at the start, and to look at where a press has led.

```mosaic
service At for router {
  property places: List<string>
  state history: List<string> = places
}

component Snack {
  consume router
  Page(title: router.path, back: () => router.back()) { "Mango" }
}

test "goes back to the list" {
  let router = At(places: ["/snacks", "/snacks/28"])
  let view = render Snack() with { router }
  view.find(.button, "Back").click()
  expect router.history == ["/snacks"]
}

/// What several tests do. `E` stands for the events of whatever is tested.
func leave<E>(view: TestView<E>) { view.find(.button, "Back").click() }
```

Test what a component shows for each state (loading, failed, empty, many), what it sends, and what the keyboard does. `mosaic diff` watches colors and positions.

### What goes wrong in tests that render

| What you see | Why |
| --- | --- |
| A fake waits forever, or asks the real `http` | It was made before the `with`, so it has the services from outside. Write it in there: `with { clock, files: FakeFiles() }` |
| You have to make it before, to look into it later | Let it need no service. What it waits for can be a function: `property wait: async () -> void = async () => {}`, and in the test `Fake(wait: async () => await clock.sleep(1s))` |
| `view.type("…")` changes nothing | A click has moved the focus to a button. Click the field first |
| A click at the bottom does nothing | A message from `toasts` lies there. `clock.advance(10s)` first |
| A shortcut does nothing | It belongs to a frame around the screens: `render Frame { Home() } with { … }` |
| `view.text.contains("…")` is false, though the words are on the screen | They are painted by a `draw` (give it `role: .text` and a `label`), or have no-break spaces (`==` shows them) |
| A stand-in that sleeps for `0s` never answers | That ends with `clock.advance(0s)`, too. Write `if delay > 0s { await clock.sleep(delay) }` in it |
| Nothing in `view.text` says that a button is busy | It keeps its name, and "Loading" is said beside it: `view.spoken.contains("Save, button, Loading")` |
| `find(.combo_box, "City")` finds no `Combobox` | It is a `.text_field`, because people type into it. A `Select` is a `.combo_box` |
| `find(.button, "1:00 – 2:00 PM")` finds nothing | Times and ranges have thin spaces. Make the name in the test with the same function, such as `first.text_to(last)` |
| `render List<Trip>()` doesn't know its types | Write a small component around it: `component Trips { List<Trip>() }` |

A test that expects that nothing has changed passes for wrong reasons, too. Let it also expect a sign that something was tried, such as the message of the error.

## Specs: things that must hold always

```mosaic
component Toolbar {
  property title: string
  Row(width: .fill, height: 48px, pad_x: space.md, gap: space.sm) {
    Text(title, overflow: .ellipsis, fill: true)
    IconButton(icon: .search, label: "Search", on click {})
    IconButton(icon: .menu, label: "Menu", on click {})
  }
  spec {
    given self.width in 200px..2000px
    assert forall v in self.children { v.right <= self.right }
    assert forall c in self.controls { c.width >= 24px && c.height >= 24px }
  }
}
```

The compiler proves an `assert` for every width and every text, or shows the smallest case where it fails. `mosaic prove` prints the results.
`assert forall s in self.states { s is .done || s.reaches(.done) }` proves that a component with several steps has no dead end.

Write one where a mistake would hurt: layouts that must hold for any text, flows that must not get stuck.
**Don't weaken one to make it pass.** That is `spec.weakened`, and only a person can accept it.

## Budgets

`budget self.update_time <= 2ms on .mid_android` inside a `spec` is measured by `mosaic bench`.
