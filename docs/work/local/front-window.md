# The window in front

Status: working
Updated: 2026-12-30 21:14 UTC
Paths: `crates/mosaic_scene/src/input/command.rs`, `crates/mosaic_rt/src/front/desktop.rs`, `crates/mosaic_preview/src/preview.rs`, `crates/mosaic_shell/src/apple/macos/`, `crates/mosaic_bundle/src/macos/`, `crates/mosaic_cli/tests/examples/`, `std/ui/overlays.mos`

What [after the windows](after-windows.md) left open.

## Done

- **Keys in a settings window.** The window in front hears a key first, with all of its commands. What it doesn't use goes to the commands in the `MenuBar` of the first window, on macOS, Windows and Linux. Before, on macOS the menus of the first window took such a key from the settings, and on the others they never heard it. [The design](../../design/menus.md#who-hears-a-key) says what AppKit, MFC and GTK do, and the specification has the rule (*Keys in another window*).
  - The rule is in the scene, by the role `.menu_bar`. `mosaic run` and native programs ask the same two functions.
  - `Shell::set_menus` has no window any more: the bar of macOS leaves all keys of its menus to the program.
  - Where a window covers the first one (phones, pages, terminals, tests), nothing changes: it is a layer in front, and nothing behind it hears a key.
- **A library for iOS** has static frameworks in its `.xcframework`, as Apple describes them, each with a `PrivacyInfo.xcprivacy`. `35F9.1` is in it only if the library plays something. An app that leaves the framework at *Embed & Sign* doesn't have to say it itself.
- **Tests with two windows:** `keys_from_another_window_are_for_bars` in the scene, `keys_go_from_the_settings_to_the_menus` for `mosaic run`, and `front_window.py`, which presses keys in a finished program on a Mac. It is in the part `apple` of `shell.yml`.
- **Android without the permission:** `refused.py` chooses "Don't allow" for the microphone and the camera on an emulator, and starts the program once more when the system says no by itself. It is in the part `phones` of `shell.yml`.

## How it was tested

- The programs in the new tests have no problems in `mosaic check`, and do in `mosaic try` what they should where one window is enough.

## Not confirmed

- None of the new code is compiled, and no new test has run.
- Whether Xcode puts the file of the framework into an app is read in Apple's documentation. Nobody has built such an app in Xcode.

## Questions

- One run each of `try.yml` for `mosaic_scene mosaic_preview mosaic_bundle`, `part=apple` and `part=phones`.
- `embedded.py`, which links the new framework on a Mac, is only in `build.yml`.

## For others

- Whoever has an `.xcframework` from before in a project has to set *Embed & Sign* once. Without that it works, but the app doesn't have the file.
