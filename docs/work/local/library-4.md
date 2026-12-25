# The fourth part of the library

Status: handed over
Updated: 2026-12-25 20:40 UTC
Paths: `std/ui`, `std/core`, `std/icons`, `tools/icons.py`, `site/previews`, `site/shots`. For what the library needs from the engine: `crates/mosaic_scene`, `mosaic_layout`, `mosaic_abi`, `mosaic_rt`, `mosaic_tui`, and their parts of `mosaic_interp`, `mosaic_js` and `mosaic_c`. For `asset.text` and `asset.names`, a module of its own in `crates/mosaic_check`

**This is `local/library-4-joined`**: `local/library-4` at `626663d96` with the shared branch of 20:20 (`004da028f`) taken in, [as described below](#with-the-shared-branch-of-2020). Whoever joins this one has no collisions with that state. It is finished and compiles, and the next step is to join it. What is left for later stands under [*To go on*](#to-go-on).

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

- **Views that cover several columns.** With `columns: .fit(…)` and `.fill(…)` nobody knows how many columns there are, so a view covers one or `.all`, as the board decided. Any other number that is written there is the mistake `layout.column_span`, with the way out in the message.
- **An app that has routes and no `window` runs again.** `mosaic run`, `test` and `render` stopped such an app at its start since today, on the shared branch too: they check only as much of the library as a program uses, and what only the app itself uses didn't count. The same happened to a service that only `on stop(…)` uses, which is how a program saves something after a mistake. Corrected in `crates/mosaic_check/src/used.rs`, with the test `what_only_an_app_uses_has_its_code`.

`MOS_INTERFACE` is 18 on this branch, as the board says. The shared branch has 17.

## To go on

The sixth machine is switched off, so whoever reads this goes on:

1. **The pictures of the site** with charts, once this is joined: the colors of charts are others. `site/shots/README.md` says how; `site/shots/paint.py` paints them, and `site/shots/tokens.json` is written again with them.
2. **An argument that is the same constant in every call** goes into the function (question 11, the board says yes). Nothing of it is written yet. What I would do: a file of its own, `crates/mosaic_ir/src/opt/same_arguments.rs`, called in the rounds of `opt.rs` before constants are folded, for a release only. Collect for each `FuncId` its calls and whether it is used as a value. If every call has the same constant for a parameter, put it there as a `let` of that name and take the parameter and the arguments away. Leave alone what the program exports (`MonoOptions::exported`), what implements a service or a trait, and what a view or a handler is given as a value. `mosaic-fuzz run` has to agree, and all examples are measured before and after, for the web and natively.

## How it was tested

**On GitHub, all jobs of `Whole`** ([51826534758](https://github.com/jay3332/mosaic/actions/runs/51826534758)) at `ea445a28d`, with the shared branch of 17:42 in it, compared with that branch itself ([51823602025](https://github.com/jay3332/mosaic/actions/runs/51823602025)). `Interpreter and scene`, `Tools`, `Terminal`, `Editor server`, `Random programs` and `Programs, guide and skills` pass whole. Two failures were ours, and are corrected:

- `files_of_the_package` in `Web`: two tests built into one folder at the same time.
- A case of `golden` in `Checker`, about `std.icons.all`, expected old words.

The others fail on the shared branch in the same way: 20 previews that find no file in `/tmp`, `gallery::marked_things` in `Command`, `problems_are_told_in_these_words` in `Prover`, `rules_between_the_parts` in `Web`, and two cases of `golden`. Of `Native`, all tests that ran passed there and here, but one is left out, which counts as a failure: `with_a_graphics_processor` has no library. The board says that some of these are corrected since.

**Then all jobs once more** ([51831145861](https://github.com/jay3332/mosaic/actions/runs/51831145861)), with the shared branch of 18:14, both corrections, the rule for `column_span`, and apps without a window. Compared with that state of the shared branch ([51827584302](https://github.com/jay3332/mosaic/actions/runs/51827584302)), `Checker` passes whole, and one test was new:

- `shrinking_leaves_what_matters` in `Random programs` made five programs small and allowed one of them to stay above 450 characters. The random programs are others since they use the new parts of the library, and now it was two. Shrinking is as good as before: of 200 programs, 34 stay above 450 characters and 35 did, with medians of 348 and 349. So the test asked for luck. It looks at twenty programs now, and most of them have to get small.

**What is still red is red on the shared branch too**: `gallery::marked_things` in `Command`, `problems_are_told_in_these_words` and `what_is_offered_helps` in `Prover`, `rules_between_the_parts` in `Web`, the 20 previews, and `Native` because of `with_a_graphics_processor`, which has no library.

**After that run** came the shared branch of 18:49, with the fonts of a package. It collided in `crates/mosaic_check/src/assets.rs` and `crates/mosaic_tools/src/watch.rs`, where both sides are needed and both are in.

- **`Site`** passes, with the playground ([51835553102](https://github.com/jay3332/mosaic/actions/runs/51835553102), at `2c8840efd`). After it, only tests, one example of the skills and the line breaks of `abi.h` changed.
- **`CI`** ([51837701372](https://github.com/jay3332/mosaic/actions/runs/51837701372), at `68e25c213`) passes but for two jobs. The first run had shown what `Whole` doesn't test: tests in C that didn't know the new fields of `mos_surroundings`, two waits with one number in `services.c`, and an example of the skills that wasn't formatted.
  - `Format and lint` found one line in `crates/mosaic_paint/tests/sides.rs`. It is corrected since, and the same command passes here with the same version of Rust, 1.100. GitHub hasn't run it again.
  - `Test on ubuntu-latest` fails in `mosaic_compute` (`--lib` and `functions`) and `mosaic_shader` (`processor`), six tests about loops, HLSL and CUDA. They came with the shared branch of 18:49: [`attack-16-17-fixes`](https://github.com/jay3332/mosaic/actions/runs/51835355244) has the same state of it and the same six, and branches with an older one pass.
- **On this machine** `golden`, `library`, `documents`, `spec`, `certain`, `mosaic_rt --test programs`, the tests of the runtime in C with all compilers here, and `watch`. Two tests fail, and both do on the shared branch of 18:49 ([51832010467](https://github.com/jay3332/mosaic/actions/runs/51832010467)): the case `habits, percentages as text` of `golden`, where a fix is certain now and the expected text says likely, and `what_nobody_uses_may_be_impossible` in `library`, which finds `export.private_type` in the package that the test itself makes.

**Before**, in two other runs of `Whole` with all jobs ([51805598867](https://github.com/jay3332/mosaic/actions/runs/51805598867), [51812570668](https://github.com/jay3332/mosaic/actions/runs/51812570668)), and for each large part in one of its own. A second person read each part after it was built, and found mistakes in all of them. The worst, all corrected, with tests: icons that follow the line never turned in a real page; children of a grid lost their rules when its columns came from a theme; a change of `storage` that waited was lost when there was no room for a newer one; and with several windows in a test, one that wasn't in front lost its motion.

### With the shared branch of 20:20

34 files collided, and nearly everywhere both sides are needed and both are in. What else had to be decided:

| Where | What |
| --- | --- |
| `mosaic_check/src/icons.rs`, `project.rs` | The shared branch parses only the icons that a program uses, in each file of `std/icons`. `std/icons/all.mos`, the list of all of them, isn't such a file, and who imports it keeps all icons. New test: `a_program_with_the_list_has_all` |
| `mosaic_tools/src/workspace.rs`, `stage/script.rs` | `of_everything` gives all that the check found, so `problems` can use the check of a stage and still knows which files were read |
| `mosaic_lsp/src/server.rs` | Folders that come and go are watched beside the files that `asset` reads. Both go through `watch_files` |
| `mosaic_rt`, `notify` | Windows show messages through `Shell::show_notification`, and `services/tell.rs` is for the terminal alone |
| `mosaic_tools/src/why/value.rs` | `why` writes `.fit(min: 200px, most: 3)` and `.fill(…)` |
| `mosaic_c/src/driver/core.rs` | Not a collision: why `Native` fails with `'mosaic/program.h' file not found`. The cache of the job loses files, but not the folder, and the driver only looked for the folder. It asks for each file now, with the test `files_that_are_gone_from_the_cache_come_back` |

Tested here in that state: `mosaic_layout`, `mosaic_scene`, `mosaic_interp`, `mosaic_lsp`, `mosaic_tools --lib`, `mosaic_c --lib` and `driver`, and of `mosaic_check` the library, `golden`, `documents`, `spec`, `certain` and `words` pass, apart from `what_nobody_uses_may_be_impossible`, which is the shared branch's. On GitHub all jobs ran [with `pages-2` on top](pages-2.md#how-it-was-tested). Of `mosaic_js`, `--lib` and `golden` pass here, and `css` but for `states_look_as_if_written_down` and `a_rule_can_ask_for_the_widths_of_two_components`, which is the shared branch's. `views` and `leaving` didn't run here any more, because all work was stopped. Two things are red on GitHub that neither side has alone:

- **`states_look_as_if_written_down`** in `Web`, page 23 of 60. The pages are others because they use the new parts of `Grid`, and one of them has a text with a background of its own in a column without any width. The rule `.es:not(:has(>:not(:empty)))::before` in `css/finish.rs`, new on the shared branch, puts a character without width before such a text, whether it is empty or not, because CSS can't see the letters. In a column that is narrower than one letter this character has a line of its own, and the text is 18px too high. Nobody will see it, but the rule is wrong there. The runtime knows whether the text is empty, so it could give the class only then.
- **`everything_in_the_library_fits`** refutes 7 components, and 35 on the shared branch. With the prover of 18:49 there were none, but it has become stricter since: `Cells` and `Done` in `markdown_look.mos` (16px and 0.38px), `Tabs` (8px at the start), `Dialog` and `Sheet` with a long text in a window of 320 × 256px, `PhotoViewer` and its test `Walk` (16px).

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
- For the site: pictures with charts have to be painted again once this is joined, because the colors are others. See *To go on*.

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
