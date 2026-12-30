What `mosaic docs` says about the language itself: under a heading with its names, a few lines and one example. The library is documented in `std/`. Tests check that every keyword is here and that the examples have no problems.

# word

## let, var

`let` names a value, and `var` makes a slot that can be assigned. Both are copies: changing one never changes where it came from. `let user = found else { return }` leaves when there is nothing.

```mosaic
func longest(names: List<string>) -> string {
  var best = names.first else { return "" }
  for name in names {
    if name.count > best.count { best = name }
  }
  return best
}
```

## func, return

The types of parameters and of a result are always written. The body is `= value`, or a block that needs `return` to give a value. Defaults make parameters optional, and `area(2.0, height: 3.0)` names one.

```mosaic
func area(width: float, height: float = 1.0) -> float = width * height

func sign(of: int) -> string {
  if of < 0 { return "-" }
  return ""
}
```

## if, else

Chooses views, statements or values. As a value it needs `else`, and the last expression of each branch counts. `if let name = found` goes on with what is in an optional, and `if let .error(e) = answer` with one case.

```mosaic
import std.ui.{Link}

component Greeting {
  property name: string?
  property late: bool = false
  if let name = name {
    Text("${if late { "Good evening" } else { "Hello" }}, $name")
  } else {
    Link("Sign in", href: "/sign-in")
  }
}
```

## match, case

Chooses by the form of a value. It must cover every case, and `case _` stands for the rest. At the top of an arm a case can be written without its dot; everywhere else it needs it, and a word without a dot is a new name.

```mosaic
import std.http.{HttpError}

func words(answer: Result<int, HttpError>) -> string = match answer {
  case ok(0) => "Nothing"
  case ok(n) if n > 99 => "Many"
  case ok(n) => "$n"
  case error(.offline) | error(.timeout) => "Try again later"
  case error(e) => e.message
}
```

## for, in, key

Goes through lists, sets, maps, texts and ranges: `1..5` includes 5, `0..<5` doesn't. In a view, `key` says what stays the same when items move or change, so that state, focus and motion stay with them. `x in list` asks whether it is there.

```mosaic
struct Task { id: int, text: string }

component Tasks {
  property tasks: List<Task>
  Column {
    for (i, task) in tasks.enumerated() key task.id { Text("${i + 1}. ${task.text}") }
  }
}
```

## while, break, continue

`while` repeats as long as a condition holds. `break` leaves the innermost loop, and `continue` goes on with its next round. Both work in `for` too.

```mosaic
func halvings(number: int) -> int {
  var (left, count) = (number, 0)
  while left > 1 {
    left /= 2
    count += 1
  }
  return count
}
```

## is

Tests a pattern: `step is .done`, also with alternatives, `step is .paid | .sent`. To go on with what a case holds, use `if let .failed(e) = load { … }` or `match`.

```mosaic
import std.http.{HttpError}

func can_retry(error: HttpError) -> bool = error is .offline | .timeout
```

## none

No value. It fits every optional type `T?`. `x ?? y` gives `y` instead, `x?.count` stays `none`, and `if let v = x { … }` goes on only with a value.

```mosaic
struct Person { name: string, email: string? = none }

func address(person: Person) -> string = person.email ?? "no address"
```

## async, await, spawn

An `async func` can wait, and so can handlers, `watch` and `mount`. `await f()?` waits and leaves on an error, `(await f()).map(…)` goes on with the result, and `await (f(), g())` waits for both. `spawn f()` doesn't wait. What waits, such as a request, is cancelled when its component goes away, as when `if asks { Answer() }` leaves it out.

```mosaic
import std.http.{HttpError}

async func title(id: int) -> Result<string, HttpError> needs { http } {
  let answer = await http.get("https://example.com/$id")?
  return .ok(answer.text.lines()[0])
}
```

## needs

The services that a function, `watch` or `mount` uses. Without it, a function outside of components has no effects and gives the same answer every time. A component says `consume` instead.

