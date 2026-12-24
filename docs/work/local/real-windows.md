# Windows on real displays
Status: question
Updated: 2026-12-24 22:34 UTC
Paths: this report only

## Done
On a MacBook Pro with M1 Max and macOS 26.3, with three displays: the built-in one (120 Hz, 2 pixels per point), one with 144 Hz and 1 pixel per point, and a 4K one with 60 Hz and 2. With the probe, with pixels and with Metal. A window manager that arranges windows was running (AeroSpace), as on the computers of many programmers.

**Wrong:**
1. **With 144 Hz, every fifth picture is missing.** Frames come after 7, 7, 7, 7 and 14 ms, so 120 a second, and unevenly. It isn't Mosaic: macOS calls a `CADisplayLink` only that often on the main thread when the main display has 120 Hz. The same link on a thread of its own is called 144 times, and so is `CVDisplayLink`. To see it: `PROBE_ANIMATE=1 PROBE_LOG_FRAMES=1` on that display, and look at the differences of `time`. Correction: put the link (`create_link` in `src/apple/macos/window.rs`) on a thread that only wakes the main one, with the time of the picture. I tried the link alone, not the correction.
2. **With Metal, animations let the main thread wait for the display all the time,** and the main queue stood still for seconds. That was in `mosaic_gpu` and is corrected on `local/metal-latency`.

**Right:**
- Between the displays, with one step or sliding: the scale changes between 2 and 1, the size in points stays, and the pattern of the probe has edges of exactly 16 pixels on each, so nothing is blurred. The frames follow the display: 60 a second with 60 Hz, 120 with 120.
- Full screen and back, light and dark while it runs, minimizing and hiding: the size, the state and the appearance are reported. Nothing is painted while the window can't be seen, and the next frame comes when it can. Going to full screen has a gap of 0.6 seconds without frames, during the animation of the system.
- A window manager that changes size and place of the window right after it opens.

## How it was tested
A small library that is only loaded into the probe moved its window, changed its state, and asked the system when each picture was shown. So this isn't a hand that drags. Nothing of it is in the repository.

Not tested: everything under *Questions*. The two tests of windows that don't work on this Mac are in `docs/work/local/metal.md`.

## Questions
1. These need Jay for about fifteen minutes, and I can prepare a list to go through with the probe: a trackpad with its momentum, VoiceOver, accents by holding a key, a Japanese input method, sleep and wake, pulling out a display, dragging files in, and an iPhone and an iPad.

## For others
- `crates/mosaic_c` has four tests that fail on this Mac on the shared branch alone (`f09562b`). Two of them look like mistakes that people would meet: `kernels_of_the_examples` gives C that Clang refuses (`List_Weight` where `List_int` is expected, `-Wincompatible-pointer-types`), and `only_what_changed_is_compiled_and_linked` compiles two files again when nothing has changed. The others are `commands_are_asked_what_they_are` and `small_programs` (line 41 of `golden/values.c`).
