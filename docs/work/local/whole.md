# All of Mosaic, tested again and again
Status: ready
Updated: 2026-12-25 18:45 UTC
Paths: as on the board: this report, `ci/whole.py`, small corrections everywhere, and the branch `local/join`

`ready` means what is in the join. The task itself goes on.

## Now

- **`local/join` is the shared branch `88340004` of 18:20 with what is [below](#localjoin).**
- **Who corrects what:** what `Whole` finds on the shared branch is the cloud's. I do what it can't see: a real browser, windows, terminals, and what lies between two joined parts.
- **In work here at this moment:** the corrections of the eighth machine for chapters 18 to 20 (joined, being tested), then those for chapters 14 and 15.

## What fails

On `60309659`, from `Whole` 51823602025, and here with all parts that need a browser, a window or a terminal.

| Where | What it says | Since | Whose part | State |
| --- | --- | --- | --- | --- |
| **Checker** `golden` | **a real mistake**: nobody said any more that an implementation of a service changes a state in a function that promises to have no effects, if another function of the same service was replaced | `c5d34535` | `mosaic_check/src/comps/rules/purity.rs` | **corrected in the join** |
| | The other new texts are better answers, but one: `opacity: "50%"` had a certain fix, and got a likely one | `604de1c9` | `mosaic_check/src/body/css.rs` | **corrected in the join** |
| **Site** | `mosaic_play` doesn't compile: `on_stop` is missing | `60309659` | the cloud | corrected by the cloud, and `CI` checks it from now on |
| **Native**, **Previews** | only their last step: a test left something out that wasn't in the list yet | `60309659` | mine | **corrected in the join** |
| **Command** `gallery::marked_things` | no thumb on the slider | `c5d34535`, unfinished work | cloud | cloud |
| **Web** `rules_between_the_parts` | `Icon(stroke_width: …)` with a `float?` | `c5d34535`, unfinished work | cloud | corrected there |
| **Terminal** `pictures_in_few_colors`, `squares_in_a_marked_row` | `Number(7) at 0, 5` | `604de1c9`, unfinished work | cloud | green in `Whole` since `60309659` |
| **Prover** `problems_are_told_in_these_words` | `Text` in place of `` `Text` in `Button` ``, and other fixes | `604de1c9` | cloud | cloud |
| **Prover on the library** `everything_in_the_library_fits`, `examples_do_what_they_say` | components that stick out of a narrow window | `cbee0959` | `library-4` | on its way |
| `mosaic_shader`, `browser`, both tests | SwiftShader rounds some functions in another way | before `dd972407` | `mosaic_shader` | only with a browser without a card, so not on GitHub |

## The examples, everywhere

Each of the 40 examples with the command of the join, on Linux: `check`, `test`, `render`, and `build` for the web, for Linux and for the terminal. Then a picture of the first screen from the interpreter, from Chromium and from the native window, compared pixel by pixel.

- **Check and tests: all 40.** The interpreter shows all but `sqlime`, which calls C, `checkout`, which needs a service, and `kernels`, which has nothing to show. That is right.
- **Web: all that are made for it build, except `uptime`** ("a condition that no selector can say": `playground-2` has it). `glow` takes 59 s, all others less than ten.
- **Linux: all that are made for it.** `glow` takes 37 s, `uptime` 26 s, `drawing_board` 23 s. Each window is there after 0.1 s.
- **Terminal: all 35 that are made for it build**, and are there after 0.01 s. Beside `mosaic run -t terminal`, in a terminal of 120 × 40, 33 of them show the same letters and colors at first, and after Tab, Down, Enter, a letter and Escape. What differs is chance: dealt games, traced rays, the time.
- **Pictures:** 0.02 to 1.5 percent of the pixels differ, which are the edges of letters. More only where time, data from outside or the font of the system is in the picture (`ray_weekend`, `syncups`, `orca`).

What the pictures and the use of the programs showed, all **corrected in the join**:

| Seen in | What was wrong |
| --- | --- |
| `drawing_board`, `sonner`, web | What is only said to assistive technology was visible at the top of the page |
| `jetsnack`, web | A picture lay behind the gradient that comes before it in its `Box` |
| Everything with `on drag`, web | A finger that drags something also scrolled the page |
| `jless`, `todo`, `chat`, web | Two rings around a focused field |
| `fluid`, Linux | The smoke stayed black: a new PNG in every frame, and none was ever decoded in time |

## Found, and not corrected

1. **A drawing is cut at its box in browsers.** The specification says "What it paints isn't cut at the box, unless `clip` says so" (`11-layout.typ`, 527). Seen in the arrows of the first screen of `drawing_board`. The smallest program:
   ```mosaic
   draw Line() {
     func paint(canvas: Canvas, size: Size) {
       canvas.line(Point(0px, 0px), Point(50px, 50px), Stroke(4px, #cc2827))
     }
   }
   export component Main {
     Box(width: 80px, height: 80px, align: .top_start) { Line(width: 1px, height: 1px) }
   }
   ```
   The interpreter paints 246 red pixels, the page one. A way: the `<canvas>` lies in the box, without taking clicks, and is as large as what `paint` painted. For `mosaic_js`.
2. **A picture that changes is gone until the next one is decoded** in native programs, and if a new one comes in every frame, nothing is ever shown (`mosaic_rt/src/images.rs`, `came`). Browsers keep the old one until then. For `effects-4`.
3. **In a `Row` or a `Column`**, a child with `offset`, `opacity` or a shadow can cover the one after it in a browser. The join corrects this for `Box`, where it happens by design. For `mosaic_js/src/css/setting.rs`, `covering`.

4. **A grid in a grid takes the wrong number of columns on the web**, if neither knows its columns at compile time. `crates/mosaic_js/src/css/layout.rs` writes the number as `--n` on each such grid, and `grid-column: span min(3, var(--n))` on the child, which is a grid itself and so reads its own `--n`. With this, the inner one is three columns wide in the interpreter and two in a browser:
   ```mosaic
   component Tiles {
     property columns: int
     property wide: int
     property children: View
     Grid(columns: columns, gap: 4px, column_span: wide) { children }
   }
   component Cell {
     property color: Color
     Box(height: 40px, background: self.color)
   }
   export component Main {
     Tiles(columns: 4, wide: 1) {
       Tiles(columns: 2, wide: 3) {
         Cell(color: #cc2827)
         Cell(color: #2a62b8)
       }
       Cell(color: #2e8b57)
     }
   }
   ```
5. **"a condition that no selector can say"** (`crates/mosaic_js/src/css/selector.rs:272`). A command from a debug build ends with it; **one from a release build leaves the rule out and says nothing**, so the page can look wrong. The condition is "no child of the list has one of these inside", and `:has` can't stand in `:has`. It comes from whether a column fills the width of what is around it; `width: .fill` on the column avoids it. Probably the same as in `uptime`:
   ```mosaic
   component Frame {
     property children: View
     Box {
       Column {
         if window.width >= 960px {
           Row(height: 40px) { Text("wide") }
         } else {
           Row(height: 40px) { Text("narrow") }
         }
         children
       }
     }
   }
   component Page {
     property pages: List<int> = [1]
     Box {
       for p in pages key p {
         Frame { Grid(columns: 2) { Text("a") Text("b") } }
       }
     }
   }
   export component Main {
     state at = 0
     Box(background: color.surface) {
       if at == 0 { Page() } else { Frame { Text("other") } }
     }
   }
   ```
6. **A program can't bring its own fonts.** The board has decided on a folder `fonts`, and nothing reads it yet. The site in Mosaic can't go live without its two. **Question 2.**

## `local/join`

On top of `88340004`:

- **Every test that leaves something out says so**, in one line `left out: <test>: <reason>`, with `left_out(…)` from [`ci/left_out.rs`](../../../ci/left_out.rs). [`ci/left_out.txt`](../../../ci/left_out.txt) lists what may be missing. Anything else makes `ci/whole.py` and the job in `Whole` fail. `MOSAIC_ALL_TESTS=1` makes the test itself fail.
  - What it found at once: 13 tests of `mosaic_bind` with real headers, real packages and the compilers of other systems had never run on GitHub, nor had those of the shells `zsh` and `fish`, those with `z3`, and six of `mosaic_media` that decode AAC.
- **`mosaic_bind` with real packages**: 18 programs, and TypeScript's own reader for 5214 files. One mistake: an enum in which two names have the same text gave `node is there twice`, and nothing was written for `typescript`.
- **`ci/whole.py`** tests the playground too, and says a result when it is there.
- The corrections of the table.
- **Chapters 18 to 20** ([`attack-18-20-fixes`](attack-18-20-fixes.md)): `expanded` is a `bool?`, `router.push` takes relative places as a link does, only steps end a test, and what the specification says about these.

## Questions

None. Both are answered on the board.

## For others

- **For `library-4`: `on select` without `selectable: true` is ignored without a word**, in `RowList`, `TileList`, `Table` and wherever else it is. Even our own test fell into it, and its writer didn't see why nothing happened. Since `language` lets a component ask whether somebody listens, `property selectable: bool? = none` with `computed pressable = selectable ?? (select != none)` makes the short form right, and `selectable: false` still turns it off. I tried that in a small program: it works.
- Whoever has an example or a program in more than one crate: give it a name that no other crate has. A test that starts one can get the other (`bench`, `build`, `pack`, `speed`, `web`).
- `mac-green` found that `mosaic bind` leaves out every function on macOS that writes a length to a `size_t *`. For the fifth machine.

## To go on

All examples again on this state, then the next branches that say `ready`. The scripts for the table of examples are only on this machine; `build-5`'s job starts every example on three systems, so what is left for them is the comparison of pictures.
