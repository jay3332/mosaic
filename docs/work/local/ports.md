# Programs translated to Mosaic
Status: ready
Updated: 2026-12-24 23:37 UTC
Paths: as on the board: `examples/ports/` and `skills/mosaic-port/`, and in a commit of its own `skills/mosaic/`

On [the sixth machine](machine-6.md).

## Done

Five programs, each in `examples/ports/<name>/` with its license, its tests and a README that says what became what.

| Port | From | Lines of the original | Lines here | Tests |
| --- | --- | --: | --: | --- |
| `seven_guis` | Slint and Rust | 762 | 342, and 42 for the app around them | 28, of which 13 ran |
| `syncups` | SwiftUI | 1,567 | 1,067 | 60, of which 17 ran |
| `kilo` | C | 987 | 668 | 46, of which 36 ran |
| `sonner` | React and CSS | 1,897 | 927 | 95, of which 52 ran |
| `orca` | JavaScript | 2,573 | 1,807 | 103, of which 96 ran |

Lines without tests, comments and blank lines, counted the same way on both sides. The READMEs say what isn't in the port, so the numbers compare with care.

`skills/mosaic-port/SKILL.md` has what the translators learned about whole programs. What isn't about translating went into `skills/mosaic/`.

The next four, `conduit`, `jless`, `jetsnack` and `puzzles`, are being written, and come on `local/ports-2`.

### The list

Eleven programs to begin with. They differ in language, in how they are built and in what they ask of Mosaic. Each license was read in the repository itself, at the commit named here.

