# One picture for a window
Status: ready
Updated: 2026-12-25 00:38 UTC
Paths: as on the board

## Done
The painter writes straight into the memory that a window shows, on macOS, iOS, Windows, Wayland and X11. The picture in the order red, green, blue and the copy of it are gone.

- **`mosaic_paint`**: `Target` is any memory with a size, a length of its rows and an `Order`, `Rgba` or `Bgra`. The order is chosen once for a frame: colors and gradients are turned before the first pixel, and only rows of images are turned after they are read. Functions that compute pixels (`Computed`, new on the shared branch) go on reading and writing red first: with blue first, what they read and what they give is turned once for each of them.
- **`mosaic_shell`**: `Target::follow(shifts, painted)` brings older memory up to date. It moves what has moved, copies what changed since then from the last frame, and leaves out what will be painted anyway.
- **`mosaic_rt`** uses both. It has a picture of its own only without a display and in the browser.
- **macOS and iOS get memory back**: pictures that aren't shown may be taken by the system while nothing moves or the window is hidden. The display may ask up to eight times more after the last frame until they are free.
- The README of `mosaic_shell` has the sentence about Metal at 144 Hz.

**Buffers still take turns while something moves.** The display reads the shown one, and painting into it would tear. So up to three are there on macOS and Wayland, as before, and one on X11 and Windows.

### Numbers
Measured before the shared branch was taken in for the last time. M1 Max, before and after in turns, while the computer had much other work (load 70 to 140). Memory and instructions are reliable there, times are not.

| | Before | After |
| --- | ---: | ---: |
| `hello.c`, 960 × 640 with 2 pixels per point, memory at most | 37.6 MB | 27.7 MB |
| the same, instructions until the end | 717 million | 693 million |
| `todo.c`, memory at most | 37.7 MB | 27.8 MB |
| `hello.c` with `gpu`, memory at most | 49.5 MB | 49.2 MB |
| `rows.c`, 1920 × 1280 pixels, at rest after scrolling | 99.6 and 107.7 MB | 66.0 to 74.2 MB |
| the same, instructions for each scrolled frame | 14.3 million | 5.4 million |
| `mosaic_paint`, a frame of 1920 × 1080, red first, median of 14 | 2.35 ms | 2.35 ms |
| the same with blue first (before, a copy came on top) | | 2.41 ms |
| `hello.c`, stripped | 1,082,824 bytes | 1,082,920 bytes |

The scrolled frames are few: 2 runs before and 4 after had this size, as a window manager changed the others. The start of `hello.c` took the same time within what other work changes. An image at twice its size took 5.97 ms with red first and 6.37 ms with blue first, because its rows are turned.

**The memory on Linux wasn't measured.** One picture less is 2.5 MB for 960 × 640 with one pixel per point, but that is calculated.

## How it was tested
- `mosaic_paint`: all tests, golden pictures and random ones too, paint in both orders with rows that are longer than the picture. With the order of images broken on purpose, tests in `canvas`, `exact` and `golden` fail, and with that of the backdrop of effects broken, four in `computed`.
- `follow`: 20,000 random rounds against painting everything.
- In real windows on macOS, `rows.c` was played before and after with the same clicks and scrolling, and seven pictures compared: the same bytes in four of four runs, also after the memory of resting pictures was really taken away. With shorter waits the scroll bar was caught at another moment of its fading, and nothing else differed.
- X11: a new test, `a_window_stays_whole`, scrolls and compares the window with one that is painted at once. It passes in CI under Xvfb.
- On the Mac: `mosaic_rt` with `test-host`, `mosaic_scene`, `mosaic_gpu`, `mosaic_3d`, `mosaic_compute`, `mosaic_interp` and the unit tests of `mosaic_shell` pass. In `mosaic_tui`, ten of `ends::*` fail, the same ten as before this branch.
- `--test macos` of `mosaic_shell`: most of it is skipped, because the program may not control the computer. `pictures_are_the_right_way_up_and_waiting_costs_nothing` failed twice, see question 1.
- CI on `94a3864`, with the shared branch taken in: everything passes on Linux and Windows, and `mosaic_rt` on macOS too. Only `Editors` fails, as on the shared branch.

**Only compiled:** the windows of Windows, Wayland and iOS. Clippy is clean for them. **Not even compiled:** Android, where a shortcut in `copy` was removed; the target isn't installed here. **Not tried:** a window that changes from the graphics processor to pixels while it runs. `shell.yml` runs the windows of all systems after the merge.

## Questions
1. `pictures_are_the_right_way_up_and_waiting_costs_nothing` failed in 2 of 9 runs with this branch: 10 to 11 ms of work and 6 wake-ups in 4 seconds. Each time something on this computer hid and showed the window six times or so meanwhile. The 4 runs without the branch passed, but there the window wasn't hidden, so they don't show that it is old. Could you look at this test in `shell.yml`, where nobody hides windows?
2. Can you measure `hello.c` on Linux before and after, as the board asks?

## For others
- `crates/mosaic_bundle`, `out::tests::runs_at_the_same_time_do_not_disturb_each_other` failed once in CI on Windows, at `out.rs` line 188, and passed in the run before. This branch doesn't touch that crate.
- `Scene::paint` clears nothing first, so a backdrop that lets light through would become denser each time a part is painted again. That was so before.
