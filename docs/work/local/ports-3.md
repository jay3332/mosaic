# Programs translated to Mosaic, the third four
Status: working
Updated: 2026-12-25 00:58 UTC
Paths: as on the board: `examples/ports/` and `skills/mosaic-port/`, and in a commit of its own `skills/mosaic/references/`

On [the sixth machine](machine-6.md). It goes on from [the second report](ports-2.md), and the branch has all of `local/ports-2` in it, merged with the shared branch of 00:09.

## Done

Four programs, each in `examples/ports/<name>/` with its license, its tests and a README that says what became what.

| Port | From | Lines of the original | Lines here | Tests |
| --- | --- | --: | --: | --- |
| `ray_weekend` | C++ | 639 | 547, and 474 for a window and pictures as PNG | 93, of which 88 ran |
| `sqlime` | JavaScript with SQLite | 1,941 | 1,118, and 468 for an editor for code, 242 for calling SQLite, 1,233 for the small engine | 83, of which 63 ran |
| `glow` | Go | 3,698 | 1,944, and 2,245 for what the original takes from packages, such as the parser | 137, of which 122 ran |
| `compass` | Dart with Flutter | 4,485 | 2,003, and 705 for drawings in place of photos, a demo server and its places | 102, of which 53 ran |

Lines without tests, comments and blank lines, counted the same way on both sides. The READMEs say what isn't in the port and what is counted, so the numbers compare with care.

- `ray_weekend` traces the final scene of the book "Ray Tracing in One Weekend", in a window in which one can walk around while the picture gets better.
- `sqlime` is a playground for SQLite with its real library behind a service, and a small engine for tests and for a first try. **The part that calls SQLite has never run**, because no program with `extern` can be built yet.
- `glow` is a reader for Markdown, for terminals and windows, with a parser that was compared with the 652 examples of CommonMark.
- `compass` is Flutter's own example of how an app should be built: signing in, searching, booking, and a server inside of the program with invented trips.

What the translators learned is in `skills/mosaic-port/SKILL.md` and four pages of `skills/mosaic/references/`.

## How it was tested

- `mosaic check` finds no problem in any of the four, and `mosaic fmt --check` nothing to change. The code in the skills passes `skills/check.py`.
- **Tests that only call functions ran, 326 of 415, and all passed**, with the same small program as the last times. The other 89 render a view, wait, or need a service, and nothing can run them yet.
- **All four were painted and used** at 1280 and 390 px, light and dark, `glow` also as a terminal, `sqlime` with its small engine. No port ran in a browser, as a native program or in a real terminal.
- The originals were only read, never built or run.
- Each port was written by one author and read by another one beside the original, file by file. The findings were tried again by a third one with small programs.
- All 415 sources of the repository parse with the grammar for tree-sitter, and the grammar for TextMate agrees with it on them.

## Questions

1. 110: operators for `Point`, and types such as `float3`? Chapter 5 says no operators for one's own types, and these would be types of the library.
2. 114: should C with its `sources` in `mosaic.toml` be compiled for the web too? Without it, a program with a C library has to be written twice.
3. 140: does a cover in a `Box` make the box as high as the window on purpose? It is chapter 11 to the letter, and nobody expected it.
4. The next round needs shaders (`fluid`, smoke in a window), and tests what `local/compute` has made. The others are a piano roll, a drawing board and a monitor for servers. I begin with them on `local/ports-4`.

## For others

- **Taking in `local/ports-2` alone** meets a conflict in `editors/tree-sitter-mosaic`, because both of us taught the grammar ranges of characters. This branch has it solved, with the grammar of the shared branch.
- **`messages`**: the fixes of 119, 120, 124 and 126 are called certain, and they do harm. 120 makes a wrong angle out of a right one.
- **Whoever has foreign functions**: 113 to 118 come from one port that tried to use SQLite for real. 116 is about the example in chapter 18 itself.
- **`look`**: 133, 135, 136 and 142. I have that task, and 133 comes with it.

## Findings

