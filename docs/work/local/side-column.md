# The side column of the drawing board

Status: ready
Updated: 2026-12-30 03:10 UTC
Paths: `examples/ports/drawing_board/src/ui/{window,window_tests}.mos`

On top of `local/four-together` (88c08dc84). It has no run of its own: it is tested with the joint branch.

## Done

- `SideColumn` is gone. The button of the menu and the panel stand alone in the window, like everything else there. Before, a box around both was as wide as the panel, and beside the menu it took the presses of what was behind it: of the lock and "Selection" at 200 % text, and of the board at any size.
- The panel stands below the menu by the height that the menu has. At 100 % the picture looks as before.
- A new test presses the board between the menu and the tools. It fails with the old program.
- **The same fault wasn't found anywhere else**, so nothing else is changed.

## How it was tested

- `mosaic check`, `mosaic test` (253 pass) and `mosaic fmt --check`, with a command from `local/files`, because the newest one doesn't know the new `File` yet.
- `mosaic audit` with the command of Tool run 52597385857, on this repair together with the older `open` and `drop`: the two buttons at 200 % aren't reported any more. This audit still finds a control by what a press on it hits, so it sees this fault wherever a control is wholly behind such a box.
- The other examples: with the same command, after `local/examples-audit`. What it says about controls behind something was looked at in each program (`seven_guis`, `sonner`, `sqlime`), and none is this fault. The places where views lie on others were read as well.
- `std/ui`: the audit of each file that it can open alone, with the tests in it. `lists` has two places, and both are outside of a window of 320px. `basics`, `fields` and the parts of `markdown` can't be opened alone. `fields` was read where views lie on others, the rest only in a search for such places.
- Not covered: a control of which only a part is behind such a box, and 200 % together with a narrow window.
- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## Questions

None.

## For others

- Views in front of others that are a little larger than what is seen of them still take presses from what is behind: the edge around the buttons in `glass.mos`, and the rows at the top and bottom of `drawing_board` on a phone. No button is behind those.