```mosaic
import std.time.{Time}

func greeting() -> string needs { clock } =
  if Time.at(clock.now()).hour < 12 { "Good morning" } else { "Hello" }
```

## defer

Runs a statement when the block ends, however it ends. In a `mount` that is when the component goes away. The last `defer` runs first.

```mosaic
import std.ui.{Button}

component Save {
  consume files
  state saving = false
  Button(
    busy: saving,
    on click {
      saving = true
      defer saving = false
      let _ = await files.write("note.txt", "Hello")
    },
  ) { "Save" }
}
```

## import, as, export

A file is a module. `export` shows something to others, together with the types that it names. `import cards.row.{Row as CardRow}` reads `src/cards/row.mos`. Known without an import are the basic types, `List Map Set Result Load View TextPart`, `min max run print panic asset`, `Border Font Transition`, and the plain views `Row Column Box Grid Flow Scroll Spacer Text Span TextInput Image Icon Layer Router`. Everything else of the library is in a module that begins with `std.`: `std.ui` (every component with a design, themes, `toasts`), `std.style`, `std.drawing` (`Canvas`, `Point`, `Size`), `std.input` (`Key`, `Pointer`), `std.time` (`Date`, `Instant`), `std.http`, `std.files`, `std.binary` (`Bytes`), `std.num` (`clamp`), `std.text`, `std.threads`, `std.json`, `std.url`, `std.regex`, `std.locale`, `std.app`, `std.test` (`TestClock`), `std.markdown`, `std.code`, `std.icons`.

**Don't look modules up and don't guess them: write the names, then run `mosaic fix`. It writes the import lines.**

Without an import: services after `consume clock` or `needs { http }`, templates of an imported component (`Button(use Primary)`), members, and names behind a dot such as `.star`. `space.md`, `color.accent` and the other tokens come with any import from `std.ui`, or with `import std.ui.{Base}`. A theme made from the library's look says `theme Mine: Base`.

```mosaic
export struct Song { title: string }

export func shown(song: Song) -> string = song.title.capitalized()
```

## const

A value that is calculated when the program is compiled, at the top of a file or in a type: `Track.empty`.

```mosaic
const most_guests: int = 8
const sizes = [16px, 24px, 32px]
```

## struct

A value with named fields. `Track(id: 1, title: "Intro")` makes one, `track.with(title: "Outro")` gives a changed copy, and a `var` or `state` is changed in place: `track.title = "Outro"`.

```mosaic
struct Track {
  id: int
  title: string
  length: Duration = 0s
  computed minutes: float = length / 1min
  func label() -> string = "$title, ${minutes.fixed(1)} min"
}
```

## enum

One of several cases, which may hold values. Write `.done` where the type is known and `Step.done` elsewhere, and take it apart with `match`. A value can have a default, as in `case failed(code: int = 0)`. Without values, `Size.cases` lists all of them.

```mosaic
enum Step {
  case address
  case payment(card: string)
  case done

  computed title: string = match self {
    case address => "Address"
    case payment(_) => "Payment"
    case done => "Thank you"
  }
}
```

## extend

Adds functions, computed values and constants to a type, also to one of the library, or gives it what a trait asks for.

```mosaic
struct Song { title: string, plays: int }

extend Song: Comparable {
  func compare(other: Song) -> Order = plays.compare(other.plays)
}
extend int {
  func of(one: string, many: string) -> string = "$self ${if self == 1 { one } else { many }}"
}
```

## trait

Functions that a type promises to have. `extend Card: Priced { … }` keeps the promise, and `<T: Priced>` asks for it. The library has `Comparable` and `Describable`; `Equatable`, `Hashable` and `Codable` come by themselves. In `<P, S: Puzzle<P>>`, `P` follows from `S` if that has one `Puzzle<…>` only.

```mosaic
trait Priced {
  func price() -> float
}

func total<T: Priced>(items: List<T>) -> float = items.map(i => i.price()).sum()
```

## type, where

