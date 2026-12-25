//! Whole programs: what they print when a test uses them.

mod common;

use common::check;

#[test]
fn a_context_reaches_what_is_inside() {
    check(
        "contexts",
        r#"
context depth: int = 0

component App {
  state more = 1
  Column {
    Button(on click => more += 1) { "more" }
    Shown(name: "outside")
    provide depth = more {
      Shown(name: "inside")
      Nested { Shown(name: "slot") }
    }
  }
}
component Nested {
  property children: View
  consume depth
  provide depth = depth * 10 {
    Shown(name: "nested")
    children
  }
}
component Shown {
  property name: string
  consume depth
  watch depth { print("$name: now $depth") }
  mount { print("$name: $depth") }
  Text("$name $depth")
}

test "contexts" {
  let view = render App()
  print(view.text)
  view.find(.button, "more").click()
  print(view.text)
}

/* log
outside: 0
inside: 1
nested: 10
slot: 10
more
outside 0
inside 1
nested 10
slot 10
inside: now 2
nested: now 20
slot: now 20
more
outside 0
inside 2
nested 20
slot 20
*/
"#,
    );
}

#[test]
fn code_in_a_slot_belongs_to_the_one_that_wrote_it() {
    check(
        "slots",
        r#"
service log {
  func note(what: string) { print("log: $what") }
}
service Quiet for log {
  func note(what: string) { print("quiet: $what") }
}
component App {
  consume log
  state count = 0
  Around {
    Button(on click { count += 1; log.note("clicked $count") }) { "add" }
    Text("count $count")
    Inside(count: count)
  }
}
component Around {
  property children: View
  state is_open = true
  Column {
    Button(on click => is_open = !is_open) { "toggle" }
    provide log = Quiet() {
      if is_open { children }
    }
  }
}
component Inside {
  property count: int
  consume log
  mount { log.note("mounted with $count") }
  Text("inside $count")
}

test "slots" {
  let view = render App()
  view.find(.button, "add").click()
  print(view.text)
  view.find(.button, "toggle").click()
  print(view.text)
  view.find(.button, "toggle").click()
  print(view.text)
}

/* log
quiet: mounted with 0
log: clicked 1
toggle
add
count 1
inside 1
toggle
quiet: mounted with 1
toggle
add
count 1
inside 1
*/
"#,
    );
}

#[test]
fn items_with_equal_keys_keep_their_place_among_each_other() {
    check(
        "keys",
        r#"
component App {
  state items = ["a", "b", "a", "c"]
  Column {
    Button(on click => items = ["c", "a", "b", "a", "a"]) { "change" }
    for (i, item) in items.enumerated() key item { Row(name: item, at: i) }
  }
}
component Row {
  property name: string
  property at: int
  state born = at
  mount { defer print("$name born at $born goes"); print("$name born at $born") }
  Text("$name $at, born at $born")
}

test "keys" {
  let view = render App()
  view.find(.button, "change").click()
  print(view.text)
}

/* log
a born at 0
b born at 1
a born at 2
c born at 3
a born at 4
change
c 0, born at 3
a 1, born at 0
b 2, born at 1
a 3, born at 2
a 4, born at 4
a born at 4 goes
a born at 2 goes
b born at 1 goes
a born at 0 goes
c born at 3 goes
*/
"#,
    );
}

#[test]
fn a_gesture_that_claims_the_pointer_has_it_alone() {
    check(
        "gestures",
        r#"
gesture Swipe(name: string, needed: px) {
  event end(by: px)
  state start = 0px
  when idle {
    on pointer_down(p) { print("$name down"); start = p.position.x; go pressed }
  }
  when pressed {
    on pointer_move(p) {
      if p.position.x - start > needed { print("$name claims"); claim(); go swiping }
    }
    on pointer_up { print("$name up"); go idle }
    on pointer_cancel { print("$name cancelled"); go idle }
  }
  when swiping {
    on pointer_up(p) { end(p.position.x - start); go idle }
  }
}
component App {
  Box(
    width: 200px, height: 100px, id: "field",
    use Swipe(name: "short", needed: 10px, on end(by) => print("short ends")),
    use Swipe(name: "long", needed: 60px, on end(by) => print("long ends")),
    on click => print("clicked"),
    on pointer_cancel => print("the box lost it"),
  )
}

test "gestures" {
  let view = render App()
  view.by_id("field").click()
  print("--")
  view.by_id("field").drag(Point(80px, 0px))
  print("--")
  view.by_id("field").click()
}

/* log
short down
long down
short up
long up
clicked
--
short down
long down
short claims
long cancelled
the box lost it
short ends
--
short down
long down
short up
long up
clicked
*/
"#,
    );
}

