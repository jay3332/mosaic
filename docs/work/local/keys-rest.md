# The rest of the keyboard

Status: working: in `local/all-next`, where it is tested together with other branches
Updated: 2026-12-30 14:28 UTC
Paths: crates/mosaic_scene/src/input, crates/mosaic_scene/src/access/walk.rs, crates/mosaic_js/runtime/src/focus.js, crates/mosaic_interp/src/tools, crates/mosaic_interp/src/runtime/drive.rs, crates/mosaic_live/src/words, crates/mosaic_tools/src/stage/trying, std/ui/theme.mos, std/ui/fields.mos

What was left after [keys in tables](keys-in-tables.md), [menu-keys](menu-keys.md) and [controls-together](controls-together.md).

## Done

- **On pages, Tab stopped at rows that lead nowhere.** People meet this today, without this branch: a `ListRow` with a switch or a button in it and an empty `href` was a stop for Tab, if the program computes the address. Nothing happened there. Now such a row is a stop only while it has an address. Native programs were right.
- **Tab goes on where the focus was last**, also after a program has cleared the focus, or a dialog has deleted what opened it. `focus.back()` and Tab use the same place.
- **Rows and cells are one stop for Tab**, the same in tables and lists. The arrows go from row to row and from cell to cell. F2, or Enter where the row itself does nothing with it, goes to the first control in it, and F2 again to the next one. Escape goes back to the row. A `Switch`, `Slider` or `Segments` in a cell has its own arrows then. The rules are in [additions](../../design/additions.md), point 22, in chapter 13 of the specification and in the guide under *Lists*.
- A button or switch that is on isn't where Tab begins in a group any more. That is only for what is chosen among several, such as a `Radio`.
- **`focus.to` a view with a group in it** goes to the item that Tab would go to, in the interpreter too. It took the first one, so Enter in a cell led to `Small` although `Large` was chosen. Pages and native programs were right.
- **`CodeField`** keeps the keys that type and edit, and Enter. All others reach the commands, and so does Ctrl+Z when there is nothing to undo, as in all fields. The guide lists them for all fields, under *Input*.
- **Contrast:** `line_strong` has at least 3 on every surface, on `accent_soft` and on `fill`, in light and dark. `accent_soft` is darker in dark themes until `accent` has 3 on it: 3.1 in place of 2.9. A test in `std/ui/theme.mos` looks at all pairs in five themes, with 3 for the parts of controls and 4.5 for words.
- **How full a `Slider` or a `Progress` is** could hardly be seen: `accent` had 1.9 to 2.2 against the rest of the track in the dark, and 2.7 to 2.9 in the light. The filled part has a color of its own now, `color.track_filled`: the nearest to `accent` with 3 against the track, on every surface and on `accent_soft`. The dots of a `Carousel` and the bars of `Steps` use it too. With the blue of `Base`, calculated:

  | Contrast of | against | light | dark |
  |---|---|---|---|
  | the filled part | the track | 3.2 to 3.5 | 3.1 to 3.9 |
  | the filled part | the surface | 5.1 to 5.6 | 5.7 to 6.5 |
  | the knob, by its edge in the same color | the surface | 5.1 to 5.6 | 5.7 to 6.5 |

  The knob itself is white. In the dark it has 10 against the track. In the light it has 1.6, so there its edge shows where it is.
- **Checkboxes, radio buttons and switches in rows** have an edge with at least 3 in every state of the row, in light and dark. A checked box had 2.5 in the dark in a chosen row under the pointer, and 2.1 in a pressed one. There are two colors for these edges, `color.mark` for what is off and `color.mark_on` for what is on: the nearest to `line_strong` and `accent` with 3 on everything that a row can be. The box is still `accent` inside, with a white tick, and the dot of a radio button has the color of the surface. With the blue of `Base`, calculated as before and after, the least of the three surfaces:

  | Row | on, light | on, dark | off, light | off, dark |
  |---|---|---|---|---|
  | as it is | 4.6, 4.6 | 3.5, 5.9 | 3.5, 4.2 | 4.0, 5.8 |
  | under the pointer | 4.2, 4.2 | 2.8, 4.8 | 3.2, 3.8 | 3.3, 4.7 |
  | pressed | 3.8, 3.8 | 2.4, 4.1 | 2.9, 3.4 | 2.8, 4.0 |
  | chosen | 4.4, 4.4 | 3.1, 5.3 | 3.3, 3.9 | 3.6, 5.2 |
  | chosen, under the pointer | 4.0, 4.0 | 2.5, 4.2 | 3.0, 3.6 | 2.9, 4.1 |
  | chosen and pressed | 3.6, 3.6 | 2.1, 3.6 | 2.8, 3.2 | 2.5, 3.6 |

  The test in `std/ui/theme.mos` has these pairs in its five themes, and rows with `fill` behind them.
