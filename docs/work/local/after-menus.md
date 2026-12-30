# What failed after the menus

Status: working
Updated: 2026-12-30 07:11 UTC
Paths: `crates/mosaic_scene/src/access/kit.rs`, `crates/mosaic_rt/src/core.rs`, `crates/mosaic_rt/src/services/http/{apple,flow}.rs`, `crates/mosaic_c/src/whole/library.rs`, `crates/mosaic_c/tests/programs/bodies.rs`, `crates/mosaic_cli/tests/examples/run.py`, `crates/mosaic_shell/tests/macos.rs`

The first steps of [the handover](handover.md), and the failures of Build 52694420516 and *Try* 52690014207. It begins at `1f57d9feb` of `local/six-together`.

## Done

- **`iphones_hear_what_they_have_words_for` and `iphones_hear_where_things_are`**: `accesskit_tree` begins with a new state and takes over what has to stay, but not `uikit`. Both sides of a merge were right by themselves. On iPhones nothing was wrong, because `uikit` is set there for each update.
- **Programs with `cli.show` compile natively again.** Their features are `images,terminal,command-line`, and `mos_window_closed` was only declared with windows, tests or `embed`. Programs that show nothing (`command-line`) had no fault.
- **A test for the features**: `it_compiles_for_every_front` in `mosaic_c` asks `features`, as `mosaic build` does, and has cargo check `mosaic_rt` with seven sets: the command line, with `cli.show`, terminals, windows without and with everything, and libraries without and with windows.
- **Build, on all three systems**: `command_line-later`, `-pick` and `-tally` counted as wrong on `web` and `terminal`, where they aren't meant to be built. `run.py` knows that message now. On Windows it also stopped at a letter that the old encoding doesn't have, before it had said everything.
- **HTTP on macOS**, seven tests in `mosaic_c` and `mosaic_rt`:
  - An answer that leads to a file has the same message as on other systems. The system refuses it before it asks us.
  - A program gets at most 256 kB at once there too. The system had joined 704 kB into one piece.
  - The other tests had answers without a `Content-Type`, whose first bytes the system keeps back. The servers of the tests send one now.
- **`notifications_have_numbers`**: the test waited on the screen for a notification that the system hadn't put there, where two of its own were. It looks into the list now, as it did for the later ones already.

## How it was tested

No run yet. Nothing here was compiled, only formatted and read, and `run.py` was only parsed.

Of the failures in *Try* 52690014207, two were repaired before this branch, and no run on macOS has shown it since: seven tests in `under_way.rs` (`545f3c1c0`) and `places_from_outside` (`32e4eac60`).

## Not confirmed

- That a missing `Content-Type` is the reason for the first bytes that are kept back. It fits the five tests that failed and those that passed, whose answers were long or had an end. The next run on macOS shows it.
- That the list shows the text of a notification in the same words as the screen.

## Questions

None.

## For others

- `testDialogs` on the iPad simulator failed in `shell.yml` 52692974779: after *Save*, no answer of the dialog came. It passed in 52692641861, so nothing was changed.
- On Apple's systems, a program gets the first lines of `http.lines`, `http.events` or `http.parts` late if the server sends no `Content-Type`. Probably also for `text/plain`, which was not tried. The guide doesn't say it.
- `p20.sh` in `local/saved-tools` still lacks `images,terminal,command-line`.
