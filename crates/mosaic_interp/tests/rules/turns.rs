//! The rules of chapters 13 to 15 of the specification, each in a program that prints what it depends on. The expected prints were derived
//! from the text, not from what the interpreter does.

use crate::common::check;

#[test]
fn watches_run_in_order_and_again() {
    check(
        "watches",
        r#"
component App {
  state a = 0
  state b = 0
  state c = 0
  watch b { print("first sees b $b") }
  watch a { print("a is $a"); b = a * 10 }
  watch b { print("second sees b $b") }
  watch c { print("c is $c") }
  watch c > 0 { print("more than 0: ${c > 0}"); if c > 0 { c = 5 } }
  Column {
    Button(on click => a = 1) { "a" }
    Button(on click { c = 5; c = 0 }) { "back" }
    Button(on click => c = 1) { "c" }
    Button(on click => c = 0) { "zero" }
  }
}

test "watches" {
  let view = render App()
  view.find(.button, "a").click()
  print("--")
  view.find(.button, "back").click()
  print("--")
  view.find(.button, "c").click()
  print("--")
  view.find(.button, "zero").click()
}

/* log
a is 1
second sees b 10
first sees b 10
--
--
c is 1
more than 0: true
c is 5
--
c is 0
more than 0: false
*/
import std.ui.{Button}
"#,
    );
}

#[test]
fn a_watch_remembers_its_value_before_it_cancels() {
    check(
        "watch and cancel",
        r#"
component App {
  consume clock
  state n = 0
  watch n {
    let seen = n
    print("run $seen")
    defer ended(seen)
    await clock.sleep(1s)
    print("done $seen")
  }
  func ended(seen: int) {
    print("end $seen")
    if seen == 1 { n = 7 }
  }
  Button(on click => n += 1) { "add" }
}

test "watch and cancel" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "add").click()
  print("--")
  view.find(.button, "add").click()
  print("--")
  clock.advance(1s)
}

/* log
run 1
--
end 1
run 7
end 7
run 7
--
done 7
end 7
*/
import std.test.{TestClock}
import std.ui.{Button}
"#,
    );
}

#[test]
fn removing_goes_from_the_last_to_the_first() {
    check(
        "removing",
        r#"
component App {
  state open = true
  Column {
    Button(on click => open = false) { "close" }
    if open { Outer(on gone => print("nobody hears this")) }
  }
}
component Outer {
  event gone()
  consume clock
  state n = 0
  mount {
    defer print("the first mount ends with $n")
    await clock.sleep(1s)
  }
  mount {
    defer print("kept 1")
    defer print("kept 2")
    defer gone()
  }
  mount {
    spawn long("a")
    spawn long("b")
  }
  async func long(name: string) {
    defer print("$name is cancelled")
    defer n += 1
    await clock.sleep(5s)
    print("never")
  }
  Column(on disappear => print("the column disappears")) {
    Inner(name: "one")
    Inner(name: "two")
    Text("x", on disappear => print("the text disappears"))
  }
}
component Inner {
  property name: string
  mount { defer print("$name is gone") }
  Text(name, on disappear => print("$name disappears"))
}

test "removing" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "close").click()
  clock.advance(10s)
  print(view.text)
}

/* log
two disappears
two is gone
one disappears
one is gone
b is cancelled
a is cancelled
the first mount ends with 2
the text disappears
the column disappears
kept 2
kept 1
close
*/
import std.test.{TestClock}
import std.ui.{Button}
"#,
    );
}

#[test]
fn what_an_update_changes_behind_itself_waits_for_the_next_round() {
    check(
        "later",
        r#"
component Later {
  state open = true
  state n = 0
  Column {
    Button(on click => open = false) { "close" }
    if open { Text("old", on disappear => n = 1) }
    if n > 0 { Panel(name: "first") }
    if !open { Panel(name: "second") }
  }
}
component Panel {
  property name: string
  async computed content = load()
  Text("$name ${content is .loading}")
  async func load() -> int {
    print("load $name")
    return 0
  }
}

test "later" {
  let view = render Later()
  view.find(.button, "close").click()
  print(view.text)
}

/* log
load second
load first
close
first false
second false
*/
import std.ui.{Button}
"#,
    );
}

#[test]
fn a_piece_that_ran_before_a_change_runs_in_the_next_round() {
    check(
        "again",
        r#"
component App {
  state n = 0
  Column {
    Text("before $n")
    Child(on hello(more) => n += more)
    Text("after $n")
    Button(on click => n = 10) { "ten" }
    Other(n: n, on hello(more) => n += more)
  }
}
component Child {
  event hello(n: int)
  async computed x = go()
  async func go() -> int {
    hello(1)
    return 1
  }
  Text("child ${x.value ?? 0}")
}
component Other {
  event hello(n: int)
  property n: int
  watch n { if n == 10 { hello(5) }; print("other sees $n") }
  Text("other $n")
}

test "again" {
  let view = render App()
  print(view.text)
  view.find(.button, "ten").click()
  print(view.text)
}

/* log
other sees 1
before 1
child 1
after 1
ten
other 1
other sees 10
other sees 15
before 15
child 1
after 15
ten
other 15
*/
import std.ui.{Button}
"#,
    );
}

