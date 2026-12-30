# The examples as accessible programs

Status: ready
Updated: 2026-12-30 03:10 UTC
Paths: `examples/apps/{calendar,chat,player,sheet,stack}`, `examples/ports/{compass,drawing_board,glow,jetsnack,jless,piano_roll,puzzles,seven_guis,sonner,sqlime,uptime}`

On top of `local/both-next`, with the command of its Tool run 52597385857. `mosaic audit` was run on every program in `examples`, `examples/apps` and `examples/ports`, before and after.

## Done

- **Findings: 169 before, 84 after.** Of the 84, 5 are in `apps/commander`, which `local/files` changes. The last column says what the others are.

| Program | Before | After | What is left |
| --- | --- | --- | --- |
| `apps/calendar` | 8 | 1 | false alarm (4) |
| `apps/chat`, `apps/player`, `apps/sheet`, `apps/stack` | 1, 2, 4, 3 | 0 | |
| `apps/commander` | 5 | 5 | not touched |
| `sketch.mos` | 1 | 1 | false alarm (4) |
| `ports/compass` | 1 | 0 | |
| `ports/drawing_board` | 11 | 9 | 5 false alarms (2), 1 (5), 2 without a known cause, and the board itself, see below |
| `ports/glow` | 47 | 25 | 16 are the colors of the original, see *Questions*. 7 of the others are false alarms (1), one is the surface for the keyboard, one a `✓` that is wider than its cell |
| `ports/jetsnack` | 13 | 2 | false alarm (1) |
| `ports/jless` | 6 | 3 | 2 are false alarms (1), one is the surface for the keyboard |
| `ports/kilo` | 11 | 11 | not touched: it only runs in terminals (3) |
| `ports/orca` | 5 | 5 | 2 are the guide, which is cut off on purpose (1). The others are the look of the original |
| `ports/piano_roll` | 17 | 0 | |
| `ports/seven_guis` | 6 | 2 | false alarms: (2), and a circle that was drawn at 640px and is outside after the window became 320px wide |
| `ports/sonner` | 21 | 19 | 14 are from tests that show a page without its `Scroll`, 4 from a list without a height, on purpose (1), and one is a toast in front of a button for some seconds |
| `ports/sqlime` | 1 | 1 | false alarm (1): the field is behind the drawing of its text |
| `ports/uptime` | 6 | 0 | |

- All others had none and have none: `ports/fluid` too, which takes two minutes. `checkout.mos` and `kernels.mos` can't be audited (no `payments`, nothing to show).
- **Large text** was most of it. Heights and widths around words come from the fonts of the theme now. The limits between the layouts for wide and narrow windows do too, in `uptime`, `piano_roll`, `puzzles` and `sqlime`. So at 200 % they show what they show in a window of half the width. At 100 % everything is as large as before.
- **Fixed font sizes** of `compass`, `jetsnack`, `drawing_board` and `puzzles` are fonts of the theme, or a part of one.
- **What has the focus was behind something** in `jetsnack` (bars in front of the list) and `piano_roll` (the roll behind the list of tracks could still be reached with Tab).
- **Looks that changed at 100 %**: the search field of `jetsnack` has an edge, and its bar at the bottom isn't see-through any more. The lines of the cells in `seven_guis` are darker. The status line of `glow` is 24px high in a window and not 16px.
- `glow` warned that `focus.to("keys")` finds nothing. The program was wrong, not the test: `o` and `e` show another page, and it still sent the focus to the list that was gone. Nobody lost their place, because these pages take the focus by themselves and give it back. The new test for that passes with the old program too. The warning is gone.

### Left on purpose

- The board of `drawing_board`, the lines of `glow` and `jless` and the grid of `orca` don't show that they have the focus (4 findings). They fill the window, and a ring would always be there. The cursor or the chosen line is what one sees.
- With 200 % *and* 320 to 390px, which the audit doesn't try together: the roll of `piano_roll` has nearly no height, "Alaska" breaks in `compass`, "Select" and "Settings" don't fit into the bars of `uptime`.

## How it was tested

