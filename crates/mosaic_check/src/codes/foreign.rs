//! `syntax`: what is written in another way than in other languages.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "syntax.argument",
        "The argument isn't in the parentheses",
        "Everything that a view is given stands between its parentheses, as `name: value`. Between the braces are only its children.",
        r#"
component Bar {
  Row {
    gap: 8px
    Text("Hello")
  }
}
"#,
        r#"
import std.ui.{Base}

component Bar {
  Row(gap: space.sm) {
    Text("Hello")
  }
}
"#,
    ),
    error(
        "syntax.attribute",
        "There are no attributes",
        "Words such as `state`, `property` and `consume` say what a member is, so nothing starts with `#[`, and only `@allow(code, \"why\")` starts with `@`. It allows one warning in one place, and is written without spaces.",
        r#"
component Counter {
  @State count = 0
  Text("$count")
}
"#,
        r#"
component Counter {
  state count = 0
  Text("$count")
}
"#,
    ),
    error(
        "syntax.block_value",
        "A block isn't a value",
        "`if` and `match` are values, but braces alone are not, except for views, as an argument that takes a `View`. `run(() => { … })` runs several statements to find one.",
        r#"
func area(width: int, height: int) -> int {
  let size = { return width * height }
  return size
}
"#,
        r#"
func area(width: int, height: int) -> int {
  let size = run(() => { return width * height })
  return size
}
"#,
    ),
    error(
        "syntax.case",
        "A case isn't written correctly",
        "Every case of an enum starts with `case`. It has no number or text of its own: a `computed` can give it one.",
        r#"
enum Phase { work, rest }
"#,
        r#"
enum Phase { case work, case rest }
"#,
    ),
    error(
        "syntax.colon_block",
        "A block stands between braces",
        "Neither a `:` nor the indentation starts a block.",
        r#"
func label(count: int) -> string {
  if count == 0:
    return "Empty"
  return "$count tracks"
}
"#,
        r#"
func label(count: int) -> string {
  if count == 0 {
    return "Empty"
  }
  return "$count tracks"
}
"#,
    ),
    error(
        "syntax.colon_equals",
        "Here stands a `=`",
        "Tokens of a theme, settings of an `app` and `set` give something a value, with `=`. A `:` stands before a type, and after the name of an argument.",
        r#"
import std.ui.{Base}

theme Sea: Base {
  space { md: 16px }
}
"#,
        r#"
import std.ui.{Base}

theme Sea: Base {
  space { md = 16px }
}
"#,
    ),
    error(
        "syntax.comment",
        "Comments start with `//`",
        "`//` reaches to the end of the line, `/* … */` over several, and `///` describes the declaration below it.",
        r#"
# How many fit in the room.
const seats: int = 12
"#,
        r#"
// How many fit in the room.
const seats: int = 12
"#,
    ),
    error(
        "syntax.component",
        "A component isn't a function or class",
        "A component lists what it is given and what it remembers, and then its root view. It has no parameters in parentheses, and returns nothing.",
        r#"
component Greeting(name: string) {
  Text("Hello, $name")
}
"#,
        r#"
component Greeting {
  property name: string
  Text("Hello, $name")
}
"#,
    ),
    error(
        "syntax.comprehension",
        "There are no loops in brackets",
        "A list is made from another with `map`, which changes each item, and `filter`, which leaves some out.",
        r#"
func squares(numbers: List<int>) -> List<int> = [n * n for n in numbers if n > 0]
"#,
        r#"
func squares(numbers: List<int>) -> List<int> = numbers.filter(n => n > 0).map(n => n * n)
"#,
    ),
    error(
        "syntax.conformance",
        "A trait is implemented apart from the type",
        "A type says what it holds, and `extend Type: Trait { … }` how it does what a trait asks for. There is one for each trait.",
        r#"
struct Track: Describable {
  title: string
  func describe() -> string = title
}
"#,
        r#"
struct Track { title: string }

extend Track: Describable {
  func describe() -> string = title
}
"#,
    ),
    error(
        "syntax.declaration",
        "The declaration is written in another way",
        "A name comes first and its type after a `:`. Each declaration has one name: `let width: int = 10`.",
        r#"
func area() -> int {
  let width = 10, height = 20
  return width * height
}
"#,
        r#"
func area() -> int {
  let width = 10
  let height = 20
  return width * height
}
"#,
    ),
    error(
        "syntax.for",
        "The loop is written in another way",
        "`for` goes through something: `for track in tracks`, or `for i in 0..<count` to count. For anything else there is `while`.",
        r#"
func sum(count: int) -> int {
  var total = 0
  for (var i = 0; i < count; i++) { total += i }
  return total
}
"#,
        r#"
func sum(count: int) -> int {
  var total = 0
  for i in 0..<count { total += i }
  return total
}
"#,
    ),
    error(
        "syntax.for_colon",
        "Here stands `for`",
        "What a template or an implementation of a service is made for follows the word `for`.",
        r#"
import std.ui.{Button}

template Calm: Button { set opacity = 80% }
"#,
        r#"
import std.ui.{Button}

template Calm for Button { set opacity = 80% }
"#,
    ),
    error(
        "syntax.import",
        "The import is written in another way",
        "The path of the module comes first, with dots, and then what is wanted from it: `import cards.track_row.{TrackRow}`. `import cards.track_row` alone makes the module known as `track_row`.",
        r#"
// file: main.mos
import { double } from "./numbers"

export func four() -> int = double(2)
// file: numbers.mos
export func double(n: int) -> int = n * 2
"#,
        r#"
// file: main.mos
import numbers.{double}

export func four() -> int = double(2)
// file: numbers.mos
export func double(n: int) -> int = n * 2
"#,
    ),
    error(
        "syntax.jsx",
        "Views aren't written as tags",
        "A view is written like a call, `Name(argument: value)`, with its children in braces. Texts are strings, and `if` and `for` stand between the views as they are.",
        r#"
import std.ui.{Base}

component Greeting {
  property name: string
  <Row gap={space.sm}>Hello, {name}</Row>
}
"#,
        r#"
import std.ui.{Base}

component Greeting {
  property name: string
  Row(gap: space.sm) { "Hello, $name" }
}
"#,
    ),
    error(
        "syntax.keyword",
        "The word has another name here",
        "The word is one of another language. The message names the one that Mosaic has for the same thing.",
        r#"
fn double(n: int) -> int = n * 2
"#,
        r#"
func double(n: int) -> int = n * 2
"#,
    ),
    error(
        "syntax.markdown",
        "The file has the frame of a document",
        "The code was copied together with the lines around it that mark it as code in a document. Remove them.",
        r#"
```mosaic
const seats: int = 12
```
"#,
        r#"
const seats: int = 12
"#,
    ),
    error(
        "syntax.none",
        "A missing value is called `none`",
        "There is one word for it, and only a type with a `?` can have it. A value that is there needs nothing around it.",
        r#"
func first(names: List<string>) -> string? = if names.is_empty { null } else { names[0] }
"#,
        r#"
func first(names: List<string>) -> string? = if names.is_empty { none } else { names[0] }
"#,
    ),
    error(
        "syntax.operator",
        "There is no such operator",
        "The message names what Mosaic has for it: `==` for `===`, `&&` for `and`, `count += 1` for `count++`.",
        r#"
func both(a: bool, b: bool) -> bool = a and b
"#,
        r#"
func both(a: bool, b: bool) -> bool = a && b
"#,
    ),
    error(
        "syntax.parameter",
        "The parameter is written in another way",
        "A parameter is `name: Type`, with `= value` after it for a default. An argument is a value, or `name: value`.",
        r#"
func double(int n) -> int = n * 2
"#,
        r#"
func double(n: int) -> int = n * 2
"#,
    ),
    warning(
        "syntax.parens",
        "Conditions need no parentheses",
        "The braces already show where the condition of an `if` or `while` ends.",
        r#"
func label(count: int) -> string {
  if (count == 0) { return "Empty" }
  return "$count tracks"
}
"#,
        r#"
func label(count: int) -> string {
  if count == 0 { return "Empty" }
  return "$count tracks"
}
"#,
    ),
    error(
        "syntax.payload",
        "What a case holds stands in parentheses",
        "A case is used like a function, `.circle(radius: 8px)`, and declared in the same way.",
        r#"
enum Shape {
  case circle { radius: px }
  case dot
}
"#,
        r#"
enum Shape {
  case circle(radius: px)
  case dot
}
"#,
    ),
    error(
        "syntax.quotes",
        "Text stands in double quotation marks",
        "`\"` is for text of any length, with `$name` and `${…}` for values. `'` is for a single character, which has a type of its own, `char`.",
        r#"
const title: string = 'Tracks'
"#,
        r#"
const title: string = "Tracks"
"#,
    ),
    error(
        "syntax.range",
        "The range is written in another way",
        "`0..<n` leaves out the end, which is what counting through a list needs, and `1..n` includes it.",
        r#"
func sum(count: int) -> int {
  var total = 0
  for i in range(count) { total += i }
  return total
}
"#,
        r#"
func sum(count: int) -> int {
  var total = 0
  for i in 0..<count { total += i }
  return total
}
"#,
    ),
    error(
        "syntax.reference",
        "There are no references",
        "Every value is passed as it is, and nobody else can change it. This costs nothing: it is only copied when it changes.",
        r#"
func count(names: &List<string>) -> int = names.count
"#,
        r#"
func count(names: List<string>) -> int = names.count
"#,
    ),
    error(
        "syntax.set",
        "A look is set with `set`",
        "In a template and a `when`, `set name = value` gives an argument of the view a value.",
        r#"
import std.ui.{Button}

template Calm for Button {
  opacity = 80%
}
"#,
        r#"
import std.ui.{Button}

template Calm for Button {
  set opacity = 80%
}
"#,
    ),
    error(
        "syntax.spread",
        "There is no `...`",
        "`a.concat(b)` joins two lists, and `track.with(title: \"New\")` gives a copy of a struct with other values in some fields.",
        r#"
func all(first: List<int>, more: List<int>) -> List<int> = [...first, ...more]
"#,
        r#"
func all(first: List<int>, more: List<int>) -> List<int> = first.concat(more)
"#,
    ),
    error(
        "syntax.struct",
        "A type with fields is a `struct`",
        "There are no classes: a `struct` holds values, and functions in it work on them. It is declared `struct Name { field: Type }`.",
        r#"
type Track = { title: string, year: int }
"#,
        r#"
struct Track { title: string, year: int }
"#,
    ),
    error(
        "syntax.ternary",
        "A choice is written with `if`",
        "`if` is a value, so nothing shorter is needed: `if done { \"Yes\" } else { \"No\" }`.",
        r#"
func label(done: bool) -> string = done ? "Done" : "Open"
"#,
        r#"
func label(done: bool) -> string = if done { "Done" } else { "Open" }
"#,
    ),
    error(
        "syntax.try",
        "There are no exceptions",
        "A function that can fail returns a `Result`, or an optional. `?` after a call passes the failure on, and `match` or `??` deals with it.",
        r#"
func double(text: string) -> int? = try int.parse(text)
"#,
        r#"
func double(text: string) -> int? = int.parse(text)? * 2
"#,
    ),
    error(
        "syntax.unwrap",
        "There is no `!` after a value",
        "It would stop the program when the value is missing. Say what happens then: `x ?? other`, `if let value = x { … }`, or `x ?? panic(\"…\")` if it can't be.",
        r#"
func shown(title: string?) -> string = title!
"#,
        r#"
func shown(title: string?) -> string = title ?? "Untitled"
"#,
    ),
    error(
        "syntax.visibility",
        "`export` and `private` say who sees something",
        "A declaration can be seen in its own file only, unless it has `export` in front of it. Its members can be seen wherever it can, except for those with `private`. There is no `public`.",
        r#"
private func double(n: int) -> int = n * 2
"#,
        r#"
func double(n: int) -> int = n * 2
"#,
    ),
    error(
        "syntax.watch",
        "Several values are watched as a tuple",
        "`watch` takes one value. A tuple of several changes when one of them does.",
        r#"
component Search {
  property query: string
  property page: int
  state count = 0
  Text("$count")
  watch query, page { count += 1 }
}
"#,
        r#"
component Search {
  property query: string
  property page: int
  state count = 0
  Text("$count")
  watch (query, page) { count += 1 }
}
"#,
    ),
];
