//! `syntax`: how the language is written. What only people coming from other languages write is in `foreign`.

use super::{Entry, error};

pub const ENTRIES: &[Entry] = &[
    error(
        "syntax.arm",
        "An arm isn't written correctly",
        "Each arm of a `match` is `case pattern => value` or `case pattern { … }`. The one for everything else is `case _`.",
        r#"
func label(count: int) -> string = match count {
  0 => "Empty"
  case _ => "$count tracks"
}
"#,
        r#"
func label(count: int) -> string = match count {
  case 0 => "Empty"
  case _ => "$count tracks"
}
"#,
    ),
    error(
        "syntax.assignment",
        "An assignment isn't a value",
        "`=` gives a variable a new value and is a statement of its own. To compare, write `==`.",
        r#"
func is_empty(count: int) -> bool {
  if count = 0 { return true }
  return false
}
"#,
        r#"
func is_empty(count: int) -> bool {
  if count == 0 { return true }
  return false
}
"#,
    ),
    error(
        "syntax.bare_block",
        "The block belongs to nothing",
        "Braces follow something, such as `if`, `for` or a component. A block of its own has no use: names of the block around it can be used again in it, but nothing else.",
        r#"
func total(a: int, b: int) -> int {
  {
    print("adding")
  }
  return a + b
}
"#,
        r#"
func total(a: int, b: int) -> int {
  print("adding")
  return a + b
}
"#,
    ),
    error(
        "syntax.binding",
        "The variable has no value",
        "`let` and `var` give a name to a value, so the value is there from the start. Use an `if` or a `match` as the value if it depends on something.",
        r#"
func size(big: bool) -> int {
  var size: int
  if big { size = 20 } else { size = 10 }
  return size
}
"#,
        r#"
func size(big: bool) -> int {
  let size = if big { 20 } else { 10 }
  return size
}
"#,
    ),
    error(
        "syntax.brace_line",
        "The brace starts a line",
        "The `{` of the children of a component stands on the same line as the component. A line that ends without it is complete, because a component doesn't need children.",
        r#"
component Greeting {
  Row
  {
    Text("Hello")
  }
}
"#,
        r#"
component Greeting {
  Row {
    Text("Hello")
  }
}
"#,
    ),
    error(
        "syntax.chained",
        "Two comparisons in a row",
        "`a < b < c` would compare the answer of the first with `c`. Write both and join them with `&&`, or ask for a range: `b in a..c`.",
        r#"
func fits(size: int) -> bool = 0 < size < 100
"#,
        r#"
func fits(size: int) -> bool = 0 < size && size < 100
"#,
    ),
    error(
        "syntax.character",
        "The character has no meaning here",
        "Outside of strings and comments, a program has only letters, digits and a few signs. Some of the others can't even be seen, such as a no-break space that was copied from a web page. Some characters make a program look like another one, also in strings and comments. A comment or string that turns the direction of the text, for example with U+202E, has to turn it back before it ends, and a `//` comment can't hold a carriage return or U+2028, where some editors begin a new line. A name gets a warning if it looks like another one: if it has Latin letters and Cyrillic or Greek ones that all look like them, or if `é` in it is an `e` with an accent of its own.",
        r#"
func sum(first: int, second: int) -> int = first + \
  second
"#,
        r#"
func sum(first: int, second: int) -> int = first +
  second
"#,
    ),
    error(
        "syntax.children",
        "Only components take views in braces",
        "Braces after a call hold views, and the names of components start with a capital letter. A function takes everything in its parentheses.",
        r#"
import std.ui.{Card}

func card(content: View) -> View = Box { content }

component Page {
  Column {
    card { Text("Hello") }
  }
}
"#,
        r#"
func card(content: View) -> View = Box { content }

component Page {
  Column {
    card(Text("Hello"))
  }
}
"#,
    ),
    error(
        "syntax.color",
        "The color has the wrong number of digits",
        "A color has six digits, `#rrggbb`, or eight with the opacity at the end, `#rrggbbaa`. Short forms don't exist.",
        r#"
const paper: Color = #fff
"#,
        r#"
const paper: Color = #ffffff
"#,
    ),
    error(
        "syntax.duplicate",
        "This is there twice",
        "The declaration has this part at most once. Remove one of them, or join the two.",
        r#"
kernel double(n: int) -> int {
  reference = n * 2
  reference = n + n
}
"#,
        r#"
kernel double(n: int) -> int {
  reference = n * 2
}
"#,
    ),
    error(
        "syntax.encoding",
        "The file isn't UTF-8",
        "Source files are text in UTF-8, which every editor can write. The place is the first byte that can't be read. Either the file was saved in an old encoding, or it isn't text at all.",
        r#"
// This file was saved as Windows-1252, where an “é” is a single byte.
const name: string = "José"
"#,
        r#"
// This file was saved as UTF-8.
const name: string = "José"
"#,
    ),
    error(
        "syntax.escape",
        "The escape doesn't exist",
        "A backslash in a string starts one of `\\n`, `\\r`, `\\t`, `\\\\`, `\\\"`, `\\'`, `\\0`, `\\$` and `\\u{…}`. The backslash itself is written twice. In a text such as `#\"C:\\music\"#` nothing is special, neither `\\` nor `$` nor `\"`.",
        r#"
const folder: string = "C:\music"
"#,
        r#"
const folder: string = "C:\\music"
"#,
    ),
    error(
        "syntax.event",
        "The parentheses of the event are missing",
        "An event is called like a function, so it is declared like one, also without parameters.",
        r#"
import std.ui.{Button}

component Save {
  event save
  Button(on click => save()) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(on click => save()) { "Save" }
}
"#,
    ),
    error(
        "syntax.event_result",
        "The event has a result",
        "An event says that something happened. Maybe nobody listens, and a handler may wait, so there is no place for an answer. The owner answers with what it gives as a property.",
        r#"
import std.ui.{Button}

component Digit {
  property value: int
  event step(by: int) -> bool
  Button(on click => step(1)) { "$value" }
}
"#,
        r#"
import std.ui.{Button}

component Digit {
  property value: int
  property is_locked: bool = false
  event step(by: int)
  Button(disabled: is_locked, on click => step(1)) { "$value" }
}
"#,
    ),
    error(
        "syntax.expected",
        "Something is missing",
        "The message says what has to stand here. Often it is a name, a value, or a sign that was forgotten one place earlier.",
        r#"
func double(n: int) -> int = n *
"#,
        r#"
func double(n: int) -> int = n * 2
"#,
    ),
    error(
        "syntax.extern",
        "Foreign code only has a signature here",
        "An `extern` block says which functions a library has. What they do is in the library, and after `=` stands their name there, in quotation marks.",
        r#"
extern c "math.h" link "m" {
  pure func cbrt(x: float) -> float { return x }
}
"#,
        r#"
extern c "math.h" link "m" {
  pure func cbrt(x: float) -> float
}
"#,
    ),
    error(
        "syntax.file_size",
        "The file is too large",
        "A source file has less than 4 GB. Large data belongs into a file of its own that is read while the program runs.",
        r#"
// Imagine four billion more digits.
const pi: string = "3.14159265358979"
"#,
        r#"
import std.files.{FileError}

async func pi() -> Result<string, FileError> needs { files } = await files.read("pi.txt")
"#,
    ),
    error(
        "syntax.handler",
        "A handler starts with `on`",
        "What happens on an event is written `on name => statement` or `on name(value) { … }`, between the other arguments.",
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(onClick: () => save()) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(on click => save()) { "Save" }
}
"#,
    ),
    error(
        "syntax.interpolation",
        "The `$` isn't followed by a value",
        "In a string, `$name` puts in the value of a name, and `${a + b}` that of any expression. A plain dollar sign is written `\\$`. Braces without a `$` are only text, which gets a warning if they hold a name that is known. `$name` ends with the name: `\"$price.text()\"` is the price and then `.text()`, so a member needs braces, as in `${price.text()}`. Where the text is meant, `${price}.text()` says so.",
        r#"
func price(euros: int) -> string = "$euros € or ${} \$"
"#,
        r#"
func price(euros: int) -> string = "$euros € or ${euros * 2} \$"
"#,
    ),
    error(
        "syntax.lambda",
        "The lambda isn't written correctly",
        "A lambda is `x => value`, `(a, b) => value` or `x => { … }`. As a part of a larger expression it needs parentheses, because it reaches as far as it can.",
        r#"
func change(own: ((int) -> int)?) -> (int) -> int = own ?? n => n + 1
"#,
        r#"
func change(own: ((int) -> int)?) -> (int) -> int = own ?? (n => n + 1)
"#,
    ),
    error(
        "syntax.local_function",
        "Functions aren't declared inside of functions",
        "A `func` stands in a module, a type, a component or a service. Inside of a function, a lambda with a name does the same, as long as it only reads what is around it. To change a variable of the function, declare the other one outside: with a parameter `mutating rows: List<string>` and `&rows` in the call, or as a `mutating func` of a struct that keeps everything that changes.",
        r#"
func shout(names: List<string>) -> List<string> {
  func loud(name: string) -> string = name.upper()
  return names.map(loud)
}
"#,
        r#"
func shout(names: List<string>) -> List<string> {
  let loud = (name: string) => name.upper()
  return names.map(loud)
}
"#,
    ),
    error(
        "syntax.map",
        "Lists and maps are mixed, or written with braces",
        "In `[ ]` stand either plain values, which make a list or a set, or `key: value` pairs, which make a map. `{ }` is for bodies and children.",
        r#"
const ports: Map<string, int> = ["http": 80, 443]
"#,
        r#"
const ports: Map<string, int> = ["http": 80, "https": 443]
"#,
    ),
    error(
        "syntax.misplaced",
        "This belongs somewhere else",
        "The line would be right in another place, and the message says where. At the top of a module are only declarations, and in a function only statements.",
        r#"
print("Hello")
"#,
        r#"
func greet() { print("Hello") }
"#,
    ),
    error(
        "syntax.missing_body",
        "The function does nothing",
        "A function has a body: `= value` or `{ … }`. Only traits, services and `extern` blocks list functions without one.",
        r#"
func double(n: int) -> int
"#,
        r#"
func double(n: int) -> int = n * 2
"#,
    ),
    error(
        "syntax.missing_comma",
        "A comma is missing",
        "Between parentheses and brackets, commas separate the parts, also when each stands on a line of its own.",
        r#"
import std.ui.{Base}

component Title {
  Text("Hi" color: color.accent)
}
"#,
        r#"
import std.ui.{Base}

component Title {
  Text("Hi", color: color.accent)
}
"#,
    ),
    error(
        "syntax.missing_type",
        "The type is missing",
        "Properties, parameters, fields and contexts are what others see, so they are always written with their type. Variables, states and computed values can do without.",
        r#"
component Greeting {
  property name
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
        "syntax.missing_value",
        "The value is missing",
        "Constants, states and tokens start with a value. If there is none yet, use an optional: `state chosen: string? = none`. Only a service can leave a value to its implementations, if it leaves them a function, too.",
        r#"
component Counter {
  state count: int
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
        "syntax.mode",
        "`raw` and `bind` stand in front of a whole value",
        "They say how an argument is meant, so they come right after its name: `pad: raw 7px`, `value: bind name`. In an `if` or `match` that is all of the argument, `raw` can also stand in front of the value of a branch.",
        r#"
component Note {
  property wide: bool
  Text("Hi", pad: 7px + raw 21px)
}
"#,
        r#"
import std.ui.{Base}

component Note {
  property wide: bool
  Text("Hi", pad: if wide { raw 21px } else { space.sm })
}
"#,
    ),
    error(
        "syntax.modifier",
        "The modifier doesn't belong here",
        "The words in front of `func`, such as `async`, `pure` or `static`, stand there once, and only where they mean something.",
        r#"
mutating func double(n: int) -> int = n * 2
"#,
        r#"
func double(n: int) -> int = n * 2
"#,
    ),
    error(
        "syntax.module_doc",
        "The description of the file isn't at its top",
        "`//!` describes the whole file, so it stands before everything else. `///` describes the declaration below it, and `//` is for everything else.",
        r#"
const seats: int = 12
//! Everything about seats.
"#,
        r#"
//! Everything about seats.

const seats: int = 12
"#,
    ),
    error(
        "syntax.negative",
        "It isn't clear what the minus belongs to",
        "`-5.abs()` could mean `(-5).abs()`, which is 5, or `-(5.abs())`, which is -5. Write the one that you mean.",
        r#"
func distance() -> int = -5.abs()
"#,
        r#"
func distance() -> int = (-5).abs()
"#,
    ),
    error(
        "syntax.number",
        "The number isn't written correctly",
        "`_` stands between digits, `0x` and `0b` are followed by digits of their base, and the number has to fit into its type.",
        r#"
const people: int = 1_000_
"#,
        r#"
const people: int = 1_000
"#,
    ),
    error(
        "syntax.pattern",
        "This isn't a pattern",
        "Patterns are literals, ranges, `_`, `none`, names, `.case(a, b)`, `(a, b)`, and several of these with `|` between them. Anything else is asked after an `if`: `case n if n > limit => …`. There are none for lists: `items.get(0)` gives an item or `none`.",
        r#"
func is_title(text: string, title: string) -> bool = match text {
  case "The $title" => true
  case _ => false
}
"#,
        r#"
func is_title(text: string, title: string) -> bool = match text {
  case line if line == "The $title" => true
  case _ => false
}
"#,
    ),
    error(
        "syntax.reserved",
        "The word already has a meaning",
        "Words such as `if`, `for`, `match` and `in` are part of the language, so nothing can have them as its name. After a dot they can be used. `intrinsic` is only for the standard library.",
        r#"
enum Way { case in, case out }
"#,
        r#"
enum Way { case inward, case outward }
"#,
    ),
    error(
        "syntax.same_line",
        "Two statements stand on one line",
        "Each statement has a line of its own, or a `;` in between. If this was meant to be one, a sign is missing between its parts.",
        r#"
func area(width: int, height: int) -> int {
  let size = width * height return size
}
"#,
        r#"
func area(width: int, height: int) -> int {
  let size = width * height
  return size
}
"#,
    ),
    error(
        "syntax.separator",
        "A comma stands where a `;` belongs",
        "Commas separate the parts of a list: arguments, fields, cases, the arms of a `match` and the values of a theme. Statements and the rules of a style that share a line have a `;` between them. On lines of their own, nothing stands between them.",
        r#"
import std.ui.{Button}

template Quiet for Button {
  when hovered { set opacity = 90%, set radius = radius.lg }
}
"#,
        r#"
import std.ui.{Button}

template Quiet for Button {
  when hovered { set opacity = 90%; set radius = radius.lg }
}
"#,
    ),
    error(
        "syntax.too_deep",
        "Too many levels",
        "Brackets, blocks, signs and calls can be nested 250 levels deep, which is far more than anybody can read. Give parts of it a name.",
        concat!(
            "func f(a: bool) -> bool = ",
            "!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!",
            "!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!",
            "!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!a\n",
        ),
        r#"
func f(a: bool) -> bool = a
"#,
    ),
    error(
        "syntax.type",
        "This isn't a type",
        "Types are names, `List<T>`, `Map<K, V>`, `Set<T>`, `T?` for something that may be missing, `(A, B)` for a tuple, and `(A) -> B` for a function.",
        r#"
func first(names: [string]) -> string? = names.first
"#,
        r#"
func first(names: List<string>) -> string? = names.first
"#,
    ),
    error(
        "syntax.type_args",
        "The type arguments belong to nothing",
        "`name<T>` is followed by `(…)` or, for a component, by its children. Members of a generic type are used without them: `List.filled(3, 0)`.",
        r#"
func zeros() -> List<int> = List<int>.filled(3, 0)
"#,
        r#"
func zeros() -> List<int> = List.filled(3, 0)
"#,
    ),
    error(
        "syntax.unclosed",
        "The bracket is never closed",
        "Every `(`, `[` and `{` has a partner. The place is the one that has none, judged by how the lines are indented.",
        r#"
func double(n: int) -> int {
  return n * 2
"#,
        r#"
func double(n: int) -> int {
  return n * 2
}
"#,
    ),
    error(
        "syntax.unclosed_comment",
        "The comment never ends",
        "`/*` needs a `*/`. Comments can contain others, and then each needs its own.",
        r#"
const seats: int = 12
/* The rest is /* not */ needed yet.
"#,
        r#"
const seats: int = 12
/* The rest is /* not */ needed yet. */
"#,
    ),
    error(
        "syntax.unclosed_string",
        "The string never ends",
        "A string in `\"` ends on the line where it starts. For several lines, use `\"\"\"`.",
        r#"
const title: string = "My tracks
"#,
        r#"
const title: string = "My tracks"
"#,
    ),
    error(
        "syntax.unexpected",
        "This doesn't belong here",
        "Nothing can be made of what stands here. Often there is a bracket too many, or something is missing before it.",
        r#"
func double(n: int) -> int { return n * 2 }
}
"#,
        r#"
func double(n: int) -> int { return n * 2 }
"#,
    ),
    error(
        "syntax.unit",
        "The unit doesn't exist",
        "The units are `px`, `fr`, `deg`, `ms`, `s`, `min`, `h`, `%`, `x`, `b`, `kb`, `mb` and `gb`, right after the number. Sizes of text come from the `font` tokens of the theme.",
        r#"
const column: px = 15rem
"#,
        r#"
const column: px = 240px
"#,
    ),
];
