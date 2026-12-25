# Frames under X11 without the Present extension, and waiting for parts of a millisecond
Status: working
Updated: 2026-12-25 12:05 UTC
Paths: `crates/mosaic_shell/src/unix/x11/vsync.rs`, `wait` in `crates/mosaic_shell/src/unix/mod.rs`

## Done
**As many frames as pictures.** Where the X server or the computer doesn't have the Present extension (`libxcb-present`), a timer says when the next frame is due. It counted from when the last one was finished, so the time to draw a frame came on top of each interval. Now such a display counts as one that shows a picture at every multiple of the interval, which is what the times for animations assumed already. A frame that takes longer than an interval waits for the next multiple, as it does with the extension.

**Waiting.** The loop of programs on Linux waited with `poll`, in whole milliseconds and rounded up. It takes `ppoll` now, so that timers of a program and frames come when they are due, and not up to a millisecond later. All systems that use this file have it.

With the extension nothing changes: then the server says when a frame may be drawn.

## How it was tested
- The workflow `shell.yml` ran for this branch (run 51782113585): on Linux all 173 tests pass, among them those with Sway, Weston, GNOME and KDE, and one is ignored. On macOS and Windows the crate passes too. A window that waits still wakes up 0 times in 10 seconds.
- `a_timer_draws_as_many_frames_as_there_are_pictures` is new. It gives a clock without the extension frames that take 0.5, 10 and 20 ms to draw. With the line of before it fails.
- `cargo fmt` and `cargo clippy -p mosaic_shell --all-targets -- -D warnings` find nothing.
- On an Ubuntu 22.04 some tests fail, because its GNOME (42), Sway (1.7) and wl-clipboard (2.0) are too old for them.

Not tried: FreeBSD, and a real display without the extension.

## Questions
None.

## For others
Nothing.
