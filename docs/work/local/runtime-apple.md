# The runtime on macOS and iOS
Status: ready
Updated: 2026-12-24 23:23 UTC
Paths: as on the board

## Done
The library is made for Macs with both processors and for the simulator, and the examples of the core are linked with it. On macOS they run. What was wrong:

- **Messages of programs that aren't installed never appeared on a Mac.** The script for them had `words` as a name, which AppleScript doesn't allow. A test compiles the script now, without showing anything.
- **Fonts of the system are mapped** (`crates/mosaic_rt/src/fonts.rs`), on all systems. Only what is really in a folder of the system, also when a link leads there: `/System/Library`, `/usr/share`, the stores of Nix and Guix, `/system` and others on Android, the folder of Windows. All other fonts are read as before.
- A text that is sent with HTTP without a `Content-Type` was called a form. It is `text/plain;charset=UTF-8` now, as in browsers. See question 2.
- A job of CI runs the tests of the runtime on macOS.

Memory at most of `hello.c` in a window, with another text, before and now. The pictures have the same pixels:

| Text | Read | Mapped |
| --- | --- | --- |
| Latin | 45.7 MB | 37.2 MB |
| with two Chinese characters | 107.4 MB | 37.9 MB |
| with an emoji | 234.4 MB | 37.5 MB |
| Chinese, Korean and an emoji | 351.7 MB | 37.8 MB |

### Size, start and memory

| | Target | `desktop,accessibility` | and `gpu` |
| --- | --- | --- | --- |
| `hello.c`, stripped | 1.5 MB | 1.05 MB | 1.14 MB |
| memory at most | 14 MB | 37.3 MB | 57.4 MB |
| from the start to the end after the first picture, fastest of 11 | 50 ms | 200 ms | 220 ms |

**No program with a window can reach the last two targets on this Mac.** The smallest one, in Objective-C with an empty window, takes 20.0 MB and 280 ms, and 739 million instructions; `hello.c` takes 701 million. In samples of the start, 6% are in code of Mosaic. The computer had other work, so the times are only good for comparing.

The 17 MB that are Mosaic's are two pictures of the window with 9.8 MB each (960 × 640 with 2 pixels per point). The library paints one in the order red, green, blue, and copies it into the one that the display shows, which has blue first. If the painter could write into that one, a window would need half as much, on Windows and Linux too. That is a change of `mosaic_paint` and `mosaic_shell`, so it is only proposed.

## How it was tested
- `cargo test -p mosaic_rt --features test-host`: all pass on the Mac, with the same scripts and trees as on Linux.
- `tests/c/services.c` in a real window, against a server on the same computer: files, storage, HTTP with a header, a redirection, an error, a limit of time and nobody there, clipboard, sharing, choosing files, addresses, title. The clipboard was a private one, and what would have opened a browser or shown a message was only written down.
- `todo.c`, alone and in a signed `.app` of `mosaic_bundle`: light and dark while it runs, closing with the button, quitting from the menu.
- Clippy for macOS, iOS, Windows and Linux.

**iOS is linked, and still hasn't run.** `todo.c` with `gpu` is linked for the simulator without a warning, 2.6 MB before anything is stripped. But a new device with iOS 26.5 never got past its first start here, and one with 26.3 started and then didn't install the app within 45 seconds, both while the computer had much to do. No program got as far as starting, so this says nothing about ours.

Also not tested: whether a message is really seen, in an `.app` too, because macOS asks the user for permission; VoiceOver and input methods, which are on the list for Jay in `real-windows`; mapped fonts on Windows and Android, which only compile here; a Mac with an Intel processor (`hello.c` runs with Rosetta).

## Questions
1. **In the dark, every program has a white window**, on all systems: light text on white. `color.surface` is "the background of a window" in `std/ui/theme.mos`, and the interpreter gives it to `Scene::set_backdrop`. The native library can't, because nothing in `mosaic.h` says which token that is. To see it: `MOSAIC_DARK=1 MOSAIC_PICTURE=a.png` with `todo.c`. Proposal: `mos_app` gets `uint16_t surface_token`, with 0xFFFF for none, and the library calls `set_backdrop` with the value whenever the theme of the window changes. The same for `motion.settle`, which the interpreter also gives to the scene. Shall I do it, or the cloud, which writes the generator? I haven't touched the contract.
2. Which `Content-Type` has a text without one? Browsers say `text/plain;charset=UTF-8`. Linux says nothing, on purpose. Apple's systems can't say nothing. I propose what browsers say, everywhere.

## For others
Nothing.
