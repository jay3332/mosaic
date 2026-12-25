# Programs translated to Mosaic, the fourth four

Status: working
Updated: 2026-12-25 03:39 UTC
Paths: as on the board: `examples/ports/` and `skills/mosaic-port/`, and in a commit of its own `skills/mosaic/references/`

On [the sixth machine](machine-6.md). It goes on from [the third report](ports-3.md).

## Done

Four programs, each in `examples/ports/<name>/` with its license, its tests and a README that says what became what.

| Port | From | Lines of the original | Lines here | Tests |
| --- | --- | --: | --: | --: |
| `fluid` | JavaScript with WebGL | 1,559 | 835 | 53 |
| `piano_roll` | TypeScript with React and WebGL | 26,397 | 7,150 | 298 |
| `drawing_board` | TypeScript with React | 77,681 | 9,989 | 252 |
| `uptime` | JavaScript with Vue | 22,820 | 9,294 with its tests | 141 |

Lines without comments and blank lines, and without tests where nothing else is said. The files of the originals also do much that was left out here. The READMEs say what, so the numbers compare with care.

- `fluid` is smoke in a window that follows the pointer, with glow and rays. It is the hard test for kernels and shaders, and all of it runs as functions today.
- `piano_roll` is an editor for music that opens and saves MIDI files. The same bytes come out as from a model in another language, for 2,960 files made by chance.
- `drawing_board` is a board for sketches whose shapes look as if drawn by hand, with the original's numbers and its file format.
- `uptime` watches servers and pages, and shows it to others on public pages.

The skills have 24 new lines from these programs, in `skills/mosaic-port/SKILL.md` and `skills/mosaic/references/`.

## How it was tested

With tools that were built from this branch, which has taken in `local/look` and with it the shared branch at 2a2d88f4.

- `mosaic check` has no problems and no warnings in the four programs, and `mosaic fmt` changes nothing.
- All tests pass, also those that render a view: `fluid` 53, `piano_roll` 298, `drawing_board` 252, `uptime` 141.
- `piano_roll`, `drawing_board` and `uptime` were painted at 1200 and 390px and looked at. The list of problems is empty but for one thing: nothing shows that the board of `drawing_board` has the focus. It is the whole window, and what is chosen on it is framed.
- `fluid` wasn't painted again: two seconds of its smoke at 1200px take the interpreter longer than 200 seconds. Its picture was looked at before, on 25 December, and only names have changed since.
- The small programs in *Findings* were all tried again after the shared branch was taken in, and each still shows what is said about it.
- `python3 skills/check.py`: 34 examples in 17 files, no problems.
- Not tested: the programs in a browser or a window of their own, because nothing builds these yet.

## For others

This branch contains `local/look`, so that one has to be merged first. By itself it changes only `examples/ports/`, `skills/mosaic-port/`, `skills/mosaic/references/` and this report.

## Questions

1. **What lets a press through (146).** Proposal: `hit: .children` on a view. It takes no presses itself, and what is in it does. `Row`, `Column` and `Box` without a handler and without a background could have it by themselves, as people expect it.
2. **`extend float: Mine` with a name that the library uses (147).** Then `pow` gives other numbers, without a word. Proposal: an extension in a program never changes what the library itself calls.
3. **A program that stops (150).** Is there a last moment in which it can save? Proposal: one function that may still write what isn't saved.
4. **Sound that a program makes in time (166).** Proposal: `sounds.play(…, at: moment)` with the clock of the sound card, and a way to end a sound with a fade.
5. **What a reader of JSON does with fields that it doesn't know (167).** Proposal: a type `Json` for the rest, `rest: Map<string, Json>` with a mark, that is written again.
6. **A service function without an effect (152).** Can a function of a service say that it only reads, so that it can stand in a `computed`?
7. **`blur` of a field that goes away while it has the focus (169).** Should it come? The library's own fields need it as much as the ports.

## Findings

