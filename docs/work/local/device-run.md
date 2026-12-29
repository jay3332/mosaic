# A window for small devices, and what they need

Status: done
Updated: 2026-12-29 22:17 UTC
Paths: crates/mosaic_c/device/, crates/mosaic_c/src/whole/device.rs, crates/mosaic_tools/src/build/device/, crates/mosaic_preview/src/device.rs, crates/mosaic_cli/src/commands/run.rs

By the eighth machine, on `local/device-run`, from `local/joined`. It goes on from [device.md](device.md). The three parts, in this order: a window, the count of memory, and what examples miss most.

## Done

### 1. `mosaic run --target device`

- A window with the display of a device, `--size 320x240` unless somebody says otherwise. The C is that of the board and of `mosaic render --target device`. A window that is made larger shows larger, whole pixels.
- The mouse is the finger. Tab, Shift+Tab, Enter, Escape, Backspace, the arrows and letters are the keys of a board.
- A file that changes builds the program again, and it begins anew. A mistake is told in the terminal, and the program before goes on. If nothing differs on the device, the program isn't touched. After a program has stopped, a press starts it again.
- **Keys on the device.** `board_touch` has a `key`, and `board.h` names those that aren't characters. The focus goes through everything that can be pressed, in the order of the tree, and what is out of sight is scrolled in. It has the ring of the library, `focused` and `focus_visible` hold, also for views around it, and a modal layer takes the focus and gives it back. Letters go to the end of a text field, which has a cursor.
- Three mistakes of the runtime for chips were found with it. A text of the same length as the one before wasn't noticed, so the text of a field could stay the old one: `mos_str_same` is only the slow half of `mos_str_eq`. Shadows that a program computes were left out. And what holds the whole display was a `Box` and not a `Column`, so an outermost view that doesn't fill the window, such as a `Row`, was as high as the display.

### 2. The count of memory

`mosaic build --target device` ends with `Memory: about 20.0 kB at least`, and says what it is made of:

| Part | How it is known | `counter` | `settings` |
| --- | --- | --- | --- |
| Lines that are painted at a time | From `board.h`: 320 x 16 pixels | 10.2 kB | 10.2 kB |
| Heap when the program waits for the first touch | Counted in the played program on this computer, as `heap.c` counts | 5.2 kB | 49.4 kB |
| Stack and fixed data | Not measured: what `counter` has on a chip | 4.6 kB | 4.6 kB |
| **All of it** | | **20.0 kB** | **64.2 kB** |
| The same in QEMU on a Cortex-M4F | Lines, heap at that time, data, and the stack of the whole run | 20.0 kB | 61.6 kB |

With `--json` this is `memory`. Without a C compiler, or if the program doesn't come to rest, the files are written all the same, and a note says why nothing is known.

### 3. What examples miss most

- `random`, in `system.c`. A board that has something nobody can predict says so with `mcu_random`, which is new in `board.h`. Without that, only the time at which a number is asked for makes a difference, and a note of `mosaic build` says so. `todo.mos` builds with it.
- `.text()` of numbers, percentages, dates, times, moments, days of the week and months, in a new file, `texts.c`. It reads the tables of languages that the compiler puts into every program that needs them, so all languages and their regions are right and not only English. They need no other data, and only what a program uses gets into its flash.
- Errors have the name that the program writes: `.compact()` and not `compact_text`, `http.get` and not `http.send`. `album.mos` has one error, because a service that only offers a function doesn't ask for it.
- A note names the properties that a device leaves out while something is pressed, has the focus and so on. They are no error, because the program works without them.

## Decisions to look at

- **The window is a small one of its own** on `mosaic_shell` (`mosaic_preview/src/device.rs`), and not the one that `mosaic run` has for other programs: that one shows a scene, and a device has no scene that anything else could read. So there is no overlay for mistakes, and `mosaic tree`, `try` and other live tools can't look into it. State doesn't stay when a file changes.
- **The program is a process of its own**, which gets the time, touches and keys through its standard input and gives back the lines that it paints ("live" in `device/computer/board.c`). The clock is that of whoever started it, so tests need no real time, and a program that hangs doesn't take the window with it.
- **Keys are in `board.h`**, though a board with only a finger never sends them. They cost about 600 bytes of flash.
- Settings that a device doesn't have, such as `--dark`, `--locale` or `--hidden`, are refused and not ignored.
- Two expected pictures of `settings` have changed: a touched text field shows its cursor now.
- **Building runs the program** now, on this computer and for a moment, with nothing around it that it could change: a device has no files and no network. Compiling it takes about a second the first time.
- "At least" and "about", because pointers of this computer are twice as large as those of a chip, and because a dialog that opens later needs more: 49.0 kB of heap for `settings` instead of 42.3.

## Checked

- Four tests in `mosaic_preview` without a window: a press, a change of the file, a mistake in it, a program that ends, keys, whole pixels.
- Tests in `mosaic_tools`: `counter.mos` and `settings.mos` with keys look as in the normal painter, also the dialog; typing; what is out of sight.
- `mosaic run --target device` itself, once, against a Wayland server that shows nothing: the window came, a press and a letter each painted something new, a mistake was told, and two changes were loaded.
- `device/run.py` on all four chips: `good`.
- Texts of numbers, dates and times in six languages, two of them of a region, look like the same texts written out, as `mosaic_locale` gives them.
- The heap that is counted here is 2% more than what QEMU had on a chip for `counter`, and 17% more for `settings`. A test allows up to a half more, and never less.
- `cargo check --workspace --tests`, and all of the tests here, after merging `local/joined`.

Not tried: a window on a real screen, macOS and Windows, and a real board. `texts.c` and `random` were compiled for the four chips but ran only on this computer, because neither example in QEMU uses them.

## Differences from other systems

- Tab into a text field doesn't select its text, because nothing can be selected on a device. The cursor is always at the end, and Delete does nothing.
- Tab goes to every control, also inside of groups that have one stop elsewhere.
- The wheel does nothing in the window. A finger drags.

## Open

- The memory of a program worked out from its source, names of lists that can grow without end, and `max_memory`: the rest of step 5 in reach.md.
- Prices, short numbers, units, durations, lists, "3 days ago", and dates or times from one to another. They are errors with their names.
- `next_turn`, which an app with several routes needs, is an error with a name that nobody writes.
- The rest of "Open" in [device.md](device.md).
