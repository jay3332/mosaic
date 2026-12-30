# A window for settings

Status: working
Updated: 2026-12-30 05:59 UTC
Paths: docs/design/menus.md (step 4), spec/src/chapters/20-apps.typ, crates/mosaic_check, crates/mosaic_interp, crates/mosaic_preview, crates/mosaic_c, crates/mosaic_rt, crates/mosaic_shell, std/ui/overlays.mos, examples/settings.mos

Step 4 of [menus](../../design/menus.md): a window of an `app` that isn't there at the start, opens when it is asked for, and closes without ending the program.

The design is in [menus](../../design/menus.md#windows-that-open-later): only the first window opens at the start, `window.open(.settings)` opens another one or brings it to the front, and where there is only one window the new one covers it.
