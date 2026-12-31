# Mosaic language design

This is the working definition of the language. The formal specification (`spec/`) restates it with
inference rules and an exact grammar; when the two disagree, this file is right and the other gets
fixed. Every implementation crate is written against this file.

Contents: [1 Rules](#1-rules) · [2 Lexical](#2-lexical-structure) · [3 Types](#3-types) ·
[4 Expressions](#4-expressions) · [5 Statements](#5-statements-and-functions) ·
[6 Items](#6-items) · [7 Components](#7-components) · [8 Views](#8-views) ·
[9 Style](#9-style) · [10 Layout](#10-layout-model) · [11 Input](#11-events-focus-and-gestures) ·
[12 Effects](#12-effects-services-and-async) · [13 Turns](#13-turns-execution-model) ·
[14 Specs](#14-specs) · [15 Kernels](#15-kernels) · [16 Interop](#16-interop) ·
[17 Tests](#17-tests-and-exploration) · [18 Apps](#18-apps-targets-and-fidelity)

## 1 Rules

1. Every claim is code. Specs, budgets and tests are typed expressions, never prose.
2. Every fast thing has a simple definition that it is checked against.
3. Local edits have local effects. Only the owner writes a state. Everything attached to a view sits
   inside its parentheses. No selector styles a view from elsewhere.
4. No hidden inputs. Time, randomness, files, network and shared state are declared.
5. Foreign code can be wrong without breaking a proof.
6. One behavior everywhere. The interpreter defines it; other backends are tested against it.
7. Only a person can weaken a spec.
8. One way to write each thing. The formatter enforces the rest.
9. Familiar on the surface: close to Swift and TSX.

## 2 Lexical structure

Files are UTF-8 with extension `.mos`, or `.mosaic`, which means the same. A file is a module. Line ends are LF or
CRLF; a byte order mark is skipped. Text isn't normalized: names stay as they are written, with a warning for one that
isn't in the composed form (NFC) or that mixes Latin letters with Cyrillic or Greek ones that all look like Latin
ones. A comment or string that turns the direction of what is shown (U+202A to U+202E, U+2066 to U+2069) must turn it
back before it ends, and a `//` comment can't hold a carriage return, U+0085, U+2028 or U+2029.

**Comments.** `// line`, `/* block, nests */`, `/// doc comment` for the next declaration,
`//! doc comment` for the enclosing module (top of file).

**Identifiers.** `[A-Za-z_][A-Za-z0-9_]*`, plus Unicode XID. Types, traits, enums, components, themes,
templates, layouts, drawings, gestures, platform views, apps and windows are `UpperCamelCase`, and so is a
service that is made with a call; everything else is `snake_case`. Case matters to the parser in
two places: a name starting with an upper-case letter may be followed by a children block, except
behind `self.`, because `self.Card` is a view that somebody gave and not a component, and may begin a
second statement on a line.

**Hard keywords** (never identifiers): `let var func return if else match case for in while break continue
import export struct enum trait extend const true false none async await defer is spawn`. Directly after `func`, `.` and `?.` any word is a name, as in `key.is(.enter)`.
**Contextual keywords** (identifiers everywhere else): `component property event state computed consume
watch mount semantics page spec given assert budget provide template theme context service layout draw gesture
platform extern kernel test explore app type where needs key on use when set bind raw go expect render with
reference impl verify keep vary across judge route window targets forall exists self pure intrinsic
static private mutating as at out close`. Names start with an upper-case letter for types and a lower-case one for values (an error otherwise); the rest of the style is a warning (`naming.case`).

**Literals**

| Kind | Examples | Type |
|---|---|---|
| Integer | `42` `1_000` `0xff` `0b1010` | `int`, or the expected numeric type |
| Float | `1.5` `2e-3` | `float` |
| Unit | `16px` `1fr` `90deg` `300ms` `2s` `5min` `1h` `50%` `1.2x` `1b` `4kb` `1mb` `2gb` | `px` `fr` `deg` `Duration` (four) `Ratio` (two) `ByteSize` (four) |
| String | `"Hi $name, ${a + b}"` | `string` |
| Multi-line string | `"""` … `"""` | `string`; common indentation (that of the closing quotes counts, blank lines don't) and the first newline are removed |
| Text in which nothing is special | `#"\d+ "quoted" $5"#`, `#"""` … `"""#` | `string`; no escapes, and no values can stand in it. With `"#` inside: one more `#` on both sides |
| Char | `'a'` `'\u{1F600}'` | `char` |
| Color | `#2bc0de` `#2bc0dec0` | `Color` |
| Bool, empty | `true` `false` `none` | `bool`, `T?` |
| Collections | `[1, 2]` `["a": 1]` `[]` `[:]` | `List<T>` `Map<K, V>` |

A unit suffix must touch its number. `50%` is the ratio 0.5 and `1.2x` is 1.2; `10 % 3` with spaces is remainder.
A `%` directly after a number literal is always a ratio.
`b` is one byte, `kb` 1,000, `mb` 1,000,000 and `gb` 1,000,000,000; `0b` alone is zero bytes, and in front of a digit it begins a binary number. A member of a negative number needs parentheses: `-5.abs()` is an error, `(-5).abs()` and `-(5.abs())` are not.

String escapes: `\n \r \t \\ \" \' \0 \$ \u{…}`. `$` starts interpolation only before a letter, `_` or `{`;
`$name` takes one identifier that is not a keyword, and anything longer needs `${…}`, which stays on the line in a `"…"` string.

**Line breaks.** A statement ends at a line break when the next token can't continue it. Continuing tokens on
a new line are `.`, `?.`, `??`, `else`, and every binary operator except `-` (inside `( )`, `[ ]` and `${ }` also `-`). A statement `if`
or `match` ends at its last `}`. A call's `(`, an index's `[` and a
children `{` must be on the same line as what they follow. `;` may separate statements on one line; the
formatter gives each a line of its own, except in a short `when a { set b = c; set d = e }`. Two statements may share a
line without `;` when the first ends with `)`, `}` or a string, and the second starts with a hard keyword, `provide`,
`expect`, `go`, an upper-case name or a string (this is what lets `Row { Icon(.star) Text("Starred") }` work).

**Separators in braces.** On one line, commas separate the things of a list: fields, cases, the arms of a `match` and the
tokens of a theme, as in `enum Size { case small, case large }`, `match n { case 0 => 1, case _ => 2 }` and
`color { accent = #ff0000, focus = #00ff00 }`. A comma after the last one is allowed. On lines of their own nothing has to
stand between them, and the formatter removes what does. Statements, and `set`, `use` and `when` in a style, take `;`
instead, because such a block often stands between the commas of a call.

## 3 Types

| Type | Meaning |
|---|---|
| `bool` `char` `string` | `string` is immutable text; positions and `count` are in Unicode scalar values |
| `int` | 32-bit signed on every target. Overflow stops the program with a source location |
| `int8 int16 int64 uint8 uint16 uint32 uint64 float32` | explicit sizes, mostly for interop and kernels |
| `float` | IEEE 754 binary64 |
| `float2` `float3` `float4` | structs of the library with the parts `x`, `y`, `z` and `w`, each a `float`: colors in numbers, directions, shaders |
| `px fr deg Duration Ratio ByteSize` | dimensions; each is its own type |
| `Color` | sRGB with alpha, 8 bits per channel, built with `oklch(l, c, h)`, `rgb(r, g, b)`, `#rrggbb` |
| `T?` | optional: `none` or a value. `x.map(f)` with an `f` that gives a `U?` is a `U?`, not a `U??` |
| `Result<T, E>` | `.ok(T)` or `.error(E)` |
| `List<T>` `Map<K, V>` `Set<T>` | values; assignment copies (copy-on-write). `[1, 2]`, `["a": 1]`; a list literal where a `Set` is expected makes a set. `Map` and `Set` iterate in insertion order, which `==` ignores |
| `(A, B)` | tuple; `.0`, `.1` |
| `(A, B) -> R`, `async (A) -> R` | functions |
| `View` | a piece of interface. `View` may be empty |
| `image` | a picture: `asset("logo.png")`, `image.url("https://…")`, `image.bytes(data)` for the bytes of a file, `image.pixels(data, width: 2)` for four bytes of each pixel, which `await image.decode(data)` reads from a file, `image.values(numbers, width: 2)` for one `float32` of each |
| `void`, `never` | no value; does not return |

**Values.** Every value is immutable; `var` and `state` are slots that hold values. `list[2].name = "x"` on a
`var` replaces the slot's value. There are no references, no identity, no cycles, and no weak references.

**Dimension arithmetic.** `d + d`, `d - d`, `-d`, `d * number`, `number * d`, `d / number`, `d / d` (gives
`float`), `d % d`, comparisons, `min`, `max`, `abs`, `clamp`. `Ratio` also multiplies any dimension and acts as a `float` in
arithmetic. Everything else (`44px + 2`) is an error.
`px`, `deg` and `Duration` go to a multiple of a step with `d.floor(to: 8px)`, `d.ceil(to: …)` and `d.rounded(to: …)`. Without
`to` the step is `1px`, `1deg` or `1s`. Halves go away from zero, as in `x.round()`.
Angles are `deg`: `sin`, `cos` and `tan` take one, and `atan2`, `atan`, `asin` and `acos` give one, as in `dy.atan2(dx)`.
`angle.radians()` is the number of radians, and `deg.radians(x)` the way back. On a `float`, `sin`, `cos` and `tan` take
it as a number of radians.

**Several numbers at once.** `Point`, `float2`, `float3` and `float4` have `a + b`, `a - b` and `-a`, and `*` and `/` with a `float` on the right, for
`*` also on the left: `(a + b) * 0.5`. Each works on the parts one by one. Two `float2`, `float3` or `float4` also multiply part by part; two
points don't, because the product of two lengths is no length. `dot`, `length`, `normalized` and `mix` are members of `float2`, `float3` and
`float4`.

**Operators for types of one's own.** A struct or an enum has an operator if it has a function with the sign as its name:
`func +(other: Money) -> Money`. What stands before the sign is `self`. The signs are `+ - * / % & | ^`, and `-` and `!` in front. `a += b` stays
`a = a + b`, `==` compares the parts, and `<` comes from `Comparable`. Such a function has no effects, and stands in the package of its type.
`+`, `%`, `&`, `|` and `^` give one of the two types beside them. A type can have several functions for one sign with different operands, one of them
for a number: beside `price`, `2` becomes what that one takes. `n * v` means `v * n`, and `n + v` means `v + n`. A trait can ask for a sign, and an
`extend` leaves out one that the type has already. The rules are in [operators.md](operators.md#3-rules).

**Implicit conversions** (the complete list, applied only where a type is expected):
`T → T?`; integer → wider integer; `int` and smaller integers → `float`; `Ratio → float`; a refinement type → its base;
`never → T`; and the style conversions `px | Ratio | fr → Extent`, `px → Insets`, `px → Corners`, `Color → Paint`,
`Color → Border` (1px), `bool → Tristate`, `bool? → Tristate` (`none` is `.unset`), `bool → fr` (`fill: true`), `string → Label`, `string → View` (a `Text`), component call → `View`.
Also `int` and `List<Extent>` → `Tracks` (`columns: 3`), `int` → `ColumnSpan` (`column_span: 2`) and `float32 → float`. Operands of arithmetic are never converted: with `count: int`, `count * 1.5` is an error and `float(count) * 1.5` is right.
Literals take the type that is expected, or that of the other side: `const half: float = 1 / 2` is 0.5. So does what stands in a written list, map or tuple beside `==`: `names == ["a"]` also compares a `Set<string>`, and `averages == [0.5, 1]` a `List<float?>`. If both sides are written out, the right one takes the type of the left one.
Calling a type converts without loss: `float(n)`, `int64(n)`, `px(x)`. Everything lossy has its own name: `x.round()`, `x.floor()`, `x.ceil()`, `x.truncate()` return `int` and stop on
overflow; every integer type has `I.from(x)`, which returns `I?`.

**Structs**

```mosaic
struct Track {
  id: int64
  title: string
  length: Duration = 0s
  cover: image? = none

  const empty: Track = Track(id: 0, title: "")
  static func demo() -> Track = Track(id: 1, title: "Demo")
  computed minutes: float = length / 1min
  func describe() -> string = "$title, $length"
  mutating func rename(to: string) { title = to }
}
```

Fields on one line need nothing between them, and the formatter writes a comma: `struct Person { name: string, photo: image? = none }`. Construct with `Track(id: 1, title: "Intro")`. Arguments may be positional in declaration order, but names are
idiomatic. `track.with(title: "Outro")` returns a changed copy.
`private` in front of a field, constant, `computed` or function means that only the module of the declaration knows it (`export.private_member`); its tests and templates do, too. It stands before all other words: `private static func`.
A struct with a private field that has no default is made only in its module, which has a function for others: `static func new(…)`. If all have one, others make it without them. It is `Codable` only if its module says so with `extend Token: Codable { }`, because JSON shows every field. `==` still compares all fields. An enum's cases and what belongs to a trait can't be private. In a method, fields and other methods can be used without `self.`.
`computed` members are read without parentheses. Only a `mutating func` may assign to `self` and its fields, and it can only be called on a `var` or `state`
(or a path into one, also through `?.`); it means "compute the new value and store it back", so other copies are unaffected. Arguments are evaluated first, then the current value is taken. `Type.name` reaches constants and static functions, and `.name` does where the type is expected.

**Enums** have cases with optional payloads: `case failed(E)`, or labeled `case moved(from: Point, to: Point)`. A part can have a default, `case heading(words: string, number: string = "")`, which `json.decode` uses as well.
Write `.failed(e)` where the type is known, `Load.failed(e)` elsewhere. Enums whose cases have no payload also have
`Step.cases`, the list of them, and `step.name`.

**Generics.** `struct Pair<A, B>`, `func first<T>(items: List<T>) -> T?`, constraints `<T: Comparable + Describable>`.
Type arguments are inferred, or written `parse<int>("4")`: `<` directly after a name begins them when what follows reads as types, `>` and `(` or a children block. Generic code is specialized per type.
A type argument also follows from the trait of another one: for `func ending<P, S: Puzzle<P>>(of: S)`, `ending(net)` finds that `P` is `int` if
`Net` has one implementation of `Puzzle`, `Puzzle<int>`. With several, nothing follows. A trait has functions, constants (`const sides: int`) and types (`type Item`, given by `type Item = string`, used as `S.Item`, and with defaults, `type Output = Self` and `trait Scaled<By = Self>`; details in [traits.md](traits.md)).

**Traits** declare methods; `extend Track: Describable { … }` implements one, and `extend Track { … }` adds methods.
Implementing a trait requires owning the trait or the type (package level). Functions added to a type of another package are visible only in the package that adds them. Built-in traits, implemented automatically when every
part qualifies: `Equatable` (`==`), `Hashable` (map keys), `Codable` (`json`). `Comparable` is automatic for numbers, dimensions,
strings, chars and tuples and otherwise implemented with `func compare(other: Self) -> Order`. `Describable` lets a value appear in
string interpolation; numbers, dimensions, strings, chars and bools have it built in.

**Refinement types.** `type Percent = int where self >= 0 && self <= 100`. A value flows into `Percent` only when the
compiler proves the condition from what it knows at that point (constants, ranges, enclosing conditions, refinement types of the inputs), by linear arithmetic, so that the answer never depends on how clever a version of the compiler is.
Otherwise it is an error whose fix suggests `Percent.from(x)` (gives `Percent?`) or `clamp`. At foreign boundaries the
check runs at run time.

**Lists of a fixed length.** `float32[16]` is `List<float32> where self.count == 16`, and `float32[4][3]` four lists of three. It goes wherever a list goes. Literals, `List.filled`, `map`, `reversed` and `sorted` prove
the count; `xs[i] = …` and `xs.swap(i, j)` keep it. An index written as a number that is outside is an error.

**Aliases.** `type Handler = (Track) -> void`. An alias is the same type.

## 4 Expressions

Precedence, loosest first. All binary operators are left-associative except comparisons, which don't chain.

| Level | Operators |
|---|---|
| 1 | `x => e` lambda, `forall` / `exists` |
| 2 | `??` |
| 3 | `\|\|` |
| 4 | `&&` |
| 5 | `== != < > <= >= is in` |
| 6 | `..` (inclusive) `..<` (excludes the end) |
| 7 | `\|` on integers |
| 8 | `^` |
| 9 | `&` |
| 10 | `<< >>` |
| 11 | `+ -` |
| 12 | `* / %` |
| 13 | prefix `- ! await spawn` |
| 14 | postfix `f(x)` `a.b` `a?.b` `a[i]` `e?` |

- `if` and `match` are expressions: `let tint = if on { color.accent } else { color.line }`. The value of a braced
  branch is its last expression. An `if` without `else` has type `void`.
- `a ?? b` gives `b` when `a` is `none`. `a?.b` gives `none` when `a` is. Postfix `e?` returns early from the enclosing function with the
  `none` or `.error(…)`. If the function's error type is an enum with exactly one case holding the inner error type, `?` wraps it.
  A `?` at the end of what `await` waits for applies to the result: `await f()?` is `(await f())?`.
- `a + b` joins two strings, and `text += part` appends. Other types go into a string by interpolation only.
- `x is .failed` and `x is .failed(_)` test a pattern. `x in list`, `x in 1..5` test membership.
- `if let track = selected { … }` runs when an optional has a value; `if let .failed(e) = load { … }` matches a pattern. Conditions
  can be joined: `if let a = x, a > 3 { … }`.
- `match`:

```mosaic
import std.http.{HttpError}

func label(load: Load<int, HttpError>) -> string = match load {
  case loading => "Loading"
  case failed(.timeout) => "Timed out"
  case failed(e) => "Failed: ${e.message}"
  case ready(n) if n > 99 => "99+"
  case ready(n) => "$n"
}
```

  Patterns: literals, ranges, `_`, `none`, enum cases (`.failed`), names (which bind), tuples, and `a | b`. Without a dot, a word is a case only at
  the top of an arm, with its alternatives behind `|`, and after `is`: `case failed(e)`, `x is failed`. Everywhere else, that is after `let`, `var` and `for`,
  in conditions and inside of parentheses, it is a new name, and a case has its dot: `if let .failed(e) = load`, `case failed(.timeout)`, `case (.idle, _)`.
  A new name that is called like a case of the type gets a warning where the pattern may fail (`match.new_name`), and so does an unused one that is called like a constant (`match.constant`). At the top of an arm for an enum,
  a word that is not a case is an error, so a misspelled case can't become a catch-all.
  A guard is never a lambda, so its `=>` starts the arm. In a `match` on an optional, `case x` binds the value inside. After `match name { case none => …`, `name` itself isn't `none` in the arms below, if nothing can be assigned to it: `case _ => name.upper()`. An arm is `case p => expression` or `case p { … }`. `match` must cover every value.
- Lambdas: `x => x + 1`, `(a, b) => a + b`, `() => 0`, `(x: int) => x`, `x => { let y = x * 2; return y }`. A lambda returning `View`
  has a view block as its body. Lambdas capture values: of a `var` its value at that moment (`lambda.stale` warns when it is assigned later and the lambda can be kept, so not for `xs.map(x => x * n)`: a pure function gets it for a parameter with a function type, and nothing that is left after the call contains a function or `View`), and they can't assign it.
  A function value of a type that gives nothing (`() -> void`) or is `async` counts as an effect when called; one that gives a value must be pure (`effect.hidden`).
  The values that a function type takes can have names for those who read it: `cell: (left: T, right: T, at: int) -> R`. They are no part of the type.
  One that takes a `Canvas` must be pure too, also if it gives nothing: `(Canvas) -> void` only paints.
- Integer `/` truncates toward zero and `%` has the sign of the left side. Dividing an integer by zero stops the program. `float` follows IEEE 754. `x.multiply_add(y, z)` is `x * y + z`, rounded once.
- Stopping (overflow, bad index, `panic("…")`) ends the program with the message and source location. It cannot be caught. `on stop(problem) { … }` in the `app` (18) is a last moment to save something, not a way back.
- `xs[i]` stops when `i` is out of range, `xs.get(i)` gives `T?`. `i` can have any whole number type, such as `uint32`, and so can the positions of `slice`, `insert` and `remove`. `map[key]` gives `V?`. `map[key] = v` adds or replaces, keeping the position of an existing key; there is no `map[key] += 1`, since the entry may be missing. `map[key]?.n += 1` changes a part of an entry that is there.
- `wrapping_add`, `wrapping_sub`, `wrapping_mul`, `saturating_add`, `saturating_sub` are the explicit alternatives to checked arithmetic, as members of all whole numbers: `h.wrapping_mul(31)`.
- For bits, all whole numbers have `count_ones()`, `leading_zeros()`, `trailing_zeros()`, `rotate_left(n)` and `rotate_right(n)`. `uint8.wrapping(x)` takes the lowest bits of a larger number. `x.to_bits()` and `int.from_bits(b)` go between a signed number and the same bits without a sign.

## 5 Statements and functions

```mosaic
import std.json

async func save(note: Note) -> Result<void, SaveError> needs { files, clock } {
  let started = clock.now()
  var tries = 0
  while tries < 3 {
    if await files.write("notes/${note.id}.json", json.encode(note)) is .ok { return .ok }
    tries += 1
    await clock.sleep(100ms * tries)
  }
  return .error(.gave_up(after: clock.now() - started))
}
```

- `let` binds, `var` makes a slot. A type is optional when there is an initializer. `let (a, b) = pair` destructures.
  `let user = session.user else { return }` leaves early when an optional is `none`.
- Assignment targets are slots and paths into them: `x = 1`, `items[0].done = true`, `+= -= *= /= %= &= |= ^= <<= >>=`. Indexes are evaluated once, from left to right, then the right side; the rest of the slot keeps what that changed.
- `page?.count = 3`, `page?.count += 1` and `page?.press()` change what is in an optional, and do nothing if it is `none`: then the right side and the arguments aren't evaluated either. The same goes for an entry of a map, `pages["a"]?.count = 3`.
  If the value is gone when the right side or the arguments are there, nothing changes. `page?.pop()` gives an optional, as `page?.count` does. `bind page?.title` isn't possible, since a new value could have nowhere to go.
- `for x in xs { … }` over lists, sets, ranges, strings (chars) and maps (`for (k, v) in m`); `xs.enumerated()` gives `(index, item)`.
- `while`, `break`, `continue`, `return`, `defer e` (runs when the enclosing block ends, after the result is computed, last first; it can't contain `return`, `?` or `await`).
- A function body is `= expression` or a block. A block needs `return` to give a value; the compiler offers a fix when it is missing.
- Parameters may have defaults, which can use tokens and names of the module but not other parameters. Arguments are positional or `name: value`; positional ones come first.
  `save("a", true)` gives the warning `call.unnamed`, because nobody sees there what is true: `save("a", overwrite: true)`. A single argument is free, as in `set_bold(true)`, and so are structs and cases in a list or map that is written out, `[Todo("Pack", false)]`, which are the rows of a table.
  `area(height, width)` for `func area(width: int, height: int)` gives `call.swapped`, because each argument has the name of the other's parameter. If that is meant, the names say so: `area(width: height, height: width)`. It is free in `area` itself, in a lambda `(a, b) => order(b, a)`, and beside the same call the straight way.
- Functions are pure unless they declare `needs { … }`, belong to a component or service, or are extern without `pure`.
  Views, `computed`, `spec`, theme and default-value expressions may only call pure code. The first value of a `state` may also ask a service (`state today = clock.now()`), since it is evaluated once.
- Painting and arranging are pure, except that `paint` paints on its canvas and `arrange` calls `place`. A function with a parameter `Canvas` may paint on it without `needs`, and can be called only by those who have one: `func dot(canvas: Canvas)`.
- The parameters and result type of a `func` are always written.

## 6 Items

`import const func struct enum type trait extend component template theme context service layout draw gesture platform extern
kernel test explore app`. `export` makes an item visible to other modules, and in a library build to host languages. What it names must be exported too (`export.private_type`). The members of an exported type or service are visible with it, except for those with `private`, which may name what isn't exported.

**Imports.** `import cards.track_row.{TrackRow, Track}` names a file `cards/track_row.mos` under the package's source root.
`import icons` binds the module name, used as `icons.play`. A path that begins with `std` is a public module of the library, and no folder, no dependency and no file of a package with other modules can be called `std`. Any other first segment is looked up as a local module, then as a dependency from `mosaic.toml`. `import x.{A as B}` renames.

**The library.** 59 names are known without an import, the *prelude*: the basic types and types of literals, `List`, `Map`, `Set`, `Result`, `Load`, `View`, `TextPart`, the traits behind operators and bounds, `image` and `asset`, `min`, `max`, `run`, `panic` and `print`, the views without a look (`Row`, `Column`, `Box`, `Grid`, `Flow`, `Scroll`, `Spacer`, `Text`, `Span`, `TextInput`, `Image`, `Icon`, `Layer`, `Router`), and `Border`, `Font` and `Transition`. Every other name lives in exactly one public module, such as `std.ui`, `std.style`, `std.time` or `std.json`, and is imported from there. Nobody looks modules up: `mosaic fix`, the editor and every message write the import. `mosaic docs std` lists the modules.

- The files that the library is made of, such as `ui.markdown_blocks`, can't be imported, and `std` has no items of its own. `std.prelude` has the names of the prelude and the services, for a file with a name of its own in their place.
- Services such as `clock`, and the context `locale`, are found behind words: after `consume`, `needs`, `provide` and `with`.
- `import std.icons.{icons}` is a list of every icon with its `name`, for a program that lets people choose one. A program that doesn't name it gets only the icons that it uses.

**For later additions:** a name joins the prelude only if the language itself knows it, if nearly every program needs it, if it is a view without a look, or if a view without a look can't be used without writing it. When in doubt it is imported.

**Looking names up.** A name is looked up among locals, built-in types, parameters of types and templates with the functions of the theme, members, the module with its imports, facts such as `dark`, groups of tokens that the module knows, the prelude, and in tests, explorations and the `app` the services of the library, in this order. For `a.b`, the first of these whose `a` has a `b` decides: with `import std.code`, `code.parts` is the function, and `code.word` the color. An inner name may hide an outer one without a word, so a program never has to avoid a name of the library, and a new name there changes no program. Modules may import each other in cycles; constants may not depend on each other in cycles.

**Constants** `const max_items: int = 50` are evaluated at compile time and must be pure. One that would stop is an error.
A call of a `const func` with constant arguments is evaluated then too, wherever it stands, and only once: `Regex.of("a(b")` in a function is an error there, and `Regex.of(typed)` runs as always.

**Files of the package.** `asset("logo.png")` is a picture that comes with the program, `asset.text("notes.md")` the text of a file, `asset.bytes("form.pdf")` its `Bytes`, `asset.value<Menu>("menu.toml")` the value in it, and `asset.names("chapters")` a `List<string>` with the files in a folder and in those below it, as `more/end.md`, sorted by code points. Only what systems put there by themselves is left out: `.DS_Store`, `Thumbs.db`, `desktop.ini` and names that start with `._`. All of them are constants. The path is known while the program is built: it is made of constants, and of what a `for` around it gives that goes through a constant. So `asset.names("photos").map(name => asset("photos/$name"))` is a `List<image>`, and `for name in names { Image(asset("photos/$name"), label: name) }` shows them. Conditions don't count: a path in an `if` in the `for` is read for every item. A function that opens a path from its parameter can only be called with something that is known, and a component gets the picture and not its name, since a property isn't known. Everything else is `asset.constant`. A path starts at the folder of `mosaic.toml`, or that of a single file, has `/` between its parts and the capital letters of the file, and can't lead out of the package, also not through a link, which counts for everything in a folder of `asset.names` too. The folder of the package itself has no path: `asset.names("")` is a mistake. All but pictures are read while compiling and are part of the program, so nothing is read while it runs. A file that is read has at most 1 MB. A text is UTF-8; a byte order mark at its start isn't part of it. In a package that another one uses, paths mean its own files.

**Values in files.** `asset.value<T>` reads a file that ends with `.json` or `.toml`, and gives what `json.decode<T>` gives for the same data. `T` is written or expected, and can't depend on a type parameter of a function: otherwise it is `asset.type`. As a `const` the value is made once, and in a function at each call, like a list that is written there. A mistake is `asset.content` at its place in the file, with the call as the second place. Up to 20 of them are reported at once, and up to 20 values that a refinement type refuses. A name that `T` doesn't have, a name that is there twice, and items that nobody reads are warnings with the same code, because these files are written by hand. If a name is unknown and one that is most like it is missing, that is one error, with a fix. The rest holds for the form of the file:

- Lists and objects are at most 100 levels deep. JSON has no comments and no comma after the last item, and no text in it may have half of a character, such as `"\ud83c"`.
- A TOML file is a table, so it can't be read as a list, which is `asset.type`: write `[[dishes]]` before each item, and read a struct with `dishes: List<Dish>`. A date or time without quotes is the same as with them, for `Date`, `Time`, `Instant` and `string`.
- Where `T` has an `image`, the file has a text. An address that has `://` in it, or begins with `data:` or with `/`, is the picture at this address, as `image.url` gives it. Every other text is the path of a picture of the package, seen from this file, so that `"photo": "mug.jpg"` in `menu/dishes.json` is `asset("menu/mug.jpg")`. It is checked like that one, and comes with the program. While the program runs, JSON has no pictures: `json.decode` and `json.encode` don't take a type with an `image` in it.

**Folders of texts.** `markdown.files<T>("posts", at: name => "/blog/$name")` reads all files that end with `.md` or `.MD` in a folder and in those below it, and gives a `List<markdown.Document<T>>` in the order of `asset.names`. The folder is a path like that of `asset.names`, and `T` is known like that of `asset.value`. A folder without such a file is an empty list and a warning, `asset.missing`. `Document<T>` has:

| Field | What it is |
|---|---|
| `file` | The path in the package: `posts/2026/rice.md` |
| `name` | The path in the folder without the ending: `2026/rice` |
| `address` | What `at` makes of the name, or empty without `at` |
| `title` | `title` in the head. Without it the heading of level 1, if the text begins with one, without its Markdown. Otherwise the name |
| `head` | A `T`, which is what stands between two lines `---` at the top of the file |
| `text` | The rest without the empty lines at its start, and without a heading of level 1 at its start that says the same as `title` |

- **The head** is a part of YAML: `name: value` in each line; a list as `[a, b]`, or with `- a` in the lines below, which needn't be indented; and one level of names below a name, each indented by two spaces. A text can have quotes: in `"…"`, `\"`, `\\`, `\/`, `\n` and `\t` mean what they mean in JSON, and in `'…'` two `'` are one. It needs them if YAML would do something else with it: if it begins with one of ``& * ! | > { } % @ ` # , [ ] ?`` or `- `, ends with `:`, has `: ` or ` #` in it, or is `~` or `-`. All else that YAML can do is `asset.content`, comments and texts over several lines among it.
- **The type says what a value is.** One without quotes is a number for an `int`, a text for a `string`, and `true` or `false` for a `bool`. So `title: 2026` can be a text, and `country: no` is never `false`. For a `Json` it is a text. One with quotes is always a text. All else is as for `asset.value`: dates, cases, pictures seen from the file, defaults, warnings for names that `T` doesn't have. A name with nothing behind it is as good as no name. `title` can always be there, whether `T` has it or not.
- A file without a head is read with an empty one. If fields are missing that have no default and no `?`, that is one mistake at the first line of the file, which names all of them.
- **Links**: with `at`, the path of another file of the folder becomes its address, together with what stands behind `#` or `?`: `[beans](beans.md#cooking)` leads to `/blog/beans#cooking`. The path is seen from the file with the link. Every other link stays as it is. One to a file with the ending `.md` that isn't in the package is a warning, `asset.missing`, at its place in the file, unless its path leads out of the package.
- **Pictures**: the address of a picture whose path is seen from the file, as in `![A pot](rice.jpg)`, becomes the one that `image.url` shows on the target, and the picture comes with the program. One that isn't there is a warning, `asset.missing`, at its place in the file. An address with a name, as in `[pot]: rice.jpg`, is one of a picture if it has the ending of one. An address of the web stays, and so does one that begins with `/`.

**Folders outside of the package** have a name in `mosaic.toml`:

```toml
[assets]
guide = "../docs/guide"
```

All paths that begin with `guide/` lead into this folder then, for all five functions, and can't lead out of it. The name can't be that of a file or folder beside `mosaic.toml`. Only the package that is built can have `[assets]`. In a package that another one uses, it is `asset.outside`, since that one comes without what is around it, and a stranger's package has nothing to look for there.

**Package file.** `mosaic.toml` holds name, version, dependencies and native link settings. It is optional: a single file is a package. Sources are in `src` unless `source` says otherwise.

`edition = "2027"` at the top says with which rules of the language the package is written. `mosaic new` writes it, and a package without it has those of `"2027"`, also when there are later ones. `"2027"` is the only edition that exists, so today the key promises something and changes nothing: a later edition may have other rules, and this package keeps its own. An edition that a `mosaic` doesn't know is a mistake that names those it knows, and says that a later one needs a newer `mosaic`. Each package has its own, whatever the one that uses it says.

`language = "de"` at the top is something else: the language that the texts of the package are written in ([languages.md](languages.md)).

`renderer` at the top says what programs with a window are painted with: `"gpu"` or `"software"`. Without it, the [build](native.md) decides.

`max_script` at the top says how large the script of a page may be: `"12.5 kB"`, a number of bytes, or `0` for a page without a script. `mosaic build` says what needs more. `--max-script` decides for one build.

`[publish]` holds what packages for systems and stores say about a program, each only needed by what shows it: `publisher`, `maintainer = "Ada Example <ada@example.com>"` (without it there is no `.deb`), `summary`, `description`, `website`, `copyright` and `category`. `[publish.permissions]` has a sentence for each permission that people are asked for, such as `contacts = "To invite somebody you know."`. The reasons for the camera, the microphone and the place of the device are in `app` ([design](asks-the-system.md#why-the-program-asks)). The title, icon and identifier are in `app`, and languages follow from the translations.

`[standards]` says what the program is to meet. With `wcag = "2.2 AA"` or `"2.1 AA"`, each `access.…` warning is an error, also in the packages that the program uses. `lighthouse = 95` is a whole number from 1 to 100, and nothing measures it before `mosaic audit` is there. Only the package that is built decides. [standards.md](standards.md) has the rest.

```toml
name = "mail"
version = "1.2.0"

[dependencies]
charts = { git = "https://github.com/ana/charts", version = "2.1" }
shared = { path = "../shared" }
```

A version names a tag (`2.1`, `v2.1.0`) and means "this or a later compatible one". Of all versions asked for in a build, the newest is used, and never anything newer than what somebody asked for. So the same files give the same build, without a solver.
A dependency with foreign code, its own or that of one of its dependencies, is allowed with `foreign = true`. Without it, `package.foreign` warns.
Two incompatible major versions can be used side by side. `mosaic.lock` records commits and hashes.

**Annotations.** `@allow(name.unused, "why")` in front of a declaration, a member, a statement or a view leaves out one warning there, but not in the braces of what follows. An unknown name, the name of an error and a missing reason are errors (`annotation.argument`), and one that isn't needed is a warning (`annotation.unused`). Other annotations don't exist yet.

## 7 Components

```mosaic
import std.ui.{ErrorNote, Skeleton, TextField}

context locale: string = "en"

component TrackList {
  property album: int64
  property compact: bool = false
  property children: View
  event play(track: Track)
  event share?(track: Track)
  consume locale
  state query = ""
  computed shown = tracks.value.or([]).filter(t => t.title.contains(query))
  async computed tracks = fetch_tracks(album)

  Column(gap: space.sm) {
    TextField(label: "Search", value: bind query)
    match tracks {
      case loading => Skeleton(rows: 6)
      case failed(e) => ErrorNote(message: e.message, on retry => tracks.reload())
      case ready(_) {
        for track in shown key track.id {
          TrackRow(track: track, on play => play(track))
        }
      }
    }
    children
  }

  watch query needs { clock, analytics } {
    await clock.sleep(300ms)
    analytics.log("search", query)
  }

  mount needs { audio } {
    let session = audio.open_session()
    defer session.close()
  }
}
```

| Member | Meaning |
|---|---|
| `property name: T [= default]` | Input from the parent. Read-only here. Without a default it is required, except for a `View`, which is empty then |
| `event name(p: T)` | Output to the parent, called like a function. Leaving it unhandled is an error at the use site. Only `click()` needs no handler where `href` is given |
| `event name?(p: T)` | Optional event; calling it with no handler does nothing. `name != none` says whether there is one; `on name => name()` hands on an event of the component around it, and counts only if that one is handled |
| `state name[: T] = e` | A slot owned by this instance. `e` runs once, when the instance is created |
| `computed name[: T] = e` | Pure and cached; always up to date when read |
| `async computed name = e` | `e` is a call to an async function. Gives `Load<T, E>` (`E` is `never` if the function returns no `Result`). Reruns when its inputs change, cancelling the old run. Has `.value` (the last `ready` value, kept while reloading) and `.reload()` |
| `consume name` | Reads a context, or uses a service anywhere in the component |
| `watch e [needs …] { … }` or `watch e => s` | Runs after `e` changes, cancelling its previous run. Doesn't run at creation |
| `mount [needs …] { … }` | Runs once after the first layout. `defer` inside runs when the instance is removed |
| `semantics(role: …, label: …)` | Accessibility of the root view |
| `page(title: …, description: …)` | What is true of the page it is shown on, and the title of the window. Of several components the innermost counts. Also `picture`, `listed`, `about` and `also` ([websites.md](websites.md#4-what-a-page-says-about-itself)) |
| `func`, `async func` | Local helpers that may read and write state |
| `spec { … }` | See [Specs](#14-specs) |

- Exactly one root view follows or mixes with the members. It may be an `if`, `match` or `provide`; branches that show nothing are fine.
  A component with a `mount` or `watch` needs none: it works in the background, takes no place, and a `gap` doesn't count it.
- The first declared property may be passed without its name: `Text("Hi")`, `Image(photo, label: "Ana")`.
- Children in braces fill the property `children: View`. Other `View` properties and view functions are slots: `Card(header: Text("Q3")) { … }`,
  `property row: (T) -> View` is passed as `row: track => TrackRow(track: track)` and used as `row(track)`.
- A `View` property without a value is empty. Use `View?` with the default `none` to know whether one was given.
- Property defaults may use tokens and other properties.
- **`bind`** `value: bind query` passes the value and accepts changes back. A property `p` is bindable when the component declares
  `event change(p: T)` or `event p_change(…: T)`, and `T` fits the target. The target is a path into this component's state, or a bindable property of its own (which forwards the event).
- Handlers and functions always see current state; they run as part of the component, not as copies of it.
- `History<T>` of the library is a value that can go back: `step()` before a change, `undo()`, `redo()`, `can_undo`, `can_redo`. `TextRange` and `EditedText` are for texts
  that a program edits itself (`std/core/editing.mos`).
- Within a component, `name` finds locals, then members, then the token groups (`color`, `space`, `font`, `radius`, `shadow`, `motion`, `code`, and
  groups an app adds), then module names. A member can have the name of a group: `color.accent` is the token if the group has an `accent`, and `color` alone or
  `color.faded(50%)` is the member. A package knows the groups of the library, its own, and those of the packages that it depends on, so a group `size` of a program changes nothing in them.
- Component generics: `component Picker<T: Equatable> { property options: List<T> … }`.
- A pure function returning `View` is a component without state: `func dot(tint: Color) -> View = Box(width: 8px, height: 8px, radius: 4px, background: tint)`.

## 8 Views

A view block contains: component calls, string expressions (become `Text`), other `View` expressions, `if`/`else`, `match`, `for`, `let`, and `provide`.
A `let` in it keeps the value that the views were updated with last, also when a handler, a function value or a task reads it: after `left = 100`, a `let few = left` is still the old number, until the views are updated. A `state` and a `computed` are always what they are now.

```mosaic
import std.ui.{Base}

component Rows {
  property items: List<Item>
  state open: int? = none

  Column {
    for item in items key item.id {
      let expanded = open == item.id
      Row(gap: space.sm, on click => open = if expanded { none } else { item.id }) {
        Icon(if expanded { .chevron_down } else { .chevron_forward })
        item.name
      }
      if expanded { Text(item.detail) }
    }
  }
}
```

- `for` needs `key` when anything in its body has something to lose: state, a transition, a text field, a gesture or a provided service with state, also in views that are arguments. Otherwise, and for ranges of integers and the `indices` of a list, position is the key. Two items with the same key are told apart by their order, and the tools report them (`view.duplicate_key`).
- `provide locale = "fr" { … }` sets a context for everything inside. The `{` after its value, also after a lambda, opens this block.
- Views are data describing the screen. Building one twice makes two instances.

**Built-in views** (implemented by each target; everything else in the standard library is Mosaic source):

| View | Purpose |
|---|---|
| `Row` `Column` `Box` `Grid` `Flow` | Containers: horizontal, vertical, layered, two-dimensional, wrapping |
| `Scroll` | Scrolls its content along `axis` |
| `Text` `Span` | Text; `Span`s inside a `Text` style parts of it |
| `TextInput` | Unstyled text editing, one line or many. `selection: bind range` says and sets what is selected, in characters as `slice` counts them. With `multiline` and `enter_submits`, Enter submits and Shift+Enter begins a line |
| `Image` `Icon` | Pictures and vector icons |
| `Layer` | Shows content above everything, anchored to its parent or the window |

`Box` with nothing inside is a plain rectangle. `Spacer()`, `Divider()`, `Button`, `TextField`, `Dialog` and the rest are library components.

### Universal arguments

Every view accepts these, including your own components, where they apply to the root view and win over what the root view sets itself.

| Group | Arguments |
|---|---|
| Size | `width height: Extent`, `size` (both), `min_width max_width min_height max_height: Extent` (a length, a percentage or `.hug`, but no share of the free space), `fill: true \| 2fr` (fill the parent's main axis), `aspect: float` |
| Place in parent | `align_self`, `offset_x offset_y: px` (moves without affecting layout), `z: int`, `column_span: 2 \| .all`, `row_span: int`, `sticky: .top` |
| Look | `background: Paint`, `border: Border` (and `border_x border_y border_top border_bottom border_start border_end`), `radius: Corners`, `shadow: Shadow`, `opacity: Ratio`, `blur backdrop_blur: px`, `clip: bool`, `cursor`, `blend` |
| Transform | `scale: float`, `rotate: deg`, `transform_origin` |
| Text defaults | `color: Color`, `font: Font`, `text_align` — inherited by everything inside. Nothing else is inherited |
| Motion | `animate: Motions` (animates changes to this view's own look and size, and its place when siblings come, go or change their order), `enter: Transition`, `exit: Transition`, `shared: string` (moves between places with the same name). `Motions` has a motion for each part of a view: `place`, `size`, `color` and `opacity`; a `Motion` is the same for all. An `enter` with `repeats: .forever` or `.back_and_forth` keeps going without running any code, for spinners and the like |
| Meaning | `role`, `label: Label`, `hint`, `value_text`, `level: int`, `checked`, `selected`, `expanded`, `disabled`, `live`, `hidden: bool` (from assistive technology), `inert: bool` (nobody can use it or what is inside, and it looks the same) |
| Focus | `focusable`, `autofocus` (on a component, the first view inside that can have the focus gets it), `tab_index` (-1 can have the focus but is skipped by Tab), `focus_group: Axis?` (arrow keys move inside), `focus_ring: Color` (inherited; drawn 2px thick and 2px outside whatever has keyboard focus. `.clear` draws none, and counts for the view itself only) |
| Commands | `command: Command?` makes a view the control for a command: a click runs it before `on click`, its keys are heard, the view is `disabled` with it, and a press leaves the focus in a text field. `commands: List<Command>` only lets the keys be heard |
| Direction | `direction: TextDirection?`: the view and everything inside run this way, and code there reads it as `direction`. `none` changes nothing |
| Theme | `theme: Theme`: the view, its other arguments and everything inside use another theme, as in `Column(theme: Night)` or `theme: Studio.dark`. It has to extend the theme around it, or say all that this one says: otherwise something would be lost (`theme.lost_tokens`) |
| Tooling | `id: string` for tests and tools |

Every view also takes space inside: `pad: Insets` with `pad_x pad_y pad_top pad_bottom pad_start pad_end`. Containers add `gap: px`, `align` and `justify`.

**Transitions.** `enter` runs when a view is added to something that was already there, and `exit` when it is taken out of something that stays. What arrives or leaves together with its surroundings doesn't move on its own, so a new screen isn't a flurry of small motions;
`Transition(…, with_parent: true)` asks for it anyway, as for the first screen of a site. A view that is leaving no longer reacts to anything, and one that is added again under the same key turns around from where it is. With reduced motion, only opacity changes gradually and nothing repeats.
`exit` is worked out once more when the view leaves, with the states as they are then: a handler can set `goes = 300px` and take the item out of the list, and the view goes to the right. The item of a `for` keeps its last value, and so do the properties of a component that leaves. Conditions around the view prove nothing there, because they may no longer hold. If the code stops, the value from before counts.
A component that declares a property or event with one of these names gets it instead of its root view. Only what a template for `View` sets still goes to the root view.

## 9 Style

```mosaic
import std.style.{oklch, spring}
import std.ui.{Base, Button}

theme Studio: Base {
  color {
    accent = oklch(0.5, 0.19, 259)
    on_accent = #ffffff
  }
  space { md = 16px }
  font { title = Font(family: "Inter", size: 28px, line: 34px, weight: 650) }
  motion { settle = spring(stiffness: 320, damping: 30) }
}

theme StudioDark: Studio {
  look { dark = true }
  color { surface = oklch(0.18, 0.01, 259), text = oklch(0.95, 0.01, 259) }
}

template Primary for Button {
  set background = color.accent
  set color = color.on_accent
  when hovered { set background = color.accent.lighter(0.05) }
  when pressed { set scale = 0.98 }
}

template Tinted(tint: Color) for Button {
  use Primary
  set background = tint
}

component SaveBar {
  event save()
  Row(width: .fill, pad: space.md, when self.width < 480px { set pad = space.sm }) {
    Button(use Primary, on click => save()) { "Save" }
    Button(use Tinted(raw oklch(0.7, 0.2, 30)), on click => save()) { "Save a copy" }
  }
}
```

- **Tokens.** A theme holds groups of typed tokens, used as `color.accent`. Themes extend another theme, or the standard `Base` theme, so every
  standard token always has a value. A theme that adds a token gives its value for every theme of another package. Among the themes of one package, each that the app uses must have a value for it, and an `app` without a `theme` can't use such a token.
- `use StudioButton for Button` in a theme gives every button that template. Tokens stand in groups, and groups don't nest.
- **Tokens from tokens.** A token's value may use other tokens, in any order but not in circles, and the theme's own `func`s, which are private to it and to themes that extend it. Replacing a token changes everything made from
  it, including inherited tokens: `theme Orchard { look { hue = 140.0 } }` recolors the whole of `Base`. The first theme to declare a token gives its type (`hue: float = 260.0`, or from the value).
- **Dark.** `look.dark` is `true` in dark themes. When an app sets `theme` but not `dark_theme`, its dark theme is the same theme with `look.dark = true`.
- **Pairs.** A color token `on_x` is text shown on `x`, and `text`, `text_muted`, … (every token named `text` or `text_*`) are shown on `surface` and every `surface_*`. Each such pair must reach WCAG AA (4.5:1; 3:1 for `line_strong` and `focus` on surfaces). A theme that doesn't is an error, with the nearest passing color as the fix.
- **Literals.** Colors, spacing (`pad`, `gap`), radii, fonts, shadows and motion come from tokens. A literal there needs `raw` in front, otherwise the compiler warns (`style.literal`); `0px` is always fine. Structural sizes (`width: 320px`) don't need it.
- **Templates** set properties of one component type (`for Button`), or universal arguments (`for View`). They take parameters. Templates for different components may share a name; `use Small` means the one for the component it is used on. `use` applies one; several can be used, later ones win.
- **Conditions.** `when c { set p = e }` works in templates and in a view's arguments. `c` combines `hovered pressed focused focus_visible disabled selected checked`, the
  component's properties, `self.width`/`self.height` comparisons, `window.width`, `window.visible`, `window.active`, `window.full_screen`, `dark`, `reduced_motion`, `can_hover` with `&& || !`. Later rules win over earlier ones. A name of the component's own comes first, as everywhere, so after `state hovered` the pointer does nothing; there is a warning for this.
- **The whole component.** `self.hovered`, `self.pressed` and `self.focused` say whether the pointer, a press or the focus is somewhere in this component: what `hovered` and the others are for its outermost view. They are values as `self.width` is, so they also work in `if`, in `computed` and after `theme:`: `Text(title, color: if self.hovered { color.accent } else { color.text })` changes with the card around it. A template doesn't have them, because its `hovered` asks the same.
- **Precedence**, highest first: argument at the call site, then `when` rules and `set`s of templates (last `use` first), then the theme's `use … for`, then the component's own root view.
- `raw` marks deliberate exceptions so they are easy to find. It stands in front of the whole value, or in front of that of one branch: `pad: if wide { raw 7px } else { space.sm }`.

## 10 Layout model

Layout is defined by this section, not by a browser. It was chosen so that it can be computed in two linear passes, stated as linear arithmetic for proofs, and expressed exactly in CSS ([css-mapping.md](css-mapping.md)).

**Extents.** `width` and `height` have type `Extent`: `.auto` (default), `.hug`, `.fill` / `2fr`, `320px`, `50%`.
- `.hug` is the content's natural size, never stretched. `.auto` is the same but stretches when the parent's `align` is `.stretch`.
- `.fill` shares the free space of the parent's main axis by weight, and equals the parent's content size on its cross axis. `fill: true` and `fill: 2fr` do that for whatever the main axis is, whatever `width` or `height` says: the width in a `Row` or `Flow`, the height in a `Column` or `Layer`, both in a `Box` or `Grid`. In a `Scroll` it is `axis`, and the height for `.both`.
- `%` is of the parent's content box, in a `Box` or `Grid` of the cell, and in a `Scroll` of the visible part. It counts as `.auto` while a parent that hugs finds its own size.
- In a `Row`, `Column` or `Flow`, a height in `%` stays `.auto` where the parent's height follows from its content. It doesn't when that height is a length, fills or is stretched, follows from `aspect`, or when the parent is itself in a `Column` whose height doesn't follow from its content, as the outermost view is.
- `min_*`/`max_*` clamp the result; a minimum beats a maximum. Nothing is smaller than its own padding and border.
- An `.auto` view acts as `.fill` along an axis when a child fills that axis, directly or in the same way. This goes through `Row`, `Column` and a `Layer` in the window, through a `Box` in which every child fills that axis, through a `Scroll` except along its axis, and through a `Flow` for widths. A `Grid` acts as `width: .fill` when its columns share its width (a count, `.fit`, `.fill`, or any `fr`). So `Row { "Title" Spacer() Button… }` spans its parent.

**Boxes.** Size includes padding and border. There are no margins. Border thickness takes up space inside the box.

**Intrinsic sizes.** Every view has a natural width (`max-content`) and a least width (`min-content`): for wrapping text, the longest unbreakable word; for text that is cut, for pictures, for a view with `clip: true`, and for a `Scroll` along its axis, 0;
for a length, that length; for containers, the sum (main axis) or maximum (cross axis) of children plus gaps and padding. A `TextInput` has room for 160px of text by nature and may shrink to nothing.

**Row** (Column is the same with axes swapped, except as noted).
1. Start each child at its base: a length or `%` → that size; `.auto`/`.hug` → natural width; `.fill` → its padding and border.
2. If the sum plus gaps is below the available width, share the rest among `.fill` children by weight, respecting min, max and least width (freeze violators and repeat, as in CSS flexbox). Weights that add up to less than 1 leave the rest of the space free.
3. If it is above, shrink `.auto`/`.hug` children in proportion to their natural width without padding and border, down to `min_width`, or to their least width when that isn't set. Lengths and percentages never shrink. `.fill` children are at their least width.
4. What still doesn't fit overflows at the end. It is never silently clipped, and `mosaic check` reports it.
5. `justify` places leftover space: `.start .center .end .between .around .evenly`. `align` places children across: `.start .center .end .stretch .baseline`. A child that is higher than the row sticks out on both sides when it is centered.

Row's default `align` is `.center`; Column's is `.stretch`. `align_self` replaces the parent's `align` for one child.

**Column** differs from this in two ways.
- Where its height follows from its content, nothing grows or shrinks, and `.fill` children have their natural height.
- Otherwise only a view that cuts or scrolls what doesn't fit becomes lower than its content, and only with a height of `.auto`, `.hug` or `.fill`: a `Scroll` and a view with `clip: true` down to 0, and a `TextInput` with `multiline` down to one line. So does a `Row`, `Column`, `Box`, horizontal `Scroll` or `Grid` with an `fr` in its `rows` that holds one and passes its height on to it, as a `Row` does only to children that it stretches. For all others the least height is the natural height at the width they have.

So that a vertical `Scroll` gets the space there is, one with the height `.auto`, or an `.auto` view that holds one, is as high as its `Row`, `Box`, cell or line whatever `align` is, unless it sets `align_self` or `max_height`.

**Baselines.** `.baseline` lines up the first line of text of the children of a `Row`, of a line of a `Flow`, or of a row of a `Grid`. A container has the baseline of its first child, or of the first one that takes part in lining up. A view without text stands on the line with its bottom edge.
Views that are stretched or have a height in `%` don't take part. In a `Column` `.baseline` is `.start`, in a `Box` `.top_start`.

**Box** lays every child in its content box, on top of each other. `align` is `.stretch` (default) or one of nine positions: `.top_start .top .top_end`, `.start .center .end` for the middle of each side and the center, `.bottom_start .bottom .bottom_end`. It hugs its largest child, where a `min_width` counts in place of the least width of the child's content.
Children that fill an axis are as large as the others make the box, so a view with `fill: true` is a background or a cover for the rest. Only if all children fill does the box fill, too.
In a `Row` and a `Column` only the part of these names that is across the axis counts.

**Grid** `columns:` is a count, `.fit(min: 240px)`, `.fill(min: 240px)`, or a list of `px`, `fr`, `.hug`. `rows:` is such a list too, or nothing.
- Columns of a count or with `fr` share what the others leave by weight, whatever their content is. `.hug` columns are as wide as the widest child in them. `.fit` makes as many equal columns as there is room for, at least one, also when there are fewer children. `.fill` does the same and leaves out the columns in which nothing stands, so a few cards share the whole line. In both, `most: 3` is the greatest number.
- Children fill cells in order, and never go back to an earlier gap. `column_span`/`row_span` widen them; a span covers at most all columns, and `column_span: .all` covers the whole line. In a grid with `.fit` or `.fill` only `1` and `.all` can be written, because nobody knows how many columns there are.
- Rows are as high as their content, or as `rows: [.hug, 1fr, .hug]` says from the top on. The grid has all rows in this list, also empty ones, and more that hug if its children need them. Rows with `fr` share the height that the others leave by weight, whatever is in them, so a `Scroll` in one scrolls. They don't make the grid fill anything: where its height follows from its content, they are as high as that asks for.
- If the grid is still higher than its rows and `align` is `.stretch` (default), each row that isn't in `rows` gets an equal part of the rest.
- `align` and `align_self` say where a child stands in its cell. `.start .center .end .baseline` are the top, the middle, the bottom and the line of text, as in a `Row`, and the child is as wide as the cell. `.stretch` is both ways. `.top_start .top .top_end .bottom_start .bottom .bottom_end` are places in the cell, as in a `Box`.

**Flow** wraps children onto new lines, each at its natural width, or least width if it fills. Each line is then laid out like a `Row`, with the height of its highest child. `gap` applies both ways; `line_gap` overrides it between lines.

**Text** wraps at word boundaries by default. `overflow: .ellipsis` ends it with "…" after `max_lines`, which is one line unless you say otherwise. `overflow: .wrap` is the default, with any number of lines, and `.clip` cuts. `max_lines: 0` is any number with each of them. A word longer than the line breaks anywhere. In a `Column`, a `Box`, a `Grid` or a layer, a text is never wider than its place, whatever `align` is; in a `Row` it isn't narrower than its longest word. Without any text it is still one line high.

**Ratio.** With `aspect: 1.5` and an `.auto` or `.hug` height, the height follows from the width, whatever the content needs, and isn't stretched. With a height in px and an `.auto` or `.hug` width, the width follows from the height. In the first case `min_height` and `max_height` limit the natural width too, through the ratio. A side that follows doesn't fill. Otherwise `aspect` does nothing.

**Pictures.** An `Image` is as large as its picture, and an `Icon` as its `size`. Padding comes on top of that: `size`, `width` and `height` of an `Icon` in px are those of the drawing. An `Image` keeps its ratio like a view with `aspect` and shrinks when there is less room; an `Icon` doesn't shrink. An `Image` with a height in `%` or that fills covers the place it is given and asks for none.

**Scroll** gives its content unlimited space along `axis` and the available space across it. Its padding is part of what scrolls. Children that fill along the axis share the visible part, but none is smaller than its natural size. Upright, `min_height` can only make them higher: such a child starts from its natural height, and gets its share of what is left on top of that. Sideways, `min_width` takes the place of the natural width, so that lines break in what is at least so wide.
With `stick_to_end: true` it follows new content while it is scrolled to the end. `position: bind place` tells where it is and moves it: `place = .end`, `.at(y: 400px)` or `.item("part", align: .start)` for the view with this `id`. What isn't there yet is waited for until somebody scrolls.

**Sticky.** `sticky: .top` keeps a view at that edge of the nearest `Scroll` around it while its place is scrolled out, but never moves it out of its parent. Nothing happens if that `Scroll` doesn't scroll along the axis. The other views don't move.

**Layer** takes no space in its parent. It is placed next to its parent (its anchor) or the window, moves to the other side when it would leave the window, and hugs its content up to the window's size. Next to its parent or the pointer it does so even if something in it fills; `width: .fill` makes it as wide as the window.
With `anchor: .caret` it stands under the line where somebody writes, in the text field with the focus inside of its parent, and is `.below` if there is none. A press in such a layer leaves the focus in the field, whose handlers for `key` move through a list in it.
Percentages in its `width` and `height` are of the anchor, so `width: 100%` makes a list as wide as the field it belongs to. For `.caret` they are of the parent. Its `gap` is the distance to its anchor. In the window it stays free at the edges that the anchor names, and at all of them for `.window`. Inside, a layer is a `Column` without a gap.
The `z` of a layer compares it with all other layers of the window, and of equal ones the last is in front. A layer inside of another counts with the highest `z` of its own and of those around it, so it is never behind them. What lies in front of a modal layer can be used: `Toasts` has `z: 1`, so a message can be read while a dialog is open.

**Direction.** `start`/`end` follow the writing direction, which is that of the language that the program is shown in; rows mirror in right-to-left ones. `direction: .right_to_left` on a view gives it another one, with all that is in it: a quotation, or a page in another language. `offset_x` is positive toward the end. `direction` is `.left_to_right` or `.right_to_left`, and can be read wherever `dark` can: inside of such a view, it is the one there. In a `draw`, which measures from the left, it says where the start is; for a key, `k.leads_on(direction)` is true for the arrow toward the end.

**Rounding.** Layout uses exact fractions of a pixel. Edges are rounded to device pixels only when painted, so neighbors always meet. In a terminal, one cell is 8px wide and 16px tall, and lengths are rounded to whole cells before layout. Shares of free space may still be parts of a cell; those are rounded when painted.

**Container size.** In a component, `self.width` and `self.height` are the size its root was last given. They can be read only when that size doesn't depend on its content, wherever the component stands: the root view says `.fill`, a length or a percentage on that axis (otherwise `layout.cyclic`). Being stretched isn't enough, because that is up to the parent. A `draw`, a `layout` and a `gesture` have no `self.width`: `paint` and `pixel` get `size`, `arrange` gets `limits`, and a pointer has `view_size`.
What a component shows never decides a size that it uses. One that uses `self.width` counts for the natural and the least width of what is around it as if it showed nothing: only its padding, its border and its limits count. The same goes for `self.height` and heights.
So it is as wide as there is room, and not as its content. In a parent that hugs, nothing gives it a width unless something beside it does, and `layout.cyclic` says so.
Views under an `if`, `match` or `for` that depends on them are made after the first layout, when the size is known, so that the wrong ones are never made. When the size changes later, affected views update and layout runs again before anything is drawn.

**Custom layouts** are described under [`layout`](#custom-layout-drawing-and-embedding).

### Custom layout, drawing and embedding

```mosaic
import std.drawing.{Canvas, Children, Limits, Size, Stroke}

layout Masonry(columns: int, gap: px) {
  func arrange(children: Children, limits: Limits) -> Size {
    let column = (limits.width - gap * (columns - 1)) / columns
    var heights = List.filled(columns, 0px)
    for child in children {
      let i = heights.index_of_min()
      child.place(x: (column + gap) * i, y: heights[i], width: column)
      heights[i] += child.height + gap
    }
    return Size(limits.width, heights.max() - gap)
  }
}

draw Ring(progress: Percent, tint: Color) {
  func paint(canvas: Canvas, size: Size) {
    let radius = size.width / 2 - 3px
    canvas.arc(center: size.center, radius: radius, start: -90deg, sweep: 360deg * progress / 100, stroke: Stroke(6px, tint, cap: .round))
  }
}

platform MapView {
  property center: Coordinate
  event move(center: Coordinate)
  impl ios "MapKit.MKMapView"
  impl web "maplibre-gl.Map"
}
```

A `layout` needs `arrange`, and a `draw` needs `paint` or `pixel`, with exactly these types (`layout.function`). Other functions in them are helpers.
`func pixel(at: Point, size: Size) -> Color` gives each pixel its color and runs on the graphics card, so it can't use everything (`gpu.unsupported`). With `behind: Layer` as well it is an effect, which sees what is behind it: `behind.at(p)`.
It reads pictures that the `draw` has as parameters: `picture.at(x, y)` with parts of the width and the height, smooth between the pixels or with `smooth: false` in cells, and `picture.value(x, y)` for a picture of numbers from `image.values`. Only `pixel` and what it calls can read them.
`Path.parse(text) -> Path?` reads the `d` of a path in SVG, for `canvas.fill_path` and `stroke_path`.
The corners of a line are pointed. `Stroke(2px, tint, join: .round)` rounds them, `.bevel` cuts them off, and `dash_offset` says where in its `dash` a line begins.
`canvas.clip` takes a `Rect` or a `Path`. With `fill_rule: .even_odd`, a second outline in the first one is a hole, there and in `fill_path`.
`canvas.sprites(sheet, list)` paints many parts of one picture, each a `Sprite` with its `rect` and `part`. No line shows between neighbors, and `smooth: false` keeps pixels hard.
`font.body.measure("Total", width: 200px, max_lines: 2)` is the `TextSize` of a `Text` with these arguments: `width`, `height` and `lines`. It can be called everywhere, and what depends on it follows when a font arrives. `canvas.measure` gives the same width, in browsers to within a pixel.
`font.body.longest_word(name)` is how wide its longest word is, for a `min_width` at which no word is broken.

All three are used like components: `Masonry(columns: 3, gap: space.md) { … }`, `Ring(progress: 40, tint: color.accent, width: 48px, height: 48px)`.
`child.place` measures the child at the given width (or its natural size), after which `child.height` is known. Children that are never placed are hidden.

## 11 Events, focus and gestures

`on name(args) => statement` or `on name(args) { … }` in a view's arguments. Unneeded parameters can be left out. Handler bodies may `await`.

| Built-in event | Parameters |
|---|---|
| `click` `double_click` `long_press` `context_menu` | `(p: Pointer)`; `click` also fires for Enter and Space, but for a view with `href` only for Enter, and from assistive technology. Then `p.kind` is `.keyboard` or `.assistive`, and not `.mouse`, `.touch` or `.pen` |
| `hover` | `(inside: bool)` |
| `pointer_down` `pointer_move` `pointer_up` `pointer_cancel` | `(p: Pointer)` with `position`, `pressure`, `kind`, `modifiers` |
| `drag` | `(d: Drag)` with `phase` (`.started` comes with the press), `start`, `position`, `delta`, `velocity`, `claimed` (from now on it is no click), and position within the view as `x_ratio`, `y_ratio` |
| `wheel` | `(w: Wheel)` |
| `key` | `(k: Key)` with `k.is(.enter)`, `k.shortcut("s")`, `k.text`, which is what it types, and `k.base`, which is the key without Shift and Alt. A shortcut fits either of the two, so `"s"` and `">"` work on every keyboard. `Shortcut("s")`, `.types("n")` and `.key(.f5)` are the same as values: `s.fits(k)` asks for one, and `Keys(shortcut: s)` shows it as the system writes it. A handler that gives `true` has used the key; otherwise it goes on to the parent. What somebody types into a text field goes only to handlers on the field, as in `TextField(on key(k) if k.types(",") => …)`, and then into it. After `=>`, `if` and `match` are values. A block needs a `return` with an answer in it (`function.missing_return`), and its end is `false`. A handler with `await` can't give a value (`async.no_wait`) |
| `key_up` | `(k: Key)`, for the view whose `key` handler has used the key, once, when it is let go. It comes earlier if the window loses the keyboard, the focus leaves the view or the view is `disabled`, so nothing stays held. Without an `on key` beside it, it never runs (`key_up.unused`). Many terminals don't tell when a key is let go: there it comes right after `key` |
| `focus` `blur` `appear` `disappear` | none. `focus` and `blur` also tell when focus enters and leaves something inside |
| `resize` | `(size: Size)` |
| `change` | `(position: ScrollPosition)` (on `Scroll`) |
| `selection_change` | `(selection: TextRange)` (on `TextInput`, `TextField`, `TextArea` and `SearchField` with `selection`): somebody selects something else or moves the caret. For typing it runs right before `change`, in the same turn |
| `pull` | `(p: Pull)` (on `Scroll`) with `distance` and `let_go`: a finger pulls it down beyond its start. With this handler, a list shorter than its view can be pulled too |
| `drop` | `(items: List<DropItem>)`. While something is dragged over it, a view that listens to `drop` is hovered |

- Pointer events go to the topmost view under the pointer, also when it doesn't listen, and then outward. A `click` is handled by the innermost view with an `on click`.
- A view with `on click` is a control: it is focusable, has `role: .button` unless it sets another, and must have a label (its text, or `label:`). A control with neither is the error `access.no_label`, and so is a list whose rows can be pressed or chosen and that has no `label:`.
- Focus moves in tree order. `focus_group: .vertical` makes a group one tab stop with arrow keys inside. A `Layer` that is modal, or has something with `autofocus`, takes the focus when it opens and gives it back when it closes; a modal one keeps it inside. All of that is done before the next key is handed out, so what is typed right after a key that opens a field goes into the field.
- Undo, redo and copy in a text field with nothing to undo or copy go on to the commands.
- The keys of `command` and `commands` come after all handlers, after typing and after what Tab, Enter, Escape and the arrows do. They are heard in the whole window while the view is there, wherever the focus is. If the view stands inside of another one that can have the focus, such as a row that can be pressed, they are heard only while the focus is in that one. The nearest to the focus counts, then the first in the source. If that command is `disabled`, nothing happens, and the browser does nothing either. Before a command runs while a text field has the focus, the field and what is around it get `blur` and `focus`, so that what was typed is stored. The focus stays there. Behind a modal layer, none is heard.
- `Button`, `IconButton` and `MenuItem` have the property `command`, and take from it what isn't given: `Button(command: save)`. With `none` and no `on click` they are `disabled`. The entries of a closed menu aren't there, so its commands also belong in `commands` around it (`command.unheard`).
- Events, `hovered` and `focused` inside a `Layer` don't reach the view it is attached to.
- A handler given at a component's call site and one that its root view has both run, the inner one first.
- A press outside a layer with `on dismiss` closes it and still does what it does there, except that a modal layer takes the whole press. Escape goes to the front layer.
- `focus.to("id")` of the `focus` service moves the keyboard to a view of the calling component. `SearchField(id: "search")` is one too, but not what is inside of it.

**Gestures** are state machines the compiler can analyze, attached with `use`:

```mosaic
import std.drawing.{Point}
import std.input.{Direction, claim}

gesture Swipe(threshold: px = 48px) {
  event end(direction: Direction)
  state origin: Point = .zero

  when idle {
    on pointer_down(p) { origin = p.position; go pressed }
  }
  when pressed {
    on pointer_move(p) => if (p.position.x - origin.x).abs() > 10px { claim(); go swiping }
    on pointer_up => go idle
  }
  when swiping {
    on pointer_up(p) {
      if (p.position.x - origin.x).abs() >= threshold { end(Direction.between(origin, p.position)) }
      go idle
    }
  }
}

component Page {
  event next()
  Box(use Swipe(threshold: 60px, on end => next())) { "Swipe me" }
}
```

The first `when` is the starting phase, and `go` ends the handler. A handler for `key` has used the key then. A gesture can also have `computed`, `func` and `consume`, which finds services where the view is. Gestures see everything that is pressed on their view, at the same time as others: a click, a drag, a scroll around it. `claim()` ends that: from then on the press belongs to this gesture alone, wherever the pointer goes.
Everyone else gets `pointer_cancel`, nothing scrolls, and no click follows. A gesture whose press is claimed by someone else goes back to its first phase, after `on pointer_cancel` if it has one. A drawing surface claims at once, a swipe when it sees that it is one.
A `drag` claims after 3px with a mouse and 10px with a finger, and so does a `Scroll` that can move that way with a finger; the innermost wins.

## 12 Effects, services and async

A **service** is a named capability with an interface, an optional default implementation, and possibly shared state.

```mosaic
import std.json
import std.ui.{Button}

service cart {
  state items: List<Product> = []
  computed total = items.map(i => i.price).sum()
  func add(item: Product) { items.push(item) }
}

service payments {
  async func charge(total: Money) -> Result<Order, PayError>
}

service StripePayments for payments {
  consume http
  async func charge(total: Money) -> Result<Order, PayError> {
    let answer = await http.post("https://pay.example.com/charge", .json(total))?
    return .ok(json.decode<Order>(answer.text)?)
  }
}

component CartButton {
  consume cart
  Button(on click => cart.add(.sample)) { "Cart (${cart.items.count})" }
}
```

- A service may have properties, `state`, `computed`, `consume`, `watch`, `mount` (runs in the first frame after the instance was made) and functions, but no views and events.
- What a service has no body or value for, each implementation has to have: `func logout()`, `state token: string?`, `computed signed_in: bool`. Values can be left open like this only in a service that has a function without a body, too.
  A `state` of the service is a `state` in the implementation, because the service's functions can change it. A `computed` can be either.
  A function without a body has no effects if it gives a value, unless it is `async` or says `needs { … }`: `func is_demo() -> bool` can stand in a view, and no implementation of it may change anything. `func next() -> int needs { }` can't, and may.
- `private` in front of a `property`, `state`, `computed` or `func` of a service keeps it to the module: `private state token: string? = none`. An implementation in another module takes it over as it is, can't use or replace it, and can't implement a service that leaves something private open.
- Service state is read by anyone who declares the service and written only by the service's own functions. Views that read it update when it changes.
- Declare use with `consume x` (whole component) or `needs { x }` (one function, `watch` or `mount`). A function that calls a function with `needs` must declare them too. `needs` flows into a component from its members.
- `provide payments = StripePayments() { … }` supplies an implementation to a subtree, `app` supplies them for the whole app, and tests and previews with `with { payments: FakePayments() }`. A service without a default implementation must be
  provided wherever the app can reach a use (`service.missing`).
- Built-in services: `clock http random storage files clipboard router window focus notifications share log system`.
- `http.get(address, query: ["name": name])` adds names and values to an address, whatever characters they have. For everything else there is
  `http.send(Request(…))`. What is sent is a `Body`: `.json(order)`, `.text(t)`, `.bytes(data, type: "image/png")` or `.form([("title", .text(t)), …])`, and the header `Content-Type` comes from it. `answer.text` and `answer.bytes` are what came back. Addresses are texts there. `Url.parse(text)` gives the parts of one, `Url?`, as browsers do, and its `text()` puts them together. `url.encode(text)` makes a piece
  of an address of any text, and `url.decode(text)` is the way back, `string?`.
- What browsers allow only right after a press, `clipboard.write_text(s)` and `notifications.request()`, says whether it worked, as a `bool`. Nothing else may be awaited before it. `storage.problem` is `.full` or `.refused` while changes can't be kept, and views can read it.
- `files.choose()`, `files.entries(folder)` and `on drop` give a `File` with `path`, `name`, `size`, `changed` and `is_folder`, and nothing is read. `files.read_part(path, from: a, to: b, whole_lines: true)` reads a part of a large one.
- What `storage` and `files` keep belongs to the `id` of the app on every system, also on pages: all programs of a site have one storage in the browser, so each key and each path has the `id` in front of it there. Another `id` is another storage.
- `await files.changed(path)` and `await storage.changed(key)` end with the next change by somebody else. What the program itself writes doesn't count, and nothing is lost between two calls.
- JSON: `json.encode(x, names: .camel)` writes `tag_list` as `tagList` (also `.kebab`, `.pascal`), and `json.decode` reads it with the same argument. `Instant`, `Date` and `Time` are texts as in RFC 3339. `json.Json` is any value, and a `Json?` is the way to send a `null`. A field `rest: json.Rest = json.Rest()` gets all names that the struct doesn't know, and they are written again behind the fields. `data.read<Track>()` makes a value of a type of it, and `Json.of(track)` is the way back.

**Async.** `async func` may `await`. `await f()` waits; awaiting a tuple `await (f(), g())` runs both at once. In a handler or other non-async code, calling an async function starts a task. In async code that needs `spawn f()`,
and forgetting both is an error (`async.forgotten`); a handler, `watch` or `mount` counts as async code as soon as it contains an `await`. `await items.map_async(i => load(i), at_once: 4)` waits for many. `import std.tasks.{first, within}` has the first of several, `await first(() => a(), () => b())`, which cancels the others, and a limit, `await within(5s, () => load())`, which gives `none` when it is over; `await until(() => !is_saving)` goes on when the condition holds, one at a time if several wait, so that `is_saving = true` on the next line is a lock; where an async function is asked for, `i => load(i)` stands for `async i => await load(i)`. A task belongs to the component instance or service whose function it runs, and is cancelled when that is removed: a cancelled task stops at its current `await`, and its `defer`s run. So `store.add(x)` in a handler goes on when the screen is closed, because `add` is a function of the service, and `await store.add(x)` doesn't, because it is a part of the handler. A function of a module runs for its caller.

## 13 Turns: execution model

The program runs in **turns** on one logical thread. A turn is caused by one event, timer or finished operation. A task that waited for another task goes on in the same turn, before any `watch`.

1. The handler or task runs until it finishes or awaits. State writes are visible immediately to code that runs next.
2. `computed` values that depend on changed state are recomputed when read, at most once per change.
3. When no code is left to run, `watch`es whose value changed start, in tree order. If they change state, repeat from 2 (at most 100 rounds, then the program stops with `turn.endless`).
4. Views whose code names changed cells update, depth first, each at most once. A `computed` that has to stop now, as `people[1]` with one item left, stops the program only where it is read, so nothing happens if its view goes away in this step.
5. Layout runs for what changed, then `self.width`/`self.height` updates, then `mount` and `appear` for new instances, until nothing changes any more.
6. The frame is drawn.

Ready tasks resume in the order they became ready. The order of everything above is the same on every target, so a recorded sequence of events replays identically.

## 14 Specs

```mosaic
component PayButton {
  spec {
    given self.width in 320px..7680px
    assert forall v in self.children { v.left >= self.left + 16px && v.right <= self.right - 16px }
    assert forall t in self.texts { t.width >= t.natural_width || t.overflow is .ellipsis }
    assert forall s in self.states { s is paid || s.reaches(.paid) }
    budget self.update_time <= 2ms on .mid_android
  }
}
```

- `given` narrows inputs. Otherwise properties and text lengths take any value of their type.
- `assert` must be proved for every remaining input. Results: **proved**, **refuted** with the smallest failing input and a fix that has been proved, or **unknown**, which fails the build and says what the solver couldn't decide.
- `budget` is measured with `mosaic bench` on a device profile.
- Views offer `left right top bottom width height natural_width natural_height index overflow contrast visible label role children descendants texts controls images parent`, `overlaps(v)`, `inside(v)`, `handles(event)`, `reachable_by_keyboard`.
  `self` adds `states transitions events update_time memory`. States offer `reaches(p)`, `handles(event)`, `is pattern`; transitions offer `from to event calls(f)`.
- `func accessible(c: Component) -> bool` style rules are ordinary pure functions. The library has `accessible`, `fits`, `no_dead_ends`.
- **Always checked, without writing a spec**: labels on controls and images, theme contrast, exhaustive matches, required events, minimum target size for library controls. `mosaic check --strict` adds `fits(self)` for every component at widths 320px to 7680px.
- Changing a spec so that the new one doesn't imply the old one is reported as a weakening (`spec.weakened`) and needs `mosaic approve`, which a person runs.

## 15 Kernels

```mosaic
type Weight = int where self >= 0 && self <= 256

kernel fade(a: uint8, b: uint8, t: Weight) -> uint8 {
  reference = uint8.clamped((int(a) * (256 - t) + int(b) * t + 128) >> 8)
  impl simd {
    let from = a.to_int()
    let change = b.to_int().wrapping_sub(from).wrapping_mul(t)
    return from.shift_left(8).wrapping_add(change).wrapping_add(.all(128)).shift_right(8).to_uint8_clamped()
  }
  verify exhaustive
  keep if self.speedup >= 1.2x
}

func half_way(old: List<uint8>, new: List<uint8>) -> List<uint8> = fade.over(old, new, 128)
```

- `reference` defines the result, for one set of values. `fade(10, 250, 128)` calls it for one, `fade.over(…)` for many: every parameter is a list, or one value used for all. Lists must have the same count, otherwise the program stops (`kernel.counts`).
- Each `impl` must match the reference. `portable` is another formula for one set of values. `simd` works on many at once: every parameter has the type `Lanes<T>`, and so has the result. The number of lanes depends on the processor and can't be seen, so the
  same code runs with AVX2, SSE, NEON and WebAssembly SIMD. `avx2`, `sse4`, `neon` and `wasm_simd` are like `simd` for one of them, and may also use its own operations (`std/core/simd.mos`).
- `impl gpu`, without code, lets a graphics card compute the kernel when a work in the background calls `over`. The code is made from the reference, so there is nothing to verify, and with whole numbers, `bool`, `Color` and enums the results are the same bits. Cards round `float` and `float32` differently, so a kernel with these says how far a result may be off, in units in the last place of a `float32`: `verify sampled(10000) within 2` (otherwise `kernel.within`). What a card can't do is `gpu.unsupported`. The program measures who is faster, and the processor takes over whenever a card can't.
- A match is established by `verify exhaustive`, `verify solver` or `verify sampled(n)` (reported as tested, not proved). An `impl` gives the same bits and stops for the same inputs. `verify exhaustive` needs inputs of at most 32 bits together, counting refinement types (`Weight` has 257 values).
- `mosaic bench` measures `keep if` and writes the outcome to `mosaic.lock`; versions that aren't kept are left out of builds. Among the rest, the best one that the processor can run is chosen at startup.

## 16 Interop

```mosaic
import std.binary.{Bytes}

extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*"
  func sqlite3_open(path: string, out db: Database) -> int needs { files }
}

extern rust "image" version "0.25" {
  type Picture = "DynamicImage"
  pure func decode(bytes: Bytes) -> Result<Picture, string> = "load_from_memory"
  pure func width(picture: Picture) -> uint32 = "|p| p.width()"
}

extern js "marked" version "18" {
  pure func parse(markdown: string) -> string
}
```

- `[link.sqlite3]` in `mosaic.toml` says where a C library is: `include`, `folders`, `sources` (C files to compile into the program) and `static`; `[link.sqlite3.windows]` adds what holds for one platform.
- C declarations are checked against the real header by the C compiler. `out` parameters become part of the result. Handles are opaque types that can be stored and passed but not inspected, closed with `close:`.
- Rust functions go through a generated crate with a C interface. JavaScript is called directly on the web and through an embedded engine elsewhere.
- Foreign functions have effects unless `pure`. Results are checked against their declared types on the way in.
- `mosaic build --lib` turns exported components into a web component, React component, or C library.

## 17 Tests and exploration

```mosaic
import std.style.{palette}
import std.test.{TestClock}
import std.ui.{Base}

test "searches once after typing stops" {
  let clock = TestClock()
  let view = render SearchBox() with { clock }
  view.find(.text_field, "Search").type("rust")
  clock.advance(300ms)
  expect view.events == [.search("rust")]
}

explore InviteRow {
  vary theme.color.accent in palette(around: #2bc0de, count: 4)
  across self.width in [320px, 768px, 1440px]
  judge hierarchy && balance
}
```

`render C(args) [with { service, name: value }] [at (width, height)]` makes a live instance without a window, 1280 by 800 px unless `at` says otherwise. `with` and `at` can come in either order. `std/core/test.mos` lists what a rendered view offers: `find(role, label)`, `find_all`, `text`, `press(key)`, `events`, …,
and on a found view `click()`, `type(text)`, `drag(by)`, `checked`, …. `test "…" with { http: FakeHttp() } { … }` gives services to functions that the test calls itself, and to what it renders. After every action the program runs until nothing is left to do; time stands still unless a `TestClock` is advanced. `clock.skip(1h)` lets time pass in one step, as after a computer has slept: a loop with `sleep(1min)` goes on once and not sixty times.
`view.restart()` closes the program and opens it again, with the same storage and the services that `with` gives, and a new state. `TestStorage`, `TestClipboard` and `TestNotifications` can refuse what a program wants.
`view.events` holds the component's events as values of an enum named `C.Event`, with a case per event. `expect e` fails with both sides of a comparison shown. A test may `await`.
`TestRandom(seed: 7)` stands for the service `random` with numbers that are the same every time. In a program, `var random = Random(seed: 7)` gives the same ones.

## 18 Apps, targets and fidelity

```mosaic
app Notes {
  id = "com.example.notes"
  title = "Notes"
  theme = Studio
  dark_theme = StudioDark
  fidelity = .balanced
  optimize = .size
  targets { web, macos, windows, linux, ios, android, terminal }
  route "/" => NoteList()
  route "/notes/:id" => NoteEditor(id: route.id)
  window Main(title: "Notes", width: 960px, min_width: 320px) { Router() }
}
```

A file with no `app` runs the component called `App`, or else its only exported one.
`terminal_theme` is for terminals, and `terminal_dark_theme` for those with a dark background. Without the second, the dark form of the first is used.

**The last moment.** `on stop(problem) { … }` in an `app` runs once after the program has stopped, before the window closes, with all states as the stopped code left them:

```mosaic
component Editor { "Dear diary" }

app Journal {
  window Main { Editor() }
  on stop(problem) { storage.set("problem", "${problem.code} at ${problem.place}: ${problem.message}") }
}
```

It reads the services of the app by their names, can write with `storage` and `files`, and nothing else of the program runs any more. It isn't `async`: a write that it has started is finished. If it stops too, that is the end. It doesn't run in tests.

Whoever runs a program can give it a place that begins with `/`, on every target. It goes to `router.push`, as when a person follows an `href`. A push of the place that is already shown adds nothing to the history. A text that doesn't begin with `/` is relative to the current place, as the address of a link is in a browser: `router.replace("?sort=name")` keeps the path.
`router.push`, `replace` and `back` are wishes: they come true after the code that called them, in the order of the calls and in the same turn. So `router.path` and what `Router` shows always change together, and a handler that reads `router.path` right after `push` gets the old place. A `Scroll` in whose block `Router()` stands is the scroll of the page: it begins at the top of a new page, or at the view whose `id` is behind the `#` of the address, and is at the old place after going back. A component that gets the page as `children` writes `PageScroll` for it.

**Routes.** The first pattern that matches wins. `:id` stands for one part, decoded, and a last part `*rest` for whatever follows: `route "/*rest" => NotFound()`. It also matches nothing, so `/files/*path` matches `/files`. Going from `/notes/1` to `/notes/2` keeps the instance and sets its properties. `for post in posts { route "/${post.name}" => PostPage(post: post) }` makes a route for each item of a constant list, and each is a page of its own. A route with a text or `Bytes` is a file, which `http.get` finds on every target. `Redirect(to: "/new")` is for old addresses, and `site` with `url.full` for whole ones: see [websites](websites.md#23-what-is-built-and-what-is-different). On desktop systems all windows open at the start, and closing the first one ends the program; elsewhere only the first exists.
`system.platform()` is known when compiling, so views can call it too, and code for other platforms isn't part of a build. Such code is the branches of an `if` or `match` that asks for it there, also with `!`, `&&` and `||`: what a state or `computed` was given isn't followed. A program with its own implementation of `system` keeps everything.

**Fidelity** says how alike the targets must be:

| | `.native` | `.balanced` (default) | `.exact` |
|---|---|---|---|
| Layout | same rules | same rules; boxes match within 1px, as long as lines break at the same words | identical |
| Fonts | each platform's own | the theme's, rendered by the platform | the theme's, rendered by Mosaic |
| Controls | platform look, scrolling and controls | the theme's look | the theme's look |
| Web output | HTML and CSS, with native form controls | HTML and CSS | WebAssembly and canvas, with a parallel accessibility tree |
| Checked by | layout comparison | layout comparison | pixel comparison |

`Exact { … }` renders one subtree with `.exact` on the web.

**Optimize** is `.balanced` (default), `.speed`, `.size` or `.memory`, also `mosaic build --optimize size`.
