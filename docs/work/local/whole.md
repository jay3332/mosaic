# All of Mosaic, tested again and again
Status: ready
Updated: 2026-12-25 16:40 UTC
Paths: as on the board: this report, `ci/whole.py`, small corrections everywhere, and the branch `local/join`

`ready` means what is in the join. The task itself goes on.

## Now

- **`local/join` is the shared branch `f71a7a58` of 15:51 with what is [below](#localjoin).**
- **Who corrects what:** what `Whole` finds on the shared branch is the cloud's. I do what it can't see: a real browser, windows, terminals, and what lies between two joined parts.
- **`Whole` had no browser.** Its job `Web` left out all of `views` and the parts of `css` that ask Chromium, and said "ok". `Try` has one. In the join, `Whole` has one too.
- **In work here at this moment:** all examples again, as pages, windows and in terminals.

## What fails

On `f71a7a58`, from `Whole` 51810695491. `Prover`, `Interpreter`, `Editor server` and `Terminal` are green, and `Web` as far as it looked. `Web`, `Command`, `Tools`, `Previews` and `mosaic_shell` I also ran here.

| Where | What it says | Since | Whose part | State |
| --- | --- | --- | --- | --- |
| **Web** `states_look_as_if_written_down`, page 30, with a browser | **a real mistake**: where a token is a side, as in `text_align: if look.dark { .end } else { .center }`, a page from right to left had no `--end`, so the text stood on the wrong side | before `dd972407` | `mosaic_js/src/css/finish.rs` | **corrected in the join** |
| **Web** `shows_the_same`, `from_the_right`, with a browser | a colored program is one text in the interpreter, and a piece for each color in what Chromium tells | `f71a7a58`: `Code` has colors | the test: it reads pieces of one text as one now | **corrected in the join** |
| **Command** `gallery::rows` | a press on a tile does nothing. The program of the test forgot `selectable: true`, see *For others* | `42beeabb` | the test | **corrected in the join** |
| **Programs** `fmt --check` | one line of `site/src/document.mos` | my last join | mine | **corrected in the join** |
| **Tools** `what_is_offered_is_proved` | the prover no longer offers to "let long words of `note` break with `min_width: 0px`" | `de9f80a0` | `mosaic_prove/src/fix` | cloud |
| **Checker** `components_with_two_ways_to_the_next` | `layout.cyclic` for 40 components in a chain that use their width | `dd972407` | `mosaic_check` | cloud |
| **Checker** `golden`, `certain_fixes_are_what_was_meant` | `name.not_a_value: write …` is new in the second | `de9f80a0` | `mosaic_check` | cloud |
| **Random programs** `codes_are_covered` | no program and no reason for `type.too_large` | `f71a7a58` | `mosaic_fuzz` | cloud |
| **Previews** `types_of_the_library` | `RegexPlain` is missing in the list of `mosaic_bind` | `f71a7a58` | `mosaic_bind/src/names.rs` | cloud |
| **Native** `blocks_of_the_library` | `in_background` isn't supported in compiled programs yet | `f71a7a58` | `background-3` | on its way |
| **Prover on the library** `everything_in_the_library_fits`, `examples_do_what_they_say` | components that stick out of a narrow window | `cbee0959` | `library-4` | on its way |
| **CI**, `mosaic_compute` | negated comparisons with Mesa 26.2.4 | GitHub's new computers | `nvidia-negations` | on its way |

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

On top of `f71a7a58`:

- The corrections from the table above, and Chromium for `Whole`.
- **`mosaic_js`, `library`: 17 seconds instead of four to ten minutes** for `examples`. Each of the 14 examples compared all functions of the library again, 21,000 values each time. Now each compares what the library doesn't have alone, with new types of generic functions too.
- **`mosaic docs`** finds something for `stopwatch` and `game loop`, `files.list` says how to tell a folder from a file, and the skill says at the top that nothing scrolls by itself.

**How it was tested**: here, `mosaic_js` with Chromium 159, `mosaic_shell` with windows on X11 and Wayland, `mosaic_cli`, `mosaic_tools`, `mosaic_mcp`, `mosaic_preview` and `mosaic_play`. And `effects-5` in a real window on Linux, which its report hadn't tried: an SVG of 16 px is sharp at 200 px, and a place whose picture of 4 million pixels changes every 0.4 s was never empty in 24 pictures of the window.

## Questions

None. Both are answered on the board.

## For others

- **For `library-4`: `on select` without `selectable: true` is ignored without a word**, in `RowList`, `TileList`, `Table` and wherever else it is. Even our own test fell into it, and its writer didn't see why nothing happened. Since `language` lets a component ask whether somebody listens, `property selectable: bool? = none` with `computed pressable = selectable ?? (select != none)` makes the short form right, and `selectable: false` still turns it off. I tried that in a small program: it works.
- Whoever has an example or a program in more than one crate: give it a name that no other crate has. A test that starts one can get the other (`bench`, `build`, `pack`, `speed`, `web`).
- `mac-green` found that `mosaic bind` leaves out every function on macOS that writes a length to a `size_t *`. For the fifth machine.

## To go on

All examples again on this state, then the next branches that say `ready`. The scripts for the table of examples are only on this machine; `build-5`'s job starts every example on three systems, so what is left for them is the comparison of pictures.
