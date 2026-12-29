# The target `device`

Status: ready
Updated: 2026-12-29 17:49 UTC
Paths: `crates/mosaic_c/device/`, `crates/mosaic_c/src/driver/device.rs`, `crates/mosaic_c/src/whole/device.rs`, `crates/mosaic_tools/src/build/device/`, `crates/mosaic_cli/src/commands/render.rs`

Step 2 of "Microcontrollers" in [reach.md](../../design/reach.md). Step 1 is in [microcontroller.md](microcontroller.md).

## Done

- **`mosaic build --target device`** writes the files for the project of a board: `program/` (the program, its letters and icons), `device/` (the
  runtime for chips, with `board.h`, which says what a board brings and how to compile) and `core/`. The program begins with
  `mcu_run(width, height)`. It is made for size unless `--optimize` says otherwise.
- **`mosaic render --target device --size 320x240`** makes a picture without a board. It compiles the same files for this computer, with
  `device/computer/board.c` as the board, which takes the painted lines and gives touches and time. No window is opened.
- **Letters and icons** are drawn by the compiler, in the sizes and with the characters that it finds in the program. The study needed them by hand.
- **What a device can't do is an error with a place**, `program.unsupported`: `blur`, `backdrop_blur`, `rotate` and other properties, `draw` with `paint` or
  `pixel`, pictures, text with parts that look different, `http`, `files`, the clipboard, `extern`, a second window, `run` and `on stop`. Which functions are
  missing is read from the C of the runtime, so the list can't become wrong. When the library does it for the program, the place is where the program
  uses the library.
- **What is only less good is a note**, such as properties inside of the library's own views, storage that isn't kept, and text fields without a
  keyboard.

## Tested

- `crates/mosaic_tools/src/build/device/tests.rs` runs `counter.mos` (4 states) and `settings.mos` (5 states: scrolled, and with its dialog) on
  the played board and as `mosaic render` shows them, at 320 × 240 with the same touches, and compares all views and all pixels:

  | | Tolerance | Why |
  | --- | --- | --- |
  | Number, order and kind of views | none | The root is a `Box` on a device, whatever the program has |
  | Place and size from top to bottom | 1/64 px | What a device counts in |
  | Place and size from left to right | 0.5 px, at most 0.49 found | No kerning, and widths of letters in 1/64 px. 84 of the 109 views of `settings` are within 1/64 px |
  | Colors beside letters | 32 of 256, against the pixel or its neighbors left and right | 16 bits have steps of 8, also in edges and shadows. Largest found: 32 at an edge that stands half a pixel beside, 29 in the shadow of the dialog, 11 elsewhere |
  | Letters and icons | 20 pixels in a picture may be off by more than 64, against 2 neighbors on each side. At most 13 found | Letters begin at quarters of a pixel, and lack of kerning adds up in a line |

  The test fails when the device isn't touched, and when it scrolls one px less.
- Two more tests there and three of `mosaic_cli` are about errors with their lines, the files and the options.
- `run.py` says `good`: both programs in QEMU on a Cortex-M4F and as code for a Cortex-M0+. Its 11 expected pictures are new, because colors are now
  rounded to the nearest one that 16 bits have, and not cut off. No pixel changed by more than one step.
- By hand: all examples, apps and ports with `mosaic render --target device`. `counter`, `hello` and `settings` give a picture. Three can't be shown
  alone on any target (`checkout`, `invite_row`, `kernels`). All others give errors with places, and none fails in the C compiler or linker.

### All tests of the three crates

- `mosaic_tools`: 347 passed. `mosaic_cli`: 205 passed, 5 ignored. `mosaic_c`: its own 31 and `golden` passed.
- The rest of `mosaic_c` starts most of its programs with the address sanitizer, which gets no memory where this was made. These tests ran once
  more with compilers that leave out `-fsanitize`, one test at a time. So they compare results, and nothing has looked for mistakes with memory or
  for races. All passed but three, plus those that are ignored or need MinGW, a compiler for ARM Linux or a graphics card:
  - `blocks_of_the_library`: the block `carrying` isn't accepted by Clang 23, because `mos_found_drop` in `test.h` gets a `List_DropItem` for a
    `const mos_list *`. Nothing here touches that code. It wasn't run without this work.
  - `threads_share_values`: one program is there to show that the race sanitizer finds something, and there was none.
  - `functions_of_the_library`: `List.filled` with 135 million items ended with "out of memory" on one side of the comparison only, under a limit of
    4 GB. This is probably the limit, and wasn't followed further.
- `cargo fmt` is clean. Clippy has two warnings, both older: `tests/lent.rs` of `mosaic_c`, and the unused dependency `mosaic_tui` of `mosaic_tools`.

## Size

Linked with the board for QEMU, `-Os` and `-O2` for the painter, ARM GCC 15.2.1, with the letters that the compiler chose. Nothing of this has run on a chip.

| Flash | Cortex-M4F | Cortex-M0+ | Letters and icons in it |
| --- | --- | --- | --- |
| `counter` | 91 kB | 101 kB | 57 kB |
| `settings` | 252 kB | 264 kB | 133 kB |

The study had 50 kB and 192 kB on a Cortex-M4F, with letters chosen by hand. The compiler doesn't know that a number has only digits, for example.

## What looks different

- Kerning is missing. The title "Settings" is about 1 px wider at its end.
- `opacity` counts for each view and not for a group: the word on the disabled "Save" is fainter.
- Shadows are approximated, and gray areas can have a slight tint from 16 bits.
- Only the light theme is shown.

## Shared code that this touches

`device` is a new name in `TARGETS` of `mosaic_tools` and in `Target::parse` of `mosaic_c`, and `mosaic render` has a new option `--target`. `mosaic.h`,
`MOS_INTERFACE`, the checker and the library are as they were.

## Open

- An app can't name `device` in its `targets`, because the checker doesn't know it. `--target device` builds an app whatever its `targets` say.
- `--lib` with `device` is refused: the target always gives files for another project.
- Unsupported properties that only count while something is hovered or pressed are left out without a note.
- Names in errors are those of the runtime in some cases: `number_text` for `.text()` of a number, `http.send` for `http.get`. `album.mos` gets
  a second error at its component beside the right one.
- `random`, `oklch`, `stick_to_end`, `axis` and texts of numbers and dates are what the examples miss most.
- The played board needs GCC or Clang. With MSVC, `mosaic render --target device` says that it can't.
- The speed of a display, real boards, `max_memory` and `float32`. The window, `mosaic run --target device`, and a first count of the memory are built: see [device-run.md](device-run.md), which goes on from here.
- A run with the address and race sanitizers, in CI.
