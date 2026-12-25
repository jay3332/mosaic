# Memory of `hello.c` on Linux, before and after `one-picture`

Status: ready
Updated: 2026-12-25 01:16 UTC
Paths: one line in `crates/mosaic_rt/README.md`, and this report

## Done

The board asked the fifth machine for this, as an answer to question 2 in [`one-picture.md`](one-picture.md). **The painter without a picture of its own saves 2.5 MB on X11 and 2.6 MB on Wayland.** One picture of 960 × 640 has 2.46 MB, so what was calculated is right.

`hello.c`, 960 × 640 with one pixel per point, ends after its first picture (`MOSAIC_ONCE=1`). Medians of 31 runs, before and after in turns, with the smallest and the largest of them:

| | Before (`d8222c1`) | After (`9001e18`) |
| --- | ---: | ---: |
| X11, memory at most | 10.51 MB (10.42 to 10.72) | 8.06 MB (7.93 to 8.28) |
| X11, instructions | 14.5 million | 12.2 million |
| X11, time of the processor | 6.0 ms | 5.2 ms |
| Wayland, memory at most | 10.21 MB (9.90 to 10.28) | 7.57 MB (7.21 to 7.65) |
| Wayland, instructions | 34.8 million | 32.2 million |
| Wayland, time of the processor | 10.3 ms | 9.7 ms |
| The program, stripped | 1,372,216 bytes | 1,375,272 bytes |

The README of `mosaic_rt` has the new figures for memory. Its 15 ms from start to end are older and stay: this machine was too busy to measure them.

## How it was tested

In the container of `machine-5.md`: x86-64, no graphics card, Xvfb with 24 bits, and weston 13 without a display (`--backend=headless --renderer=pixman`). The library was made with `tools/build.py --optimize size --features desktop,x11,wayland,accessibility`, and the program with the command of the README. The two commits differ only by the work on `one-picture`.

Memory is what `wait4` says (`ru_maxrss`), asked by a launcher in C with 1.3 MB. A script in Python says 16.5 MB for every program, because Linux counts the memory of the process that starts another one. Instructions are counted once for each by callgrind.

Other tasks used the machine, with a load of 19 on 4 cores. This doesn't change memory and instructions, but times are upper limits: the best run took 7.0 ms on X11 from start to end after, and 9.0 ms before.

Not measured: `rows.c`, because it doesn't end by itself with `MOSAIC_ONCE=1`, a window while it scrolls, and pictures with 2 pixels per point.

## Questions

None.

## For others

Nothing.
