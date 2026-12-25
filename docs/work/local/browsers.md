# Every example in Firefox and Safari
Status: working
Updated: 2026-12-25 19:58 UTC
Paths: this report and its folder; `crates/mosaic_js/tests` where they start a browser; small corrections in `crates/mosaic_js/src/css`, `crates/mosaic_js/src/code/view/plan.rs`, `element.rs` and `crates/mosaic_js/runtime`; `docs/design/css-mapping.md`

On [the fourth machine](machine-4.md), which hands over. This is the first half: the tests run in three engines, and what they and the comparison of all examples have found so far is corrected. It can be joined as it is. The second half stands under *What is left*.

## Done

**Tests in three engines.** `MOSAIC_ENGINE=firefox`, `webkit` or `safari` runs `shows_the_same`, `every_example_is_a_page` and the `test` blocks there, with WebDriver in place of Playwright (`tests/browser/driver.mjs`). So real Safari can do the same steps, and each engine says itself which role and label something has. `MOSAIC_ALL=1` compares every example and a page with every component with the interpreter, at 1100 by 800 and at 390 by 844; `MOSAIC_ONLY=calendar` takes one of them. `every_example_is_a_page` opens each example in the usual run, in 12 s.

**Mistakes in pages**, each in a commit of its own:

| What was wrong | Now |
| --- | --- |
| A child of a `layout` had the width that the layout gave it also while it was asked how wide it wants to be | It is measured with its own width (`arrange.js`, `.rel > .w`) |
| A `layout` that leaves out a child was arranged again and again, so a test ended with `turn.endless` | The real size of each child is remembered |
| `animate` was `transition: all`. So it also moved what the script writes: whether a `layout` hides a view, places of layers, tracks. In `jetsnack`, the buttons of a hidden page could still be reached | `animate` names the properties that the view itself changes |
| **What is around a component whose root is under an `if` was as wide as the window.** `Segments` in `calendar` was 240px wide in place of 132px, and everything in a `Field` too, against chapter 11 | The plan knows when each root of a component is there, and rules with `:has` say it. Nothing to do at run time |
| A function that shows views and is given to a component stood in the script twice | Once |
| A `live` view that is there when the page opens was read twice | `announce` speaks only of what appears later |
| A canvas without a label is an image without a name for Chromium | `role=none`, as it is for the interpreter |
| Safari says nothing of a list whose `<ul>` has no bullets | `role=list` |

**Sizes of pages**, `mosaic build -t web`, raw and with `gzip -9`, before `animate` was changed and now:

| | before | now |
| --- | --- | --- |
| hello.mos | | 1297 / 742 |
| counter.mos | 13256 / 5966 | 12903 / 5944 |
| todo.mos | 64589 / 24747 | 64588 / 24753 |
| settings.mos | 91321 / 32547 | 91265 / 32601 |
| dashboard.mos | 98560 / 37431 | 98710 / 37461 |
| apps/notes | 160265 / 56985 | 160365 / 56986 |
| apps/calendar | 135221 / 47679 | 135547 / 47828 |
| apps/chat | 88525 / 33966 | 88625 / 33979 |
| ports/conduit | 259227 / 86473 | 259567 / 86589 |

The larger ones have a few rules more, because what is around a component that is sometimes empty has to be right.

## How it was tested

On the fourth machine (4 cores, Linux, other builds beside it), with the shared branch of 18:32 UTC and `attack-fix-layout` taken in:

- `cargo test -p mosaic_js --no-fail-fast` in Chromium: all green but `rules_between_the_parts`, whose page with pictures isn't ready after 30 s. It is red on the shared branch too (`Whole` 51827584302, job *Web*). `states_look_as_if_written_down` was red in that run and ran again after its correction: green.
- `cargo clippy` with `-D warnings` for `mosaic_js`, `mosaic_interp` and `mosaic_layout`, and `cargo fmt --check`: green.
- **Not run after the last corrections:** Firefox and WebKit, and `MOSAIC_ALL=1`.

