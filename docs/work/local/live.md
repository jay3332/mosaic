# Agents see and use a program that is running
Status: working
Updated: 2026-12-25 11:09 UTC
Paths: `crates/mosaic_live` (new), and for what connects to it `crates/mosaic_tools/src/stage`, `crates/mosaic_preview`, `crates/mosaic_cli`. `crates/mosaic_rt`, `mosaic_c` and `mosaic_js` only after asking

The task has three parts. **The first**, which is being built now: the crate, one interface for the stage and for a program that is running, `tree`, `try` and `render` through it, `apps`, `state`, and `mosaic run` in a window. The others: log, `wait`, secrets, title, edits, terminals; then `mosaic mcp`, native programs, pages, `record`, the attack and the comparison with Slint.

## Done
- Took in `local/seeing` (`4bb015a3`), because `try`, `render` and the newer `run` are there. Three conflicts: `mosaic_interp/src/value.rs` keeps both sides, `mosaic_preview/src/source.rs` and `world.rs` are those of `seeing`, whose stage has what the shared branch had added there.
- The tests of `mosaic_tui` find their examples again with Cargo 1.101, which puts tests into another folder.
- **The design is chosen**: [the README of `mosaic_live`](../../../crates/mosaic_live/README.md) and [the section in `tools.md`](../../design/tools.md#a-program-that-is-running). 
- **The crate `mosaic_live`**: the words and their JSON, how they are sent, where programs and tools meet, numbers, the door (the program's side) and the connection (the tool's side). It depends on `base` and `abi`, and on `libc` or `windows-sys` for sockets, pipes and the check of who is at the other end. `cargo check` is fine for `x86_64-pc-windows-gnu`, `aarch64-apple-darwin` and `wasm32-unknown-unknown`; nothing was run there.
- **One interface**: the stage answers the questions of `mosaic_live`, and `tree`, `try` and `render` ask it that way (`crates/mosaic_tools/src/live`, `src/stage`). For components they print what they printed before: all 486 recorded answers are the same, byte for byte.
- What this needs from the interpreter is in commits of its own: a target that is a view, setting a state by its path, the place of the `router`, switching the notes of turns off again, and values of `set` without quotes (`.mine`, `none`).
- **The door of `mosaic run`** (`crates/mosaic_preview/src/live.rs`), in a window, in a terminal, and with `--hidden`, where only tools see it and no display is needed (`src/hidden.rs`).
- **`mosaic apps`, `mosaic state`**, and `tree`, `render`, `try` for a program that is running: by its number, its name, or with `--live` the folder or file it was started from.
- Tried by hand with `examples/todo.mos` in a real window on a private display (Xvfb, painted in software): `apps`, `tree`, `try` with typing and clicks, `state`, `resize`, `render`.

## Being built
Written, and compiled at `646cb6a6` (`cargo check` of `mosaic_live`, `mosaic_scene`, `mosaic_interp`, `mosaic_tools`, `mosaic_preview`, `mosaic_cli` and `mosaic_mcp` with `--all-targets`), but the tests ran at `a4e0a5a1` for the last time. They are running now.

- What moves is told and painted where it comes to rest. Trying by hand showed that a dialog that has just been closed was still listed, with all its views, while it faded away, and that a button that fades in had the opacity of that moment. The scene could look at itself at rest already (`Scene::at_rest`).
- `try` asks a running program for all its views once for each action, and not twice.
- `mosaic apps` named the folder of a single file twice (`examples/examples/todo.mos`).
- In a terminal, `mosaic tree 1` called every control too small, because it compared a line of 16 px with the 24 px that a mouse needs in a window, and it said that focus rings were cut off, which a terminal doesn't draw.
- The shared branch of today and `local/seeing` (`0640370e`) are taken in. Conflicts: `mosaic_preview/src/{preview,source}.rs` and `mosaic_tools/src/stage/{mod,play}.rs` keep both sides, `mosaic_tui/tests/terminal/session.rs` is theirs, and what `seeing` says about typing into something that takes no text is in `stage/trying/refusal.rs` for running programs, too.

## Not begun
- All measurements. `how_long_answers_take` in the tests of `mosaic_preview` is written for them.

## The design, and where it is from
Two designs were written without knowing each other: A from the side of the program, B from the side of the agent. They agree on most: the program says what is there and the tool says what it means; actions take the number of a view; nothing is sent unasked; JSON; a socket for each program in a folder of the user, with a check of who is at the other end; at most 8 tools, 2,000 views, 1 MB in and 64 MB out.

| Where they differ | Chosen | Why |
| --- | --- | --- |
| Small calls (`look`, `act`, `cells`, `pixels`, `news`), or one question with an answer of one moment | B | A running program goes on between two calls. Then nobody can say what an action did, and a click costs three journeys instead of one |
| Who greets a tool | B: the thread of the door, not that of the program | `apps` never waits for a program that hangs |
| A program that doesn't answer | B: after 3 s the question is taken back if it hasn't begun | No click comes late. A says the same with 5 s |
| Numbers | B: never again for another program, with a table under a lock. New: the same program from the same folder gets its number again | `try 1` can't click in a program that came later, and numbers stay small while somebody starts a program over and over |
| Why an action was refused | A: plain kinds, with the view that covers it | The tool makes the sentences that the stage has today |
| Where to look for programs | A: in both folders, whatever the variables say, and say so if one can't be opened | "Nothing runs" would be wrong then |
| How to know that the words carry everything | A: the tests of the stage run directly and through JSON | It is the cheapest test of all, and finds what is lost on the way |
| Finding a view by name | Both let the tool find it among the views. Changed: the program finds it by the rules of chapter 19 and gives the numbers | The rules exist once for each target already, a name reaches views that aren't told, and less has to be sent |
| A name or a folder in place of a number | A takes only numbers, B numbers and names. Changed: a number, a name that no file and no component has, and a folder with `--live` | The task asks for all three. A folder alone still means files, because an action on the stage does no harm and one in a running program can |
| `state … 'filter = .all'` | As in `tools.md`. B puts it into `try`; it will be in both | It costs nothing: both are the same action |

## How it was tested
After taking both in, before anything of `mosaic_live` was written: `cargo test` of `mosaic_tools`, `mosaic_cli`, `mosaic_preview`, `mosaic_tui`, `mosaic_mcp`.

| What fails | Why |
| --- | --- |
| `mosaic_cli`, `--test terminal`: all of `running`, `gallery`, and `everything::every_example_runs` | They are the shared branch's tests for its own `mosaic run --target terminal`. `seeing` has replaced that by the one of `mosaic_preview`, whose tests are in `runs.rs`. What they check has to be true for the new one too, as far as it is meant to be |
| `mosaic_cli`, `find::documentation_with_and_without_a_package`; `mosaic_tools`, three of `docs::tests`; `mosaic_mcp`, `tools::problems_are_short`, `tools::fixes_and_checks_again` | Texts of the documentation. The three failed on the shared branch as well |
| `mosaic_mcp`, five of `http`: the answer is 503 instead of 403 or 400 | Too many connections at once, because the tests share one server. `local/agents-2` has corrected it |
| `mosaic_tui`, `looks::other_colors` | Failed on the shared branch as well |

Of this part, at `a4e0a5a1`, each with `RUST_TEST_THREADS=4` (with a thread for each processor, checking programs fails here with "Resource temporarily unavailable", because one program gets little memory):

| Command | Result |
| --- | --- |
| `cargo test -p mosaic_live` | 24 passed (at `8a772e90`) |
| `cargo test -p mosaic_interp --features check --test sessions --test tool_runs` | 15 and 7 passed |
| `cargo test -p mosaic_tools` | 170 passed, 3 failed: those of `docs::tests` above. Every test of `try` runs once on the stage and once through JSON, with the same answer |
| `cargo test -p mosaic_preview` | 19 passed, 1 failed: a wrong size in a new test, corrected since |
| `cargo test -p mosaic_cli --test program` | 73 passed, 3 failed: `find::documentation_with_and_without_a_package` above, and two of `live`, corrected since |

`tree` and `try` have to print the same as before for a component. Before anything was changed, their answers for 41 programs of `examples` were written down (text and JSON, light and dark, two sizes, from right to left, `--source`, and four lists of actions for each program): 486 answers. All were the same with `a4e0a5a1`.

Two things are different for a component on purpose, and no recorded answer has them: `type "Name" "Ana"` finds a field by its placeholder also when it isn't empty anymore, and "there is no number N" counts the views as the program counts them.

## Questions
None yet.

## For others
- With Cargo 1.101, test programs are in `target/debug/build/<crate>/<hash>/out` and no longer in `target/debug/deps`. `mosaic_shell` and `mosaic_rt` know that already, `mosaic_tui` does now.
- `mosaic_live` gets this line in the table of `architecture.md`: "What a running program and a tool say to each other, how they find each other, and who may | base, abi".
