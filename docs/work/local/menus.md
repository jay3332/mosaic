# Menus and settings

Status: working
Updated: 2026-12-30 04:01 UTC
Paths: std/ui/overlays.mos, std/core/services.mos (window.menu_choice), crates/mosaic_shell/src/menus.rs, crates/mosaic_shell/src/apple/macos/menu.rs, crates/mosaic_rt/src/front/desktop.rs, crates/mosaic_preview/src/window.rs, docs/design/menus.md

Steps 1 and 2 of [menus](../../design/menus.md): `MenuBar(menus: [BarMenu("File", [create])], settings: choose)`.

It stands on `local/all-together` (44a420265) and `joined`, which had no conflicts. Two things were needed so that they compile together: `Rest` in JSON for machine code without C, which refuses it, and `required-features` of the test `bodies` in `mosaic_interp`.

## What is there

- **Everywhere but on macOS** a row of menus: with the pointer, which goes from one open menu to the next, with the arrow keys, and with lines between groups and menus in menus. The keys of all commands are heard while the menus are closed.
- **On macOS** the bar of the system, in native programs and in `mosaic run`. `settings` is below *About*. The view of the window gets the keys of these menus before the bar does and gives them to the program, so a shortcut does the same as on other systems, also while a dialog is open.
- `window.menu_choice(menus)` waits for a choice. `none` means that there is no bar, and then the row is shown: in tests, and in a program that is a part of another one. `MOS_INTERFACE` is 54.

## How it was tested

- Four tests in `std/ui/overlays.mos` and one of `MenuEntry::read` in `mosaic_shell`. Light and dark pictures looked at.
- `mosaic_shell`, `mosaic_rt` and `mosaic_preview` compile for macOS. **Nobody has seen the bar on a Mac yet.**

## Open

- While a dialog is open, its commands can't be reached with their keys, but they can be chosen in the bar of macOS.
- *Edit* with *Cut*, *Copy* and *Paste* of the system, and the menus of an iPad: step 3. A window for settings: step 4.
- F10 and Alt, which open menu bars on Windows and Linux.
