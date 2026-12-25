# All of Mosaic, tested again and again
Status: ready
Updated: 2026-12-25 15:45 UTC
Paths: as on the board: this report, `ci/whole.py`, small corrections everywhere, and the branch `local/join`

`ready` means what is in the join. The task itself goes on.

## Now

- **`local/join` is the shared branch `dd972407` of 14:55 with what is [below](#localjoin).**
- **Who corrects what:** what `Whole` finds on the shared branch is the cloud's. I do what it can't see: a real browser, windows, terminals, and what lies between two joined parts.
- **In work here at this moment:** the next part of `agents-2`.

## What fails

On `dd972407`, from `Whole` 51804262663. `Programs`, `Prover`, `Interpreter`, `Previews`, `Random programs`, `Editor server` and `Terminal` are green. `Web` and `Tools` I also ran here.

| Where | What it says | Since | Whose part | State |
| --- | --- | --- | --- | --- |
| **Web** `contents_of_a_slot_dont_look_for_each_other` | `.panel:has(>.third-9.first-tag2-0)` is in the sheet | `dd972407` | `mosaic_js/src/css` | cloud |
| **Web** `states_look_as_if_written_down`, page 30. Only here, with Chromium 159 | **a real mistake**: where a token is a side, as in `text_align: if look.dark { .end } else { .center }`, a page from right to left had no `--end`, so the text stood on the wrong side | before `dd972407` | `mosaic_js/src/css/finish.rs` | **corrected in the join** |
| **Command** `gallery::rows` | looks for `▐✓▌ Ben Okafor`, and there are two spaces between them | `dd972407` | the test, or the row of a list | cloud |
| **Tools** `problems_are_told_where_they_are_written` | | `9bf6143c` | `mosaic_tools` | cloud |
| **Tools** `what_is_offered_is_proved` | the prover no longer offers "let long words break with `min_width: 0px`" for a text in a row | `de9f80a0` | `mosaic_prove/src/fix` | cloud |
| **Checker** `components_with_two_ways_to_the_next` | `layout.cyclic` for 40 components in a chain that use their width | `dd972407` | `mosaic_check` | cloud |
| **Checker** `golden`, `certain_fixes_are_what_was_meant` | two offered fixes don't help: `use surface` for an unused token leads to `theme.contrast`, and `write the type string` for `type.mismatch` leads to `type.operator` | `de9f80a0` | `mosaic_check` | cloud |
| **Native** `handles_and_failures_of_rust` | "Text file busy": chance, when another test starts a process at the same moment | long | `mosaic_c`'s tests | **corrected in the join** |
| **Native** `javascript_calls_functions_of_the_program` | GCC 15 itself crashes while linking with `-Oz`. Once, on GitHub only | once | GCC | watch it |
| **Prover on the library** `everything_in_the_library_fits`, `examples_do_what_they_say` | components that stick out of a narrow window. It ends in 102 s now, so its memory is enough | `cbee0959` | `library-4` | on its way |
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

On top of `dd972407`:

- **A component computes with the theme that its call gives, on the web too.** `Card(theme: Dim)` only colored what is in it before: `theme` and `color.x` in its code, and in its arguments, were those from outside. The interpreter was right. `mosaic_js/src/code/view`, with a test in `views.mos`.
- **A window that begins with a focused view shows the ring**, in native programs and the interpreter as in browsers.
- **The site in Mosaic looks like the one in HTML**: the first page, documents, reference, examples, on phones and in the dark. See [`phone.md`](phone.md).
- **The site in HTML**: a little room above a program or pictures that begin a part.
- **`MOSAIC_RENDERER=later`** takes an emulated graphics processor on a computer without a card too, as its description says. Its two tests failed here since the morning.
- **`mosaic docs`** finds something for `stopwatch` and `game loop`, `files.list` says how to tell a folder from a file, and the skill says at the top that nothing scrolls by itself.
- The corrections from the table above, and three remarks of clippy in `mosaic_js`.

**How it was tested**: here, all of `mosaic_js` with a browser, `mosaic_scene`, `mosaic_interp`, `mosaic_tui`, `mosaic_preview`, `mosaic_cli`, `mosaic_c`, `mosaic_rt` and `mosaic_shell` with windows on X11 and Wayland; the site's 82 tests with Chromium and its 13 in Mosaic.

## Questions

1. Tab leads to a view that can't be seen: into the middle of the window, as Chromium does, or only as far as needed, as the interpreter does? My guess: the test compares places without this step, and nothing changes in either.

2. The folder `fonts` that the board has decided on: who does it? I can begin at once. Until then, the site in Mosaic shows Inter.

Answered by the code: a wrong value in an `app` or a `template` is `app.setting` and `template.property`.

## For others

- Whoever has an example or a program in more than one crate: give it a name that no other crate has. A test that starts one can get the other (`bench`, `build`, `pack`, `speed`, `web`).
- `mac-green` found that `mosaic bind` leaves out every function on macOS that writes a length to a `size_t *`. For the fifth machine.

## To go on

The next part of `agents-2`, then the next branches that say `ready`. The scripts for the table of examples are only on this machine: small versions of them belong into `ci/`.
