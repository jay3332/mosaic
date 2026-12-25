# Effects, part 6: programs with the renderer for graphics cards

Status: ready
Updated: 2026-12-25 16:26 UTC
Paths: `crates/mosaic_ir/src/card.rs` (new), `mosaic_package` and `mosaic_check/src/package` (one key), `mosaic_c/src/whole` and a few lines beside it, `mosaic_tools/src/build`, one line of `mosaic_rt/src/front/desktop.rs`, `docs/design`, and this report

## Done
- **`mosaic build` puts the renderer into programs with a window** if they are built for `speed`, or if something that they show has `pixel` or `backdrop_blur`. What only other targets show doesn't count, because it is looked for after `mono` with its target. `backdrop_blur: 0px` doesn't count either.
- **`renderer = "gpu"` or `"software"`** at the top of `mosaic.toml` decides otherwise. Who writes `"cpu"` is told `"software"`, not `"gpu"`, which is what looks most like it.
- **`--explain-size` has a line `Graphics card`**, and says why it is there: ``because of `pixel` in examples/glass.mos:46:6``.
- **Without a card**, or with one that is only emulated, windows go on with pixels. `mosaic_shell::gpu` did that before; also with `renderer = "gpu"`.
- Programs for Android, the web, terminals, and Linux with musl never have it, because windows there never use it.
- `optimize = memory` no longer turns the card off while a program runs: such a program only has the renderer if it needs it.
- `MOS_INTERFACE` stays at 17. The field `renderer` was in `mosaic.h` already.

`Material` and `Scene3D` aren't in the language yet. Whoever adds them adds a line to `CardUse::find`. There was no list of used parts: `images` is always asked for, and the linker leaves out what nothing reaches. The renderer can't be left out like that, because the window decides while the program runs.

## Measured
Apple M1 Max, without a window, with a timer that isn't in the branch. Other work kept the computer busy (load 35 to 58), so times are the middle of 40 frames, and small differences mean nothing. "All" paints the whole window, "part" 400 × 80 pixels of it. The first time for the card is what the program itself needs, the second is until the card is done and one pixel came back. Both ways keep the pixels of the window twice here.

**Size** of the program for macOS without its symbols, in kB:

| | `size` | `memory` | `balanced` | `speed` |
|---|---|---|---|---|
| `todo` | 1,668 → 1,768 | 2,212 → 2,361 | 2,377 → 2,510 | 2,850 → 3,065 |
| `glass` | 1,617 → 1,734 | 2,124 → 2,290 | 2,273 → 2,422 | 2,749 → 2,948 |
| `gallery` | 2,037 → 2,138 | 2,762 → 2,911 | 2,976 → 3,125 | doesn't compile, see below |

**Time of a frame** in ms, and the **most memory** in MB, with the library for `speed` (the code of all but `todo` and `glass` is `balanced`). `blur` is a list of 60 rows below a panel with `backdrop_blur: 12px` over the whole window, `bar` the same with a panel of 56 px, `list` without a blur:

| | pixels | all, without | all, card | part, without | part, card | memory |
|---|---|---|---|---|---|---|
| `todo` | 1 million | 0.15 | 0.07 / 0.68 | 0.005 | 0.05 / 0.96 | 11 → 36 |
| | 4 million | 0.42 | 0.10 / 0.69 | 0.004 | 0.007 / 0.96 | 35 → 101 |
| `gallery` | 1 million | 0.32 | 0.20 / 0.73 | 0.036 | 0.09 / 0.51 | 12 → 37 |
| | 4 million | 0.61 | 0.21 / 0.86 | 0.012 | 0.05 / 0.42 | 36 → 102 |
| `glass` | 1 million | 529 | 0.16 / 6.1 | 6.5 | 0.07 / 0.78 | 19 → 38 |
| | 4 million | 1,173 | 0.13 / 4.9 | 6.4 | 0.03 / 0.52 | 67 → 105 |
| `blur` | 1 million | 4.5 | 0.49 / 2.2 | 0.16 | 0.23 / 1.3 | 22 → 37 |
| | 4 million | 17.5 | 0.80 / 4.0 | 0.15 | 0.19 / 0.90 | 77 → 90 |
| `bar` | 1 million | 0.67 | 0.47 / 1.3 | 0.019 | 0.07 / 0.53 | 12 → 31 |
| | 4 million | 1.5 | 0.74 / 1.7 | 0.016 | 0.07 / 0.44 | 36 → 71 |
| `list` | 1 million | 0.71 | 0.35 / 1.1 | 0.028 | 0.08 / 0.58 | 11 → 32 |
| | 4 million | 2.2 | 0.62 / 1.8 | 0.024 | 0.07 / 0.46 | 35 → 85 |

