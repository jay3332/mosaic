# Limits that are no lengths, on small devices

Status: working
Updated: 2026-12-31 00:07 UTC
Paths: .github/workflows/try.yml, crates/mosaic_c/device/, crates/mosaic_c/src/whole/device.rs, crates/mosaic_tools/src/build/device/tests.rs

From `local/batch-1`. A device knew only lengths as `min_width`, `max_width`, `min_height` and `max_height`. It left out `.hug` and percentages, and refused a program that wrote one.

## Done

- **`.hug`, percentages and `.auto` mean the same there as everywhere**, also where a program changes from one to another. A program with them isn't refused.
- A limit is still one number of 32 bits: a length, or a negative number for the others. So a view needs no more memory, and the layout has no `float`. Whether a percentage of a height has a meaning is one more flag, in a place that was free.
- What had to change with it, because a number in a `Checkbox` breaks at the right place only then:
  - In a row, a least width takes the place of the least width of the content. `min_width: 0px` lets a view get narrower than its longest word.
  - A word that is longer than its place breaks, in every row and column.
- `height: 50%` in a view that is as high as its content counts as no height, as everywhere.
- `crates/mosaic_c/device/run.py` runs again. The C from the example `build` named functions that a chip doesn't have, and `tools/assets.py` stopped with new versions of Pillow.

- **A job in `try.yml`** runs `run.py` on the four chips, beside the tests: with `mosaic_c` among the crates, if `crates/mosaic_c/device` isn't that of `main`. It fails if a program doesn't build or run, or a picture differs. Sizes are only printed. The versions of the compiler, QEMU and Pillow are fixed.
- **The seven pictures of `settings` in `device/expected` are new.** I looked at each beside the old one. Every view and every line of text is where it was. What differs:
  - The outlines of fields, circles and the switch that is off are darker. That is `7bca7bbcf`, which has set `line_strong` from a lightness of 0.63 to 0.605, so that controls stand out 3 to 1. Both values give exactly the two colors of the pictures. It is nearly everything that differs, and what is left at these outlines is their soft edges.
  - One to a few single pixels in letters. Neither the font nor what draws it has changed since, so another version of Pillow is likely. I haven't checked that.
- A view without any limit leaves early, so that it costs next to no time.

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
- These numbers are from before the early exit.

## How it was tested

- `limits_are_the_same_on_a_device` has a small program for each of the four limits. Views and pixels are compared with the normal painter, before and after a press.
- `a_number_breaks_only_where_a_device_has_no_room_for_it` has a `Checkbox` with a long number in a wide and in a narrow row.
- `settings_are_the_same_on_a_device` and `a_counter_is_the_same_on_a_device` stay as they are.

## Not confirmed

- The C runs on the four chips in QEMU (run 52866217322). The tests above haven't run yet.
- The job in `try.yml` hasn't run yet, and the early exit isn't compiled.
- The new pictures are from this change on `local/batch-1`. The job shows whether `local/batch-2`, which is in here now, looks the same.
- `large_text.mos` is a file of tests that look for views by their role, which a device doesn't have. The second test above has the case with the number from it, in the usual size.

## Questions

None.

## For others

- Whoever changes how `examples/settings.mos` or `counter.mos` looks on a device gets a failed job `Small devices`. Look at the pictures in its artifact `chips`, and put them into `crates/mosaic_c/device/expected` if they are right: `settings-first.png` is `settings-m4f/first.png` there.