`type` gives a type another name. With `where`, only values fit for which the condition holds: the compiler proves it, or asks for `Percent.from(x)`, which gives `Percent?`, or `Percent.clamp(x)`. A text can have a condition, too: `type Email = string where self.contains("@")`.

```mosaic
type Percent = int where self >= 0 && self <= 100

func share(part: int, whole: int) -> Percent = if whole == 0 { 0 } else { Percent.clamp(part * 100 / whole) }
```

## static, mutating, self

A `static func` belongs to the type: `Path.line()`. A `mutating func` may change its fields, and can only be called on a `var` or `state`. `self` is the value itself, and in a component the component: `self.width`.

```mosaic
struct Counter {
  count: int = 0
  static func from(count: int) -> Counter = Counter(count)
  mutating func add(by: int = 1) { count += by }
}
```

## private

`private` keeps a member of a type or service to its file. If a private field has no default, only that file can make the struct. With one, it is `Codable` only if the file says `extend Token: Codable { }`.

```mosaic
struct Token {
  id: int
  private secret: string
  static func new(id: int) -> Token = Token(id: id, secret: "s$id")
  private func check() -> bool = secret != ""
  func is_fine() -> bool = check()
}
```

## component

A piece of interface with one view in it, which may be an `if` or a `match`. `property` is what comes in, `event` what goes out, `state` what it remembers. It takes all arguments that views take: `mosaic docs View`.

```mosaic
import std.ui.{IconButton}

component Stepper {
  property value: int
  event change(value: int)
  Row(gap: space.sm) {
    Text("$value")
    IconButton(icon: .plus, label: "More", on click => change(value + 1))
  }
}
```

## property

What a component gets from outside. It can't be changed in it: ask for that with an `event`. Without a default it is required. The first one can be passed without its name, and one with the name `children` takes what stands in the braces.

```mosaic
import std.ui.{Heading}

component Panel {
  property title: string
  property open: bool = true
  property children: View
  Column(gap: space.sm) {
    Heading(title)
    if open { children }
  }
}
```

## event

What a component tells its parent, called like a function. With `?` nobody has to listen, and `if remove != none` asks whether somebody does. An event gives no answer, so what a `key` handler returns is decided in the component.

```mosaic
import std.ui.{IconButton}

component Chip {
  property text: string
  event remove?()
  Row(
    gap: space.xs,
    on key(k) {
      if !k.is(.delete) { return false }
      remove()
      return true
    },
  ) {
    text
    IconButton(icon: .x, label: "Remove $text", on click => remove())
  }
}
```

## on

Handles an event, as an argument of a view: `on click => save()` or `on click { … }`. All events of views are in `mosaic docs View`. A `key` handler returns `true` when it used the key; otherwise the key goes on to the view around it.

```mosaic
component Hint {
  state inside = false
  Box(on hover(is_inside) => inside = is_inside, on key(k) => k.is(.escape)) {
    if inside { "Press Escape" } else { "Come here" }
  }
}
```

## state

What a component or service remembers. Assigning to it updates everything that shows it. It is made when the component appears, and lost when it goes away. What can be calculated is `computed` instead.

```mosaic
import std.ui.{Button}

component Counter {
  state count = 0
  Button(on click => count += 1) { "Pressed $count times" }
}
```

## computed

A value that is made of others and always up to date. It is never assigned, and has no effects. One that needs several statements is `run(() => { … })`.

```mosaic
import std.ui.{Base}

component Bill {
  property prices: List<float>
  computed total = prices.sum()
  Text("€${total.fixed(2)}", font: font.title)
}
```

## async computed

Calls an async function, and calls it again when what it depends on changes. It gives a `Load`: `loading`, `failed` or `ready`. `user.value` is the last result, also while loading, and `user.reload()` starts again.

```mosaic
import std.ui.{ErrorNote, Skeleton}

component Note {
  property path: string
  consume files
  async computed text = files.read(path)
  match text {
    case loading => Skeleton(rows: 3)
    case failed(_) => ErrorNote(message: "$path can't be read", on retry => text.reload())
    case ready(text) => Text(text)
  }
}
```

## bind

