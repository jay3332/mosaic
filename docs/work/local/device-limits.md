# Limits that are no lengths, on small devices

Status: working
Updated: 2026-12-30 22:31 UTC
Paths: crates/mosaic_c/device/, crates/mosaic_c/src/whole/device.rs, crates/mosaic_tools/src/build/device/tests.rs

From `local/batch-1`. A device knew only lengths as `min_width`, `max_width`, `min_height` and `max_height`. It left out `.hug` and percentages, and refused a program that wrote one.

## Done

- **`.hug`, percentages and `.auto` mean the same there as everywhere**, also where a program changes from one to another. A program with them isn't refused.
- A limit is still one number of 32 bits: a length, or a negative number for the others. So a view needs no more memory, and the layout has no `float`. Whether a percentage of a height has a meaning is one more flag, in a place that was free.
- What had to change with it, because a number in a `Checkbox` breaks at the right place only then:
  - In a row, a least width takes the place of the least width of the content. `min_width: 0px` lets a view get narrower than its longest word.
  - A word that is longer than its place breaks, in every row and column.
- `height: 50%` in a view that is as high as its content counts as no height, as everywhere.

## How it was tested

- `limits_are_the_same_on_a_device` has a small program for each of the four limits. Views and pixels are compared with the normal painter, before and after a press.
- `a_number_breaks_only_where_a_device_has_no_room_for_it` has a `Checkbox` with a long number in a wide and in a narrow row.
- `settings_are_the_same_on_a_device` and `a_counter_is_the_same_on_a_device` stay as they are.

## Not confirmed

- Nothing of this has been compiled or has run.
- What it costs in flash.
- `large_text.mos` is a file of tests that look for views by their role, which a device doesn't have. The second test above has the case with the number from it, in the usual size.

## Questions

None.

## For others

Nothing.
