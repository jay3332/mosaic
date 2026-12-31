# The window in front

Status: working
Updated: 2026-12-31 00:50 UTC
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
- On `ddc966307`, the test of keys in the scene passed in run 52846813113 and the one for `mosaic run` in 52848409350. Both runs failed only at tests of others. The tests of the library for iOS passed in run 52847972113.
- Xcode, in *Guide into apple* of run 52857930742 on `c397ffbae`: a project with a library from before builds and runs with the new framework in its place, without its file. Embedded, the file is in the app, for the simulator and for devices.

- The part `apple` passed on `3889d4cea` (run 52869510330), with `front_window.py`: keys pressed in the finished program do what the rule says, and none is heard twice.
- The part `phones` on the same commit (run 52870593499): the tests passed on Android 7, 15 and 16, and none of the probe's own crashes or hangs is in the log. `refused.py` failed, by its own mistake.

## Not confirmed

- **Android without the permission.** In run 52870593499 somebody said no to the microphone, and the program went on and asked for the camera. The test waited for a text that this question covers. It now waits for the question, and hasn't run again. So the answer for the camera and the second start, where the system says no by itself, are open.
- *Guide into android* failed in run 52857930742: a dialog about the emulator's own launcher was in front. The app below had started and drawn, and the log has no crash of it. `emulator.sh` now turns such dialogs off while the phone starts, and the tests look in the log whether their own program crashed or didn't answer. A new run waits.

## Questions

None.

## For others

- Whoever has an `.xcframework` from before in a project has to choose *Embed & Sign* once, so that the app has the file. The guide says it.
