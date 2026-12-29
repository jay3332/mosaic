# The package `game`, step 1, and a template for a game

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: packages/game, crates/mosaic_tools/{src/new.rs,templates/game.mos}, docs/work/local/game.md

By the ninth machine, on top of `local/lent`. **Taken from the design:** step 1 of [reach.md 5](../../design/reach.md#5-games), without `canvas.sprites`, which belongs to the compiler. The design names no folder, so this is in `packages/game`.

## Done

- **The package**, with a [README](../../../packages/game/README.md). `Playable`, `Input`, `Game` and `play` have the form of the design, with one difference: `Playable` has the actions of the game as a type of the trait, `type Action = Move`, so a wrong name of an action is an error.
- `Game` makes steps of one length, at most five after a pause, and paints between the last two. It scales the world to its place, and takes keys, buttons for fingers, and taps as positions of the world.
- `Replay` is the inputs of a session as a value for `json.encode`. `Game(replay: …)` plays it.
- Rectangles, circles and maps of tiles. No list of neighbours: the three games don't need one.
- Not in the design: `game.rules`. `breaks` plays by chance until a rule is broken and shortens the inputs. `shortest` finds a way to an end. `mosaic prove` doesn't follow a world through its steps, so this takes its place in tests and calls nothing proved.
- **Three games**: `platformer`, `shooter`, `puzzle` in `packages/game/examples`, each with a menu, results and tests that play it.

Two answers for section 9 and the text of the design, both only for the interpreter:

- **A state as large as a world costs nothing by itself.** 115 steps that leave 20,000 things alone took 0.01 s together with their pictures. What costs is changing the list, because `before` keeps the old one, so there is a copy for each picture.
- **`before` can't be used for things that come and go.** Their positions in the list shift. The shooter goes back along the speed of each thing instead, and only the one ship uses `before`. That is one more reason for numbers that stay with a thing.

- Later on 28 December: up to date with `both-next`. A key counts until `on key_up`, and not for 600 ms. Points 1, 2, 4 and 5 of *For others* are done in the language since then.
- `mosaic new stars --template game`: a small game in one file, without the package, because that can't be added by an address yet. It fits into any window, takes keys, a finger or the mouse, and has tests.
- `packages` is among the programs that *Whole* checks and formats.
- A pattern for an event of a component without events said "it has ; `_` matches the rest".

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

On the ninth machine, with the command of the run for `local/lent` (`19d7ad42a`), at the commit of this report:

| | Tests | |
| --- | --: | --- |
| `packages/game` | 25 | Steps, pauses, keys, fingers, taps, replays; `touches` against another formula for 200 pairs; `Tiles.moved` against moving pixel by pixel, on maps made by chance |
| `platformer` | 11 | A way through each of the three levels without losing a life is found; nobody falls out or gets into a wall in 20 games by chance for each |
| `shooter` | 10 | The ship stays inside, health is from 0 to 3, nothing piles up, each of ten games ends by itself |
| `puzzle` | 7 | The fewest moves of each level; it found that one level couldn't be won |
| `measure` | 10 | Only for measuring |

`mosaic prove` proves the three assertions about views, two in `shooter` and one in `puzzle`. The latter was refuted at first, rightly: "Level 10" was cut. `mosaic check` and `mosaic fmt --check` have nothing to say. Pictures of all three games were looked at. `mosaic build --target web` writes all three, with scripts of 38 to 68 kB.

**Not tried:** the written pages in a browser, compiled programs, a window, a real keyboard that repeats keys, fingers, frames per second. The time of a step is in the README.

- By hand on Linux, with the command of Tool 52386407382: `mosaic new newgame --template game`, then `mosaic check` finds nothing and its 3 tests pass.

## Questions

1. Is `packages/` the right place? I go on with it.
2. The three games are to be played in CI by their inputs. No workflow does that yet, because `.github` isn't in my paths. It would be `mosaic test` in the five folders, for example in the job `examples`.

## For others

What games lack, the most urgent first. Each program was run with the command above.

1. **`on key_up`** ([additions 14](../../design/additions.md#14-is-anybody-looking-and-keys-that-are-let-go), designed). Without it a platformer can't be played well with keys: a tap on an arrow counts for 600 ms, and a held arrow ends together with the key that was pressed after it. `on key_up` is `event.unknown` today. `Hands` in `game.keys` has `let_go` for it already. `view.hold` and `view.release` in tests belong to it.
2. **`canvas.sprites(sheet, list)`.** The games paint shapes, because `canvas.image` paints a whole picture and no part of one. What they would need for each entry: the part of the sheet, the place and size in the world, mirrored or not, a turn, an opacity, and a tint. For the whole call: hard pixels in place of smooth ones when a small picture is enlarged, no line between tiles that lie side by side at a scale such as 2.7, painting in the order of the list, and the canvas's own scale and clip. The list should be made from values of the game without a second list in each picture: 5,000 circles one by one are about half of what a picture costs here.
3. **Tiles that touch.** Without that call, tiles are painted half a pixel larger to hide the line between them, which only works with one color.
4. **A call as an argument doesn't learn its type from the others.** The example of the design, with an enum, needs the name of the type:
   ```mosaic
   struct Input<A: Equatable> { held: List<A> = [] }
   enum Move { case left, case right }
   func count<A: Equatable>(first: A, inputs: List<Input<A>>) -> int = inputs.count
   test "known" { expect count(Move.right, [Input(held: [.left])]) == 1 } // type.unknown for `.left`
   ```
   The same for `one() == Input(held: [.left])` where `one` gives an `Input<Move>`. A call whose type parameters only come from flexible arguments could be flexible too (chapter 4, "Flexible arguments"). It is in nearly every test of a game.
5. **A lambda for a function that gives an optional of an unknown type** isn't taken, though a value is:
   ```mosaic
   func keyed<T, K: Equatable>(x: T, key: (T) -> K?) -> bool = key(x) == none
   test "a lambda" { expect !keyed(3, key: x => x) } // type.mismatch: "this lambda is a `(int) -> int`, which doesn't fit here"
   ```
   `let itself: (int) -> int? = x => x` before it works.
6. **`expect x == none` doesn't say what `x` is.** For `==` with anything else both sides are shown. `func some() -> int? = 3` and `test "t" { expect some() == none }` only say "this isn't true". Tests of rules end like this, and the value is the input that breaks the rule.
7. **A `draw` can't have type parameters** (`syntax.unexpected`), as the design says. `draw Stage(paints: (Canvas) -> void)` does the same and paints again when the world changes, so nothing has to be done.
8. **Speed of the interpreter:** `max(a, b)` and `min` in a loop are slow. The distance of 600,000 circles from a rectangle took 0.73 s with `max` and the edges of `Rect`, and 0.24 s with `if` and without the edges. How much of it is `max` alone wasn't measured. `touches` is written with `if` because of this.

No crate has changed, so none has to be tested. Worth a run on GitHub: `mosaic test` in the five folders with the command of the shared branch, and the three games built for the web and natively, if somebody can start them there.
