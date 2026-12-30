# A window for settings

Status: ready
Updated: 2026-12-30 15:30 UTC
Paths: docs/design/menus.md (step 4), docs/guide/12-screens.md, spec/src/chapters/20-apps.typ, crates/mosaic_check, crates/mosaic_interp, crates/mosaic_preview, crates/mosaic_c, crates/mosaic_rt, crates/mosaic_tools, std/core/services.mos, std/ui/overlays.mos, examples/pomodoro.mos

Step 4 of [menus](../../design/menus.md#windows-that-open-later): a window of an `app` that isn't there at the start, opens when it is asked for, and closes without ending the program. `local/six-together` is in here.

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

By the tenth machine, on Linux with 16 threads, on `local/seven-together`: this branch, `local/sound`, `local/scene-lines` and the newest common state.

- **Compiled** with clippy for macOS, iOS, Android and Windows: `mosaic_rt` and `mosaic_shell`. The playground for WebAssembly too.
- **Windows of built programs**: `mosaic_rt --test fronts` (8) on a screen in memory, with the processor and with the card in software.
- **`more_windows.mos` and the timer** in the interpreter, on pages in Chromium and as native programs: `mosaic_interp`, `mosaic_js`, `mosaic_c` with `blocks_of_the_library` and `blocks_of_the_examples`.
- `mosaic_preview` (60), `mosaic_check` with its expected texts, `mosaic_tools` with `windows_that_nobody_has_opened_yet`, the tests of the page runtime with `field.js`, and `mosaic_cli` in a terminal.

**Repaired:**

1. **Every built program with a window ended at its start.** `has_windows` was noted before the program had begun, when nothing keeps it yet. It is noted right after that now.
2. In a terminal, the test of several windows still wanted the note that there is only the first one. It opens the other one now, which covers the first, and closes it with Escape.
3. Examples of `window.unopened` and of chapter 20 had two views at the root, or a component that wasn't there.
4. Tests that didn't know of the change: the timer keeps its settings in `storage`, and its fields ask what pressed them. The facts `window.width` and others look like codes of messages, since there are messages that begin with `window.`.

By the ninth machine, with the command of *Tool* [52706697803](https://github.com/jay3332/mosaic/actions/runs/52706697803) and the one before:

- The guide's new program, and `docs/guide/check.py` for chapters 10 and 12.
- `mosaic tree` shows the settings of both programs in their own size, and `mosaic audit` finds nothing that fails in either.
- `mosaic try` opened and closed the settings of both programs, and the focus went back to what had opened them. Pictures of the covering settings of the timer, 390 px wide, light and dark, were looked at.
- Three small pages that open no window have exactly as many bytes as before: 972, 5392 and 5358.

## Not confirmed

Nobody has opened a second window of a built program on any system. Nothing of this has run on macOS, Windows or a phone; there it is only compiled.

**To look at on a real Mac,** with the timer and the program of the guide, once with `mosaic run` and once built:

1. *Settings…* is in the menu with the name of the program, below *About*, with ⌘,. The menu and the keys both open the window. The timer has no `MenuBar`, so only its keys and its button do.
2. Asking again brings the window to the front, also from behind another program. There is never a second one.
3. While the settings are in front, *File* and *Settings…* stay in the bar, and a click on *New note* there reaches the first window.
4. ⌘W and the red button close only the settings, and the first window has the keyboard again. Closing the first window ends the program, also while the settings are open.
5. A change in the settings shows in the first window at once, and is there after a new start.

**Elsewhere:** nobody has opened a second window on Windows or on Linux with this, or closed one that covers with Back on an Android phone, or looked at the cross beside the clock of a phone. The note of `mosaic run file.mos:Component` hasn't been seen either.

## Questions

- On macOS, the keys of the first window's menus do nothing while the settings are in front, although the menus are there and can be clicked. The view swallows them (`performKeyEquivalent` in `macos/view.rs`). Proposal: give them to the bar when the menus belong to another window.
- `mosaic try file.mos:Component` shows nothing when a component alone calls `window.open`. Should it say so, or show the window?

## For others

- `MOS_INTERFACE` was planned as 58. The common state has 63 meanwhile, and so has this branch. `local/seven-together` has 65.
- `INSIDE` in `mosaic_check/src/library.rs` now also keeps names out of `mosaic docs`, so `tap_for` and the parts of `Regex` have no page either.
