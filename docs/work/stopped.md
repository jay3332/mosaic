# Where the work stopped, and how to go on

Written on 25 December 2026, last changed 22:55 UTC, when Jay had all machines stop, the Mac included. It is for whoever goes on, on any machine. Read this first, then [`README.md`](README.md) (how work goes through git here) and [`board.md`](board.md) (tasks and decisions). Where this file and the board differ about who does what, this file is newer: **nobody is at work now.**

## State

| | |
| --- | --- |
| `main` | `e5ccad36c`, with documents on top. *CI*, *Site* and *Build* are green for it on GitHub. The site and the playground come from it |
| `claude/affectionate-sagan-mp30xe` | The shared branch. It is the same as `main` at this moment |
| `local/*` | Branches of the other machines, each with a report in `docs/work/local/<name>.md` |
| [`unfinished/`](unfinished) | What the cloud had not finished, as patches: [see below](#unfinished-work-of-the-cloud) |
| `legacy` | The old project |

`main` is only ever moved forward (`git push origin <commit>:main`, never with force), to a commit of the shared branch for which *CI*, *Site* and *Build* are green on GitHub.

## Next steps, in this order

1. **Look at `Whole`.** `main` doesn't wait for it, and it isn't green: [what it says](#what-whole-says).
2. **Join what is ready**: the ten branches of the Mac in [its table](local/mac-stopped.md#done), in that order. It says where each one collides. Nobody has compiled them together, so put them in one or two at a time and wait for GitHub. Then the next table here.
3. **Finish the [unfinished work](#unfinished-work-of-the-cloud).** `hard.patch` makes builds of large sites forty times faster, and `watch.patch` lets `mosaic run` notice changes at once.
4. **Bring the rule of `put-off.patch` to pages and native programs**, see [the table](#unfinished-work-of-the-cloud).
5. The list [*By the end of 26 December*](board.md#by-the-end-of-26-december) says what a first good state is.

## Branches that wait

| Branch | What it is | What to do |
| --- | --- | --- |
| `local/space` | Step 1 of scenes in the language: `Scene3D` in the interpreter | It is joined with the newest state in [`space.patch`](#unfinished-work-of-the-cloud). Use that and not the branch |
| `local/space-3d` | Step 2, the renderer | After `space` |
| `local/live-2` | Agents see and use a running program, second part | `wait` is written and was never compiled. Its report has the order of the rest |
| `local/race-web`, `local/race-editor-2`, `local/foreign` | Faster builds, a faster editor server, foreign code | `hard.patch` has the first one joined: see [below](#unfinished-work-of-the-cloud) |
| All others of the Mac | Corrections for chapters 2 to 13, constants, `in_background` for pages and native programs, `moments-2`, `multiply-add` | [Its table](local/mac-stopped.md#done). `MOS_INTERFACE` is 18 now. `background-3`, `moments-2` and `multiply-add` each want a number, and so does step 1 of `programs` in [`gpu.md`](../design/gpu.md): give them out in the order in which they go in |

In the shared branch already, although they may look open: `library-4`, `pages-2`, `whole`, `site`, `attack-14-15-fixes-2`, `attack-16-17-fixes`, `attack-shader`, `attack-3d`, `fonts-2`, `browsers`, `look-syntax-3`. If one of them has newer commits, join those.

The machines wrote their last state in `docs/work/local/machine-3.md` to `machine-7.md` and `mac-stopped.md`.

## Unfinished work of the cloud

Each patch belongs to a commit that is in the shared branch. Make a branch there, apply it, then take in the newest state:

```sh
git switch -c local/watch 03b4a40ca && git apply --index docs/work/unfinished/watch.patch
```

(Take the patch from the newest state first: `git show origin/claude/affectionate-sagan-mp30xe:docs/work/unfinished/watch.patch > /tmp/watch.patch`.)

| Patch | On | What it is, and what is missing |
| --- | --- | --- |
| `hard.patch` | `1f80cd5ba` | Joins `local/race-web`: 5,000 components with `--develop` in 4.4 s and not in 179 s. All collisions are resolved. Missing: whether it compiles, whether all examples give the same bytes as before (or each difference has a reason), `growth.rs`, and the times for 100, 1,000 and 5,000 components. After it come `local/race-editor` with `race-editor-2` (the editor server, which is behind that of Slint) and `local/foreign` |
| `watch.patch` | `03b4a40ca` | `mosaic_watch`: the system tells when a file changes, on Linux, macOS and Windows. Three readers looked for mistakes, and the corrections were half done. Missing: compile it, also for macOS and Windows, its tests, the numbers for its report (`race-watch.md`), then use it in `mosaic run` |
| `put-off.patch` | `bf016b058` | A value that can't be worked out is put off until the views are updated, and computed values are inputs of an `async computed` themselves. The specification, its model, the interpreter and the random programs do it. **It was in the shared branch and was taken back (`c57554a13`), because pages and native programs don't do it yet**, so the three scenarios that it brings can't pass there. The patch has them written for the runtime of pages (`scenarios.page.js`): one passes, two show what is missing (a `load` and a `watch` whose value stops the program must wait for the views). The report is [`attack-14-15-fixes.md`](local/attack-14-15-fixes.md). `27de445c3` on `local/whole` has the tests of the interpreter for it |
| `space.patch` | `bf016b058` | `local/space`, with all its collisions resolved. Everything compiles, and 1,309 tests of `mosaic_abi`, `scene`, `ir`, `interp`, `layout` and `paint` pass. It isn't in the shared branch because only the interpreter shows scenes: a page or a native program would have an empty place. Missing: the tests of the checker, the editor server, the tools, pages and native programs, and then the two other targets (steps 9 and 10 in [`gpu.md`](../design/gpu.md)) |
| `cards.patch` | `bc1b5a5b2` | `impl gpu` and `verify … within n` in the language: grammar, checker, typed IR, interpreter, prover, editors, documents. Steps 2 and 3 of *In finished programs* in [`gpu.md`](../design/gpu.md). Much of it, but not all, had compiled. Missing: tests, and kernels in a row as one loop |
| `joins.patch` | `8312704eb` | Corrections for graphics cards: a card is opened only once, numbers below 2^-126 and signs of zero with Vulkan, default values that read a picture. It collides with nothing. Missing: a last run of the tests of `mosaic_shader`, `mosaic_spirv` and `mosaic_compute` |
| `machine.patch` | `47f2c00dc` | Machine code without C: `docs/design/machine-code.md`, and the crates `mosaic_low` and `mosaic_cranelift`. 3,075 of the 3,082 functions of all examples run as in the interpreter. It compiles and its tests pass, but for the last three files. Missing: join it (one collision), then views, then objects and linking. The generator for C stays the main one until then |

What the cloud's engineers did in the crates themselves is in the shared branch, as far as they got. What each was at, so that nobody begins from the start:

| Part | At the end |
| --- | --- |
| Type checker | All 48 golden files passed. An attack on `platform` and `background` had begun. A check from scratch takes about 1.1 s of processor time, where 1.0 is the goal |
| Web | Views and motions work. The first screen of `ports/piano_roll` was looked at: the machine that computes it may take too much memory. The new tests in `mosaic_js/tests/looks` compare edges of single pixels |
| Native | Whole programs work. Two engineers had just begun to attack it and to compare it with other toolkits |
| Rules between the parts | Four of six done. Open: what comes first when one view leaves with `collapse` and another one arrives at the same place in the same turn |
| Prover | A limit for the first round of a search was going in, because `PointerMenu` in `ports/drawing_board` and `Frame` and `Screens` in `ports/uptime` take 20 to 45 s. Of the library, 35 components aren't proved to fit; whether `PhotoViewer` really is too wide was open |
| Editor server and command | The comparison of names for completion had just become faster, and its tests were running |
| Terminal | Three things in `std/ui` look wrong with 16 colors on white: the entry that is marked in a palette, the key beside it, and the ring of a slider |
| Random programs | The long runs ran for three hours, and [what they found](findings/random-programs.md) is open. `const.stops`: look whether a constant that would stop is always told |

## What `Whole` says

The last run was for `e5ccad36c` on 25 December. **Green**: programs, guide and skills; interpreter and scene; terminal; editor server; command; previews. **Red**, with what was seen:

| Job | Test | What it says |
| --- | --- | --- |
| Prover | `questions_about_library_functions` | `steps_are_small` is `unknown` and should be refuted |
| Prover on the library | `everything_in_the_library_fits`, `examples_do_what_they_say` | 65 % of the library is proved to fit, and the test asks for 85. Nobody has compared the list for the examples |
| Checker | `what_nobody_uses_may_be_impossible` | `extend.clash` in the package `charts` of the tests. Probably an extension that the library has itself by now |
| Web | `looks`: `edges`, `parts` | Colors of 40 to 54 pixels at edges, and in `parts` whole areas after "warm" and "dusk": **the first thing to look at, because it may be a real mistake in the themes of parts** |
| | `golden` | `list.dev.js` and `list.release.js` have changed. Read the difference, then `UPDATE=1` |
| | `again`: `state_stays_where_it_has_a_place` | The page was loaded again while the test asked it something |
| | `css`: `states_look_as_if_written_down` | Page 23: a grid with rows of 216, 432 and 666 px where 648 is right |
| Native | `compilers`: `no_compiler_warns` | Clang: two parentheses too many around an `==` in the C made of `std.mos` |
| Random programs | `facts`: three tests | The generator writes programs that are refused, see [below](#mistakes-that-are-known-and-that-nobody-has). And program 11 is **a real mistake in the checker**: it takes the condition of `T0Wide.clamp(real(0) / real(0))` as proved, which is NaN |
| | `parts`: `every_mistake_of_the_tables_is_found` | `style.none`, see below |
| | `programs`: `features_appear_often` | `rows: [` appears in 2 programs only. The generator should write it more often |
| Tools | `every_function_of_the_library_is_known` | Six functions aren't sorted in `mosaic_tools/src/fonts/letters.rs`: `storage_problem`, `text`, `value`, `names`, `asset_address`, `text_size` |
| Vulkan | `hlsl`: `edges_do_the_same` | 53 functions differ for numbers below 2^-126. `joins.patch` has the correction for Vulkan; HLSL needs its own |

## Mistakes that are known and that nobody has

**Pages**
- A build for development leaves out rules with more than 256 alternatives, and only a comment in the sheet says so (`web.lost` in `mosaic_js/src/css`). `run` and `build` should print it. "A condition that no selector can say" (`css/selector.rs`) is silent in a release build.
- In a `Row` or `Column`, a child with `offset`, `opacity` or a shadow can cover the next one (`css/setting.rs`, `covering`). A grid in a grid reads the wrong `--n` (`css/layout.rs`). A drawing is cut at its box.
- `child.place(x, y)` without a width gives a child of fixed width 0 px (`arrange.js`). A line break alone in a `Span` with a larger font is 41 px high, and 24 in the interpreter.
- Too deep calls end with the browser's `RangeError` and not with `program.too_deep`, and a page that stops doesn't say the place.
- `tab_index` on a view that can't have the focus makes a stop for Tab (`code/view/meaning.rs`). In the small DOM for tests, a drag goes through a modal layer.
- The first screen is left out for pages that call `lines()` or have a `SearchField`. `glow` and `ray_weekend` take long to build for release.
- `states_look_as_if_written_down` with `MOSAIC_PAGES=1` and `MOSAIC_SEED` 1021, 5092 and 5147.

**Native programs**
- `defer { b = [3: "c"] } b = a; a = b` with maps of texts leaves a block of memory behind. So does `pictures` in `mosaic_c/tests/std.mos`.
- A picture that changes is gone until the next one is decoded (`mosaic_rt/src/images.rs`). `panic` cuts its message at a line break. `zone_offset` differs from the interpreter by a fraction of a millisecond.
- The code for storage, clipboard and notifications on Apple's systems, Android and Windows compiles, but never ran.
- `mosaic bind` leaves out functions on macOS that write a length to a `size_t *`.

**Graphics cards**
- With SwiftShader, the Vulkan of Chrome without a card, two tests fail: `device::resolving_a_part` (red and not blue at 0, 0) and `frames::nothing_is_sent_or_allocated_twice` (one allocation). With Mesa's driver both pass, and GitHub tests with that one now.
- `crates/mosaic_3d/src/gpu/packed.spv` was made of the text before the last one. `python3 ci/spirv.py <folder of the Vulkan SDK>` makes it again. Until then the text stays as it was.

**Everywhere**
- The generator of `mosaic_fuzz/tests/facts.rs` writes programs that the checker refuses now (`effect.not_pure`, in 89 of 1,024): the generator has to learn the rule. In `tests/facts/open.txt`, the second program of `5-6.5` is found now ("wrong value: elsewhere"), so look whether it is corrected. `every_mistake_of_the_tables_is_found` in `tests/parts.rs` is right: nothing is said about `Text("a", max_lines: none)` (`style.none`).
- `out += "x"` in a loop copies the whole text each time in the interpreter. `Countdown(from: 1000000h)` stops the program.
- `clip: true` around something wider is refuted by the prover, though it is meant. 65 % of the library is proved to fit, and the test asks for 85.
- What five long runs of random programs found on the last day is in [`random-programs.md`](findings/random-programs.md). **Nobody has looked at it yet**: C and the interpreter differ in one program, and the checker makes an invalid typed form of five.
- Other seeds that find something: `ui` 900463 (`event.unheard`) and 2310017 (Shift+Tab after a row was replaced), `mistakes` 2373143 and 2378176, the optimizer with `FIRST_SEED=1012762`.
- An argument that is the same constant in every call could go into the function: the plan is in [`library-4.md`](local/library-4.md).
- `mosaic why` says nothing about a stop when a program stops before it shows anything. `cargo` goes on when `mosaic build` is stopped.
- Items of `extern` aren't looked at by the checker for names that nobody uses.
- Displays with 144 Hz miss every fifth frame on macOS (`mosaic_shell/src/apple/macos/window.rs`).
- `effects_see_words` in `mosaic_interp` (134 pixels differ, 132 are allowed), and `leak.page.js` "sizes, scrolls, wheel and drop", fail now and then.
- The rows 19 and 20 of [`additions.md`](../design/additions.md) say "decided, not built", but are built.

More is in the reports under *For others*, *To go on* and *What is left*, and in [`findings/`](findings).

## For Jay

[`for-jay.md`](for-jay.md) has the decisions that are Jay's, what only Jay can do, and every decision about the language with its reason. Where Jay answers one, change that file, [`language.md`](../design/language.md) and the specification together.
