# All of Mosaic, tested again and again
Status: ready
Updated: 2026-12-25 14:00 UTC
Paths: as on the board: this report, `ci/whole.py`, small corrections everywhere, and the branch `local/join`

`ready` means what is in the join. The task itself goes on.

## Now

- **`local/join` is the shared branch `de9f80a0` of 13:30 with what is [below](#localjoin).** 30 files are different from it.
- **Who corrects what.** At 11:00, 12:00 and 13:00 the cloud and I corrected the same tests. So from now on: what `Whole` finds on the shared branch is the cloud's. I do what it can't see: tests that need a real browser here, whole examples as pages, windows and in terminals, and what lies between two joined parts. What of it I have begun stands in the next line.
- **In work here at this moment:** the version of `phone` in Mosaic (`site/src/first`).

## What fails

On `de9f80a0`, from `Whole` 51792355986. What says *corrected*, and `Tools`, `Checker` and `Web`, I ran here a second time; `Prover`, `Native` and `CI` have only run on GitHub. The prover on the library and the examples still runs there.

| Where | What it says | Since | Whose part | State |
| --- | --- | --- | --- | --- |
| **Interpreter**, **Web**, **Native**: `json` of the library | `Settings` is there twice in `json.mos`: `review-2` and `json-null` each brought one | `de9f80a0` | nobody's: two joins | **corrected in the join**, from `background-2` (`dfb36a5c`) |
| **Random programs** `programs_do_what_is_known_about_them` | they didn't know yet that `none` is written as `null` if the field has another default | `de9f80a0` | `mosaic_fuzz` | **corrected in the join** |
| **Previews** `types_of_the_library` (`mosaic_bind`) | five new names of `std/core` were missing in its list | `de9f80a0` | `mosaic_bind` | **corrected in the join** |
| **Tools** `an_example_is_of_the_thing_itself` | an example for `Font.size` that shows something else | `b816df3f` | `mosaic_tools` | **corrected in the join** |
| **Tools** `what_is_offered_is_proved` | the prover no longer offers "let long words break with `min_width: 0px`" for a text in a row | `de9f80a0` | `mosaic_prove/src/fix` | cloud |
| **Checker** `golden` | 8 cases of `control`, `generics`, `habits`, `languages`, `optional` and `types`. Two offered fixes don't help: `use surface` for an unused token leads to `theme.contrast`, and `write the type string` for `type.mismatch` leads to `type.operator` | `de9f80a0` | `mosaic_check` | cloud: read the two fixes, the rest is `UPDATE=1` |
| **Prover** `problems_are_told_in_these_words` | four texts of `tests/messages` | `9283710f` | `mosaic_prove` | cloud |
| **Web** `golden` | `list.dev.js` and `list.release.js` were never in the repository | `6b624a25` | `mosaic_js` | cloud: `git add` |
| **Web** `results_are_taken_apart` | expects a shorter form of a `Tristate`; the test came before the code | `6b624a25` | `mosaic_js/src/small` | cloud |
| **Web** `shows_the_same`, `settings`, last step | Tab leads to a view below the window: Chromium puts it into the middle, the interpreter scrolls only as far as needed. Only seen in a browser | `a8fb03d1` | `mosaic_js` or the test | **question 1** |
| **Native** `blocks::*` | `settle` and `shown` of tests exist in the interpreter only (`moments`, `rest`); `focus`, `locale_views`, `drawing`; `private_user` needs `private_members` beside it; a `Button` of 20px in `lazy` | `dcc1c2a2` | `mosaic_c` | cloud, `moments-2` |
| **Native** `apps`, `sheet` | another picture after step 35 | `6fc7bc77` | `mosaic_c` | cloud |
| **CI**, `mosaic_compute`: `functions_do_the_same_as_in_the_interpreter` | negated comparisons with Mesa 26.2.4 | GitHub's new computers | `nvidia-negations` | on its way |
| **Prover** `everything_in_the_library_fits` | components that stick out of a narrow window. GitHub's computer ends it when its memory is full | `cbee0959` | `library-4` | on its way |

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
3. **`autofocus` and the ring.** `focus_visible` is "the last input that moved it was a key" (`10-style.typ`, 151). Browsers show the ring when a page begins with a focused field, native windows don't. Seen in `ray_weekend`. For whoever has the focus: the browser seems right, since nobody has clicked.
4. **In a `Row` or a `Column`**, a child with `offset`, `opacity` or a shadow can cover the one after it in a browser. The join corrects this for `Box`, where it happens by design. For `mosaic_js/src/css/setting.rs`, `covering`.

## `local/join`

On top of `de9f80a0`:

- **`mac-green`** (`79d417bc`): a program without a display has the same keys on every system, a program in a terminal that takes nothing ends on macOS too, and the tests of `mosaic bind` know the headers of macOS.
- **A theme that says `look { dark = false }` or `look { dark = true }` itself has no other form.** It is checked, shown and built only as it says. Before, its colors were also checked and shown in the dark. The optimizer no longer makes a dark form on its own: that is the checker's part, and `--theme … --dark` of the tools makes it for a theme that somebody names. The guide and chapter 10 say it.
- **The web**: the four corrections above, with the parts `rings`, `covers` and `fingers` of the test `seams`, which look at real pages. `shows_the_same` compares again which link is chosen and how a column is sorted: `shows.mjs` reads both now, so the exceptions are gone.
- **`fluid`** gives its window pixels and writes a PNG only into files.
- **`tree`** of the server for coding agents describes five parameters instead of eight, and still takes the others.
- **`mosaic docs`** finds `Font(size: …)` as an example for `Font.size`.
- The three corrections from the table above.

Where the cloud or `texts` had corrected the same as I, I took theirs: roots that are replaced, ids of roots, the ring in one theme, the size of texts.

**How it was tested**: here, `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_js` with a browser, `mosaic_tools`, `mosaic_mcp`, `mosaic_bind`, `mosaic_cli`, `mosaic_play`, `mosaic_lsp`, `mosaic_syntax` and `mosaic_fuzz` (`lib`, `parts`) in this state. The native side runs right now. The examples ran before the shared branch of 13:30 was in. What is red is in the table. `Whole` on the join comes next, when nobody else's stands in line.

## Questions

1. Tab leads to a view that can't be seen: into the middle of the window, as Chromium does, or only as far as needed, as the interpreter does? My guess: the test compares places without this step, and nothing changes in either.

Answered by the code: a wrong value in an `app` or a `template` is `app.setting` and `template.property`.

## For others

- Whoever has an example or a program in more than one crate: give it a name that no other crate has. A test that starts one can get the other (`bench`, `build`, `pack`, `speed`, `web`).
- `mac-green` found that `mosaic bind` leaves out every function on macOS that writes a length to a `size_t *`. For the fifth machine.

## To go on

`Whole` on the join. `phone` in Mosaic (`site/src/first`, `document.mos` and the header), and the next branches that say `ready`. The scripts for the table of examples are only on this machine: small versions of them belong into `ci/`.
