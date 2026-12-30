# A drawing board

A board without edges for sketches and diagrams. Everything on it looks as if it was drawn by hand. Shapes hold text, arrows stay at the shapes that they point to, and drawings are kept in the original's file format, in both directions.

## Where it comes from

- Original: [Excalidraw](https://github.com/excalidraw/excalidraw), commit `c2afe49` of 22 December 2026, written in TypeScript with React.
- Copyright (c) 2020 Excalidraw, under the MIT License, which is in [LICENSE](LICENSE).

Some of its packages have licenses of their own, all MIT, and code of these four was translated:

| Package | What it does | Copyright | License |
| --- | --- | --- | --- |
| `packages/sloppy` | Draws by hand. It is itself made from roughjs and hachure-fill, path-data-parser and points-on-path, all by Preet Shihn | 2026 Excalidraw, 2019 and later Preet Shihn | [LICENSE-sloppy](LICENSE-sloppy) |
| `packages/math` | Curves, with parts of points-on-curve | 2020 Excalidraw, 2019 and later Preet Shihn | [LICENSE-math](LICENSE-math) |
| [perfect-freehand](https://github.com/steveruizok/perfect-freehand), commit `176e00f` | The outline of a freehand line that follows the pressure | 2021 Stephen Ruiz Ltd | [LICENSE-perfect-freehand](LICENSE-perfect-freehand) |
| `packages/laser-pointer` | The outline of a freehand line that is equally thick | 2023 Excalidraw | [LICENSE-laser-pointer](LICENSE-laser-pointer) |

This program isn't made or approved by the authors of the original. Their name, logo and fonts aren't used. The name of the original only stands where the file format needs it.

## Lines

| | Files | Lines | Without blank lines and comments |
| --- | --- | --- | --- |
| Original, elements: `element`, `math`, `common`, `history` | 81 | 36,465 | 28,598 |
| Original, drawing by hand: `sloppy`, `laser-pointer`, perfect-freehand | 41 | 5,092 | 3,956 |
| Original, the editor: `App*.ts`, text field, eraser, renderer, reading and writing files | 38 | 31,653 | 25,013 |
| Original, actions | 30 | 8,265 | 7,171 |
| Original, components | 78 | 14,742 | 12,943 |
| **Original, together** | 268 | 96,217 | 77,681 |
| Mosaic, elements: `elements/`, `vec.mos` | 20 | | 2,631 |
| Mosaic, drawing by hand: `sloppy/`, `freehand/` | 8 | | 903 |
| Mosaic, the editor: `editor/`, `files/` | 25 | | 3,901 |
| Mosaic, what is on the screen: `ui/`, `main.mos` | 16 | | 2,554 |
| **Mosaic, together** | 69 | | 9,989 |
| Mosaic, tests | in the same files | | 2,017 |

A line counts if something other than a comment stands on it. Tests and style sheets of the original aren't counted.

The numbers can't be compared one to one. `packages/` of the original has 162,215 lines in 548 files without its tests. Whole files about parts that were left out aren't in the table: elbow arrows, frames, sticky notes, the bucket, flowcharts and more. But the files that are in it also hold much of these parts and of working together, and nobody can cut that out of the count cleanly. A fair guess isn't possible, so none is given here.

## What became what

| Original | Mosaic | Why |
| --- | --- | --- |
| `Scene`, `mutateElement`, `version`, `versionNonce` | `struct Board` in `elements/board.mos`, a value | Elements are changed in place there, and version numbers tell others about it. Here a change gives a new board, and what shows it follows by itself. The numbers are only written into files |
| `originalElements` in the state of a pull | `Grab.board` in `editor/editor.mos` | The board of the moment when the pointer went down. Every movement is worked out from it, so nothing adds up and giving up only puts it back |
| `history`: `Store`, `StoreSnapshot`, `ElementsDelta`, `AppStateDelta`, 2,671 lines | `Moment`, `Step`, `History` in `editor/history.mos`, about 60 lines | A step holds the board before and after. Differences are needed for working together, which is left out. The rules stay: selecting is a step, but only a drawn change ends redo |
| `App.tsx` and its helpers, classes that hold `this.app` | `struct Editor` with `export extend Editor` in eleven files | One struct, split by what a file is about. It knows no window, so tests press, pull and release without one |
| About 60 fields in `AppState`, among them `newElement`, `multiElement`, `isResizing`, `isRotating`, `selectionElement` | `enum Act`, `Laying`, `Writing`, `Hover` | Only one of these things can happen at a time. `Act` is an enum with values and says so, and `match` asks for every case |
| 40 files of actions with `perform`, `keyTest`, `PanelComponent` | `enum Command` and `shortcuts` in `editor/commands_list.mos`, `enum Setting` in `editor/styles.mos` | Menus, keys and help read one list. A test checks that no two commands have the same keys, and another that the help has them all |
| `packages/sloppy`: `RoughGenerator`, `renderer.ts`, `Random` | `Sketcher`, `Hand`, `Random` in `sloppy/` | `mutating` lets the random numbers go on inside of a value. `Math.imul` is `wrapping_mul`. The order of the numbers is exactly the same, else each old drawing would look different |
| `ShapeCache`, one canvas for each element | One view with `draw Strokes` for each element, and `key` | What didn't change isn't painted again. There is no cache to empty |
| `staticScene.ts`, `interactiveScene.ts` | `Scene` in `ui/surface.mos` and `Signs` in `ui/signs.mos`, with the pure functions `edges`, `knobs` and `dots` in `editor/signs.mos` | What lies on top is a list of dots, edges and frames that can be tested. Painting it is short |
| `distanceToElement`, `intersectElementWithLineSegment`, one per kind | `enum Outline` in `elements/outline.mos` | Each kind gives its outline, and there are two functions for all of them |
| `binding.ts`, 3,798 lines, with elbow arrows and frames | `targets.mos`, `binding.mos`, `pulling.mos` | Which shape, where on it, and what a pull does, one after the other |
| `resizeElements.ts` with a function for each kind of selection | `Stretch` in `elements/transform.mos` | One handle says what stays and in which directions it goes. The numbers of the original's tests are in `transform_test.mos` |
| `textWysiwyg.tsx`, a `textarea` with the look of the text | `Writer` in `ui/writer.mos` | The field of the library without its box, at the same place, turned and scaled |
| `measureText` with a hidden canvas | `widths_with` in `ui/ruler.mos` | `Font.measure` says how wide each letter is, and `Letters` adds them up. The rules get the widths as numbers, so tests can use letters that are all as wide |
| `restore.ts`, `json.ts`, `JSON.parse` | `Json`, `open_text`, `file_text` in `files/` | A file can hold more than this program knows. An enum keeps all of it, and it is saved again |
| `ColorPicker`, `FontPicker`, `IconPicker`, `Island`, `LayerUI`, `MobileMenu` | `picker.mos`, `parts.mos`, `panel.mos`, `window.mos` | The library has the menus, sliders, fields and dialogs. Small and large windows use the same panel in another place |
| Pictures for fill, width, sloppiness, edges and arrowheads in `icons.tsx` | `ui/samples.mos` | They are drawn by the same functions as the board, so they show what will come |
| `gesture.ts`, pointers in a `Map` | `Fingers` in `editor/fingers.mos` | Which finger draws and which two move the board is a small struct with tests |

## What was left out, and what is different

Left out, as planned:

- **Working together, encryption, links to share, accounts.** They need servers.
- **Pictures, frames, web pages inside of drawings, sticky notes, slices of ellipses.** They stay in a file that was opened, unseen, and are saved again as they were, with the data of the pictures. A message says how many there are.
- **Elbow arrows.** Those in files are shown, and can be moved, styled and deleted, but they don't follow shapes, and new ones can't be drawn.
- **Flowcharts, the bucket, the library of shapes, charts, mermaid, text to diagram.**

Left out, too:

- **The fonts and the logo.** The original brings its own, and the hand-written ones give it much of its face. Here "Rounded", "Normal" and "Code" are fonts of the system. The number of the font stays in the file, so the original shows it as before. Texts of a file keep their lines, unless they are much too wide in the other font.
- Exporting as PNG or SVG, and copying as one. The library has nothing yet that makes a file from what is painted.
- The lasso, snapping to other objects, view mode, zen mode, the numbers of an element, searching, the command palette, the small map, the color picker for the screen, the laser pointer, drawing shapes that are recognized, links on elements, changing one kind into another.
- Tab in a text, which moves lines by four letters. A field here doesn't say where its cursor is. Tab does nothing while somebody writes, so that nobody leaves the text by accident.
- Moving the board when a text grows out of the window while it is written.
- Marks for lists in texts, writing at the ends of an arrow, changing the size of a text while it is written, the handle that frees a text from its width (the menu does it), pasting a text as many lines, dragging colors into the first five.
- Scroll bars, languages other than English, and the narrow panel for tablets, which only shows buttons that open its parts.
- Keeping what is there by holding Shift while a file is dropped. `on drop` doesn't say which keys are held. The message after dropping says how to undo it.
- The hint for Alt, "Alt-click to cycle selection, or drag to duplicate". The rules don't know that a key is held before the pointer moves. The click and the pull work.
- The hint "Double-click to toggle the arrowhead". In the original it is shown, but at this commit nothing in the code does it.

Different:

- **Solid fills have no holes.** If a filled line crosses itself, the original leaves out what is surrounded twice. The canvas here has no rule for that.
- **Space and drag moves the board**, but nothing tells when a key is let go. Space counts as held until 0.7 seconds after its last repeat.
- **Shift, Control and Alt work with the next movement** of the pointer, and not at once, for the same reason.
- **Two fingers move the board as far as they move**, and what is between them stays there. In the original it moves twice as far, which makes up for events that are lost there.
- While the keyboard is used, a thin ring inside the edge of the window shows that the board has the focus.
- A wheel zooms to where the pointer was seen last, as the wheel doesn't tell where it is.
- The corners have the cursor for moving, because there is none for the diagonals.
- The points of a line start to move after 2 pixels, so that a click doesn't move them.
- Arrows that are bound aren't lined up or spread with the shapes, but follow them. In the original they are moved like shapes, and end beside them.
- With the grid, an arrow that ends beside a shape aims at it as it does without the grid. In the original, its end slides from one line of the grid to the next.
- With Shift, a box selects what was selected before and what is in it now. In the original, everything stays selected that the box has touched on its way.
- Pressing W for the third time puts the texts of the selection in the middle of their shapes. In the original they go back exactly to where they were.
- Clicking another element while the points of a line are edited selects it at once.
- Colors in files are read as names of the basic ones, `#…` and `rgb()`. Others are shown as black, and are saved as they were.
- Elements with a size above 75,000 pixels, and with other numbers that would take minutes to draw, stay unseen in the file. The original deletes lines of such a size.
- A seed of 0 is drawn like a seed of 1. The original takes random numbers for it, so the shape changes each time.
- The box around a turned arrow with a text is a little larger than needed.
- Each move with an arrow key is one step to undo. In the original, such moves become a part of the next step.
- The first touch of a pen turns on pen mode, as in the original. In it, two fingers don't zoom while the freehand tool is chosen.

Not good yet:

- **Large drawings are slow.** With 1,000 elements in view, the painter of this repository takes about 0.2 seconds for each movement when one of them is pulled, and 0.8 seconds when all are. A file with 3,000 elements takes 5 seconds to open, and moving all of them 4 seconds for each movement. What is outside of the window isn't painted. How fast a browser is with them wasn't tried.
- A freehand line gets slower to draw the longer it is, as its outline is worked out again for each point. With 800 points, a movement takes about 0.02 seconds.
- When a file has letters that weren't seen before, the lines of its texts are right one moment later.

## How it was tested

- `mosaic check` finds no problems, and `mosaic fmt --check` changes nothing.
- **All 252 tests pass.** They press, pull and release, write, undo, resize, turn, bind, open and save. 5 of them do this in the rendered window, with mouse and keys (`ui/window_tests.mos`).
- 24 of them have exactly the name of a test of the original, and many others follow one with other words. The original has about 3,000 tests in 187 files, also for what was left out.
- **The original was never run.** The drawing by hand was compared with a model in Python that was written from the original's code for this purpose: 2,352 shapes with many seeds, sizes and looks, and 2,400 freehand lines. All agree. 60 of the shapes are in `sloppy/parity.mos`. If the model misread the original, this port does so as well. In round corners and ends of freehand lines, rounding decides in the original whether the last place of an arc is there. Here it always is, and the model was told so.
- The app was painted by a tool of this repository that isn't finished, with clicks, pulls, typing and keys. It was looked at with 1280 by 800, 390 by 800, 320 by 568 and 800 by 390 pixels, in light and in dark. What was tried there: every tool, the panel, the color picker with a wrong color, both menus, the help, writing in shapes and on arrows, moving and resizing shapes with arrows, lines point by point, groups, aligning, the eraser, locking, pasting, undo and redo, opening a drawing from the original's repository with 31 elements, and drawings with 1,000 and 3,000 that a script has made.
- **Not tried, because that tool can't:** fingers and pens, two fingers, the long press, dropping a file, saving to the disk, and changing between light and dark inside of the app. The rules for fingers and pens have tests.
- The app hasn't run in a browser or as a program of its own, and nobody has opened one of its files in the original.

## Worth reading

- `editor/pointer.mos` with `pointer_test.mos`: a whole editor as a value, and how a click, a pull or two fingers are a test of three lines.
- `sloppy/sketcher.mos`: random numbers that must come in the same order as in another program, with a `mutating` struct.
- `elements/targets.mos` and `pulling.mos`: how an arrow finds its shape and stays there.
- `ui/samples.mos` and `ui/welcome.mos`: the panel and the empty board use the engine of the board for their own pictures.