- **`mosaic try` holds keys and buttons:** `hold right; wait 1s; release right`, and `hold pad south` with `release pad south`. `gamepad.read()` sees the button and the trigger meanwhile. In a program that is running, what is still down at the end is let go.

## How it was tested

- [Run 52722621301](https://github.com/jay3332/mosaic/actions/runs/52722621301) built the command for Linux at f574955ba. With it, in `mosaic try`: Tab, the arrows, Enter and Escape through a table with a `Switch`, `Segments` and a `Slider` in each row, and held keys and buttons of a gamepad. The tests of `focus.mos`, `shortcuts.mos` and `gamepad.mos` pass. In `table_keys.mos`, 18 of 19 do, and the last one led to the repair of `focus.to`, which came after this build.
- Pictures of a `Slider`, `Progress` and `Steps`, and of the table, in light and dark.
- The test of the contrasts passes with the command of that run, on a copy of the colors, and a picture shows the boxes, circles and switches in eight states of a row, in light and dark. The example `orders` was not tried again.
- The contrasts were calculated outside of Mosaic, for 60 to 120 hues.
- [Run 52765160229](https://github.com/jay3332/mosaic/actions/runs/52765160229) on `local/all-next`: the random walk with Tab passes (`mosaic_scene`). It also found that the component of the contrast test took 21 s to prove. Now the component only shows the colors, and a function that the test calls works out the contrasts. Proving it takes less than 0.1 s more than starting the command. The test fails with an edge that is too weak.

## Not confirmed

- **The repairs after the first Tries haven't run in Rust or in a browser yet.** [52730326541](https://github.com/jay3332/mosaic/actions/runs/52730326541) and [52730719119](https://github.com/jay3332/mosaic/actions/runs/52730719119) ran at b847de102. Of this branch, these were red: `gallery::choices` and `gallery::rows` (a checked box in a terminal wasn't drawn as filled), three tests of `build::device` (the mark of a checkbox mixed colors, which a device can't), `tab_goes_where_a_simple_model_says` (the model didn't know that the item around the focus is the stop of its group; green since), `shortcuts.mos` and `table_keys.mos` on pages, and "increment and decrement by arrows" in `event.page.js`. All the other new tests passed.
- What screen readers say about a row that is entered with F2.

## Questions

None.

## For others

- **HTML pages:** browsers have a starting point for Tab of their own. When a dialog closes and what opened it is gone, they begin where the dialog was.
- **Red without this branch too**, on `six-together` in [run 52717257979](https://github.com/jay3332/mosaic/actions/runs/52717257979): `a_test_that_only_fits_a_wide_window` (`mosaic_tools`) and `a_finger_feels_that_something_comes_loose` (`mosaic_interp`). Both are with their authors. The page tests that were red there are repaired on `six-together`, and so is `fields_of_events_that_nobody_reads` (`left_out.rs`). This branch has these repairs now.
- **`mosaic audit` doesn't report** a checkbox that can hardly be seen in a chosen row or under the pointer. `mosaic render` does. It was found in `examples/apps/orders` on `local/prove-right`.
- **Contrast that stays below 3:** `color.track` against the surface, 1.5 to 1.7. The value shows without it, by the filled part and the knob, but where the track ends is only this easy to see. And `accent` on `fill` over `surface_raised` in the dark, which is 2.7. `accent` can't be lighter there as long as white words on it have 4.5. No control of the library puts one on the other.
- The pictures of the site still have the old colors. `site/shots/tokens.json` has the new ones, calculated.