`value: bind name` passes a value and takes changes back, the same as `value: name, on change(v) => name = v`. It works for a property `x` with an event `change` or `x_change`, and reaches into fields and lists: `bind form.email`.

```mosaic
import std.ui.{TextField}

component Login {
  state email = ""
  TextField(label: "Email", value: bind email)
}
```

## watch

Runs after a value has changed, not at the start. A new change stops a run that still waits, also one that the `watch` makes itself. To derive a value use `computed`, and to load one `async computed`.

```mosaic
import std.ui.{SearchField}

component Search {
  event search(text: string)
  consume clock
  state text = ""
  watch text {
    await clock.sleep(300ms)
    search(text)
  }
  SearchField(value: bind text)
}
```

## mount

Runs once, when the component is on the screen. A `defer` in it runs when the component goes away. Whatever still waits then stops.

```mosaic
component Timer {
  consume clock
  state seconds = 0
  mount {
    while true {
      await clock.sleep(1s)
      seconds += 1
    }
  }
  Text("$seconds s")
}
```

## page

What is true of the page that the component is shown on: `title`, `description`, `picture`, `listed`, `about` and `also`. The title is that of the window on every target, and the rest is for search engines and links. Of several components that say something, the inner one counts. It has no layout and no effect.

```mosaic
import std.ui.{Heading}

component Recipe {
  property name: string
  property about: string
  page(title: name, description: about)
  Column(gap: space.md) {
    Heading(name)
    Text(about)
  }
}
```

## context, provide, consume

A `context` is a value for a part of the tree: `provide` sets it for everything inside, and `consume` reads it. `consume` also asks for a service, and `provide clock = TestClock() { … }` puts another one in its place.

```mosaic
import std.ui.{Base}

context compact: bool = false

component Line {
  consume compact
  Text("A line", pad_y: if compact { space.xxs } else { space.sm })
}

component Lines {
  Column {
    provide compact = true { Line() }
  }
}
```

## service

State and functions that everybody can share, by name and without passing them on. `consume cart` asks for it. Only its own functions change its state. `service FakeCart for cart` can stand in for it, as in tests.

```mosaic
import std.ui.{Button}

service cart {
  state items: List<string> = []
  func add(item: string) { items.push(item) }
}

component CartButton {
  consume cart
  Button(on click => cart.add("Tea")) { "Add (${cart.items.count})" }
}
```

## template, set

A look for one kind of component, with parameters if needed. `set` gives an argument a value, and `when` does it under a condition. Arguments of a call win over it.

```mosaic
import std.ui.{Button}

template Pill(tint: Color) for Button {
  set background = tint
  set radius = radius.full
  when hovered { set shadow = shadow.md }
}

component Buy {
  event buy()
  Button(use Pill(color.accent), color: color.on_accent, on click => buy()) { "Buy" }
}
```

## use

Applies a template, `Button(use Primary, …)`, or attaches a gesture, `Box(use Swipe(on end(d) => turn(d)))`. In a theme, `use Pill for Button` gives a template to every button.

```mosaic
import std.ui.{Button}

component Delete {
  event delete()
  Button(use Danger, on click => delete()) { "Delete" }
}
```

## when

Changes the look while a condition holds: `hovered`, `pressed`, `focused`, `disabled`, `selected`, `checked`, `dark`, `self.width < 480px` or a property, joined with `&&`, `||` and `!`. In a `gesture` it is a phase.

```mosaic
import std.ui.{Base}

component Tile {
  property chosen: bool
  Box(
    width: .fill,
    pad: space.lg,
    when chosen { set border = color.accent },
    when self.width < 480px { set pad = space.sm },
  ) { "A tile" }
}
```

## theme

The look of an app as tokens. A few knobs in `look` change all of them, single ones can be set, and new ones added. The dark form is made from it. `mosaic docs tokens` lists what there is.

```mosaic
import std.style.{oklch}
import std.ui.{Base}

theme Orchard: Base {
  look { hue = 140.0, accent_hue = 150.0, roundness = 1.5 }
  color { danger = oklch(0.55, 0.2, 25.0) }
  space { gutter: px = 20px }
}
```

