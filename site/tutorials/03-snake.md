# The game Snake

A snake runs over a field and eats apples. Each apple makes it longer and faster, and one wrong turn ends the game. At the end you have this game with arrow keys and swipes, a pause, a best score that is kept, and tests that play it: about 300 lines in two files. Plan an hour or two. It helps to have read the first part of the guide, above all [State](../../docs/guide/03-state.md), [Values and functions](../../docs/guide/04-values.md) and [Components](../../docs/guide/05-components.md).

## Say what a game is

Make a package:

```sh
mosaic new snake
cd snake
```

There is a `mosaic.toml` with the name, and a small program in `src/main.mos`. We add a second file, `src/game.mos`, for the rules. It knows where the snake lies and when a game is over. It never learns what a snake looks like, which key was pressed or what time it is. All of that belongs in `src/main.mos`.

Why so strict? Rules that know nothing about a screen are short, and they can be tested without one. This is what a game is:

```toml mosaic.toml
name = "snake"
version = "0.1.0"
edition = "2027"
```

```mosaic src/game.mos
//! The rules of Snake. Nothing in here knows about a screen, a key or a clock.

/// How many cells the field has in each direction.
export const cells = 16

/// A place on the field, counted from the upper left corner.
export struct Cell {
  x: int
  y: int
}

export struct Game {
  /// Where the snake lies, its head first.
  snake: List<Cell> = [Cell(4, 12), Cell(3, 12), Cell(2, 12)]
  /// There is none when the snake fills the field.
  apple: Cell? = Cell(10, 12)

  computed head: Cell = snake[0]
}
```

- A `Cell` is a place. `x` counts from the left, `y` from the top, and both begin with 0.
- The snake is a list of cells. We don't store its length, because the list knows it.
- `Cell?` is a cell or nothing. One day the snake may fill the whole field, and then there is no room for an apple.
- Every part has a value to begin with, so `Game()` is a new game.
- `export` lets the other file use it ([Files and packages](../../docs/guide/17-packages.md)).

## Draw the field

Now somebody should see it. Replace what is in `src/main.mos` with this:

```mosaic src/main.mos
//! What one sees of Snake, and how it is steered.

import game.{Cell, Game, cells}
import std.drawing.{Canvas, Point, Rect, Size, Stroke}
import std.ui.{Base}

export component App {
  state game = Game()

  Box(width: .fill, height: .fill, pad: space.lg, align: .top) {
    let side = min(self.width, self.height) - 32px
    Field(game: game, size: side, radius: radius.md, clip: true, role: .image, label: describe(game))
  }
}

/// The field as a square, with a pattern that shows who is in line with whom.
draw Field(game: Game) {
  func paint(canvas: Canvas, size: Size) {
    let unit = size.shortest / cells
    for i in 0..<cells * cells {
      let (x, y) = (i % cells, i / cells)
      let ground = if (x + y) % 2 == 0 { color.surface_sunken } else { color.surface_raised }
      canvas.fill_rect(Rect(unit * x, unit * y, unit, unit), ground)
    }
    if let apple = game.apple {
      canvas.fill_circle(middle(apple, unit), unit * 0.4, color.danger)
    }
    for (a, b) in game.snake.zip(game.snake.drop(1)) {
      canvas.line(middle(a, unit), middle(b, unit), Stroke(unit * 0.8, color.accent, cap: .round))
    }
    canvas.fill_circle(middle(game.head, unit), unit * 0.15, color.surface)
  }
}

/// Where the middle of a cell is. `unit` is the side of a cell.
func middle(cell: Cell, unit: px) -> Point = Point(unit * (float(cell.x) + 0.5), unit * (float(cell.y) + 0.5))

/// The field in words, for people who can't see it.
func describe(game: Game) -> string {
  let apple = game.apple else { return "The snake fills the field" }
  let (x, y) = (apple.x - game.head.x, apple.y - game.head.y)
  let across = if x < 0 { "${-x} to the left" } else { "$x to the right" }
  let along = if y < 0 { "${-y} up" } else { "$y down" }
  return "The apple is $across and $along"
}
```

Start it with `mosaic run`, and leave the window open while you go on. You see a field with a pale pattern of squares, and in its lower part a short snake that looks at a red apple.

