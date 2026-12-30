//! `async`, `background`, `load`, `service` and `gesture`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "async.forgotten",
        "It isn't clear whether to wait",
        "In code that waits, a call of an async function says what is meant: `await save()` goes on when it is done, and `spawn save()` goes on at once while it runs.",
        r#"
async func pause() needs { clock } { await clock.sleep(1s) }

async func twice() needs { clock } {
  pause()
  await pause()
}
"#,
        r#"
async func pause() needs { clock } { await clock.sleep(1s) }

async func twice() needs { clock } {
  await pause()
  await pause()
}
"#,
    ),
    warning(
        "async.no_pause",
        "Nothing waits here",
        "`clock.sleep(2s)` makes only that code wait that has `await` in front of it. Without it, the next line runs at once. The same goes for a `while true` that starts tasks: if nothing in it waits, no time passes, and it starts more and more of them until the memory is full.",
        r#"
import std.ui.{Button}

component Copy {
  consume clock
  state copied = false
  Button(on click {
    copied = true
    clock.sleep(2s)
    copied = false
  }) { if copied { "Copied" } else { "Copy" } }
}
"#,
        r#"
import std.ui.{Button}

component Copy {
  consume clock
  state copied = false
  Button(on click {
    copied = true
    await clock.sleep(2s)
    copied = false
  }) { if copied { "Copied" } else { "Copy" } }
}
"#,
    ),
    error(
        "async.no_wait",
        "This code can't wait",
        "`await` and `spawn` stand in an `async func`, a handler, a `watch` or a `mount`. Everything else gives its value at once. That includes the handler of a `key` that answers, with `return` or with a `bool` after `=>`: `save()` without `await` starts there and goes on by itself.",
        r#"
func pause() needs { clock } {
  await clock.sleep(1s)
}
"#,
        r#"
async func pause() needs { clock } {
  await clock.sleep(1s)
}
"#,
    ),
    warning(
        "clock.old_date",
        "This is the date of when the program began",
        "The first value of a `state` is worked out once. Who leaves the program open sees the date of yesterday after midnight. `clock.today` is the date of now: whatever reads it is worked out again when a new day begins, and when the person comes to another time zone.",
        r#"
import std.time.{Date}

component Header {
  consume clock
  state today: Date = Date.at(clock.now(), offset: clock.utc_offset(clock.now()))
  Text(today.text(.long))
}
"#,
        r#"
component Header {
  consume clock
  Text(clock.today.text(.long))
}
"#,
    ),
    warning(
        "async.old_value",
        "What changes meanwhile is lost",
        "`total += await …` reads `total`, then waits, and then writes what was read plus the result. Whatever has changed `total` in the meantime is overwritten: a press of a button, or the same code that was started twice. Wait on a line of its own, and read the state after that.",
        r#"
import std.ui.{Button}

component Timer {
  consume clock
  state elapsed = 0s
  mount {
    while true { elapsed += await clock.frame() }
  }
  Button("${elapsed / 1s} s", on click => elapsed = 0s)
}
"#,
        r#"
import std.ui.{Button}

component Timer {
  consume clock
  state elapsed = 0s
  mount {
    while true {
      let passed = await clock.frame()
      elapsed += passed
    }
  }
  Button("${elapsed / 1s} s", on click => elapsed = 0s)
}
"#,
    ),
    error(
        "async.operand",
        "There is nothing to wait for",
        "`await` stands before the call of an async function, or a tuple of such calls. `spawn` stands before one call. A value that is there already needs neither.",
        r#"
func half(n: int) -> int = n / 2

async func quarter(n: int) -> int {
  let first = await half(n)
  return first / 2
}
"#,
        r#"
func half(n: int) -> int = n / 2

async func quarter(n: int) -> int {
  let first = half(n)
  return first / 2
}
"#,
    ),
    error(
        "async.until_constant",
        "This would wait for ever",
        "`until` asks its condition again when a state changes, or something else that the program shows. A condition that reads nothing of that kind gives the same each time. A lambda has its own copy of a `var`, so that doesn't change either. The time isn't asked again and again: `clock.sleep` and `clock.until` wait for it.",
        r#"
import std.tasks.{until}

async func pause(seconds: int) needs {} {
  await until(() => seconds == 0)
}
"#,
        r#"
async func pause(seconds: int) needs { clock } {
  await clock.sleep(1s * seconds)
}
"#,
    ),
    error(
        "async.task_value",
        "The result isn't there yet",
        "An async function gives its result later, so the call itself can't be used as a value. Write `await` in front of it, and parentheses around both if something is done with the result right away: `(await load()).count`.",
        r#"
async func roll() -> int needs { clock, random } {
  await clock.sleep(1s)
  return random.int(1, 6)
}

async func score() -> int needs { clock, random } {
  let first = await roll()
  return first + roll()
}
"#,
        r#"
async func roll() -> int needs { clock, random } {
  await clock.sleep(1s)
  return random.int(1, 6)
}

async func score() -> int needs { clock, random } {
  let first = await roll()
  return first + await roll()
}
"#,
    ),
    error(
        "background.effect",
        "This can't run in the background",
        "What `in_background` gets runs beside the window, with the values of the moment of the call. So it can only compute, and call functions of C, Rust and wasm. Services, events, states and `await` belong to the code around it: get what the work needs before, and use what it gives after.",
        r#"
import std.threads.{in_background}
import std.ui.{Button}

component Notes {
  consume files
  state words = 0
  async func count() {
    await in_background(() => { words = "one two".split(" ").count })
  }
  Button("$words", on click => count())
}
"#,
        r#"
import std.threads.{in_background}
import std.ui.{Button}

component Notes {
  state words = 0
  async func count() {
    words = await in_background(() => "one two".split(" ").count)
  }
  Button("$words", on click => count())
}
"#,
    ),
    error(
        "background.lambda",
        "It isn't known what this reads",
        "Everything that a work reads goes to the background at the moment of the call, so it has to be known there. Write the lambda in the call, or the name of a function. A function value can come from anywhere.",
        r#"
import std.threads.{in_background}

async func later(work: () -> int) -> int needs { } {
  return await in_background(work)
}
"#,
        r#"
import std.threads.{in_background}

async func later(numbers: List<int>) -> int needs { } {
  return await in_background(() => numbers.sum())
}
"#,
    ),
    error(
        "background.type",
        "This value stays with the window",
        "Values go to the background and come back, but not functions, views, tasks, a `Canvas`, services, or values of JavaScript, Swift and Kotlin: they can read or change what the window shows. This also holds for parts of a value. Take out what the work needs, and give it that.",
        r#"
import std.threads.{in_background}

struct Column { title: string, text: (int) -> string }

async func widths(columns: List<Column>) -> List<int> needs { } {
  return await in_background(() => columns.map(column => column.title.count))
}
"#,
        r#"
import std.threads.{in_background}

struct Column { title: string, text: (int) -> string }

async func widths(columns: List<Column>) -> List<int> needs { } {
  let titles = columns.map(column => column.title)
  return await in_background(() => titles.map(title => title.count))
}
"#,
    ),
    error(
        "gesture.claim",
        "Only gestures can claim a press",
        "`claim()` says that a press belongs to this gesture alone, so it stands in a handler or function of a `gesture`. Elsewhere, there is nothing to claim for.",
        r#"
import std.input.{claim}

component Pad {
  Box(label: "Pad", on pointer_down => claim())
}
"#,
        r#"
import std.input.{claim}

gesture Hold() {
  when idle {
    on pointer_down => claim()
  }
}

component Pad {
  Box(label: "Pad", use Hold())
}
"#,
    ),
    error(
        "gesture.go",
        "`go` stands in a handler of a phase",
        "`go name` ends the handler and changes the phase, so it only stands directly in the handlers of a `when`, not in a function or a lambda.",
        r#"
gesture Hold() {
  when idle {
    on pointer_down => press()
  }
  when held {
    on pointer_up => go idle
  }
  func press() { go held }
}
"#,
        r#"
gesture Hold() {
  when idle {
    on pointer_down => go held
  }
  when held {
    on pointer_up => go idle
  }
}
"#,
    ),
    error(
        "gesture.handler",
        "A phase can't handle this",
        "A phase has at most one handler for each of `pointer_down`, `pointer_move`, `pointer_up`, `pointer_cancel`, `wheel`, `hover` and `key`, and none of them waits. Other events are handled by the view.",
        r#"
gesture Hold() {
  event done()
  when idle {
    on click => done()
  }
}
"#,
        r#"
gesture Hold() {
  event done()
  when idle {
    on pointer_down => done()
  }
}
"#,
    ),
    error(
        "gesture.phase",
        "The phase doesn't exist, or exists twice",
        "A gesture has at least one phase, `when name { … }`. Each has its own name, and `go` names one of them.",
        r#"
gesture Hold() {
  when idle {
    on pointer_down => go hold
  }
  when held {
    on pointer_up => go idle
  }
}
"#,
        r#"
gesture Hold() {
  when idle {
    on pointer_down => go held
  }
  when held {
    on pointer_up => go idle
  }
}
"#,
    ),
    warning(
        "gesture.unreachable",
        "Nothing leads to this phase",
        "A gesture starts in its first phase, and no `go` names this one, so its handlers never run.",
        r#"
gesture Hold() {
  event done()
  when idle {
    on pointer_down => done()
  }
  when held {
    on pointer_up => go idle
  }
}
"#,
        r#"
gesture Hold() {
  event done()
  when idle {
    on pointer_down => go held
  }
  when held {
    on pointer_up { done(); go idle }
  }
}
"#,
    ),
    error(
        "load.call",
        "There is nothing to load",
        "An `async computed` calls an async function again whenever what it is given changes, and shows how far it is. A value that is there at once is a plain `computed`.",
        r#"
component Double {
  property n: int
  async computed twice = n * 2
  Text(if twice is .ready(_) { "Ready" } else { "Loading" })
}
"#,
        r#"
component Double {
  property n: int
  computed twice = n * 2
  Text("$twice")
}
"#,
    ),
    error(
        "service.cycle",
        "The services need each other to begin",
        "A service gets all others that it uses before its own first values. If two use each other, neither can be the first. Move what both need into a third one, or pass it as an argument.",
        r#"
service left {
  consume right
  state size: int = right.size + 1
}

service right {
  consume left
  state size: int = left.size + 1
}
"#,
        r#"
service left {
  consume right
  state size: int = right.size + 1
}

service right {
  state size: int = 1
}
"#,
    ),
    error(
        "service.incomplete",
        "The implementation lacks a function or value",
        "A service says what every implementation has and can do. Functions without a body and values without `= …` in the service need them in each implementation.",
        r#"
service payments {
  async func charge(cents: int) -> bool
}

service FakePayments for payments {
}
"#,
        r#"
service payments {
  async func charge(cents: int) -> bool
}

service FakePayments for payments {
  async func charge(cents: int) -> bool = cents < 1000
}
"#,
    ),
    error(
        "service.missing",
        "Nobody provides the service",
        "The service has functions without a body, so it only works with an implementation, and none is given on the way to this place. Provide one in the `app`, or around the views that need it: `provide payments = ShopPayments() { … }`.",
        r#"
import std.ui.{Button}

service payments {
  func charge(cents: int)
}

component Pay {
  consume payments
  Button(on click => payments.charge(900)) { "Pay" }
}

app Shop {
  window Main(title: "Shop") { Pay() }
}
"#,
        r#"
import std.ui.{Button}

service payments {
  func charge(cents: int)
}

service ShopPayments for payments {
  state total = 0
  func charge(cents: int) { total += cents }
}

component Pay {
  consume payments
  Button(on click => payments.charge(900)) { "Pay" }
}

app Shop {
  provide payments = ShopPayments()
  window Main(title: "Shop") { Pay() }
}
"#,
    ),
    error(
        "service.not_a_service",
        "This isn't a service",
        "After `for` stands the service that is implemented, and after `provide name =` an implementation of that very service.",
        r#"
struct Payments { total: int }

service FakePayments for Payments {
}
"#,
        r#"
service payments {
  func total() -> int
}

service FakePayments for payments {
  func total() -> int = 0
}
"#,
    ),
    error(
        "service.signature",
        "The implementation differs from the service",
        "Whoever uses the service relies on the types that it declares, so an implementation has the same parameters and results.",
        r#"
service payments {
  async func charge(cents: int) -> bool
}

service FakePayments for payments {
  async func charge(euros: float) -> bool = euros < 10.0
}
"#,
        r#"
service payments {
  async func charge(cents: int) -> bool
}

service FakePayments for payments {
  async func charge(cents: int) -> bool = cents < 1000
}
"#,
    ),
];