## raw

Says that a color or distance is written out on purpose, instead of taken from the theme. Look for a token first: `mosaic docs tokens`. It stands in front of the whole value, or of that of one branch.

```mosaic
import std.ui.{Base}

component Tape {
  Box(height: 24px, background: raw #ffd400, pad_x: space.md) { "Fragile" }
}
```

## layout

Places children in a way that `Row`, `Grid` and the others can't, and is used like a component. What it takes stands in parentheses. `arrange` measures and places each child, and gives the size of the whole. See `Child` and `Limits`.

```mosaic
import std.drawing.{Children, Limits, Size}

layout Stairs(step: px) {
  func arrange(children: Children, limits: Limits) -> Size {
    var y = 0px
    for (i, child) in children.enumerated() {
      child.place(x: step * i, y: y)
      y += child.height
    }
    return Size(limits.width, y)
  }
}
```

## draw

Paints what views can't show, and is used like a component: `Ring(part: 40%, size: 48px)`. What it takes stands in parentheses. `paint` gets a canvas and the size that the view has. See `Canvas`, `Path` and `Stroke`.

```mosaic
import std.drawing.{Canvas, Size, Stroke}

draw Ring(part: Ratio, tint: Color = #3366cc) {
  func paint(canvas: Canvas, size: Size) {
    let line = Stroke(4px, tint, cap: .round)
    let radius = size.shortest / 2 - 2px
    canvas.arc(center: size.center, radius: radius, start: -90deg, sweep: 360deg * part, stroke: line)
  }
}
```

A shape from an SVG file is the text in the `d` of its `path`: `Path.parse("M4 12h16")`, or `none` if that isn't one.

Many parts of one picture, such as the tiles of a map, are one call: `canvas.sprites(sheet, tiles.map(t => Sprite(t.place, part: t.part)), smooth: false)`.

## gesture, go

Turns presses into events of its own, for what `on drag` and `on long_press` don't cover. The first `when` is where it starts, and `go` changes the phase. `claim()` takes the press away from everybody else. A view takes it with `use`: `Box(use Swipe(on left => next()))`.

```mosaic
import std.input.{claim}

gesture Swipe {
  event left()
  state start: px = 0px
  when idle {
    on pointer_down(p) {
      start = p.position.x
      go down
    }
  }
  when down {
    on pointer_move(p) => if start - p.position.x > 48px {
      claim()
      left()
      go idle
    }
    on pointer_up => go idle
  }
}
```

## app, route, window, targets

The program: its settings, such as `title`, `icon = "icon.png"` and `id`, its places and its windows. The first `route` that fits an address is shown where `Router()` stands, with `route.id` for `:id`. A file without an `app` shows its only exported component.

```mosaic
app Shop {
  title = "Shop"
  targets { web, linux, terminal }
  route "/" => Text("Home")
  route "/product/:id" => Text("Product ${route.id}")
  window Main(width: 960px, min_width: 320px) { Router() }
  on stop(problem) { storage.set("problem", problem.message) }
}
```

`on stop` runs once when the program has stopped, to save something. Nothing goes on afterwards.

Only the first window is there at the start. `window.open(.settings)`, with `consume window`, opens `window Settings(width: 480px) { SettingsPage() }`, or brings it to the front: `Command("Settings…", keys: Shortcut(","), run: () => window.open(.settings))`. What both windows need is in a service. In pages, on phones and in terminals the window covers the first one, and so it does in tests: `view.shortcut(",")`, then `view.has(.dialog, "Settings")`. `window.close()` in it closes only it.

## test, render, expect, with, at

`render C() with { clock } at (390px, 844px)` shows a component without a window, with other services and in a size. Views are found as people find them, by role and name. Time stands still until `clock.advance(1s)`. `test "…" with { clock: TestClock() } { … }` gives it to functions that the test calls itself. `mosaic docs TestView` lists what a test can do.

