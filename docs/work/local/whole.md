# All of Mosaic, tested again and again
Status: ready
Updated: 2026-12-25 04:56 UTC
Paths: as on the board: this report, `ci/whole.py`, small corrections everywhere, and the branch `local/join`

`ready` means the small corrections on `local/whole`. The task itself goes on.

## Done

- **`ci/whole.py`** runs everything that the board lists, in 268 parts, goes on where it stopped, runs each failure a second time alone, and says what isn't in the table below yet. `ci/whole.py --show <part>` shows what a part said.
- **Corrections** on `local/whole` that aren't on the shared branch yet: the language server shows the colors of the newer themes (it didn't know loops, lists and `.clear` in their functions), and offers `use` in `Button(…)` before what can be left out.

## What fails

Round 1, on `c4bad27`, was stopped at its end when the shared branch moved, because the join had corrected most of it. **Round 2, on `145ef2e`, has built everything without an error and is running.** Its table comes here as soon as each failure has run a second time, alone.

## `local/join`

It is the shared branch at `145ef2e` with everything that has been pushed until 04:22 UTC. All of it compiles, with all tests and without a warning. Its tests haven't run yet, apart from those of the language server and the scene.

| Branch | What it changes | What I had to decide |
| --- | --- | --- |
| `look`, `5f45bce` | The third round: what the pictures have shown | Only expected texts collided |
| `look-package`, `9c21e37` | What a tag says of versions that are there already, and a setting that leads to `git://` | |
| `look-syntax`, `62f4daf` | Members belong in a component whose first line is broken, and parentheses around the value of `a &&= b \|\| c` | The fix keeps the status from `messages-3`: only likely if the target calls something |
| `preview`, `28b2d59` | Values that are made up, and the themes of the library | |
| `quick-interp`, `a284ab0`, `desktops`, `dcae2b6`, `playground`, `3abf388` | Small corrections and reports | |
| `language-2`, `c943d27` | Points and the new `float2`, `float3` and `float4` can be added, scaled and multiplied | |
| `hunt`, `47b5e31` | More that the fuzzer knows, and names in the empty block of a view stay | **Two of its commits aren't in it in effect**, see below |
| `core-2`, `8c537c2` | More of the library in Rust and C, `overwrite: false` for files, and waiting until somebody else has changed one | Previews and the playground answer the new requests: a new file only where there is none, and nobody else changes one |

`words` is joined on this machine and compiles too. It is pushed when the tests of the checker have run.

## Questions

1. `hunt` and `same-release` disagree about `clock.sleep(0ms)` in a test. `hunt` lets it go on after the next frame (`99c3e39`, `4492799`). `same-release` lets it wait until the clock of the test is advanced (`b9c52d7`). Chapter 19 and the scenario `sleeping_for_no_time_in_a_test` say the second, so that is what the join does, in the interpreter and in the model of the fuzzer. Is that what you want?
2. The rule of `messages-3` about what a program with an `app` doesn't use warns about things that are meant to be swapped in, or to be used by others: `Online` in compass, `StoredArchive` in uptime, ten properties of `Toaster` in sonner. Should the rule leave out what has `export`?
3. `site/check.mjs` allows 90,000 bytes for a page that shows a program. `puzzles.html` has 114,755 and `glow.html` 99,911, because the programs came after the limit. Should the pages leave out the files with tests, or is the limit too low? That is for `site`.

## For others

- `preview`: a preview never says that a file or a stored text has changed (`Request::FileChanged`, `Request::StoredChanged`), because I don't know how you want to watch them.
- `hunt`: please look at question 1 before you go on with `rest()` in `machine/turns.rs`.
- Whoever uses one target folder for several worktrees: Cargo gives the crates of all of them the same file names, and can take the code of another worktree for its own without a word. Each worktree needs a folder of its own.
