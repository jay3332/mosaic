//! `kernel`, `extern`, `platform`, `export`, `spec` and `budget`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "budget.form",
        "The budget can't be measured",
        "A budget compares one measure of the component with a constant: `budget self.update_time <= 2ms on .mid_android`. The measures are `self.update_time` and `self.memory`.",
        r#"
component Hello {
  Text("Hello")
  spec { budget self.width <= 200px }
}
"#,
        r#"
component Hello {
  Text("Hello")
  spec { budget self.update_time <= 2ms }
}
"#,
    ),
    error(
        "export.name",
        "Two exports get the same name",
        "Other languages write names in another way, and there these two become the same one. Rename one of them. In a web component, a property also can't have a name that every element has, such as `id`.",
        r#"
export component UrlField { Text("https://") }
export component URLField { Text("https://") }
"#,
        r#"
export component UrlField { Text("https://") }
export component UrlLine { Text("https://") }
"#,
    ),
    error(
        "export.service",
        "A part of another page has no address of its own",
        "What `mosaic build --lib --target web` makes is shown in the page of somebody else, which decides where its links go. Tell that page with an event what somebody has chosen.",
        r#"
import std.ui.{Button}

export component Shelf {
  consume router
  Button("Emma", on click => router.push("/books/emma"))
}
"#,
        r#"
import std.ui.{Button}

export component Shelf {
  event choose(book: string)
  Button("Emma", on click => choose("emma"))
}
"#,
    ),
    error(
        "export.type",
        "Other languages have nothing like this type",
        "The library is used from JavaScript or C, and a value of this type can't be passed there. Use numbers, texts, lists and structs in the properties and events of exported components.",
        r#"
export component Names {
  property names: List<string>
  property row: (string) -> View
  Column { for name in names { row(name) } }
}
"#,
        r#"
export component Names {
  property names: List<string>
  Column { for name in names { Text(name) } }
}
"#,
    ),
    error(
        "extern.callback_result",
        "This function can't give C anything",
        "While a call runs, C can ask a function of the program for a number, `bool`, `char` or a handle with `?`. A function that C keeps, or that an `async` call gets, is called at any time or on another thread, where the program can't answer. When the function stops, C gets a 0.",
        r#"
extern c "sorting.h" {
  func sort(items: List<int>, compare: (int, int) -> string)
}
"#,
        r#"
extern c "sorting.h" {
  func sort(items: List<int>, compare: (int, int) -> int)
}
"#,
    ),
    error(
        "extern.cancel",
        "This can't end a call",
        "After `cancel:` stands a function of the same block that takes the handle, and nothing else, and gives nothing. When nobody waits any more for a call that has the handle, it is called from another thread, so that the call ends soon. The program itself can't call it: cancel the task that waits.",
        r#"
extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" cancel: sqlite3_limit
  func sqlite3_limit(db: Database, id: int, value: int) -> int
}
"#,
        r#"
extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" cancel: sqlite3_interrupt
  func sqlite3_interrupt(db: Database)
}
"#,
    ),
    error(
        "extern.close",
        "This can't close the handle",
        "After `close:` stands a function of the same block that takes the handle and nothing else. It is called when nobody has the handle any more.",
        r#"
extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" close: sqlite3_limit
  func sqlite3_limit(db: Database, id: int, value: int) -> int
}
"#,
        r#"
extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" close: sqlite3_close
  func sqlite3_close(db: Database) -> int
}
"#,
    ),
    error(
        "extern.context",
        "Nobody knows whose function C calls",
        "C calls a function of the program with the `void *` that it got right behind the function, as the first or the last argument. A library without one can't say which function it means. A few lines of C in `sources` can add it.",
        r#"
extern c "stdlib.h" {
  func atexit(run: () -> void) -> int
}
"#,
        r#"
extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" close: sqlite3_close
  func sqlite3_close(db: Database) -> int
  func sqlite3_commit_hook(db: Database, keep on_commit: () -> void)
}
"#,
    ),
    error(
        "extern.count",
        "Nobody knows how many there are",
        "C gives `Bytes`, a list of numbers or a text without a zero at its end as an address, which doesn't say how many items are there. `count:` behind the type says it: with parameters, `out` values, whole numbers and functions of the block, read right after the call.",
        r#"
import std.binary.{Bytes}

extern c "pack.h" {
  func pack(data: Bytes, out size: int) -> Bytes
}
"#,
        r#"
import std.binary.{Bytes}

extern c "pack.h" {
  func pack(data: Bytes, out size: int) -> Bytes count: size
}
"#,
    ),
    error(
        "extern.free",
        "This doesn't free memory",
        "`free:` is for memory that C gives away. It names the function in C that gets the address when the program has copied what is there.",
        r#"
extern c "names.h" {
  func name(id: int) -> string free: "free(name)"
}
"#,
        r#"
extern c "names.h" {
  func name(id: int) -> string free: "free"
}
"#,
    ),
    error(
        "extern.keep",
        "C can't keep this",
        "`keep` stands in front of a text, `Bytes`, a list of numbers or a function that C goes on using after the call. The program holds it until the handle is closed that the call gives, or else the first one that it gets. A call without a handle doesn't say how long that is. Memory that is needed for ever can come from C, in `sources`.",
        r#"
extern c "words.h" {
  func use_words(keep words: string)
}
"#,
        r#"
extern c "words.h" {
  type Words = "words*" close: words_free
  func words_new(keep words: string) -> Words
  func words_free(words: Words)
}
"#,
    ),
    error(
        "extern.language",
        "The language isn't known",
        "Foreign code can be written in `c`, `js`, `rust`, `swift`, `kotlin` and `wasm`. Libraries in other languages mostly have an interface for C.",
        r#"
extern cobol "PAYROLL" {
  func wage(hours: int) -> int
}
"#,
        r#"
extern c "payroll.h" link "payroll" {
  func wage(hours: int) -> int
}
"#,
    ),
    error(
        "extern.library",
        "The library can't be found",
        "Neither the package nor the system has the library, or it doesn't have what is declared for it. `[link.name]` in `mosaic.toml` says in which folders headers and libraries are.",
        r#"
extern c "no_such_header.h" {
  pure func half(n: int) -> int
}

export func quarter(n: int) -> int = half(half(n))
"#,
        r#"
extern c "math.h" link "m" {
  pure func cbrt(x: float) -> float
}

export func side(volume: float) -> float = cbrt(volume)
"#,
    ),
    error(
        "extern.mismatch",
        "The declaration differs from the library",
        "The types of the parameters and of the result have to be the ones that the library uses. The message shows what the library says.",
        r#"
extern c "math.h" link "m" {
  pure func cbrt(x: int) -> float
}

export func side(volume: int) -> float = cbrt(volume)
"#,
        r#"
extern c "math.h" link "m" {
  pure func cbrt(x: float) -> float
}

export func side(volume: int) -> float = cbrt(float(volume))
"#,
    ),
    error(
        "extern.option",
        "The language doesn't have this option",
        "`link` is for C, `version` for packages of JavaScript, Rust, Swift and Kotlin, and `features` for Rust. `link` and `features` can stand there several times, `version` once.",
        r#"
extern js "marked" version "18" link "marked" {
  pure func parse(markdown: string) -> string
}
"#,
        r#"
extern js "marked" version "18" {
  pure func parse(markdown: string) -> string
}
"#,
    ),
    error(
        "extern.out",
        "`out` doesn't work here",
        "An `out` parameter is a place that a C function writes its result to. Other languages return what they have to say.",
        r#"
extern js "names" version "1" {
  func first(out name: string) -> int
}
"#,
        r#"
extern js "names" version "1" {
  func first() -> string
}
"#,
    ),
    error(
        "extern.target",
        "The library doesn't run on this target",
        "Every language runs on some targets only: C everywhere but on the web, Swift on Apple's systems, and Kotlin on Android. Ask `system.platform()` before the call, or take the target out of the `app`.",
        r#"
import std.ui.{Button}

extern swift "CoreHaptics" {
  func buzz()
}

component Buzzer { Button(on click => buzz()) { "Buzz" } }

app Buzz {
  targets { ios, web }
  window Main(title: "Buzz") { Buzzer() }
}
"#,
        r#"
import std.ui.{Button}

extern swift "CoreHaptics" {
  func buzz()
}

component Buzzer {
  consume system
  Button(on click => if system.platform() == "ios" { buzz() }) { "Buzz" }
}

app Buzz {
  targets { ios, web }
  window Main(title: "Buzz") { Buzzer() }
}
"#,
    ),
    error(
        "extern.type",
        "The language has nothing like this type",
        "Only types that the other language knows can be passed: numbers, `bool`, texts, and lists of numbers everywhere, and more in JavaScript and Rust. Pass the parts one by one, or a text.",
        r#"
extern c "words.h" link "words" {
  func count(words: Map<string, int>) -> int
}
"#,
        r#"
extern c "words.h" link "words" {
  func count(words: string) -> int
}
"#,
    ),
    error(
        "extern.version",
        "The version is missing",
        "Which version is used decides what the functions do. Write the one that you have tried: `version \"18\"`.",
        r#"
extern js "marked" {
  pure func parse(markdown: string) -> string
}
"#,
        r#"
extern js "marked" version "18" {
  pure func parse(markdown: string) -> string
}
"#,
    ),
    error(
        "kernel.itself",
        "The kernel calls itself",
        "All versions of a kernel are compared with its reference, so the reference has to say by itself what comes out. Use a loop, or put the part that calls itself into a function.",
        r#"
kernel product(n: int) -> int {
  reference = if n < 2 { 1 } else { n * product(n - 1) }
}
"#,
        r#"
kernel product(n: int) -> int {
  reference {
    var all = 1
    for i in 2..n { all *= i }
    return all
  }
}
"#,
    ),
    error(
        "kernel.keep",
        "The condition can't decide what to keep",
        "`keep if` compares what was measured, `self.speedup`, with constants: `keep if self.speedup >= 1.2x`.",
        r#"
kernel double(n: uint8) -> int {
  reference = int(n) * 2
  impl portable = int(n) + int(n)
  verify exhaustive
  keep if self.speedup
}
"#,
        r#"
kernel double(n: uint8) -> int {
  reference = int(n) * 2
  impl portable = int(n) + int(n)
  verify exhaustive
  keep if self.speedup >= 1.2x
}
"#,
    ),
    error(
        "kernel.lanes",
        "Lanes don't hold this type",
        "Code that works on many values at once knows `bool`, `uint8`, `int16`, `int` and `float32`. Use one of them, or write the faster version as `impl portable`.",
        r#"
kernel double(n: float) -> float {
  reference = n * 2.0
  impl simd = n.add(n)
  verify sampled(1000)
}
"#,
        r#"
kernel double(n: float32) -> float32 {
  reference = n * 2.0
  impl simd = n.add(n)
  verify sampled(1000)
}
"#,
    ),
    warning(
        "kernel.nothing_to_verify",
        "There is no other version to compare",
        "`verify` and `keep` are about the faster versions of a kernel, `impl …`, and this one has only its `reference`. Add a version, or remove the line.",
        r#"
kernel double(n: uint8) -> int {
  reference = int(n) * 2
  verify exhaustive
}
"#,
        r#"
kernel double(n: uint8) -> int {
  reference = int(n) * 2
}
"#,
    ),
    error(
        "kernel.over",
        "There are no many values",
        "`over` runs a kernel for every item of a list, so at least one argument is a list. For one set of values, call the kernel itself.",
        r#"
kernel double(n: int) -> int { reference = n * 2 }

func four() -> List<int> = double.over(2)
"#,
        r#"
kernel double(n: int) -> int { reference = n * 2 }

func four() -> List<int> = double.over([2])
"#,
    ),
    error(
        "kernel.refuted",
        "The versions give different results",
        "Every `impl` of a kernel gives the same as its `reference`, for all inputs. The message shows an input for which this one doesn't.",
        r#"
kernel half(n: uint8) -> int {
  reference = int(n) / 2
  impl portable = (int(n) + 1) >> 1
  verify exhaustive
}
"#,
        r#"
kernel half(n: uint8) -> int {
  reference = int(n) / 2
  impl portable = int(n) >> 1
  verify exhaustive
}
"#,
    ),
    error(
        "kernel.target",
        "There is no such kind of processor",
        "After `impl` stands `portable`, `simd`, `avx2`, `sse4`, `neon` or `wasm_simd`, with code of its own, or `gpu` without any: what a graphics card runs is made from the reference.",
        r#"
kernel double(n: int) -> int {
  reference = n * 2
  impl gpu = n + n
  verify solver
}
"#,
        r#"
kernel double(n: int) -> int {
  reference = n * 2
  impl gpu
}
"#,
    ),
    error(
        "kernel.too_many_inputs",
        "There are too many inputs to try them all",
        "`verify exhaustive` runs both versions for every input, which works for up to 32 bits together. Give the parameters smaller types or conditions, let the solver decide with `verify solver`, or try some of them with `verify sampled(10000)`.",
        r#"
kernel sum(a: int, b: int) -> int {
  reference = a.wrapping_add(b)
  impl portable = b.wrapping_add(a)
  verify exhaustive
}
"#,
        r#"
kernel sum(a: int, b: int) -> int {
  reference = a.wrapping_add(b)
  impl portable = b.wrapping_add(a)
  verify solver
}
"#,
    ),
    error(
        "kernel.type",
        "A kernel can't compute with this type",
        "Kernels take and give plain values. Functions, views and handles of foreign code have nothing that could be compared.",
        r#"
kernel apply(change: (int) -> int, n: int) -> int {
  reference = change(n)
}
"#,
        r#"
kernel apply(factor: int, n: int) -> int {
  reference = factor * n
}
"#,
    ),
    error(
        "kernel.unknown",
        "The solver doesn't know",
        "The solver found neither a proof that the versions agree nor an input for which they don't. Products of several inputs are often too hard. Give the inputs a smaller range, try them all with `verify exhaustive`, or some of them with `verify sampled(10000)`.",
        r#"
kernel product(a: int, b: int, c: int) -> int {
  reference = a.wrapping_mul(b).wrapping_mul(c)
  impl portable = a.wrapping_mul(b.wrapping_mul(c))
  verify solver
}
"#,
        r#"
kernel product(a: int, b: int, c: int) -> int {
  reference = a.wrapping_mul(b).wrapping_mul(c)
  impl portable = a.wrapping_mul(b.wrapping_mul(c))
  verify sampled(10000)
}
"#,
    ),
    error(
        "kernel.unverified",
        "Nothing says that the versions agree",
        "A kernel with an `impl` says how it is compared with the reference: `verify exhaustive` tries all inputs, `verify solver` proves it, and `verify sampled(10000)` tries some.",
        r#"
kernel double(n: uint8) -> int {
  reference = int(n) * 2
  impl portable = int(n) + int(n)
}
"#,
        r#"
kernel double(n: uint8) -> int {
  reference = int(n) * 2
  impl portable = int(n) + int(n)
  verify exhaustive
}
"#,
    ),
    error(
        "kernel.verify",
        "There is no such way to verify",
        "The ways are `verify exhaustive`, `verify solver` and `verify sampled(n)`, where `n` says how many inputs are tried. Behind it, `within 2` says how far numbers from a graphics card may be off.",
        r#"
kernel double(n: uint8) -> int {
  reference = int(n) * 2
  impl portable = int(n) + int(n)
  verify sampled(0)
}
"#,
        r#"
kernel double(n: uint8) -> int {
  reference = int(n) * 2
  impl portable = int(n) + int(n)
  verify sampled(100)
}
"#,
    ),
    error(
        "kernel.within",
        "Nothing says how far numbers from a graphics card may be off",
        "Graphics cards don't all round `float` and `float32` in the same way, so a kernel with `impl gpu` that computes with them says how many units in the last place of a `float32` a result may be off: `verify sampled(10000) within 2`. Whole numbers, `bool` and colors are the same on every card.",
        r#"
kernel light(red: float32, green: float32) -> float32 {
  reference = red * 0.3 + green * 0.7
  impl gpu
}
"#,
        r#"
kernel light(red: float32, green: float32) -> float32 {
  reference = red * 0.3 + green * 0.7
  impl gpu
  verify sampled(10000) within 2
}
"#,
    ),
    error(
        "platform.impl",
        "The target is unknown or there twice",
        "`impl` names a target, `web`, `macos`, `windows`, `linux`, `ios` or `android`, and the class for it. Each target has one.",
        r#"
platform Map {
  property zoom: float
  impl iphone "TripMaps.MapAdapter"
}
"#,
        r#"
platform Map {
  property zoom: float
  impl ios "TripMaps.MapAdapter"
}
"#,
    ),
    error(
        "platform.name",
        "The name is taken",
        "Every view already has arguments such as `width`, `color` and `label`, and Mosaic takes care of them for platform views too. A property and an event can't share a name either.",
        r#"
platform Map {
  property color: Color
  impl web "./map.js"
}
"#,
        r#"
platform Map {
  property route_color: Color
  impl web "./map.js"
}
"#,
    ),
    warning(
        "platform.target",
        "The view is empty on one of the targets",
        "The app is made for a target that the platform view has no `impl` for. There it is an empty box. Add one, or show something else there.",
        r#"
platform Map {
  property zoom: float
  impl web "./map.js"
}

app Trip {
  targets { web, ios }
  window Main(title: "Trip") { Map(zoom: 10.0, label: "Map") }
}
"#,
        r#"
platform Map {
  property zoom: float
  impl web "./map.js"
}

app Trip {
  targets { web }
  window Main(title: "Trip") { Map(zoom: 10.0, label: "Map") }
}
"#,
    ),
    error(
        "spec.contradiction",
        "Nothing fits all conditions",
        "The `given`s of the spec can't all hold at once, so there is nothing left to check, and every `assert` would pass. Correct one of them.",
        r#"
component Bar {
  Box(width: .fill, height: 8px)
  spec {
    given self.width >= 800px
    given self.width <= 400px
    assert self.height == 8px
  }
}
"#,
        r#"
component Bar {
  Box(width: .fill, height: 8px)
  spec {
    given self.width >= 400px
    given self.width <= 800px
    assert self.height == 8px
  }
}
"#,
    ),
    error(
        "spec.fact",
        "Nothing like this is known about the view",
        "Specs can ask for the place, size, text, role and other facts of views, and what can happen from a state. The message lists what there is.",
        r#"
component Bar {
  Box(width: .fill, height: 8px)
  spec { assert self.thickness == 8px }
}
"#,
        r#"
component Bar {
  Box(width: .fill, height: 8px)
  spec { assert self.height == 8px }
}
"#,
    ),
    error(
        "spec.given",
        "The component decides this itself",
        "`given` says what comes from outside: properties, contexts and the size of the component. States and what depends on them follow from what the component does, so they are asserted, not given.",
        r#"
import std.ui.{Button}

component Counter {
  state count = 0
  Button(on click => count += 1) { "$count" }
  spec {
    given count < 10
    assert self.controls.count == 1
  }
}
"#,
        r#"
import std.ui.{Button}

component Counter {
  property most: int
  state count = 0
  Button(on click => if count < most { count += 1 }) { "$count" }
  spec {
    given most < 10
    assert self.controls.count == 1
  }
}
"#,
    ),
    error(
        "spec.outside",
        "Only specs can ask this",
        "`self.children`, `self.texts` and other facts about the finished views are only known to a `spec`. The component itself knows its `self.width` and `self.height`.",
        r#"
component Bar {
  Row { Text("${self.children.count}") }
}
"#,
        r#"
component Bar {
  Row { Text("One") }
  spec { assert self.children.count == 1 }
}
"#,
    ),
    error(
        "spec.refuted",
        "The assertion is wrong",
        "There is an input for which the assertion doesn't hold. The message shows the smallest one that was found, with what goes wrong, and a change that was proved to help if there is one.",
        r#"
import std.ui.{Base}

component Pair {
  Row(gap: space.sm) { Box(width: 40px, height: 40px); Box(width: 40px, height: 40px) }
  spec {
    given self.width in 60px..400px
    assert forall v in self.children { v.right <= self.right }
  }
}
"#,
        r#"
import std.ui.{Base}

component Pair {
  Row(gap: space.sm) { Box(width: 40px, height: 40px); Box(width: 40px, height: 40px) }
  spec {
    given self.width in 100px..400px
    assert forall v in self.children { v.right <= self.right }
  }
}
"#,
    ),
    error(
        "spec.unknown",
        "The solver doesn't know",
        "The solver found neither a proof nor a counterexample. The message says what it couldn't decide. Narrow the inputs with `given`, or assert something simpler that is enough.",
        r#"
component Area {
  property a: int
  property b: int
  property c: int
  Box(width: .fill, height: 8px)
  spec {
    given a > 0 && b > 0 && c > 0
    given a < 1000 && b < 1000 && c < 1000
    assert a * a * a + b * b * b != c * c * c
  }
}
"#,
        r#"
component Area {
  property a: int
  property b: int
  Box(width: .fill, height: 8px)
  spec {
    given a > 0 && b > 0
    given a < 1000 && b < 1000
    assert a + b >= 2
  }
}
"#,
    ),
    error(
        "spec.weakened",
        "The spec promises less than before",
        "The spec was changed so that it no longer implies the old one. That can be right, but it is for a person to say: `mosaic approve` shows the difference and asks. The message lists what no longer follows.",
        r#"
component Bar {
  Box(width: .fill, height: 8px)
  // Before, this was `>= 8px`.
  spec { assert self.height >= 4px }
}
"#,
        r#"
component Bar {
  Box(width: .fill, height: 8px)
  spec { assert self.height >= 8px }
}
"#,
    ),
    error(
        "spec.which_state",
        "It isn't clear which state is meant",
        "`s is .paid` asks the one state of the component whose type has this case. Here several have it, or none. The message lists them. Give the cases different names, or put what belongs together into one state.",
        r#"
import std.ui.{Button}

enum Step { case open, case done }

component Two {
  state first: Step = .open
  state second: Step = .open
  Column {
    Button(on click => first = .done) { "First" }
    Button(on click => second = .done) { "Second" }
  }
  spec { assert forall s in self.states { s.reaches(.done) } }
}
"#,
        r#"
import std.ui.{Button}

enum Step { case open, case done }

component One {
  state first: Step = .open
  Button(on click => first = .done) { "First" }
  spec { assert forall s in self.states { s.reaches(.done) } }
}
"#,
    ),
];
