# Tests

Tests stand in the same file as what they test. They find views by role and name, so they keep working when the layout changes. `mosaic test` runs them, each in a program of its own without a window.

```mosaic
import std.test.{TestClock}
import std.ui.{TextField}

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
- `view.text`, `view.find(role, name)`, `find_all(role)`, `by_id(id)`, `view.has(role, name)`, `view.press(.right, modifiers: Modifiers(alt: true))`, `view.hold(.right)` and `view.release(.right)` for a key that stays down, `view.hide()` and `view.show()` for a person who goes to another app and comes back, `view.shortcut("s")`, `view.press_text("t", Modifiers(alt: true))`, `view.type("p")`, `view.select(0, 3)` in the field with the focus, `view.compose("に")` and `view.finish("日本")` for an input method, `view.events`, `view.title` (what `page(title: …)` says). On a found view: `click() click(at: Point(8px, 4px)) context_menu() type("…") focus() hover() drag(Point(200px, 0px)) scroll(…) pinch(2) text value checked disabled focused bounds shown`, and `find(role, name)` and `find_all(role)` for what is inside: `view.find(.dialog).find(.button, "Delete")`. `mosaic docs Role` lists the roles.
- Time stands still: `clock.advance(1s)` runs all that would happen in that second. `clock.skip(1h)` is a computer that has slept: an hour passes at once, and a loop with `sleep(1min)` goes on once, not sixty times. Test timers with both.
- `view.restart()` closes the program and opens it again. What it keeps in `storage` is still there, every `state` is new, and what you have found before is gone.
- `view.open("shelf:/books/7")` is the system opening an address of the program, with one of the `schemes` of the `app`. It is `true` if that leads somewhere. `view.open_files(["/a.books"])` does the same for files that a `TestFiles` of the test has.
- `find(role, name)` fails when no view matches, or two. Role and whole name are what `mosaic tree` prints: `ListRow button "Tides Mira Schulz"` is `find(.button, "Tides Mira Schulz")`.
- Motion is at its end at once. To look at a moment: `with { clock, motion: true }`, then `clock.advance(80ms)` and `found.shown.box`, `.opacity`, `.scale`, `.rotate`. `view.settle()` goes on until nothing moves. `drag(by: p, over: 80ms)` has a speed when it lets go.
- The role is what a screen reader says. Not evident: a row of a `RowList` with `on select` is a `.table_row`, called by the texts in it, a part of `Segments` a `.radio`, a `NumberField` a `.stepper`, a `NavItem` and everything with an `href` a `.link`. A `NavItem` with a `count` is called by both, as in `Inbox 3`.
- `expect forall price in prices { price > 0 }`, `expect prices.all(price => price > 0)` and `.any(…)` name the item that breaks them, with its position. A loop with an `expect` in it doesn't.
- A failing `expect` prints the whole tree with roles, names and places. `mosaic tree --test "its name"` and `mosaic render --test "its name"` show the end of any test, also of one that passes.
- `import std.test.{TestSocket}`, `let server = TestSocket()`, `render Room() with { socket: server }`: then `server.arrive("…")`, `server.sent_texts`, `server.drop()`, `server.accept()`, `server.close(1000)` and `server.refuse(403)`. It needs no clock: after a break, it connects at `accept`.
- Nothing is heard or recorded in a test. A recording plays by the `clock` for its `length` (1min if that isn't known), and `microphone.record` gives silence for as long as it waited. `with { clock }` and `clock.advance(3s)` are enough. `TestPlayer(fails: .offline)`, `TestSounds()` with `played`, and `TestMicrophone(fails: .refused)` or `TestMicrophone(loudness: 40%)` are in `std.test`. A video shows gray and a camera sees gray, and `camera.photo()` works. `TestCamera(fails: .refused)`, or `TestCamera(sees: asset.bytes("receipt.jpg"), has: [.back])`.
- `import std.test.{TestLocation}`, `let device = TestLocation()`, `render Shops() with { location: device }`: then `device.move(59.33, 18.07, accuracy: 20)`, `device.fail(.refused)` and `device.is_wanted`.
- `import std.test.{TestGamepad}`, `let pad = TestGamepad()`, `render Menu() with { gamepad: pad }`: then `pad.press(.south)`, `pad.hold(.right)`, `pad.let_go_of(.right)`, `pad.tilt(left: float2(1, 0))`, `pad.pull(right: 1)`, `pad.connect("DualSense", kind: .playstation)`, `pad.disconnect(1)`, `pad.fail(.refused)`, `pad.rumbles`. One is connected at the beginning. An arrow that is held repeats only with `TestGamepad(sleep: clock.sleep)`.
- `import std.test.{TestHttp}`, `let server = TestHttp()`, `render Answer() with { http: server }` for an answer in parts: `server.arrive("data: a\n\n")`, `server.finish()`, `server.drop()`, `server.requests`, and `server.is_open`, which is `false` after a cancel. `server.refuse(503)` answers the next request with a status, and `server.take(400kb)` says how much of an upload has arrived. `http.subscribe` pauses before it asks again, so give it a `TestClock` and `advance` it by 2 s. For whole answers, a `FakeHttp` as below is shorter.
- `test "…" with { http: FakeHttp(body: "[]") } { … }` gives services to functions that the test calls itself.
- No network and no files in tests, but a fake:

```mosaic
import std.http.{HttpError, Request, Response}

