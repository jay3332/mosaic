# Review of the native side of `local/services`

Status: ready
Updated: 2026-12-30 05:16 UTC
Paths: `crates/mosaic_c`, `crates/mosaic_rt`, `crates/mosaic_shell`, `crates/mosaic_speech`, `crates/mosaic_gamepad`, `crates/mosaic_secrets`, `crates/mosaic_bundle`

## Done

Read: the runtime in C and Rust, the shells, the three new crates and the packages, each for all systems. Repaired:

- **Would not have compiled or linked**
  - `mos_found` was a type of the location and one of the tests. The first is `mos_located` now.
  - `Uses` wasn't imported in `mosaic_tools/src/build/library.rs`, `Writer::f64` of the bus was missing in tests without `accessibility`, and `front/web.rs` had `Heard` twice and a parameter that hid the function `tap`.
  - `mos_page_spoken` wasn't exported from native programs in a page.
  - Windows: `places.rs` wanted the import library `ole32`, which nobody gives the linker of a native program. It takes both functions from `windows-sys` now, as everything else does.
  - macOS and iOS: a native program with `secrets` wasn't linked with `Security`.
- **Wrong while running**
  - Android: when a text was cancelled while the voice still started, the next one could find a voice that wasn't ready, and got `.no_voice`. Only one text at a time gets to the voice now.
  - iOS: after a click on a planned message had opened a scene, the next message with the same `id` was taken for the same click, and lost.
  - Windows: `rumble` with a time that is no number would have ended the thread for gamepads.
  - Windows: a message without `to` didn't say which one it is. If an installed program hears of a click only through its class, `ask` would have waited forever.

## How it was tested

Not at all: this is from reading, with the sources of `windows-sys`, `objc2` and `jni` beside it. The ids of the two events of `Geolocator` were computed and are right. `rustfmt` and the checks for double methods, for `abi.h` and for the interface find nothing.

## Questions

- **Windows, location:** Microsoft says that `RequestAccessAsync` has to be called on the thread of the window. We call it on one of our own, so that the window doesn't wait. If programs of the desktop don't get the question, it belongs on the main thread.
- **Linux, speech:** when a program ends because of an error, speech-dispatcher may read the text to its end. Only an ordinary end cancels it. Should a stop do so too?

## For others

- Every program for macOS and iOS names the framework `Security` now, also without `secrets`. AppKit and UIKit should load it anyway, but that wasn't measured.
- Every package for Android has the classes `Position` and `Gamepads` and the voice in `Services`, as it has `Notes`. The code runs only when it is asked for.
- That a program without these services doesn't get larger is still to be measured.

## Library, pages, interpreter and tools

Read: `std/`, the checker, the interpreter, pages, tools, `mosaic run`, the player, the guide and the specification. Nothing of it was compiled for this.
The five modules, `notifications` with its stand-in, their library tests and the guide's programs were tried with an older command, whose system functions were made up. Where a test needs the real ones, it is still open.

Repaired:

- `mosaic run` swallowed every `haptics.tap`: the platform that notes things for tools didn't pass it on. Tools show `tapped success` now, also `mosaic try`.
- A program that uses `std.gamepad` looked busy to `mosaic try`, because it always waits for a gamepad. It counts as listening now.
- Pages with `until` had grown by what only tests need. That has a part of its own, `TESTED`.
- `asked.mos` showed `Tea` twice, so two of its tests found two buttons.
- `TestSpeech(problem:)` is `TestSpeech(fails:)`, as for `TestStorage` and `TestSecrets`.
- `mosaic docs` finds `gamepad` and `secrets` by the words of others.
- A page doesn't hide what was given to `secrets.set`, because it never keeps one. The specification, the guide and the library say so now.
- Pages with `wheel` had grown by what only gestures need. That has a part of its own, `WHEEL`, and without it `onWheel` has the text that it had before. That was compared as text, without the spaces, and not measured.
- `TestLocation.is_followed` is `is_wanted`, because it is also true while `now()` waits.
- `Press` and `Reading` of `std.gamepad` are `PadPress` and `PadReading`. `Tap`, `Place` and `Precision` stay.
- `location.follow` is for a value that changes, and `gamepad.listen` for events. Both say so.

`notifications.ask` stays. No question of this section is open.
