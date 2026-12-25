# Agents see and use a program that is running, second part
Status: working
Updated: 2026-12-25 15:12 UTC
Paths: as [`live`](live.md)

This goes on from `local/live`, which is handed in by itself. Its report has the design, how everything was tested, the questions, and what others should know. This branch has all of it.

## Done
Only speed until now. Nothing that a command prints is different.

- **The views of an answer are read one by one from its text.** `mosaic_base::json` has a `Reader` now, which reads objects and arrays part by part, and `Json::parse` is made of it. So a tool no longer makes a `Json` of the whole answer first. The first words, questions and answers all read their own text (`Question::read(&str)`, `Lost::read(&str)`, …).
- **Whether a view has a place is asked once.** `Scene::is_placed` walks up to the layer once, where `rect` had walked three times. Names of views are found faster by that, in `mosaic test` too.
- **`tree` doesn't ask how names find each view** any more, because only `try` has a use for that: it says what there is instead of a button that isn't there. A question has a word for it, `named`.
- **Contrasts are measured on two pictures instead of three.** The third one shows where letters are when something is in front of them, or when they have nearly the color of what is behind them. It is painted only if the first two can't tell that at some place (`crates/mosaic_scene/src/dump/contrast.rs`). A test goes through 400,000 colors with what is behind them and how much of it shows through: where the first two pictures are clearly different, the third one is, too.

## Next
In this order, because each needs the one before it or less than the one after it:
1. **`mosaic log`.** The journal notes what tools do (`crates/mosaic_tools/src/live/journal.rs`), but only while a tool is there, so `--since` can't reach back yet. What people do, requests, problems and late frames are missing.
2. **`wait text "Saved"`, `gone "Loading"` and `idle`.** The words have `Until::Over` and `Until::Rest` (`crates/mosaic_live/src/words/mod.rs`), and the program that runs keeps a question until then (`crates/mosaic_preview/src/live.rs`). A new kind of `Until` is needed for each, and the reader of actions has to know the words (`crates/mosaic_interp/src/tools/action.rs`).
3. **Passwords.** A field with `secure` is told with a `•` for each letter, so its length is known, and the design says `•••`. The state that is bound to it is still told as it is, by `state`, by `try` and in what a component is given.
4. **The title of the window** while a tool is there, and a way for the person to end it.
5. **After an edit**, `try` doesn't wait yet until the new version is there. `is_old` says already that the files have mistakes.
6. **Terminals**: a picture and contrasts by the cells, and not by the pixels of the same program in a window.
7. `mosaic mcp`, native programs, pages (the server of `mosaic run --target web` is there), `record`, the attack, and the comparison with Slint.

## Speed
Commands that GitHub built from `e0d794b9` (the first part) and `703fcec5` (this one) in the same way, on a Xeon w5-2465X, measured under limits. A column of 248 rows with a text and a button each, 999 views, in a window of 960x640 of `mosaic run --hidden`. The middle of 30 whole commands under `strace`, two rounds:

| | First part | Now |
| --- | --- | --- |
| **`tree 1`: from the question until the answer begins** | 8.4 and 7.9 ms | **4.9 and 5.0 ms** |
| `tree 1`, the whole command with the start of its process | 14.3 and 13.9 ms | 9.3 and 9.6 ms |
| `try 1 'click button "Add"'`: from the click until the answer with all views after it begins | 2.9 and 2.7 ms | 1.9 and 1.9 ms |
| `try 1 'click button "Add"'`, the whole command | 17.3 and 16.5 ms | 11.6 and 12.6 ms |

- So `tree` of 1,000 views is just at the 5 ms that the task asks for. What is left of it: two pictures, the lines, the tree of assistive technology (made once for the lines and once for the problems), and 150 KB of JSON.
- With 1,335 views, `tree` has its answer after 6.3 to 6.4 ms, where the first part needed 9.3 to 9.4 ms.
- What could come next, not tried: keep the memory of the pictures from one question to the next, make the tree of assistive technology only once, and paint only where letters are.

## How it was tested
- **What commands print is the same** as with the first part, byte for byte: `tree`, `render` and `try` for 41 programs of `examples`, in text and JSON, light and dark, two sizes, from right to left, with `--source`, and with four lists of actions each. That is 486 answers and 40 pictures, with the commands that GitHub built from `e0d794b9` and `703fcec5`.