| Folder | Original | License | Why this one |
| --- | --- | --- | --- |
| `orca` | [Orca](https://github.com/hundredrabbits/Orca) `223e45c`, JavaScript | MIT | A grid of letters that is an instrument. A clock that must not drift, an own small language, one large drawing |
| `syncups` | [SyncUps](https://github.com/pointfreeco/syncups) `170bc1a`, SwiftUI | MIT | Every effect is a dependency that tests replace, navigation is state, and there are more than 30 tests |
| `kilo` | [kilo](https://github.com/antirez/kilo) `323d93b`, C | BSD-2 | A text editor for the terminal in 1,000 famous lines: rows, a cursor, highlighting, searching |
| `sonner` | [Sonner](https://github.com/emilkowalski/sonner) `0d32cb4`, React | MIT | A small library known for how it feels: motion that can be interrupted, swipes, stacking |
| `seven_guis` | [7GUIs in Slint](https://github.com/slint-ui/slint/tree/master/examples/7guis) `8c40384`, Slint and Rust | MIT | The seven tasks that toolkits are compared with |
| `conduit` | [elm-spa-example](https://github.com/rtfeldman/elm-spa-example) `cb32acd`, Elm | MIT | An app with accounts, articles and comments over HTTP: routes, forms, mistakes from a server. A pure architecture, the farthest from hooks |
| `jless` | [jless](https://github.com/PaulJuliusMartinez/jless) `e6cdef7`, Rust | MIT | Reads JSON in the terminal: a parser, a flat model for speed, moving like in vim |
| `jetsnack` | [Jetsnack](https://github.com/android/compose-samples/tree/main/Jetsnack) `924e1b5`, Jetpack Compose | Apache 2.0 | A shop with layouts of its own, gradients, a header that shrinks while one scrolls |
| `puzzles` | [Simon Tatham's puzzles](https://www.chiark.greenend.org.uk/~sgtatham/puzzles/) `a7c7826`, C | MIT | One frame for many games, with solvers that make sure of one solution. From the source package of Ubuntu |
| `sqlime` | [Sqlime](https://github.com/nalgeon/sqlime) `45aa052`, JavaScript without a framework | MIT | A playground for SQLite: something around a library in C |
| `ray_weekend` | [Ray Tracing in One Weekend](https://github.com/RayTracing/raytracing.github.io) `0ab7db4`, C++ | CC0 | Numbers and nothing else: kernels, speed, a picture that gets better while one looks |

After these: something in Flutter, in Go with Bubble Tea, in Python with Textual, in Vue, an editor for diagrams, and shaders, once the language has them.

Left out after looking: `jira_clone`, whose license file names somebody else as the holder, and the many good programs under the GPL and AGPL.

## How it was tested

- `mosaic check` finds no problem in any of the five, and `mosaic fmt --check` nothing to change, with the command built from `2f2b684` of the shared branch. The code in the skills passes `skills/check.py`.
- **Tests that only call functions ran, 214 of 332, and all passed.** There is no `mosaic test` yet, so a small program of mine writes each test as a function and gives it to `mosaic_interp`. The other 118 render a view, and nothing can run them yet.
- **All five were painted and used**, with a second small program that gives the scene of `mosaic_interp` clicks, keys, drags and time, and paints it with `mosaic_gpu` on the processor. At 1280 and 390 px, light and dark, and `kilo` as a terminal. What that showed in the ports is corrected, and what it showed in Mosaic is 65 to 71 below. No port ran in a browser, as a native program or in a real terminal.
- Three were compared with a model of the original that was written in another language from its source: the sheet of `seven_guis` in 60 random runs, `kilo` against `kilo.c`, and `orca` in 5,000 random patches.
- The originals were only read, never built or run.
- Each port was written by one author and read by another one beside the original, file by file.

## Questions

1. The specification and the engine disagree in four places: 20 (are functions of a service always allowed to have effects?), 25 (what is `Key.text` with Shift and with the shortcut key?), 27 (may a program use the tokens of two libraries?) and 58 (does `clip` let a box get lower?). The ports are written for what the engine does today.
2. The two small programs, for tests and for pictures, are useful to others until `mosaic test` and `mosaic render` are there. Shall I put them into the repository, for example into `tools/`? The site needs the second one, so it comes with `local/site` in `site/shots/`.

## For others

- `skills/mosaic/` has a commit of its own with eighteen sentences, in the files about state, layout, input, style, language and testing. One sentence there was wrong: menus don't take the focus (37).
- `editors/tree-sitter-mosaic` has a commit of its own: its grammar knew `1..9` as a pattern, but not `'a'..'f'`, which `kilo` uses and the specification allows. With a test in its corpus, and `src/` made again by `tree-sitter` 0.27.3. All files of the repository parse, and its other tests pass.
- `editors/textmate`, `editors/highlightjs` and `editors/prism` have a commit of their own, too, because the ports use what they didn't know: strings in the patterns and conditions of a `case`, as in `case file(name) if name.contains(".orca") => …`, were taken for the parameters of a function, and `close:` behind the type of C had no color.
- `style.md` of the skill still shows `theme: Orchard.dark`, which doesn't exist (7). I left it, because chapter 10 promises it.
- The old branches `local/machine-6` and later this one can't be deleted from here: the proxy of this container refuses it. Please delete them.

### What Mosaic can't do yet, or does badly

The ten that hurt most: 18, 1, 19, 58, 2, 22, 20, 3, 37, 38. With six of them (18, 19, 58, 22, 3, 37) `mosaic check` finds no problem, and with two (1, 2) its own advice leads to a program that does the wrong thing.

These come from five programs that were translated to Mosaic: `seven_guis` (from Slint and Rust), `syncups` (SwiftUI), `kilo` (C), `sonner` (React) and `orca` (JavaScript), in `examples/ports/`. Of the 78 entries by their translators and reviewers, 68 are here, put together where two ports met the same. 6 comes from their notes about the tools. Every program was tried again right before it was written down, and the messages once more with the command built from `2f2b684`. "Should" is a proposal. The numbers are those of this report. "apps 3" is number 3 in [the report about eight new programs](apps.md), and "additions 3" is part 3 of [the plan for additions](../../design/additions.md).

65 to 71 were found later, by looking.

Each entry ends with the ports that met it and with how it is known, where that isn't `mosaic check` alone. *Run* and *painted* mean a small program that paints with the engine of `crates/` and can click, type and wait. *Interpreter* means a small program that runs tests of functions in the interpreter. *Read* means that nobody has seen it happen. Of the outputs, the lines that show the place and the count at the end are left out where they add nothing. The rest is as the command wrote it.

### Checker

**1. A certain fix makes a program that computes 0.**

```mosaic
/// How strong bar `i` of `n` is.
func strength(i: int, n: int) -> float = 1.0 - 0.85 * ((n - i) / n)
```

```
error[type.operator]: `*` doesn't work between a number and an `int`
fix: make the `int` a `float`
2 + func strength(i: int, n: int) -> float = 1.0 - 0.85 * float((n - i) / n)
```

It is a `fix` and not a `maybe`, so `mosaic fix` applies it by itself. Then there is no problem, and `strength(6, 12)` is 1 where 0.575 was meant, because `(n - i) / n` cuts first. This is apps 2 again, but worse: there somebody has to follow the advice. `type.whole_division` in additions 3 is the answer. It should come before this message, and `float(a / b)` shouldn't be among its fixes at all. (sonner. Interpreter.)

**2. A state that is called `selected` or `hovered` changes what `when selected` means.** Without a word:

```mosaic
component A {
  state hovered = false
  Text("a", when hovered { set color = color.text_accent }, on click => hovered = true)
}
```

`no problems in hovered, 1 file`, and the text never gets its color when the pointer is on it. With the name `over` for the state it does. The same goes for `selected`, `pressed`, `focused`, `disabled` and `checked`. When the types don't fit there is a message, and its advice is wrong:

```mosaic
component Names {
  property names: List<string>
  state selected: int? = none
  Column {
    for (i, name) in names.enumerated() {
      Text(name, when selected { set color = color.text_accent }, on click => selected = i)
    }
  }
}
```

```
error[type.mismatch]: a condition is a `bool`, and this is an `int?`
maybe: test whether there is a value
6 +       Text(name, when selected != none { set color = color.text_accent }, on click => selected = i)
```

With this there are no problems, and one click colors every row. `selected` is the obvious name for the row that was chosen. A member with the name of a condition should be a warning where `when` uses it: "`selected` is your state here, not whether this view is selected." At least, the message above should say so and not propose `!= none`. (seven_guis. Painted.)

**3. A service with a generic function passes, and can't be built.**

```mosaic
service log_book {
  state calls = 0
  func wrap<T>(value: T) -> List<T> {
    calls += 1
    return [value]
  }
}
component A {
  consume log_book
  Button(on click => print("${log_book.wrap(1).count}")) { "Go" }
}
```

`no problems in generic, 1 file`. The step after the checker, which makes a copy of a generic function for each type, ends with `generic.missing`, "Nothing says what `T` is here." `Rewrite::service` in `crates/mosaic_ir/src/mono/rewrite.rs` asks for a copy of every function of a service without its types. Additions 10 plans such functions for the library, lowered as plain functions. The same would do here. Until then it should be an error of the checker. (sonner. Run.)

**4. What a default service consumes is also consumed by every service in its place.** Two programs, probably one cause:

```mosaic
service speech {
  consume clock
  async func listen() { await clock.sleep(1s) }
}
service FakeSpeech for speech {
  consume clock
  async func listen() { await clock.sleep(5s) }
}
```

```
error[component.duplicate_member]: `clock` is consumed twice
 --> twice.mos:6:11
2 |   consume clock
  |           ----- the first time here
6 |   consume clock
  |           ^^^^^
```

```mosaic
service sounds {
  consume log
  func play() { log.info("ding") }
}
service Silence for sounds {
  func play() {}
}
```

```
warning[needs.unused]: the service `Silence` doesn't use `log`
fix: remove `log`
2 -   consume log
3 -   func play() { log.info("ding") }
2 +     func play() { log.info("ding") }
```

The interface of a service is its functions, states and computed values (chapter 15), so neither program has a mistake. In the second one the warning points at the default, which does use `log`. If the two services are in different files, that is a file that nobody has touched, and `mosaic fix` rewrites it because of the fake. It writes `func play() needs { log } { … }`, which is the way out for both programs. (syncups.)

**5. A type isn't found inside of a tuple, nor for a type parameter behind `==`.**

```mosaic
enum Mark { case bold  case thin }
struct Id<T> { text: string }
struct Person { id: Id<Person>, name: string }
const marks = [("a", Mark.bold), ("b", .thin)]
func find(people: List<Person>, text: string) -> Person? = people.find(p => p.id == Id(text))
```

```
error[type.unknown]: nothing here says which type `.thin` belongs to
  = write the type before it: `Direction.thin`

error[type.unknown]: nothing in this call says what `T` is
  = a value with a type for `T` does, or a type for the result: `let x: … = …`
```

A table of cases in a test is a list of tuples, and there this comes once for each row. `[Mark.bold, .thin]` is fine, and so is `x.id == .one` for an enum. `[("a", ["a"]), ("b", [])]` fails in the same way as the first. The first item of the list should say what the parts are, and the other side of `==` what `T` is. Two things about the messages. `Direction` has no `thin`, and `Mark`, the only enum here that has it, isn't named. And the second one should show `Id<Person>(text)`: the first translator didn't find it and compared the texts, which gives up what the type is for. (kilo, syncups.)

**6. `expect` outside of a test is accepted and does nothing.**

```mosaic
func check(x: int) { expect x > 5 }
component A {
  Button(on click => expect 1 == 2) { "Go" }
}
```

`no problems in expects, 1 file`. In `expect say(2)`, `say` isn't even called. This goes beyond apps 1, because it isn't in a test. Somebody who moves the checks of a test into a function has a test that always passes. Chapter 19 has the error for it, `test.outside_test`. (sonner, syncups. Run.)

**7. `Paper.dark` is unknown.**

```mosaic
theme Paper {
  color { page: Color = if look.dark { #111111 } else { #ffffff } }
}
component A {
  Column(theme: Paper.dark) { "a" }
}
```

```
error[type.unknown_member]: `Paper` is a theme, and has nothing named `dark`
```

Chapter 10 defines `T.dark` and `T.light`, `language.md` shows `theme: Studio.dark`, and `style.md` of the skill `Column(theme: Orchard.dark)`. The port has a second theme with all colors written twice. (sonner.)

**8. A field called `on_dismiss` can be declared and never set.**

```mosaic
struct Note { text: string, on_dismiss: () -> void = () => {} }
func loud(note: Note) -> Note = note.with(on_dismiss: () => print("gone"))
```

```
error[syntax.handler]: a handler is written `on dismiss => …`
fix: write `on dismiss`
2 + func loud(note: Note) -> Note = note.with(on dismiss => print("gone"))
```

This fix is certain too, and what it writes is the next error: "`on` handles events of components, and this isn't one". `on_auto_close` can be set, because no view has an event with this name. The message should come only in calls of components, or at the declaration of the field. (sonner.)

**9. An argument without a name behind one with a name: wrong proposals.**

```mosaic
struct Note { channel: int, octave: int, letter: char, velocity: int }
func note(velocity: int) -> Note = Note(1, octave: 3, 'C', velocity)
```

```
error[call.order]: an argument without a name can't follow one with a name
maybe: name it `letter`
2 + func note(velocity: int) -> Note = Note(1, octave: 3, letter: 'C', velocity)

error[call.order]: an argument without a name can't follow one with a name
maybe: name it `letter`
2 + func note(velocity: int) -> Note = Note(1, octave: 3, 'C', letter: velocity)
```

One error for each argument that follows, and all of them propose the first free name. Only the first is right. With a lambda there is another message in front, which leads away:

```mosaic
struct Note { text: string = "", more: string = "" }
func show(text: string, id: string = "", change: (Note) -> Note = n => n) -> Note = change(Note(text))
func a() -> Note = show("a", id: "b", n => n.with(more: "c"))
```

```
error[type.unknown]: nothing here says which type `n` has
  = write it: `(n: int) => …`

error[call.order]: an argument without a name can't follow one with a name
maybe: name it `change`
3 + func a() -> Note = show("a", id: "b", change: n => n.with(more: "c"))
```

It should be one error for the call, with one proposal that names them all. Or it could be allowed when the argument with a name stands in its own place, as in Kotlin and C#. (orca, sonner.)

**10. `c in "…"` proposes something that doesn't check.**

```mosaic
func is_separator(c: char) -> bool = c in ",.()+-/*"
```

```
error[type.operator]: `in` looks into a list, a set, the keys of a map or a range, and this is a `string`
maybe: use `contains`
1 + func is_separator(c: char) -> bool = ",.()+-/*".contains(c)
```

The next error is "this is a `char`, and a `string` is expected", with the fix `.contains("$c")`, which works. The proposal should write that at once. Or `in` looks into a text too, as `for c in text` does. (kilo.)

**11. `parts[0]?.clamp(…)` where `(parts[0]?).clamp(…)` was meant.**

```mosaic
func channel(parts: List<int?>) -> int? {
  let found: int = parts[0]?.clamp(0, 15)
  return found
}
```

```
error[type.optional]: this is an `int?`, which can be `none`, and an `int` is expected
  = `??` gives another value in that case, and `if let x = …` runs code only if there is one
```

Where the function gives an optional, the message should also have "`(parts[0]?).clamp(0, 15)` leaves the function with `none`". (orca.)

**12. `.ok()` on a result, as in Rust, gets a proposal that makes a result.**

```mosaic
struct Colors { back: Color = #000000 }
func read(text: string) -> Colors? = json.decode<Colors>(text).ok()
```

```
error[type.unknown_member]: `ok` is a case of the type, and is written `Result<Colors, JsonError>.ok`
```

What helps is `.value`. The first version of the port had `if let .ok(x) = … { x } else { none }`, because its author didn't find it. (orca. Near apps 23.)

**13. `watch` doesn't take `=>`, and the second message is about something else.**

```mosaic
component A {
  state size = 1
  state twice = 2
  watch size => twice = size * 2
  Text("$twice", on click => size += 1)
}
```

```
error[syntax.expected]: expected `{`, but the line ends

error[type.unknown]: nothing here says which type `size` has
  = write it: `(size: int) => …`
```

Handlers and the cases of a `match` have the short form. `watch` should take it, or there should be one error, with the braces as a certain fix. (orca.)

**14. A `float` "isn't a number".**

```mosaic
func short(celsius: float) -> float32 = float32(celsius)
```

```
error[type.conversion]: a `float` isn't a number, so it can't become a `float32`
```

Neither this nor `mosaic explain type.conversion` names `to_float32()`. It should be the fix, with "this can lose digits". (seven_guis.)

**15. `x ?? none` keeps one `?` too many.**

```mosaic
func text(files: Map<string, string?>) -> string? = files["a"] ?? none
```

```
error[type.optional]: this is a `string??`, which can be `none`, and a `string?` is expected
  = `??` gives another value in that case, and `if let x = …` runs code only if there is one
```

Chapter 5 has two rules for `??`, and "The first rule is tried first". With it, `none` fits `T = string?`, and the result is a `string?`. With an `other: string?` in place of `none` there is no error. The help names `??`, which is what gives the error. (syncups.)

**16. `mosaic fix` leaves an empty `needs {}`.** With `func load(name: string) needs { log } { print(name) }` and a handler that calls it, `mosaic fix` says "3 problems fixed": it adds `consume log` to the component, takes it out again, and leaves `needs {}`. By chapter 6 that isn't nothing, it "allows effects without a service". `needs` should go away with its last name, and "unused" be repaired before "missing". (syncups.)

**17. `mosaic fmt` breaks the size of a `render` before its arguments.** A long `render Editor(file: "a.c", start: …) at (640px, 384px) with { clock: TestClock() }` becomes `… at (`, then `640px,` and `384px,` on lines of their own, then `) with { clock: TestClock() }`. The size should be broken last. (kilo.)

### Language

**18. `elapsed += await …` loses what changes meanwhile.**

```mosaic
component Timer {
  consume clock
  state elapsed = 0s
  mount {
    while true { elapsed += await clock.frame() }
  }
  Button(on click => elapsed = 0s) { "${(elapsed / 1s).fixed(1)} s" }
}
```

`no problems in timer, 1 file`. After 3 seconds it shows "3.0 s", after a click "0.0 s", and one second later "4.0 s". The click is lost. `elapsed` is read first, then comes the wait, then the old value plus the new time is written (chapters 5 and 6). The loop waits nearly all the time, so nearly every click is lost. It is the first loop that everybody writes, and no test of a function finds it. With `let passed = await clock.frame()` on a line of its own it is right. There should be a warning when a state is read, an `await` follows, and the result goes into the same state, with this line as the fix. JavaScript has a lint for it, `require-atomic-updates`. (seven_guis. Run.)

**19. What a screen starts in a service ends with the screen.**

```mosaic
service store {
  consume clock
  state items: List<string> = []
  async func add(name: string) {
    await clock.sleep(400ms)
    items.push(name)
  }
}
component Screen {
  event close()
  consume store
  Button(
    on click {
      store.add("a")
      close()
    },
  ) { "Save" }
}
component Main {
  consume store
  state open = true
  Column {
    if open { Screen(on close => open = false) }
    Text("${store.items.count} saved")
  }
}
```

`no problems in store, 1 file`. After a click on "Save", 5 seconds later, it says "0 saved". Without `close()` it says "1 saved". The task belongs to `Screen` (chapter 15), and with a server in place of `sleep` the request is cancelled in the middle. "Save, then close" is the most common order there is. What works is a function without `async` in the service that calls the `async` one. There should be a warning when a component calls an `async` function of a service that changes the service, and doesn't wait for it. Or a word at the function that says that its tasks belong to the service. (syncups. Run.)

**20. A default that does nothing forbids all others to do something.**

```mosaic
service sounds {
  func play() {}
}
service FakeSounds for sounds {
  state played = 0
  func play() { played += 1 }
}
```

```
error[effect.not_pure]: this changes `played`, which pure code can't do
 --> sounds.mos:6:17
2 |   func play() {}
  |        ---- this has no effects
6 |   func play() { played += 1 }
  |                 ^^^^^^
  = whoever calls `sounds.play` relies on what the service says about it
```

A default that does nothing is what one writes first for sound, analytics and notifications, and the fake that counts is what one writes second. Whoever writes the default doesn't notice: `orca` had two such functions, and it only showed when the service for real devices was written. Neither `log.info(…)` in the default helps, nor `print`, `needs { log }` or `needs {}`, although `needs {}` "allows effects without a service" (chapter 6). The ways out are to leave out the body, and then every test has to provide the service, or to give the default a state that it changes. `language.md` reads as if functions of a service were never pure. So it should be, unless one says `pure`. At least, `needs {}` should count, and the message should name it. (syncups, orca.)

**21. There is no place for a shortcut that works everywhere.**

```mosaic
component Page {
  state searches = 0
  state asking = false
  Column(
    on key(k) {
      if !k.shortcut("k") { return false }
      searches += 1
      return true
    },
  ) {
    Button(on click => asking = true) { "Delete" }
    Text("$searches searches")
    if asking {
      Dialog(title: "Delete it?", on close => asking = false) { "Gone is gone." }
    }
  }
}
```

`no problems in shortcut, 1 file`. Ctrl+K counts up, but not while the dialog is open: a key goes from the focus outward and stops at the layer that it is in (chapter 13). A `Layer` that is no dialog stops it too, and a component beside the page and not around it never hears it. The port of a small library has to stand around the whole app because of its one shortcut, and handles it a second time in its layer. The skill says "Shortcuts of the whole app belong on its outermost view". There should be a handler for the window. (sonner. Run. Not in additions 1.)

**22. Nothing can be put in front of a dialog, and `z` on a layer does nothing.**

```mosaic
component A {
  state asking = false
  Column {
    Button(on click => asking = true) { "Delete" }
    Layer(anchor: .window_bottom, z: 10) { Text("Saved") }
    if asking {
      Dialog(title: "Delete it?", on close => asking = false) { "Gone is gone." }
    }
  }
}
```

`no problems in layers, 1 file`. "Saved" lies behind the grey of the dialog, because layers are painted in the order in which they were made, and `z` compares only children of one view (chapter 9). The library's own `Toasts` has the problem too: its layer is made with the first toast. If "Copied" is still there when a dialog opens, a later "Deleting failed" from this dialog lies behind it, and its button can't be pressed. A press there closes the dialog. There should be a way to say that a layer belongs in front, `Toasts` should use it, and `z` on a `Layer` should be a warning. (sonner. Painted and run.)

**23. A loop in a `watch` never starts, and nothing says so.**

```mosaic
component Running {
  consume clock
  state elapsed = 0s
  watch elapsed < 10s {
    while elapsed < 10s {
      let passed = await clock.frame()
      elapsed += passed
    }
  }
  Text("${(elapsed / 1s).fixed(1)}")
}
```

`no problems in running, 1 file`, and it shows "0.0" forever, because a `watch` doesn't run at the beginning. What works is `state on_screen = false`, `mount { on_screen = true }` and `watch on_screen && elapsed < 10s { … }`. SwiftUI's `.task(id:)`, which people know, starts at once. There should be a form of `watch` that also runs the first time, or a warning when a `watch` contains a `while` with its own condition. (seven_guis. Run.)

**24. A view that nobody can see takes presses and the focus.**

```mosaic
component A {
  state pressed = "nothing"
  Column {
    Box {
      Button(on click => pressed = "below") { "Below" }
      Box(opacity: 0%) {
        Button(on click => pressed = "hidden") { "Undo" }
      }
    }
    Text(pressed)
  }
}
```

A click on "Below" gives "hidden". Tab, Tab and Enter do the same. `disabled: true` keeps "Undo" from being used, but the press is still caught. There is no `pointer_events`, and taking the view away loses its state and its height. There should be one argument that takes a view out of everything but the layout, like `inert` in HTML. (sonner. Run.)

**25. Shortcuts with a sign, and with Alt: the runtimes and chapter 13 disagree, and none of them is enough.** Chapter 13 says that with the shortcut key `Key.text` is "what the key types without modifiers". Then `k.shortcut(">")` is never true: the text is `.` on an American keyboard, and `<` on a German one. The web runtime gives `>`, since it takes `event.key`, and so does the shell for X11. In the other direction, the web gives `я` for Ctrl+Z on a Russian keyboard, where the native shells give `z`, "so that shortcuts work everywhere". With Alt, `text` is `†` for Alt+T on a Mac, and nothing says that it was the key T: `k.code` gives "`Key` has no member `code`". The port of `sonner` asks for `["t", "†"]`, and that of `orca` for `"." | "<" if shift`, each right for the keyboards that its author knows. `k.shortcut(">")` should be true if the key types `>` with the Shift that is held, Latin letters should be there for every layout, and `Key` should have the key without its modifiers. Additions 1 solves none of the three. (orca, sonner. Read, and the function `keyData` of the web runtime was called with these keys.)

**26. A theme can't take values.** `theme Colored(main: Color): Base { color { surface = main } }` gives "expected `{`, but found `(`". A card or a screen on a color that the user has chosen needs it, so that buttons, lines and focus rings inside fit by themselves. The port sets `color`, `background` and `focus_ring` by hand and has a template for its one button. SwiftUI has `.tint(color)` for everything inside. Parameters for themes would do, or `provide color.accent = …`. (syncups.)

**27. By the specification, a program can't use two libraries that have tokens.**

```mosaic
theme Toasting {
  color { toast: Color = #ffffff }
}
theme Charts {
  color { bar: Color = #336699 }
}
component Main {
  Row {
    Box(size: 8px, background: color.toast)
    Box(size: 8px, background: color.bar)
  }
}
app Both {
  theme = Toasting
  window Page { Main() }
}
```

No problems, and it is painted right: each token has the value from its own theme. By chapter 10 it is an error (`theme.missing_token`), because a token that isn't in `Base` "must have a value in every theme that the program uses", and a theme extends only one other. The engine is right here, and the chapter should follow it. Otherwise all of this stops to check on the day when themes are checked. (sonner. Painted.)

**28. One `animate` for everything about a view.** `transition: transform 500ms, opacity 200ms` is common in CSS. `animate` takes one `Motion`, and so does `Transition`. The port has two views for each toast, one that moves and one that fades, and the inner one needs `with_parent: true`, or its `exit` doesn't run. A motion for each part would do, such as `animate: Motions(offset: …, opacity: …)`. (sonner. Read in chapter 9.)

**29. There is no type for a function that changes its argument.** `struct Entry { name: string, work: mutating (Grid) -> void }` gives "expected a field, a function or `}`, but found `(`" behind `mutating`. A table of operators or commands with their code can't be written. The port has a table with names and texts, and far below a `match` with the code, and nothing finds an operator that is in one and not in the other. (orca.)

**30. Nothing can go from strong to faint again and again.** The spinner of twelve bars goes from 100% to 15% and jumps back. Only `enter` repeats, and it always ends at the usual look of the view. A usual look of 15% and an `enter` from `opacity: 600%` checks, but the opacity is limited to 100% (chapter 9), so the bar stays at 15%. The chapter also doesn't say what a negative `delay` does together with `repeats`. There should be a repeating motion with a beginning and an end, and steps as an easing. (sonner. Read.)

**31. A local time needs a state in every row.**

```mosaic
component When {
  property date: Instant
  consume clock
  Text(Date.at(date, clock.utc_offset(at: date)).iso)
}
```

```
error[effect.not_pure]: `clock.utc_offset` has effects, so it can't be called in pure code
  = views are made again whenever something changes; do this in a handler, `watch` or `mount`
```

What works is `state offset = clock.utc_offset(at: date)` in a component for each row, which then stays the same when the row gets another date. The offset for a given moment isn't an effect. It could be a value that views follow, like `dark`, and like `clock.today` in additions 5. (syncups.)

**32. A lambda can't take a tuple apart.**

```mosaic
func with_prefix(names: List<string>, prefix: string) -> List<(int, string)> =
  names.enumerated().filter((i, name) => name.starts_with(prefix))
```

```
error[type.parameters]: this lambda has 2 parameters, and the function that is expected here has 1
  = it gets one tuple with 2 parts, and `let (i, name) = pair` takes it apart
fix: take one tuple
2 +   names.enumerated().filter(pair => { let (i, name) = pair; return name.starts_with(prefix) })
```

The message is right and its fix works, but nobody wants to read the result. Both translators who met it wrote something else, such as `names.indices.filter(i => names[i]…)`. `for (i, name) in …` works. Where one tuple is given, a lambda with as many parameters as it has parts should take it apart. (seven_guis, kilo.)

**33. Results for each key can't be kept.** The value of a cell in a spreadsheet is a `computed` with a parameter. `computed value(cell: string) -> float = …` gives "`computed` needs a value: `value = …`". As a function it is worked out again for each use, and with `F2 = F1 + F0`, `F3 = F2 + F1` and so on that is exponential. So the port keeps a map of values and forgets by hand what a change touches, which is the hardest part of it. At least the pattern should be in the documentation. (seven_guis.)

**34. A drag doesn't say whether it has taken the press.**

```mosaic
component A {
  state gone = false
  state undone = false
  Row(
    on drag(d) {
      if d.phase is .ended && d.offset.x.abs() > 1px { gone = true }
    },
  ) {
    Button(on click => undone = true) { "Undo" }
    Text("gone: $gone, undone: $undone")
  }
}
```

A mouse that slips by 2px on "Undo" gives "gone: true, undone: true". By chapter 13 a drag gets `.ended` with every press, also when a click follows, and `Drag` doesn't tell the limit of 3px or 10px. A swipe that counts speed is worst. There should be `d.claimed`. (sonner. Run.)

**35. What depends on why a view leaves has to be known one update earlier.** `exit: Transition(offset_x: if thrown { 300px } else { 0px })`, and in one handler `thrown = true` and the item goes out of the list. No problems, but the `for` removes the view before anything in it is updated (chapter 14), so it leaves with the old `exit`. "Archived goes right, deleted goes left" needs a frame in between. Chapter 9 should say so. (sonner. Read.)

**36. A component can't ask for the writing direction.** `if direction is .right_to_left { … }` gives "there is no name `direction` here" and proposes the type `Direction`. By chapters 14 and 19 it is a value like `dark`, and tests can set it. A `draw` that isn't symmetrical needs it. (sonner.)

### Library

**37. `Menu` lets the press through that closes it, and doesn't take the focus.**

```mosaic
component Canvas {
  state circles = 0
  state open = false
  Column {
    Box(label: "Drawing", height: 200px, on click => circles += 1) {
      Box(label: "Circle", size: 40px, on click {}, on context_menu => open = true) {
        if open {
          Menu(on close => open = false) { MenuItem("Adjust", on click {}) }
        }
      }
    }
    Text("$circles circles")
  }
}
```

A right click opens the menu. A click beside it closes it, and also draws a circle: "1 circles". Chapter 13 says so, but on a drawing or a map nobody wants it. `Menu(modal: true)` gives "`Menu` has no property `modal`". Around it, `Layer(modal: true, anchor: .below) { Menu(…) { … } }` has no problems either, and then a press beside the menu never closes it. With a `Box` between the two it works. That is hard to find: the translator had it wrong at first.

The keyboard has another problem. `MenuButton` with two `MenuItem`s, then a click on it, Down and Enter: the menu closes and nothing was chosen, because the focus is still on the button. With Tab before Down it works. Chapter 13 has "arrows move" for `Menu`, and `input.md` of the skill says that menus "take the focus and give it back". `Menu` in `std/ui/overlays.mos` should take the focus, and have `modal`, which is on when `on context_menu` opens it. (seven_guis. Run.)

**38. A view of one's own can't receive text: no paste, no input method.**

```mosaic
component Editor {
  state text = ""
  Box(focusable: true, on paste(more) { text += more }) { Text(text) }
}
```

```
error[event.unknown]: neither `Box` nor views in general have an event `paste`
  = every view has `click`, `hover`, `key` and the other events of the pointer and the keyboard
```

An editor, a terminal, a table that is typed into and a drawing with text need what `TextInput` gets, and `on key` has only keys. The port puts a `TextInput` with `value: ""` where the cursor is, whose `on change` hands on what was typed. This works for typing. With an input method it gets every step ("While it does, `change` runs for every step with the text as it is on the screen", chapter 12), so か should arrive as "k" and then "か" (read, not run). A screen reader hears an empty field. There should be an event for typed, pasted and finished text, such as `on text(more)`, and something that says where the cursor is, for the window of the input method and the cursor of the terminal. (kilo.)

**39. There is no list to choose one thing from.** `mosaic docs list box` finds only `Role`, and `mosaic docs selectable list` finds `RowList`, which has no choice. Every list with details beside it needs one. In the port it is a `Scroll(role: .list_box, focus_group: .vertical, …)` with a `Text(role: .option, …)` for each name: 27 lines of 62. The first version needed Enter after each arrow, Page Up and Down only scroll, and the arrows go from the last name to the first. `Select`, `Combobox` and `CommandPalette` each have such a list inside. It should be `ListBox(label:, items:, name:, value: bind chosen)`. Additions, "What is still missing" 11, is about choosing several. (seven_guis.)

**40. Tests can't click at a place, click with the right button, or hold Alt with a letter.**

```mosaic
func f(view: TestView<int>) {
  view.find(.group, "Drawing").click(at: Point(10px, 20px))
  view.find(.group, "Drawing").right_click()
  view.press("t", modifiers: Modifiers(alt: true))
}
```

```
error[call.unknown_name]: `click` has no parameter `at`
  = it has no parameters

error[type.unknown_member]: `Found` has no member `right_click`

error[type.mismatch]: this is a `string`, and a `NamedKey` is expected
```

A test of a drawing, a map, a chart or a game can only click in the middle. That a press beside a menu closes it can't be tested, and it was wrong for a while (37). There should be `click(at:)`, `context_menu(at:)`, and `press` with a text. Additions 1 adds only Shift, for `shortcut`. (seven_guis, sonner.)

**41. `Toasts` cuts off the end of a message.**

```mosaic
component Save {
  consume toasts
  Column {
    Button(on click => toasts.show("Saving failed. The disk is full. Free some space, and try again.")) {
      "Save"
    }
    Toasts()
  }
}
```

In a window of 390px one reads "Saving failed. The disk is full. Free some space, and…". Beside an icon there is room for about 50 letters. What is lost is the end, where the reason or the advice stands, and there is no way to read it. A toast has one line, with `height: control.large` and `overflow: .ellipsis` in `std/ui/overlays.mos`. It should grow to two or three. (syncups. Painted.)

**42. No timer that repeats.** `while running { await clock.sleep(1s); tick() }` is what everybody writes, and it comes a little later each time, by what `tick` takes and what the timer is late. With 3 ms in a frame of 125 ms that is 43 s in half an hour. No test shows it, because a `TestClock` is exact. `mosaic docs timer` finds only `clock`. Both ports that need a beat count on a moment by hand. There should be `await clock.until(moment)`, or `clock.every(1s, () => …)`. (syncups, orca. The numbers are calculated.)

**43. A component can't give the focus back.** `focus` has `to(id)`, which looks inside of the calling component, and `clear()`. A layer gives the focus back only if it took it when it came. The layer of the toasts doesn't. So after Enter on "Dismiss" nothing has the focus, and people who use the keyboard begin at the top of the page. There should be `focus.back()`. (sonner. Read in chapters 13 and 15.)

**44. No number with at most so many decimals.** `fixed(5)` always has five, `32.00000`, and a `float` as it is has too many, `37.77777777777778`. `to_float32()` doesn't help: `"${(68.0 * 5.0 / 9.0).to_float32()}"` is `37.77777862548828`, where other languages write the shortest text that gives the same number, `37.77778`. The way out is `"${float.parse(value.fixed(5)) ?? value}"`, twice in this port and twice in `examples/apps/sheet`. There should be `value.rounded(to: 5)`, and `float32` should print its own shortest text. `text(digits:)` in the plan for languages has exactly so many as well. (seven_guis. Interpreter.)

**45. A text doesn't know how many cells it takes in a terminal.** `"漢字".cells` gives "`string` has no member `cells`". A program that puts a cursor into a row needs it, and the runtime has the tables (`crates/mosaic_text/src/shape/cells.rs`). The port has a table of 16 ranges of its own that is wrong for `✅`, `❌` and much of Thai and Hindi, and nobody notices, because the tests are in English. There should be `text.cells`, or a way to measure a text in a `Font`. (kilo.)

**46. `slice` in a loop is quadratic, and one `é` makes it twelve times slower.**

```mosaic
func found(text: string) -> int {
  var n = 0
  for i in 0..<text.count {
    if text.slice(i, i + 2) == "//" { n += 1 }
  }
  return n
}
```

| Letters | `int x; // ` repeated | `int é; // ` repeated | The second one with `text.chars()` |
| --- | --- | --- | --- |
| 10,000 | 4 ms | 39 ms | |
| 20,000 | 13 ms | 166 ms | |
| 40,000 | 53 ms | 658 ms | 1 ms |

It passes every test with English text. The comment at `slice` in `std/core/text.mos` should say what it costs, and `text.has("//", at: i)` would make the loop unnecessary for most. (kilo. Interpreter.)

**47. `FileError` has no `message`.** `if let .error(e) = await files.read("a") { problem = e.message }` gives "`FileError` has no member `message`", "`FileError` has no members". `HttpError` has one. The same `match` over `not_found`, `denied` and `failed(message)` now stands in `apps/notes`, `apps/commander`, `kilo` and `syncups`. (kilo.)

**48. `Select` and `RadioGroup` show only words.** Both have `name: (T) -> string` and nothing for a view. Colors, flags, avatars and icons need one. The port has a group of its own with 16 colored fields, 32 lines, with the role, `checked` and `focus_group` that the library's would have. `Table` has `view: ((T) -> View)?` beside its text, and these should have it too. (syncups.)

**49. `Slider` binds only a `float`.**

```mosaic
component A {
  state length = 10s
  Slider(label: "Duration", high: 30s, value: bind length)
}
```

```
error[type.mismatch]: this is a `Duration`, and a `float` is expected
maybe: divide by `1ms`
3 +   Slider(label: "Duration", high: (30s) / 1ms, value: bind length)

error[bind.type]: this is a `Duration`, and `value` is a `float`
  = a value that is bound goes both ways, so both have the same type; pass the value and handle the
    event to convert it
```

The same goes for `px` and `int`. So seconds and distances lose their unit in the state. For a value that is written `30s`, `1s` would keep the number, and not `1ms`. (seven_guis.)

**50. Layers know only the corners at the end, and the hint proposes the opposite one.** `Layer(anchor: .window_bottom_start)` gives "`Anchor` has nothing named `.window_bottom_start`", "maybe: use `.window_bottom_end`". The two corners should be there. Until then the message should say what works: `anchor: .window_bottom, width: 100%`, and in it a view with `align_self: .bottom_start`. (sonner.)

**51. `.curve` needs all six values, and the `ease` of CSS has no name.** `Motion.curve(400ms, 0.25, 0.1, 0.25, 1.0)` gives "`curve` also needs `delay: Duration`", while `ease_out`, `ease_in_out` and `linear` have `delay: Duration = 0ms`. `ease` is what CSS takes when nothing is said, so every translated `transition` needs it. There should be `ease`, and a function `curve` with the default. (sonner.)

**52. `padded` puts its zeros before the minus sign.** `(-5).padded(4)` is `00-5`, and `Date(-5, 3, 27)` becomes `00-5-03-27`. It should be `-0005` and `-0005-03-27`. `int.parse` reads the sign, so a date that somebody types can be such a year. (seven_guis. Interpreter.)

**53. `float.parse` gives `none` for `5.`, `.5` and `" 5"`.** Chapter 4 says so. In a field that is read with each letter, everybody who types `5.5` passes `5.`, and what depends on it stops for a letter. Rust reads the first two. (seven_guis. Interpreter.)

**54. No number in another base.** `int.parse(text, base: 16)` gives "`parse` has no parameter `base`", and there is no way back either. Colors, bytes and addresses need both. (orca.)

**55. Several items can't be put into a list in place.** `insert` takes one. A paste of many rows is `rows.slice(0, at).concat(new).concat(rows.slice(at + 1))`, which copies the list. `insert(items, at:)` and `remove(from:, to:)` would do. (kilo.)

**56. A row of a `RowList` that was deleted is gone at once.** `RowList` puts a `Column` around each row (`std/ui/lists.mos`), so an `exit` on one's own row doesn't run. Rows should move by themselves. Swiping to delete is on the list of additions already, "What is still missing" 21. (syncups. Read.)

**57. A `Section` in a `Sheet` has the same heading as the sheet.** Both are a `Heading` of level 2 (`std/ui/navigation.mos` and `overlays.mos`), so they look alike, and a screen reader hears two equal parts and not one in the other. `Section` has no `level`. (syncups. Read.)

### Runtime and engine

**58. A `Box` that fills and clips still pushes what is below it out of the window.**

```mosaic
component Main {
  Column(height: 200px, width: 300px) {
    Box(fill: true, clip: true) {
      Column {
        for i in 0..<20 { Text("Line $i") }
      }
    }
    Text("Status")
  }
}
```

`no problems in status, 1 file`. Painted, the `Box` is 480px high, and "Status" stands at 480 in a column of 200. This was the worst mistake of its port: it checked, all tests passed, and as soon as the window got lower, two lines were gone. `on resize` inside of the box went on giving the old height, too. In CSS, `overflow: hidden` lets it get smaller. Here only a `Scroll`, or what contains one, "can be cut short" (chapter 11), and `min_height: 0px` helps. `clip: true` should count as well. `language.md` says of what doesn't fit "`mosaic check` reports it", which it doesn't yet. When it does, it should name the `Box` with its `clip`: the list of problems of the program that paints names "Status" and the column. (orca. Painted.)

**59. A terminal gets the same colors whether it is dark or light.** `app` has `theme` and `dark_theme` for windows, and one `terminal_theme` for terminals. `theme_for` in `crates/mosaic_rt/src/runtime.rs` takes this one whatever the terminal says, and `mos_app` has one number for it. When the port was made, everybody with a light terminal got a dark program. Since `TerminalTheme` extends `Base`, everybody with a dark one gets a light program. The README of `mosaic_tui` says what is right, "with `look.dark` as `cx.appearance().dark` says". For this, both forms of the theme have to be in the program. Also, a program is told `dark` from the terminal (`turns.rs`) and not from the theme that is used, unlike in chapter 10, so its texts and its colors can disagree. (kilo. Read.)

**60. A struct in a state is one cell, so every change works out everything again.**

```mosaic
struct Both { typed: int = 0, grid: int = 0 }
func slow(n: int) -> int {
  print("worked out")
  return n
}
component Main {
  state both = Both()
  computed shown: int = slow(both.grid)
  Button(on click => both.typed += 1) { "$shown" }
}
```

It prints "worked out" three times for two clicks, though `both.grid` never changes. With `state typed` and `state grid` it prints it once. Chapter 14 says so, but the two programs look alike, and `mosaic-port` advises the slow one, "A component keeps it in one `state`", because it can be tested. In `orca`, each letter in the prompt works out all cells of the grid again. `both.grid` should depend on `both.grid` only. Until then it belongs in the skills. (orca. Run.)

### Documents and skills

**61. `clock.frame()` is described in two ways.** The comment in `std/core/services.mos`, and so `mosaic docs`, says that it "gives the time since the last one". Chapter 15 and the board say "from the call to that frame". For the first call in a loop these are different numbers. The comment is what is wrong. (seven_guis.)

**62. Nothing says how `IconData` fills holes.** `mosaic docs IconData` says only "0 fills the path". It uses the nonzero rule. `M2 2h20v20h-20z M8 8h8v8h-8z`, a square in a square that is drawn the same way round, is one full square, and with the inner one the other way round it has a hole. Many icons are made for `fill-rule="evenodd"`. Copied as they are, they check, and a check mark in a disc becomes a disc. There should be a field for the rule, or a sentence. (sonner. Painted.)

**63. A property of type `View` may be left out.** `component Frame { property children: View … }` and then `Frame()` has no problems. Chapter 8 says so: "A slot of type `View` without an argument and without a default is empty". `language.md` says "Without a default it is required". It should name the exception. (sonner.)

**64. One sentence about `animate` can be read in two ways.** "A change of `animate` itself counts from the next motion" (chapter 9). With `animate: if dragging { .instant } else { motion.settle }`, both the motion and the place change when the finger lets go. Does the view glide or jump? It glides, by a test of `mosaic_scene`. It is the most common use of a changing `animate`, so it should be the example. (sonner.)

### Seen in pictures

After this list was written, a small program around the engine of `crates/` painted all five and used them with mouse and keyboard. It found these, which no check and no test of a function can find. All were seen, at 1280 or 390px.

**65. Every `Menu` is as wide as the window.**

```mosaic
component App {
  Column(pad: 40px, align: .start) {
    Box(size: 30px, background: color.accent) {
      Menu(on close => {}) { MenuItem("Adjust diameter…", on click => {}) }
    }
  }
}
```

`MenuItem` has a `Text` with `fill: true` (`std/ui/overlays.mos`). By "A view fills because something inside it does" (chapter 11) the row, the column, the scroll and the layer around it ask for `1fr` too, and for a layer that is the window. `width: .hug` for the `Layer` in `Menu` corrects it: tried with a copy of the library, the menu is then as wide as its longest entry, at least 200px. The rule meets everybody who writes a small layer with a `Spacer` in it, so perhaps a layer that belongs to a view should never fill the window by itself. (seven_guis. Painted.)

**66. `focus.to` doesn't find a component.**

```mosaic
component App {
  consume focus
  state count = 0
  Column {
    Button(on click => focus.to("b")) { "Go" }
    Button(id: "b", on click => count += 1) { "Target" }
  }
}
```

After a click on "Go", "Go" still has the focus. With `Row(id: "b", focusable: true, label: "Target")` it works. Chapter 13 says that an `id` belongs to the component that writes it, but `nodes_made_by` in `crates/mosaic_interp/src/runtime/events.rs` compares who *made* the node, and the outermost node of a `TextField` is made by `Field`. So the usual "go to the first field with a mistake" does nothing, and in `syncups` a new attendee is typed into the name of the one before. `examples/apps/notes` needs it too. `TextField(autofocus: true)` is the same mistake and is known (additions 2). (syncups. Run.)

**67. A function without parameters that gives a view can't be kept.**

```mosaic
component App {
  state body: (() -> View)? = none
  Column {
    if let b = body { b() }
    Button(on click => body = () => Text("plain")) { "Go" }
  }
}
```

A click stops the program: "program.unsupported: a view was called". With a parameter it works. `Op::Block` in `crates/mosaic_interp/src/exec/slow.rs` makes a view and not a function when the block has no parameters. It should ask for the type of the expression. (sonner. Run.)

**68. A dialog with two buttons of one's own.** `actions: Row { … }` is what one writes, and in a narrow window "Resume" then stands alone above "Discard" and "Save and end", because the `Flow` of `Dialog` can only move the row as a whole. `actions: { … }` gives "a block is not a value here". What works is a function with a block, `func endings() -> View { Button(…) { … }  Button(…) { … } }`, which nobody finds. A slot of type `View` could take a block, as `children` does. (syncups. Painted.)

**69. `Segments` in a `Flow` are cut and don't break.** They fill, so they ask for no width, and a `Flow` breaks only for what a child asks for. Three words became "L…", "…" and "L…" beside a field, though the next line was free. The port says `min_width: 280px`. `Segments` should ask for what its words need. (sonner. Painted.)

**70. What stands at the end of a `ListRow` is larger than its title.** The title has `font.label`, and text given as children has the font of the page. Most rows end with a value, so `ListRow` could set `font.small` and `color.text_muted` for its children. (syncups. Painted.)

**71. Nobody follows links inside of the app.** The views ask for `Ask::Open("/…")`, and neither `mosaic_interp` nor `mosaic_tui` gives an address that begins with `/` to `router`. When somebody does: `NavItem` has `href: to` and also `on click => router.push(to)`, and would go there twice. (syncups. Read, and run.)

## What was good

A list of mistakes doesn't show it. This is what the translators wrote under "Good", brought together.

- **The whole program is a value.** An editor, an instrument, a drawing, a spreadsheet and a stack of toasts are each a struct with `mutating` functions, without a view. So `let before = e`, some keys, and `expect e == before` is a test. `kilo` was compared with a file that is read again after each of 2,000 random keys, `orca` with a model of the original in 5,000 random patches, and the sheet with another program in 60 random sheets. (kilo, orca, seven_guis, sonner)
- **Undo is a list of the values.** 14 lines in place of 127 in Rust, without commands and reverses. (seven_guis)
- **Nothing tells the view what has changed.** `computed` replaces `VecModel`, `FilterModel`, `ModelNotify` and shared cells. The spreadsheet has 95 lines for 244. The original keeps the number of a row in a filtered list and changes the wrong name after typing. That doesn't come up here. (seven_guis)
- **Optionals and enums show cases that the original hid.** In `orca`, `''` for a place outside of the grid and `||` for a missing number hid mistakes. In `sonner`, three flags that could contradict each other became one enum. `match` on an optional enum shows all dialogs, and none is forgotten. (orca, sonner, syncups)
- **`if let a = …, let b = …` and `?`** read dates and numbers from a text without a case for each mistake. (seven_guis, orca)
- **Services are a part of the language.** `service sounds { … }` is the interface and the default in one, and a second `service` is the fake. The original needs a protocol, an entry with a macro and a type for each. (syncups)
- **Tests don't wait.** Files are in memory, `TestClock` moves all waiting at once, and tests stand beside the code. Finding things by role and label made the labels better. (syncups, seven_guis)
- **`watch` with a wait in it, and `exit`.** The time of a toast is one `watch` with a `sleep`, for three refs, two functions and an effect. "Two seconds after the last pulse" is three lines. A view that leaves needs no mark and no timer that fits the CSS. Timers and tasks stop with their screen. (sonner, orca, syncups)
- **What a layer and the library do by themselves**: Escape, a press outside, giving the focus back, `disabled` for all that is in a view, and in the terminal raw mode, escape sequences and the size of the window, which are 138 of 987 lines in C. (sonner, kilo)
- **Memory.** Reading the C code, three places were found that read or write outside of a buffer. They can't happen here. (kilo)
- **Small things that whole libraries exist for.** `struct Id<T> { text: string }`, `with(…)` for changing a part, `Color.readable()` in place of a table of 16 cases, `rows[i].text = …` in a struct in a struct without a cost. (syncups, sonner, kilo)
- **Messages.** `case some(x)` says what Mosaic does instead, `access.no_label` says what to do, and a view where a root view belongs says `Column`. (syncups, sonner)
