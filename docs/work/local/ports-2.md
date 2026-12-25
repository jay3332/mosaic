# Programs translated to Mosaic, the second four
Status: ready
Updated: 2026-12-25 00:09 UTC
Paths: as on the board: `examples/ports/` and `skills/mosaic-port/`, and in commits of their own `skills/mosaic/references/` and `editors/`

On [the sixth machine](machine-6.md). It goes on from [the first report](ports.md).

## Done

Four programs, each in `examples/ports/<name>/` with its license, its tests and a README that says what became what.

| Port | From | Lines of the original | Lines here | Tests |
| --- | --- | --: | --: | --- |
| `conduit` | Elm | 3,726 | 2,330, and 743 for a server to try it with | 71, of which 57 ran |
| `jless` | Rust | 5,348 | 2,943, and 246 for the help and a sample | 120, of which 111 ran |
| `puzzles` | C | 10,988 | 4,806 | 131, of which 125 ran |
| `jetsnack` | Kotlin with Compose | 4,966 | 1,534, and 834 for drawings in place of photos | 28, of which 21 ran |

Lines without tests, comments and blank lines, counted the same way on both sides. The READMEs say what isn't in the port, so the numbers compare with care.

- `conduit` is an app with accounts, articles and comments, and a server inside of the program with invented people, so that it can be used without a network.
- `jless` is a viewer for JSON with the keys of vim, for terminals and windows.
- `puzzles` has four of the games, with the generators and the solvers that make sure of one solution, and the frame that they share.
- `jetsnack` is a shop with a theme, layouts and a header of its own. The photos of the original aren't in it: they come from another site with terms of its own.

What the translators learned is in `skills/mosaic-port/SKILL.md` and three pages of `skills/mosaic/references/`.

The next four, `ray_weekend`, `sqlime`, `glow` and `compass`, are nearly done, and come on `local/ports-3`.

## How it was tested

- `mosaic check` finds no problem in any of the four, and `mosaic fmt --check` nothing to change, with the command built from `2f2b684` of the shared branch. The code in the skills passes `skills/check.py`.
- **Tests that only call functions ran, 314 of 350, and all passed**, with the same small program as last time. The other 36 render a view, and nothing can run them yet.
- **All four were painted and used** at 1280 and 390 px, light and dark, `jless` also as a terminal, with the tool that is in `site/shots/painter` on `local/site`. What that showed in the ports is corrected. No port ran in a browser, as a native program or in a real terminal.
- The originals were only read, never built or run.
- Each port was written by one author and read by another one beside the original, file by file. The findings were tried again by a third one with small programs.
- The tests of `editors/` pass, with the sources of all ports among them.

## Questions

1. 72, 76, 78 and 79 are rules of the specification that did harm here. They need a yes or a no, not a correction.
2. In part 17 of `additions.md` and in the tasks I found no answer for 5, 35, 45, 49, 59, 63, 64 and 71 of the first report. The new ports met 5 and 45 again, and 80 belongs to 59.
3. 58 of the first report is to be built: `clip` lets a box get lower. Is a `TextInput` with several lines among what gets lower? In the programs so far it needs that most.

## For others

- **Whoever has the web target**: please look at 102 first. `<a href>` seems to take any address, also `javascript:`, while `openUrl` has a list of what is allowed.
- **`messages`**: the fixes of 76, 84 and 85 are called certain, and they do harm. The one of 76 takes away `private` and so makes a secret public.
- **`core`**: `min_height: 0px`, which two places in the skills recommend (58), fails in a column that fills the window. I left the sentences, because they go when `clip` is built.
- **Editors**: two commits outside of my paths. The grammars take patterns and calls with strings for what they are and not for the parameters of a function, and they see the second number in `0xc2..0xdf` and `1..9`. The ports showed both.

## Findings

