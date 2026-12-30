# A window for settings

Status: working
Updated: 2026-12-30 07:41 UTC
Paths: docs/design/menus.md (step 4), docs/guide/12-screens.md, spec/src/chapters/20-apps.typ, crates/mosaic_check, crates/mosaic_interp, crates/mosaic_preview, crates/mosaic_c, crates/mosaic_rt, crates/mosaic_tools, std/core/services.mos, std/ui/overlays.mos, examples/pomodoro.mos

Step 4 of [menus](../../design/menus.md#windows-that-open-later): a window of an `app` that isn't there at the start, opens when it is asked for, and closes without ending the program. `local/six-together` is in here. `MOS_INTERFACE` is 58.

## Done

- **`window.open(.settings)`** opens `window Settings { … }` of the `app`, or brings it to the front. Only the first window opens at the start. The checker knows the names: `window.unknown` for one that isn't there, and the warning `window.unopened` for one that nobody opens.
- **Where there is one window**, on pages, phones, terminals, devices and in tests, it covers the first one, as a dialog with its title and a cross.
- **The timer** (`examples/pomodoro.mos`) has a window for its settings.
- **The guide**: [*The menu bar and settings* and *Several windows*](../../guide/12-screens.md#the-menu-bar-and-settings).
- **`mosaic render`, `tree`, `why` and `audit`** look at all windows. `try` opens them as a phone does.

### Changed in the design while finishing it

- `AppWindow.number()` is gone. Nothing needed the number, and nobody could say what it is good for.
- `window.open("https://…")` names `window.open_url`, because `window.open` means that in JavaScript.
- On macOS a window without menus keeps those of the first window in the bar. Before, *File* and *Settings…* went away as soon as the settings were open.
- The part of `WindowCover` that listened to Back on Android is gone. Back is Escape there, which closes a layer already.
- `mosaic run file.mos:Component` says that a component alone has no other windows, when it asks for one.
- `mosaic render`, `tree`, `why` and `audit` show each window in the size that the `app` gives it. Before, all had that of the first one.
- `WindowCover` and `window_covers`, which only the library needs, have no page in `mosaic docs` any more.
- The skill has the paragraph too. Only its copy in `editors/agents` had it, and a run of `make.py` took it away there.

## How it was tested

## Not confirmed

## Questions

## For others