#[test]
fn layouts_and_draws_follow_what_they_read() {
    check(
        "layouts and draws",
        r#"
layout Stairs(step: px) {
  func arrange(children: Children, limits: Limits) -> Size {
    var x = 0px
    for child in children {
      child.place(x: x, y: x)
      x += step
    }
    return Size(200px, 100px)
  }
}
draw Dot(color: Color) {
  func paint(canvas: Canvas, size: Size) {
    print("paint ${(size.width / 1px).round()} by ${(size.height / 1px).round()}")
    canvas.fill_circle(center: Point(5px, 5px), radius: 5px, paint: .solid(color))
  }
}
component App {
  state step = 10px
  state color = #ff0000
  Column {
    Button(on click => step = 20px) { "wider" }
    Button(on click => color = #0000ff) { "blue" }
    Stairs(step: step) {
      Text("one")
      Text("two", id: "two")
    }
    Dot(color: color, width: 30px, height: 10px)
  }
}

test "layouts and draws" {
  let view = render App()
  let two = view.by_id("two")
  print("at ${(two.bounds.x / 1px).round()}")
  view.find(.button, "wider").click()
  print("at ${(two.bounds.x / 1px).round()}")
  view.find(.button, "blue").click()
}

/* log
paint 30 by 10
at 10
at 20
paint 30 by 10
*/
"#,
    );
}

#[test]
fn themes_follow_the_mode() {
    check(
        "themes",
        r#"
theme Light {
  look { dark = false }
  color { accent = #0000ff  text = #111111 }
  space { md = 16px }
}
theme Dark: Light {
  look { dark = true }
  color { accent = #8888ff }
}
context dark: bool = false
app Main {
  window Main() { App() }
}
component App {
  consume dark
  computed wide = (space.md / 1px).round() * 2
  watch color.accent { print("another accent") }
  Text("dark: $dark, $wide", color: color.accent)
}

test "light" {
  let light = render App()
  print(light.text)
  let dark = render App() with { dark: true }
  print(dark.text)
}

/* log
dark: false, 32
dark: true, 32
*/
"#,
    );
}

#[test]
fn a_part_can_have_another_theme() {
    if mosaic_abi::PropId::from_name("theme").is_none() {
        // The other crates don't have the property yet.
        return;
    }
    check(
        "a theme for a part",
        r#"
theme Light {
  look { dark = false }
  space { md = 16px }
}
theme Night: Light {
  look { dark = true }
  space { md = 20px }
}
app Main {
  window Main() { App() }
}
component Label {
  property name: string
  watch space.md { print("$name: other space") }
  Text("$name ${(space.md / 1px).round()} $dark")
}
component App {
  state night = false
  Column {
    Label(name: "out")
    Row(theme: if night { Night } else { Light }) {
      Label(name: "in")
      Text("mine ${(space.md / 1px).round()}")
    }
    Label(name: "call", theme: Night)
    Button(on click => night = !night) { "switch" }
  }
}

test "parts" {
  let view = render App()
  print(view.text)
  view.find(.button, "switch").click()
  print(view.text)
}

/* log
out 16 false
in 16 false mine 16
call 20 true
switch
in: other space
out 16 false
in 20 true mine 20
call 20 true
switch
*/
"#,
    );
}

#[test]
fn a_button_waits_for_what_it_starts() {
    check(
        "async handlers",
        r#"
component App {
  consume clock
  state line = "idle"
  Column {
    Button(on click {
      line = "one"
      await clock.sleep(1s)
      line = "two"
      let (a, b) = await (later(3, 200ms), later(4, 100ms))
      line = "sum ${a + b}"
    }) { "go" }
    Text(line)
  }
  watch line { print(line) }
  async func later(n: int, time: Duration) -> int {
    await clock.sleep(time)
    print("$n is there")
    return n
  }
}

test "async handlers" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "go").click()
  clock.advance(500ms)
  print("half")
  clock.advance(500ms)
  clock.advance(1s)
}

/* log
one
half
two
4 is there
3 is there
sum 7
*/
"#,
    );
}

#[test]
fn a_service_that_is_watched() {
    check(
        "service state",
        r#"
service cart {
  state count: int = 0
  computed is_empty: bool = count == 0
  func add(n: int) { count += n }
  func clear() { count = 0 }
}
component App {
  consume cart
  Column {
    Button(on click => cart.add(2)) { "add" }
    Button(on click => cart.clear()) { "clear" }
    if cart.is_empty { "nothing" } else { Text("${cart.count} things") }
    Badge()
  }
}
component Badge {
  consume cart
  watch cart.count { print("badge ${cart.count}") }
  "badge ${cart.count}"
}

test "service state" {
  let view = render App()
  print(view.text)
  view.find(.button, "add").click()
  view.find(.button, "add").click()
  print(view.text)
  view.find(.button, "clear").click()
  print(view.text)
}

/* log
add
clear
nothing
badge 0
badge 2
badge 4
add
clear
4 things
badge 4
badge 0
add
clear
nothing
badge 0
*/
"#,
    );
}

#[test]
fn keys_go_to_what_has_the_focus() {
    check(
        "focus",
        r#"
component App {
  state text = ""
  Column(on key(k) {
    print("column hears ${k.text}")
    return false
  }) {
    Box(id: "a", focusable: true, width: 50px, height: 50px, on focus => print("a focus"), on blur => print("a blur"), on key(k) {
      print("a hears ${k.text}")
      return k.named is .escape
    })
    TextInput(label: "Name", value: text, on change(v) { text = v; print("typed $v") })
    Box(id: "b", focusable: true, width: 50px, height: 50px, on focus => print("b focus"))
  }
}

test "focus" {
  let view = render App()
  view.by_id("a").focus()
  view.press(.escape)
  view.press(.enter)
  view.press(.tab)
  view.type("hi")
  view.press(.tab)
  print(view.text)
}

/* log
a focus
a hears 
a hears 
column hears 
a hears 
column hears 
a blur
column hears h
typed h
column hears i
typed hi
column hears 
b focus
hi
*/
"#,
    );
}

#[test]
fn waiting_for_no_time_ends_at_once() {
    check(
        "no_time",
        r#"
component Main {
  consume clock
  property time: Duration
  state answer = "none"
  Button(on click => ask()) { answer }
  async func ask() {
    await clock.sleep(time)
    answer = "done"
  }
}

test "no time" {
  for time in [0ms, 1ms] {
    let clock = TestClock()
    let view = render Main(time: time) with { clock }
    let usual = render Main(time: time)
    view.find(.button).click()
    usual.find(.button).click()
    print("$time ${view.text} ${usual.text}")
    clock.advance(1ms)
    print("later ${view.text} ${usual.text}")
  }
}

/* log
0ms done done
later done done
1ms none none
later done none
*/
"#,
    );
}

#[test]
fn focus_finds_the_control_in_a_component() {
    check(
        "focus_inside",
        r#"
component Field {
  property name: string
  Column(gap: 4px) {
    Text(name)
    TextInput(id: "input", label: name, value: "", on change(_) {})
  }
}
component Email {
  Field(name: "Email")
}
component App {
  consume focus
  Column {
    Field(name: "Name", autofocus: true)
    Email(id: "email")
    Column(id: "group") { Field(name: "Street") }
    Button(label: "email", on click => focus.to("email")) { "email" }
    Button(label: "group", on click => focus.to("group")) { "group" }
    Button(label: "other", on click => focus.to("input")) { "other" }
  }
}
func focused(view: TestView) -> string =
  ["Name", "Email", "Street"].filter(n => view.find(.text_field, n).focused).join(" ")

test "focus inside" {
  let view = render App()
  print(focused(view))
  view.find(.button, "email").click()
  print(focused(view))
  view.find(.button, "group").click()
  print(focused(view))
  // An `id` belongs to the component that writes it.
  view.find(.button, "other").click()
  print("nothing ${focused(view)}")
}

/* log
Name
Email
Street
nothing 
*/
"#,
    );
}

#[test]
fn long_lists_make_only_what_is_shown() {
    check(
        "lazy lists",
        r#"
component App {
  state count = 1000
  Column {
    Button(on click => count = 2) { "less" }
    Scroll(id: "list", height: 100px, width: 200px) {
      Column(lazy: true) {
        for i in 0..<count { Row(at: i) }
      }
    }
  }
}
component Row {
  property at: int
  state made = note(at)
  Text("row $at", height: 50px)
}
func note(at: int) -> int {
  if at > 20 && at < 790 { print("far: $at") }
  return at
}

test "lazy lists" {
  let view = render App()
  print("shown")
  view.by_id("list").scroll(Point(0px, 40000px))
  print(if view.text.contains("row 800") { "row 800" } else { "not there" })
  view.find(.button, "less").click()
  print(view.text)
}

/* log
shown
row 800
less
row 0
row 1
*/
"#,
    );
}

#[test]
fn a_list_can_be_mapped_a_few_at_a_time() {
    check(
        "map_async",
        r#"
component App {
  consume clock
  state sum = 0
  Column {
    Button(on click {
      let all = await [30, 10, 20, 5].map_async(async n => {
        print("$n starts")
        await clock.sleep(1ms * n)
        print("$n ends")
        return n * 2
      }, 2)
      print("all: ${all[0]} ${all[1]} ${all[2]} ${all[3]}")
    }) { "go" }
  }
}

test "map_async" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "go").click()
  clock.advance(100ms)
}

/* log
30 starts
10 starts
10 ends
20 starts
30 ends
5 starts
20 ends
5 ends
all: 60 20 40 10
*/
"#,
    );
}

