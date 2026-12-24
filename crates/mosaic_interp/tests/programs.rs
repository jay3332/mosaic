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
