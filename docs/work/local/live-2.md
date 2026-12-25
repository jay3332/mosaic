# Agents see and use a program that is running, second part
Status: working
Updated: 2026-12-25 14:42 UTC
Paths: as [`live`](live.md)

This goes on from `local/live`, which is handed in by itself. Its report has the design, how everything was tested, and the questions. This branch has all of it.

## Done
- **The views of an answer are read one by one from its text.** `mosaic_base::json` has a `Reader` now, which reads objects and arrays part by part, and `Json::parse` is made of it. So a tool no longer makes a `Json` of the whole answer first. The first words, questions and answers all read their own text (`Question::read(&str)`, `Lost::read(&str)`, …).
- **Whether a view has a place is asked once.** `Scene::is_placed` walks up to the layer once, where `rect` had walked three times. Names of views are found faster by that, in `mosaic test` too.
- **`tree` doesn't ask how names find each view** any more, because only `try` has a use for that: it says what there is instead of a button that isn't there. A question has a word for it, `named`.

## Next
In this order, because each needs the one before it or less than the one after it:
1. **`mosaic log`.** The journal notes what tools do (`crates/mosaic_tools/src/live/journal.rs`), but only while a tool is there, so `--since` can't reach back yet. What people do, requests, problems and late frames are missing.
2. **`wait text "Saved"`, `gone "Loading"` and `idle`.** The words have `Until::Over` and `Until::Rest` (`crates/mosaic_live/src/words/mod.rs`), and the program that runs keeps a question until then (`crates/mosaic_preview/src/live.rs`). A new kind of `Until` is needed for each, and the reader of actions has to know the words (`crates/mosaic_interp/src/tools/action.rs`).
3. **Passwords.** A field with `secure` is told with a `•` for each letter, so its length is known, and the design says `•••`. The state that is bound to it is still told as it is, by `state`, by `try` and in what a component is given.
4. **The title of the window** while a tool is there, and a way for the person to end it.
5. **After an edit**, `try` doesn't wait yet until the new version is there. `is_old` says already that the files have mistakes.
6. **Terminals**: a picture and contrasts by the cells, and not by the pixels of the same program in a window.
7. `mosaic mcp`, native programs, pages (the server of `mosaic run --target web` is there), `record`, the attack, and the comparison with Slint.

## How it was tested