```mosaic
import std.ui.{TextField}

component Hello {
  state name = ""
  Column {
    TextField(label: "Name", value: bind name)
    Text("Hello $name")
  }
}

test "says hello" {
  let view = render Hello()
  view.find(.text_field, "Name").type("Ana")
  expect view.text.contains("Hello Ana")
}
```

## explore, vary, across, judge

Shows variants of a component next to each other, to choose from: `vary` lists what to try, `across` the sizes, and `judge` what to look at.

```mosaic
import std.ui.{Heading}

component Hero {
  Heading("Fresh bread, every morning", level: 1)
}

explore Hero {
  vary theme.look.accent_hue in [30.0, 150.0, 260.0]
  across self.width in [320px, 768px]
  judge hierarchy && balance
}
```

## spec, given, assert, budget, forall, exists

What must always hold in a component. The compiler proves each `assert` for every width and every text, or shows where it fails. `given` limits what it must hold for, and a `budget` is measured.

```mosaic
import std.ui.{IconButton}

component Bar {
  property title: string
  Row(width: .fill, gap: space.sm) {
    Text(title, overflow: .ellipsis, fill: true)
    IconButton(icon: .menu, label: "Menu", on click {})
  }
  spec {
    given self.width in 200px..2000px
    assert forall v in self.children { v.right <= self.right }
  }
}
```

## semantics

What the outermost view of a component means to people who can't see it: its role and name. The arguments `role:` and `label:` of the view do the same.

```mosaic
component Stars {
  property count: int
  semantics(role: .image, label: "$count of 5 stars")
  Row {
    for _ in 0..<count { Icon(.star) }
  }
}
```

## kernel, reference, impl, verify, keep

A function for hot loops: `reference` says simply what it does, and each `impl` is a faster form that is compared with it. `darken.over(pixels, 128)` works on a whole list.

```mosaic
type Weight = int where self >= 0 && self <= 256

kernel darken(a: uint8, by: Weight) -> uint8 {
  reference = uint8.clamped((int(a) * (256 - by)) >> 8)
  impl portable = uint8.clamped(int(a) - ((int(a) * by + 255) >> 8))
  verify exhaustive
}
```

## extern, pure, out, close, cancel

Calls functions written in C, Rust or JavaScript. The C compiler compares declarations in C with the header. A function has effects unless it is `pure`. In C, `out` marks what comes back through a parameter, `close:` says how to close a handle, `cancel:` how to end a call that runs, and `keep` that C uses a value after the call.

```mosaic
extern js "marked" version "18" {
  pure func parse(markdown: string) -> string
}
```

## platform

Embeds a view that the system or a library of another language has, such as a map, with an `impl` for each target. It is used like a component.

```mosaic
platform MapView {
  property zoom: float
  event move(zoom: float)
  impl ios "MapKit.MKMapView"
  impl web "maplibre-gl.Map"
}
```

## intrinsic

Marks what every target brings along by itself. It is only for the library.

# type

## bool, true, false

Yes or no. `&&`, `||` and `!` combine them, and conditions take nothing else: `if count > 0`, `if name != ""`.

```mosaic
func is_open(hour: int, holiday: bool) -> bool = !holiday && hour >= 9 && hour < 18
```

## int, int8, int16, int64, uint8, uint16, uint32, uint64

A whole number of 32 bits, `int`, or of another size. A result that doesn't fit stops the program. `7 / 2` is 3. An `int` becomes a `float` where one is expected; in calculations write `float(n)`.

```mosaic
func average(sum: int, count: int) -> float = float(sum) / float(max(count, 1))
```

## float, float32

A number with a fraction: `2.5`, `1e-3`. `x.round()` gives an `int`, and `x.fixed(2)` a text with two decimals.

```mosaic
func price(net: float, tax: float = 0.21) -> string = "€${(net * (1.0 + tax)).fixed(2)}"
```

## float2, float3, float4

