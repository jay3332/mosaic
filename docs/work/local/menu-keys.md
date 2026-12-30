# The keyboard in the menu bar

Status: working: the command is built and tried, the tests in Rust and the code for macOS and iPads are not compiled yet
Updated: 2026-12-30 08:28 UTC
Paths: std/ui/overlays.mos, crates/mosaic_scene/src/input/menu_bar.rs, crates/mosaic_scene/src/input/focus.rs, crates/mosaic_rt/src/front, crates/mosaic_preview/src/window.rs, crates/mosaic_shell/src/menus.rs, crates/mosaic_shell/src/apple, crates/mosaic_js/runtime/src/focus.js, docs/design/menus.md

The open points of [menus](menus.md), and what using a `MenuBar` with only a keyboard, with large text and at 320 px showed. The rules, and what Windows, GTK, Qt and the ARIA practices do, are in [the design](../../design/menus.md#the-keyboard-in-the-row).

## Done

- **Behind a dialog**, the commands in the bar of macOS and on an iPad are grey, by the same question to the scene as for their keys (`hears_keys_at`). *Settings…* is too. The menu of the program, *Edit* and *Window* stay. A command of the program with keys such as ⌘Z does there what the system's *Undo* does, for the field in the dialog.
- **F10, or Alt alone**, leads to the first title and back to where the keyboard was, also to nothing. **Alt with a letter** opens the menu that begins with it. All that is in the scene, for native programs and `mosaic run` on Windows and Linux. Terminals have F10 and Alt with a letter, but don't hear Alt alone. Pages leave all of them to the browser. A program's own use of these keys comes first.

What else was found, and is repaired:

- A menu that was opened with a key had no entry marked. Now it begins at the first one, and with Up at the last one.
- Escape and Tab in a menu closed it, but could lead to the title of another menu.
- After a choice, the keyboard stayed at the title. It goes back to the field where somebody was typing.
- Right on an entry in a menu inside another did nothing. It leads to the next menu. Right also goes into an inner menu that the pointer has opened.
- A letter on a title did nothing. It opens the next menu that begins with it.
- A command that can't be chosen looked in every menu like one that can. It is pale now, as with `disabled: true`.
- At 320 px and with large text, titles had no room. They go on in a second row.
- Assistive technology didn't hear that a title opens a menu (`HasPopup`, `aria-haspopup`), nor its key.
- `focus.back()` gave the keyboard to a field that somebody had left with a press beside it. Now nothing has it, as before the press on the menu. This is in the scene, on pages and in the specification.

## How it was tested

- [Run 52709224683](https://github.com/jay3332/mosaic/actions/runs/52709224683) built the command for Linux at 7f72caa38. With it, in `mosaic try` at 320 px: F10, Escape, F10 twice, Alt+E, Escape twice, and F10 and Alt+F behind a dialog. Each went where the design says. The tests in `crates/mosaic_interp/tests/library/focus.mos` pass, and a page built with it has `aria-haspopup=menu` on titles.
- The 16 tests of the menus in `std/ui/overlays.mos` pass, run from a copy with an older command.
- Pictures looked at: 320 and 900 px, text in usual and double size, dark, and from right to left. `mosaic audit` found nothing, before the last changes.

## Not confirmed

- **The tests in Rust are written, but nobody has compiled or run them**: `mosaic_scene` (`tests/input/menu_bar.rs`, `tests/kit.rs`), `mosaic_rt` (`front/keys.rs`), `mosaic_interp` (`codec/tests.rs`), `mosaic_js` (`tests/pages.rs`) and `mosaic_shell` (`menus.rs`, `tests/macos.rs`).
- **The code for macOS and iPads isn't compiled.** That is all of *Behind a dialog*.
- Alt alone in a real window on Windows and Linux. `mosaic try` can't hold a key, so only tests that haven't run cover it.
- `focus.back()` on a page, in a browser, and what a screen reader says.

## Questions

None.

## For others

- A `Menu` or `MenuButton` that is opened with a key has the keyboard itself and marks no entry until the first arrow key. The ARIA practices mark the first one. It is left as it is, because it would change all menus.
- Entries of menus and titles are 32 and 28 px high for fingers too. `mosaic render --touch` asks for 44 px.
- **Merging with `local/settings-window`** has conflicts in `mosaic_preview/src/window.rs` and in `docs/design/menus.md` and `docs/guide/12-screens.md`. In `window.rs` both belong together: find the menus with its `own.or_else(…)`, then go on with `menus.map(|(_, number, menus)| …)` from here. `mosaic_rt` merges by itself in this way. In the documents both sides stay.
