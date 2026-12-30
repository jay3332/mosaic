# The keyboard in the menu bar

Status: working
Updated: 2026-12-30 07:54 UTC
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
- At 320 px and with large text, titles were cut off. They go on in a second row.
- Assistive technology didn't hear that a title opens a menu (`HasPopup`, `aria-haspopup`), nor its key.
- `focus.back()` gave the keyboard to a field that somebody had left with a press beside it. Now nothing has it, as before. This is in the scene, on pages and in the specification.

## How it was tested

- Tests are written for all of it but the bar of an iPad: in `std/ui/overlays.mos`, `mosaic_scene` (`tests/input/menu_bar.rs`), `mosaic_rt`, `mosaic_shell` (one on a real Mac) and `mosaic_js`.

## Not confirmed

## Questions

None.

## For others

- A `Menu` or `MenuButton` that is opened with a key has the keyboard itself and marks no entry until the first arrow key. The ARIA practices mark the first one. It is left as it is, because it would change all menus.
- Entries of menus and titles are 32 and 28 px high for fingers too. `mosaic render --touch` asks for 44 px.
