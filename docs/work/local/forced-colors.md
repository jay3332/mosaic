# Controls that can be seen with forced colors

Status: working
Updated: 2026-12-30 16:17 UTC
Paths: crates/mosaic_js/src/css/finish.rs, crates/mosaic_js/src/css/mod.rs, crates/mosaic_js/src/code/view/start.rs, crates/mosaic_js/tests/seams.rs, crates/mosaic_js/tests/seams/seams.js, docs/design/web.md

On top of `local/high-contrast`.

## Done

- **With a contrast theme of Windows, nobody could see on a page whether a `Switch` is on, how far a `Progress` or a `Slider` is, and what is chosen in `Segments`.** Browsers then put the colors of the system in place of those of the page, and leave out grounds and shadows, and these controls consist of nothing else. Now they have a few rules for that, with `Highlight` and `ButtonText` only:

| Control | With forced colors |
|---|---|
| `Switch` | an edge; a filled track when it is on, and a filled knob when it is off |
| `Progress` | an edge, and what is done is filled |
| `Slider` | a line on both sides of the thumb, in two colors |
| `Segments`, and everything else with the role `radio` | an edge around what is chosen, twice as thick while it has the focus of the keyboard |

- The rules go by the role, so they also work for controls that a program makes itself in the same way: boxes in a view with one of these roles.
- A program that uses none of these four roles has none of the rules.

## How it was tested

A new part of the test `rules_between_the_parts` opens the four controls in Chromium with forced colors, light and dark, takes pictures of them, and asks for a contrast of 3 between their parts and for a difference between on and off. At its end it takes the rules away again, and each of the four has to fail then. It hasn't run yet.

## Not confirmed

- Only the roles tell the style sheet what to do. A `Slider` or a `Progress` that a program paints in a `Canvas` keeps its colors as before.
- Still gone with forced colors: which rows, days or tabs are chosen where only a ground shows it, the line under tabs, `Divider`, and the colors in the slider of a `ColorPicker`.
- Not seen on a real Windows, nor in Firefox. Safari has no forced colors.

## Questions

None.
