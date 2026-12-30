# A window for settings

Status: stopped
Updated: 2026-12-30 06:48 UTC
Paths: docs/design/menus.md (step 4), spec/src/chapters/20-apps.typ, crates/mosaic_check, crates/mosaic_interp, crates/mosaic_preview, crates/mosaic_c, crates/mosaic_rt, crates/mosaic_shell, std/ui/overlays.mos, examples/settings.mos

## Where it stopped, 2026-12-30 06:48 UTC

Written and pushed: the design, the checker, the interpreter, the preview, native programs, devices, and the window of settings in the timer (`std` and `examples`). `MOS_INTERFACE` is 58 in the work so far; look at `mosaic.h` and `mosaic_rt/src/abi.rs`, which must have the same number.

The last commit was saved in the middle of a step: `more_windows.mos`, a test that the interpreter, pages and C should all run, and in `field.js` a repair so that a field keeps its role when its kind changes (a number field lost it on pages). **These tests were running and their result isn't known.** After that: a run of everything, macOS and Windows on GitHub, and the merge into `local/menus`.

Whoever goes on: read [the handover](https://github.com/jay3332/mosaic/blob/local/menus/docs/work/local/handover.md) first.

Step 4 of [menus](../../design/menus.md): a window of an `app` that isn't there at the start, opens when it is asked for, and closes without ending the program.

The design is in [menus](../../design/menus.md#windows-that-open-later): only the first window opens at the start, `window.open(.settings)` opens another one or brings it to the front, and where there is only one window the new one covers it.
