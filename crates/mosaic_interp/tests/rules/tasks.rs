//! Services, `async computed`, tasks and closures, in the same way as in `turns`.

use crate::common::check;

#[test]
fn what_functions_of_services_read() {
    check(
        "read by services",
        r#"
context unit: int = 1
service scale {
  func of(n: int) -> int
}
service Times for scale {
  consume unit
  func of(n: int) -> int = n * unit
}
service More for scale {
  consume scale
  func of(n: int) -> int = scale.of(n) + 1
}
component App {
  state by = 2
  Column {
    Button(on click => by += 1) { "by" }
    provide unit = by {
      provide scale = Times() {
        Show()
        provide scale = More() { Show() }
      }
    }
  }
}
component Show {
  consume scale
  computed ten: int = scale.of(10)
  Text("$ten ${scale.of(1)}")
}

test "read by services" {
  let view = render App()
  print(view.text)
  view.find(.button, "by").click()
  print(view.text)
  view.find(.button, "by").click()
  print(view.text)
}

/* log
by
20 2
21 3
by
30 3
31 4
by
40 4
41 5
*/
import std.ui.{Button}
"#,
    );
}

#[test]
fn services_at_different_levels() {
    check(
        "service levels",
        r#"
service log {
  state count: int = 0
  computed twice: int = count * 2
  func note(what: string) { count += 1; print("$what $count") }
}
service Named for log {
  property name: string
  state count: int = 0
  computed twice: int = count * 2
  consume log
  func note(what: string) { count += 1; log.note("$name: $what") }
  mount { defer print("$name ends at $count"); print("$name starts") }
  watch name { print("now $name") }
}
component App {
  state name = "x"
  state inner = true
  consume log
  Column {
    Button(on click => name = "y") { "rename" }
    Button(on click => inner = !inner) { "switch" }
    User(label: "plain")
    provide log = Named(name: name) {
      User(label: "named")
      if inner {
        provide log = Named(name: "in $name") { User(label: "both") }
      }
    }
    Text("all ${log.count} ${log.twice}")
  }
}
component User {
  property label: string
  consume log
  Button(on click => log.note(label)) { "$label ${log.count} ${log.twice}" }
  mount { defer log.note("$label gone") }
}

test "service levels" {
  let view = render App()
  view.find(.button, "both 0 0").click()
  print(view.text)
  view.find(.button, "rename").click()
  view.find(.button, "both 1 2").click()
  print("--")
  view.find(.button, "switch").click()
  print(view.text)
  view.find(.button, "switch").click()
  print(view.text)
  print("--")
}

/* log
x starts
in x starts
x: in x: both 1
rename
switch
plain 1 2
named 1 2
both 1 2
all 1 2
now y
now in y
y: in y: both 2
--
y: in y: both gone 3
in y ends at 3
rename
switch
plain 3 6
named 3 6
all 3 6
in y starts
rename
switch
plain 3 6
named 3 6
both 0 0
all 3 6
--
y: in y: both gone 4
in y ends at 1
y: named gone 5
y ends at 5
plain gone 6
*/
import std.ui.{Button}
"#,
    );
}

#[test]
fn an_async_computed_follows_quick_changes() {
    check(
        "async computed",
        r#"
component App {
  consume clock
  state page = 1
  state tries = 0
  state extra = 0
  async computed data = load(page)
  watch data { print("data is ${show()}") }
  func show() -> string = match data {
    case .loading => "loading, last ${data.value ?? 0}"
    case .failed(e) => "failed"
    case .ready(v) => "$v"
  }
  async func load(n: int) -> int {
    tries += 1
    print("load $n")
    defer print("end $n")
    await clock.sleep(100ms)
    return n * 10 + extra
  }
  Column {
    Button(on click => page += 1) { "next" }
    Button(on click { page += 1; page += 1 }) { "skip" }
    Button(on click { page += 1; page -= 1 }) { "back" }
    Button(on click { data.reload(); data.reload() }) { "again" }
    Button(on click => extra = 5) { "extra" }
    Text(show())
  }
}

test "async computed" {
  let clock = TestClock()
  let view = render App() with { clock }
  clock.advance(50ms)
  view.find(.button, "next").click()
  clock.advance(50ms)
  print("--")
  clock.advance(50ms)
  print("--")
  view.find(.button, "next").click()
  clock.advance(100ms)
  print("--")
  view.find(.button, "back").click()
  view.find(.button, "again").click()
  view.find(.button, "skip").click()
  clock.advance(100ms)
  print("--")
  view.find(.button, "extra").click()
  clock.advance(100ms)
}

/* log
load 1
end 1
load 2
--
end 2
data is 20
--
load 3
data is loading, last 20
end 3
data is 30
--
load 3
data is loading, last 30
end 3
load 5
end 5
data is 50
--
load 5
data is loading, last 50
end 5
data is 55
*/
import std.test.{TestClock}
import std.ui.{Button}
"#,
    );
}