The ten that hurt most: 120 (radians that become degrees), 119 (a fix that takes away what was meant), 133 (a calendar that keys can't reach), 121 (a circle that only the running program finds), 122 (calls of C that nobody checks), 113 (no bytes from C), 132 (no picture from numbers), 114 (no C on the web), 107 (long work and one core), 123 (a line that begins with `.case`).

These come from four more programs: `ray_weekend` (from C++), `sqlime` (JavaScript), `glow` (Go) and `compass` (Dart with Flutter), in `examples/ports/`. The numbers go on from [the second report](ports-2.md). "ports 58" is number 58 in [the first report](ports.md) or in the second, which share one row of numbers, "site 21" is number 21 in the report about the site (`docs/work/local/site.md`, which comes with `local/site`), "apps 3" is number 3 in [the report about eight new programs](apps.md), and "additions 3" is part 3 of [the plan for additions](../../design/additions.md). What is decided there, in part 17 above all, or in [the plan for languages](../../design/languages.md), isn't repeated.

Each entry ends with the ports that met it, and with how it is known where that isn't `mosaic check` alone. *Run* and *painted* mean a small program that paints with the engine and can click and type. *Interpreter* means a small program that runs tests of functions. *Compiled* means a small program in C with SQLite 3.45.1. *Read* means that nobody has seen it happen. Every small program was tried again when this list was written, with the newest `mosaic` that was there. It says only `mosaic 0.1.0`, so its commit isn't known. Counts of lines are the translators'. Times are from a machine that others used too, so they are rough.

### Language

**107. Long work stops everything else, and uses one core.**

```mosaic
func hard(n: int) -> int = (0..<n).fold(0, (sum, i) => (sum + i) % 65521)

export component App {
  state result = 0
  Column {
    Button("Work it out", on click => result = hard(20000000))
    Text("$result")
  }
}
```

`no problems in hard, 1 file`. The press takes about 4 s in the interpreter, and by `runtime.md` "everything runs on one thread", so the window stands still for that long. A program that works for minutes cuts the work by hand: a value that can stop after each step, a loop with `await clock.frame()`, and a number of steps that follows the speed of the machine. What can't be cut, such as sorting the scene into a tree or making the file, still stops the window. A kernel is for lists of small numbers and doesn't help here. A pure function of values could run on another core without any danger, such as `let tree = await apart(() => Bvh.of(world))`. (ray_weekend. Run.)

**108. What is in an optional can't be changed in place.**

```mosaic
struct Counter {
  n: int = 0
  mutating func up() { n += 1 }
}

struct Page {
  counter: Counter? = none
  mutating func press() { counter?.up() }
}
```

```
error[assign.mutating]: `up` changes the value it is called on, and this is the result of an expression
  = only a `var`, a `state` or a part of one can change
```

`counter?.n = 3` and `if let counter = counter { counter.up() }` are errors as well. A page that may be open is the usual state of a program. So each change is an `if let`, `var next = page`, the change, and `page = next`, and whoever forgets the last line loses the change. `?.` in front of a change should do it when there is a value, as in Swift. At least the message should show these four lines. (glow.)

**109. A service can't ask for a state without inventing a value for it.**

```mosaic
service session {
  state token: string?
  computed signed_in: bool
  async func login(name: string) -> Result<void, string>
}
```

```
error[syntax.missing_value]: `state` needs a value: `token = …`
error[syntax.missing_value]: `computed` needs a value: `signed_in = …`
```

A function without a body says that each implementation has to have it, and the checker makes sure. For what is read there is no such thing. With `state token: string? = none`, an implementation that forgets its own `token` has no problems, and never lets anybody in. Both lines above should be allowed in a service that has functions without bodies. (compass.)

**110. Types of one's own have no operators, and the library's `Point` has none either.**

```mosaic
func middle(a: Point, b: Point) -> Point = (a + b) * 0.5
```

```
error[type.operator]: `+` doesn't work on a `Point`
```

Chapter 5 wants it so, "Operators can't be declared for other types", and for most programs that is good. Geometry pays for it. This is one line of the original and of the port:

```cpp
return center + (p[0] * defocus_disk_u) + (p[1] * defocus_disk_v);
```

```
return viewport.center.plus(viewport.defocus_disk_u.scaled(p.x)).plus(viewport.defocus_disk_v.scaled(p.y))
```

Every formula has to be read from the inside to the outside. `gpu.md` writes `pixel.rgb * exposure` in part 4, so kernels need such types anyway. `Point` with `+`, `-` and `*`, and the types `float2`, `float3` and `float4`, would be enough. `extend` could stay as it is. (ray_weekend.)

**111. A `uint32` can't be an index.**

```mosaic
const table: List<int> = (0..255).map(n => n)
func low(crc: uint32) -> int = table[crc & 0xff]
```

```
error[type.mismatch]: this is a `uint32`, and an `int` is expected
  = `int64(crc & 0xff).to_int()` gives an `int?`, which is `none` for a number that doesn't fit
maybe: use 0 for a number that doesn't fit
2 + func low(crc: uint32) -> int = table[int64(crc & 0xff).to_int() ?? 0]
```

Checksums, hashes and generators of random numbers need a `uint32`, because its `>>` fills with zeros. But each look into a table needs this way, with a `?? 0` that never happens. A checksum of 700,000 bytes takes 120 to 242 ms with it, and 36 to 64 ms with an `int`. A list could take any whole number as its index, since a wrong one stops the program anyway. Or `x & 0xff` could be known to fit. (ray_weekend. Interpreter.)

**112. Two apps in one package write their routes twice.** The original has two files that start the same program with other providers. Here `route` stands only in `app`, and an `app` can't extend another one. With eight routes, sixteen lines have to stay the same, and nothing says when they don't. Both apps of the port have one `route "/*rest"`, and an enum finds the screen. `app Online extends Travel { provide … }` would do, or routes with a name that both use. (compass.)

### Calling C

`sqlime` met all of these. No program with an `extern` block can be built yet. So they come from chapter 18, from the part of the generator that writes the calls (`crates/mosaic_c/src/code/externs/c.rs`), and from small programs in C.

**113. Bytes can't come back from C, and a text that isn't UTF-8 stops the program.** "In C, `Bytes` and lists can only be arguments, because a result has one part", and a handle has no members. So a program can't read a picture, a sound or a packed file that a library has made. In SQLite, no blob can be read, and a text only by those who trust it:

```mosaic
extern c "sqlite3.h" link "sqlite3" {
  type Statement = "sqlite3_stmt*"
  func column_text(statement: Statement, i: int) -> string? = "sqlite3_column_text"
}
```

This is what everybody will write. SQLite doesn't check texts: `select cast(x'ff61' as text)` gives the bytes `ff 61`, and so do old files. `extern.result` then stops the program, "a text that isn't UTF-8", because of one row in somebody's file. The port sends each value through a second database that writes it as digits. That is 126 lines, and works only because SQLite has a function for it. A handle that points to memory should have `memory.read(count) -> Bytes`, which copies as everything else does. And there should be a text from C in which wrong bytes become U+FFFD, as chapter 18 does it for JavaScript. (Compiled, the rest is read.)

**114. C isn't there on the web.** The table in chapter 18 says "all but `web`" for `c`, while `rust` on the web "is compiled to WebAssembly". The original lives in the browser *because* SQLite can be compiled like that. The port runs only on desktops and phones, and that is the largest thing that it lost. For both, the 165 lines around the library would be written a second time, against a package from npm. With `sources` in `mosaic.toml`, C could be compiled for the web as well: SQLite is one file. (Read.)

**115. Memory that C goes on using can't be given to it, and nothing warns.** An argument "is lent for the length of the call". `sqlite3_prepare_v2` gives back a pointer *into* its argument, to where the next statement begins. `out rest: Place?` can be declared for it, and given to the next call it points to memory that may be gone. `sqlite3_deserialize` keeps a whole file. The port binds the text or the file to a statement of a second database, whose memory stays. That is 22 lines for 3, and for a moment the file is in memory several times. There should be memory that the program holds for C, `let held = Foreign(bytes)`, which is freed with its last user or handed over with `held.give()`. And chapter 18 should say that an `out` handle into an argument is wrong. (Read.)

**116. A handle can't say that it needs another one, and the example in chapter 18 loses its database.** The chapter begins with `type Database = "sqlite3*" close: sqlite3_close`. With a statement that is still there, `sqlite3_close` does nothing and gives 5, "database is locked". Handles without a user are closed "at any moment", each once, and nobody sees the result. So the database stays open for ever if its turn comes first. In a library without a second function such as `sqlite3_close_v2`, the wrong order can use freed memory. The rule that two calls with the same handle never run at the same time has the same hole: a statement and its database are two handles. Something like `type Statement = "sqlite3_stmt*" close: finish in: Connection` would solve both. Until then, the example should use `sqlite3_close_v2`. The one in `language.md` has no `close:` at all. (Compiled, the rest is read.)

**117. Work in C can't be stopped, and a loop of small calls can't leave the turn.** A query can take a minute. SQLite has two ways to stop it, a function that it asks from time to time, and `sqlite3_interrupt` from another thread. The first isn't possible, because functions can't go to C. The second waits until the query has ended, because it has the same handle. Cancelling the task doesn't help, since "the foreign code isn't told". The other half: reading 100,000 rows is a loop with several calls for each. That is either hundreds of thousands of turns, or one in which the window stands still. There should be a word for a foreign function that may run beside others with the same handle, and a way to run a function on another thread that only calls foreign and pure ones (107). (Read.)

**118. An `out` number with 64 bits doesn't compile on Linux.** For `func status(op: int, out current: int64, out highest: int64, reset: int) -> int = "sqlite3_status64"`, the generator passes an `int64_t *`, and makes an error of `-Wincompatible-pointer-types`:

```
error: passing argument 2 of 'sqlite3_status64' from incompatible pointer type [-Werror=incompatible-pointer-types]
note: expected 'sqlite3_int64 *' {aka 'long long int *'} but argument is of type 'int64_t *' {aka 'long int *'}
```

Both have 64 bits, and on other systems they are the same type. So this is found late, on another machine. For handles and structs the generator already makes a variable of the foreign type, and numbers need the same. The rule `extern.mismatch` is also stricter than the generator: by its words, neither `sqlite3_int64` nor the `const unsigned char *` of `sqlite3_column_text` can be declared. It should ask for the same size and sign, and say that any `char` does for a text. (Compiled.)

### Checker and messages

**119. For `names[i] ?? "nobody"`, the certain fix takes away what was meant.**

```mosaic
func name_of(names: List<string>, i: int) -> string = names[i] ?? "nobody"
```

```
error[type.not_optional]: this is a `string`, which is never `none`, so `??` has nothing to replace
fix: remove the other value
1 + func name_of(names: List<string>, i: int) -> string = names[i]
```

Whoever writes this has said what should happen when there is no such place. `mosaic fix` removes it, and there are no problems. Then `name_of(["a"], 1)` stops with "position 1 is outside of a list with 1 item". Behind an index of a list, the fix should be `names.get(i) ?? "nobody"`. (glow. Interpreter.)

**120. `mosaic fix` makes degrees out of radians.**

```mosaic
func direction(x: float, y: float) -> deg = y.atan2(x)
```

```
error[type.mismatch]: this is a `float`, and a `deg` is expected
fix: make it a `deg`
1 + func direction(x: float, y: float) -> deg = deg(y.atan2(x))
```

The fix is certain, and with it there are no problems. `direction(0.0, 1.0)` is 1.57deg then, and not 90deg. `atan2`, `asin`, `acos` and `atan` give radians, and most angles come from them. It is the same kind of mistake as ports 1. There is `deg.radians()` and no way back, so the port writes `1deg * (180.0 / float.pi)`. The four functions should give a `deg`, as `sin`, `cos` and `tan` take one. In any case, a fix that adds a unit shouldn't be certain. (ray_weekend. Interpreter.)

**121. Computed values of a struct may need each other, and only the running program finds out.**

```mosaic
struct Page {
  height: int = 24
  computed rows: int = height - help_height
  computed help_height: int = if rows > 10 { 5 } else { 1 }
}

test "rows" { expect Page().rows == 19 }
```

`no problems in cycle, 1 file`, and the test stops with "too many calls inside each other". In a component, the same two lines get a very good message, `computed.cycle`, "`rows` uses `help_height`, which uses `rows`". Structs that hold the rules of a screen have such sizes just as often, and they should get it too. (glow. Interpreter.)

**122. Calls of foreign functions and kernels aren't checked, and nothing says so.**

```mosaic
extern c "sqlite3.h" link "sqlite3" {
  type Connection = "sqlite3*" close: shut
  func open(path: string, out db: Connection?) -> int = "sqlite3_open"
  func shut(db: Connection) -> int = "sqlite3_close_v2"
}

kernel half(x: int) -> int {
  reference = x.nonsense("a") + nobody
  impl toaster = x
}

export func count(path: string) -> int {
  let made: string = open(path, 5, 6)
  shut("text")
  return half(made, 2, 3)
}
```

`no problems in calls, 1 file`. A function that the header doesn't have, `func sqlite3_nonsense(path: string) -> int`, has none either, with `sqlite3.h` installed, although the skill says that C declarations are compared with the real header. A kernel without a mistake can't be called either: `kernel twice(x: int) -> int { reference = x * 2 }` and `expect twice(2) == 4` stop with "the checker has reported this as wrong", which it hasn't. Both tests of `examples/kernels.mos` fail like that. That somebody works on it is on the board. But it isn't in the list of apps 1, and it has a price: one port planned a kernel for its hottest loop, and the other checked its calls of C in a copy, with functions of Mosaic in their place. Until it is done, a warning should name them: "not checked yet: 1 kernel, 2 calls of foreign functions". (ray_weekend, sqlime. Interpreter.)

**123. A line that begins with `.ball(…)` gets three messages about something else.**

```mosaic
enum Shape {
  case ball(size: int)
  case plain
}

func pick(big: bool) -> Shape = if big {
  let size = 3
  .ball(size)
} else { .plain }
```

```
error[name.unknown]: there is no name `size` here
maybe: use `Size`
error[type.void]: this block has no value, because its last statement has none
error[type.unknown_member]: `int` has no member `ball`
```

A line that begins with a dot goes on with the line above, so this is `3.ball(size)`. That is good for chains. But the short name of a case is what one writes everywhere else, and the first message says that a name isn't there that stands one line above. `.ok(whole)` as the last line of a function does the same, and people who know Rust or Swift end each function with a `Result` like that. When the value above has no such member and the expected type has such a case, there should be one message: "this goes on with the line above; write `Shape.ball(size)`". (ray_weekend, sqlime.)

**124. `if let name = name && …` gets three errors, and none says that a comma joins conditions.**

```mosaic
func shown(name: string?) -> string {
  if let name = name && name != "" { return name }
  return "nobody"
}
```

```
error[match.always]: this matches every `bool`, so there is nothing to test
error[type.mismatch]: a condition is a `bool`, and this is a `string?`
maybe: test whether there is a value
2 +   if let name = name != none && name != "" { return name }
error[type.mismatch]: this is a `bool`, and a `string` is expected
fix: put it into a text
2 +   if let name = name && name != "" { return "$name" }
```

Rust has this form now, so many people will write it first. The proposal in the middle is as wrong as the line was. `mosaic fix` makes the last one, which changes the only right part, and two errors stay. There should be one error with the fix `if let name = name, name != "" { … }`. (glow.)

**125. `run(() => …)` can't give an optional.**

```mosaic
struct Pair {
  a: int? = none
  b: int? = none
  computed sum: int? = run(() => {
    let x = a else { return none }
    let y = b else { return none }
    return x + y
  })
}
```

```
error[type.mismatch]: an `int` is always there, so it can't be `none`
  = `int?` is the type of an `int` or `none`
```

The `T` of `run<T>` becomes `int`, although an `int?` is expected. `run<int?>(() => { … })` works, and nothing says so. `run` is there for values with several steps, and `let … else { return none }` is the most usual one. (compass.)

**126. For a forgotten name `title`, the certain fix writes the component `Heading`.**

```mosaic
struct Song {
  name: string
  func shown() -> string = if name == "" { "no name" } else { title }
}
```

```
error[name.unknown]: there is no name `title` here
fix: use `Heading`
```

For `label` it is `Text`. `mosaic fix` writes it, and then "`Heading` is a component, not a value". It happened after a field was removed, and the fix hides the place that somebody has to think about. These names from other libraries should be proposed only for a call where a view can stand. (glow.)

**127. A member hides a function with the same name, and the message leads away from it.**

```mosaic
// other.mos has `export func login(name: string) -> Request`
import other.{login}

service session {
  consume http
  state token = ""
  async func login(name: string) -> Result<void, HttpError> {
    let question = login(name)
    let answer = await http.send(question)?
    token = answer.body
    return .ok()
  }
}
```

```
error[async.task_value]: a task can only be named, awaited or left alone, not used as a value
maybe: wait for its result, a `Result<void, HttpError>`
warning[import.unused]: nothing in this module uses `login`
fix: remove the import
```

With the proposal, the function calls itself for ever. With `computed cells: int = cells("a")` in a struct, and `func cells(text: string)` below it, the message is "`cells` is an `int`, not a function". The rule is right. The message should name the other one: "here, `login` is the function of `session`, which hides the one from `other`", with `import other` and `other.login(name)` as the way out. (compass, glow.)

**128. A method can have the name of a built-in type, and then only `self.` finds it.**

```mosaic
struct Layout {
  func all() -> List<int> = image(2)
  func image(rows: int) -> List<int> = [rows]
}
```

```
error[call.not_callable]: `image` can't be called
```

With the name `float`, the call is a conversion: "this is a `float`, and a `List<int>` is expected". Outside of a type, the declaration gets a good message, `name.reserved`, "`image` always means the built-in type, so nothing else can have this name". A method should get it too. (glow.)

**129. `min(x, 0.5)` doesn't work with a `float32`.**

```mosaic
func capped(x: float32) -> float32 = min(x, 0.5)
func capped_byte(x: uint8) -> uint8 = min(x, 7)
```

```
error[type.no_join]: this is a `float`, and the values before it are a `float32`
  = if both fit one type, write that type where the value goes
```

The second line is fine: `7` becomes a `uint8`, and `0.5` doesn't become a `float32`. The hint can't be followed, because the type is written there already. `clamp` is the same. A `float32` also has no `sqrt` and no `abs`, though `Lanes<float32>` has both, so a kernel needs `float(x).sqrt().to_float32()` in its reference. (ray_weekend.)

**130. Nobody says that an `export`, a property or a token isn't used.**

```mosaic
// main.mos
import parts.{Part}

app Demo { window Main { Part() } }

// parts.mos
export component Part {
  property side: px = 80px
  Box(size: side) { "part" }
}

export func unasked() -> int = 3
```

`no problems in unused, 2 files`. For a library that is right. In a program, nobody else can use them. Two ports looked with a script, and found ten exports, a property that no call ever gave, and a color that nothing used. `name.unused` should count them in a package that has an `app` and that no other package uses. (compass, sqlime.)

**131. Four messages that don't say the way.** (glow, ray_weekend.)

- `now - then` for two moments: "`-` doesn't work on an `Instant`". `now + 5min`: "`+` doesn't work between an `Instant` and a `Duration`". There are `now.since(then)` and `now.plus(5min)`, and nobody says so.
- `import a.{one, two}` after `two` has moved to `b`: "the module `a` has no item `two`". Without any import the message is very good, "the module `b` exports it", with a fix. The same line belongs here.
- `func later() { spawn tick() }`: "`spawn` can only stand in code that can wait", "maybe: make the function `async`". `func later() { tick() }` starts the task, and that should be the fix (near apps 21).
- `let top: int = 0xedb88320`: "`int64` holds larger numbers". For a number in base 16 that fits in a `uint32`, this type is what was meant.

### Library

**132. A picture can't be made from numbers.**

```mosaic
export component App {
  state bytes: Bytes = [255, 0, 0, 0, 0, 255]
  Image(image.bytes(bytes), label: "Two pixels")
}
```

`no problems in pixels, 1 file`, and nothing is painted. `image.bytes` takes only the bytes of a file, such as a PNG. A traced picture, a heat map, a filter, a QR code and a frame of a video are numbers. A shader will help where a pixel follows from its place, and not for these. The port makes a PNG that isn't packed, with two checksums over every byte: 64 lines, and 287 ms for a picture of 1200 by 675 in the interpreter. Then the engine reads the file and has the same bytes again. There should be `image.pixels(width: 2, data)` with four bytes for each pixel, like `ImageData` on the web. (ray_weekend. Painted.)

**133. In a `Calendar` with limits, no day can be reached with the keyboard.**

```mosaic
component Main {
  state day: Date? = none
  Column(pad: space.lg, gap: space.sm) {
    Button(on click {}) { "Before" }
    Calendar(value: day, earliest: Date(2026, 12, 25), on change(d) => day = d)
    Button(on click {}) { "After" }
  }
}
```

On 24 December 2026, Tab goes from "Before" to "Previous month", "Next month" and "After". The days from the 25th to the 31st can be clicked, and no key gets there. The list of problems of the painted program says "none". `cursor` in `std/ui/dates.mos` begins with today, only its day has `tab_index: 0`, and today is disabled here. It is the same in `DateField`, so in each form that asks for a day from tomorrow on. With `latest: Date(2026, 12, 24)` it begins well. Then Down moves the cursor to the 31st, which is disabled, and after the next Tab no key leads back to the days. The cursor has to stay inside of the limits: at the start, when it walks, and when the month changes. The list of problems could also say that no control of a group can be reached. (compass. Run.)

**134. Nothing tells a program that a file has changed.** `files` can read, write, remove, list and choose. "What is still missing" 4 in additions adds dates and sizes, and no word about changes. Editors, readers and programs with a file of settings need to know when somebody else has written. The port reads the open file every second and compares all of its text. `await files.changed(path)`, which ends with the next change, fits into a loop. `storage` lacks the same (97). (glow.)

**135. The font for code turns `!=` into `≠`, and that can't be turned off.**

```mosaic
export component Main {
  Text("a != b, a -> b, a <= b, --help", font: font.code)
}
```

The picture has `≠`, `→`, `⩽` and one long line in front of `help`. In the font of the page, `->` becomes an arrow, too. With `--terminal` the signs stay as they are. `Font` has `tabular` and nothing for this, and `tracking: 0.2px` changes nothing about it. In a text about commands, a reader can't tell `--` from `—`, and types what is there to see. `Font` should have `ligatures: bool`, which is off in `font.code`. (glow. Painted.)

**136. A toast covers the button at the bottom of the window, and takes its presses.**

```mosaic
component Main {
  consume toasts
  Box(width: .fill, height: .fill) {
    Column { Button(on click => toasts.show("Saved")) { "Save" } }
    Button(use Primary, align_self: .bottom, offset_y: -space.lg, on click {}) { "Book a trip" }
    Toasts()
  }
}
```

After a click on "Save", "Saved" lies on "Book a trip". One main button at the bottom is the usual look on phones. `Toasts(offset_y: -(control.large + space.xl))` puts them above it, and `mosaic docs Toasts` should say so. (compass. Painted.)

**137. The way back has to be counted.** `router` has `push`, `replace` and `back`. After "/", "/a" and "/b", "Home" with `push("/")` makes `/ /a /b /`, and "back" leads into a booking that is finished. `replace("/")` leaves the two screens behind "Home". The port looks for the place in `router.history` and calls `back()` that often, 15 lines with a test. `router.back(to: "/")` would do it. (compass. Run.)

**138. `share.send` doesn't say what it did.** It "opens the system's sheet for sharing, or copies the text where there is none", and gives a `bool`. On a desktop, somebody presses "Share" and sees nothing. The program would show "Copied", but can't know whether that is what happened. It should give one of three cases: shared, copied or cancelled. (compass. Read.)

**139. Small things.** (glow, ray_weekend, sqlime.)

- `h.wrapping_mul(31)` for an `int64`: "`int64` has no member `wrapping_mul`". `language.md` names the five functions of this kind without a type, and they are only for `int`. Hashes need them, and whoever writes an interpreter has to know before each calculation whether it fits. The first try in the port was wrong for the last numbers that fit.
- `line.trim_start()` isn't there, though `trim`, `trim_prefix` and `trim_suffix` are. In Markdown, YAML and code, the spaces in front mean something. There is no hint either.
- `"u\u{308}" == "\u{FC}"` is false, and nothing brings a text into one form. Names of files from a Mac often have the long one. `sort_key(.letters)` in the plan for languages solves it for searching, but not for `==` and for the keys of a map.
- `45deg.tan()` is `1.0000000000000002`, and `30deg.sin()` is `0.49999999999999994`. The library promises only multiples of 90deg, so this isn't wrong. But Mosaic has a type for degrees, where C++ has radians, and could be exact for 30, 45 and 60 as well.

### Layout, runtime and engine

**140. A cover in front of something makes it as high as the window.**

```mosaic
component Main {
  Column(height: .fill, gap: space.md) {
    Trip(name: "a")
    Trip(name: "b")
  }
}

component Trip {
  property name: string
  Box(background: color.surface_raised, border: color.line) {
    Text(name)
    Box(width: .fill, height: .fill, background: color.accent.faded(20%))
  }
}
```

`no problems in cover, 1 file`, and in a window 300px high both cards are 144px high instead of 26. Chapter 11 wants it so: a view fills because something in it does. But a `Box` is what puts one thing in front of another, and `.fill` there means "as large as what lies behind" for everybody who knows `inset: 0` in CSS or `Positioned.fill` in Flutter. It happened twice in one port, and only a picture showed it. `height: .hug` on the outer `Box` corrects it. In a `Box` with a child that doesn't fill, those that do shouldn't make it larger. Or chapter 11 should have this example. (compass. Painted.)

**141. Two components with the same limit for `self.width` don't switch together.**

```mosaic
component Main {
  Column(width: .fill) {
    if self.width < 640px { Button(on click {}) { "New" } }
    Row(width: .fill, pad_x: space.group) { Header() }
  }
}

component Header {
  Row(width: .fill) {
    if self.width >= 640px { Button(on click {}) { "New" } }
  }
}
```

With 500px and with 760px there is one button. With 700px there is none, because `Header` is 604px wide. In the port it was the button that begins a booking, and at 390 and 1280px all looked right. It isn't a mistake of the engine, but nothing warns, and `self.width` is what we recommend. The guide should say that one component decides and tells the others. (compass. Painted.)

**142. `pad` on an icon makes the icon smaller, or takes it away.**

```mosaic
component Main {
  Row(gap: space.lg) {
    Spinner(size: 32px)
    Spinner(size: 32px, pad: space.lg)
  }
}
```

`no problems in room, 1 file`, one spinner in the picture, and "problems: none". The room counts as part of the 32px, so nothing is left for the drawing. With `pad: space.sm` an `Icon` is half as large, which one may not notice. Whoever adds room wants more of it. `size` of an icon should be that of its drawing, or there should be a warning when nothing is left. (compass. Painted.)

**143. A field that takes the keyboard from another one shows the wrong end of a long text.**

```mosaic
export component Main {
  state is_open = false
  state name = "a name that is longer than its field, by far"
  state other = ""
  Column(pad: space.lg, gap: space.sm, width: 200px) {
    TextInput(label: "Other", value: bind other, autofocus: true)
    if is_open {
      TextInput(label: "Name", value: bind name, autofocus: true)
    } else {
      Text("change", role: .button, on click => is_open = true)
    }
  }
}
```

After a click on "change", one sees "a name that is longer t" and a caret at the right edge. The caret is really behind the last letter: after `key Left`, the field shows "ger than its field, by fa". Without `autofocus` in the first field it is right at once. A field should show its caret whenever it gets the keyboard. (sqlime. Painted.)

**144. Small functions of a small struct are slow in the interpreter.** A ray and a ball, 200,000 times: 205 to 234 ms with `center.minus(origin)` and `d.dot(d)`, 103 to 151 ms with the formulas written out in the same function, and 36 to 60 ms written out in the loop. So the port writes its hottest formulas out. No compiled program was measured. The original uses such functions everywhere, so this is the first thing to look at when Mosaic is compared with C++. (ray_weekend. Interpreter.)

### Tools

**145. One word of 13 letters makes `mosaic fmt` give each word a line.** A list of short texts shares lines, 24 of them in 2. One text with more than 14 characters, quotes included, ends that for the whole list: with `"autoincrement"` behind them it is 25 lines. A list of the words that SQL reserves grew from 8 lines to 60. Lines should be shared when *most* of the items are short (`is_short_literal` in `crates/mosaic_syntax/src/format/expr.rs`). (sqlime. Run.)

### Met again

What the number stands for still happens, except where it says *read*. What the port adds is the translator's account. A number up to 106 is one of the two reports about ports.

| Number | Port | What the new port adds |
| --- | --- | --- |
| 4, what a default service consumes | compass | Its two interfaces consume nothing for this reason |
| 6, `expect` in a function | sqlime | |
| 9, names of arguments | ray_weekend | For `Finder(none, title: "a", Camera(), Bvh())`, "name it `camera`" is proposed for the `Bvh` too, though only one property has its type |
| 11, `parts[0]?.clamp(…)` | sqlime | For a `Result` it is worse. `.ok(read(text)?.sum())` gets the *certain* fix to remove the `?`, and then "`Result<List<int>, string>` has no member `sum`". `(read(text)?).sum()` is meant. In a parser this is the first thing that one writes |
| 19, work of a service | compass | Until the new rule is built, `service errands { func start(work: async () -> void) { work() } }` solves it for a whole app |
| 20, a default that does nothing | compass | `log` of the library is such a service, so no program can keep what was logged, or send it to a server. The new rule corrects it |
| 21, keys without a focus | glow, sqlime | It hurt `glow` more than all entries above: `focus.to(…)` stands in eight places, found one by one. In `sqlime`, half of the use are shortcuts, and a press on a button that then goes away ends them |
| 31, 36, a local time, the writing direction | glow, compass | From right to left, arrows on buttons point to the wrong side, and in the calendar the left key goes a day back (*read*). Both are decided |
| 32, tuples in lambdas | glow, sqlime | |
| 40, apps 44, what tests can't do | ray_weekend, compass | A fake in `test "…" with { http: Counting() }` has no name, so nobody can ask it what it was asked (*read*) |
| 45, cells of a text | glow | The third program with a table of its own |
| 49, `Slider` binds a `float` | ray_weekend | Two of six sliders are for whole numbers |
| 50, corners of a layer | | `align_self: .bottom_center` gets "maybe: use `.bottom_end`", where `.bottom` is meant |
| 56, rows that leave | compass | Swiping to delete is 145 lines again, the second time after `jetsnack` (*read*) |
| 58, `clip` | glow | Three more places. `min_height: 0px` fails here too, below a root that fills |
| 59, one theme for terminals | glow | The original has a dark and a light set. The port has both, and can't choose the dark one (*read*) |
| 60, a struct in a state | ray_weekend | Each frame works out all that reads a part of it |
| 65, menus as wide as the window | sqlime | |
| 66, `focus.to` and components | compass, glow | The days of the calendar had to be written in one component with four levels |
| 68, a block for a slot | compass | An `if` without `else` can't be given to a slot, `floating: if self.width < 640px { … }`, and with `else { none }` the message says "a `View` is always there", which isn't true for a slot. With `floating: { if … }`, which is decided, both are solved |
| 77, a text in which nothing is special | sqlime | SQL has `""` for a quote |
| 84, a case called `null` | sqlime | `NULL` in SQL |
| 87, the message about a function of a service | compass | For `share.send`, with two defaults left out |
| 88, apps 38, `computed` with a block | ray_weekend, sqlime | |
| 89, names in JSON | compass | A list of nine names |
| 96, `MenuButton` | sqlime | Needed for a button with three dots |
| 99, gradients | compass | A `Text` can't have one either: "this is a `Paint`, and a `Color` is expected" |
| 106, the program that paints | glow | It has no step for `on drop` |
| site 24, texts in addresses | glow | The other direction is missing too: `my%20notes.md` is decoded by hand |
| site 43, spaces at the end | glow | |
| site 47, apps 1, what isn't checked | compass, sqlime | An app without `provide trips = …` has no problems, and stops with "nothing provides the service `trips`". `set gap` in a template for a component without `gap` does nothing. A `use` with a gesture does nothing in pictures, and one looks for the mistake in one's own gesture. Unused imports were found with scripts again |
| site 53, names of icons | compass | `.triangle_alert` is the old name of `.triangle_exclamation_point`, and `mosaic icons` knows it. The checker proposes `.triangle_right`, which checks, and a warning becomes an arrow |
| site 68, a table of one's own | sqlime | The library's `Table` cuts long texts, so the port counts letters |
| site 69, `system.platform()` | sqlime | |
| apps 8, `clamp` | compass | `Ratio`, `Duration` and `deg` have it now. `Date`, `Time` and `Instant` don't, and nothing names `clamp(day, first, last)` |
| apps 24, `?? return` | glow | |

And what is planned: bodies of HTTP that aren't texts (additions, "What is still missing" 1, sqlime: half of "open url" is for files), `files.entries` (4, glow), the selection of a field (9, sqlime and glow: an editor that runs the selected part has 468 lines here and 70 in the original), arguments of a command (20, glow), choosing two dates and swiping rows (21, compass: 178 lines for the dates; a `Calendar` that is told how a day looks would also do for prices), and the words of the library in other languages (languages, compass: it needed a calendar of its own for that).

### What was good

This is what the translators report. It was read for this list, and not tried again.

- **The same numbers as C, to the last bit.** 12 whole files of `ray_weekend` are the same as those of a model in C, with `pow`, `tan` and `sqrt` in them. The model was written by reading the original. The original itself was never built.
- **Refinement types in place of silent repairs.** `type Radius = float where self >= 0.0`: the original makes a point of a ball with a negative radius, and here it doesn't check.
- **Nothing stands between data and screens.** `compass` has no view model where the original has 7, and none of its 13 commands. `async computed` is loading, failing, trying again and the last value.
- **A service as the border.** Of `sqlime`, one file knows C. The tests use a small engine in memory, and `with { sqlite: SmallSqlite() }` is all that they say about it.
- **`defer` and `out`.** `let (code, db) = connect(path)` and `defer finish(statement)` read better than the C that they stand for.
- **Texts as a struct without defaults.** A language that lacks a word doesn't check. The original shows `[TRYAGAIN]`.
- **Documents as values.** `laid_out(markdown, paper)` gives a list of lines. So a script could compare `glow` with the 652 examples of CommonMark, and found two common mistakes that 121 tests had not.
- **`mutating` functions that give an action.** `expect session.press("enter") == .open(plan)` tests what a program wants from outside, without doing it.
- **The list of problems of the painted program** found a ring that was cut off, a day wider than its column at 320px, and names that lost their contrast when they were dimmed.
