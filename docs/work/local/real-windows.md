# Windows on real displays
Status: ready
Updated: 2026-12-24 23:19 UTC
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

Not tested: everything under *For Jay*. The two tests of windows that don't work on this Mac are in `docs/work/local/metal.md`.

## Questions
None. What a person has to try is below.

## For Jay: fifteen minutes with a Mac

Build it once, and start it for each point. It writes everything that it hears into the terminal, also text, which it doesn't show in the window. It stops with Command-Q:

```sh
cargo build --release -p mosaic_shell --features gpu,accessibility --example probe
PROBE_SECONDS=600 target/release/examples/probe
```

Please write next to each point whether it was so, and what happened instead.

| | Do this | This should happen |
| --- | --- | --- |
| 1 | Scroll with two fingers, and let go while they move | `Wheel` goes on after the fingers are gone, gets slower, and ends by itself. Put a finger down meanwhile: it ends at once |
| 2 | Start it with `PROBE_TEXT=1`. Hold the key E for a second, choose é with its number | The small window with accents is at the cursor. The terminal says é, and nothing is left of the e that came first |
| 3 | The same, then Option-E, and E | First an accent with a line below it, then é |
| 4 | The same with a Japanese keyboard (System Settings, Keyboard, Input Sources): write `nihongo`, press space, then return | The choices are next to the cursor. The terminal shows the text as unfinished until return, and then 日本語 once |
| 5 | The same: Control-Command-Space, and choose an emoji | It comes in once |
| 6 | VoiceOver on (Command-F5), then Control-Option and the arrows | It says what is in the window, one thing after the other. Control-Option-Space presses a button. Command-F5 ends it |
| 7 | Start it with `PROBE_ANIMATE=1`. Close the lid or let the Mac sleep for a minute, and wake it | It goes on moving, without a jump that takes long, and isn't blank |
| 8 | The same with the window on another display. Pull the cable out, and put it in again | The window comes to the display that is left, as large as before and sharp. Then it moves on |
| 9 | Drag two files from the Finder into the window, once out again and once to the end | `Drop` comes while they are over it, then that they are gone; at the end both paths |
| 10 | Drag the window by its title from one display to the other, slowly, and stop with half of it on each | It stays sharp on the display with the larger part, and never flickers |
| 11 | Pull at a corner in circles for ten seconds, also with `PROBE_GPU=1` | The content follows the edge. No black or stretched stripes |
| 12 | Log out while it runs | It doesn't keep the Mac from it |

On an iPhone and an iPad, after `mosaic_bundle` has made a project for Xcode: scrolling with momentum, the keyboard with a text field near the lower edge, turning the device, two apps next to each other on the iPad, going to another app and back, and VoiceOver.

## For others
- `crates/mosaic_c` has four tests that fail on this Mac on the shared branch alone (`f09562b`). Two of them look like mistakes that people would meet: `kernels_of_the_examples` gives C that Clang refuses (`List_Weight` where `List_int` is expected, `-Wincompatible-pointer-types`), and `only_what_changed_is_compiled_and_linked` compiles two files again when nothing has changed. The others are `commands_are_asked_what_they_are` and `small_programs` (line 41 of `golden/values.c`).
