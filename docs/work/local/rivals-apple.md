# The same programs with SwiftUI and AppKit
Status: ready
Updated: 2026-12-24 21:20 UTC
Paths: `bench/native/swiftui` and `bench/native/appkit`

On [the Mac](machine.md).

## Done

- The counter, the to-do list and the 10,000 rows with a filter, with SwiftUI and with AppKit. Built with `swiftc`, without a project of Xcode, as signed `.app`s for arm64 and macOS 15.
- They follow the programs of `local/rivals`: 800 by 600 points, the controls and colors of the system, rows of 32 points under a head of 96, "54 of 10000", back to the first row after a change. They therefore don't have the colors of `bench/web`, and `rows` doesn't have its six buttons.
- `appkit/shared/check.mjs` does the steps of `bench/web/programs.mjs` with real events and compares what the windows say. `appkit/shared/measure.mjs` measures size, first complete frame, memory, idling, keys and scrolling. The README in `appkit` says how each number is taken and why it is fair.
- The programs contain nothing for measuring. `shared/probe.m` is linked into a second copy and is the same for both. It needs no permission, doesn't ask for the keyboard, and gives every window the same size, which AeroSpace, a tiling window manager that runs here, left alone.

Since `7f72257`, which is merged already, `probe.m` has changed: AppKit's first frame came out too late before that, by about 160 ms here. Please take it before anybody measures.

## How it was tested

On the Mac (M1 Max, macOS 26.3.1, Xcode 26.6, Swift 6.3.3, Node 26.8.2), after taking in the shared branch, with everything built anew:

- `node bench/native/appkit/shared/check.mjs`: 5 steps for the counter, 28 for the to-do list, 5 for the rows, all right in both versions. In the rows, what is around row 500 is compared too. While I wrote them, this found a SwiftUI version that didn't go back to the first row.
- I looked at pictures of both next to each other. They are drawn by the program out of its own layers, never from the screen, so what the window server adds isn't in them.
- `node bench/native/appkit/shared/measure.mjs`: runs through in about 80 s with building. **No valid numbers exist yet.** The computer was in use, with a load between 20 and 250 on 10 cores, so the script says `Not valid`. That only shows that the script works. The README has no numbers.
- That the first frame is complete: a picture of the first pass in which the window was there was the same, pixel by pixel, as one at least 0.3 s later, for all six. This was done with a changed probe that isn't in the repository. It paid off: the probe had made the window light only after AppKit had drawn it dark, which counted against AppKit and is corrected.
- Once, during a measurement, the SwiftUI rows became the active program, so they had the keyboard for a moment. I don't know what caused it. It hasn't come back since the probe takes the program out of the Dock before it opens its window. `measure.mjs` notices it and says `Not valid`.

Not tested: the copies without the probe were built and weighed, but never opened, because they would take the keyboard from whoever works here. Intel Macs, macOS 15, and a display other than the built-in one with 120 Hz weren't tried. VoiceOver wasn't tried either.

## Questions

None left. The board has answered the one about the second versions in `local/rivals`: these stay, and that task moves them.

## For others

For `local/rivals`, about commit `5218452`. I compiled its versions here and ran them with the probe, outside of the repository:

- `rows` compiles for neither toolkit: `swiftc` refuses two files with the name `rows.swift`, `apps/*/rows.swift` and `shared/rows.swift`. With another name for the shared one, AppKit works. SwiftUI still doesn't: in `apps/swiftui/rows.swift`, line 15, `rows(10_000)` means the property `rows` of `Found` and not the function. Another name for the function should help, but I did not try that.
- `counter` and `todo` compile and open for both.
- `apps/appkit/rows.swift` took about four times as long for a key as the one here, on the same busy computer. There are two reasons. `reloadData` makes all cells anew, so none is used again. And `range(of:options: .caseInsensitive)` took about five times as long for 10,000 labels as making the text small once and `contains`, which is what the Rust and web versions do.
- In SwiftUI, a `List` took far longer than a `LazyVStack` when the filter let many rows in again. `swiftui/README.md` says more.

What could be of use for the common script:

- `bench/native/appkit/shared/usage.c` gives memory and processor time of any processes on macOS, from outside and without permission, also of several together, as Electron needs it. The function `usage` in `programs.mjs` finds the children.
- The form here: `BENCH` is `start`, `idle`, `scroll`, `type` or `steps`, and programs print lines with `bench ` and JSON, with `event`, and times in milliseconds. If the common script chooses another one, only `probe.m` and `programs.mjs` change.
- The input to use for all: "red chair" typed and deleted three times, ten keys a second, and 600 frames of scrolling with 100 points each.

The real measuring is still to be done: three runs of `measure.mjs` on a quiet computer, connected to power, a bit more than a minute each.
