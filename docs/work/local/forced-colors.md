# Controls that can be seen with forced colors

Status: working
Updated: 2026-12-30 16:17 UTC
Paths: crates/mosaic_js/src/css/finish.rs, crates/mosaic_js/src/css/mod.rs, crates/mosaic_js/src/code/view/start.rs, crates/mosaic_js/src/code/view/plan.rs, crates/mosaic_js/tests/seams.rs, crates/mosaic_js/tests/seams/seams.js, docs/design/web.md

On top of `local/high-contrast`.

## Done

- **With a contrast theme of Windows, nobody could see on a page whether a `Switch` is on, how far a `Progress` or a `Slider` is, and which row, day, tab or segment is chosen.** Browsers then put the colors of the system in place of those of the page, and leave out grounds and shadows, and these consist of nothing else. Now they have a few rules for that, with `Highlight`, `ButtonText` and `CanvasText` only:

| Control | With forced colors |
|---|---|
| `Switch` | an edge; a filled track when it is on, and a filled knob when it is off |
| `Progress` | an edge, and what is done is filled |
| `Slider` | a line on both sides of the thumb, in two colors |
| Rows, days, tabs, pages, places in a navigation, options, buttons that stay pressed, and what is chosen in `Segments` | an edge in `Highlight` inside of what is chosen, so nothing moves. It is twice as thick while it has the focus of the keyboard |
| `Divider`, and the line of a `SplitPane` | a line in `CanvasText` |
| The tracks of a `ColorField`, and its colors with a button | keep their colors, which are what people choose from |

- What is chosen has one rule, by what screen readers are told: `aria-selected`, `aria-current`, `aria-pressed`, and `aria-checked` of a `radio`. `RadioGroup`, `Checkbox` and entries of menus aren't in it: a circle or a check mark shows it there.
- The rules go by the role, so they also work for controls that a program makes itself in the same way: boxes in a view with one of these roles.
- A program without any of these has none of the rules, and each program only those for what it has.

## How it was tested

A new part of the test `rules_between_the_parts` opens nine kinds of them in Chromium with forced colors, light and dark, takes pictures, and asks for a contrast of 3 between their parts and for a difference between on and off. At its end it takes the rules away again, and each of the nine has to fail then. It hasn't run yet.

## Not confirmed

- Only the roles tell the style sheet what to do. A `Slider` or a `Progress` that a program paints in a `Canvas` keeps its colors as before.
- The small square with the chosen color in a `ColorField` is still gone: nothing on a page tells it from any other box. The words beside it say the color.
- A choice with nothing in it but an icon keeps the colors of the theme, because it can't be told from a color with a check mark.
- In `Segments` with a `row` of its own, a box that is alone in another one looks like the circle of a `RadioGroup`, and then there is no edge.
- Not seen on a real Windows, nor in Firefox. Safari has no forced colors.

- **A `Button` with `active` tells screen readers nothing of it on a page where other buttons are links**, and in every development build: its role is only known while the program runs, and then it has `aria-checked`, which means nothing for a button. `aria-pressed` would be right. It was so before this branch. The edge for forced colors shows for both.

## Questions

None.