/// Only the body of a test waits for its own `await`. The tasks that it has started go on when their time has come.
#[test]
fn tasks_of_a_test_go_on_with_its_clock() {
    check(
        "test_tasks",
        r#"
component App { "nothing" }

test "tasks" {
  let clock = TestClock()
  let all = spawn [10, 20].map_async(async n => {
    let inner = await [n].map_async(async m => {
      await clock.sleep(1ms * m)
      return m
    }, 1)
    print("${inner[0]} goes on")
    return n
  }, 2)
  clock.advance(10ms)
  print("10ms")
  clock.advance(10ms)
  print("20ms")
  let done = await all
  print("${done[0]} ${done[1]}")
  let _ = spawn [1].map_async(async n => {
    defer { print("the test ends") }
    await clock.sleep(1ms)
    return n
  }, 1)
}

/* log
10 goes on
10ms
20 goes on
20ms
10 20
the test ends
*/
"#,
    );
}

#[test]
fn layers_close_from_the_front_to_the_back() {
    check(
        "layers",
        r#"
component App {
  state open = 0
  Column(pad: 20px, gap: 10px) {
    Button(on click => open = 1) { "open" }
    if open > 0 {
      Layer(role: .dialog, label: "First", modal: true, anchor: .window, on dismiss { print("dismiss 1"); open = 0 }) {
        Column(pad: 10px, width: 200px) {
          Button(on click => open = 2) { "more" }
          Text("one", on appear => print("one is there"), on disappear => print("one is gone"))
          if open > 1 {
            Layer(role: .dialog, label: "Second", modal: true, anchor: .window, on dismiss { print("dismiss 2"); open = 1 }) {
              Text("two", on disappear => print("two is gone"))
            }
          }
        }
      }
    }
  }
}

test "layers" {
  let view = render App()
  view.find(.button, "open").click()
  // What is behind a modal layer can't be found.
  print("${view.find_all(.button).count} ${view.has(.button, "open")}")
  view.find(.button, "more").click()
  print(view.text)
  view.press(.escape)
  print(view.text)
  view.press(.escape)
  print(view.text)
  view.press(.escape)
}

/* log
one is there
1 false
two
dismiss 2
two is gone
more
one
dismiss 1
one is gone
open
*/
"#,
    );
}

