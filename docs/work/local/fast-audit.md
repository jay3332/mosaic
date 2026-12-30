# A faster `mosaic audit`

Status: ready
Updated: 2026-12-30 18:56 UTC
Paths: crates/mosaic_tools/src/audit, crates/mosaic_tools/src/stage, crates/mosaic_interp/src/tools/session.rs, crates/mosaic_interp/src/runtime/pixels.rs, crates/mosaic_scene/src/pixels.rs, crates/mosaic_scene/src/input/focus.rs, crates/mosaic_cli/src/progress.rs

## Done

- **One program for all tests** (`stage/script.rs`), where each test had its own.
- **Each test runs once** (`audit/states.rs`). The audit looks at its end with one thing around it after the other. In between it goes back to the window that the test had, and compares the state, the views, the focus, the pointer and what is scrolled with what they were. Only if something is different, the test runs again.
- **Several threads**, up to eight, each with a copy of the program. What is found, and in which order, doesn't depend on them.
- **Programs that paint for long.** Three limits, and the answer says under `not tried` what wasn't looked at because of the first two:
  - A drawing with `pixel` that would take more than 1 million steps isn't painted, and nothing is said about the contrast of what is on it.
  - The way through a window with Tab and the pointer ends after 10 million steps.
  - A test that takes more than 10 million steps until its end only runs again if the program was stopped.
- **It says what it does**: the bar has the name of the state that is being tried. Without a terminal there is a line on stderr after 5 s, and then every 20 s. `--quiet` and `--json` leave it out.
- **Edges of controls under the pointer** (1.4.11), a commit of its own: in light and dark the pointer goes onto one field, checkbox, radio button and switch of each kind. The contrast of edges and icons now counts for 1.4.11. It was under 1.4.3, which is only about text.

## Times

Before is the command of `5921da79d`, after is that of `c824d06c3`, with the same examples and the same library. In seconds, on a computer with two processors that had other work to do, so the time of the processor says more. Two aren't faster, `seven_guis` and `darkroom`.

| | Before | After | Processor before | Processor after |
| --- | --- | --- | --- | --- |
| `uptime` | 51 | 18 | 49 | 22 |
| `piano_roll` | 60 | 7 | 28 | 7 |
| `drawing_board` | 41 | 7 | 28 | 7 |
| `glow` | 15 | 5 | 14 | 5 |
| `jetsnack` | 14 | 16 | 12 | 8 |
| `puzzles` | 21 | 16 | 20 | 12 |
| `sonner` | 14 | 6 | 13 | 7 |
| `site/previews` | 18 | 11 | 12 | 7 |
| `darkroom` | 55 | 40 | 48 | 57 |
| `seven_guis` | 33 | 48 | 32 | 32 |
| `glass` | never ends | 1 | | 1 |
| `ray_weekend` | never ends | 14 | | 20 |
| `fluid` | never ends | 37 | | 30 |

- **`seven_guis`**: six ways of 500 presses of Tab through the sheet with 2,600 cells, and each way takes 4.5 s. It is the program: after each press it computes all cells again, and `mosaic tree` takes about as long for the same presses. The audit does nothing twice there. Three of the ways belong to one test, so threads can't share them.
- **`darkroom`**: the app starts once for each of the six things around it, as before, and computes its photo each time, with 42 million steps. A program can look at its window when it starts, so one start can't stand for another one.
- **`memos.mos`** took longer than 116 s when this began. That is gone, but not because of this branch: the audit before it (`17b856c1d`) takes 3.4 s now, or 2.0 s of the processor, and this one 1.6 s, or 1.5 s. Both say the same.

## The limits

Steps for one way through a window, the most of each example: `orca` 2.6 million, `seven_guis` 1.3 million, `uptime` 1.1 million, `sheet` 0.13 million, and all others less than 0.04 million. `ray_weekend` and `fluid` never end. So 10 million are almost four times what any other example needs. Only `glass` draws with `pixel`: 1.1 to 1.3 million steps for its small drawings, and up to 18.8 million for the window. The limit for tests is there for one of `fluid`, which paints and packs a whole picture and takes 16 s in `mosaic tree`. How many steps the tests of the others take wasn't measured. With this limit, they say the same as before.

## Findings before and after

39 programs were compared, with the order of what is found: the 14 from the task and 25 more examples. 37 say exactly the same. For `glass`, `ray_weekend` and `fluid` there is nothing to compare with, because they never ended before. Two are different:

- **`drawing_board`**: the same finding, an outline with 1.09:1, now counts for 1.4.11 and not for 1.4.3, and was seen twice more, under the pointer.
- **`site/previews`**: three new findings for 1.4.11 under the pointer, in `Rating` (1.46:1), `SelectionBar` in dark (1.93:1) and `TileList` in dark (2.79:1). `mosaic tree` with `hover` says the same numbers, also a second later.

On the way, the comparison found two mistakes of this branch, both repaired:

- `glow` lost findings at 320 px with text at 200%. Text has to get larger in a window that is there already, as before, because a program may only measure itself when its window changes.
- Since `all-next`, Tab goes on from where the focus was when it is taken away. A second way through the same state would have begun at the second stop.

## Tested

Try 52814058383 on `82725c84e` passed: `mosaic_scene`, `mosaic_interp`, `mosaic_tools` and `mosaic_cli`, with Clippy. The comparison was made with `c824d06c3`. After that came the newest `all-next`, with which only `memos.mos` was audited, and repairs of two tests.

## Nothing of one test reaches another one

`tests_do_not_reach_each_other` has three tests that change a service, what is stored, a file, the clock and random numbers, and use a picture and a font of the package. Each has the same views, state and picture as in a program of its own, to the pixel: in four orders, while the others are there too and somebody goes on with them, in one thread and in four at once. `threads_change_nothing` compares all that is found with 1, 2, 3 and 5 threads. Mosaic has no state at the top of a file.