- **Where the line is:** a function for each pixel can't do without a card, and a blur over a whole window takes a whole frame at 60 Hz. Both are true for every goal, so the line is the one that you gave.
- **Size isn't what it costs**, but memory: 100 to 215 kB, and 13 to 67 MB.
- For texts and boxes the card saves nothing that anybody sees here, not even for `speed`: see the question.

## How it was tested
On an Apple M1 Max with macOS, with the shared branch at `f71a7a58f` taken in. The numbers above are from before that.

| | passed | failed |
|---|---|---|
| `mosaic_c`: `lib` (4 new), `driver`, `golden`, `externs`, `whole` (`all_levels`) | 24, 4, 1, 2, 1 | 0 |
| `mosaic_c`: `programs`, with a library for the card | 6 | 0 |
| `mosaic_package`: all (1 new, 1 more mistake) | 114 | 0 |
| `mosaic_cli`: `build` in `program`, with those that are usually left out | 11 | 0 |
| `mosaic_ir`: `lib`, `mono`, `opt`, `validate` | 34, 14, 27, 16 | 0 |
| `mosaic_rt`: `lib`, `core`, `layout`, `programs` | 33, 9, 2, 9 | 0 |
| `mosaic_tools`: `build` | 11 | 0 |
| `mosaic_check`: `documents`, `library`, `random_packages` | 3, 4, 1 | 0 |

- `makes_programs` in `mosaic_cli` builds a package with `renderer = "gpu"` for this system, and wants `mosaic_gpu` and the reason in what `--explain-size` says, and nothing of it in the program for a terminal.
- With `mosaic build`: `todo` doesn't have the renderer, `glass` has it, and `glass` with `renderer = "software"` doesn't.
- `glass` with the renderer is built for Windows (with MinGW) and for the simulator of the iPhone.
- Left out in `programs`: what has `ports` or `blocks_of` in its name, and `a_file`. Clippy says nothing about the changed files.

Not tried:
- A real window, with and without a card. Going back to pixels is only tested by `mosaic_shell` on Linux, where I didn't run it.
- Linux. Its drivers are loaded while the program runs, so linking needs nothing new.
- Starting `glass` on Windows and on an iPhone. It is only built for both.

## Questions
1. Should `speed` alone be a reason? `todo` and `gallery` need up to 66 MB more with it, and a change of a part of the window is done later than without. The thread of the program works 1.6 to 4 times less when all of a window changes, which is less than half a millisecond here. Proposal: no, only `pixel` and `backdrop_blur`, and `renderer = "gpu"` for who wants it. It is one line in `Card::of`. Processors that are slower beside their cards than this one may say something else, so somebody should measure on one first.

## To go on
- Libraries of `mosaic build --lib` with windows never have the renderer.
- A blur of a small panel costs little without a card. Its size isn't known when the program is built, so it counts all the same.

## For others
- **`--optimize speed` makes C that no compiler accepts** for `gallery.mos`: `uint32_t c->list_count = …`, where the list of a `Table` is sorted. `mosaic_c/src/code/opened.rs` takes `*` and `f->` from the front of the place of the list to name the count, but not `c->`. It was so before, and I changed nothing there.
- `mosaic_c/src` belongs to the cloud: there is the new file `whole/card.rs`, a field each in `Options`, `Output` and `Built`, and an argument in `whole/library.rs`.