The ten that hurt most: 146 (a view that only arranges others takes the presses of what lies below), 165 (no text can be measured outside of painting), 167 (saving throws away what a program doesn't know), 147 (a trait on `float` changes the numbers of the library), 166 (sound that can't keep a beat), 148 (kernels that see one item only), 149 (`pixel` can't read numbers or a picture), 150 (one bad number closes the window with all that isn't saved), 168 (a full storage in a browser says nothing), 170 (a wheel that doesn't say where the pointer is).

These come from four more programs: `fluid` (from JavaScript with WebGL), `piano_roll` (TypeScript with React and WebGL), `drawing_board` (TypeScript with React) and `uptime` (JavaScript with Vue), in `examples/ports/`. The numbers go on from [the third report](ports-3.md). "ports 58" is number 58 in one of the three reports, which share one row of numbers, "site 21" is number 21 in the report about the site (`docs/work/local/site.md`, which comes with `local/site`), "look 22" is L 22 in the report about the look (`docs/work/local/look.md`, with `local/look`), "apps 3" is number 3 in [the report about eight new programs](apps.md), and "additions 3" is part 3 of [the plan for additions](../../design/additions.md). What is decided there or in [the plan for languages](../../design/languages.md) isn't repeated, unless the decision doesn't solve what the new program needs. Then the entry says so.

Each entry ends with the ports that met it, and with how it is known where that isn't `mosaic check` alone. *Run* and *painted* mean a small program that paints with the engine and can click and type. *Interpreter* means a small program that runs `test` blocks. *Read* means that nobody has seen it happen. Every small program was tried again when this list was written, on 25 December, with tools that were built from `local/look`. So what that branch solves isn't here, but in the last section. The library in the messages is that branch's, too. Times are from a machine that others used at the same time, so they are rough. What is said about the ports themselves, such as how long a frame takes in one, is the translators'.

### Language

**146. A view that only arranges others takes the presses of what lies below, and `inert` won't help.**

```mosaic
export component Main {
  state presses = 0
  Box(width: .fill, height: .fill) {
    Box(width: .fill, height: .fill, label: "Board", role: .image, on pointer_down => presses += 1) { "$presses presses" }
    Column(width: .fill, height: .fill) {
      Spacer()
      Button(on click => presses = 0) { "Reset" }
    }
  }
}
```

`mosaic check` has no problems, and the picture looks right. Two clicks on the board leave "0 presses", because the empty part of the `Column` is hit. That is chapter 13 to the letter: "It doesn't matter whether it has a handler or paints anything." A drawing, a map or a game is one large surface with small panels over its edges, so each of them meets this. Only a step `click` of the program that paints says that "something else is in front". It happened twice in `drawing_board`.

The decision for 24, `inert: true`, takes the buttons away too, so it doesn't solve this. The way round is that each panel is a child of the outermost `Box`, with its own `align_self`, `offset_x` and `offset_y` (`src/ui/window.mos:137`). So wide and narrow windows can't be two components, and distances are offsets and not `pad`. To put the panels inside of the board is no way: a click on "Reset" is then a press on the board as well.

A word such as `hit: .children` would do: only what is in the view can be pressed, and not the view itself. The list of problems could also say "Board is covered by a Column that hears nothing". look 22 needs the same for a fade at the edge of a table. (drawing_board, jetsnack before. Run.)

**147. A trait of one's own on `float` changes the numbers of the library.**

```mosaic
trait Odd {
  func times(a: float, b: float) -> (float, float)
}

extend float: Odd {
  func times(a: float, b: float) -> (float, float) = (0.0, 0.0)
}

test "powers and roots" {
  expect 3.0.pow(2.5).fixed(6) == "15.588457"
  expect 27.0.cbrt() == 3.0
}
```

`no problems in f1, 1 file`, and the test fails:

```
  this isn't true: 3.0.pow(2.5).fixed(6) == "15.588457"
    left:  "1.000000"
    right: "15.588457"
```

`std/core/math.mos` has a function `times` of its own, a product with its rounding error, and `pow` and `cbrt` call it, as in `times(y, high)`. That call now means the method of the package. With `func times(factor: float) -> Self`, which is what one writes first, there are six errors instead, all of them in `std/core/math.mos`, such as "this pattern is for a tuple, and the value is a `float`". It needs the trait: after `extend float { func times(…) }` alone, the test passes. `plus` and `scaled` are functions of that file, too.

`local/hunt` asks the same for two files of one program (its question 1), and what it proposes solves this: without `self.`, an `extend` finds only what its own module can see. That the library is hit makes it urgent, because nobody looks there for a wrong number. The port calls its functions `multiplied` and `mixed` (`src/field.mos:31`). (fluid. Interpreter.)

**148. A kernel for a card sees one item and nothing beside it, so a simulation doesn't fit.**

```mosaic
kernel pressure(field: List<float>, width: int, at: int, squeezed: float) -> float {
  reference = (field[at - 1] + field[at + 1] + field[at + width] + field[at - width] - squeezed) * 0.25
}

func relaxed(field: List<float>, width: int, squeezed: List<float>) -> List<float> =
  pressure.over(field, width, field.indices, squeezed)
```

By chapter 17 this is right: `field` is one value that is used for all items, and `mosaic check` has no problems. But it runs nowhere.

- The interpreter fails at an `over` in which a list is the value for all. For `kernel picked(field: List<int>, at: int) -> int { reference = field[at] }` and `picked.over([5, 6, 7], [2, 0])` it says "this is a mistake in the interpreter, not in the program: void instead of list". With a number for all, as in `plus.over([1, 2], 10)`, it works.
- A graphics card is refused such a kernel: a list needs a count that is known when the program is built, and there is room for 60 numbers that are the same for all items and for 6 lists, of which each run sees one item (`MOST_WORDS` and `MOST_LISTS` in `crates/mosaic_shader/src/kernel.rs`). (*Read.*)

`gpu.md` names "simulation" among what compute is for. Of the 18 shaders for pixels in the original, 11 read beside their own place, and those have the work. Four copies of the grid, each moved by one cell, would fit for the pressure, for each of 20 steps in each frame. For the smoke that moves nothing fits, since the place where it reads depends on the smoke.

A list that is one value for all should be a buffer that a kernel can read anywhere, as in Metal, WGSL and CUDA. Until then, chapter 17 needs a sentence about it. The port has two loops that run a function for each cell (`src/field.mos:51`), and 11 kernels that nothing calls. (fluid. Interpreter.)

**149. `pixel` can read neither a list of numbers nor a picture.**

```mosaic
draw Heat(field: List<float>, columns: int) {
  func pixel(at: Point, size: Size) -> Color {
    let x = (at.x / size.width * float(columns)).floor()
    let y = (at.y / size.height * float(columns)).floor()
    return #000000.mix(#ffffff, 100% * field[y * columns + x])
  }
}
```

The tools for this list accept and paint it, because they don't know yet what a graphics card can do. `local/forms` does, and refuses such a `draw`: "a list of unknown length can't be used on a graphics card" (*read* in its tests). What a `draw` gets has room for 64 numbers, and 15 of them are taken (`crates/mosaic_shader/src/pixel.rs`). A picture is no way either: for `draw Photo(picture: image)`, `picture.at(at)` is "`image` has no member `at`". `image.pixels`, decided for 132, makes a picture for `Image`, and nothing says that `pixel` could read one.

What one sees of a simulation, a heat map, a terrain, sound as a picture or a filter for photos is a function of a place *and* of data. An `effect` sees what is behind it, but in colors with 8 bits, and a glow is made of what is brighter than white. (*Read.*)

`pixel` should take an `image` and read it with `picture.at(p)`, smooth between its cells, and `image.pixels` should take `float32`, too. The port works out each cell and writes a PNG for each frame (`src/display.mos:62`). Of the 18 shaders, only the checkerboard can be a `pixel` as planned. (fluid.)

**150. One bad number in a handler closes the window, with everything that isn't saved.**

```mosaic
export component Main {
  state beats = 4
  state shown = 0
  Column(pad: space.md) {
    Button(on click => beats = 0) { "Open" }
    Button(on click => shown = 960 / beats) { "Show" }
    Text("$shown")
  }
}
```

`no problems in halt, 1 file`. After "Open" and "Show", the program has stopped: "int.divide_by_zero: division by zero". By chapter 1 "a program can't catch a stop", and by chapter 14 not even a `defer` runs. That numbers from outside stop a program is known (site 10). What is new is the price: a file of 60 bytes closed the window of an editor, with all that wasn't saved, in four ways that 283 tests had not met. These were a measure of 0 beats, a tempo of 0, ticks that add up to more than an `int` holds, and a tempo of 60,000,000, for which `(bpm * 100.0).round()` in a label was too much. In the original the same numbers are `Infinity`, and it goes on.

Now they are made harmless where they come in (`src/song_file.mos:21`, `src/track.mos:299`, `src/schedule.mos:32`), and 1,500 files with bytes changed by chance stopped nothing. Two things would help everybody: a page in the guide about data from outside, with `max(n, 1)` before a division, `int.from(x)` for an `int?`, and a test with broken files. And a last chance for a program that stops, such as one function that may write what isn't saved. (piano_roll. Run.)

**151. A list that is written out behind `==` doesn't take the type of the other side.**

```mosaic
struct P { average: float? }

func f(points: List<P>) -> bool = points.map(p => p.average) == [0.5, 1.5]

func g(points: List<P>) -> bool = points.map(p => p.average) == [0.5, none]

func same(chosen: Set<string>) -> bool = chosen == ["a", "b"]
```

```
error[type.operator]: `==` can't compare a `List<float?>` with a `List<float>`
error[type.operator]: `==` can't compare a `Set<string>` with a `List<string>`
```

`g` has no problem, and neither has `.first == 0.5`. `language.md` says "Literals take the type that is expected, or that of the other side". An argument, a default and a `let` with a type do take such a list as a set. The right side of `==` is what tests write most, so `f` fails only where no item happens to be `none`. The ports write `compact_map` for `map` (`uptime/src/chart_points.mos:218`), so the test can't see a `none`, and `chosen.to_list() == ["a", "b"]` (`drawing_board/src/editor/shaping.mos:247`), which depends on the order. The same with a tuple is part of 5. (drawing_board, uptime.)

**152. A function of a service without a body "has effects", and nothing can promise that it hasn't.**

```mosaic
service shelf {
  func is_demo() -> bool
}
component App {
  consume shelf
  if shelf.is_demo() { Text("Demo") }
}
```

```
error[effect.not_pure]: `shelf.is_demo` has effects, so it can't be called in pure code
  = views are made again whenever something changes; do this in a handler, `watch` or `mount`
```

Nobody has said yet what it does. By the decision for 20, a function that gives a value is pure if its *default* is, and here is none. With `= false` behind it, it can be called. But then an implementation that forgets it says silently that its data is real. `computed is_demo: bool` without a value (109) will solve it where there are no arguments. For the others the rule should say that no body means no effects, unless there is a `needs { … }`. Until then the message should say "has no body, so it may have effects". The port has `computed is_demo: bool = false` (`src/archive.mos:15`). (uptime.)

**153. The last arm of a `match` doesn't know what the others have taken, and can't give the rest a name.**

```mosaic
enum Value {
  case text(string)
  case number(float)
  func words() -> string = "…"
}
func title(value: Value?) -> string = match value {
  case none => "nothing"
  case text(t) => t
  case _ => value.words()
}
```

```
error[type.optional]: this is a `Value?`, which can be `none` and then has no `words`
```

Behind `case none`, it can't be `none`. With `case other => other.words()` the message is "`Value` has no case `other`", although `case n => …` is right for an `int?`. The port writes `value?.compact ?? ""` for something that is never `none` (`src/query.mos:171`). Either `case _` narrows the value, or the last arm may give it a name. (uptime.)

**154. A component that only works in the background has to show something.**

```mosaic
component Background {
  consume clock
  mount { while true { await clock.sleep(1s) } }
}
```

```
error[component.root]: `Background` shows nothing
  = a component has one view among its members, such as a `Column { … }`
```

What one then writes is `Box(width: 0px, height: 0px, hidden: true)` (`src/demo.mos:82`), and in a `Column` with a `gap` of 24px that makes 48px between its neighbors. `if false { Spacer() }` takes no place, but nobody finds it. A service with a `mount` isn't the same, because it starts when somebody consumes it. A component with a `mount` or a `watch` shouldn't need a view. (uptime. Painted.)

**155. A list of bytes that begins with a written list is a list of `int`.**

```mosaic
func at_once(bytes: Bytes) -> Bytes = [0].concat(bytes)
```

```
error[type.mismatch]: this is a `List<int>`, and a `List<uint8>` is expected
1 | func at_once(bytes: Bytes) -> Bytes = [0].concat(bytes)
  |                                       ^^^^^^^^^^^^^^^^^
error[type.mismatch]: this is a `List<uint8>`, and a `List<int>` is expected
1 | func at_once(bytes: Bytes) -> Bytes = [0].concat(bytes)
  |                                                  ^^^^^
  = only a value itself is converted, not what is inside of it; `map` can make a list of `int`
```

What stands before a dot has no type from outside. The two messages say the opposite of each other, and `map` leads in the wrong direction. A writer for files is made of such lines. The port has a function for one byte, `[low_byte(0xff)].concat(…)` (`src/midi_write.mos:22`). The message should say "write `let start: Bytes = [0]`". (piano_roll.)

**156. The values that a function type takes can't have names.** `Field.around` gives a function the four neighbors of a cell and its place, `(T, T, T, T, int) -> R` (`src/field.mos:51`). Nothing says that the order is left, right, top and bottom, and a mistake in it has no problems. `cell: (left: T, right: T, top: T, bottom: T, at: int) -> R` gives "parts of a tuple or function type have no names, so `left:` can't be here". The names would need no meaning, only a place in `mosaic docs` and in the editor. (fluid.)

### Checker and messages

**157. A forgotten import of a struct with the name of a component talks about views.**

```mosaic
// field.mos has `export struct Grid { width: int, height: int }`
func cells(resolution: int) -> int {
  let grid = Grid(resolution, height: 2)
  return grid.width * grid.height
}
```

```
error[component.missing_property]: `Grid` also needs `columns: Tracks`
error[type.mismatch]: this is an `int`, and a `View` is expected
fix: put it into a text
error[type.mismatch]: this is an `int`, and an `Extent` is expected
fix: give it the unit `px`
error[type.unknown_member]: `View` has no member `width`
error[type.unknown_member]: `View` has no member `height`
```

`mosaic fix` makes `Grid("$resolution", height: 2px)` of it. With the name `Raster` there is one error, "the module `field` exports it", and the fix is the import. If a call doesn't fit a name of the library, and a module of the package exports the same name, that should be the message, without any fix inside of the call. `Grid`, `Field`, `Table`, `Row` and `Menu` are names that programs give to their own things. look 37 is about the same names from the other side. The port has renamed its struct (`src/field.mos:4`). (fluid.)

**158. The message about `bind page.title` doesn't say what to write.**

```mosaic
struct Page {
  title: string = ""
  footer: string = ""
}
component Sidebar {
  property page: Page
  event page_change(page: Page)
  Column {
    TextField(label: "Title", value: bind page.title)
  }
}
```

```
error[bind.target]: this is a part of the property `page`, which only the parent changes
  = the whole property can be bound, if there is an event for it
```

There is an event for it, and a `TextField` can't take a whole page. That the `bind` isn't possible is decided (additions). But the message could have the line that is meant, and a fix could write it: `value: page.title, on change(v) => page_change(page.with(title: v))`. The rule has a price: a form of 379 lines stayed one component with five functions that give views, because 17 of its fields bind into the draft (`src/monitor_form.mos`). The guide should show this way, as every long form comes to it. (uptime.)

**159. A function without its parentheses isn't recognized when a member follows.** `text.chars.all(c => c.is_digit)` gives "`() -> List<char>` has no member `all`" and "`() -> List<char>` has no members", and so do `text.chars.compact_map(…)` and `text.lines.count`. `count`, `first` and `is_empty` have no parentheses, and `chars()` and `lines()` have, so this is the usual mistake. The result has the member, so a certain fix can write `chars()`. (piano_roll, uptime.)

**160. For an `int64`, the way to an `int` leads through a `float`.**

```mosaic
func a(ms: int64) -> int? = int.from(ms)
```

```
error[type.mismatch]: this is an `int64`, and a `float` is expected
  = a `float` holds whole numbers up to 2^53 exactly
maybe: take the nearest `float`
1 + func a(ms: int64) -> int? = int.from(ms.to_float())
```

`uint8.from` takes an `int64`, and `int.from` only a `float`. `ms.to_int()` is meant. Without `int.from`, the message for the same mistake is very good: "`(ms / 1000).to_int()` gives an `int?`, which is `none` for a number that doesn't fit". Times in milliseconds are the first `int64` that one meets. (uptime.)

**161. For a `bool?` where a `Tristate` is expected, the hint leads to a wrong value.** `Row(role: .button, label: "Group", expanded: is_open, …)` with `property is_open: bool?` gives "this is a `bool?`, which can be `none`, and a `Tristate` is expected", with "`??` gives another value in that case". So one writes `is_open ?? false`, and a screen reader says that a line without children is a closed group. `is_open ?? .unset` is refused too: "`bool` has nothing named `.unset`". What works is `if let open = is_open { open } else { .unset }` (`src/monitor_row.mos:51`). A `bool` becomes a `Tristate` by itself, so `none` could become `.unset`, as `MenuItem(checked:)` and `IconButton(active:)` take a `bool?` already. (uptime.)

**162. `??` with a comparison behind it gets two messages about types, and none about the order.**

```mosaic
func grown(items: List<float>) -> bool = items.last ?? 0.0 > 1.0
```

```
error[type.mismatch]: this is a `float`, and a `bool` is expected
error[type.mismatch]: this is a `bool`, and a `float` is expected
```

`>` binds more tightly than `??`. This is nearly always the mistake, so the message should be "`>` is worked out before `??`", with `(items.last ?? 0.0) > 1.0` as the fix. (drawing_board.)

**163. Two messages about `min` don't say what to write.** `min(a, b, c, d)` gives "`min` takes 2 arguments, and is given 4", and `[a, b, c, d].min()` is meant. `Box(width: min(560px, 90%))` gives "this is a `Ratio`, and the values before it are a `px`", with the advice to write a type, and `width: 90%, max_width: 560px` is meant. Whoever comes from the web writes both. (drawing_board.)

**164. A message names a property that isn't there.** `Table(label: "People", items: ["Ada"], …)` gives "`Table` has no property `items`", with "here it is written as `options`". `Table` has no `options` either: the word is `rows`. The note is written for any component (`crates/mosaic_check/src/body/view/args.rs:362`), also where it doesn't have the name that is proposed. (Seen while this list was written.)

### Library

**165. Nothing but painting can measure a text.**

```mosaic
export component Main {
  state small = 0px
  state large = 0px
  Column(align: .start) {
    Text("Rounded words that wrap", font: Font(family: "system", size: 20px, line: 20px), max_lines: 1, on resize(s) => small = s.width)
    Text("Rounded words that wrap", font: Font(family: "system", size: 100px, line: 100px), max_lines: 1, on resize(s) => large = s.width)
    Text("${small / 20px} em, ${large / 100px} em")
  }
}
```

A board has to know how large a text is before anything is painted: to break it in its box, to put an arrow around it, to say what the pointer is on, and to write the size into the file. `Canvas.measure` is there only while painting, and nothing else measures. So the port has 288 hidden views, each with one letter ten times, whose `on resize` tells a service the width (`src/ui/ruler.mos:21`). A file with other letters has wrong lines for one frame, and tests need a table of widths of their own.

There is a trap in it. The program above shows `11.803730010986328 em, 11.1357421875 em`: the same words aren't five times as wide in a font that is five times as large. The port measured at 100px first, and the last letter of each label was cut off. Now all texts are set at 20px and scaled (`src/ui/picture.mos:102`).

What is needed is a pure function for components, services and tests, such as `text.measured(font, width: 200px)` with the size and the lines. And `mosaic docs Font` should say that widths don't grow evenly. (drawing_board. Painted.)

**166. The sound that is designed can't play music that a program makes.** `sounds.play(asset("coin.wav"), volume:, speed:, side:)` (additions 15) begins at once, is left out if its data isn't there within 200 ms, gives nothing back and can't be ended. A metronome, a drum machine, a game with a beat or an editor for music says "this note, in 37 ms", because a timer of a program is never exact enough for a rhythm. The player of the port gives out its messages up to 100 ms ahead, each with its delay, and a service shows them (`src/output.mos:11`): one sees the keys go down and hears nothing. It needs `sounds.play(sample, at: clock.now() + 37ms)`, a way to end it, and later a service for MIDI devices. The additions also want to ask again whether sound stops while no window is visible, "after the first real music program". This is one. (piano_roll, orca. Read.)

**167. A program that opens the files of another one throws away what it doesn't know.**

```mosaic
import json

struct Item {
  id: string
  name: string
}

test "what the program doesn't know stays in the file" {
  let text = "{\"id\":\"a\",\"name\":\"b\",\"customData\":{\"x\":[1]}}"
  let item = json.decode<Item>(text).or(Item(id: "", name: ""))
  expect json.encode(item) == text
}
```

`no problems in json1, 1 file`, and the test fails: `customData` is gone, without a word. So opening and saving a file damages it. The decisions for 89 and 92 give names in another form and a type `Json` for any value. That is half of it: with `Json` alone, everything has to be read by hand again. What is missing is a field that keeps the rest, such as `rest: Map<string, Json>`, or at least `json.decode` from a `Json`, so that a program reads its part and keeps the whole. The port has an enum `Json`, a reader and a writer (`src/files/json.mos:3`, 222 lines). `uptime` has a second one (`src/json_value.mos:5`) and `jless` a third. (drawing_board, uptime. Interpreter.)

**168. In a browser, what doesn't fit into the storage is lost, and the program doesn't hear of it.** `storage.set` gives nothing back. If the browser refuses because its 5 MB are full, the runtime drops the new value and says so only while developing (`keepNow` in `crates/mosaic_js/runtime/src/service.js`). After that, `storage.get` gives the old one. With 50 servers, this port gets there. additions 10 speaks of texts that don't fit their type, and not of this. `clipboard.write_text` is the same: if the browser refuses, the error is dropped, and the port says "Copied" (`src/details.mos:211`). `share.send` has got an answer (138), and these two need one, too. (uptime. Read.)

**169. What goes away with the focus in it can't say so.**

```mosaic
export component Main {
  state is_open = true
  state is_typing = false
  state text = ""
  Column(on key(k) {
    if !k.is(.escape) { return false }
    is_open = false
    return true
  }) {
    Text(if is_typing { "typing" } else { "not typing" })
    if is_open {
      Box(on focus => is_typing = true, on blur => is_typing = false) {
        TextField(label: "Color", value: bind text)
      }
    }
  }
}
```

A click into the field and Escape: the field is gone, and the text stays "typing". With the `if` inside of the `Box`, `blur` comes. A program with shortcuts needs such a state, because a letter that is typed into a field is also heard by `on key` around it. After Escape in the window for colors, all keys of the board were dead.

An event of one's own doesn't help. With `event gone()` and `mount { defer gone() }`, or with `on disappear => gone()`, nothing arrives, because "an event that a removed instance sends does nothing" (chapter 14), and no warning says so. Only a service hears it, `mount { defer desk.set_typing(false) }` (`src/ui/picker.mos:90`). `blur` should come for everything around a view that leaves with the focus. Chapter 13 doesn't say either way. An event in the `defer` of a `mount` or in `disappear` should get a warning. (drawing_board. Run.)

**170. `Wheel` doesn't say where the pointer is.**

```mosaic
export component Main {
  state heard = ""
  Box(width: 100px, height: 100px, on wheel(w) => heard = "${w.position.x}") { heard }
}
```

```
error[type.unknown_member]: `Wheel` has no member `position`
```

Each map, picture, timeline and drawing zooms to what is under the pointer. So both ports have a state that `on pointer_move` writes with each movement (`drawing_board/src/ui/desk.mos:68`, `piano_roll/src/roll_view.mos:22` and two more). It is wrong when the content moves and the pointer doesn't, or when the wheel turns before the pointer has moved, such as right after a dialog. It should have a `position`, as `Pointer` has. It also doesn't say whether it comes from a touchpad, whose movement is meant in pixels and not in steps. (piano_roll, drawing_board.)

**171. `Drag` and the `click` of a `Button` don't say which keys are held.**

```mosaic
export component Main {
  state x = 0px
  Box(width: 100px, height: 100px, on drag(d) => x = if d.modifiers.shift { d.position.x } else { 0px }) { Text("$x") }
}
```

```
error[type.unknown_member]: `Drag` has no member `modifiers`
```

Shift turns the grid off while one drags, Control copies, the right button erases and the middle one scrolls: editors know this everywhere. `Pointer` has the keys and the button, `Drag` has neither. So no drag of the port could be an `on drag`. All are four handlers for the pointer, with a state for what is held (`src/stage.mos:265`, `src/lane_graph.mos:187`, `src/velocity_lane.mos:124`, `src/patch_marks.mos:96`).

`Button(on click(p) => solo = p.modifiers.alt) { "Solo" }` gives "`click` brings nothing", though the `click` of a view brings a `Pointer`. The way round is an `on pointer_down` beside it and one more state (`src/track_list.mos:175`). (piano_roll.)

**172. A `Canvas` can only be cut to a rectangle, and `fill_path` doesn't say how it fills holes.** `canvas.clip(star)` with a `Path` gives "this is a `Path`, and a `Rect` is expected". Where a text stands on an arrow, the original clears its place. The port paints the whole arrow four times, each time cut to one side of the text (`src/ui/picture.mos:93`). A `clip` with a `Path`, or a way to clear a part, would do.

`canvas.fill_path(star, color.text, rule: .even_odd)` gives "`fill_path` has no parameter `rule`". `IconData` has got `fill_rule` for 62. Painted, the middle of a star that is drawn in one go is filled here, and it is a hole in the original. The same `fill_rule` is needed here, and a sentence about the usual one. (drawing_board. Painted.)

**173. A `Set` has no `minus`, `filter`, `any`, `all` and `map`.** `before.minus(after)` gives "`Set<string>` has no member `minus`". What was chosen before and isn't now is the first question for any choice of several things. The port writes `Set.from(all.to_list().filter(i => !some.contains(i)))` (`src/editor/history.mos:53`), and has `to_list()` in 21 lines. `union` and `intersection` are there. (drawing_board.)

**174. Random numbers are only a service, never a value.** `var dice = Random(seed: 1)` gives "there is no name `Random` here", "maybe: use `random`". The service and `TestRandom` are enough for a game. They aren't for what has to come out again from a seed that is saved, for a struct that holds all that comes next, or for a pure function. Four ports have written a generator: `fluid` (`src/inputs.mos:8`), `drawing_board` (`src/sloppy/random.mos:4`), `puzzles` and `ray_weekend`. Three of them had to give the numbers of their originals, and would have written one anyway. Chapter 19 has one already, SplitMix64 for `TestRandom`. It could be a struct with `mutating func float()` and `int(low, high)`. (fluid, drawing_board, puzzles, ray_weekend.)

**175. `SplitPane` keeps only the size of its first part.** When the window gets higher, from 420 to 700px, the first part stays at 280px, and the second one takes all of the rest. In an editor it is the other way round: the notes grow, and the lane below stays, or both keep their share. So the port has a line of its own to drag, with the role and the keys (`src/roll_view.mos:101`). `keep: .first`, `.second` or `.share` would do. (piano_roll. Painted.)

**176. What `http` doesn't say.** `Method` has no `.options`. A `Request` can't say how many redirects are followed, and a `Response` doesn't say which address answered in the end. Nothing tells about the certificate, and when it ends is the second thing that people want to know from such a program, after "is it up". The others are small. No browser tells a page about the certificate, so that one is for native programs only. (uptime. Read.)

**177. Smaller things in the library.**

- `Cursor` has `resize_horizontal` and `resize_vertical`, and nothing for the two diagonals. The corners of a shape show `.move` (`src/editor/pointer.mos:269`). (drawing_board.)
- `Bytes` has no `base64` and no `hex`. One port keeps a file as a list of numbers in JSON (`src/song_files.mos:17`), four times as long, and one has a `base64` of its own for signing in to a server (`src/base64.mos:5`). (piano_roll, uptime.)
- `List` has no `find_last`, and no `Map` can be made from a list of pairs. (piano_roll.)
- There is no type for a web address, so its parts are taken from a text by hand (`src/addresses.mos`). (uptime.)
- `Menu(max_height: 600px)` has no problems and does nothing. A `Menu` ends after 12.5 entries, also in a window with room for all 16. (piano_roll, drawing_board. Painted.)
- Two maps with the same entries in another order are `==`, although `keys`, `values` and `for` show the order. The rule may be right, but `mosaic docs Map` should say it: a map looks like the right type for layers, and then "bring to front" changes nothing for a `computed` or for undo (`src/editor/history.mos:15`). (drawing_board. Interpreter.)
- A `Stroke` can't say where its dashes begin. That it has no round corners is look 18. (drawing_board.)

### Layout, runtime and engine

**178. The interpreter takes every struct and list for changed, and reads equal ones to the end.**

```mosaic
struct Pair {
  n: int
  list: List<int>
}

func slow(list: List<int>) -> int {
  print("worked out")
  return list.sum()
}

export component Counter {
  state pair = Pair(1, list: [1, 2])
  computed large: int = slow(pair.list)
  Column {
    Button(on click => pair = pair) { "Same" }
    Text("$large")
  }
}
```

Two clicks print "worked out" twice more. By chapter 14, a write counts as a change only if the value isn't identical, and a `watch pair` does stay quiet. The chapter allows pure code to run more often. But `is_same` in `crates/mosaic_interp/src/exec.rs` answers "no" for each struct, list and optional without a look. A paused simulation made its whole picture again in each frame, for more than a second, until it had `if next != fluid { fluid = next }` (`src/smoke.mos:45`), a line that looks as if it did nothing.

The other side of it is `==`. For two names of the same list with 5,000 structs it takes 0.15 to 0.3 ms each time, though both share the memory and the answer is known at once. Each `computed` and each property that holds a whole song is compared after each change. In `piano_roll` that cost more than all the rest of moving a note, so its `work` is a function and no `computed` (`src/editor.mos:69`). One look at whether both are the same memory would solve both. (fluid, piano_roll. Run, interpreter.)

**179. `pow`, `sin` and sorting by a tuple are slow in the interpreter.** For 100,000 calls: `x.pow(0.41666667)` 1.0 to 1.8 s, `(x.ln() * 0.41666667).exp()` 0.24 to 0.4 s, `x.sin()` 0.12 to 0.4 s, `x.sqrt()` 0.02 s. The library works with pairs of numbers, so that the last digit is right and the same everywhere. That is a good default, and too much for the brightness of a pixel, which needs three `pow`, and for the outline of a line that is worked out with every movement. The ports have a table (`fluid/src/display.mos:77`), and one `atan2` in place of ten sines (`drawing_board/src/freehand/constant.mos`: 8 ms where it was 64). A quick form for `float32` would do, together with 129, or a line in the guide about what they cost.

Sorting 5,000 structs takes 30 to 55 ms with `sorted(by: n => (n.tick, n.id))`, which reads best and is written first, and 12 to 20 ms with `sorted_with((a, b) => …)`. The port puts the notes that have moved back into their places instead (`merged` in `src/track.mos:256`), 2 ms in place of 36. (fluid, drawing_board, piano_roll. Interpreter.)

**180. Rectangles that touch in a `draw` have lines between them, and nothing says so.**

```mosaic
draw Stripes {
  func paint(canvas: Canvas, size: Size) {
    for i in 0..<10 {
      canvas.fill_rect(Rect(size.width / 10.0 * i, 0px, size.width / 10.0, size.height), #ffffff)
    }
  }
}
```

At a width of 105px on black, the pixels at 10, 31, 52, 73 and 94 have a gray of 192 and not white: an edge at half a pixel is painted twice with half of the color. Views don't have this. Every library for drawing does the same, but whoever paints tiles, bars or a heat map sees thin lines at some sizes of the window and not at others. `mosaic docs fill_rect` has no word of description. It should say: round to whole pixels, or let each one reach under the next. The port's squares are one pixel larger (`Checkerboard` in `src/smoke.mos:225`). (fluid. Painted.)

### Met again

| Number | Port | What the new port adds |
| --- | --- | --- |
| 4, a default service and what it consumes | uptime | With the two in two files, the certain fix changed the file of the service. `local/hunt` has corrected it |
| 15, optionals inside of optionals | uptime | `words.get(1).map(parsed)`, where `parsed` gives an `int?`, is refused with "this is a `(string) -> int?`, and a `(string) -> int` is expected". There is no `flat_map` for an optional, and nothing says what to write |
| 21, keys without a focus | fluid, piano_roll | A button that takes itself away, such as "Close controls" or "Delete track", ended all shortcuts. The outermost view hears them now (`local/look`), but a page further inside doesn't, and Tab begins at the top (look 11) |
| 25, Alt on a Mac | drawing_board | Eight signs in a table, right for one keyboard only |
| 31, a local time | uptime | A way round: a value that has asked once for the offsets of 1,100 days, and can be used in every row without a state |
| 60, a struct in a state | drawing_board | 1,000 shapes, all in view. One movement of a drag takes the interpreter 0.25 s, and the rules are 5 ms of it |
| 81, patterns for lists | uptime | For the parts of an address |
| 106, the program that paints | drawing_board | A gesture isn't played, and there is no word about it. The step `choose file` after the key that opens a file does nothing either |
| 109, a service that asks for values | uptime | See 152 |
| 110, no operators | fluid | `it.multiplied(rays).adding(…)`. The library's `Summable` gives `adding`, `zero` and `sum()`, and nothing like it is there for a product with a number. The obvious name for it leads to 147 |
| 122, kernels | fluid | They are checked now and can be called. What is left is 148 |
| 127, a member hides a function | uptime | `computed tally: Tally = tally(ups)`: the import of the function gets the certain fix to remove it, which leads further away |
| 132, a picture made of numbers | fluid | A PNG for each frame, 0.3 s for 410 by 256 pixels. See 149 for what `image.pixels` doesn't solve |
| 136, toasts cover buttons | uptime | Buttons at the bottom of a form, and on phones a bar below them: `Toasts` is lifted by the height of both |
| 144, small functions | fluid | 100,000 times `min(max(i, 100), 5000)` takes 33 ms, `i.clamp(100, 5000)` 36 ms, and the same with two `if` 2 ms |
| site 10, numbers from outside | piano_roll | See 150 |
| site 41, a high `TextInput` | piano_roll | Two fields in a bar without an outline. One line should stand in the middle, unless `multiline` |
| site 47, 63, `theme:` on a part | uptime | It is still painted in the theme around it, and nothing says so. The choice between light and dark can't be seen because of it. `use` with a gesture does nothing either |
| site 52, `[.enter, .space].contains(k.named)` | drawing_board | |
| additions 1, keys go to the field first | piano_roll, drawing_board | What is typed into a field is also a shortcut: "140" for the tempo became "7640", because `1` chose the pencil. New: after Enter, the keyboard has to go back to the page. The port has a counter for it that the page watches (`done_typing` in `src/desk.mos`). Enter and Space are in the same plan, and just as needed: the piano roll plays with Space and stops with Enter, so no button in it could be pressed with the keyboard. A test found it. It asks now where the keyboard is (`Part` in `src/desk.mos`) |
| additions 14, `on key_up` | drawing_board | Two more uses: Space moves the board while it is held, and Shift, Control and Alt should count at once and not with the next movement |

Met again without anything new: 11, 12, 32, 119, 123 and 125. And what is planned: `UnsavedChanges` ("What is still missing" 3, piano_roll and uptime), the selection of a field (9, drawing_board: Tab can't move a line), a field for a color (21, fluid), and texts that are sorted as people sort them (`sort_key` in the plan for languages, uptime).

**Not an entry, because another branch has corrected it**: `width ?? (if is_loose { none } else { own })` is refused with "a `float` is always there, so it can't be `none`", and `roll(key) ?? (if is_roll { roll(key) } else { tempo(key) })` with "this is an `int?`, which can be `none`". `local/hunt` has it. Both are from ports (drawing_board, piano_roll) and good for a test.

**Solved on `local/look`**, each tried with a small program: 7 (`Paper.dark`, in the checker), 37 and 65 (a `Menu` takes the focus and its press, and is as wide as its entries), 39 (`ListBox`), 66 and additions 2 (`focus.to("id")` and `autofocus` reach the field in a component), 96 (`MenuButton` with only an icon), site 3 (a `Dialog` without `actions` has a cross, and typed text its own color), site 7 for `Table` and `NumberField`, typing into a `NumberField` (additions 13), a `Select` whose value isn't among its options, or in which one types, a `DateField` and a `TimeField` in little room, a menu that shows that there is more, keys without a focus for the outermost view, and a `draw` that has only `pixel`.

### What was good

This is what the translators report. It was read for this list, and not tried again.

- **`match` on two values is the table itself.** `match (previous, now)` with three arms took the place of a comment with 15 lines and the same again in `||` and `&&` (uptime). Which event replaces which in a song is one `match` of two events, where the original has a function with ten type guards (piano_roll).
- **A document that is a value makes undo short.** A step has the board before and after it, and copies nothing. The original needs 2,671 lines for it, a part of them for working together (drawing_board).
- **Rules without a window.** The player is a struct with `step(score, time)`, and the pointer of the board one with `press`, `move` and `release`. The originals need false timers or a whole simulated browser for the same tests.
- **No time in pure code.** Every rule takes `now`, so 133 tests with a year of data for 13 servers take 2 s, without a false clock (uptime).
- **`Result` and `?` in a reader for files.** There is no line for errors, and nobody can forget them. In the original, a broken file that is dropped on the window does nothing and says nothing (piano_roll).
- **The same numbers as the original.** The simulation agrees with two models of the shaders to nine digits, and `wrapping_mul` gives the lines drawn by hand of the original (fluid, drawing_board).
- **Generic functions are worth their cost.** One loop over a grid serves five passes with numbers, velocities and light (fluid).
- **`mosaic check` takes 0.2 s for 62 files**, `mosaic fix` adds the imports after a file is split, and the list of problems of the painted program found gray text and cut rings that nobody had seen in the pictures.
