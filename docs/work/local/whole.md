# All of Mosaic, tested again and again
Status: handed over
Updated: 2026-12-25 21:26 UTC
Paths: as on the board: this report, `ci/whole.py`, small corrections everywhere, and the branch `local/join`

The seventh machine has stopped, as [all have](../stopped.md). Everything that it had is pushed.

## To go on

- **`local/whole` and `local/join` are the shared branch `a43b2571` of 21:00 with two corrections that it needs:**
  - Seven tests of `mosaic_interp` failed there because of chapters 14 and 15: [what was wrong](attack-14-15-fixes.md#how-it-was-tested). All 391 pass here.
  - The editor shows the words that describe an icon also after a check that left them out (`mosaic_lsp/src/declared.rs`). `one_declaration_is_enough` failed without it. With it, all 113 tests of the editor server's session pass.
- **`local/pages-2-join`** is in the shared branch, and nobody needs it any more.
- **`local/live-2`** has the shared branch of 20:00, `library-4` and `pages-2` in it, with all collisions resolved. It was never compiled in this state. Its report says what comes next.
- **`editor-preview-2`** is in the shared branch, and 34 tests of pages that need `show.wasm` never ran with it: build both modules of the playground, then run them once.
- **The next to begin with here:** the table below, on the newest commit. No whole run was made on it from this machine, only Clippy, `mosaic_interp`, the session of `mosaic_lsp`, and about half of the others, which passed but for two that are in the table. The run on the state before it was stopped after 27 of 162 parts, and what it found is in the table.

## What fails

On `9cfcf4c7b` of 20:00, from `Whole` 51840200222 and 51842728239 (`004da028` of 20:21), and here from the 27 parts that ran. What was corrected since then is said, but no whole run has shown it yet.

| Where | What it says | Since | Whose part | State |
| --- | --- | --- | --- | --- |
| **Interpreter** and **Web** `numbers` | `expect` stands in a loop on one line, and both tests read a file line by line | `9cfcf4c7b` | `mosaic_interp/tests/library/numbers.mos` | **corrected in the shared branch** |
| **Random programs** `codes_are_covered` | no program and no reason for `style.none` | `9cfcf4c7b` | `mosaic_fuzz` | **corrected in the shared branch** |
| **Checker** `what_nobody_uses_may_be_impossible` | `extend.clash`: two packages can't both give `int` a `step`, though each one's trait is its own, [below](#a-trait-that-nobody-else-can-see) | `604de1c9` | the Mac, `mosaic_check/src/member_blocks.rs` | reported |
| **Command** `gallery::marked_things` | no thumb on the slider: the ring of the focus is drawn over it in a terminal | `c5d34535` | `mosaic_tui/src/draw/border.rs` | **corrected in the shared branch** |
| **Native**, most of its tests | `'mosaic/program.h' file not found` | `9cfcf4c7b` | cloud | corrected in the shared branch at 20:26, not seen to help yet |
| **Web** `sheet::a_rule_can_ask_for_the_widths_of_two_components` | a program without components in the test, and `css/finish.rs:124` asks for one | `9cfcf4c7b` | cloud | corrected in the shared branch at 20:30 |
| **Web** `effects_see_words` | 134 pixels of 220,800 differ, 132 may | `0b6718ba` | mine | open |
| **Web** `state_stays_where_it_has_a_place` | "Execution context was destroyed, most likely because of a navigation" (`again.js:43`). Only `Whole` 51842728239 shows it, and nobody ran it a second time | `004da028`, or shortly before | cloud | open |
| **Web** `rules_between_the_parts` | waits for one tile, but its program shows two: `0..rows` goes up to `rows` itself | `c5d34535`, unfinished work of 17:05 | `mosaic_js/tests/seams.rs` | **corrected in the shared branch** |
| **Prover** `problems_are_told_in_these_words`, `what_is_offered_helps` | ``no function `IconButton` ``: `tests/messages/specs.mos` uses `IconButton` and `Dialog`, which `tests/small/prelude.mos` doesn't have | `8e14e55b`, unfinished work of 18:20 | cloud | corrected in the shared branch, as [`stopped.md`](../stopped.md) says |
| **Prover on the library** `everything_in_the_library_fits`, `examples_do_what_they_say` | components that stick out of a narrow window | `cbee0959` | `library-4` | open: 85 % have to be proved, and 65 % are, as [`library-4`](library-4.md) says |
| **Vulkan**, seven tests | what a card gives and the interpreter doesn't | `0b6718ba` | cloud | cloud |
| **Native** `no_compiler_warns` | Clang: "equality comparison with extraneous parentheses", for `if ((t7 == NULL)) break;` in `Piece_eq` of `std.mos` | after `f585a5b0` of 20:00 | cloud, `mosaic_c` | open |
| `mosaic_3d`, `the_shaders_are_those_of_the_texts` | "`ci/spirv.py` has to run again, because a text or the program has changed" | after `9cfcf4c7`, seen once | cloud, `mosaic_3d` | open |
| `mosaic_shader` and `mosaic_compute`, `browser`, two tests each | SwiftShader rounds some functions in another way | before `dd972407` | `mosaic_shader` | only with a browser without a card, so not on GitHub |

### A trait that nobody else can see

```mosaic
// The package `charts`, and the same in a package `main` that depends on it, without `import charts`:
trait Steps { mutating func step() }
extend int: Steps { mutating func step() { self += 1 } }
```

``error[extend.clash]: `int` already has a member with the name `step` `` in `charts`, which knows nothing about `main`. In `member_blocks.rs`, what an `extend` with a trait gives is seen by everybody who uses the package (`Visibility::Users`), even if the trait isn't exported. I would let nobody see it who can't see the trait: `Visibility::Module` or `Visibility::Package` then. The test is right, so I left it as it is.

## The examples, everywhere

Each of the 40 examples with the command of the join, on Linux: `check`, `test`, `render`, and `build` for the web, for Linux and for the terminal. Then a picture of the first screen from the interpreter, from Chromium and from the native window, compared pixel by pixel.

- **Check and tests: all 40.** The interpreter shows all but `sqlime`, which calls C, `checkout`, which needs a service, and `kernels`, which has nothing to show. That is right.
- **Web: all that are made for it build, except `uptime`** ("a condition that no selector can say": `playground-2` has it). `glow` takes 59 s, all others less than ten.
- **Linux: all that are made for it.** `glow` takes 37 s, `uptime` 26 s, `drawing_board` 23 s. Each window is there after 0.1 s.
- **Terminal: all 35 that are made for it build**, and are there after 0.01 s. Beside `mosaic run -t terminal`, in a terminal of 120 × 40, 33 of them show the same letters and colors at first, and after Tab, Down, Enter, a letter and Escape. What differs is chance: dealt games, traced rays, the time.
- **Pictures:** 0.02 to 1.5 percent of the pixels differ, which are the edges of letters. More only where time, data from outside or the font of the system is in the picture (`ray_weekend`, `syncups`, `orca`).

What the pictures and the use of the programs showed, all **corrected in the shared branch**:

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

What was in it is in the shared branch, but for the one correction [above](#to-go-on).

## Questions

None. Both are answered on the board.

## For others

- **For `library-4`: `on select` without `selectable: true` is ignored without a word**, in `RowList`, `TileList`, `Table` and wherever else it is. Even our own test fell into it, and its writer didn't see why nothing happened. Since `language` lets a component ask whether somebody listens, `property selectable: bool? = none` with `computed pressable = selectable ?? (select != none)` makes the short form right, and `selectable: false` still turns it off. I tried that in a small program: it works.
- Whoever has an example or a program in more than one crate: give it a name that no other crate has. A test that starts one can get the other (`bench`, `build`, `pack`, `speed`, `web`).
- `mac-green` found that `mosaic bind` leaves out every function on macOS that writes a length to a `size_t *`. For the fifth machine.

## To go on

All examples again on this state, then the next branches that say `ready`. The scripts for the table of examples are only on this machine; `build-5`'s job starts every example on three systems, so what is left for them is the comparison of pictures.
