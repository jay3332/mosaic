# Agents see and use a program that is running, second part
Status: handed over
Updated: 2026-12-25 21:26 UTC
Paths: as [`live`](live.md)

This goes on from `local/live`, which was handed in by itself at `11596ea8`. Nothing goes there any more until it is answered. Its report has the design, how everything was tested, the questions, and what others should know. This branch has all of it.


**Taken over by the seventh machine at 19:50 UTC**, and stopped with [all others](https://github.com/jay3332/mosaic/blob/claude/affectionate-sagan-mp30xe/docs/work/stopped.md) at 21:00. It only took in what was new: `seeing-2`, `insight`, the shared branch of 20:00, `library-4` and `pages-2`, with all collisions resolved. **None of that was compiled.** So compile first, then go on with `wait`. After this branch comes the door that takes files, as the board says for `editor-preview`: only `mosaic run --follow` takes them, only in memory, and never paths outside of the package. What `seeing-2` says about `Pane` and `View` belongs to this branch, too.

## Done
Only speed until now. Nothing that a command prints is different.

- **The views of an answer are read one by one from its text.** `mosaic_base::json` has a `Reader` now, which reads objects and arrays part by part, and `Json::parse` is made of it. So a tool no longer makes a `Json` of the whole answer first. The first words, questions and answers all read their own text (`Question::read(&str)`, `Lost::read(&str)`, …).
- **Whether a view has a place is asked once.** `Scene::is_placed` walks up to the layer once, where `rect` had walked three times. Names of views are found faster by that, in `mosaic test` too.
- **`tree` doesn't ask how names find each view** any more, because only `try` has a use for that: it says what there is instead of a button that isn't there. A question has a word for it, `named`.
- **Contrasts are measured on two pictures instead of three.** The third one shows where letters are when something is in front of them, or when they have nearly the color of what is behind them. It is painted only if the first two can't tell that at some place (`crates/mosaic_scene/src/dump/contrast.rs`). A test goes through 400,000 colors with what is behind them and how much of it shows through: where the first two pictures are clearly different, the third one is, too.

## Under way
**`wait text "Saved"`, `wait gone "Loading"` and `wait idle` are written, but not compiled or tested yet.** Each takes the most time that it may need, as in `wait idle 45s`; without that it is 10 s, and less when nothing goes on any more that could bring it.
- What a program waits for comes from the runtime itself: `Runtime::open` (`crates/mosaic_interp/src/runtime/open.rs`) and `Scene::in_motion`.
- `Lookout` (`crates/mosaic_interp/src/tools/lookout.rs`) decides whether it is there. A stage and a window use the same one. The top of that file says what `idle` means in a program that never rests.
- The words for people are in `crates/mosaic_tools/src/stage/trying/wait.rs`.
- Tests: `stage/trying/tests/wait.rs`, and with a real door `crates/mosaic_preview/src/shown/tests/live/wait.rs`.

## Next
In this order, because each needs the one before it or less than the one after it:
1. **`mosaic log`.** The journal notes what tools do (`crates/mosaic_tools/src/live/journal.rs`), but only while a tool is there, so `--since` can't reach back yet. What people do, requests, problems and late frames are missing.
2. **`wait`**, see above: compile it, correct it, and describe it in `docs/design/tools.md`.
3. **Passwords.** A field with `secure` is told with a `•` for each letter, so its length is known, and the design says `•••`. The state that is bound to it is still told as it is, by `state`, by `try` and in what a component is given.
4. **The title of the window** while a tool is there, and a way for the person to end it.
5. **After an edit**, `try` doesn't wait yet until the new version is there. `is_old` says already that the files have mistakes.
6. **Terminals**: a picture and contrasts by the cells, and not by the pixels of the same program in a window.
7. `mosaic mcp`, native programs, pages (the server of `mosaic run --target web` is there), `record`, the attack, and the comparison with Slint.

## Speed
Commands that GitHub built in the same way from `e0d794b9`, the first part, and from `703fcec5`, this one. They were measured in turn on a Xeon w5-2465X, under limits, so times vary. The program is `mosaic run --hidden` with a column of rows, each with a text and a button, in a window of 960x640.

| Middle of each round | First part | Now |
| --- | --- | --- |
| **1,335 views with problems, as `tree` asks for them**, 200 times | 12.8, 8.6 and 8.0 ms | **5.9, 6.1 and 3.4 ms** |
| `mosaic tree 1` for them, with the start of its process, 60 times | 21.7, 16.0 and 15.8 ms | 12.7, 12.8 and 11.3 ms |
| `mosaic try 1 'click button "Add"'` there, 60 times | 29.0, 19.3 and 19.2 ms | 20.3, 15.2 and 17.1 ms |
| `mosaic tree 1` for 999 views, from its question until the answer begins, 30 times under `strace` | 8.4 and 7.9 ms | 4.9 and 5.0 ms |
| The same for `mosaic try 1 'click button "Add"'`, from the click until the answer begins, with all views after it | 2.9 and 2.7 ms | 1.9 and 1.9 ms |

- **The task asks for `tree` of 1,000 views in under 5 ms. It is 2.5 to 4.6 ms** when a tool asks several times, and 5 ms for a command that asks a program that did nothing before.
- What is left of it: two pictures, the lines, the tree of assistive technology (made once for the lines and once for the problems), and 150 KB of JSON.
- What could come next, not tried: keep the memory of the pictures from one question to the next, make the tree of assistive technology only once, and paint only where letters are.

## How it was tested
- With `gh workflow run try.yml --ref local/live-2 -f crates='…'` on Linux at `bf993e52`, also `cargo fmt --check` and clippy. Passed: `mosaic_base` 15, `mosaic_live` 27, `mosaic_scene` 520, `mosaic_interp` 332, `mosaic_preview` 27, `mosaic_mcp` 64, `mosaic_lsp` 107, `mosaic_cli` 149 and **1 failed**, `mosaic_tools` 230 and **2 failed**. The three are those that [the first part](live.md#how-it-was-tested) names: `gallery::rows`, `what_is_offered_is_proved` and `problems_are_told_where_they_are_written`.
- **What commands print is the same** as with the first part, byte for byte: `tree`, `render` and `try` for 41 programs of `examples`, in text and JSON, light and dark, two sizes, from right to left, with `--source`, and with four lists of actions each. That is 486 answers and 40 pictures, with the commands that GitHub built from `e0d794b9` and `703fcec5`.
- By hand: `examples/todo.mos` in a window on a private Xvfb and in a pseudo terminal, with `apps`, `tree`, `try`, `state`, `resize` and `render`.
- Not tried on this branch: Windows and macOS. The first part passed there, and nothing here depends on the system.
