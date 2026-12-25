# `mosaic build` for phones

Status: working
Updated: 2026-12-25 12:08 UTC
Paths: those of [`build-4`](build-4.md), which is in it, `crates/mosaic_rt/android` and `src/services`, `adjust_layout` in `crates/mosaic_scene/src/restyle.rs`

## Done
- **`mosaic build --target ios`** makes a project for Xcode with the program for devices and for the simulator, and with `--develop` only for the latter. `todo.app` for a device is 2.3 MB.
- **`mosaic build --target android`** makes an `.apk` and an `.aab` for `arm64-v8a` and `x86_64`, and with `--develop` an `.apk` for the processor of this computer. `INTERNET` is asked for when something in the program sends requests.
- Both are built without `--target` when the app names them and the tools are there. Otherwise a line says what was left out, and which command says what is missing.
- **Files that come with a program** are found on Android, where they stay in the package.
- **The content of a window lies beside what the system covers.** `todo` had its title under the clock of the iPhone. A browser does the same for pages, so it is the same on all targets now, and it's in the specification ([windows](../../../spec/src/chapters/20-apps.typ)). It follows the keyboard, so that what is at the bottom stays above it.
- **A job on GitHub** builds `todo` and `album`, starts them in an iPhone simulator and an Android emulator, and keeps a picture of each. Here: `python3 crates/mosaic_cli/tests/examples/phone.py ios`.

## How it was tested
Here in the iPhone simulator, without its window. `mosaic_scene` 503 of 503, with a new test for covered edges in both directions of writing.

## Questions
1. Should a game or a map be able to use all of the screen, below the clock too? Proposal: not now; later a property of the window.

## To go on
- Android, as soon as the job says what is wrong there: this computer has no NDK.

## For others
- `effects-4` has two finds from here: a picture that is written directly in a view isn't shown natively, and an SVG is blurred when it is shown larger than its own size.