#[test]
fn keys_that_are_equal_go_by_their_order() {
    check(
        "equal keys",
        r#"
component App {
  state items = [("a", 1), ("b", 2), ("a", 3)]
  Column {
    Button(on click => items = [("a", 3), ("c", 4), ("a", 1)]) { "one" }
    Button(on click => items = [("a", 1), ("a", 2), ("a", 3), ("a", 4)]) { "two" }
    Button(on click => items = [("b", 1), ("a", 2)]) { "three" }
    for (name, label) in items key name { Item(name: name, label: label) }
  }
}
component Item {
  property name: string
  property label: int
  state born = label
  watch label { print("$name$born is $label now") }
  mount { defer print("$name$born goes"); print("$name$born comes") }
  "$name$born: $label"
}

test "equal keys" {
  let view = render App()
  print("--")
  view.find(.button, "one").click()
  print("--")
  view.find(.button, "two").click()
  print("--")
  view.find(.button, "three").click()
  print("--")
}

/* log
a1 comes
b2 comes
a3 comes
--
b2 goes
a1 is 3 now
a3 is 1 now
c4 comes
--
c4 goes
a1 is 1 now
a3 is 2 now
a3 comes
a4 comes
--
a4 goes
a3 goes
a3 goes
a1 is 2 now
b1 comes
--
a1 goes
b1 goes
*/
import std.ui.{Button}
"#,
    );
}

#[test]
fn a_slot_shown_twice_is_two_instances() {
    check(
        "two slots",
        r#"
component App {
  state n = 0
  state shown = true
  Column {
    Button(on click => n += 1) { "add" }
    Button(on click => shown = !shown) { "toggle" }
    Twice {
      Counter(n: n)
      if shown { Text("shown $n") }
    }
  }
}
component Twice {
  property children: View
  state flipped = false
  Column {
    Button(on click => flipped = !flipped) { "flip" }
    if flipped { Row { children } } else { Column { children } }
    children
  }
}
component Counter {
  property n: int
  state own = n
  mount { defer print("gone $own"); print("made $own") }
  watch n { print("$own sees $n") }
  "n $n own $own"
}

test "two slots" {
  let view = render App()
  view.find(.button, "add").click()
  view.find(.button, "flip").click()
  print(view.text)
  view.find(.button, "toggle").click()
  view.find(.button, "add").click()
  print(view.text)
}

/* log
made 0
made 0
0 sees 1
0 sees 1
gone 0
made 1
add
toggle
flip
n 1 own 1 shown 1
n 1 own 0
shown 1
1 sees 2
0 sees 2
add
toggle
flip
n 2 own 1
n 2 own 0
gone 0
gone 1
*/
import std.ui.{Button}
"#,
    );
}

#[test]
fn mounts_come_before_what_they_cause() {
    check(
        "mounts",
        r#"
component App {
  state n = 0
  watch n { print("app sees $n") }
  mount { print("app mounts"); n += 1 }
  mount { print("app mounts again"); n += 1 }
  Column(on appear => print("column appears")) {
    Child(name: "a", n: n, on up => n += 10)
    if n > 0 { Child(name: "b", n: n, on up => print("up with $n")) }
  }
}
component Child {
  property name: string
  property n: int
  event up()
  mount { print("$name mounts with $n"); up() }
  watch n { print("$name sees $n") }
  Text(name, on appear => print("$name appears"))
}

test "mounts" {
  let view = render App()
  print("--")
}

/* log
app mounts
app mounts again
column appears
a mounts with 0
a appears
app sees 12
a sees 12
b mounts with 12
up with 12
b appears
--
*/
"#,
    );
}

/// Something that is assigned again, or put together from the same parts, isn't a change, so nothing is worked out again. What has a function in
/// it is never identical to anything, not even to itself.
#[test]
fn the_same_again_is_no_change() {
    check(
        "the same again",
        r#"
struct Pair {
  n: int
  list: List<int>
}
struct Action {
  name: string
  run: (int) -> int
}
func slow(list: List<int>) -> int {
  print("worked out")
  return list.count
}
component App {
  state pair = Pair(n: 1, list: [1, 2])
  state action = Action(name: "a", run: n => n + 1)
  state numbers: List<float> = [0.0]
  computed large: int = slow(pair.list)
  watch action { print("another action") }
  watch pair { print("another pair") }
  watch numbers { print("other numbers") }
  Column {
    Button(on click => pair = pair) { "same" }
    Button(on click => pair = Pair(n: 1, list: pair.list)) { "new" }
    Button(on click => pair = Pair(n: 1, list: [1, 2])) { "equal" }
    Button(on click => pair = Pair(n: 1, list: [1, 3])) { "other" }
    Button(on click => action = action) { "action" }
    Button(on click => numbers = [-0.0]) { "zero" }
    Button(on click { let nan = 0.0 / 0.0; numbers = [nan]; print("${numbers == numbers}") }) { "nan" }
    Text("$large")
  }
}

test "the same again" {
  let view = render App()
  print("same")
  view.find(.button, "same").click()
  print("new")
  view.find(.button, "new").click()
  print("equal")
  view.find(.button, "equal").click()
  print("other")
  view.find(.button, "other").click()
  print("action")
  view.find(.button, "action").click()
  print("zero")
  view.find(.button, "zero").click()
  print("nan")
  view.find(.button, "nan").click()
  view.find(.button, "nan").click()
}

/* log
worked out
same
new
equal
worked out
other
another pair
worked out
action
another action
zero
other numbers
nan
false
other numbers
false
*/
import std.ui.{Button}
"#,
    );
}