The ten that hurt most: 83 (a change that gets lost), 101 (a page of `100%` never scrolls), 89 (JSON in camelCase), 90 (no regular expressions), 102 (what `href` opens), 103 (a page that keys can't scroll), 72 (rings that disappear), 84 (a fix that breaks a program), 93 ("more" shows less), 73 (`shared` in a list).

These come from four more programs: `conduit` (from Elm), `jless` (Rust), `puzzles` (C) and `jetsnack` (Kotlin with Compose), in `examples/ports/`. The numbers go on from [the first report](ports.md). "ports 58" is number 58 there, "site 21" is number 21 in the report about the site (`docs/work/local/site.md`, which comes with `local/site`), "apps 3" is number 3 in [the report about eight new programs](apps.md), and "additions 3" is part 3 of [the plan for additions](../../design/additions.md). What is decided there, in part 17 above all, isn't repeated.

Each entry ends with the ports that met it, and with how it is known where that isn't `mosaic check` alone. *Run* and *painted* mean a small program that paints with the engine and can click and type. *Interpreter* means a small program that runs tests of functions. *Read* means that nobody has seen it happen. Every program was tried again with the command built from `2f2b684` when this list was written.

### Language

**72. `focus_ring: .clear` takes the ring from everything inside, too.**

```mosaic
export component Main {
  Column(pad: space.xl, focusable: true, tab_index: -1, focus_ring: .clear) {
    Button(on click {}) { "Save" }
  }
}
```

`no problems in ring, 1 file`. After Tab, nothing shows that "Save" has the focus. A view that gets the focus only from the program, such as a list after a new page of it, is where one writes `.clear`. In the port, 30 links had no ring, and only the list of problems of the painted program said it. The documentation says "here and inside", so it is a rule and not a mistake. `.clear` should count for the view itself only, or the checker should say something when a control is inside. What works is `focus_ring: color.focus` on each control. (conduit. Painted.)

**73. What is `shared` is cut off by the list that it comes from, and stretched on its way.** By chapter 9, "the new view is painted moved and scaled so that its box is where the old one was", at its place in the tree. Two things follow for a card in a `Scroll` that opens as a page:

- On the way back, the new view is the card, and the `Scroll` around it cuts it off. One sees only the last bit of the way. Compose paints shared elements above everything while they move.
- A text with two lines on the card (138 by 40px) and one on the page (208 by 24px) begins 0.66 times as wide and 1.67 times as high. Round corners become ovals. Compose has a choice for each element: keep the shape, or lay it out anew in each frame.

While it moves, a shared view should be painted above the scrolls around it, and a view with text should keep its shape. Until then the port shares small parts, each with its own name. (jetsnack. Read, the sizes are painted.)

**74. Only what the view itself has can change gradually.**

```mosaic
draw Ring(part: Ratio) {
  func paint(canvas: Canvas, size: Size) {
    canvas.fill_rect(Rect(0px, 0px, size.width * part, 10px), color.accent)
  }
}

export component Main {
  state full = false
  Column {
    Ring(part: if full { 100% } else { 50% }, height: 10px, animate: motion.settle)
    Button(on click => full = !full) { "Go" }
  }
}
```

`no problems in numbers, 1 file`, and by chapter 9 the ring jumps from 50% to 100%. `animate` is for the view's own size, look and place, not for the arguments of a `draw` or a `layout`, and not for a `computed`. A ring that fills and a number that counts up need a loop over `clock.frame()`. In Compose, a spring drives any number. `animate` at a `draw` or a `layout` should also move its own arguments that are numbers, lengths, shares or colors. Ports 28 is about something else, a motion for each part of a view. (jetsnack. Read.)

**75. A trait can't have a type of its own, and what follows from it isn't found.**

```mosaic
trait Puzzle {
  type Hand
  func hand() -> Hand
}
```

```
error[syntax.misplaced]: a trait lists functions only
  = Ask for a value with `func type() -> T`.
```

The proposal doesn't help, because `T` is what is missing. A game has types for its parameters and for what the player holds, and which ones they are follows from the game. So they become parameters of the trait, and everything that is generic over a game lists all three: `Midend<P: Params, S: Puzzle<P, U>, U>`. And then the checker doesn't see that they follow:

```mosaic
trait Puzzle<P> {
  func size() -> P
  func is_solved() -> bool
}

struct Net { w: int }

extend Net: Puzzle<int> {
  func size() -> int = w
  func is_solved() -> bool = w == 1
}

func ending<P, S: Puzzle<P>>(of: S) -> string = if of.is_solved() { "Solved" } else { "" }

func say() -> string = ending(Net(w: 1))
```

```
error[type.unknown]: nothing in this call says what `P` is
   = a value with a type for `P` does, or a type for the result: `let x: … = …`
```

`Net` has only one `Puzzle<…>`, so `P` is `int`. Neither proposal helps, because `P` is neither in a value nor in the result. The second part is the smaller one to build, and helps at once. What works now is a default function in the trait instead of `ending`. (puzzles.)

**76. A type can't hide what is in it.** `export struct Token { private secret: string }` gives "members have no visibility such as `private`", with the certain fix to remove the word. Then every file can read `token.secret` and write `Token("made up")`. Chapter 7 wants it so. The original lets only one file open a token, and its checked form can only be made by the function that checks. A field without `export`, known to its module only, would also keep the constructor there. The fix shouldn't be certain: it makes public what somebody wanted to hide. (conduit.)

**77. There is no text in which nothing is special.**

```mosaic
func json() -> string = """{ "name": "b""""
```

A text between `"""` can't end with a quote, and the proposed fifth one doesn't close it either. `\` and `$` are read as in any other text, so the pattern `\d+` is written `\\d+`, and `"\d"` inside of JSON is `\\\"\\\\d\\\"`. Three tests of the port were wrong only because of that. Rust writes `r#"…"#`. SQL, TeX, paths of Windows and templates need it, too. (jless.)

**78. A long word breaks in a stretched text, and sticks out of a centered one.**

```mosaic
export component Main {
  Row(gap: space.md, align: .start) {
    Column(width: 120px) { Text("Donaudampfschifffahrt") }
    Column(width: 120px, align: .center) { Text("Donaudampfschifffahrt") }
  }
}
```

`no problems in word, 1 file`. The first word breaks. The second one is 173px wide in 120px and sticks out on both sides, because a view that isn't stretched is never narrower than its longest word (chapter 11). `language.md` says "A word longer than the line breaks anywhere". Centered titles and names are usual, and nobody tries a long one. In a `Column` or a `Box`, a text should be at most as wide as its place. What works is `width: .fill, text_align: .center`. (conduit. Painted.)

**79. A `layout` that is as high as it may be is 1,000,000,000px high in a column.**

```mosaic
layout OneOf(index: int) {
  func arrange(children: Children, limits: Limits) -> Size {
    children[index].place(x: 0px, y: 0px, width: limits.width, height: limits.height)
    return Size(limits.width, limits.height)
  }
}

export component Main {
  Column {
    OneOf(1) {
      Text("first")
      Text("second")
    }
    Text("below")
  }
}
```

`no problems in high, 1 file`, and "below" stands at 1,000,000,000px. By chapter 11, `arrange` runs with an unlimited height first. For the width, the same chapter corrects just this: "if the result is 10^9/2 or more, it is the largest" natural width of the children. The height needs the same rule. (jetsnack. Painted.)

**80. An app for windows and terminals writes its own tokens twice.**

```mosaic
theme Own: Base {
  color { mark = #ffcc00 }
}

theme OwnInTerminal: TerminalTheme, Own {}
```

```
error[syntax.expected]: expected `{`, but found `,`
```

`app` has `theme` and `terminal_theme`, and a theme extends one other. So the colors of the port stand twice in a file, letter for letter, and nothing says when they differ. A second theme behind the comma, of which only the tokens count that it adds, would do. It belongs to ports 59. (jless.)

**81. A list can't be taken apart by a pattern.** `case ["users", name] => name` gives "a list can't be taken apart by a pattern; tuples are written with parentheses", with the proposal `("users", name)`, which can't match a list. The parts of a path are the usual case. With `path.get(i) ?? ""` in a tuple, an empty part and a missing one are the same, and a longer path fits as well. (conduit.)

**82. Different things with the same trait can't stand in one list.** `List<Puzzle>` gives "`Puzzle` is a trait, not a type", which is a good message. A `route` takes only a fixed text. So each game stands in three places: a card, a route, and its own word for the address. If they differ, the card leads nowhere, and nothing says so. A `const` list of functions that give a view works, and helps with the cards (ports 67, below). (puzzles.)

### Checker

**83. A `mutating` function loses its change when it is called through a type parameter.**

```mosaic
trait Hand {
  mutating func press(n: int)
}

struct Finger { presses: int }

extend Finger: Hand {
  mutating func press(n: int) { presses += n }
}

func pressed<U: Hand>(start: U, n: int) -> U {
  var hand = start
  hand.press(n)
  return hand
}

test "a press is kept" { expect pressed(Finger(presses: 1), 2).presses == 3 }
```

`no problems in mutating, 1 file`, and the test fails: it is still 1. The same call on a `Finger` gives 3. When the program is painted, it stops with "a function that changes `self` needs a place". If `press` also gives back an enum, and a `match` in a generic struct looks at it, the interpreter itself panics. `Target::Trait` in `crates/mosaic_check/src/body/call.rs` makes an ordinary call of it, and only `Target::Mutating` goes through `call_mutating`. The port gives the changed value back instead: `func press(hand: U, input: Input) -> (U, Reply)`. (puzzles. Interpreter and run.)

**84. The fix for a case called `null` breaks the program.**

```mosaic
enum Token { case null  case number }

func name(token: Token) -> string = match token {
  case null => "null"
  case number => "number"
}
```

```
error[syntax.none]: `null` is written `none`
fix: write `none`
4 +   case none => "null"
```

The fix is certain, so `mosaic fix` writes `case none`, and then "a `Token` is never `none`". A word at the top of an arm is looked up among the cases first (chapter 5), and this should come before the advice for people from other languages. `case .null` works. (jless.)

**85. `mosaic fix` writes `consume outbox, outbox`.** It happens when a function that needs a service was imported, and the service wasn't:

```mosaic
import api.{submit}

export component Main {
  consume outbox
  Button(on click => submit()) { "Send" }
}
```

There are two errors, `name.unknown` with the fix `import api.{submit, outbox}`, and `needs.missing` with the fix `consume outbox, outbox`. Both are certain, `mosaic fix` makes both, and leaves "`outbox` is needed twice". A component that consumes an unknown name should count as having it, and then the second message doesn't come. (conduit.)

**86. `paint` and `arrange` may have effects, and a function that helps them must have some.**

```mosaic
draw Dot {
  func paint(canvas: Canvas, size: Size) {
    print("painting")
    canvas.fill_circle(Point(10px, 10px), 10px, #ff0000)
  }
}

export component Main {
  Dot(size: 20px)
}
```

`no problems in paint, 1 file`, and it prints "painting". The same is true for `arrange`. Chapter 11 calls both pure, except for the canvas and for `place`. On the other side, a helper that turns the canvas for a moment is refused:

```mosaic
func turned(canvas: Canvas, turn: deg, paint: (Canvas) -> void) {
  canvas.save()
  canvas.rotate(turn)
  paint(canvas)
  canvas.restore()
}
```

```
error[effect.not_pure]: this calls a function value that can have effects, which pure code can't do
  = functions are pure unless they say otherwise, and `turned` doesn't
maybe: let `turned` have effects
1 - func turned(canvas: Canvas, turn: deg, paint: (Canvas) -> void) {
1 + func turned(canvas: Canvas, turn: deg, paint: (Canvas) -> void) needs { } {
```

With `needs {}` it works, but only as long as `paint` isn't checked. When it is, there has to be another way: `canvas.turned(45deg) { … }` and `canvas.clipped(…) { … }` in the library, or a function with a `Canvas` as a parameter counts as painting. (jetsnack. Run.)

**87. The message about a function of a service shows what one has written.**

```mosaic
service FakeFiles for files {
  async func choose(types: List<string>, many: bool) -> List<DropItem> = []
}
```

```
error[service.signature]: `choose` isn't declared as in the service `files`
    = the service says `async func choose(types: List<string>, many: bool) -> List<DropItem>`
```

That is letter for letter the same. What is missing are the defaults, `= []` and `= false`, and the note leaves them out. It should name them and have a fix. (jless.)

**88. Four messages that don't say the way.** (jetsnack, puzzles.)

- `computed speed: float { … }` with several steps, as in Swift: "expected `=`, but found `{`". It should say "a `computed` is one expression. With several steps, write `func speed() -> float`."
- `draw Picture<S>(position: S, …)`: "expected `{`, but found `<`". It should say "a `draw` has no type parameters".
- `Border(2px, color.text)`, the order of CSS: two errors that are right, and a warning that isn't, "this color is written out, so no theme can change it", with the proposal `raw Border(2px, color.text)`. One message would do, "`Border` takes the color first", with a fix. An expression with an error should get no hints about style.
- `int.max`: "`int` has no member `max`", and no word about `int.greatest`.

### Library

**89. JSON whose names aren't snake_case can't be read.**

```mosaic
import json

struct Article {
  title: string
  tagList: List<string>
}

test "reads what the server sends" {
  let text = "{\"title\": \"Tides\", \"tagList\": [\"sea\"]}"
  expect json.decode<Article>(text).value?.title == "Tides"
}
```

This passes, with a warning: "field names are written in snake_case, unlike `tagList`", "maybe: rename it to `tag_list`". Whoever does that gets `no problems`, and the test fails, because the name isn't in the text any more. Many services write camelCase, and others write `kebab-case` or `@type`, which no field can be called. There is no way to give a field another name, and no type for any JSON. The port changes the names in the *text* before it reads it, 36 lines, which also changes the keys of maps. There should be `json.decode<Article>(text, names: .camel)`, and a name of its own for a single field. Until then, the warning shouldn't come for a struct that is decoded. (conduit. Interpreter.)

**90. There are no regular expressions.** `mosaic docs regex` says "nothing is documented about `regex`", and no design names them as missing. Searching with a pattern is half of the use of `jless`, so a sixth of the port is a reader for patterns and an engine, without look-around, names of groups and `\p{…}`. Whoever only wants to check a postal code writes it by hand, and often wrong. There should be a type `Regex` whose time is linear in the text, with `find_all`, `replace`, and an error that can be shown to a person. (jless.)

**91. A moment as servers write it can't be read.** `2018-02-14T09:30:00.250Z` is how nearly every service writes one. `Instant` and `Time` have no `parse`, and `Instant` has nothing that writes it. In JSON, an `Instant` is `{"ms":5000}`, and a text gives "expected an object but found a text". Nobody can change that for a type of their own either: `extend Moment: Codable {}` is `trait.overlap`, and there is nothing to put between the braces. So the port has every struct twice, one as it is sent and one as it is used, and what fails in the second step has no place in the text. There should be `Instant.parse(text)`, `instant.iso`, and an `Instant` in JSON as such a text. (conduit. Interpreter.)

**92. `json.encode` can't write `null` for a field.**

```mosaic
import json

struct User { name: string, image: string? }

test "a picture is taken away" { print(json.encode(User("ana", image: none))) }
```

It prints `{"name":"ana"}`. For services with PATCH, a missing name means "keep it", and `null` means "delete it". In a map and in a list, `none` is written as `null`. So the port sends a `Map<string, string?>`, which works only because all its values are texts. (conduit. Interpreter.)

**93. `max_lines: 0` beside `.ellipsis` is one line, and not all of them.**

```mosaic
export component Main {
  state all = false
  Column(width: 200px) {
    Text(
      "One two three four five six seven eight nine ten eleven twelve thirteen fourteen",
      max_lines: if all { 0 } else { 2 },
      overflow: .ellipsis,
    )
    Button("More", on click => all = true)
  }
}
```

`no problems in more, 1 file`. The text is 48px high before the press on "More", and 24px after it, so "more" shows less. The documentation says "0 is unlimited, except that `.ellipsis` alone means 1". Here it isn't alone, somebody wrote 0. It should be `max_lines: int? = none`, where 0 is always unlimited. What works is to change `overflow` to `.wrap` as well. (jetsnack. Painted.)

**94. A `Button` can't be a link.**

```mosaic
component Main {
  Button(role: .link, href: "/editor/tides") { "Edit article" }
}
```

```
error[event.unhandled]: nothing here handles the event `click` of `Button`
maybe: handle it
 2 +   Button(role: .link, href: "/editor/tides", on click { }) { "Edit article" }
```

"Edit article" looks like a button and leads to an address, so it should be a link for screen readers, for the middle button of the mouse and for "copy link". With `on click {}` it checks, but this looks like a mistake. So everybody writes `on click => router.push(…)`, and nothing says that this isn't a link. With an `href`, `click` shouldn't be required, and the role should follow. (conduit.)

**95. A link to where one is already adds one more step to go back.**

```mosaic
export component Main {
  consume router
  Column {
    NavItem("Home", to: "/")
    Text("${router.history.join(" ")}, back: ${router.can_go_back}")
  }
}
```

After two clicks on "Home" it says `/ / /, back: true`, and "back" does nothing twice. Browsers replace the entry when the address is the same. `push` in `std/core/services.mos` should do that, too. (conduit. Run.)

**96. `MenuButton` always shows its label, and can't look different.**

```mosaic
export component Main {
  Row {
    MenuButton(label: "A long name of a person", width: 120px) { MenuItem("Sign out", on click {}) }
  }
}
```

The label has 60px in a button of 36px, and goes over it at the top and the bottom. It isn't cut, and there is no way to say so. An icon or a picture in place of the label isn't possible, and there are no templates such as `Quiet` and `Small`. So the port builds it from a `Button`, a state and a `Menu`. (conduit. Painted.)

**97. `storage` says nothing when another window has changed something.** Somebody signs out in one tab, and the others should notice. Browsers have an event for it, which the original uses. Here `storage` has `get`, `set` and `remove`, so the port looks every second, as long as it runs. `storage.get` in a `computed` should change when another window writes. This belongs into additions 10. (conduit.)

**98. A test can't look inside of a part of the screen.** `view.find(.dialog, "Delete this article?").find(.button, "Delete article")` gives "`Found` has no member `find`". The question has a button with the same name as the page behind it, so `view.find` alone fails. What works is `find_all`, a `filter` and `last`. (conduit.)

**99. What drawing can't do.** (jetsnack.)

- `Border(.linear(…), 2px)` and `Icon(.plus, color: .linear(…))`: "`Color` has nothing named `.linear`". Rings with a gradient are the look of the original. A box in a box does it, but only on a page of one color. `Border` should take a `Paint`.
- A gradient can't repeat or turn back. One that goes over six cards took 15 lines that calculate the stops. Compose has `TileMode.Mirror`, CSS has `repeating-linear-gradient`.
- `Path("M10 0C15 5 …")` isn't possible, though `IconData` takes such a text. Everybody who draws has them. `Path.parse("…")` would do.

**100. Two small things.** (jless, puzzles.)

- `files.write` can't be told to write only a new file, so `jless` reads the whole file first and throws it away. Another program can make it in between, and it is lost then. `overwrite: false`, with `already_exists` in `FileError`, would do.
- `List` has no `swap(i, j)`, which every shuffle needs (apps 40 is about the same with `=`).

### Runtime and engine

**101. A page that is `100%` high becomes as high as what it holds, and never scrolls.**

```mosaic
export component Main {
  Box(size: 100%) {
    Scroll(size: 100%) {
      for i in 0..<40 { Text("Line $i") }
    }
  }
}
```

`no problems in percent, 1 file`. In a window of 300 by 400px, all three are 960px high, and the lower 560px can't be reached. With `.fill` in both places it is right. Chapter 11 says of a given height "The outermost view has one", so 100% should be 400px. Probably it is the column that the engine puts around the program (`Scene::new` in `crates/mosaic_scene/src/scene.rs`), the same that takes the keys in site 34. `100%` is what everybody writes who comes from CSS. (jetsnack. Painted.)

**102. Nothing says which addresses `href` opens, and on the web I found no list.**

```mosaic
export component Main {
  Text { Span("a boat", href: "javascript:alert(1)") }
}
```

`no problems in address, 1 file`. On native systems and in a terminal, only `http`, `https`, `mailto` and `tel` are opened, with tests (`is_harmless` in `mosaic_rt`, the same in `mosaic_shell` and `mosaic_tui`). For the web, `openUrl` has the same list, but the README of the runtime says "`<a href>` works by itself", and a link with `javascript:` would run in the page. The port shows texts from strangers, and only a list of its own keeps such links out. There should be one rule for all targets with the same test, and a sentence at `href`. (conduit. Read. Please look at it before the web target is used for anything.)

**103. Keys don't scroll what is inside of the view with the focus.**

```mosaic
export component Main {
  Column(width: .fill, height: .fill, focusable: true, autofocus: true, on key(_) => false) {
    Scroll(fill: true) {
      for i in 0..<40 { Text("Line $i") }
    }
    Text("Status")
  }
}
```

This is how one writes a page that scrolls, and that any other key closes. Page Down moves nothing: 0 of 784px. By chapter 13, keys scroll the innermost `Scroll` *around* the focus, and this one is inside. The wheel works, so nobody with a mouse notices. The help of the port couldn't be read with the keyboard, in a program for the keyboard. What works is `focusable` and `autofocus` on the `Scroll`, with `on key` around it. A key that nobody uses should scroll the only `Scroll` inside, or `mosaic docs Scroll` should show this example. (jless. Painted.)

**104. A `null` in a `Map<K, V?>` becomes something that is neither `none` nor a value.**

```mosaic
import json

test "written again" {
  let read = json.decode<Map<string, int?>>("{\"a\": null}").value ?? [:]
  print(json.encode(read))
}
```

The test stops with "none can't be written as JSON", and `read["a"]` isn't equal to `none`. A `List<int?>` and a field `int?` are right. `Value::some(read?)` in `crates/mosaic_interp/src/json/read.rs` wraps what is optional already. (conduit. Interpreter.)

**105. Nothing shows where a large list is copied.** Changing one row of 1.2 million costs nothing that one notices. It copies all of them if anybody else still holds the list, such as a `let before = rows` for an undo. That is 0.1 s here, and a quarter of a second at the first key in the port. Nothing in the program shows it. A tool should say at which line a large list was copied while the program ran. The interpreter also needs 11 s to read 9 MB of JSON with a parser written in Mosaic. (jless. Interpreter, the numbers of the port are read.)

### Documentation and tools

**106. The program that paints for these ports.** `seeing` may begin with it, and should leave these behind. Site 78 has three more. (jetsnack, jless, puzzles. Painted.)

- The list of problems says "none" for a program that is higher than its window (ports 58 and site 59, below).
- `Heading("Order (${count_text(3)})", use Above)` is painted without the template. With `"3 items"` it is right.
- A template from another module that calls a function of its module stops with "there is no name `across` here".
- With `--terminal`, an app that has a `terminal_theme` is painted with its `theme`.

### More on earlier findings

- **5** (types in tuples): the same behind `==`. For `p: (int, string?)`, `p == (1, "a")` gives "`==` can't compare a `(int, string?)` with a `(int, string)`", and `p == ("b", none)` fails as well. I found no answer to 5 on the board. (jless.)
- **19** (work of a service): `spawn store.save()` before `close()` ends with the screen as well, "0 saved". The rule speaks of a call that nobody awaits. It should say that `spawn` is one. (conduit.)
- **21** (shortcuts of the window): they must also work when *nothing* has the focus. Two ports lost all keys, one after a click beside the views that can have the focus, one because a button turned itself off with its own press. (jless, puzzles.)
- **24** (`inert`): it doesn't help here. A box for messages lies over the page, is empty for the most part, and has a button in it. Its empty part takes all presses, and `inert` would switch off the button as well. Nothing says "only what is in it can be pressed", as `pointer-events` does in CSS. (jetsnack.)
- **45** (cells of a text): a second program for the terminal has a table of its own for them. I found no answer on the board. (jless.)
- **46** (`has("//", at:)`): large texts are kept as `Bytes`, and there `index_of` takes only one byte. `index_of` for a part of a list would help both. (jless.)
- **58** (`clip`): `min_height: 0px`, which 58 and the skill advise, works only below a height in px. With `Column(height: .fill)` at the root, the usual one, "Status" still stands at 480 in a window of 200px. By chapter 11, the new rule should correct that, because the root then holds something that can be cut. Please make it a test. `kilo` has the mistake: made lower from 640 to 200px, its last row stays at 624. What the rule doesn't cover is a `TextInput` with several lines and `fill: true`: it can scroll, and pushes all below it out of the window. It should count like a `Scroll`. (jless.)
- **67** (functions that give a view): `let button = () => Button(…)` in a component and `button()` twice stops in the same way, and so does a `let` with a list of them. As a `const` of the module both work. (conduit, puzzles.)
- **apps 3**, additions 6 (events have no result): "open this, or tell me why not" is what every dialog needs whose check is on the other side. Without a result it has four parts: an event up, a state for the problem, a property down, and a state for the text that was tried, because the message has to go when the text changes. In C it is one line. If the decision stays, the guide should show this pattern. (puzzles.)
- **additions 7** (`key id { … }`): with a router one doesn't see it coming. From `/article/a` to `/article/b` the screen stays, and a half written comment goes to the next article. The guide should say it where it explains `route`. (conduit.)

And on findings of the site:

- **site 7** (rings cut off): `Dialog` and `Menu` do it too. The first `Switch` in a `Dialog` has a ring without its upper side. (puzzles, conduit.)
- **site 11** (`hide_label`): `Slider`, under a title that says the same. The port calls it "per serving" now, and that is all that a screen reader says. (jetsnack.)
- **site 24** (texts in addresses): `router.push("/profile/$name")` has the same hole, since `route` decodes each part. A way that can't be forgotten would be best, such as `path: ["profiles", name]`. (conduit.)
- **site 35** (`drag` without an axis): a row in the cart that can be swiped away. The port has a gesture of 40 lines, and measures the speed itself, because only a `Drag` knows it and a `Pointer` doesn't. (jetsnack.)
- **site 43** (spaces without a width): also at the end of a text. `Text("name: ")` is 46px wide, as `Text("name:")` is, so `Row { Text("name: ") Text("true") }` shows "name:true". All tests had passed, since they compare texts. A message for a text that ends in a space would find it. (jless.)
- **site 52** (`Direction` from nowhere): also for `[.enter, .space].contains(k.named)`. (puzzles.)
- **site 59** (`self.width`): with `self.height` it is worse, because `min_height: 0px` doesn't help below a root that fills. A square made from both pushed the last row of a page out of a low window. What works is a `Box(size: 0px, align: .center)` around it. (puzzles.)
- **site 64** (what is inside can't follow what is around): a state and three handlers for "pressed" in each of two controls. (jetsnack.)

### What was good

- **Values.** Undo over "new game" is an assignment. In C, the game writes itself into a buffer and reads itself again.
- **`async computed`.** An answer that comes too late can't win, and five pages with four states of loading each became one component.
- **Rules without a window.** All four ports test what they do as functions, `jless` with 4,000 random keys and sizes. Its lines are values, and comparing them found two mistakes of the original.
- **Traits that give views.** The frame of `puzzles` has one page for all games, and knows nothing about how one looks.
- **Services.** `cart` and `snackbar` are 74 lines in place of 130, and passing the session on through every page is gone.
- **Templates and layouts of one's own.** `Gradient for Button` keeps the keyboard and the focus, and the header that folds up is a pure function with tests.
- **`event.unhandled`.** The seven buttons of `jetsnack` that did nothing can't be overlooked.
- **Exact numbers.** With `float32`, a generator from C makes the same 30 puzzles, bit for bit.
