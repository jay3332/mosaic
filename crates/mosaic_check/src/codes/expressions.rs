//! `const`, `map`, `call`, `try`, `match` and `lambda`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "call.arguments",
        "An argument is missing or one too many",
        "Every parameter without a default needs a value, and none gets two. Arguments without names go to the parameters in their order. If a type has two functions with the same name that only a label tells apart, such as `to(x: int)` and `to(y: int)`, every call needs the label.",
        r#"
func area(width: px, height: px) -> float = (width / 1px) * (height / 1px)
func square() -> float = area(10px)
"#,
        r#"
func area(width: px, height: px) -> float = (width / 1px) * (height / 1px)
func square() -> float = area(10px, 10px)
"#,
    ),
    error(
        "call.default",
        "A default can't use the other parameters",
        "A default is found out before the call, from constants and functions of the module. Make the parameter optional, and choose the value in the function.",
        r#"
import std.drawing.{Size}

func box(width: px, height: px = width) -> Size = Size(width, height)
"#,
        r#"
import std.drawing.{Size}

func box(width: px, height: px? = none) -> Size = Size(width, height ?? width)
"#,
    ),
    error(
        "call.not_callable",
        "This can't be called",
        "`( )` calls a function or a case of an enum, or makes a value of a struct or a view of a component. Computed values and fields are read without them.",
        r#"
func total(names: List<string>) -> int = names.count()
"#,
        r#"
func total(names: List<string>) -> int = names.count
"#,
    ),
    error(
        "call.order",
        "An argument without a name follows one with a name",
        "Once an argument has a name, those after it need one too, because their order says nothing any more.",
        r#"
func area(width: int, height: int) -> int = width * height
func one() -> int = area(width: 2, 3)
"#,
        r#"
func area(width: int, height: int) -> int = width * height
func one() -> int = area(width: 2, height: 3)
"#,
    ),
    warning(
        "call.swapped",
        "Two arguments look swapped",
        "In `area(height, width)`, each argument has the name of the other's parameter, so the height is taken for the width. Swap them, or write the names if it is meant: `area(width: height, height: width)`. An argument has a name by itself if it is one, `height`, or ends in one, `size.height`. Nothing is said in the function itself and in the type that is made, about a lambda that is only this call and turns its own parameters, and where the same code calls the function the straight way with the same arguments.",
        r#"
func area(width: int, height: int) -> string = "$width by $height"
func label(width: int, height: int) -> string = area(height, width)
"#,
        r#"
func area(width: int, height: int) -> string = "$width by $height"
func label(width: int, height: int) -> string = area(width, height)
"#,
    ),
    error(
        "call.unknown_name",
        "There is no parameter with this name",
        "The name in front of `:` is that of a parameter or a field. The message lists those that there are.",
        r#"
func area(width: int, height: int) -> int = width * height
func one() -> int = area(width: 2, heigth: 3)
"#,
        r#"
func area(width: int, height: int) -> int = width * height
func one() -> int = area(width: 2, height: 3)
"#,
    ),
    warning(
        "call.unnamed",
        "Nobody sees what is `true`",
        "In `save(\"notes\", true)`, only the declaration of `save` says what is true. With the name of the parameter in front, everybody who reads the call sees it. The arguments behind it need their names then, too. Where `true` or `false` is the only argument, the name of the function says enough, as in `set_bold(true)`. And in a list or map that is written out, structs and cases are the rows of a table, which need no names.",
        r#"
func save(name: string, overwrite: bool) -> string = if overwrite { name } else { "new $name" }
func again() -> string = save("notes", true)
"#,
        r#"
func save(name: string, overwrite: bool) -> string = if overwrite { name } else { "new $name" }
func again() -> string = save("notes", overwrite: true)
"#,
    ),
    error(
        "const.cycle",
        "The constant needs its own value",
        "Constants are computed one after the other, and none can come first here. The message shows the way around.",
        r#"
const columns: int = 12 / gutters
const gutters: int = columns - 1
"#,
        r#"
const columns: int = 12
const gutters: int = columns - 1
"#,
    ),
    error(
        "const.not_pure",
        "A constant can't depend on anything outside",
        "A constant is computed while compiling. The time, chance, states, properties and tokens of a theme are only known when the program runs. Read them where they are needed.",
        r#"
import std.time.{Instant}

const started: Instant = clock.now()
"#,
        r#"
component Stopwatch {
  consume clock
  state started = clock.now()
  Text("${(started.ms / 1000.0).floor()}")
}
"#,
    ),
    error(
        "const.stops",
        "Computing the constant fails",
        "The value of a constant is computed while compiling, and this would stop the program: by an overflow, an index out of range, a division by zero, or `panic`. A call of a `const func` with constant arguments is computed then too, wherever it stands.",
        r#"
const day: int = 24 * 60 * 60 * 1000 * 1000
"#,
        r#"
const day: int64 = 24 * 60 * 60 * 1000 * 1000
"#,
    ),
    warning(
        "const.too_much",
        "It is too much work to compute ahead",
        "A constant, and a call of a `const func` with constant arguments, is computed while compiling, but only as long as it needs at most 2 million calls and rounds of loops. This one needs more, so all of that work is for nothing at every check, and it is done again when the program runs. Give the function less to do, or write the value down. If only calls are too much, leave out the `const` before `func`. There is one warning for each constant and for each function that is called.",
        r#"
const func sum(to: int) -> int {
  var total = 0
  for n in 1..to { total = (total + n) % 1000 }
  return total
}

func total() -> int = sum(100_000_000)
"#,
        r#"
func sum(to: int) -> int {
  var total = 0
  for n in 1..to { total = (total + n) % 1000 }
  return total
}

func total() -> int = sum(100_000_000)
"#,
    ),
    error(
        "const.type",
        "A constant can't be of this type",
        "Constants are plain values. A view only exists where it is shown, and a function without a result only does something when it is called. Write a component or a function instead.",
        r#"
const logo: View = Text("Mosaic")
"#,
        r#"
component Logo { Text("Mosaic") }
"#,
    ),
    error(
        "lambda.captured",
        "A lambda can't change a variable from outside",
        "A lambda has its own copy of the variables around it, so an assignment would be lost. Give the new value back, or use a `for` instead. A function outside can change what it is lent, with a parameter `mutating rows: List<string>` and `&rows` in the call, and a `mutating func` the fields of its struct. In a component, a handler can change its `state`.",
        r#"
func sum(numbers: List<int>) -> int {
  var total = 0
  let copies = numbers.map(n => { total += n; return n })
  return total + copies.count
}
"#,
        r#"
func sum(numbers: List<int>) -> int {
  var total = 0
  for n in numbers { total += n }
  return total
}
"#,
    ),
    warning(
        "lambda.stale",
        "The lambda doesn't see the later value",
        "A lambda keeps the value that a variable has when the lambda is made. This variable is assigned afterwards, the lambda can still be there then, and it won't know. Make the lambda after the assignment, or give it the value as a parameter. A lambda that is used at once is fine: one that a pure function gets, as in `numbers.map(n => n + step)`, if nothing that is left after the call can hold a function.",
        r#"
func f(numbers: List<int>) -> List<int> {
  var step = 1
  let next = (n: int) => n + step
  step = 10
  return numbers.map(next)
}
"#,
        r#"
func f(numbers: List<int>) -> List<int> {
  var step = 1
  step = 10
  let next = (n: int) => n + step
  return numbers.map(next)
}
"#,
    ),
    warning(
        "map.duplicate_key",
        "The key is there twice",
        "A map has one value for each key, and the later one counts. Remove one of the two, or correct its key.",
        r#"
const ports: Map<string, int> = ["http": 80, "https": 443, "http": 8080]
"#,
        r#"
const ports: Map<string, int> = ["http": 80, "https": 443, "test": 8080]
"#,
    ),
    error(
        "match.alternatives",
        "The alternatives have different names",
        "What stands after `=>` uses the names of the pattern, whichever alternative fits. So each has the same names, with the same types.",
        r#"
enum Shape { case circle(radius: px), case square(side: px), case dot }

func size(shape: Shape) -> px = match shape {
  case circle(r) | square(s) => r
  case dot => 1px
}
"#,
        r#"
enum Shape { case circle(radius: px), case square(side: px), case dot }

func size(shape: Shape) -> px = match shape {
  case circle(length) | square(length) => length
  case dot => 1px
}
"#,
    ),
    error(
        "match.always",
        "The pattern always fits",
        "`if let`, `while let` and `let … else` ask whether a pattern fits. This one fits every value, so the other branch could never run. Bind the name with a plain `let`. With `&&` behind the value, both sides of it are one `bool`: conditions are joined by commas, as in `if let name = name, name != \"\"`.",
        r#"
func double(n: int) -> int {
  if let same = n { return same * 2 }
  return 0
}
"#,
        r#"
func double(n: int?) -> int {
  if let there = n { return there * 2 }
  return 0
}
"#,
    ),
    error(
        "match.binds_nothing",
        "A test with `is` can't name a value",
        "`is` only asks whether something fits, so a name in its pattern would never be used. Write `_`, or use `if let` to go on with the value.",
        r#"
func failed(result: Result<int, string>) -> bool = result is .error(reason)
"#,
        r#"
func failed(result: Result<int, string>) -> bool = result is .error(_)
"#,
    ),
    error(
        "match.duplicate_name",
        "The pattern has the same name twice",
        "Each name in a pattern stands for one part. To ask whether two parts are equal, give them two names and compare them after `if`.",
        r#"
func same(pair: (int, int)) -> bool = match pair {
  case (a, a) => true
  case _ => false
}
"#,
        r#"
func same(pair: (int, int)) -> bool = match pair {
  case (a, b) if a == b => true
  case _ => false
}
"#,
    ),
    error(
        "match.missing",
        "Some values have no arm",
        "A `match` says what happens for every value. The message lists what is missing. Add an arm for each, or `case _` for all others. Arms with an `if` don't count, because their condition may not hold.",
        r#"
enum Phase { case work, case rest, case done }

func title(phase: Phase) -> string = match phase {
  case work => "Work"
  case rest => "Rest"
}
"#,
        r#"
enum Phase { case work, case rest, case done }

func title(phase: Phase) -> string = match phase {
  case work => "Work"
  case rest => "Rest"
  case done => "Done"
}
"#,
    ),
    error(
        "match.missing_dot",
        "The case needs its dot",
        "At the top of a `case` and after `is`, a word can be the case itself. In all other patterns, a word is a new name for the value, so a case has its dot: after `let`, `for` and inside of parentheses.",
        r#"
func failed(result: Result<int, string>) -> string {
  if let error(reason) = result { return reason }
  return ""
}
"#,
        r#"
func failed(result: Result<int, string>) -> string {
  if let .error(reason) = result { return reason }
  return ""
}
"#,
    ),
    warning(
        "match.new_name",
        "A new name is called like a case",
        "After `if let` and inside of parentheses, a word without a dot is a new name, which fits every value that is there. The type has a case with the same name. If that is meant, it needs a dot. If not, another name keeps readers from taking it for the case.",
        r#"
enum Size { case small, case large }

func is_small(size: Size?) -> bool {
  if let small = size { return true }
  return false
}
"#,
        r#"
enum Size { case small, case large }

func is_small(size: Size?) -> bool {
  if let .small = size { return true }
  return false
}
"#,
    ),
    warning(
        "match.constant",
        "A new name is called like a constant",
        "A word in a pattern is a new name, which fits every value. It never stands for a constant with this name. Compare with the constant behind an `if`, or write an enum, whose cases are patterns.",
        r#"
const hello: int = 1

func name(message: int) -> string = match message {
  case hello => "hello"
  case _ => "something else"
}
"#,
        r#"
const hello: int = 1

func name(message: int) -> string = match message {
  case x if x == hello => "hello"
  case _ => "something else"
}
"#,
    ),
    error(
        "match.pattern_type",
        "The pattern can't fit any value here",
        "The pattern is for another type than the value: a text for a number, a pair for three parts, or a case for something that isn't an enum.",
        r#"
func small(n: int) -> bool = match n {
  case "one" => true
  case _ => false
}
"#,
        r#"
func small(n: int) -> bool = match n {
  case 1 => true
  case _ => false
}
"#,
    ),
    error(
        "match.payload",
        "The case holds another number of values",
        "A pattern names each value that the case holds, with `_` for those that aren't needed. Without parentheses, the case fits whatever it holds.",
        r#"
import std.drawing.{Point}

enum Step { case moved(from: Point, to: Point), case stopped }

func moves(step: Step) -> bool = match step {
  case moved(to) => to.x > 0px
  case stopped => false
}
"#,
        r#"
import std.drawing.{Point}

enum Step { case moved(from: Point, to: Point), case stopped }

func moves(step: Step) -> bool = match step {
  case moved(_, to) => to.x > 0px
  case stopped => false
}
"#,
    ),
    error(
        "match.refutable",
        "The pattern doesn't fit every value",
        "A `let` without `else` and a `for` can't go on when a pattern doesn't fit. Say what happens then: `let .ok(value) = result else { return 0 }`.",
        r#"
func value(result: Result<int, string>) -> int {
  let .ok(n) = result
  return n
}
"#,
        r#"
func value(result: Result<int, string>) -> int {
  let .ok(n) = result else { return 0 }
  return n
}
"#,
    ),
    error(
        "match.unknown_case",
        "The enum has no such case",
        "At the top of an arm for an enum, a name is that of a case, so that a slip of the pen can't become an arm for everything. `case _` is for all others.",
        r#"
enum Phase { case work, case rest }

func title(phase: Phase) -> string = match phase {
  case work => "Work"
  case resst => "Rest"
}
"#,
        r#"
enum Phase { case work, case rest }

func title(phase: Phase) -> string = match phase {
  case work => "Work"
  case rest => "Rest"
}
"#,
    ),
    warning(
        "match.unreachable",
        "The arm never runs",
        "Arms are tried from the top, and those above already fit every value that this one is for. Move it up, or remove it.",
        r#"
func size(n: int) -> string = match n {
  case 0..100 => "small"
  case 0 => "empty"
  case _ => "large"
}
"#,
        r#"
func size(n: int) -> string = match n {
  case 0 => "empty"
  case 0..100 => "small"
  case _ => "large"
}
"#,
    ),
    error(
        "try.type",
        "`?` can't leave the function here",
        "`?` after a value leaves the function with the `none` or the error in it. So the value is an optional or a `Result`, and the function returns the same kind. Otherwise use `??` or a `match`.",
        r#"
func double(text: string) -> int = int.parse(text)? * 2
"#,
        r#"
func double(text: string) -> int? = int.parse(text)? * 2
"#,
    ),
];