service FakeHttp for http {
  property body: string
  async func send(request: Request) -> Result<Response, HttpError> =
    .ok(Response(status: 200, body: .text(body)))
}
```

`.json(value)` is a body, too. In a fake, `request.text` is what the program has sent.

Several stand-ins are there already, for what only goes wrong on other people's devices: `TestStorage(fails: .full)`, `TestClipboard(allowed: false)`, whose `text` and `picture` are what is on it, and `TestNotifications(allowed: false)`. `view.paste([.picture(data)])` pastes. `TestFiles(["a.txt": "one".to_bytes()], chosen: ["a.txt"])` is a disk with files, and somebody who chooses some. `TestNotifications(until: clock.until)` shows what `schedule` has planned when a `TestClock` comes to its time; `shown` and `scheduled` list the messages. `notifications.answer(.button(0))` presses a button of the last one of `ask`, and `notifications.answer(.opened)` clicks it, which opens its `to`. `TestSecrets(fails: .unsupported)` from `std.test` keeps no secrets.

```mosaic
import std.test.{TestClipboard}
import std.ui.{Button}

component CopyLink {
  property link: string
  consume clipboard
  state said = ""
  Column(gap: space.sm) {
    Button(
      on click => said = if await clipboard.write_text(link) { "Copied" } else { "Copy it by hand: $link" },
    ) { "Copy" }
    Text(said, live: .polite)
  }
}

test "says when the clipboard refuses" {
  let view = render CopyLink(link: "example.com/28") with { clipboard: TestClipboard(allowed: false) }
  view.find(.button, "Copy").click()
  expect view.text.contains("by hand")
}
```

Another service that a test often stands in for is `router`: to begin somewhere else than at the start, and to look at where a press has led.

```mosaic
import std.test.{TestView}
import std.ui.{Page}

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

Test what a component shows for each state (loading, failed, empty, many), what it sends, and what the keyboard does. A test that expects that nothing has changed passes for wrong reasons, too: let it also expect a sign that something was tried, such as the message of the error.

## What goes wrong

| What fails | Why |
| --- | --- |
| A fake waits forever, or asks the real `http` | It was made before the `with`, so it has the services from outside. Write it in there: `with { clock, files: FakeFiles() }` |
| You have to make it before, to look into it later | Let it need no service. What it waits for can be a function: `property wait: async () -> void = async () => {}`, and in the test `Fake(wait: async () => await clock.sleep(1s))` |
| `view.type("…")` changes nothing | A click has moved the focus to a button. Type into the field: `view.find(.text_field, "Name").type("…")` |
| A click at the bottom does nothing | A message from `toasts` lies there. `clock.advance(10s)` first |
| A shortcut does nothing | It belongs to a frame around the screens: `render Frame { Home() } with { … }`. Or its command stands in a row, and the focus isn't there: `view.find(.button, "Mail").focus()` |
| `view.text.contains("…")` is false, though the words are on the screen | They are painted by a `draw` (give it `role: .text` and a `label`), or have no-break spaces (`==` shows them) |
| A stand-in that sleeps for `0s` never answers | That ends with `clock.advance(0s)`, too. Write `if delay > 0s { await clock.sleep(delay) }` in it |
| Nothing in `view.text` says that a button is busy | It keeps its name, and "Loading" is said beside it: `view.spoken.contains("Save, button, Loading")` |
| `find(.combo_box, "City")` finds no `Combobox` | It is a `.text_field`, because people type into it. A `Select` is a `.combo_box` |
| `find(.button, "1:00 – 2:00 PM")` finds nothing | Times and ranges have thin spaces. Make the name with the same function, such as `first.text_to(last)` |
| `view.text` doesn't have words that a `draw` paints | Give the `draw` `role: .text` and a `label`, and use `view.has(.text, …)` |

## Specs

A `spec { … }` in a component says what must hold for every width and every text. `mosaic docs spec` shows one. No command proves it, so where a mistake would hurt, look with `mosaic tree` at several sizes and with long words in `--props`.
