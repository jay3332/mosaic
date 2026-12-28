//! Components that do something over time, each for one way in which that happens.

/// The component to look at, and the source.
pub const ALL: &[(&str, &str)] = &[
    ("Checkout", include_str!("../../../tests/flow/checkout.mos")),
    ("Loader", LOADER),
    ("Countdown", COUNTDOWN),
    ("Search", SEARCH),
    ("Settings", SETTINGS),
    ("Both", BOTH),
    ("Pair", PAIR),
    ("Form", FORM),
    ("Options", OPTIONS),
    ("Pointed", POINTED),
    ("Parent", PARENT),
    ("Chain", CHAIN),
    ("Early", EARLY),
];

/// An `async computed` that starts again when something that it reads changes, or when somebody asks for it.
const LOADER: &str = r#"
service api { async func get(page: int) -> string? }
component Loader {
  consume api
  state page = 1
  state seen = 0
  async func load(page: int) -> string? = await api.get(page)
  async computed item = load(page)
  watch item { seen = if seen < 2 { seen + 1 } else { seen } }
  Column {
    match item {
      case loading => "Loading"
      case failed(e) => "It didn't work"
      case ready(found) {
        if let text = found { Text(text) } else { Button(on click => item.reload()) { "Again" } }
      }
    }
    Button(on click => page = if page < 3 { page + 1 } else { 1 }) { "Next" }
  }
}
import std.ui.{Button}
"#;

/// Something that a mount does for a while.
const COUNTDOWN: &str = r#"
component Countdown {
  consume clock
  state left = 3
  state is_paused = false
  mount {
    while left > 0 {
      await clock.sleep(1s)
      if !is_paused { left -= 1 }
    }
  }
  Column {
    if left > 0 { Text("$left") } else { "Now" }
    Button(on click => is_paused = !is_paused) { if is_paused { "Go on" } else { "Pause" } }
  }
}
import std.ui.{Button}
"#;

/// A watch whose task is cancelled when it starts again.
const SEARCH: &str = r#"
enum Found { case nothing, case busy, case some(int) }
service api { async func count(text: string) -> int }
component Search {
  consume api
  consume clock
  state query = ""
  state found: Found = .nothing
  watch query {
    if query == "" { found = .nothing } else {
      await clock.sleep(300ms)
      found = .busy
      found = .some(await api.count(query))
    }
  }
  Column {
    TextInput(value: query, on change(text) => query = text)
    match found {
      case nothing => "Type something"
      case busy => "Searching"
      case some(count) => Text("$count")
    }
  }
}
"#;

/// A modal layer in front of a button, and a button that is disabled.
const SETTINGS: &str = r#"
component Settings {
  state is_open = false
  state is_dirty = false
  state saved = 0
  Column {
    Button(on click => is_open = true) { "Open" }
    Button(disabled: !is_dirty, on click { saved = 1; is_dirty = false }) { "Save" }
    if is_open {
      Layer(modal: true, on dismiss => is_open = false) {
        Button(on click { is_dirty = true; is_open = false }) { "Change" }
        Button(on click => is_open = false) { "Close" }
      }
    }
  }
}
import std.ui.{Button}
"#;

/// Tasks that are waited for together.
const BOTH: &str = r#"
service api { async func get(id: int) -> int async func ask() -> bool }
component Both {
  consume api
  state is_busy = false
  state sum: int? = none
  async func load() {
    if is_busy { return }
    is_busy = true
    if await api.ask() {
      let (a, b) = await (get(1), get(2))
      sum = a
    }
    is_busy = false
  }
  async func get(id: int) -> int = await api.get(id)
  Column {
    if let known = sum { Text("$known") }
    Button(disabled: is_busy, on click => load()) { "Load" }
    Button(on click => sum = none) { "Clear" }
  }
}
import std.ui.{Button}
"#;