- With the command from above: `mosaic check`, `mosaic test` and `mosaic fmt --check` pass for each changed program.
- Pictures with `mosaic render`, at 1280 and 390px and with 100 and 200 %. All changed programs were looked at, `glow`, `jless`, `sqlime` and `uptime` only partly: not every page. Light and dark, but not for each size.
- **The audit tries less at 200 % than before**: tests that expect the wide layout or a number of rows fail there and count as not tried. They were 0 and are 6 in `glow`, 0 and 5 in `piano_roll`, 1 and 4 in `uptime`, 1 and 2 in `jless`. So the pages of `uptime` and `piano_roll` were looked at with `mosaic render --text-scale 2` as well. That found one more word that broke, which is repaired.
- No run on GitHub yet: `mosaic_interp mosaic_prove mosaic_cli mosaic_js` waits in line. These crates read the examples in their tests.
- Not run: any program on a page, on a phone, or as a native program.
- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## Questions

- `glow` has the colors of the original, and in light windows many are too pale: its help is 2.1:1 and the name on pink 2.3:1. Darker grays would be right for people who read it, and wrong for a port. They are left. Should ports keep such colors?

## For others

Sorted by how many programs each one hurts. All small programs were run with the command from above.

### The library and the layout

1. **Icons don't grow with the text**, in nearly every program: those of `IconButton`, of `Button(use Small)` and of `Button(use Large)`, and the letters of an `Avatar`. The icon of a usual `Button` does. `Column { IconButton(icon: .trash, label: "Delete", on click {})  Button(use Large, icon: .trash, on click {}) { "Large" }  Avatar("Nora") }` with `mosaic render --text-scale 1,2`.
2. **`max_width: 100%` does nothing.** The specification says that a percentage is a limit. `Column(width: .fill, pad: 24px, align: .start) { Box(width: 400px, max_width: 100%, height: 20px) }` in a window of 320px is 400px wide in `mosaic tree`, and 272px with `max_width: 272px`. `Style::max_width` in `mosaic_layout` is a plain number. `std/ui/pickers.mos:908` counts on it, and `sonner` needs `window.width` instead.

### The audit

The number is the one in the table.

1. **What stands out of a box without a height, on purpose**, is reported as not fitting, though all of it can be seen or is cut off by a `clip` around it (`glow`, `jless`, `kilo`, `jetsnack`, `orca`, `sonner`). Programs that count their own rows write it so that a lower window isn't pushed apart. `Column(fill: true, clip: true, on resize(size) => rows = (size.height / font.body.line).floor()) { Column(height: 0px) { for i in 0..<rows { Text("Row $i") } } }` "reaches 765px beyond", and every row is in the window. `mosaic render` says the same. A list like that with `on click` is also "too small to hit". Close to it: a field behind the drawing of its text counts as hidden (`sqlime`), as in `Box(width: 300px, height: 40px) { TextInput(label: "Code", value: bind text, on focus {})  Box(size: .fill, background: color.surface, hidden: true) }`
2. **A focus ring is "cut off by the window" though it is far from it**: `offset_x` and `offset_y` don't count (`drawing_board`, `seven_guis`). `Box(size: .fill, align: .top_start) { Button(offset_x: 40px, offset_y: 40px, on click {}) { "Far from every edge" } }`
3. **Programs that only run in a terminal** are tried at 320px, with 200 % text and with 24px for a finger, which a terminal doesn't have (`kilo`). `app Term { targets { terminal } … }` with a `TextInput` in a `Row(height: 16px)`.
4. **A drag counts as out of reach of the keyboard when a button does the same** (`calendar`), or when it is a drawing by hand, which WCAG leaves out (`sketch.mos`). There is no way to say so in the program. `Box(role: .group, label: "Day", on drag(d) => …)` beside `Button(on click => …) { "New event" }`
5. **The outline of a `radio` counts even if the icon in it can be seen well** (`drawing_board`): `Box(role: .radio, label: "Thin", checked: true, size: 32px, background: color.accent_soft, on click {}) { Icon(.minus) }`
6. **Tests that pass in `mosaic test` stop in the audit** with "a turn began inside of another one": "should only run once" of `compass`, "the search looks into closed groups" of `uptime`. There is no small program for it yet.
7. **Two buttons in the toolbar of `drawing_board` "can't be seen"** at 200 %, in the test "a letter chooses a tool". The picture shows both. The cause isn't known.
