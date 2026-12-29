# False alarms of `mosaic audit`

Status: working
Updated: 2026-12-29 22:23 UTC
Paths: `crates/mosaic_scene/src/{canvas.rs,dump,input/hit.rs,tests}`, `crates/mosaic_interp/src/runtime/frames.rs`, `crates/mosaic_interp/tests/library/own_sizes.mos`, `crates/mosaic_tools/src/audit`, `docs/design/tools.md`

The seven kinds are those in `docs/work/local/examples-audit.md`. Most of these checks are in `mosaic_scene`, so `mosaic render`, `mosaic tree` and the warnings of `mosaic test` change with the audit.

## Done

1. **What stands out of a box without a height.** If the program gives a view the height 0, what is in it is judged by the nearest view around it that clips, scrolls or is painted, or by the window. Still found: what reaches beyond that, what lies on top of something else (unless it has `z` or is `sticky`), a control of which a `clip` cuts off a part, and what a `Scroll` can't reach. A list like that with `on click` is as large as what is seen of it.
   **A field behind its own text** (`sqlime`): whether something is hidden is decided by what is painted in front of it, and no longer by which view a press goes to. A field behind an opaque box is still found.
2. **Focus rings**: `offset_x` and `offset_y` count. A view that an offset moves to the edge is found now too.
3. **Only `terminal`**: tried at 1280px in light and dark. Not at 320px, not with 200 % text, and nothing is said about the size of a target. 1.4.4 is "about nothing here". With a second target, everything is as before.
4. **Drags: the message doesn't claim a problem** where it can't know. If anything else in the window can be used with the keyboard, 2.1.1 is a question with these places, and a person's `yes` holds it. It stays broken if nothing else can be used, or if the compiler sees that nothing else in the component changes what the drag changes (`access.only_drag`). The other way, to report nothing if a button does the same, would need to know what "the same" is: a button can change the same state and do something else. The same counts for `pointer_down` together with `pointer_move`, which is what `sketch.mos` listens to. My earlier report said `drag`.
5. **Outline of a radio button or checkbox**: not reported if an icon in it has 3:1. **Only while it isn't chosen.** In a chosen one the icon may be the mark for that, and then nobody would see the others. So the chosen one in `drawing_board` may stay reported. Switches are as before.
6. **"a turn began inside of another one"** was a mistake in the interpreter, not in the audit. When a window gets smaller and a field with the focus goes with the space for it, the scene says so while the turn for the new sizes is still open. `mosaic test` stops in the same way if a test makes the window smaller. That turn ends first now, as it does in native programs already.
7. **The two buttons of `drawing_board`** can be seen, but no mouse can press them: a real problem with a wrong message. `SideColumn` is as wide as its panel at 200 %, and its box, which isn't painted, lies over them. This is reported as 2.5.8 now, "no pointer can press this", with the line that makes the box. Nothing is said if somebody there listens to pointers, because that may be meant.

For each kind there are tests for both: the false alarm, and the nearest real problem.

`local/shortcuts` changes `audit/running.rs` in the last arm of `criterion_of`, `questions.rs` at 2.1.4, and adds to `audit/tests.rs`, `dump/problems.rs`, `dump/controls.rs` and `tests/problems.rs`. This branch doesn't touch those lines, but both add near each other in the last four.

## What it finds in the examples

All programs of `local/examples-audit` but `ports/fluid`, with the commands from before and after: **84 findings before, 55 after.**

- Gone: 36 of what that report calls false alarms, or shows a program that only runs in terminals: `kilo` (11), `glow` (7), `drawing_board` (5 rings), `jetsnack`, `jless`, `orca` (2 each), `sonner` (3), `calendar`, `sketch`, `sqlime`, `seven_guis` (1 each). The drags of `calendar` and `sketch` are questions now.
- One of the three in `sonner` was a button behind a toast. After a second, 15px of it can be seen below the toast.
- The two buttons of `drawing_board` have the other message, see 7.
- **New: 7 in `glow`.** They are true. Its texts were hidden by the false alarm about the box around them: what is outside of a box isn't looked at more closely. 6 are pale colors of the original, one is a `✓` that is wider than its cell.
- `compass` has no test any more that stops. One of `uptime` stops for another reason now: its wide layout isn't there at 200 %.
- **What this doesn't say any more**: that lines are missing which a `clip` cuts off below, such as the end of the help of `glow` in a low window. It didn't say so for other boxes with a `clip` either.

## How it was tested

- Tool run 52624216487 passed for `3f2cd0a7c`. The numbers above are from that command, and so are these: each program of the new tests of the audit has the finding or doesn't, as the test says, `own_sizes.mos` passes, and small programs like the new tests of `mosaic_scene` say the same as these.
- Try 52624476673 for the same commit failed because of a missing import in a test, so no test ran. That is repaired, and the next Try waits in line.
- After that command was built, two things changed: the message about a small target without a height says how high it is seen, and what fades in over a control is looked at once it is there. Neither has been run yet.

## Questions

None.

## For others

- `SideColumn` of `examples/ports/drawing_board`, see 7, is repaired on `local/side-column`.
