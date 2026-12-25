# The fourth part of the library

Status: working
Updated: 2026-12-25 14:50 UTC
Paths: `std/ui`, `std/core`, `std/icons`, `tools/icons.py`, `site/previews`, `site/shots`. For what the library needs from the engine: `crates/mosaic_scene`, `mosaic_layout`, `mosaic_abi`, `mosaic_rt`, `mosaic_tui`, and their parts of `mosaic_interp`, `mosaic_js` and `mosaic_c`. For `asset.text` and `asset.names`, a module of its own in `crates/mosaic_check`

On [the sixth machine](machine-6.md). What is decided for each part stands in [the parts](library-2-parts.md).

## Done

- **An `Image` can stay at an edge**: `align: .top` shows the upper end of a picture that is cut, and `.bottom_end` puts a small one into the corner. `.center` is the default, as before. The web does it with `object-position`.
- **Lines have joins**: `Stroke(join: .round)` and `.bevel` beside `.miter`, which is the default everywhere now. Before, the web drew round corners and all others pointed ones. `dash_offset` lets dashes move. The charts of the library use round corners and no longer look for sharp ones themselves.
- **Two pointers for corners**: `.resize_diagonal_up` and `.resize_diagonal_down`.
- **Entries of a menu that can be checked** have a role of their own for assistive technology, in windows and on the web: a screen reader says "checked" and "not checked".
- **Icons that mean "back" and "on" follow the line** (question 1 of [`library-3`](library-3.md#questions)). `texts` built the same at the same time, and only its way is left, with `mirrored: true`. From here come eleven files of the examples that use `.arrow_back` and its kind where they mean "back", and tests of them in each runtime.
- **Lists say that several entries can be chosen** (question 3): a `.list_box`, a `.tree` or a `.table` where an entry says that it isn't `checked`, or two are. My rule in the report was too simple: the list of a `Combobox` marks its one chosen entry with `checked`, too, and leaves the others unset. On the web a `.table` doesn't say it, because ARIA doesn't allow it there.

The five large parts are joined too. What each one decides, and why, is in [the parts](library-2-parts.md).

- **`Grid`**: `rows: [.hug, 1fr, .hug]`, `columns: .fill(min: 200px)` for a few cards that take the whole line, `most: 3` for `.fit` and `.fill`, `column_span: .all`, and `align` means the same in a `Grid` as in a `Row`: `.start` begins at the same height and leaves the cards as wide as their column. Chapter 11, its model, the layout, the prover and the style sheets say the same.
- **Values**: `floor`, `ceil` and `rounded(to:)` for `px`, `deg` and `Duration`; `minus`, `filter`, `map`, `any` and `all` for sets; `find_last`, `Map.from(pairs)`, `Bytes.base64()` and `hex()` with their way back; `Random(seed: 7)`; and `text.map(int.parse)` is an `int?`, not an optional of one.
- **Addresses and HTTP**: `Url.parse`, `url.encode`, `http.get(url, query: ["name": name])`, `Method.options`, `redirects: false` and the address that has answered.
- **Services**: `font.body.measure(text, width: 200px)` says how large a text is, the same in every runtime as a `Text` lays it out. `storage.problem`, `await clipboard.write_text(…)` and `await notifications.ask()` say whether it worked. A click has `.keyboard` or `.assistive` as its pointer when it isn't a press.
- **Tests**: `TestClock.skip(1h)` and `view.restart()`.
- **Files and icons**: `asset.text(path)` and `asset.names(folder)`, `std.icons.all` for pickers, and colors of charts that people with any of the common kinds of color blindness can tell apart, with a test that says so.

- **Narrow windows**: `fits.patch`, brought into the components as they are now. The prover refuted 26 components of `std/ui` before, and none now. Long names end with `…`, and a word breaks only when it is longer than the place can give, between 90 and 240px. Rows of small parts go on in the next line: `Segments`, `Pagination`, `Steps`. A `Popover` scrolls, charts keep their labels inside, and there are at most four toasts. A second look painted everything old against new and found nine kinds of places that were worse than before, all corrected: the stars of a `Rating` that wrapped beside a long text, the action of a message and the label of a `MenuButton` that were cut, and labels in Chinese or with hyphens that stuck out.
- **`font.body.longest_word(name)`** is the width at which no word of a text is broken, for a `min_width`. Four files of the library needed it, and can only share what is exported; so does everybody who builds a narrow layout.

- **Whoever listens makes a list pressable.** In `RowList`, `TileList` and `Table`, `selectable` is a `bool?` now, and without it `select != none` decides, as the board says. `selectable: false` still turns it off. `Steps` had the same trap and does the same. The examples and the skill no longer write `selectable: true`. A component that only hands the event on, with `on select(e) => open(e.id)`, passes on whether somebody listens, which made `EventTable` of the port of Uptime Kuma simpler.

`MOS_INTERFACE` is 18 on this branch, as the board says. The shared branch has 17.

## To go on

- The site's pictures with charts, once this is joined.

## How it was tested

The four large parts, joined, haven't been through all tests yet. In a real browser, with the compiler of this branch: `.arrow_back` and `.chevron_forward` turn from right to left while `.arrow_left` stays, also in an `IconButton` and a `Button`; a grid with `.fill(min: 120px, most: 3)` has three columns and a view across the whole line; and the entries of a menu that can be checked are `menuitemcheckbox` with the right `aria-checked`.

The part for the engine, with the shared branch of 10:25 taken in: eleven of the twelve jobs of `Whole` ran ([51771029502](https://github.com/jay3332/mosaic/actions/runs/51771029502)). Compared with the shared branch itself ([51768051227](https://github.com/jay3332/mosaic/actions/runs/51768051227)), nothing new fails, and two tests of `Native`, `blocks_of_the_examples` and `library`, pass again. 24 others fail in both. The prover was stopped before it had finished, so that others get the machines.

Somebody who hadn't written the part for the engine read it, and found ten mistakes. Eight are corrected, with tests for the four that mattered: icons that follow the line never turned in a real page, because the rules for right to left were only written for programs with a context `direction`, which only tests have; an icon that differs from the one before only in following the line kept the old answer; a list went on saying that several can be chosen when that was over; and it counted checkboxes and the entries of inner lists. The other two are under *Findings*.

## Questions

The board has answered questions 1 to 11. Two of the answers changed something:

- **Grids:** with `.fit` and `.fill`, a view covers one column or `.all`. A greater number that is written there, or in a constant, is the mistake `layout.column_span` now, whichever way an `if` goes. The checker says nothing where the number of columns may be known, as in `columns: .fit(min: 200px), when wide { set columns = 4 }`, nor about a number that only the program knows. That one still covers the whole line.
- **An argument that is the same constant in every call** goes into the function, in a branch of its own after this one.

New ones, from the services. Each has an answer in the branch, and only a no needs something done:

1. `font.measure` takes a width below 0, or one that isn't a number, as 0.
2. `view.restart()` keeps the clock, the random numbers and services that another screen uses.
3. `TestClock.skip` passes the time of motion too, and `clock.frame()` after it says how much time has really passed.
4. A function that reads a state is a new one for whoever keeps it as soon as that state changes, as chapter 4 says. The web didn't do that before, so components with such a property are updated more often there now.

## For others

- For the cloud: rows 19 and 20 of `additions.md` still say "decided, not built", and most of what they decide is built since.
- For the engineer of `mosaic_js`: outside of its own part, this branch also changes `code/call.rs`, `runtime/src/hands.js`, `runtime/src/layer.js` and `runtime/dom/window.js`. A component that got a function which reads a state wasn't updated with that state, and with several windows in a test, one that wasn't in front lost its motion.
- For the engineers of `crates/mosaic_js/src` and `crates/mosaic_c/src`: this branch changes `css/look.rs`, `css/cascade.rs`, `css/finish.rs`, `code/view/meaning.rs`, `code/view/special.rs` and `code/view/start.rs` in the first, and `runtime/include/mosaic.h` with its tests in the second.
- For the cloud: the job `Web` of `whole.yml` had no browser, so `test_blocks`, `shows_the_same`, `platform_views` and the others that need one said `ok` without having looked. It installs Chromium now, as `try.yml` does, in a commit of its own.
- For the engineer of `mosaic_c`: `crates/mosaic_c/src/whole/library.rs` builds the library of the runtime one at a time now, in a commit of its own. The file for it had a name for each process, but tests build in several threads of one, so they took it away from each other. That is why two tests of `Native` have failed in every run of `Whole`. The other 14 have other reasons.
- For the cloud: `whole.yml` runs the tests of `mosaic_scene` with the feature `accesskit` now, in a commit of its own. Without it, all of `crates/mosaic_scene/src/tests/kit.rs` was left out, and it could stop compiling without anybody seeing it.
- For the owner of `mosaic_fuzz`: `mosaic-fuzz run ui` finds a right program that gets the warning `event.unheard`, with the seed 900463.
- Whoever calls `Project::add_asset` gives it the content of the file as well now.
- For the site: pictures with charts have to be painted again once this is joined, because the colors are others. The sixth machine does it.

## Findings

- `mosaic build` for the web leaves out the first screen of a page that calls `lines()` on a text ("it needs replacing in a text in another way"), or that has a `SearchField` (the regular expression `/[\ud800-\udfff]/`). These pages work, but show nothing before the script runs.
- If `mosaic build` is stopped while it builds the runtime, its `cargo` goes on without it.
- On the web, an entry of a menu whose role is calculated (`role: if a { .menu_item } else { .button }`) and that can be checked stays a `menuitem`, for which ARIA has no `aria-checked`. In the scene it is right.
- Putting letters to the end of a text in a loop, `out += "x"`, takes 18 seconds for 300,000 of them in the interpreter: each step copies the text.
- Nobody tried `redirects: false` and the address that has answered on Windows, on Apple's systems or on Android.
- `every_example_runs` of the job `Command` fails by chance because of `ports/fluid`: in at least 7 of the last 22 runs of `Whole`, on branches of four tasks, and its own code didn't change. Its first frame puts up to 25 drops of color on a fine grid, and with four programs at once on a busy computer that takes about as long as the 10 seconds that `mosaic_tools/src/run/terminal.rs` gives a program without the optimizations of a release. The interpreter isn't slower on this branch: the 56 tests of `fluid` take the same time as before. Building only `mosaic_interp` with `opt-level = 2` for tests would help all programs there; that is for the owner of `Cargo.toml` to decide.
- An `Icon` across several rows of a `Grid` that hug is a few pixels larger in a browser than in the scene. `max_lines` that the program sets to 1 later doesn't break long words on the web, as a written `max_lines: 1` does.
- `everything_in_the_library_fits` can't pass yet, and the library can't change that: it asks for a proof of 85 % of the components, and the prover gives one for 106 of 163, 65 %. The others are unknown, not refuted, most often because lines break in a text (12), because it takes too long (11), and because of the number of rounds of a loop (8). Two small programs show the last two: a width that a `for` loop works out, and any child of a `layout`.
- The prover refutes what `clip: true` cuts on purpose: `Box(width: 20px, height: 20px, clip: true) { Box(width: 40px, height: 10px) }`. Nothing says yet that this is meant.
- `min_width: 0px` on a `Text` in a `Row` doesn't help inside of a `Column` with `align: .start`, as chapter 11 says about least widths. `Text(x, overflow: .ellipsis, max_lines: 0)` does.
- `Countdown(from: 1000000h)` stops the program, because its seconds don't fit an `int`.
- On a disk that is completely full, `storage.remove` fails too. A key that is set to something small and then to something too large in one turn of a browser keeps its value from before that turn.
- A service that follows a window keeps the old facts of it when that window was closed.
- In a browser, `font.measure` can be about 1px off a `Text` where digits have equal widths, directions are mixed, or ligatures are turned off.
- The settings of a test in JavaScript, such as `dark`, are those of the whole page, also with two windows.
- The code of `storage`, `clipboard` and `notifications` for Apple's systems, Android and Windows has never run.