#[test]
fn views_hear_of_their_size_and_of_what_the_pointer_does() {
    check(
        "events",
        r#"
component App {
  state width = 100px
  state open = true
  Column {
    Box(width: width, height: 40px, on resize(size) => print("resize ${(size.width / 1px).round()}"))
    Box(id: "hover", width: 50px, height: 50px, on hover(inside) => print("hover $inside"))
    Box(id: "drag", width: 50px, height: 50px, on drag(d) {
      if d.phase is .started { print("drag") }
      if d.phase is .ended { print("dropped after ${(d.offset.x / 1px).round()}") }
    })
    Button(on click => width = width * 2.0) { "wider" }
    Button(on click => open = !open) { "toggle" }
    if open { Text("text", on appear => print("appear"), on disappear => print("disappear")) }
    Scroll(id: "scroll", height: 100px, on scroll(at) {
      if at.offset.y > 0px { print("scroll ${(at.offset.y / 1px).round()}") }
    }) {
      Column { for i in numbers(0, 20) { Text("row $i", height: 30px) } }
    }
  }
}
func numbers(from: int, count: int) -> List<int> {
  var all: List<int> = []
  for i in 0..<count { all.push(from + i) }
  return all
}

test "events" {
  let view = render App()
  view.find(.button, "wider").click()
  view.by_id("hover").hover()
  view.by_id("drag").drag(Point(30px, 0px))
  view.find(.button, "toggle").click()
  view.find(.button, "toggle").click()
  view.by_id("scroll").scroll(Point(0px, 50px))
}

/* log
resize 100
appear
resize 200
hover true
hover false
drag
dropped after 30
disappear
appear
scroll 50
disappear
*/
"#,
    );
}

