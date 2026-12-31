# Do the goals for microcontrollers hold?

Status: ready
Updated: 2026-12-31 00:07 UTC
Paths: crates/mosaic_c/device, crates/mosaic_c/runtime/src/pools.h (one constant), crates/mosaic_c/README.md (one line), docs/design/reach.md (section 4)

By the eighth machine. Step 1 of "Microcontrollers" in [reach.md](../../design/reach.md#4-small-devices).

## Answer

**Flash and memory hold with much room. Painting holds, except for the frame that opens a dialog. Sending a whole picture over SPI doesn't hold.** Go on with steps 2 and 3, with the changes below.

| Goal, for the counter | Cortex-M4F | Cortex-M0+ | |
| --- | ---: | ---: | --- |
| 300 kB of flash | 49.7 kB | 60.9 kB | holds, a fifth of it |
| 64 kB of memory beside its lines | 9.6 kB | 9.6 kB | holds, a sixth of it |
| 16 ms to make a whole frame | 3.8 to 5.1 ms at 100 MHz | 4.7 to 6.1 ms at 133 MHz | holds (estimated from counted instructions) |
| 16 ms to send a whole frame | 30.7 ms by SPI with 40 MHz | the same | missed, 1.9 times as long |
| The same for a number that changed | 3.1 to 4.0 ms, and 4.1 ms to send | 3.8 to 5.0 ms, and 4.1 ms | holds |

`settings` has no goal of its own. It needs 192 kB of flash and 57 kB of memory beside its lines on a Cortex-M4F, so it would even stay within the goals of the counter.

## What was built

**The programs aren't written by hand, as the step said.** `mosaic.h` is all that a program asks of its runtime. So `crates/mosaic_c/device` is a second, small implementation of that header, and the C that the compiler writes today for `examples/counter.mos` and `examples/settings.mos` runs on it without a change. This says more about generated code than a copy by hand could.

| File | What it does |
| --- | --- |
| `scene.c` | nodes, styles with their conditions and tokens, events, the loop |
| `layout.c` | rows, columns, boxes, grids, flows, scrolls, layers, `layout` of the program, text with line breaks. In 1/64 px, without `float` |
| `paint.c` | round corners, borders, shadows, text, icons, clipping, in 16-bit color. Up to 4 changed areas, 16 lines at a time |
| `heap.c`, `system.c` | a heap in one block, and what a system would answer |
| `board.h` | what a board brings: the time, "these lines are ready", "wait for a touch", and how to stop |
| `qemu/` | the start of the chip, and a display and a finger for the test |
| `tools/assets.py` | draws letters and icons ahead of time, 4 bits for each pixel |
| `tools/counts.c` | a plugin for QEMU that counts instructions for each function |
| `run.py` | the test, and `--measure` for every number here |

## Measured

GCC 15.2.1 with `-Os` (`paint.c` with `-O2`), 320 × 240, 16 lines at a time.

### Flash, in bytes

| | counter, M4F | counter, M0+ | settings, M4F | settings, M0+ |
| --- | ---: | ---: | ---: | ---: |
| Program | 10,247 | 10,201 | 96,444 | 96,884 |
| Letters and icons | 8,567 | 8,559 | 46,230 | 46,222 |
| Core of today | 8,566 | 8,754 | 24,618 | 25,422 |
| Scene, layout, painting | 17,114 | 18,024 | 18,388 | 19,270 |
| C library, `double` | 4,245 | 14,358 | 4,827 | 16,998 |
| Board of the test | 984 | 962 | 1,080 | 1,058 |
| **All** | **49,723** | **60,858** | **191,587** | **205,854** |

- With `-O2` for everything, the counter has 60.7 kB and settings 247 kB on M4F, for 1 to 6 % fewer instructions.
- A Cortex-M3 needs 50.8 and 191.6 kB, a Cortex-M7 the same as M4F.
- The counter has only the letters that it shows: ten digits with 52 px, and those of "Less" and "More". Settings has all of ASCII in five fonts, about 8 kB each.

**Two days later**, with the same compiler, before and after limits such as `max_width: 50%` and `.hug` came to devices ([device-limits](device-limits.md)). The library and the generator had changed too, which is why the first row differs from the table above.

| | counter, M4F | counter, M7 | counter, M3 | counter, M0+ | settings, M4F | settings, M7 | settings, M3 | settings, M0+ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Before | 47,912 | 48,088 | 49,046 | 59,257 | 169,054 | 169,250 | 168,999 | 183,231 |
| After | 48,476 | 48,632 | 49,608 | 59,803 | 169,558 | 169,734 | 169,501 | 183,705 |

The counter has no such limit, and pays 1.2 % (0.9 % on M0+) for them. Memory is the same to the byte. The counter runs 0.7 to 1.7 % more instructions. In settings it is 5 to 6 % for the first picture. An early exit for views without a limit came after these numbers.

### Memory, in bytes, M4F

| | counter | settings |
| --- | ---: | ---: |
| Static | 2,922 | 4,997 |
| Heap at most, with the heads of blocks | 5,040 | 48,016 (41,248 before the dialog) |
| Stack at most | 1,664 | 3,792 |
| **Beside the lines** | **9,626** | **56,805** |
| Lines | 10,240 | 10,240 |

- 4 lines at a time need 2.5 kB in place of 10 kB, for 15 % more instructions in the first frame of the counter and 22 % more when settings scrolls. 40 lines save 2 to 4 %.
- About 26 kB of the heap of settings are 123 nodes of 212 bytes. That can become less: most nodes use few of the fields.

### Time

| Whole frame, or what changed | Pixels | Instructions, M4F | M0+ | STM32F411, M4F 100 MHz | STM32F429, M4F 180 MHz | STM32H743, M7 480 MHz | STM32F103, M3 72 MHz | RP2040, M0+ 133 MHz | SPI 40 MHz | SPI 62.5 MHz |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| counter: start and first frame | 76,800 | 314,602 | 437,541 | 3.8–5.1 | 2.1–2.8 | 0.5–1.1 | 5.3–7.1 | 4.7–6.1 | 30.7 | 19.7 |
| counter: a button is pressed | 3,999 | 79,177 | 117,168 | 1.0–1.3 | 0.5–0.7 | 0.1–0.3 | 1.4–1.9 | 1.3–1.7 | 1.6 | 1.0 |
| counter: the number changes | 10,266 | 253,615 | 357,575 | 3.1–4.0 | 1.7–2.2 | 0.4–0.9 | 4.3–5.7 | 3.8–5.0 | 4.1 | 2.6 |
| settings: start and first frame | 76,800 | 1,146,159 | 1,781,997 | 14.8–21.0 | 8.2–11.7 | 1.9–4.4 | 21.2–30.0 | 19.9–25.9 | 30.7 | 19.7 |
| settings: scrolled (the slowest of three) | 76,800 | 737,477 | 992,321 | 8.8–11.5 | 4.9–6.4 | 1.1–2.4 | 12.1–15.9 | 10.5–13.6 | 30.7 | 19.7 |
| settings: a choice, everything moves | 76,800 | 882,138 | 1,208,599 | 10.8–14.6 | 6.0–8.1 | 1.4–3.1 | 15.2–20.5 | 13.1–17.0 | 30.7 | 19.7 |
| settings: a dialog opens | 83,637 | 5,209,558 | 7,358,309 | 61.6–78.5 | 34.2–43.6 | 7.7–16.4 | 85.6–109.1 | 71.9–93.4 | 33.5 | 21.4 |

Times are in ms. The dialog dims everything behind it and has a large soft shadow, and both mix colors for every pixel. It is one frame. What changes in it afterwards is small again.

## How it was measured

- **Flash** is from the map of the linker, by the file that each piece comes from.
- **Memory**: the heap counts itself, and the stack is filled with a pattern before the start.
- **Instructions are counted, not estimated.** The plugin counts what runs between two touches, without what the test itself does: saving pictures and copying lines to the display. As a check, the same steps ran with `-icount shift=0` and the SysTick timer of the chip. Both differ by less than 0.1 %.
- **Cycles and ms are estimates.** QEMU doesn't know cycles. The plugin also counts words that are loaded and stored, jumps that are taken, and divisions.
  - M3 and M4: from *instructions + ½ load + 1 for a jump + 4 for a division* to *instructions + 1 for a load + ½ for a store + 3 for a jump + 12 for a division*.
  - M7: the same, and the lower end times 0.6, because it can begin two instructions at once.
  - M0+: 1 more for each load, store and jump, and up to 30 % more for flash behind a cache.
  - Slow flash without a cache can be worse than the upper end. Only a board can tell.
- **SPI** is pixels × 16 bits ÷ clock, without pauses. 40 and 62.5 MHz are assumptions. What a display allows is in its data sheet, which I haven't looked up. With a second set of lines, painting and sending overlap, and a frame takes about as long as the slower of the two.
- Code for M0+ ran on QEMU's M3, which knows all its instructions. QEMU has no M0+ with enough memory.
- **Pictures**: 11 of them are in `device/expected`. They are the same on all four processors. I looked at them beside pictures of `mosaic render` at the same size: positions, sizes, line breaks and colors agree by eye. They weren't compared pixel by pixel.
- **The test** (`device/run.py`) builds and runs both programs on M4F and M0+ in 15 seconds. `try.yml` runs it on all four, with `mosaic_c` among the crates, if `crates/mosaic_c/device` isn't that of `main`.
- Tools: xPack QEMU Arm 9.2.4-1 and xPack GNU Arm Embedded GCC 15.2.1-1.1, from their releases on GitHub. The checksums were right.

## What of the core fits

**Every file of `runtime/src` compiles for all four processors, and none had to be left out.** The linker drops what a program doesn't use. What fits badly:

| | |
| --- | --- |
| `pools.h` asks for 16 kB at once, then 32 kB | The counter would take 17.3 kB of heap in place of 5.0. New: `MOS_CHUNK` sets a constant size. Without it, nothing changes |
| `double` in the interface (`mos_extent`, `mos_size`, limits, `mos_time`) and in the program | The arithmetic in software takes 14 kB of flash on M0+ for the counter, and 4 kB on M4F. An M4F counts `double` in software too |
| `one_character` in `str.c` | 2 kB of memory. The variant for threads has the same table in flash, which would do here too |
| Storage goes through JSON | 4.7 kB of the core in settings, and more in the program |
| Threads, files, HTTP, the clipboard, languages | Aren't there. A program that uses them would fail in the linker, without a good message. The compiler should say it |

## What surprised

1. **A mistake for all targets, repaired since.** Generated C read its own `Extent` through a pointer to `mos_extent` (`*(const mos_extent *)&t1`). The rules of C for aliasing forbid that, and GCC 15 for ARM left out the store: the marks of radio buttons had no width. The types of `mosaic.h` that stand for types of the library are `MOS_ALIASES` now, and the pictures are right without `-fno-strict-aliasing`.
2. **The program is the largest part of settings, not the runtime.** Half of its flash is generated code. Some of it is for a mouse, a keyboard and terminals; how much, I haven't measured.
3. **The first draft of the painter took 2 to 4 times as many instructions.** Shadows below opaque cards, square roots for corners, and `memset` of the small C library, which goes byte by byte, cost the most.
4. **A slider for the size of text needs all sizes.** ASCII from 12 to 24 px takes 142 kB of flash. Here the nearest size that was drawn is shown.

## Where it is less than Mosaic

- **Nothing moves.** `animate`, `enter` and `exit` jump to their end. A color that changes over 120 ms costs the frame of a pressed button several times.
- Opacity counts for each view by itself, so the words of the disabled "Save" are paler than they should be. Of a gradient only the first color is shown. Clipping is without round corners, and borders have one color for all sides.
- No `scale`, `rotate`, pictures, `Canvas`, themes for a part, baselines, lazy lists, sticky views, or right to left.
- Letters have no kerning and no shaping. "日本語" in the list of languages would be boxes.
- A text field shows its text, but nobody can type: there is no keyboard on the display. `focus.to` finds the first field.
- Nothing is stored.

The scene will grow with these. It has 17 to 19 kB now, and the counter has 250 kB left.

## Recommendation: go

The rule was to stop if a goal is missed by more than twice. None is for the counter. The closest is a whole frame over SPI with 40 MHz, 1.9 times. The dialog of settings takes 4 to 7 times as long as a frame at 72 to 133 MHz, and is the one thing here that is too slow.

What should change in the design:

1. **Say what is promised for the display.** "16 ms for what changes, and for painting a whole frame. A whole frame also has to be sent: 31 ms by SPI with 40 MHz, less than 16 from 77 MHz on or over a parallel bus." Scrolling needs whole frames, so it has about 30 pictures a second there, unless the display scrolls by itself.
2. **No second generator and no second interface.** `mosaic_mcu` implements `mosaic.h`. The core stays the same.
3. **`float32` is for M0+ and for speed, not a condition.** Even M0+ holds the goals with `double`. It can come after step 3.
4. **A look for devices**: a theme without soft shadows and with a plain color behind a dialog, or the compiler warns.
5. **Controls without mouse and keyboard.** A build for `device` that knows that nothing hovers could leave out a part of settings. Measure first how large it is.
6. **Sizes of text have to be known.** A size that is computed needs a list of sizes in `mosaic.toml`, or an error.
7. The count of memory (step 5) should begin with nodes, which are half of the heap.

Step 4 is where the estimates become numbers. One board is enough to check the ranges, and it would be good to have it before step 3 is finished.

## Questions

1. Is about 30 pictures a second while scrolling good enough for displays with SPI, or should the promise ask for a faster bus?

## For others

The aliasing of `mos_extent` (surprise 1) is repaired on `local/joined`.
