# Every display at its own rate
Status: ready
Updated: 2026-12-24 23:01 UTC
Paths: `crates/mosaic_shell/src/apple` and `crates/mosaic_shell/tests/macos.rs`

## Done
The display links of all windows are on one thread now (`src/apple/macos/link.rs`). It writes down when the picture will be seen, and wakes the main thread, which paints as before. If the main thread was busy for several pictures, only the last one counts. iOS keeps its link on the main thread, where nothing was wrong.

Pictures per second of an animated window, moved from one display to the next:

| Display | Before | Now |
| --- | --- | --- |
| 144 Hz, painted by the processor | 120.0, every fifth one missing | 143.4 |
| 144 Hz, painted with Metal | 114 to 120 | 127 to 144 |
| 4K, 60 Hz | 60.0 | 60.0 |
| Built-in, 120 Hz | 119 to 120 | 119.5 to 120 |

## How it was tested
- With the probe on three displays of an M1 Max, macOS 26.3, while other work kept the computer busy (a load of 40 to 67 with ten cores). With Metal, the pictures that are still missing are those where all three were in use. I can't say whether that is only the load.
- With Metal at 144 Hz, a picture is seen about 30 ms after the frame began, before it was about 20. More pictures are on their way at once. I haven't tried to improve this.
- A window at rest costs the same: 1 interrupt and less than 0.5 ms of work in 5 seconds, before and now. There is one more thread, and no more memory that could be told apart from noise.
- When one of two windows is closed, its link ends on that thread, and what it calls is freed. Asked from inside the program, at rest and while it moved.
- `--test macos`: 13 of 13 pass. In an earlier run, with the highest load, `pictures_are_the_right_way_up_and_waiting_costs_nothing` failed once because of the time or the wake-ups that it allows. It passed in the three runs after that.
- Clippy with `gpu` and `accessibility`, and `cargo check` for iOS.

Not tested: `displays_with_many_pixels`, and the parts of the tests that compare a picture of the screen in the last runs, because macOS asks the owner whether the terminal may take them. macOS 13 and earlier have no such links, nothing has changed there.

## Questions
None.

## For others
Nothing.
