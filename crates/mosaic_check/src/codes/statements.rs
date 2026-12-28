//! `statement`, `function`, `assign`, `defer`, `effect` and `needs`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "assign.map_entry",
        "The entry may be missing",
        "`map[key]` is `none` when there is no such key, so its value can't be changed in place. Say what happens without one: `map[key] = (map[key] ?? 0) + 1`. `map[key]?.count += 1` changes a part of an entry only if it is there.",
        r#"
func count(words: List<string>) -> Map<string, int> {
  var counts: Map<string, int> = [:]
  for word in words { counts[word] += 1 }
  return counts
}
"#,
        r#"
func count(words: List<string>) -> Map<string, int> {
  var counts: Map<string, int> = [:]
  for word in words { counts[word] = (counts[word] ?? 0) + 1 }
  return counts
}
"#,
    ),
    error(
        "assign.mutating",
        "The function changes a value that can't change",
        "A `mutating func` puts a new value in the place of the old one, so it needs a place: a `var`, a `state`, or a part of one. A value bound with `let` stays as it is.",
        r#"
func three() -> List<int> {
  let numbers = [1, 2]
  numbers.push(3)
  return numbers
}
"#,
        r#"
func three() -> List<int> {
  var numbers = [1, 2]
  numbers.push(3)
  return numbers
}
"#,
    ),
    error(
        "assign.refined",
        "A part can't change by itself",
        "The type has a condition on the whole value, and changing a part could break it. Replace the whole: `range = range.with(end: 5)`, where the compiler can check the condition.",
        r#"
struct Range { start: int, end: int }
type Ordered = Range where self.start <= self.end

func open(range: Ordered) -> Ordered {
  var wider = range
  wider.end = 100
  return wider
}
"#,
        r#"
struct Range { start: int, end: int }
type Ordered = Range where self.start <= self.end

func open(range: Ordered) -> Ordered {
  var wider: Range = range
  wider.end = 100
  return Ordered.from(wider) ?? range
}
"#,
    ),
    error(
        "assign.target",
        "This can't be assigned to",
        "Only a `var` and a `state`, and parts of them, can get a new value. Names bound by `let` and `for`, parameters, properties and computed values keep theirs.",
        r#"
func next(n: int) -> int {
  n += 1
  return n
}
"#,
        r#"
func next(n: int) -> int {
  var later = n
  later += 1
  return later
}
"#,
    ),
    error(
        "defer.leaves",
        "`defer` can't leave its block",
        "What follows `defer` runs while the block is already being left, so it can't `return`, pass on an error with `?`, or wait with `await`.",
        r#"
func f() -> int {
  defer return 2
  return 1
}
"#,
        r#"
func f() -> int {
  defer print("done")
  return 1
}
"#,
    ),
    error(
        "effect.hidden",
        "The function does more than give a value",
        "A function type with a result, such as `(int) -> string`, promises that calling it does nothing else, because it may be called at any time and any number of times. This one changes something or asks a service. Do that before, and pass on what comes out.",
        r#"
func maker() -> (() -> string) needs { random } = () => random.id()
"#,
        r#"
func maker() -> (() -> string) needs { random } {
  let id = random.id()
  return () => id
}
"#,
    ),
    error(
        "effect.not_pure",
        "This code must not have effects",
        "Views, computed values, defaults and functions without `needs` are computed again whenever it is useful, so they can't ask services or change anything. The message names the effect and the calls that lead to it. Do it in a handler, a `watch` or an `async computed`.",
        r#"
component Now {
  consume clock
  computed now = clock.now()
  Text("${now.ms}")
}
"#,
        r#"
component Now {
  consume clock
  state now = clock.now()
  Text("${now.ms}", label: "Time", on click => now = clock.now())
}
"#,
    ),
    error(
        "function.duplicate_parameter",
        "Two parameters have the same name",
        "Every parameter needs its own name, type parameters included.",
        r#"
func area(side: int, side: int) -> int = side * side
"#,
        r#"
func area(width: int, height: int) -> int = width * height
"#,
    ),
    error(
        "function.missing_return",
        "The function can end without a value",
        "The function has a result, but its end can be reached without a `return`. A block gives a value only by `return`, unlike the branches of an `if` that is used as a value. The handler of a `key` needs one too, or in a gesture a `go`, because it says whether it has used the key.",
        r#"
func area(width: int, height: int) -> int {
  width * height
}
"#,
        r#"
func area(width: int, height: int) -> int {
  return width * height
}
"#,
    ),
    error(
        "function.modifier",
        "The modifier doesn't fit here",
        "`static` and `mutating` are for functions of structs, enums and `extend`, and `pure` is for foreign functions. A function can't be `static` and `mutating` at the same time. `const` is for functions of modules and types that have no effects and change nothing.",
        r#"
struct Counter {
  count: int
  static mutating func add() { count += 1 }
}
"#,
        r#"
struct Counter {
  count: int
  mutating func add() { count += 1 }
}
"#,
    ),
    error(
        "needs.missing",
        "The function doesn't say what it needs",
        "A function that uses a service, or calls one that does, lists the service in `needs { … }`. So everybody sees what a function can do. In a component or service, `consume` does this for all functions.",
        r#"
func stamp() -> float needs { clock } = clock.now().ms
func twice() -> float = stamp() * 2.0
"#,
        r#"
func stamp() -> float needs { clock } = clock.now().ms
func twice() -> float needs { clock } = stamp() * 2.0
"#,
    ),
    warning(
        "needs.unused",
        "The service isn't used",
        "The function lists a service in `needs` that it never uses. Everybody who calls it has to provide it for nothing. Remove it.",
        r#"
func stamp() -> float needs { clock, random } = clock.now().ms
"#,
        r#"
func stamp() -> float needs { clock } = clock.now().ms
"#,
    ),
    error(
        "statement.else_continues",
        "The block after `else` has to leave",
        "After `let … else { … }`, the name has a value. So the block, which runs when there is none, can't go on to the next line. End it with `return`, `break`, `continue` or `panic`.",
        r#"
func double(n: int?) -> int {
  let there = n else { print("nothing") }
  return there * 2
}
"#,
        r#"
func double(n: int?) -> int {
  let there = n else { return 0 }
  return there * 2
}
"#,
    ),
    error(
        "statement.key",
        "Only views have keys",
        "`key` tells views of a list apart when the list changes. In a function, a `for` just runs its block for each item, and there is nothing that `key e { … }` could make anew.",
        r#"
func sum(numbers: List<int>) -> int {
  var total = 0
  for n in numbers key n { total += n }
  return total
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
    error(
        "statement.no_loop",
        "There is no loop to leave",
        "`break` ends the innermost loop and `continue` goes on with its next round, so both stand in the block of a `for` or `while`. A function is left with `return`. A lambda in a loop isn't part of the loop.",
        r#"
func f(n: int) -> int {
  if n > 3 { break }
  return n
}
"#,
        r#"
func f(n: int) -> int {
  if n > 3 { return 3 }
  return n
}
"#,
    ),
    error(
        "statement.return",
        "The `return` doesn't fit the function",
        "A function with a result returns a value of its type, and one without returns nothing. Write the result after the parameters: `func area() -> int`.",
        r#"
func area(width: int, height: int) {
  return width * height
}
"#,
        r#"
func area(width: int, height: int) -> int {
  return width * height
}
"#,
    ),
    warning(
        "statement.unreachable",
        "This never runs",
        "The line above always leaves the block, by `return`, `break`, `continue` or `panic`. Remove what follows, or move it up.",
        r#"
func f(n: int) -> int {
  return n
  print("done")
}
"#,
        r#"
func f(n: int) -> int {
  print("done")
  return n
}
"#,
    ),
    warning(
        "statement.lost_change",
        "The change is lost",
        "A variable is changed here, and nothing reads it after that, so the program does the same without this line. Mostly the variable is a copy of something that should have changed: values are copied when they are assigned. Change the original, or store the new value there.",
        r#"
import std.ui.{Button}

struct Todo { text: string, done: bool }

component Todos {
  state todos = [Todo("Pack", false)]
  func finish() {
    for i in 0..<todos.count {
      var todo = todos[i]
      todo.done = true
    }
  }
  Button(on click => finish()) { "Finish ${todos.count}" }
}
"#,
        r#"
import std.ui.{Button}

struct Todo { text: string, done: bool }

component Todos {
  state todos = [Todo("Pack", false)]
  func finish() {
    for i in 0..<todos.count { todos[i].done = true }
  }
  Button(on click => finish()) { "Finish ${todos.count}" }
}
"#,
    ),
    warning(
        "statement.lost_error",
        "An error is lost",
        "What is called here can fail, and it says so in its result. Nothing looks at that, so the program goes on as if it had worked. Say what happens then: `if let .error(e) = … { … }` is enough. Pass the error on with `?`, or write `let _ = …` if it really doesn't matter.",
        r#"
import std.ui.{Button}

component Save {
  property text: string
  consume files
  Button(on click => await files.write("note.txt", text)) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Save {
  property text: string
  consume files
  state problem = ""
  Column {
    Button(on click {
      if await files.write("note.txt", text) is .error { problem = "This couldn't be saved." }
    }) { "Save" }
    Text(problem)
  }
}
"#,
    ),
    warning(
        "statement.unused",
        "The value isn't used",
        "This line computes something, and nobody gets the result. Bind it with `let`, return it, or remove the line. Functions such as `sorted` and `trim` give a new value and leave the old one as it is.",
        r#"
func order(names: List<string>) -> List<string> {
  names.sorted()
  return names
}
"#,
        r#"
func order(names: List<string>) -> List<string> {
  return names.sorted()
}
"#,
    ),
];