/// Two answers that are waited for together.
const PAIR: &str = r#"
service api { async func price(id: int) -> int async func is_there(id: int) -> bool }
component Pair {
  consume api
  state id = 1
  state cost: int? = none
  state is_busy = false
  Column {
    if let known = cost { Text("$known") }
    Button(disabled: is_busy, on click {
      is_busy = true
      let (price, is_there) = await (api.price(id), api.is_there(id))
      cost = if is_there { price } else { none }
      is_busy = false
    }) { "Ask" }
    Button(on click => id = 3 - id) { "Other" }
  }
}
import std.ui.{Button}
"#;

/// Text that is typed, and answers that depend on it.
const FORM: &str = r#"
enum Step { case editing, case sending, case refused, case sent }
service api { async func send(name: string, age: int) -> bool }
component Form {
  property least: int
  consume api
  state name = ""
  state age = least
  state step: Step = .editing
  async func send() {
    if name == "" { return }
    step = .sending
    step = if await api.send(name, age) { .sent } else { .refused }
  }
  Column {
    if step is sent { "Thank you" } else {
      TextInput(value: name, read_only: step is sending, on change(text) => name = text, on submit => send())
      Button(on click => age += 1, disabled: age >= least + 3 || step is sending) { "Older" }
      Button(on click => send(), disabled: name == "" || step is sending) { "Send" }
      if step is refused { "Try again" }
    }
  }
  spec { given least in 0..100 }
}
import std.ui.{Button}
"#;

/// Items that come and go.
const OPTIONS: &str = r#"
component Options {
  state items: List<int> = [1, 2]
  state chosen: int? = none
  func add() { if items.count < 3 { items.push(items.count + 10) } }
  Column {
    for item in items {
      Button(on click => chosen = item) { Text("$item") }
    }
    Button(on click => add()) { "Add" }
    Button(on click { items = []; chosen = none }) { "Clear" }
    if let item = chosen { Text("$item") }
  }
}
import std.ui.{Button}
"#;

/// Events of the pointer and the keyboard.
const POINTED: &str = r#"
component Pointed {
  state is_over = false
  state is_down = false
  state has_focus = false
  state count = 0
  Box(
    width: 100px, height: 100px, focusable: true,
    on hover(over) => is_over = over,
    on focus => has_focus = true,
    on blur => has_focus = false,
    on pointer_down(p) => is_down = true,
    on pointer_up(p) { is_down = false; if count < 2 { count += 1 } },
  ) { if is_over { "Over" } }
}
"#;

/// A component inside with cells of its own, which tells the one around it.
const PARENT: &str = r#"
component Child {
  property is_on: bool
  event change(is_on: bool)
  state presses = 0
  Button(on click { presses += 1; if presses > 1 { change(!is_on) } }) { if is_on { "On" } else { "Off" } }
}
component Parent {
  state is_on = false
  state changes = 0
  func toggle(now: bool) { is_on = now; if changes < 2 { changes += 1 } }
  Column {
    Child(is_on: is_on, on change(now) => toggle(now))
    if is_on { "It is on" }
    if changes > 1 { "Often" }
  }
}
import std.ui.{Button}
"#;

/// Watches that start each other, and functions that are started and not waited for.
const CHAIN: &str = r#"
component Chain {
  consume clock
  state a = 0
  state b = 0
  state c = false
  watch a { b = a * 2 }
  watch b { if b > 2 { c = true } }
  async func reset() { await clock.sleep(20ms); a = 0; c = false }
  Column {
    Button(on click { if a < 3 { a += 1 } }) { "More" }
    if c { Button(on click => reset()) { "Reset" } }
    Text("$b")
  }
}
import std.ui.{Button}
"#;

/// Something that a service gives at once, and a mount that uses it.
const EARLY: &str = r#"
enum Theme { case light, case dark }
service store { func load() -> Theme? func save(theme: Theme) }
component Early {
  consume store
  state theme: Theme = .light
  state is_ready = false
  mount { if let known = store.load() { theme = known }; is_ready = true }
  func flip() { theme = if theme is dark { .light } else { .dark }; store.save(theme) }
  Column {
    if is_ready { Button(on click => flip()) { if theme is dark { "Light" } else { "Dark" } } }
  }
}
import std.ui.{Button}
"#;