Two, three or four numbers in one value, with the parts `x`, `y`, `z` and `w`. `+`, `-` and `*` work part by part, and `*` and `/` with a `float`. `v.dot(w)`, `v.length`, `v.normalized` and `v.mix(w, 0.5)` are members. `Point` has the same operators, but no product of two points.

```mosaic
import std.num.{float3}

func lit(color: float3, light: float3) -> float3 = color * light + 0.1 * color
```

## string

Text: `"Hi $name, ${a + b}"`, or `"""` around several lines. A plain dollar sign is `\$`. In `#"\d+ "quoted" $5"#` nothing is special, and `#"""` … `"""#` does the same over several lines. Positions count characters.

```mosaic
func short(name: string) -> string = if name.count > 20 { "${name.slice(0, 19)}…" } else { name }
```

## char

One character, in single quotes: `'a'`. `"$c"` makes a text of it, and `text.chars()` gives those of a text.

```mosaic
func digits(text: string) -> int = text.chars().count_where(c => c.is_digit())
```

## px

A length on the screen: `16px`. `40px * 2` and `40px / 8px`, a `float`, work, and `px(x)` makes one from a number. For distances the theme has tokens such as `space.md`.

```mosaic
func cell(width: px, columns: int, gap: px) -> px = (width - gap * (columns - 1)) / columns
```

## fr

A share of the free space: two views with `1fr` and `2fr` get one and two thirds of it. `.fill` and `fill: true` are `1fr`.

```mosaic
import std.ui.{Base}

component Halves {
  Row {
    Box(width: 1fr, height: 80px, background: color.accent)
    Box(width: 2fr, height: 80px, background: color.accent_soft)
  }
}
```

## Ratio

A share: `50%` is a half, and `1.5x` one and a half. It multiplies every length and time, and counts as a `float` in calculations. The share of two whole numbers is `float(a) / float(b) * 1x`, since `1 / 2` is 0.

```mosaic
import std.ui.{Progress}

component Done {
  property done: int
  property count: int
  Progress(label: "Done", value: float(done) / float(max(count, 1)) * 1x)
}
```

## deg

An angle: `90deg`. It turns clockwise, and in a `Canvas` 0deg points right.

```mosaic
import std.ui.{Base}

component Arrow {
  property open: bool
  Icon(.chevron_right, rotate: if open { 90deg } else { 0deg }, animate: motion.quick)
}
```

## Duration

A length of time: `300ms`, `2s`, `5min`, `1h`. `time / 1min` is a `float`. A moment is an `Instant`, a time of day a `Time`, and a day a `Date`.

```mosaic
func reading_time(words: int) -> Duration = 1min * words / 220
```

## ByteSize

An amount of data: `1b` is a byte, `4kb` are 4,000, `1mb` a million, and `1gb` a thousand of those. `1b * n` makes one of a number.

```mosaic
const most: ByteSize = 10mb
```

## image

A picture: `asset("logo.png")` from the package, `image.url("https://…")`, `image.bytes(data)` for the bytes of a file, or `image.pixels(data, width: 2)`. An `Image` shows it. `await image.decode(data)` gives the size and the pixels of a file, and `await pixels.png()` makes a file again. `asset.text("notes.md")` is the text of a file of the package.

```mosaic
component Portrait {
  property address: string
  Image(image.url(address), label: "Ana at the beach", width: 120px, aspect: 1.0)
}
```

## Words

A text that people read, in every language of the program and with its plural forms. In the program it is a `string`. The other languages are in files such as `languages/de.toml`: `"$count files" = { one = "$count Datei", other = "$count Dateien" }`. `mosaic languages` makes them, and `mosaic docs references/translating.md` tells all about them.

```mosaic
import std.locale.{Words}
import std.ui.{Heading}

component Folder {
  property title: Words
  property count: int
  Column {
    Heading(title)
    Text("$count files")
  }
}
```

## void, never

`void` is the result of a function that gives nothing, and can be left out. `Result<void, E>` has the value `.ok`. A function with the result `never` doesn't come back, such as `panic`.

```mosaic
func check(age: int) -> Result<void, string> {
  if age < 0 { return .error("An age can't be below zero") }
  return .ok
}
```

