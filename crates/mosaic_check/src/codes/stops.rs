//! With what a running program stops. The checker can't know these, so tests run the examples: see `explain.rs` in `mosaic_tools`.

use super::{Entry, error};

pub(super) const ENTRIES: &[Entry] = &[
    error(
        "extern.argument",
        "A value that foreign code can't take",
        "A string for a function of C ends at its first U+0000, so one with such a character in it would arrive cut off. And a list can have more items than the type of the count in the header of the library can say. Take the character out, or give the function a list of bytes with its count.",
        r#"
extern c "names.h" {
  func greet(name: string)
}
test "a name with a zero" {
  greet("Ada\u{0}Lovelace")
}
"#,
        r#"
extern c "names.h" {
  func greet(name: string)
}
test "a name without a zero" {
  greet("Ada\u{0}Lovelace".replace("\u{0}", with: " "))
}
"#,
    ),
    error(
        "extern.callback",
        "Foreign code calls a function too late",
        "A function that gives a result can only be called while the call that got it is still running, and on the same thread: the program can't answer in the middle of something else. A function without a result can be called at any time and from any thread. Its call waits until the program has time for it. C can only do that with a function that has `keep` in front of it, until the handle is closed that the call gave.",
        r#"
extern js "./timer.js" {
  func every_second(ask: () -> bool)
}
component Clock {
  mount { every_second(() => true) }
  Text("tick")
}
"#,
        r#"
extern js "./timer.js" {
  func every_second(tell: () -> void)
}
component Clock {
  state ticks = 0
  mount { every_second(() => { ticks += 1 }) }
  Text("$ticks")
}
"#,
    ),
    error(
        "extern.closed",
        "Something foreign is used after it was closed",
        "What a function after `close:` has closed is gone. No function of the library can have it any more, and it doesn't have to be closed either: this happens by itself when nothing has it any more. To close something at a definite moment, write `defer` directly after the line that opens it. Then it is closed at the end of the block, however that is left.",
        r#"
extern c "mail.h" {
  type Database = "mail_db*" close: mail_close
  func mail_open(path: string) -> Database
  func mail_count(db: Database) -> int
  func mail_close(db: Database)
}
func count() -> int needs {} {
  let db = mail_open("mail.db")
  mail_close(db)
  return mail_count(db)
}
"#,
        r#"
extern c "mail.h" {
  type Database = "mail_db*" close: mail_close
  func mail_open(path: string) -> Database
  func mail_count(db: Database) -> int
  func mail_close(db: Database)
}
func count() -> int needs {} {
  let db = mail_open("mail.db")
  defer mail_close(db)
  return mail_count(db)
}
"#,
    ),
    error(
        "extern.failed",
        "A foreign function failed",
        "It threw an exception, panicked, or its promise was rejected, and its type doesn't say that this can happen. Declare the result as `Result<T, string>`: then the call gives `.error(message)`, and the program can say something better.",
        r#"
extern js "./parse.js" {
  func parse(text: string) -> int
}
func size(text: string) -> int needs {} = parse(text)
"#,
        r#"
extern js "./parse.js" {
  func parse(text: string) -> Result<int, string>
}
func size(text: string) -> int needs {} = parse(text).value ?? 0
"#,
    ),
    error(
        "extern.result",
        "Foreign code gives something else than it says",
        "The message has the function, the type and the value. Either the declaration in the `extern` block is wrong, or the function sometimes gives something else, such as `undefined` for nothing. Declare what it really gives: `int?` if there can be nothing, `float` for a number with a fraction.",
        r#"
extern js "./find.js" {
  func place(text: string) -> int
}
"#,
        r#"
extern js "./find.js" {
  func place(text: string) -> int?
}
"#,
    ),
    error(
        "float.digits",
        "`fixed` can't write so many decimals",
        "It writes 0 to 100 decimals. A number of them that is computed can be outside of that, so keep it inside with `clamp`.",
        r#"
func shown(price: float, decimals: int) -> string = price.fixed(decimals)
test "a price" {
  expect shown(2.5, -1) == "2"
}
"#,
        r#"
func shown(price: float, decimals: int) -> string = price.fixed(decimals.clamp(0, 100))
test "a price" {
  expect shown(2.5, 1) == "2.5"
}
"#,
    ),
    error(
        "float.to_int",
        "This number has no `int`",
        "`round`, `floor`, `ceil` and `truncate` give an `int`, and there is none for NaN, for infinity and for numbers beyond 2,147,483,647. Most often something was divided by 0: `0.0 / 0.0` is NaN. Look for that before, or keep the number inside of what makes sense with `clamp`.",
        r#"
func percent(done: float, all: float) -> int = (done / all * 100.0).round()
test "nothing to do" {
  expect percent(0.0, 0.0) == 100
}
"#,
        r#"
func percent(done: float, all: float) -> int = if all == 0.0 { 100 } else { (done / all * 100.0).round() }
test "nothing to do" {
  expect percent(0.0, 0.0) == 100
}
"#,
    ),
    error(
        "gpu.too_long",
        "A pixel takes too long",
        "The loops of one `pixel` may take 65,536 rounds together. A graphics card that is busy for seconds makes everything on the screen stand still, so such a pixel is shown as `#ff00ff`, and this message says where it was. Take fewer rounds, or do what is the same for all pixels once before, and give the result as an argument.",
        r#"
import std.drawing.{Point, Size}
import std.style.{rgb}

draw Rays(turn: float) {
  func pixel(at: Point, size: Size) -> Color {
    var sum = 0.0
    for i in 0..<100_000 { sum += (at.x / 1px * float(i) + turn).sin() }
    return rgb(51, 102, 255, alpha: sum.clamp(0.0, 1.0) * 100%)
  }
}
"#,
        r#"
import std.drawing.{Point, Size}
import std.style.{rgb}

draw Rays(turn: float) {
  func pixel(at: Point, size: Size) -> Color {
    var sum = 0.0
    for i in 0..<100 { sum += (at.x / 1px * float(i) + turn).sin() }
    return rgb(51, 102, 255, alpha: sum.clamp(0.0, 1.0) * 100%)
  }
}
"#,
    ),
    error(
        "int.divide_by_zero",
        "A whole number is divided by 0",
        "There is no `int` that could be the result of `/` or `%` then. Ask whether there is something to divide by first. A `float` can be divided by 0, and gives infinity or NaN.",
        r#"
func each(total: int, people: int) -> int = total / people
test "nobody is there" {
  expect each(12, 0) == 0
}
"#,
        r#"
func each(total: int, people: int) -> int = if people == 0 { 0 } else { total / people }
test "nobody is there" {
  expect each(12, 0) == 0
}
"#,
    ),
    error(
        "int.overflow",
        "The result is too large for its type",
        "An `int` goes from -2,147,483,648 to 2,147,483,647, and smaller types end sooner: a `uint8` at 255, and it has nothing below 0. A result outside of that would be a wrong number, so the program stops. Compute with `int64`, which goes up to 9 × 10^18, or with `float`. Or say what should happen at the end: `saturating_add` stays there, and `wrapping_add` goes on at the other end.",
        r#"
func brighter(value: uint8) -> uint8 = value + 10
test "nearly white" {
  expect brighter(250) == 255
}
"#,
        r#"
func brighter(value: uint8) -> uint8 = value.saturating_add(10)
test "nearly white" {
  expect brighter(250) == 255
}
"#,
    ),
    error(
        "int.shift",
        "There aren't so many bits to shift",
        "`<<` and `>>` take a number of bits from 0 to one less than the type has: to 31 for an `int`, to 7 for a `uint8`.",
        r#"
func flag(place: int) -> int = 1 << place
test "the last one" {
  expect flag(32) == 0
}
"#,
        r#"
func flag(place: int) -> int = if place in 0..<32 { 1 << place } else { 0 }
test "the last one" {
  expect flag(32) == 0
}
"#,
    ),
    error(
        "kernel.counts",
        "The lists for a kernel have different counts",
        "`over` runs the kernel once for each place, and takes the item there from every list. So all lists need the same number of items.",
        r#"
kernel mix(a: uint8, b: uint8) -> uint8 {
  reference = uint8.clamped((int(a) + int(b)) / 2)
}
test "two pictures" {
  expect mix.over([0, 100], [20]) == [10]
}
"#,
        r#"
kernel mix(a: uint8, b: uint8) -> uint8 {
  reference = uint8.clamped((int(a) + int(b)) / 2)
}
test "two pictures" {
  expect mix.over([0, 100], [20, 200]) == [10, 150]
}
"#,
    ),
    error(
        "list.index",
        "The list has no such place",
        "The places of a list go from 0 to `count - 1`, so an empty list has none. `list.get(i)` gives an optional and never stops, and so do `first` and `last`. `insert` may also have the place `count`, which is the end.",
        r#"
func winner(names: List<string>) -> string = names[0]
test "nobody took part" {
  expect winner([]) == "nobody"
}
"#,
        r#"
func winner(names: List<string>) -> string = names.first ?? "nobody"
test "nobody took part" {
  expect winner([]) == "nobody"
}
"#,
    ),
    error(
        "list.too_long",
        "A list or a text would get too long",
        "A list, a map and a text have at most 2,147,483,647 items or characters. Nearly always, the count comes from outside and is wrong, or something is doubled again and again. Look at the count before it is used.",
        r#"
func indented(text: string, by: int) -> string = text.replace("\n", with: "\n${" ".repeated(by)}")
test "a wrong number" {
  expect indented("\n".repeated(100_000), by: 100_000).starts_with("\n ")
}
"#,
        r#"
func indented(text: string, by: int) -> string = text.replace("\n", with: "\n${" ".repeated(by.clamp(0, 40))}")
test "a wrong number" {
  expect indented("\n".repeated(100_000), by: 100_000).starts_with("\n ")
}
"#,
    ),
    error(
        "program.interrupted",
        "The test doesn't end, or needs far too long",
        "A test can make 500 million calls and rounds of loops, and is stopped after that. Most often a loop doesn't end, because nothing in it changes what its condition asks for. The first one here stays at 0 when it begins there. If there really is that much to do, let the test do it with less.",
        r#"
func steps(from: int) -> int {
  var n = from
  var count = 0
  while n != 1 {
    n = if n % 2 == 0 { n / 2 } else { n * 3 + 1 }
    count += 1
  }
  return count
}
"#,
        r#"
func steps(from: int) -> int {
  var n = from
  var count = 0
  while n > 1 {
    n = if n % 2 == 0 { n / 2 } else { n * 3 + 1 }
    count += 1
  }
  return count
}
"#,
    ),
    error(
        "program.out_of_memory",
        "There is no memory left",
        "The program holds more than it may use. Look for a list or a map that only grows, such as one that remembers all that ever came, and take out what is old.",
        r#"
service log {
  state lines: List<string> = []
  func add(line: string) { lines.push(line) }
}
"#,
        r#"
service log {
  state lines: List<string> = []
  func add(line: string) {
    lines.push(line)
    if lines.count > 10_000 { lines.remove(at: 0) }
  }
}
"#,
    ),
    error(
        "program.panic",
        "The program says itself that it can't go on",
        "Somebody wrote `panic(message)` here, for something that should never happen, and it did. The message is theirs. If it can happen after all, let the function give an optional or a `Result`, so that whoever calls it has to say what comes then.",
        r#"
func days(month: int) -> int = match month {
  case 2 => 28
  case 4 | 6 | 9 | 11 => 30
  case 1..12 => 31
  case _ => panic("there is no month $month")
}
test "a wrong month" {
  expect days(13) == 0
}
"#,
        r#"
func days(month: int) -> int? = match month {
  case 2 => 28
  case 4 | 6 | 9 | 11 => 30
  case 1..12 => 31
  case _ => none
}
test "a wrong month" {
  expect days(13) == none
}
"#,
    ),
    error(
        "program.too_deep",
        "Too many calls are inside of each other",
        "A function calls itself, directly or through others, and doesn't come to an end, or only after tens of thousands of calls. See that each call has less to do than the one before and that the last case comes. For something long, a loop needs no calls. JSON that is nested too deep stops with this code, too.",
        r#"
func sum(to: int) -> int = if to == 0 { 0 } else { to + sum(to - 1) }
test "a negative number" {
  expect sum(-1) == 0
}
"#,
        r#"
func sum(to: int) -> int = if to <= 0 { 0 } else { to + sum(to - 1) }
test "a negative number" {
  expect sum(-1) == 0
}
"#,
    ),
    error(
        "program.unsupported",
        "This can't be done here",
        "Only the block of a test can advance its clock, or do something with a view that it has rendered. A handler that it gives to `render` runs in the middle of a turn, and nothing else can begin there. Let the next line of the test do it. Outside of tests, this code means that whatever runs the program can't do something, such as calling a library that isn't there.",
        r#"
import std.test.{TestClock}
import std.ui.{Button}

component Door {
  event opened()
  Button("Open", on click => opened())
}
test "the time after opening" {
  let clock = TestClock()
  let view = render Door(on opened => clock.advance(1s)) with { clock }
  view.find(.button, "Open").click()
}
"#,
        r#"
import std.test.{TestClock}
import std.ui.{Button}

component Door {
  event opened()
  Button("Open", on click => opened())
}
test "the time after opening" {
  let clock = TestClock()
  let view = render Door() with { clock }
  view.find(.button, "Open").click()
  clock.advance(1s)
  expect view.events == [.opened]
}
"#,
    ),
    error(
        "test.expect",
        "An `expect` isn't true",
        "The message shows both sides. Either the program is wrong, or the test asks for something else than it should.",
        r#"
func shout(text: string) -> string = text.upper()
test "a shout" {
  expect shout("hey") == "HEY!"
}
"#,
        r#"
func shout(text: string) -> string = "${text.upper()}!"
test "a shout" {
  expect shout("hey") == "HEY!"
}
"#,
    ),
    error(
        "test.gone",
        "Nobody could use this view",
        "It was found, and then it was removed, or a `layout` hides it, or it is behind another view, or outside of the window without a `Scroll` that could show it. A test can only do what a person can. Look for a view again after something has changed, instead of keeping the old one.",
        r#"
import std.ui.{Button}

component Note {
  state is_open = true
  if is_open { Button(on click => is_open = false) { "Close" } } else { "Closed" }
}
test "closing" {
  let view = render Note()
  let close = view.find(.button, "Close")
  close.click()
  close.click()
}
"#,
        r#"
import std.ui.{Button}

component Note {
  state is_open = true
  if is_open { Button(on click => is_open = false) { "Close" } } else { "Closed" }
}
test "closing" {
  let view = render Note()
  view.find(.button, "Close").click()
  expect !view.has(.button, "Close") && view.text == "Closed"
}
"#,
    ),
    error(
        "test.not_found",
        "The test finds no such view, or several",
        "The message lists the views that are there, with their roles and names. The name is the `label`, or the text inside. If several have the same, look inside of the right one first: `view.find(.dialog).find(.button, \"OK\")`. `has` asks without stopping.",
        r#"
import std.ui.{Button}

component Bar { Button(on click => print("saved")) { "Save" } }
test "saving" {
  let view = render Bar()
  view.find(.button, "Store").click()
}
"#,
        r#"
import std.ui.{Button}

component Bar { Button(on click => print("saved")) { "Save" } }
test "saving" {
  let view = render Bar()
  view.find(.button, "Save").click()
}
"#,
    ),
    error(
        "test.outside",
        "A test doesn't reach the outside",
        "Tests give the same result everywhere, so they have no network, no files and no other programs. Give the component a service that answers what the test needs: `render Weather() with { http }`.",
        r#"
async func rain() -> string needs { http } = (await http.get("https://example.org/rain")).value?.body ?? "no answer"
component Weather {
  consume http
  state text = "…"
  mount { text = await rain() }
  Text(text)
}
test "the weather" {
  let view = render Weather()
  expect view.text == "rain"
}
"#,
        r#"
import std.http.{HttpError, Request, Response}

service Rain for http {
  async func send(request: Request) -> Result<Response, HttpError> = .ok(Response(status: 200, headers: [:], body: "rain"))
}
async func rain() -> string needs { http } = (await http.get("https://example.org/rain")).value?.body ?? "no answer"
component Weather {
  consume http
  state text = "…"
  mount { text = await rain() }
  Text(text)
}
test "the weather" {
  let http = Rain()
  let view = render Weather() with { http }
  expect view.text == "rain"
}
"#,
    ),
    error(
        "test.waits",
        "The test waits for something that never comes",
        "Nothing that is left to do would let it go on. Most often it waits for the time: the clock of a test stands still until `clock.advance(…)` moves it. So start what waits with `spawn`, move the clock, and then wait for the end.",
        r#"
import std.test.{TestClock}

test "in a second" {
  let clock = TestClock()
  let start = clock.now()
  await clock.sleep(1s)
  expect clock.now() == start + 1s
}
"#,
        r#"
import std.test.{TestClock}

test "in a second" {
  let clock = TestClock()
  let start = clock.now()
  let done = spawn clock.sleep(1s)
  clock.advance(1s)
  await done
  expect clock.now() == start + 1s
}
"#,
    ),
    error(
        "text.unmeasured",
        "Nothing here knows how large a text is",
        "How large a text is depends on its font, and in JavaScript only a browser can measure with it. A program without a page, such as one that `node` runs, has none. Call `measure` where something is shown: in a view, in a handler, or in a `computed`. A `test` can call it everywhere, because `mosaic test` has its own fonts.",
        r#"
func main() { print("${Font().measure("Total").width}") }
"#,
        r#"
component App { Text("${Font().measure("Total").width}") }
"#,
    ),
    error(
        "turn.endless",
        "The program never comes to rest",
        "A change starts something that makes the next change, and so on. After 100 rounds the program stops instead of standing still. Usually a `watch` changes what it watches, or two of them change what the other one watches. What follows from something else is a `computed`, which needs no `watch`. Or change it only if it isn't right yet. A handler for `resize` that changes the size of its own view does the same.",
        r#"
import std.ui.{Button}

component Range {
  state low = 1
  state high = 5
  watch low { high = low + 5 }
  watch high { low = high - 4 }
  Button(on click => low += 1) { "$low to $high" }
}
test "one more" {
  let view = render Range()
  view.find(.button).click()
  expect view.text == "2 to 6"
}
"#,
        r#"
import std.ui.{Button}

component Range {
  state low = 1
  computed high = low + 4
  Button(on click => low += 1) { "$low to $high" }
}
test "one more" {
  let view = render Range()
  view.find(.button).click()
  expect view.text == "2 to 6"
}
"#,
    ),
];