#[test]
fn services_are_mounted_without_a_view() {
    check(
        "services alone",
        r#"
service counter {
  state count: int = 0
  mount { print("mounted at $count"); count += 1 }
  func add() { count += 10 }
}

test "alone" {
  let clock = TestClock()
  counter.add()
  clock.advance(1ms)
  print("${counter.count}")
}

/* log
mounted at 10
11
*/
"#,
    );
}

#[test]
fn each_service_ends_in_a_turn_of_its_own() {
    check(
        "the end",
        r#"
service store {
  consume clock
  state left: int = 0
  watch left { print("left: $left") }
  mount {
    defer print("the store ends")
    await clock.sleep(100s)
  }
  func leave() { left += 1 }
}
service session {
  consume store
  consume clock
  state seconds: int = 0
  mount {
    defer store.leave()
    await clock.sleep(100s)
  }
}
component App {
  consume store
  consume session
  Text("${store.left} ${session.seconds}", on disappear => print("the view ends"))
}

test "end" {
  let view = render App()
  print(view.text)
}

/* log
0 0
the view ends
left: 1
the store ends
*/
"#,
    );
}

#[test]
fn a_load_has_the_inputs_that_its_text_names() {
    check(
        "inputs of a load",
        r#"
component App {
  state least = 2
  state n = 1
  computed next = n + 1
  async computed load = fetch()
  Column { }
  async func fetch() -> int {
    await work()
    return 1
  }
  /// The condition is never true, and is gone after optimizing. `next` is an input all the same, and `n` changes it.
  async func work() {
    n = 0
    if least > 2 { print("$next") }
    print("work")
  }
}

test "inputs of a load" {
  let view = render App()
}

/* log
work
work
*/
"#,
    );
}

#[test]
fn what_is_made_on_the_way_is_not_gone_through() {
    check(
        "made on the way",
        r#"
component App {
  state open = false
  Column {
    Button(on click => open = true) { "open" }
    if open { Inner() }
  }
}
/// Its child tells of itself while the views are made, after the `if` has been looked at. So that is for the next round, and there a load that
/// is due comes before the views.
component Inner {
  state n = 1
  async computed load = fetch(n)
  Column {
    if n == 1 { Child(name: "first", on told => n = 2) } else { Child(name: "second") }
  }
  async func fetch(n: int) -> int {
    print("load $n")
    return n
  }
}
component Child {
  property name: string
  event told?()
  async computed load = tell()
  Text(name)
  async func tell() -> int {
    print(name)
    told()
    return 1
  }
}
test "made on the way" {
  let view = render App()
  view.find(.button, "open").click()
}

/* log
load 1
first
load 2
second
*/
"#,
    );
}

#[test]
fn what_disappearing_changes_is_for_the_next_round() {
    check(
        "changed by disappear",
        r#"
component App {
  state open = true
  state n = 1
  state more = 0
  /// Has to be looked at after the click, and is the same.
  computed rest = (n + more) % 4
  watch n { print("n is $n") }
  Column {
    Button(on click { more = 4; open = false }) { "close" }
    if open { Text("first", on disappear => n = 0) }
    if rest > 0 { Text("second", on disappear => print("second goes")) }
  }
}

test "changed by disappear" {
  let view = render App()
  view.find(.button, "close").click()
}

/* log
n is 0
second goes
*/
"#,
    );
}

#[test]
fn a_branch_that_is_always_there_disappears_first() {
    check(
        "always there",
        r#"
component App {
  Column {
    if true { Text("a", on disappear => print("a")) }
    Text("b", on disappear => print("b"))
    if true { Text("c", on disappear => print("c")) }
  }
}

test "always there" {
  let view = render App()
  print(view.text)
}

/* log
a
b
c
c
a
b
*/
"#,
    );
}
