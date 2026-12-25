# `mosaic build` for phones and other systems

Status: working
Updated: 2026-12-25 13:48 UTC
Paths: those of [`build-4`](build-4.md), which is in it, `crates/mosaic_rt/android` and `src/services`, `adjust_layout` in `crates/mosaic_scene/src/restyle.rs`

## Done
- **`mosaic build --target ios`** makes a project for Xcode with the program for devices and for the simulator, and with `--develop` only for the latter. `todo.app` for a device is 2.3 MB.
- **`mosaic build --target android`** makes an `.apk` and an `.aab` for `arm64-v8a` and `x86_64`, and with `--develop` an `.apk` for the processor of this computer. `INTERNET` is asked for when something in the program sends requests.
- Both are built without `--target` when the app names them and the tools are there. Otherwise a line says what was left out, and which command says what is missing.
- **Files that come with a program** are found on Android, where they stay in the package.
- **The content of a window lies beside what the system covers.** `todo` had its title under the clock of the iPhone. A browser does the same for pages, so it is the same on all targets now, and it's in the specification ([windows](../../../spec/src/chapters/20-apps.typ)). It follows the keyboard, so that what is at the bottom stays above it.
- A program for Android is linked as the library that Android loads, with the one name that Java calls and nothing else to be seen from outside.
- **Programs for other systems than its own**: a Mac or a Linux computer with MinGW makes `.exe` and `.msi`, and a Mac with Zig the program and the AppImage for Linux, both for `x86_64`. The first one takes a minute, because the parts of Mosaic in Rust are compiled for that system, and the next ones a second. On GitHub a Mac builds `counter` and `todo` for both, and a Windows and a Linux machine start them.
- **A job on GitHub** builds `todo` and `album`, starts them in an iPhone simulator and an Android emulator, and keeps a picture of each. Here: `python3 crates/mosaic_cli/tests/examples/phone.py ios`.

- **`mosaic run --target web` is a part of the new `run`**: `crates/mosaic_preview/src/browser.rs` tells what happens as the window does, also with `--json`, and `mosaic_tools::run::in_browser` makes the page. An app that is only made for the web runs there without `--target`.
- No test of `mosaic run` opens a window on macOS and Windows any more. Two did, and waited for somebody to close them.

## How it was tested
`todo` in the iPhone simulator, without its window, and in the emulator of Android 15 on GitHub: the title is below the clock, the content above the keyboard, and TalkBack finds the field, the button and the choice. `mosaic_scene` 503 of 503, with a new test for covered edges in both directions of writing.

## Questions
1. Should a game or a map be able to use all of the screen, below the clock too? Proposal: not now; later a property of the window.

## To go on
Nothing for phones. After it: state that a page keeps while it changes, and web components, which both need `mosaic_js`.

## For others
- `effects-4` has two finds from here: a picture that is written directly in a view isn't shown natively, and an SVG is blurred when it is shown larger than its own size.
- `rows-first`: its goal is met here, so I leave it alone. The scene needs 3.4 ms from the call to pixels for 1,000 rows with five views each, and 4.5 ms with two pixels in each px (goal: 5 ms). A whole program from `mosaic build` makes 1,000 rows with a circle and two texts, paints them, removes them and paints again in 4.3 ms together, with 69 million instructions.
- `whole`: `render::files_have_names_of_their_own` in `mosaic_cli` is red with the shared branch: the names have the size, `PersonRow-390x68-name-A-B`.
- `run.py` hung on Windows until the job was cancelled: `glass` took longer than its page got, and Python then waited for a pipe that Chromium kept open. Now it ends in three and a half minutes.
- **`glass` without a graphics card** blocks its page for two seconds on a quick computer, and for more than twenty on those of GitHub with three others beside it. `runPixels` needs 10 µs for each pixel of the glass, nearly all of it in `colorAt`, which makes closures and lists for each of the four neighbors. Whoever works in `mosaic_js/runtime/src/shader.js` can make it several times as fast with plain numbers.
- Small correction, a commit of its own: `Editors` in `CI` was red on the shared branch, because `typing.md` shows `on key(k) if …`, which belongs to a later step. The compiler doesn't read it either, so the test of the grammar leaves out designs of which only some steps are built.