## optional

`T?` is a value of the type `T`, or `none`. `x ?? y` gives another one instead, `x?.name` goes on only when there is one, `if let v = x { … }` takes it out, and `let v = x else { return }` leaves without one.

```mosaic
func first_word(text: string?) -> string? {
  let text = text else { return none }
  return text.words().first
}
```

## tuple

Several values in one: `(1, "a")` is an `(int, string)`. `let (n, s) = pair` takes it apart, and `pair.0` is the first.

```mosaic
func ends(of: List<int>) -> (int, int) = (of.min(), of.max())
```

## lambda

A function without a name: `x => x + 1`, `(a, b) => a + b`, `() => 0`. Its type is `(int) -> int`. It keeps the values that it uses, so it can't change a `var` around it. One that gives a value has no effects.

```mosaic
func every_other<T>(items: List<T>, change: (T) -> T) -> List<T> =
  items.enumerated().map(pair => if pair.0 % 2 == 0 { pair.1 } else { change(pair.1) })
```

# trait

## Equatable, Hashable

Values that can be compared with `==`, and be a key of a `Map` or in a `Set`. Every type has both when all of its parts do, so nothing has to be written. Functions and views don't.

```mosaic
func same<T: Equatable>(a: List<T>, b: List<T>) -> bool = a.all(x => b.contains(x))
```

## Codable

Values that `json.encode` writes and `json.decode` reads. Every type is one when all of its parts are, so nothing has to be written. Functions and views aren't. The keys of a map have to be strings, integers or enums without payloads. A map with other keys is kept as a list of pairs: `json.encode(map.entries)`, and `Map.from(pairs)` makes a map of it again.

```mosaic
import std.json

struct Note { id: int, text: string, tags: List<string> = [] }

func saved(notes: List<Note>) -> string = json.encode(notes)
func read(text: string) -> List<Note> = json.decode<List<Note>>(text).or([])
```

# member

## .cases, .name

All cases of an enum in which none holds a value, in their order: `Size.cases`. `size.name` is the name of one.

```mosaic
import std.ui.{Segments}

enum Size { case small, case medium, case large }

component Choice {
  state size: Size = .medium
  Segments(label: "Size", options: Size.cases, name: s => s.name.capitalized(), value: bind size)
}
```

## .with

A changed copy of a struct: `track.with(title: "Outro")` has a new title, and all else from `track`.

```mosaic
struct Task { text: string, done: bool = false }

func all_done(tasks: List<Task>) -> List<Task> = tasks.map(t => t.with(done: true))
```

## children

What stands in braces after a view. A component takes it with `property children: View`, and shows it where it says `children`. Other properties of the type `View` are given as arguments, and one such as `row: (T) -> View` gets a value to show.

```mosaic
import std.ui.{Badge, Heading}

component Panel {
  property title: string
  property actions: View
  property children: View
  Column(gap: space.md) {
    Row {
      Heading(title, fill: true)
      actions
    }
    children
  }
}

component Shelf {
  Panel(title: "Books", actions: Badge("New")) { Text("Emma") }
}
```

## self.hovered, self.pressed, self.focused

Whether the pointer, a press or the focus is somewhere in this component, for something inside that changes with it. For the look of one view itself, `when hovered { … }` is enough.

```mosaic
import std.ui.{Base}

component Card {
  property title: string
  Column(pad: space.md, background: color.surface) {
    Text(title, color: if self.hovered { color.accent } else { color.text })
    if self.hovered || self.focused { Text("Open") }
  }
}
```

## self.width, self.height

The size that a component has right now, to show something else where there is less room. It can be read when it doesn't depend on what is inside, so the outermost view fills or has a length. To change only an argument, `when self.width < 480px { … }` is enough.

```mosaic
import std.ui.{Base}

component Halves {
  property children: View
  if self.width >= 640px {
    Row(width: .fill, gap: space.xl, align: .start) { children }
  } else {
    Column(width: .fill, gap: space.lg) { children }
  }
}
```
