# `game`

Games in two dimensions, in Mosaic. A world is one value. It is moved on in steps of the same length, and painted as often as the screen shows pictures. Menus, scores and settings are ordinary views beside it or above it.

This is step 1 of [section 5 of the design](../../docs/design/reach.md#5-games). It was tried in tests and pictures without a screen. Nobody has played these games in a window or a browser yet.

```mosaic
import game.{Game, Input, Playable, mixed, play}

enum Move { case left, case right, case fire }

struct World { ship: Point = Point(160px, 160px), shots: int = 0 }

extend World: Playable<Move> {
  /// Always the same 1/60 s.
  mutating func step(input: Input<Move>) {
    ship.x += 2px * input.way(.left, .right)
    if input.presses(.fire) { shots += 1 }
  }

  /// `part` says how far the picture is on the way from `before` to this step.
  func draw(canvas: Canvas, before: World, part: float) {
    canvas.fill_circle(mixed(before.ship, ship, part), radius: 6px, paint: color.accent)
  }
}

component Match {
  state world = World()

  Box(height: 100%) {
    Game(
      world: bind world,
      area: Size(320px, 180px),
      keys: [.left: [.key(.left)], .right: [.key(.right)], .fire: [.key(.space)]],
    )
    Text("${world.shots}")
  }
}

test "a shot counts" { expect play(World(), [Input(pressed: [Move.fire])]).shots == 1 }
```

In `mosaic.toml` it is a folder for now: `game = { path = "…/packages/game" }`.

## What there is

| Module | |
| --- | --- |
| `game` | `Playable`, `Input`, `Game`, `play`; `script` for the inputs of a test, `mixed` for places between two steps, `TouchButton` |
| `game.keys` | `Trigger`, a key that does something, and `rebound` for a screen on which players choose their keys |
| `game.replay` | `Replay`, the inputs of a session. `json.encode` saves it, and `Game(replay: …)` shows it again |
| `game.shapes` | `touches` for rectangles and circles, and for shapes of your own with the trait `Shape`; `kept_inside`, `around` |
| `game.tiles` | `Tiles`, a map that is written as text. `moved` moves a box until a wall stops it, however fast it is |
| `game.rules` | `breaks` plays by chance until a rule is broken, and shortens the inputs that did it. `shortest` finds the shortest way to an end |

- **Steps.** `Game` makes as many as fit into the time that has passed. After a pause it makes up for five, and the rest of the time is lost.
- **Actions have names**, those of an enum of the game. `held` and `pressed` are kept apart: a key that is let go before the next step still counts once.
- **The same inputs give the same end**, if chance comes from a `Random` in the world and nothing in it asks for the time.
- **`before` can have fewer things or others.** So don't take a thing from it by its position. A thing that goes on evenly was at `at - speed * (1.0 - part)`, and needs no `before`.
- `breaks` doesn't prove anything. `none` means that nothing was found.

## Three games

| | Shows |
| --- | --- |
| [`platformer`](examples/platformer) | Maps, a view that follows, jumps, a replay of what was just played. A test finds a way through each level without losing a life |
| [`shooter`](examples/shooter) | Many things that come and go, chance with a seed, keys that players choose. Tests play by chance: the ship never leaves the picture, health is never below zero, nothing piles up |
| [`puzzle`](examples/puzzle) | A world that only changes with a move, taking moves back, taps. A test finds the fewest moves for each level, and they are what earns a star |

`mosaic test` and `mosaic run` work in each of these folders.

## What is missing

- **Keys that are let go.** Mosaic doesn't tell yet ([additions, 14](../../docs/design/additions.md#14-is-anybody-looking-and-keys-that-are-let-go)). A key counts as held until it hasn't come again for a while: 600 ms after it was pressed, and 150 ms once it repeats. Whoever taps an arrow runs for 600 ms. And only the key that was pressed last repeats, so the others end together with it. With `on key_up`, only the inside of `Game` changes. Fingers on a `TouchButton` don't have this problem.
- Pictures out of a sheet, sound, gamepads, particles and a camera of their own: later steps of the design.
- What touches what is asked one by one. That is enough for some hundred pairs in a step, and not for 5,000 things that all meet each other.

## How long a step takes

In the interpreter, which runs tests and `mosaic run`. A finished program is compiled, and that hasn't been measured. Neither has anything on a real screen.

| | 1,000 things | 5,000 things |
| --- | --: | --: |
| A step in which each moves and turns at the edges | 0.3 ms | 1.8 ms |
| The same, and `touches` for each with a rectangle | 1.1 ms | 5.7 ms |
| A picture: a step as in the first row, the world through `Game` and back, and `draw` with a circle for each, without any pixels | 1.0 ms | 7.8 ms |

[`examples/measure`](examples/measure) has the programs. `mosaic test . "120 pictures of 5,000"` says how long 120 pictures took. The table has the middle one of three runs, without the time for making the world, on a server with two virtual cores and other work, on 28 December 2026.