#[test]
fn one_async_computed_can_be_the_input_of_another() {
    check(
        "chains",
        r#"
component App {
  consume clock
  state id = 1
  async computed second = after(first.value)
  async computed first = fetch(id)
  Column {
    Button(on click => id += 1) { "next" }
    Text("${first.value ?? 0} ${second.value ?? ""}")
  }
  watch second.value { print("second: ${second.value ?? "none"}") }
  async func fetch(id: int) -> int {
    print("fetch $id")
    await clock.sleep(10ms)
    return id * 100
  }
  async func after(n: int?) -> string {
    print("after ${n ?? -1}")
    if n is .none { return "nothing" }
    await clock.sleep(10ms)
    return "<${n ?? 0}>"
  }
}

test "chains" {
  let clock = TestClock()
  let view = render App() with { clock }
  print(view.text)
  clock.advance(10ms)
  print(view.text)
  clock.advance(10ms)
  view.find(.button, "next").click()
  print(view.text)
  clock.advance(20ms)
  print(view.text)
}

/* log
after -1
fetch 1
second: nothing
next
0 nothing
after 100
next
100 nothing
second: <100>
fetch 2
next
100 <100>
after 200
second: <200>
next
200 <200>
*/
import std.test.{TestClock}
import std.ui.{Button}
"#,
    );
}

#[test]
fn closures_of_removed_instances_still_work() {
    check(
        "undo",
        r#"
service undo {
  state last: (() -> void)? = none
  state shown: string = ""
  func keep(act: () -> void) { last = act }
  func run() { if let act = last { act() } }
  func show(what: string) { shown = what }
}
component App {
  consume undo
  state open = true
  Column {
    Button(on click => open = !open) { "toggle" }
    Button(on click => undo.run()) { "undo" }
    if open { Editor() }
    Text(undo.shown)
  }
}
component Editor {
  consume undo
  consume clock
  state n = 0
  computed double = n * 2
  watch n { print("editor sees $n") }
  mount {
    undo.keep(() => {
      n += 1
      undo.show("$n $double")
      late()
    })
  }
  async func late() {
    print("late starts")
    defer print("late ends")
    await clock.sleep(1s)
    print("late goes on")
  }
  Text("editor $n")
}

test "undo" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "undo").click()
  print(view.text)
  view.find(.button, "toggle").click()
  view.find(.button, "undo").click()
  view.find(.button, "undo").click()
  clock.advance(2s)
  print(view.text)
}

/* log
late starts
editor sees 1
toggle
undo
editor 1
1 2
late ends
late starts
late ends
late starts
late ends
toggle
undo
3 6
*/
import std.test.{TestClock}
import std.ui.{Button}
"#,
    );
}

#[test]
fn tasks_that_are_awaited_belong_to_whoever_awaits() {
    check(
        "owners",
        r#"
service store {
  consume clock
  state saved: int = 0
  async func save(n: int) -> int {
    defer print("save $n ends")
    await clock.sleep(1s)
    saved = n
    print("saved $n")
    return n
  }
  func start(n: int) { save(n) }
}
component App {
  state open = true
  Column {
    Button(on click => open = false) { "close" }
    if open { Form() }
  }
}
component Form {
  consume store
  Column {
    Button(on click { let n = await store.save(1); print("form got $n") }) { "wait" }
    Button(on click => store.start(2)) { "start" }
    Button(on click {
      let (a, b) = await (store.save(3), store.save(4))
      print("both ${a + b}")
    }) { "both" }
  }
}

test "owners" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "wait").click()
  view.find(.button, "start").click()
  view.find(.button, "both").click()
  view.find(.button, "close").click()
  print("--")
  clock.advance(2s)
}

/* log
save 4 ends
save 3 ends
save 1 ends
--
saved 2
save 2 ends
*/
import std.test.{TestClock}
import std.ui.{Button}
"#,
    );
}

#[test]
fn a_computed_value_that_stays_the_same_starts_nothing() {
    check(
        "same",
        r#"
component App {
  state n = 1
  state words = ["a", "b"]
  computed is_big = n > 10
  computed copy = words.map(w => w)
  watch is_big { print("big: $is_big") }
  watch copy { print("copy ${copy.count}") }
  Column {
    Button(on click => n += 5) { "more" }
    Button(on click => words = ["a", "b"]) { "same words" }
    Button(on click { words.push("c"); let gone = words.remove(2) }) { "there and back" }
    Button(on click => words.push("c")) { "word" }
    Text(noted("big $is_big"))
  }
}
func noted(what: string) -> string {
  print("evaluated: $what")
  return what
}

test "same" {
  let view = render App()
  view.find(.button, "more").click()
  print("--")
  view.find(.button, "more").click()
  print("--")
  view.find(.button, "same words").click()
  view.find(.button, "there and back").click()
  print("--")
  view.find(.button, "word").click()
}

/* log
evaluated: big false
--
big: true
evaluated: big true
--
--
copy 3
*/
import std.ui.{Button}
"#,
    );
}
