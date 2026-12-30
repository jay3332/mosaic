# Benchmarks

Mosaic against other tools: pages against hand-written ones, Solid, Svelte, Vue, Preact and React, and programs with a window against SwiftUI, AppKit, GTK, Qt, Flutter, Electron, Tauri, Slint, egui and Iced.

**There are no numbers here yet.** These are still missing:

- Pages: 10 rounds on a computer that does nothing else.
- Programs with a window: 10 rounds on a computer that does nothing else, with a graphics card and a display.

## Repeat them

On Linux or macOS, with Node 22, Rust and Python:

```sh
git clone https://github.com/jay3332/mosaic
cd mosaic
node bench/run.mjs --list            # what can be measured here, what is missing, and how to get it
node bench/run.mjs --short --fetch   # a few minutes, after everything was built: does it work?
node bench/run.mjs --fetch           # everything, for several hours
```

Nothing is downloaded without `--fetch`, and `--list` says what that would be. The results are one file in `bench/results`, with the date, the versions, and of the computer only its system, its kind of processor, how many cores it has, and its graphics card if that was used. Then `node bench/page.mjs` writes this page.

## How to read them

- Each computer has a part of its own. Don't compare numbers of two of them.
- Every number that was taken more than once has its spread beside it. If two spreads touch, nobody knows who is faster. Sizes are the same each time.
- Only full runs are here, with 10 rounds, on a computer that did nothing else. Those on computers that are shared with others, such as GitHub's, only show that the command works.
- Every page and every program is used before it is measured. One that does something wrong isn't timed.
- How each number is taken: [pages](web/README.md#what-is-measured), [programs with a window](native/README.md), [large projects](large/README.md#what-is-measured).
