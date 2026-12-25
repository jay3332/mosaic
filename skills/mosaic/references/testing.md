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
- `view.text`, `view.find(role, name)`, `view.has(role, name)`, `view.press(.enter)`, `view.shortcut("s")`, `view.events`, `view.spoken`. On a found view: `click() type() hover() drag() text value checked disabled focused bounds`, and `find(role, name)`, `find_all(role)` for what is inside: `view.find(.dialog).find(.button, "Delete")`.
- Time stands still: `clock.advance(1s)` runs all that would happen in that second.
- What waits for `clock.frame()`, such as something that glides in, needs `clock.advance(16ms)` before it can be pressed.
- `find(role, name)` fails when two views match. Two rows with the same name are a mistake for a screen reader too.
- `test "…" with { http: FakeHttp(body: "[]") } { … }` gives services to functions that the test calls itself.
- No network and no files in tests, but a fake:

```mosaic
service FakeHttp for http {
  property body: string
  async func send(request: Request) -> Result<Response, HttpError> = .ok(Response(status: 200, headers: [:], body: body))
}
```

Test what a component shows for each state (loading, failed, empty, many), what it sends, and what the keyboard does. `mosaic diff` watches colors and positions.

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
