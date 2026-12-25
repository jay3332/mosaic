# Themes that lie on each other, the first steps
Status: working
Updated: 2026-12-25 10:07 UTC
Paths: this report; for step 0 `std/ui/theme.mos` and `std/core/style.mos`; for steps 1, 2a and 2d a new file `crates/mosaic_ir/src/stacks.rs`, and where `mosaic_interp`, `mosaic_check` and `mosaic_prove` ask what a token is in a theme

On [the third machine](machine-3.md), because nobody had begun it. Steps 0, 1, 2a and 2d of [`themes.md`](../../design/themes.md#16-in-which-order).

## Done

**Step 0, the library alone**, is written, and its wider tests are missing:

- **`Color.readable_on(behind, least: 4.5)`** in `std/core/style.mos`, in Mosaic, as part 7 of the design has it.
- **The family of the accent follows `color.accent`**: `text_accent`, `accent_soft`, `on_accent_soft`, `focus` and `data_1`. A theme that says only `accent = #0a5f7a` has links and rings in that color.
- **`accent_strong` and `danger_strong` go away from the words on them**, so the words keep their color under the pointer.
- **`focus` on each surface is a pair** with 3 to 1, as `line_strong` is. Chapter 10 and `language.md` say so.
- **The numbers in `look` have ranges**: `Hue`, `Strength` and `Density`, see question 1.
- **What has moved**, measured for 360 hues, light and dark, with a `vividness` of 0 to 1.4: links, soft grounds and `data_1` by at most 5 of 255 for each channel, the ring by 3. With a `vividness` of 0.1, where all of it is nearly gray, by 7. `accent_strong` is lighter and not darker in the dark below a `vividness` of 0.4, as the design says. At the hue 146 in the dark, the words on a button changed from black to white under the pointer; now they don't. `data_2` to `data_6` are the same.

## How it was tested

Linux with x86-64, 4 cores, while other tests ran.

- `cargo test -p mosaic_check --test themes`: 4 pass. `every_accent_can_be_read` is new: 4,096 accents from all over the cube, light and dark. All pairs have enough contrast, and the words on `accent` and `accent_strong` are always the same color. It takes 9 seconds.
- `cargo test -p mosaic_check --test documents`: 3 pass.

## Questions

1. **Is `Strength` from 0 to 4, also for `vividness`?** The design has 0 to 1 for `vividness`, as the type `Share`, and 0 to 3 for the others. But four programs in `examples/apps` have a `vividness` of 1.1 to 1.4, `skills/mosaic-design` recommends 1.2 and 1.3, and the site has a `tint` of 4. They would no longer compile. All pairs can be read up to 4 as well, so I took that, and left out `Share`, which nothing uses then.

## For others

- `std/ui/theme.mos` and `std/core/style.mos` belong to the library. The change is one commit.

## To go on

Run the tests of all that shows colors of the library (`mosaic_interp --features check`, `mosaic_cli`, `mosaic_tools`, `mosaic_js`), and store what has moved. Then step 1: a new file `crates/mosaic_ir/src/stacks.rs` with the meaning of today, as the table in part 16 of the design says.