Before the last corrections, all examples were also walked through in Firefox 162 and WebKitGTK 2.52 with the same fonts and compared element by element with Chromium, at both sizes. One difference was left that isn't about fonts, see 2 below.

## What is left

In this order. The tools are in [`browsers/`](browsers): `engines.mjs` writes what each element of a page is in the engine of `MOSAIC_ENGINE`, and `differ.py` compares two of them; `lists.py` compares what `shows_the_same` has written with the interpreter; `dom.mjs` and `ids.mjs` print boxes. All need `MOSAIC=<this repository>`, `NODE_PATH=$(npm root -g)`, and `xvfb-run` for Firefox and WebKitGTK.

1. **Run `MOSAIC_ALL=1 cargo test -p mosaic_js --test views -- shows_the_same` again**, about three minutes. Before the last four corrections these examples still differed, for reasons that are mistakes of the comparison or of the interpreter, not of pages:
   - `conduit`: a `Text` with a link in it is several pieces for Chromium. `look` in `shows.mjs` joins pieces of one `Text` only if nothing is between them.
   - `glow` and `puzzles`: a `Text` that the interpreter leaves out ("No files found.", and the text in a heading). `uptime`: a text in a cell that is cut. Look at `access/walk.rs` first.
   - `orca`, `piano_roll`: a `Text` with a `label`. The browser says the text, the interpreter both.
   - `sheet`: its sliders have no value, so the browser says 50. The example should give them one.
   - `player`, `jetsnack`: pictures without a label. They are decoration, and the examples should say so.
   - `stack` is random, `ray_weekend` and `seven_guis` show the time, and `sqlime` needs functions in C. They need a line in the list of what is left out.
2. **`ray_weekend` at 390 by 844**: the button with the class `disclosure-row` is 72.6px wide in Chromium and 378px in Firefox. Perhaps the correction of roots under an `if` has mended it.
3. **`navigator.storage`**: `runtime/src/service.js:146` and `:171` use `getDirectory()` and `createWritable()`. WebKitGTK has no `navigator.storage`, and Safari has `createWritable` only since version 26. Somebody with an older one can't save files. This is the first thing for *older versions*, whose list so far is at the end of `css-mapping.md`.
4. **Real Safari** on GitHub's Macs: `sudo safaridriver --enable`, then `MOSAIC_ENGINE=safari cargo test -p mosaic_js --test views`. Never tried. The six points of [`safari.md`](safari.md) belong here.
5. **A job for each engine in `whole.yml`.** Firefox: the browser and `geckodriver` are on GitHub's Ubuntu. WebKitGTK: `apt-get install webkit2gtk-driver`, and `xvfb-run -a` in front.
6. **Phone and touch**, and the scripts that still know only Chromium: `behind.mjs`, `first.mjs`, `pixels.mjs`, `platform.mjs`, `tests/places/*.js`, `leaving.js`, `seams.js`, `css/*.js`.

## Questions

1. **What `Avatar` is called by those around it.** Chapter 19 says that a name from the content has "the texts and the labels of pictures inside". An `Avatar` without a picture is a `Box(role: .image, label: name)`, which `Known::texts` in `mosaic_scene/src/access/walk.rs` and `texts_inside` in `mosaic_interp/src/testing/tree.rs` don't count, and browsers do. I propose to count every view with the role `.image` and a label. Until then, `is_same` in `tests/views.rs` lets both pass.

## For others

- **`attack-fix-layout` is in this branch**, up to its last commit, because both change what `css-mapping.md` says about `self.width`. Whoever joins this one has that one too, and nothing is left to solve between them.
- **`race-web`** collides in `css/mod.rs` and `css/setting.rs`, and changes `plan.rs` beside `write_styles`. What to keep: `Setting::moves` is a list of names now (`would_move` is gone), and `write_styles` puts each view of a call into its parent with the count and the choices of `Plan::shown`.
