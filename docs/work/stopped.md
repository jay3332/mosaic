# Where the work stopped, and how to go on

Written on 25 December 2026, about 20:50 UTC, when Jay had all machines stop. It is for whoever goes on, on any machine. Read this first, then [`README.md`](README.md) (how work goes through git here) and [`board.md`](board.md) (tasks and decisions). Where this file and the board differ about who does what, this file is newer: **nobody is at work now.**

## State

| | |
| --- | --- |
| `main` | `3e66c1853`, the last state that passed the tests which `main` waits for. The site and the playground come from it |
| `claude/affectionate-sagan-mp30xe` | The shared branch, some 750 commits further. It compiles for all systems. Its tests: see the next section |
| `local/*` | Branches of the other machines, each with a report in `docs/work/local/<name>.md` |
| [`unfinished/`](unfinished) | What the cloud had not finished, as patches: [see below](#unfinished-work-of-the-cloud) |
| `legacy` | The old project |

`main` is only ever moved forward (`git push origin <commit>:main`, never with force), to a commit of the shared branch for which *CI*, *Site* and *Build* are green on GitHub.

## Next steps, in this order

1. **Get the shared branch green and move `main`.** Look at the runs of its newest commit (`gh api "repos/jay3332/mosaic/actions/runs?head_sha=<all 40 characters>"`). Known before the last push, and corrected in it: Clippy's `chunks_exact`, `numbers`, `codes_are_covered`, `marked_things`, `a_rule_can_ask_for_the_widths_of_two_components`, the prover's `messages` and `fixes`. Corrected, but never seen to help: in *Native* nearly every test said `'mosaic/program.h' file not found`. The core of the C runtime is now written again when its files are gone and only the folder is left (`crates/mosaic_c/src/driver/core.rs`). If it still fails, that wasn't the reason, or not the only one.
2. **Join what is ready**, see the next table.
3. **Finish the [unfinished work](#unfinished-work-of-the-cloud).** `hard.patch` makes builds of large sites forty times faster, and `watch.patch` lets `mosaic run` notice changes at once.
4. The list [*By the end of 26 December*](board.md#by-the-end-of-26-december) says what a first good state is.

## Branches that wait

| Branch | What it is | What to do |
| --- | --- | --- |
| `local/space` | Step 1 of scenes in the language: `Scene3D` in the interpreter. Ready and tested | Its merge has 21 collisions. They are resolved but not compiled: `git merge origin/local/space`, then `python3 docs/work/unfinished/space-resolve.py`, then for `spec/src/generated/codes.typ` `python3 spec/diagnostics.py`, and for `abi.h` take one side and run `python3 -I crates/mosaic_c/runtime/tools/abi.py`. It was made for `1f5caaccf` |
| `local/space-3d` | Step 2, the renderer | After `space` |
| `local/live-2` | Agents see and use a running program, second part | `wait` is written and was never compiled. Its report has the order of the rest |
| `local/attack-7-8-fixes-5-tests` | Corrections for chapters 7 and 8 | Tested. Collides in eleven files, and its report says how to resolve three of them |
| `local/attack-fix-syntax`, `local/look-syntax-3`, `local/attack-9-10-fixes-2`, `local/browsers`, `local/constants-4`, `local/background-3`, `local/multiply-add`, `local/moments-2` | Were being worked on | Each has a report with what is left. `background-3` and `moments-2` need numbers of `MOS_INTERFACE`: it is 18 now, 19 is for `moments-2`, 20 for step 1 of `programs` in [`gpu.md`](../design/gpu.md) |

In the shared branch already, although they may look open: `library-4`, `pages-2`, `whole`, `site`, `attack-14-15-fixes-2`, `attack-16-17-fixes`, `attack-shader`, `attack-3d`, `fonts-2`. If one of them has newer commits, join those.

The machines wrote their last state in `docs/work/local/machine*.md`, each on its own branch.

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
| Random programs | The long runs with the newest state had just begun. `const.stops`: look whether a constant that would stop is always told |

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

**Everywhere**
- `out += "x"` in a loop copies the whole text each time in the interpreter. `Countdown(from: 1000000h)` stops the program.
- `clip: true` around something wider is refuted by the prover, though it is meant. 65 % of the library is proved to fit, and the test asks for 85.
- Seeds that find something: `ui` 900463 (`event.unheard`) and 2310017 (Shift+Tab after a row was replaced), `mistakes` 2373143 and 2378176, the optimizer with `FIRST_SEED=1012762`.
- An argument that is the same constant in every call could go into the function: the plan is in [`library-4.md`](local/library-4.md).
- `mosaic why` says nothing about a stop when a program stops before it shows anything. `cargo` goes on when `mosaic build` is stopped.
- Items of `extern` aren't looked at by the checker for names that nobody uses.
- Displays with 144 Hz miss every fifth frame on macOS (`mosaic_shell/src/apple/macos/window.rs`).
- `effects_see_words` in `mosaic_interp` (134 pixels differ, 132 are allowed), and `leak.page.js` "sizes, scrolls, wheel and drop", fail now and then.
- The rows 19 and 20 of [`additions.md`](../design/additions.md) say "decided, not built", but are built.

More is in the reports under *For others*, *To go on* and *What is left*, and in [`findings/`](findings).

## For Jay

The open questions are in [`questions.md`](../design/questions.md): certificates and accounts for signing and publishing, fifteen minutes at the Mac for what needs hands, when the first release with binaries appears, whether the page about mistakes in NVIDIA's compiler goes to NVIDIA, and whether programs with `impl gpu` may bring 100 MB along.
