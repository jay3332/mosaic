# A window for small devices, and what they need

Status: working
Updated: 2026-12-29 21:33 UTC
Paths: crates/mosaic_c/device/, crates/mosaic_c/src/whole/device.rs, crates/mosaic_tools/src/build/device/, crates/mosaic_preview/src/device.rs, crates/mosaic_cli/src/commands/run.rs

By the eighth machine, on `local/device-run`, from `local/joined`. It goes on from [device.md](device.md). The three parts, in this order: a window, the count of memory, and what examples miss most.

## Done

### 1. `mosaic run --target device`

- A window with the display of a device, `--size 320x240` unless somebody says otherwise. The C is that of the board and of `mosaic render --target device`. A window that is made larger shows larger, whole pixels.
- The mouse is the finger. Tab, Shift+Tab, Enter, Escape, Backspace, the arrows and letters are the keys of a board.
- A file that changes builds the program again, and it begins anew. A mistake is told in the terminal, and the program before goes on. If nothing differs on the device, the program isn't touched. After a program has stopped, a press starts it again.
- **Keys on the device.** `board_touch` has a `key`, and `board.h` names those that aren't characters. The focus goes through everything that can be pressed, in the order of the tree, and what is out of sight is scrolled in. It has the ring of the library, `focused` and `focus_visible` hold, also for views around it, and a modal layer takes the focus and gives it back. Letters go to the end of a text field, which has a cursor.
- Two mistakes of the runtime for chips were found with it. A text of the same length as the one before wasn't noticed, so the text of a field could stay the old one: `mos_str_same` is only the slow half of `mos_str_eq`. And shadows that a program computes were left out.

## Decisions to look at

- **The window is a small one of its own** on `mosaic_shell` (`mosaic_preview/src/device.rs`), and not the one that `mosaic run` has for other programs: that one shows a scene, and a device has no scene that anything else could read. So there is no overlay for mistakes, and `mosaic tree`, `try` and other live tools can't look into it. State doesn't stay when a file changes.
- **The program is a process of its own**, which gets the time, touches and keys through its standard input and gives back the lines that it paints ("live" in `device/computer/board.c`). The clock is that of whoever started it, so tests need no real time, and a program that hangs doesn't take the window with it.
- **Keys are in `board.h`**, though a board with only a finger never sends them. They cost about 600 bytes of flash.
- Settings that a device doesn't have, such as `--dark`, `--locale` or `--hidden`, are refused and not ignored.
- Two expected pictures of `settings` have changed: a touched text field shows its cursor now.

## Checked

- Four tests in `mosaic_preview` without a window: a press, a change of the file, a mistake in it, a program that ends, keys, whole pixels.
- Tests in `mosaic_tools`: `counter.mos` and `settings.mos` with keys look as in the normal painter, also the dialog; typing; what is out of sight.
- `mosaic run --target device` itself, once, against a Wayland server that shows nothing: the window came, a press and a letter each painted something new, a mistake was told, and two changes were loaded.
- `device/run.py` on all four chips: `good`.

Not tried: a window on a real screen, macOS and Windows.

## Differences from other systems

- Tab into a text field doesn't select its text, because nothing can be selected on a device. The cursor is always at the end, and Delete does nothing.
- Tab goes to every control, also inside of groups that have one stop elsewhere.
- The wheel does nothing in the window. A finger drags.

## Open

- The count of memory: `mosaic build --target device` should say how much RAM a program needs, and what of it was measured.
- `random`, texts of numbers and dates, clear names of functions in errors, one error only for `album.mos`, and a note for unsupported properties under hover or press.
- The rest of "Open" in [device.md](device.md).
