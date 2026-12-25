# Agents see and use a program that is running
Status: working
Updated: 2026-12-25 15:05 UTC
Paths: `crates/mosaic_live` (new), and for what connects to it `crates/mosaic_tools/src/stage`, `crates/mosaic_preview`, `crates/mosaic_cli`. `crates/mosaic_rt`, `mosaic_c` and `mosaic_js` only after asking

The task has three parts, and **this branch is the first**: the crate, one interface for the stage and for a program that is running, `tree`, `try` and `render` through it, `apps`, `state`, and `mosaic run` in a window, in a terminal and hidden. It can be merged by itself. What comes next goes onto `local/live-2`: `log`, `wait` for something, passwords, the title while a tool is there, edits, terminals; then `mosaic mcp`, native programs, pages, `record`, the attack and the comparison with Slint.

## Done
- **The design is chosen**: [the README of `mosaic_live`](../../../crates/mosaic_live/README.md) and [the section in `tools.md`](../../design/tools.md#a-program-that-is-running).
- **The crate `mosaic_live`**: the words and their JSON, how they are sent, where programs and tools meet, numbers, the door (the program's side) and the connection (the tool's side). It depends on `base` and `abi`, and on `libc` or `windows-sys` for sockets, pipes and the check of who is at the other end.
- **One interface**: the stage answers the questions of `mosaic_live`, and `tree`, `try` and `render` ask it that way (`crates/mosaic_tools/src/live`, `src/stage`). For components they print what they printed before.
- **The door of `mosaic run`** (`crates/mosaic_preview/src/live.rs`), in a window, in a terminal, and with `--hidden`, where only tools see it and no display is needed (`src/hidden.rs`). While nobody is attached, nothing is noted and nothing wakes up.
- **`mosaic apps`, `mosaic state`**, and `tree`, `render`, `try` for a program that is running: by its number, its name, or with `--live` the folder or file it was started from.
- What this needs from the interpreter is in commits of its own: a target that is a view, setting a state by its path, the place of the `router`, switching the notes of turns off again, views, problems and pictures at rest, and values of `set` without quotes (`.mine`, `none`).

What using it by hand showed, and what is corrected since, each with a test:
- A dialog that has just been closed was still listed with all its views while it faded away, and a button that fades in had the opacity of that moment. What moves is told and painted where it comes to rest now.
- Everything behind a dialog that fades away was still called "behind", and **a screen reader got an empty tree until it was gone**. That was so without tools, too.
- In a terminal, every control was called too small, because a line of 16 px was compared with the 24 px that a mouse needs in a window, and focus rings were called cut off, which a terminal doesn't draw.
- `mosaic apps` named the folder of a single file twice (`examples/examples/todo.mos`).
- `try` asked a running program for all its views twice for each action, and asks once now.

What the tests on macOS and thinking about them showed, corrected with a test each:
- A tool that a program refuses, because there are eight already or because it isn't the user's, didn't always hear why. If the program had closed its side already, the tool said that nobody is there.
- What a tool did at the moment when a frame was being made was in the program, but that frame didn't paint it. It was on the screen one frame later, or not before something else moved.
- Pictures at rest still had what fades away: a dialog with all that it makes darker around it, or a hint that closes. If the next dialog had been opened meanwhile, the picture was darker than the window ever is, and contrasts were measured on such pictures, too. Neither is there now, from the first moment on.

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
| `state … 'filter = .all'` | As in `tools.md`. B puts it into `try`; it is in both | It costs nothing: both are the same action |
| What moves at the moment | New, in neither: views, problems and pictures are those at rest, and what is on its way out is gone | A tool that asks 50 ms earlier or later got another answer, and a stage a third one |
| How often `try` asks | B asks for the views before and after each action. Changed: once, after it. Before it, only the view that the action names is looked for, and all of them again only if it isn't there | The views are the longest part of an answer, and a program stands still while it collects them |

## How it was tested
On GitHub's computers with `gh workflow run try.yml --ref local/live -f crates='…'`, which also runs `cargo fmt --check` and `cargo clippy --all-targets --no-deps -- -D warnings` for the same crates on Linux.

At `4ab7d974`, which has the shared branch of 14:01 UTC (`ab4539ea`):

| Passed | Linux | Windows | macOS |
| --- | --- | --- | --- |
| `mosaic_live` | 27 | 24, with named pipes | 27 |
| `mosaic_preview` | 26, and 1 left out that measures | 26, and 1 left out | 26, and 1 left out |
| `mosaic_cli` | 146, and 3 left out, and **1 failed**. 32 of them in a pseudo terminal | 110, and 2 left out | see below |
| `mosaic_tools` | 226, and **4 failed** | 221, and the same **4 failed** | |
| `mosaic_interp` | 325, and 1 left out | | |
| `mosaic_scene` | 517 | | 517 |
| `mosaic_base`, `mosaic_mcp`, `mosaic_lsp`, `mosaic_play` | 13, 64, 107, 20 | | |

The five that failed aren't about something that this branch changes. The same five fail on the shared branch at `ab4539ea`, in the jobs `Command` and `Tools` of its run 51796421911:
- `prove::tests::what_is_offered_is_proved` gets one of two corrections.
- `stage::tests::problems_are_told_where_they_are_written` uses a `padding` that `Button` doesn't have.
- `stage::tests::what_is_shown` waits for a list of the components that can be shown, and is told that `Box1` has type parameters, so that it can't be shown by itself.
- `test::tests::closed_layers_are_not_on_the_screen` has an `IconButton` with a mistake.
- `gallery::choices` of `mosaic_cli` looks for `[]` in the gallery in a terminal.

**Of `mosaic_cli` on macOS**, all five tests of a running program passed at `7f77bac0`. What failed of the others is under *For others*.

**Pictures at rest.** On macOS, `what_moves_is_told_where_it_comes_to_rest` failed once at `384287bf`: the picture that a tool got was darker than the window at rest, because of a dialog that was fading away. A slow computer had asked at a moment that the others never met. The tests here should have found it, but their clock ran on until everything was at rest, so nothing ever moved in them. Now `mosaic_preview` asks for a picture at eight steps of a program, 0, 1, 2, 4, 8 and 16 frames after each, while things move, and `mosaic_scene` has a test with a hint that closes, a dialog that is removed, and a box that is removed with a layer in it. By hand, in a program that runs, every picture was right 0, 20, 50, 80, 110 and 140 ms after a dialog had been closed, in two sizes of the window. Without the correction, the colors were wrong for the first 80 ms.

**`tree` and `try` print the same as before for a component.** Before anything was changed, their answers for 41 programs of `examples` were written down (text and JSON, light and dark, two sizes, from right to left, `--source`, and four lists of actions for each program): 486 answers.
- With `a4e0a5a1`, before the shared branch was taken in again, all 486 were the same, byte for byte.
- With `7f77bac0`, after that, 334 were the same as with `a4e0a5a1`, and 105 have only other lines and one other name of a component in the library. The other 47 are from six programs, and what is different comes from what the library and the checker do since then: `mail` had mistakes and has none now, `kernels` has one more line of advice, a button that loads says so in its hint, a `Badge` has a pad, a `Menu` can be higher, and a `MenuButton` is up to 2 px narrower. The command of the shared branch, without this branch, gives the same for the `Badge` and the `MenuButton`.
- Two things are different on purpose, and no recorded answer has them: `type "Name" "Ana"` finds a field by its placeholder also when it isn't empty anymore, and "there is no number N" counts the views as the program counts them.

Every test of `try` runs once on the stage and once through JSON, with the same answer (`stage/trying/tests.rs`), and one compares a program that runs, whose dialogs fade, with the same program on the stage.

**By hand**, on Linux with development builds: `apps`, `tree`, `try` with typing, keys and clicks, `state`, `resize` and `render`, for `examples/todo.mos` in a window on a private Xvfb (painted in software), in a pseudo terminal, and hidden; the same with a program whose dialogs and boxes move. The pictures were looked at.

**Not tried**: windows on a real screen, on Wayland, macOS and Windows; anything with somebody who uses the program at the same moment, except in tests; another user of the same computer who asks a program (the check of who is at the other end is tested with what the system says about the own process).

## Speed
Release builds of 13:05 UTC on a Xeon w5-2465X, measured under limits, so times vary. The program is a column of 332 rows with a text and a button each, which makes 1,335 views, in a window of 960x640. In the middle of 200 times, and at most:

| Until the whole answer is there | Middle | At most |
| --- | --- | --- |
| Nothing but the state of the window | 0.03 ms | 3.4 ms |
| All views, as `try` asks for them (197 KB) | 4.1 ms | 9.9 ms |
| **All views with problems, as `tree` asks for them** | **11.1 ms** | 33.9 ms |
| A click | 0.08 ms | 0.4 ms |
| A click, and all views after it | 4.2 ms | 9.4 ms |
| A picture (2.4 MB of pixels) | 1.7 ms | 7.2 ms |

- That is a script that says the words of `mosaic_live` to `mosaic run --hidden` over its socket. `cargo test --release -p mosaic_preview -- --ignored --nocapture how_long_answers_take` measures nearly the same in the repository, but with the time that the tool needs to read the answer: 0.03, 7.3, 17.2 and 9.3 ms.
- **The task asks for `tree` of 1,000 views in under 5 ms, and that isn't reached on this branch**: it is about 8 ms for 1,000. More than half of it is looking for problems, which paints the window three times to measure contrasts. `local/live-2` does with two pictures and less reading, and takes about 5 ms. `try` with a click has its answer in under a frame.
- Whole commands, with the start of the process (60 times each): `mosaic --version` 3.4 ms, `apps` 4.3 ms, `state 1` 6.9 ms, `tree 1` 40.7 ms, `try 1 'click button "Add"'` 45.3 ms. So the tool itself needs longer than the program. Nothing was done about that yet.
- While nobody is attached, and after the last tool has gone, the thread of the door wakes 0 times in 10 s (counted in `/proc/<pid>/task/*/status`). Two other threads do wake up, as without this branch: the one that looks for changed files 167 times (`PAUSE` of 60 ms in `mosaic_tools/src/watch.rs`), and the watchdog 20 times.

## Questions
Both are about what comes after this part. Until there is an answer, the parts that need nobody else are built: `log`, `wait`, passwords, terminals, `mosaic mcp`.

1. **Native programs, from `mosaic build --inspect`.** May we change `mosaic_rt` and `mosaic_c` for that now, while others work in both, or do we wait until they are free?
   - `mosaic_rt`: a new file `src/inspect.rs`, about 450 lines, which opens the door of `mosaic_live` and answers from the scene, as `crates/mosaic_preview/src/live.rs` does. It is behind a feature `inspect`, which only the library for `--inspect` has, so no other program gets a byte of it. How views are found and used is in `src/testing` already, in the files that it shares with the interpreter. Outside of the new file about 20 lines change: `front/desktop.rs`, `front/terminal.rs` and `front/headless.rs` ask it once in each round of their loop.
   - `mosaic_c`: a new file `src/views/inspect.rs`, about 250 lines, which writes a table with the names of components and states and the places in the source, and in `views/app.rs` one call in `main`. Both only with `--inspect`.
   - `mosaic_tools/src/live`: `views.rs` and `act.rs` ask a `Session` today. What they ask becomes a small trait, about 60 lines, so that the words exist once.
   - Without an answer: we begin on a branch of its own, `local/live-native`, with the two new files and what they need in `mosaic_tools`, and leave the changed lines in `front` and `views/app.rs` to the end, in one small commit.
2. **Pages.** The server of `mosaic run --target web` is there now (`crates/mosaic_preview/src/browser.rs`), and tools can't look at a page yet. Who makes the file for the page, somebody who knows `mosaic_js/runtime`, or we?
   - `mosaic_js/runtime/src/live.js` would be new, about 350 lines: it takes questions from the server and answers from the elements of the page. `test.js` and `event.js` have most of what it needs to find and to use something. Only the page that `mosaic run` serves loads it. `mosaic build` never mentions it, so a page that is published gets not a byte of it.
   - `mosaic_js` gives views the names of their components and their places in the source, about 50 lines, only with that option.
   - The server opens a door for each page and passes questions on over a WebSocket at an address with a random word in it, about 200 lines in a file of its own next to the server.
   - Without an answer: we make it after the native programs. The words are fixed and written down, so both sides can be built apart.

## For others
- **`editor-preview`, for `mosaic run --follow`.** The door can carry that with one more action: `{"act": {"show": "src/card.mos", "at": [12, 3], "text": "…"}}`. `text` is the file as the editor has it, if it isn't saved. In `mosaic_preview`, the thread that reads the files gets it as an order, next to the one for fixes, looks for the component or `preview` around this place, and shows it as after an edit. The answer is what is shown then, with its name, or why nothing new is: mistakes, or no component there. The language server finds the window with `mosaic_live::apps`, by the folder of the package and a new field `follows` in the first words of the program. It sends a place only when the last one was answered, and always the newest, so fast typing can't pile up. A program that was started without `--follow` refuses. That is about 30 lines in `mosaic_live`, 100 in `mosaic_preview` and 60 in `mosaic_lsp`. The way back, a click in the window that leads to the line in the editor, needs a question that waits until something was chosen; `wait` is built for that.
- **On macOS, 6 tests of `mosaic_cli` failed at `7f77bac0`** that have nothing to do with this branch: `shells::in_bash` (`_mosaic: command not found`) and `shells::in_zsh`, and in `tests/terminal` `a_mistake_lies_over_the_program_until_it_is_corrected`, `a_program_that_begins_with_a_mistake_waits_for_its_correction`, `a_program_that_stops_says_why_and_starts_again` and `code_without_an_end_is_stopped`. Why isn't known: `gh run view 51782726439 --log-failed` has what they said.
- **On Windows, 7 tests of `mosaic_cli` and 13 of `mosaic_tools` failed** before anybody had run them there. Messages wrote whole paths, because Windows gives a folder in two forms; that is corrected with the same lines as on `local/build-4`, so that both can be merged. The tests of the tools gave Git a folder in the form that it can't read.
- Changed outside of the paths, each in a commit of its own: `mosaic_scene` (what is behind a dialog that fades away, no small buttons and cut rings in terminals, `at_rest` may paint, the contrast of the same two colors is computed once), `mosaic_interp` (see *Done*), `mosaic_base` (`json::write_text`), and a sentence each in `README.md` and `skills/mosaic/SKILL.md`.
- With Cargo 1.101, test programs are in `target/debug/build/<crate>/<hash>/out` and no longer in `target/debug/deps`. `mosaic_shell` and `mosaic_rt` know that already, `mosaic_tui` does now.
- `mosaic_live` gets this line in the table of `architecture.md`: "What a running program and a tool say to each other, how they find each other, and who may | base, abi".