- `self.width` and `self.height` say how much room `App` has ([Layout](../../docs/guide/07-layout.md#another-screen-another-layout)). The field is a square, so the smaller of the two counts, without the 16 pixels of `pad` at each edge.
- A `draw` paints itself ([Drawing](../../docs/guide/16-drawing.md)). `unit` is the side of one cell, so the cells grow with the field.
- The cells are numbered line by line. For the number `i`, `i % cells` is the column and `i / cells` the row.
- The snake is a thick line with round ends from each cell to the next. `zip` makes the pairs: the list, side by side with the same list without its first cell. The small spot shows which end is the head.
- All colors come from the theme, so in the dark the field is dark too.
- Nobody can hear a drawing. So it has the role of a picture, and `describe` says in words what matters in it.

## Take a step

Back to the rules, in `src/game.mos`. A step needs to know which cell is beside another one, and whether it is still on the field. Put this into `Cell`:

```mos
  computed is_inside: bool = x >= 0 && x < cells && y >= 0 && y < cells

  /// The cell beside this one.
  func next(way: Direction) -> Cell = match way {
    case left => Cell(x - 1, y)
    case right => Cell(x + 1, y)
    case up => Cell(x, y - 1)
    case down => Cell(x, y + 1)
  }
```

`Direction` is an enum of the library with these four cases. The editor or `mosaic fix` writes the `import` for it at the top, as for every new name of the library in the next steps. How far a game is gets an enum of our own, above `Game`:

```mos
/// How far a game is.
export enum Stage { case new, case going, case lost, case won }
```

With a few `bool`s instead, a game could be lost and won at the same time. With an enum it can't.

`Game` gets two more values, and its first function that does something:

```mos
  way: Direction = .right
  stage: Stage = .new

  computed is_over: bool = stage is .lost | .won

  /// Moves the snake by one cell.
  mutating func step() {
    if is_over { return }
    stage = .going
    let next = head.next(way)
    // The end of the snake moves on too.
    let rest = snake.slice(0, snake.count - 1)
    if !next.is_inside || rest.contains(next) {
      stage = .lost
      return
    }
    snake = [next].concat(rest)
  }
```

- No cell has to move. A snake that crawls gets a new head in front and loses its last cell.
- `is` asks for a case of an enum, and `|` means "or".
- `mutating` stands before a function that changes its own struct. All others only read it.
- We look for the snake in `rest`, without its last cell. That one is free at the end of the step, so the head may follow its own tail.

Nothing on the screen has changed yet, because nobody takes a step.

## Steer with the keys

A snake that goes to the right can't go to the left: its neck is there. So we teach `Direction` what its opposite is. `extend` adds something to a type that somebody else has written. This goes above `Stage`:

```mos
extend Direction {
  computed opposite: Direction = match self {
    case left => .right
    case right => .left
    case up => .down
    case down => .up
  }
}
```

Somebody who wants to turn around presses Up and Left quickly, both before the next step. If the game only knew the last key, Up would be lost, and the snake would bite its neck. So `Game` keeps the turns in a list and takes one with each step:

```mos
  /// Turns that the player has asked for, and that are still to come.
  turns: List<Direction> = []

  /// Asks for a turn. The snake can't turn back into itself, and remembers two turns at most.
  mutating func turn(to: Direction) {
    let last = turns.last ?? way
    if to != last && to != last.opposite && turns.count < 2 { turns.push(to) }
  }
```

In `step`, below `stage = .going`, the first of them becomes the way:

```mos
    if !turns.is_empty { way = turns.remove(at: 0) }
```

Now the keys, in `src/main.mos`. This function goes below `App`. It says which way a key means, or `none` if it means something else:

```mos
/// The way that an arrow key points.
func way(key: Key) -> Direction? {
  if key.is(.left) { return .left }
  if key.is(.right) { return .right }
  if key.is(.up) { return .up }
  if key.is(.down) { return .down }
  return none
}
```

The `Box` around the field gets these arguments, in addition to those that it has:

```mos
    label: "Field",
    focusable: true,
    autofocus: true,
    on key(k) {
      let to = way(k) else { return false }
      if game.is_over { game = Game() }
      game.turn(to)
      game.step()
      return true
    },
```

`focusable: true` lets the box have the keyboard, and `autofocus: true` gives it the keyboard at the start. The handler says `true` if the key was for us, and `false` if others may have it ([Input](../../docs/guide/09-input.md#keyboard)).

There is no clock yet: each key moves the snake by one cell. Press Left first. The snake goes on to the right, because it can't turn back. Then walk into a wall. The snake stops, and the next key begins a new game.

## Grow with some luck

When the head comes to the apple, two things happen: the snake keeps its last cell, and a new apple lies somewhere else. The whole `step` is now:

```mos
  /// Moves the snake by one cell. `luck`, from 0 up to 1, decides where the next apple lies.
  mutating func step(luck: float) {
    if is_over { return }
    stage = .going
    if !turns.is_empty { way = turns.remove(at: 0) }
    let next = head.next(way)
    let eats = next == apple
    // The end of the snake moves on too, unless it grows.
    let rest = if eats { snake } else { snake.slice(0, snake.count - 1) }
    if !next.is_inside || rest.contains(next) {
      stage = .lost
      return
    }
    snake = [next].concat(rest)
    if eats { apple = free_cell(snake, luck) }
    if apple == none { stage = .won }
  }
```

And this stands below `Game`:

```mos
/// One of the cells that the snake leaves free: the first for a `luck` of 0, the last for almost 1.
func free_cell(snake: List<Cell>, luck: float) -> Cell? {
  let all = (0..<cells * cells).map(i => Cell(i % cells, i / cells))
  let free = all.filter(cell => !snake.contains(cell))
  return free.get((float(free.count) * luck).floor())
}
```

We could throw the apple anywhere, and again if it hits the snake. With a long snake, that takes long. So we list the free cells and take one of them. If there is none, `get` gives `none`, and the game is won.

The rules don't roll the dice. They are told what was rolled. Chance is a [service](../../docs/guide/10-shared-state.md) in Mosaic, like everything that is different each time, and a `mutating` function can't use one: it may only change its own value. So `App` asks. Write `consume random` as its first line, and in the handler:

```mos
      game.step(luck: random.float())
```

`random.float()` is a number from 0 up to 1, but never 1 itself. Push the snake to the apple, and it grows.

While you are there, let the snake turn gray when it has lost. This takes the place of the `for` with the lines in `paint`:

```mos
    let skin = if game.stage is .lost { color.text_muted } else { color.accent }
    for (a, b) in game.snake.zip(game.snake.drop(1)) {
      canvas.line(middle(a, unit), middle(b, unit), Stroke(unit * 0.8, skin, cap: .round))
    }
```

## Test the rules

The rules lack only two numbers, which we need soon: the points and the pace. At the end of `src/game.mos` come the first tests. They need no screen: they make a game, take steps and look at it. Here is the whole program so far:

```toml mosaic.toml
name = "snake"
version = "0.1.0"
edition = "2027"
```

```mosaic src/game.mos
//! The rules of Snake. Nothing in here knows about a screen, a key or a clock.

import std.input.{Direction}
import std.test.{TestRandom}

/// How many cells the field has in each direction.
export const cells = 16

/// A place on the field, counted from the upper left corner.
export struct Cell {
  x: int
  y: int

  computed is_inside: bool = x >= 0 && x < cells && y >= 0 && y < cells

  /// The cell beside this one.
  func next(way: Direction) -> Cell = match way {
    case left => Cell(x - 1, y)
    case right => Cell(x + 1, y)
    case up => Cell(x, y - 1)
    case down => Cell(x, y + 1)
  }
}

extend Direction {
  computed opposite: Direction = match self {
    case left => .right
    case right => .left
    case up => .down
    case down => .up
  }
}

/// How far a game is.
export enum Stage { case new, case going, case lost, case won }

export struct Game {
  /// Where the snake lies, its head first.
  snake: List<Cell> = [Cell(4, 12), Cell(3, 12), Cell(2, 12)]
  way: Direction = .right
  /// Turns that the player has asked for, and that are still to come.
  turns: List<Direction> = []
  /// There is none when the snake fills the field.
  apple: Cell? = Cell(10, 12)
  stage: Stage = .new

  computed head: Cell = snake[0]
  /// One for each apple. A new snake has three cells.
  computed points: int = snake.count - 3
  computed is_over: bool = stage is .lost | .won
  /// The time between two steps.
  computed pace: Duration = max(200ms - 5ms * points, 80ms)

  /// Asks for a turn. The snake can't turn back into itself, and remembers two turns at most.
  mutating func turn(to: Direction) {
    let last = turns.last ?? way
    if to != last && to != last.opposite && turns.count < 2 { turns.push(to) }
  }

  /// Moves the snake by one cell. `luck`, from 0 up to 1, decides where the next apple lies.
  mutating func step(luck: float) {
    if is_over { return }
    stage = .going
    if !turns.is_empty { way = turns.remove(at: 0) }
    let next = head.next(way)
    let eats = next == apple
    // The end of the snake moves on too, unless it grows.
    let rest = if eats { snake } else { snake.slice(0, snake.count - 1) }
    if !next.is_inside || rest.contains(next) {
      stage = .lost
      return
    }
    snake = [next].concat(rest)
    if eats { apple = free_cell(snake, luck) }
    if apple == none { stage = .won }
  }
}

/// One of the cells that the snake leaves free: the first for a `luck` of 0, the last for almost 1.
func free_cell(snake: List<Cell>, luck: float) -> Cell? {
  let all = (0..<cells * cells).map(i => Cell(i % cells, i / cells))
  let free = all.filter(cell => !snake.contains(cell))
  return free.get((float(free.count) * luck).floor())
}

test "two quick turns both count, and none leads back" {
  var game = Game()
  game.turn(.left)
  game.turn(.up)
  game.turn(.left)
  for _ in 1..2 { game.step(luck: 0.0) }
  expect game.head == Cell(3, 11)
}

test "an apple makes the snake longer, and the next one lies on a free cell" {
  var game = Game()
  for _ in 1..6 { game.step(luck: 0.0) }
  expect game.points == 1
  expect game.apple == Cell(0, 0)
}

/// A tour through all cells that ends where it begins. Whoever stays on it can't lose.
func tour(cell: Cell) -> Direction {
  if cell.x == 0 && cell.y > 0 { return .up }
  if cell.y % 2 == 0 {
    return if cell.x < cells - 1 { .right } else { .down }
  }
  return if cell.x > 1 || cell.y == cells - 1 { .left } else { .down }
}

test "a patient player fills the field" {
  let random = TestRandom(seed: 7)
  var game = Game()
  while !game.is_over {
    game.turn(tour(game.head))
    game.step(luck: random.float())
  }
  expect game.stage is .won
  expect game.points == cells * cells - 3
}
```

```mosaic src/main.mos
//! What one sees of Snake, and how it is steered.

import game.{Cell, Game, cells}
import std.drawing.{Canvas, Point, Rect, Size, Stroke}
import std.input.{Direction, Key}
import std.ui.{Base}

export component App {
  consume random
  state game = Game()

  Box(
    label: "Field",
    width: .fill,
    height: .fill,
    pad: space.lg,
    align: .top,
    focusable: true,
    autofocus: true,
    on key(k) {
      let to = way(k) else { return false }
      if game.is_over { game = Game() }
      game.turn(to)
      game.step(luck: random.float())
      return true
    },
  ) {
    let side = min(self.width, self.height) - 32px
    Field(game: game, size: side, radius: radius.md, clip: true, role: .image, label: describe(game))
  }
}

/// The way that an arrow key points.
func way(key: Key) -> Direction? {
  if key.is(.left) { return .left }
  if key.is(.right) { return .right }
  if key.is(.up) { return .up }
  if key.is(.down) { return .down }
  return none
}

/// The field as a square, with a pattern that shows who is in line with whom.
draw Field(game: Game) {
  func paint(canvas: Canvas, size: Size) {
    let unit = size.shortest / cells
    for i in 0..<cells * cells {
      let (x, y) = (i % cells, i / cells)
      let ground = if (x + y) % 2 == 0 { color.surface_sunken } else { color.surface_raised }
      canvas.fill_rect(Rect(unit * x, unit * y, unit, unit), ground)
    }
    if let apple = game.apple {
      canvas.fill_circle(middle(apple, unit), unit * 0.4, color.danger)
    }
    let skin = if game.stage is .lost { color.text_muted } else { color.accent }
    for (a, b) in game.snake.zip(game.snake.drop(1)) {
      canvas.line(middle(a, unit), middle(b, unit), Stroke(unit * 0.8, skin, cap: .round))
    }
    canvas.fill_circle(middle(game.head, unit), unit * 0.15, color.surface)
  }
}

/// Where the middle of a cell is. `unit` is the side of a cell.
func middle(cell: Cell, unit: px) -> Point = Point(unit * (float(cell.x) + 0.5), unit * (float(cell.y) + 0.5))

/// The field in words, for people who can't see it.
func describe(game: Game) -> string {
  let apple = game.apple else { return "The snake fills the field" }
  let (x, y) = (apple.x - game.head.x, apple.y - game.head.y)
  let across = if x < 0 { "${-x} to the left" } else { "$x to the right" }
  let along = if y < 0 { "${-y} up" } else { "$y down" }
  return "The apple is $across and $along"
}
```

Run the tests with `mosaic test`.

- The first one is about the two quick keys. The first `.left` is ignored, because the snake goes to the right. `.up` and the second `.left` both count.
- In the second one, `luck` is 0, so we know where the next apple lies: on the first free cell.
- The third one plays to the end. `tour` goes to the right in one row and to the left in the next, and keeps the first column free for the way back up. It comes through each cell once, so a snake that stays on it never bites itself, and fills the field in the end.

`TestRandom` gives numbers that look like chance and are the same every time. So if this test fails one day, it goes on failing until you have found the reason. With another seed, the apples lie elsewhere, and the player still wins.

## Let time pass

Now the snake runs by itself. How fast it is, the rules say already: `pace` is the time between two steps, 200 milliseconds at first, 5 less for each apple, and never below 80. Replace `App` in `src/main.mos`:

```mos
export component App {
  consume clock, focus, random
  state game = Game()
  state is_running = false

  func play() {
    if game.is_over { game = Game() }
    is_running = true
    focus.to("field")
  }

  func tick() {
    game.step(luck: random.float())
    if game.is_over { is_running = false }
  }

  watch is_running {
    while is_running {
      await clock.sleep(game.pace)
      tick()
    }
  }

  Box(width: .fill, height: .fill, pad: space.lg, align: .top) {
    let side = min(self.width, self.height) - 32px

    Box(
      id: "field",
      label: "Field",
      width: side,
      height: .fill,
      align: .top,
      focusable: true,
      on key(k) {
        let to = way(k) else { return false }
        game.turn(to)
        return true
      },
    ) {
      Field(game: game, size: side, radius: radius.md, clip: true, role: .image, label: describe(game))
    }
    if !is_running {
      Box(size: side, align: .center) { Notice(stage: game.stage, on play => play()) }
    }
  }
}
```

- **`watch is_running`** begins when `is_running` changes, and stops its last run when it changes again. So there are never two clocks at the same time ([Time and network](../../docs/guide/11-async.md)).
- The loop asks for `game.pace` anew each time. So when the snake has eaten, the next pause is shorter.
- A key now only asks for a turn, and `tick` takes the step.
- `focus.to("field")` gives the keyboard to the view with this `id`. The button that had it is gone by then, and without this line nobody would hear the keys.

In front of the field stands a `Notice` as long as the snake rests. Put it below `way`, and add `Stage` to the names in the `import`:

```mos
/// What stands in front of the field while the snake rests.
component Notice {
  property stage: Stage
  event play()

  Card(width: 260px, text_align: .center, shadow: shadow.lg, live: .polite) {
    Heading(
      match stage {
        case new => "Snake"
        case going => "Paused"
        case lost => "Game over"
        case won => "You have won"
      },
      level: 1,
    )
    if stage is .new {
      Text("Steer with the arrow keys or with swipes.", color: color.text_muted)
    }
    Button(use Primary, use Large, autofocus: true, on click => play()) {
      match stage {
        case new => "Play"
        case going => "Go on"
        case lost | won => "Play again"
      }
    }
  }
}
```

`match` wants an answer for each stage. If you add a fifth one, `mosaic check` shows you where it is missing. The button gets the keyboard as soon as it appears, so Enter starts the game, and the arrow keys steer it. `live: .polite` has the note read aloud to people who can't see it. The swipes that it speaks of come later.

You have a game now. Play it for a while, and notice what is missing.

## Count, and keep the best

What is missing is a number to beat. The points are in the rules, the best score isn't: it lives longer than a game, and even longer than the program. In `App`, use one more service and remember one more value:

```mos
  consume clock, focus, random, storage
  state best = int.parse(storage.get("best") ?? "") ?? 0

  func tick() {
    game.step(luck: random.float())
    best = max(best, game.points)
    if game.is_over { is_running = false }
  }

  watch best { storage.set("best", "$best") }
```

`storage` keeps texts, and gives `none` if there is nothing with this name. That is so at the first start, and the two `??` take care of it: no text, or no number in it, is 0.

Both numbers stand above the field, so the outer `Box` becomes a `Column`. Its second child holds what you had before, the field and the note:

```mos
  Column(width: .fill, height: .fill, pad_bottom: space.lg, align: .center) {
    let side = min(self.width - 32px, self.height - 72px)

    Row(width: side, height: 56px, gap: space.lg) {
      figure("Points", game.points)
      figure("Best", best)
    }
    Box(fill: true, align: .top) {
      // The field and the note
    }
  }
```

`fill: true` takes the height that the row leaves ([Layout](../../docs/guide/07-layout.md#sizes)). The 72 pixels are the 56 of the row and 16 below the field. Both numbers look the same, so they get a function below `App`:

```mos
func figure(name: string, value: int) -> View = Row(gap: space.xs, align: .baseline, live: .polite) {
  Text(name, font: font.small, color: color.text_muted)
  Text("$value", font: font.heading.numeric)
}
```

Eat an apple, close the window and start again: the best score is still there.

## Follow a finger, and wait for the player

A phone has no arrow keys, and players don't always stay. For each, the box with the `id` gets a handler:

```mos
        on blur => is_running = false,
        on drag(d) {
          if d.start.distance(d.position) > 24px { game.turn(Direction.between(d.start, d.position)) }
        },
```

`drag` comes again and again while a finger moves. After 24 pixels we know what it means, and `Direction.between` says which of the four ways is nearest. The rules ignore a turn that they have already, so one swipe is one turn. On a phone, the box goes on below the field, where a thumb hides nothing.

`blur` happens when the keyboard goes elsewhere, with Tab or a click. Then nobody steers, so the snake waits.

People leave in other ways too: the phone rings, they go to another tab, or they close their laptop. Then no `blur` comes: the box keeps the keyboard until they are back. But a browser lets a hidden page wake up only about once a second, and a sleeping computer doesn't wake it at all. So the pause between two steps gets much too long, and the clock knows it. Change the `watch`:

```mos
  watch is_running {
    while is_running {
      let asked = clock.now()
      await clock.sleep(game.pace)
      // Much too late: the program was asleep, and nobody has seen the snake.
      if clock.now() - asked > game.pace + 500ms { is_running = false }
      if is_running { tick() }
    }
  }
```

The last thing is a button for a pause, at the end of the row with the numbers:

```mos
      Spacer()
      IconButton(.pause, label: "Pause", size: 44px, disabled: !is_running, on click => is_running = false)
```

44 pixels are enough for a finger. "Paused" and "Go on" are in `Notice` already, for a game that is `going` while nothing runs.

## Dress it, and play it in a test

A theme gives the game a look of its own, and `app` its name and its window ([Look](../../docs/guide/08-look.md)). A green hue, round corners and round letters are enough. The dark form is made from the same five lines. `min_width` and `min_height` keep enough room for the note.

At the end come two tests that use the program like a person does. Here is all of it. `src/game.mos` hasn't changed since the sixth step:

```toml mosaic.toml
name = "snake"
version = "0.1.0"
edition = "2027"
```

```mosaic src/game.mos
//! The rules of Snake. Nothing in here knows about a screen, a key or a clock.

import std.input.{Direction}
import std.test.{TestRandom}

/// How many cells the field has in each direction.
export const cells = 16

/// A place on the field, counted from the upper left corner.
export struct Cell {
  x: int
  y: int

  computed is_inside: bool = x >= 0 && x < cells && y >= 0 && y < cells

  /// The cell beside this one.
  func next(way: Direction) -> Cell = match way {
    case left => Cell(x - 1, y)
    case right => Cell(x + 1, y)
    case up => Cell(x, y - 1)
    case down => Cell(x, y + 1)
  }
}

extend Direction {
  computed opposite: Direction = match self {
    case left => .right
    case right => .left
    case up => .down
    case down => .up
  }
}

/// How far a game is.
export enum Stage { case new, case going, case lost, case won }

export struct Game {
  /// Where the snake lies, its head first.
  snake: List<Cell> = [Cell(4, 12), Cell(3, 12), Cell(2, 12)]
  way: Direction = .right
  /// Turns that the player has asked for, and that are still to come.
  turns: List<Direction> = []
  /// There is none when the snake fills the field.
  apple: Cell? = Cell(10, 12)
  stage: Stage = .new

  computed head: Cell = snake[0]
  /// One for each apple. A new snake has three cells.
  computed points: int = snake.count - 3
  computed is_over: bool = stage is .lost | .won
  /// The time between two steps.
  computed pace: Duration = max(200ms - 5ms * points, 80ms)

  /// Asks for a turn. The snake can't turn back into itself, and remembers two turns at most.
  mutating func turn(to: Direction) {
    let last = turns.last ?? way
    if to != last && to != last.opposite && turns.count < 2 { turns.push(to) }
  }

  /// Moves the snake by one cell. `luck`, from 0 up to 1, decides where the next apple lies.
  mutating func step(luck: float) {
    if is_over { return }
    stage = .going
    if !turns.is_empty { way = turns.remove(at: 0) }
    let next = head.next(way)
    let eats = next == apple
    // The end of the snake moves on too, unless it grows.
    let rest = if eats { snake } else { snake.slice(0, snake.count - 1) }
    if !next.is_inside || rest.contains(next) {
      stage = .lost
      return
    }
    snake = [next].concat(rest)
    if eats { apple = free_cell(snake, luck) }
    if apple == none { stage = .won }
  }
}

/// One of the cells that the snake leaves free: the first for a `luck` of 0, the last for almost 1.
func free_cell(snake: List<Cell>, luck: float) -> Cell? {
  let all = (0..<cells * cells).map(i => Cell(i % cells, i / cells))
  let free = all.filter(cell => !snake.contains(cell))
  return free.get((float(free.count) * luck).floor())
}

test "two quick turns both count, and none leads back" {
  var game = Game()
  game.turn(.left)
  game.turn(.up)
  game.turn(.left)
  for _ in 1..2 { game.step(luck: 0.0) }
  expect game.head == Cell(3, 11)
}

test "an apple makes the snake longer, and the next one lies on a free cell" {
  var game = Game()
  for _ in 1..6 { game.step(luck: 0.0) }
  expect game.points == 1
  expect game.apple == Cell(0, 0)
}

/// A tour through all cells that ends where it begins. Whoever stays on it can't lose.
func tour(cell: Cell) -> Direction {
  if cell.x == 0 && cell.y > 0 { return .up }
  if cell.y % 2 == 0 {
    return if cell.x < cells - 1 { .right } else { .down }
  }
  return if cell.x > 1 || cell.y == cells - 1 { .left } else { .down }
}

test "a patient player fills the field" {
  let random = TestRandom(seed: 7)
  var game = Game()
  while !game.is_over {
    game.turn(tour(game.head))
    game.step(luck: random.float())
  }
  expect game.stage is .won
  expect game.points == cells * cells - 3
}
```

```mosaic src/main.mos
//! What one sees of Snake, and how it is steered.

import game.{Cell, Game, Stage, cells}
import std.drawing.{Canvas, Point, Rect, Size, Stroke}
import std.input.{Direction, Key}
import std.test.{TestClock, TestRandom}
import std.ui.{Base, Button, Card, Heading, IconButton}

theme Meadow: Base {
  look {
    hue = 125.0
    accent_hue = 145.0
    tint = 1.8
    roundness = 1.4
    title_font = "system_rounded"
  }
}

app Snake {
  title = "Snake"
  theme = Meadow
  window Main(title: "Snake", width: 480px, height: 540px, min_width: 320px, min_height: 400px) { App() }
}

export component App {
  consume clock, focus, random, storage
  state game = Game()
  state is_running = false
  state best = int.parse(storage.get("best") ?? "") ?? 0

  func play() {
    if game.is_over { game = Game() }
    is_running = true
    focus.to("field")
  }

  func tick() {
    game.step(luck: random.float())
    best = max(best, game.points)
    if game.is_over { is_running = false }
  }

  watch best { storage.set("best", "$best") }

  watch is_running {
    while is_running {
      let asked = clock.now()
      await clock.sleep(game.pace)
      // Much too late: the program was asleep, and nobody has seen the snake.
      if clock.now() - asked > game.pace + 500ms { is_running = false }
      if is_running { tick() }
    }
  }

  Column(width: .fill, height: .fill, pad_bottom: space.lg, align: .center) {
    let side = min(self.width - 32px, self.height - 72px)

    Row(width: side, height: 56px, gap: space.lg) {
      figure("Points", game.points)
      figure("Best", best)
      Spacer()
      IconButton(.pause, label: "Pause", size: 44px, disabled: !is_running, on click => is_running = false)
    }
    Box(fill: true, align: .top) {
      Box(
        id: "field",
        label: "Field",
        width: side,
        height: .fill,
        align: .top,
        focusable: true,
        on blur => is_running = false,
        on key(k) {
          let to = way(k) else { return false }
          game.turn(to)
          return true
        },
        on drag(d) {
          if d.start.distance(d.position) > 24px { game.turn(Direction.between(d.start, d.position)) }
        },
      ) {
        Field(game: game, size: side, radius: radius.md, clip: true, role: .image, label: describe(game))
      }
      if !is_running {
        Box(size: side, align: .center) { Notice(stage: game.stage, on play => play()) }
      }
    }
  }
}

/// The way that an arrow key points.
func way(key: Key) -> Direction? {
  if key.is(.left) { return .left }
  if key.is(.right) { return .right }
  if key.is(.up) { return .up }
  if key.is(.down) { return .down }
  return none
}

func figure(name: string, value: int) -> View = Row(gap: space.xs, align: .baseline, live: .polite) {
  Text(name, font: font.small, color: color.text_muted)
  Text("$value", font: font.heading.numeric)
}

/// What stands in front of the field while the snake rests.
component Notice {
  property stage: Stage
  event play()

  Card(width: 260px, text_align: .center, shadow: shadow.lg, live: .polite) {
    Heading(
      match stage {
        case new => "Snake"
        case going => "Paused"
        case lost => "Game over"
        case won => "You have won"
      },
      level: 1,
    )
    if stage is .new {
      Text("Steer with the arrow keys or with swipes.", color: color.text_muted)
    }
    Button(use Primary, use Large, autofocus: true, on click => play()) {
      match stage {
        case new => "Play"
        case going => "Go on"
        case lost | won => "Play again"
      }
    }
  }
}

/// The field as a square, with a pattern that shows who is in line with whom.
draw Field(game: Game) {
  func paint(canvas: Canvas, size: Size) {
    let unit = size.shortest / cells
    for i in 0..<cells * cells {
      let (x, y) = (i % cells, i / cells)
      let ground = if (x + y) % 2 == 0 { color.surface_sunken } else { color.surface_raised }
      canvas.fill_rect(Rect(unit * x, unit * y, unit, unit), ground)
    }
    if let apple = game.apple {
      canvas.fill_circle(middle(apple, unit), unit * 0.4, color.danger)
    }
    let skin = if game.stage is .lost { color.text_muted } else { color.accent }
    for (a, b) in game.snake.zip(game.snake.drop(1)) {
      canvas.line(middle(a, unit), middle(b, unit), Stroke(unit * 0.8, skin, cap: .round))
    }
    canvas.fill_circle(middle(game.head, unit), unit * 0.15, color.surface)
  }
}

/// Where the middle of a cell is. `unit` is the side of a cell.
func middle(cell: Cell, unit: px) -> Point = Point(unit * (float(cell.x) + 0.5), unit * (float(cell.y) + 0.5))

/// The field in words, for people who can't see it.
func describe(game: Game) -> string {
  let apple = game.apple else { return "The snake fills the field" }
  let (x, y) = (apple.x - game.head.x, apple.y - game.head.y)
  let across = if x < 0 { "${-x} to the left" } else { "$x to the right" }
  let along = if y < 0 { "${-y} up" } else { "$y down" }
  return "The apple is $across and $along"
}

test "eats an apple, runs into the wall, and keeps the best" {
  let clock = TestClock()
  let view = render App() with { clock, random: TestRandom(seed: 3) }
  view.find(.button, "Play").click()
  clock.advance(1200ms)
  expect view.text.contains("Points 1")
  clock.advance(5s)
  expect view.has(.heading, "Game over")
  view.press(.enter)
  expect view.text.contains("Points 0 Best 1")
}

test "follows a swipe, and waits while the keyboard is elsewhere" {
  let clock = TestClock()
  let view = render App() with { clock } at (390px, 844px)
  view.press(.enter)
  view.by_id("field").drag(by: Point(0px, -60px))
  clock.advance(400ms)
  view.find(.button, "Pause").focus()
  clock.advance(1min)
  expect view.has(.heading, "Paused")
  expect view.find(.image).label == "The apple is 6 to the right and 2 down"
}
```

In these tests, time passes only when they say so ([Tests](../../docs/guide/14-tests.md#time-stands-still)).

- The first apple is always six cells away. Six steps of 200 milliseconds are 1,200, and there is the first point. In the next five seconds nobody steers, so the snake meets the wall. With the seed 3, no other apple lies on its way. Enter begins a new game, and the best score is still there.
- The second test swipes on a screen of the size of a phone. Two steps later it gives the keyboard to another button and waits a whole minute. The snake must not have moved. It asks `describe` for that: what helps people who can't see the field also helps a test.

## Go on

1. **A field without walls.** Who leaves on the right comes in on the left. You only need to change `Cell.next`, with `%` from [Values and functions](../../docs/guide/04-values.md#kinds-of-values). Take care on the left: `-1 % 16` is -1, so add `cells` first. A test fails afterwards, and rightly. What should it say now?
2. **A golden apple** that counts three points and rots after thirty steps. It is a rule, so it belongs in `Game`, and counts steps, not seconds. The length no longer says how many points there are, so `points` becomes a value of its own. In `Field` it needs a color and a form of its own, as in [Drawing](../../docs/guide/16-drawing.md).
3. **The ten best games**, each with its date. Make a `struct` for one, keep a list of them in `storage` with `json.encode`, as in [Shared state](../../docs/guide/10-shared-state.md#keep-it-for-the-next-time), and show it in `Notice`.
