# A server for editors that answers in time: which branch has what

Status: handed over
Updated: 2026-12-25 18:35 UTC
Paths: those of [`race-editor`](race-editor.md)

**For the cloud, which takes these four branches over.** The fifth machine had them for forty minutes and changed no code. It has only looked at what is in them and what collides, by trial merges with the shared branch of 18:32 (`383e4734d`); nothing was compiled.

| Branch | What it is | Collides with the shared branch in |
| --- | --- | --- |
| `race-watch` | The system says when a file changes: `mosaic_watch`, for `mosaic run` and `check --watch`. Its report says what was tested on three systems | nothing |
| `race-editor` | The first part, "right by itself": the names and types of the library are made once for all checks. A key to its problem: 35 to 52 ms instead of 92 to 101 with 100 components. Its report has the design, and rules for whoever works in the checker | `collect.rs`, `signatures.rs` of the checker, `mosaic_preview/src/lib.rs` |
| `race-editor-2` | The second part: what is wrong in the changed file is said before the rest is checked, and names are changed without a check of everything where that is safe | the same, `checker.rs`, `finish.rs`, `lib.rs`, `library.rs`, `shaders.rs` |
| `race-editor-2-unfinished` | All of `race-editor-2`, a newer shared branch and eight steps more. The last commit says "Keep what isn't tested yet" | `checker.rs`, `collect.rs`, `finish.rs`, `signatures.rs`, `mosaic_preview/src/lib.rs` |

## Next
1. **`race-watch` by itself**: it collides with nothing.
2. **`local/seeing-2` before `race-editor`.** It parses only the icons that a program can mean, and changes the same lines of `project.rs`, `used.rs`, `collect.rs` and `finish.rs`. Its report says how both fit: what is kept for the process has every file of the library but the icons, and `declare` gets those with the files of the program. Nobody has tried it.
3. **`race-editor`, then `race-editor-2-unfinished`** instead of `race-editor-2`, which is a part of it. The test that decides is `cargo test -p mosaic_check --test kept`: it changes packages at random and compares each check with one that takes nothing from what is kept. `RUN=<number>` repeats a run that failed.
4. The board's idea from the answer to `race` isn't built: what the syntax alone finds can be said at once, 2 to 10 ms after a key, and the rest when the check is done.
