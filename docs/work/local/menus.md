# Menus and settings

Status: stopped
Updated: 2026-12-30 06:48 UTC
Paths: std/ui/overlays.mos, std/core/services.mos (window.menu_choice), crates/mosaic_shell/src/menus.rs, crates/mosaic_shell/src/apple/macos/menu.rs, crates/mosaic_rt/src/front/desktop.rs, crates/mosaic_preview/src/window.rs, docs/design/menus.md

## Where it stopped, 2026-12-30 06:48 UTC

Steps 1 to 3 are done, and step 4 is on `local/settings-window`. A real Mac chose the commands of *Edit* in a test. The menus on an iPad (`testMenus`) weren't seen to pass yet: run 52692974779, job iPad simulator.

Whoever goes on: read [the handover](https://github.com/jay3332/mosaic/blob/local/menus/docs/work/local/handover.md) first.

Steps 1 to 3 of [menus](../../design/menus.md): `MenuBar(menus: [BarMenu("File", [create])], settings: choose)`.

It stands on `local/all-together` (44a420265) and `joined`, which had no conflicts. Two things were needed so that they compile together: `Rest` in JSON for machine code without C, which refuses it, and `required-features` of the test `bodies` in `mosaic_interp`.

## What is there

- **Everywhere but on macOS** a row of menus: with the pointer, which goes from one open menu to the next, with the arrow keys, and with lines between groups and menus in menus. The keys of all commands are heard while the menus are closed.
- **On macOS** the bar of the system, in native programs and in `mosaic run`. `settings` is below *About*. The view of the window gets the keys of these menus before the bar does and gives them to the program, so a shortcut does the same as on other systems, also while a dialog is open.
- **Edit on macOS** in every program: *Undo*, *Redo*, *Cut*, *Copy*, *Paste* and *Select All*, at the beginning of a menu "Edit" if the program has one. They do what the keys do. A command of the program with the same keys takes the place of one of them. A test on a real Mac chooses them.
- **On an iPad** the system shows the menus besides the row, while Command is held and on newer ones in a bar (`mosaic_shell/src/apple/ios/menu.rs`).
- `window.menu_choice(menus)` waits for a choice. `none` means that there is no bar, and then the row is shown: in tests, and in a program that is a part of another one. `MOS_INTERFACE` is 56.

## How it was tested

- Four tests in `std/ui/overlays.mos` and one of `MenuEntry::read` in `mosaic_shell`. Light and dark pictures looked at.
- `mosaic_shell`, `mosaic_rt` and `mosaic_preview` compile for macOS. **Nobody has seen the bar on a Mac yet.**

## Open

- While a dialog is open, its commands can't be reached with their keys, but they can be chosen in the bar of macOS.
- A window for settings: step 4, on `local/settings-window`.
- F10 and Alt, which open menu bars on Windows and Linux.
