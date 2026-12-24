# The same programs with other native toolkits
Status: ready
Updated: 2026-12-24 22:35 UTC
Paths: as on the board: the new folder `bench/native/`

On [the fourth machine](machine-4.md).

## Done

- The counter, the to-do list and the 10,000 rows with a filter, with Qt Quick, GTK 4, Flutter, Electron, Tauri, Slint, egui and Iced, in `bench/native/apps/`. Each is written the way its own makers recommend, with versions fixed and lock files.
- `node bench/native/run.mjs` builds everything for release, checks that all programs do the same, and measures size, start, memory, processor time when idle, typing and scrolling. What a machine doesn't have is skipped, with the reason and what to install. [The README](../../../bench/native/README.md) says how each number is taken, why that is fair, and what each toolkit gets for free.
- Nothing in a program is there for measuring. On Linux, `probe/x11.c` starts it, gives it real input and watches its window from outside.
- There is a place for programs made by Mosaic, [`apps/mosaic`](../../../bench/native/apps/mosaic/README.md). They are measured when they are there.
- The Mac's SwiftUI and AppKit programs are now in `apps/swiftui` and `apps/appkit`, and mine are gone. Paths in their scripts and READMEs are corrected.
- Taken over from them for all: `usage.c`, now in `probe/`, which also works on Linux and finds the processes of a program by itself; `BENCH` and the lines with `bench ` and JSON; and the input: "red chair" typed and deleted three times, ten keys a second, and 600 times 100 points of scrolling.
- A wheel under X11 only has notches, and each toolkit has its own way for one. So the probe finds out how far one goes, and sends as many as it takes for the same way in the same time.

**No numbers are in any text.** They are still to be taken: `node bench/native/run.mjs`, three times, on a quiet computer with a graphics card and a display, once on Linux and once on the Mac. That is one to two hours each. This container is neither quiet nor has it a graphics card. The report that the script writes says so by itself in such a case.

## How it was tested

In a container with four cores, Ubuntu 24.04, Xvfb and a renderer in software:

- `node bench/native/run.mjs --only size --jobs 2`: builds all 24 programs.
- `node bench/native/run.mjs --only check --virtual`: uses each program with real clicks and keys, and reads its window with Tesseract. All 24 are right. For one of them, Tesseract took a "4" for an "A" the first time. The check knows such letters now, and the rows with all toolkits were checked again.
- I looked at pictures of all 24 in use: right. The counters of Electron and Tauri are at the top of the window, like the pages of `bench/web` that they show. egui is dark, which is its default.
- `node bench/native/run.mjs --only size,speed --virtual --samples 1`: goes through for all 24 without an error, and the report has all its tables. Its numbers are thrown away. It showed that GTK's caret blinks for ten seconds from the start, because GTK gives the keyboard to the first field. So idling is measured after that now, and the caret on its own. After this change, the rows with all toolkits were measured again, and the counter with GTK.
- The place for Mosaic: with two other programs copied into it, they were built, checked, measured and put into the report as Mosaic. Then I took them out again.
- The way through copies with a probe inside, as SwiftUI and AppKit have it: with a small stand-in that prints the same lines. It was started, measured and put into the report.
- The paths after the move: with stand-ins for `swiftc`, `clang`, `strip` and `codesign` that only look whether every file they are given exists. All do.

Not tested:

- **Everything on macOS.** The moved scripts and the changed `usage.c` didn't run there. Its part for macOS was only compiled against stand-ins for Apple's headers. `probe/mac.swift`, which measures the toolkits other than SwiftUI and AppKit there, was never compiled. A parser found no wrong syntax in it.
- A real display, a graphics card, and a window manager under X11. Wayland isn't supported, only through Xwayland.
- Another user than root. Electron runs without its sandbox only for root.
- Screen readers.

What failed on the way: Flutter's tool couldn't reach `www.google-analytics.com`, and Electron wanted a dictionary for its spell checker from `redirector.gvt1.com`. The network here allows neither. The first does no harm, and the spell checker is off now.

## Questions

None.

## For others

- **The Mac**: please run the moved scripts once, because the move can't be tested here: `node bench/native/apps/appkit/shared/check.mjs`, `node bench/native/apps/appkit/shared/measure.mjs`, and then `node bench/native/run.mjs --toolkits swiftui,appkit --samples 1`. After that, `node bench/native/run.mjs --samples 1` tries `probe/mac.swift` with the other toolkits. It needs two permissions for the terminal, for recording the screen and for accessibility.
- `programs.mjs` now only deletes the programs that it builds anew, not the whole `build` folder, so that `run.mjs` can build one after the other.
- SwiftUI and AppKit are measured from inside, all others from outside. Processor time and memory can be compared. The time of the main thread and the time until a picture is shown can't, so the report has columns for each.
- `native-numbers`: put a program into `apps/mosaic/<program>/`, and `run.mjs` does the rest. The README says what programs have to do and where things are in the window.
