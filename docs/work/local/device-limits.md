# Limits that are no lengths, on small devices

Status: working
Updated: 2026-12-31 00:04 UTC
Paths: crates/mosaic_c/device/, crates/mosaic_c/src/whole/device.rs, crates/mosaic_tools/src/build/device/tests.rs

From `local/batch-1`. A device knew only lengths as `min_width`, `max_width`, `min_height` and `max_height`. It left out `.hug` and percentages, and refused a program that wrote one.

## Done

- **`.hug`, percentages and `.auto` mean the same there as everywhere**, also where a program changes from one to another. A program with them isn't refused.
- A limit is still one number of 32 bits: a length, or a negative number for the others. So a view needs no more memory, and the layout has no `float`. Whether a percentage of a height has a meaning is one more flag, in a place that was free.
- What had to change with it, because a number in a `Checkbox` breaks at the right place only then:
  - In a row, a least width takes the place of the least width of the content. `min_width: 0px` lets a view get narrower than its longest word.
  - A word that is longer than its place breaks, in every row and column.
- `height: 50%` in a view that is as high as its content counts as no height, as everywhere.
- `crates/mosaic_c/device/run.py` runs again. The C from the example `build` named functions that a chip doesn't have, and `tools/assets.py` stopped with new versions of Pillow.

## What it costs

`run.py --measure` with GCC 15.2.1 and QEMU 9.2.4, before (`2220c0914`) and after. The counter has no limit that isn't a length.

| Flash in bytes | M4F | M7 | M3 | M0 |
|---|---|---|---|---|
| `counter`, before | 47912 | 48088 | 49046 | 59257 |
| `counter`, after | 48476 (+564) | 48632 (+544) | 49608 (+562) | 59803 (+546) |
| `settings`, before | 169054 | 169250 | 168999 | 183231 |
| `settings`, after | 169558 (+504) | 169734 (+484) | 169501 (+502) | 183705 (+474) |

- Memory is the same to the byte: static, the heap and the stack.
- Instructions: 0.7 to 1.7% more in `counter`. In `settings` 5 to 6% more for the first picture, 4% for a choice, and 1 to 3% for the rest.
- All pictures are the same before and after, on the four chips.

## How it was tested

- `limits_are_the_same_on_a_device` has a small program for each of the four limits. Views and pixels are compared with the normal painter, before and after a press.
- `a_number_breaks_only_where_a_device_has_no_room_for_it` has a `Checkbox` with a long number in a wide and in a narrow row.
- `settings_are_the_same_on_a_device` and `a_counter_is_the_same_on_a_device` stay as they are.

## Not confirmed

- The C runs on the four chips in QEMU (run 52866217322). The tests above haven't run yet.
- The pictures of `settings` in `device/expected` are older than its look today, before and after this change alike. The two that were compared pixel by pixel differ by at most 16 of 256 in a color.
- `large_text.mos` is a file of tests that look for views by their role, which a device doesn't have. The second test above has the case with the number from it, in the usual size.

## Questions

- Are about 550 bytes too much for a program without such limits? A flag could leave out `.hug` and percentages. There is no such flag in the runtime yet: today the linker leaves out what nobody calls. `driver::device::project` would write a line into the project, depending on what the C of the program names. The functions that are only there for this have about 350 bytes, so that is about the most that a flag can save without more changes.
- Should `try.yml` run `run.py` for changes in `crates/mosaic_c/device`? Nothing runs it now, and so nobody saw that it didn't work any more. Without a cache it took 15 s to install, 5 min to build the example and 27 s for both programs on four chips. The pictures of `settings` would have to be accepted anew first.

## For others

Nothing.
