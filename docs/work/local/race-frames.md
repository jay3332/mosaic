# Frames under X11 without the Present extension, and waiting for parts of a millisecond
Status: ready
Updated: 2026-12-25 13:12 UTC
Paths: `crates/mosaic_shell/src/unix/x11/vsync.rs`, `wait` in `crates/mosaic_shell/src/unix/mod.rs`

## Done
**As many frames as pictures.** Where the X server or the computer doesn't have the Present extension (`libxcb-present`), a timer says when the next frame is due. It counted from when the last one was finished, so the time to draw a frame came on top of each interval. Now such a display counts as one that shows a picture at every multiple of the interval, which is what the times for animations assumed already. A frame that takes longer than an interval waits for the next multiple, as it does with the extension.

**Waiting.** The loop of programs on Linux waited with `poll`, in whole milliseconds and rounded up. It takes `ppoll` now, so that timers of a program and frames come when they are due, and not up to a millisecond later. All systems that use this file have it.

With the extension nothing changes: then the server says when a frame may be drawn.

While the list of 10,000 rows of `bench/native` scrolls, on a virtual display of 60 Hz:

| | Before | Now |
| --- | ---: | ---: |
| Without the extension, pictures in a second | 56.5 and 56.7 | 60.0 and 60.1 |
| The time between two of them, in the middle | 17.7 ms | 16.7 ms |
| With the extension, pictures in a second | 60.1 and 60.1 | 60.0 and 60.0 |

The processor time for each refresh stays the same, 0.43 to 0.45 ms, and no picture is late.

## How it was tested
- The workflow `shell.yml` ran for this branch (run 51782113585), and all of its seven jobs passed. On Linux that are 173 tests, among them those with Sway, Weston, GNOME and KDE; one is ignored, and two say that they left something out ("klipper is not installed", "KWin can't turn off a display that is a window"). A window that waits still wakes up 0 times in 10 seconds.
- `a_timer_draws_as_many_frames_as_there_are_pictures` is new. It gives a clock without the extension frames that take 0.5, 10 and 20 ms to draw. With the line of before it fails.
- The table is from `node run.mjs`'s own probe: the wheel turns 600 times in 10 seconds, the programs take turns, two rounds each, at the level `balanced`. A file named `libxcb-present.so.0` that is no library kept the program from loading the real one. Intel Xeon w5-2465X, 6 of its 32 threads for this alone, Xvfb 21.1.4, Rust 1.101, 2026-12-25.
- `cargo fmt` and `cargo clippy -p mosaic_shell --all-targets -- -D warnings` find nothing. The shared branch of 13:10 UTC changes nothing in this crate, and with it `try.yml` passes (run 51790287940), where the tests that need a display are left out.
- With the packages of Ubuntu 22.04, three tests with Sway fail, and none of them because of this change:
  - `devices_and_displays_come_and_go`: Sway 1.7 says "Invalid output subcommand: unplug".
  - `fractional_scales_are_sharp`: neither Sway 1.7 nor wlroots 0.15 has the protocol for fractional scales.
  - `others_are_slow_with_the_clipboard`: `wl-copy` 2.0 is ended by SIGPIPE when whoever asks it gives up, also without a program of Mosaic. Then there is nothing left to paste.
- The tests with GNOME 42 failed there too, and its shell crashed. They weren't tried again, so nobody knows whether they fail without this change. With the newer GNOME of the workflow they pass.

Not tried: FreeBSD, and a real display without the extension.

## Questions
None.

## For others
Nothing.
